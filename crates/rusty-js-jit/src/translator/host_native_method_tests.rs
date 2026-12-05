use super::*;
use crate::translator::admission_parse::parse_host_global_object_callmethod;

#[test]
fn math_minmax_fixed_arity_calls_enter_tagged_numeric_host_alphabet() {
    let mut constants = ConstantsPool::new();
    let min_idx = constants.intern(Constant::String("min".to_string()));
    let max_idx = constants.intern(Constant::String("max".to_string()));
    let math = Origin::HostGlobalObjectProperty {
        global_kind: crate::ic_table::HostGlobalObjectKind::Math,
        prop_idx: min_idx,
    };
    assert!(matches!(
        parse_host_global_object_callmethod(&constants, Some(math), 2, &[], 0),
        Ok(Some(ParsedOp::HostNativeMethod2TaggedNumRet { prop_idx })) if prop_idx == min_idx
    ));
    let math = Origin::HostGlobalObjectProperty {
        global_kind: crate::ic_table::HostGlobalObjectKind::Math,
        prop_idx: max_idx,
    };
    assert!(matches!(
        parse_host_global_object_callmethod(&constants, Some(math), 3, &[], 0),
        Ok(Some(ParsedOp::HostNativeMethod3TaggedNumRet { prop_idx })) if prop_idx == max_idx
    ));
}

#[test]
fn node_api_script_alias_getprop_keeps_generic_receiver_guard() {
    let mut constants = ConstantsPool::new();
    let buffer_idx = constants.intern(Constant::String("__nodeApiProbeBuffer".to_string()));
    let alloc_idx = constants.intern(Constant::String("alloc".to_string()));
    let locals = vec![LocalDescriptor {
        name: "__nodeApiProbeBuffer".to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: true,
        pure_local_no_mirror: false,
    }];
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadGlobal);
    encode_u16(&mut bc, buffer_idx);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, alloc_idx);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 8);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Return);

    let parsed = parse_bytecode(&bc, &constants, &locals)
        .expect("host-native method candidate should be admitted to the parsed alphabet");
    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::CallObjectMethod1MixedObjRet { prop_idx } if *prop_idx == alloc_idx
        )),
        "expected mutable Buffer alias to retain generic object-method guard, got {parsed:?}"
    );

    let mut prefix = Vec::new();
    encode_op(&mut prefix, Op::LoadGlobal);
    encode_u16(&mut prefix, buffer_idx);
    encode_op(&mut prefix, Op::Dup);
    encode_op(&mut prefix, Op::GetProp);
    encode_u16(&mut prefix, alloc_idx);
    let parsed = parse_bytecode(&prefix, &constants, &locals)
        .expect("script-global alias method receiver should reach GetPropOnObject");
    assert!(
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::GetPropOnObject(idx) if *idx == alloc_idx)),
        "expected GetPropOnObject for method-shaped script-global alias, got {parsed:?}"
    );

    let mut proto = osr_proto_with_locals(bc, 1);
    proto.constants = constants;
    proto.locals[0] = locals[0].clone();
    compile_function_osr(&proto).expect("guarded script-global Buffer alias body should compile");
}

#[test]
fn ws_consume_buffer_allocunsafe_script_alias_keeps_generic_receiver_guard() {
    let mut constants = ConstantsPool::new();
    let buffer_idx = constants.intern(Constant::String("Buffer".to_string()));
    let alloc_unsafe_idx = constants.intern(Constant::String("allocUnsafe".to_string()));
    let locals = vec![LocalDescriptor {
        name: "Buffer".to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: true,
        pure_local_no_mirror: false,
    }];
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadGlobal);
    encode_u16(&mut bc, buffer_idx);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, alloc_unsafe_idx);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 8);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Return);

    let parsed = parse_bytecode(&bc, &constants, &locals)
        .expect("Buffer.allocUnsafe should be admitted to the host-native method alphabet");
    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::CallObjectMethod1MixedObjRet { prop_idx } if *prop_idx == alloc_unsafe_idx
        )),
        "expected mutable Buffer alias to retain generic object-method guard, got {parsed:?}"
    );
}

#[test]
fn ws_consume_buffer_set_enters_host_native_void_method_alphabet() {
    let mut constants = ConstantsPool::new();
    let set_idx = constants.intern(Constant::String("set".to_string()));
    let locals = vec![
        LocalDescriptor {
            name: "Buffer".to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        },
        LocalDescriptor {
            name: "src".to_string(),
            kind: rusty_js_ast::VariableKind::Let,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        },
    ];
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, set_idx);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 2);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 2);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::Return);

    let parsed = parse_bytecode(&bc, &constants, &locals)
        .expect("Buffer.set arity-2 should be admitted to the host-native void alphabet");
    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::HostNativeMethod2Void {
                prop_idx,
                object_kind: crate::ic_table::HostNativeObjectKind::Buffer,
                ..
            } if *prop_idx == set_idx
        )),
        "expected HostNativeMethod2Void for Buffer.set, got {parsed:?}"
    );
}

#[test]
fn mutable_buffer_alloc_unsafe_result_refuses_static_set_payload() {
    let mut constants = ConstantsPool::new();
    let buffer_idx = constants.intern(Constant::String("Buffer".to_string()));
    let alloc_unsafe_idx = constants.intern(Constant::String("allocUnsafe".to_string()));
    let set_idx = constants.intern(Constant::String("set".to_string()));
    let locals = vec![
        LocalDescriptor {
            name: "Buffer".to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: true,
            pure_local_no_mirror: false,
        },
        LocalDescriptor {
            name: "src".to_string(),
            kind: rusty_js_ast::VariableKind::Let,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        },
    ];
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadGlobal);
    encode_u16(&mut bc, buffer_idx);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, alloc_unsafe_idx);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 8);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, set_idx);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 2);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 2);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::Return);

    let err = parse_bytecode(&bc, &constants, &locals)
        .expect_err("a mutable Buffer alias cannot publish a static Buffer.set payload");
    assert!(
        err.contains("generic object method '<unknown-receiver>.set'"),
        "expected guarded generic-method refusal, got {err}"
    );
}

#[test]
fn local_map_get_and_set_lower_before_generic_object_method_fallbacks() {
    let mut constants = ConstantsPool::new();
    let get_idx = constants.intern(Constant::String("get".to_string()));
    let set_idx = constants.intern(Constant::String("set".to_string()));
    let locals = vec![
        LocalDescriptor {
            name: "map".to_string(),
            kind: rusty_js_ast::VariableKind::Let,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        },
        LocalDescriptor {
            name: "frag".to_string(),
            kind: rusty_js_ast::VariableKind::Let,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        },
    ];
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, get_idx);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, set_idx);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 2);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::ReturnUndef);

    let parsed = parse_bytecode(&bc, &constants, &locals)
        .expect("local Map get/set should enter host-native parsed alphabet");
    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::HostNativeMethod1NumRet { prop_idx } if *prop_idx == get_idx
        )),
        "expected Map.get HostNativeMethod1NumRet before generic fallback, got {parsed:?}"
    );
    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::HostNativeMethod2Void {
                prop_idx,
                object_kind: crate::ic_table::HostNativeObjectKind::Map,
                ..
            } if *prop_idx == set_idx
        )),
        "expected Map.set HostNativeMethod2Void before generic fallback, got {parsed:?}"
    );
}

#[test]
fn local_map_get_and_set_compile_past_property_publication_gate() {
    let mut constants = ConstantsPool::new();
    let get_idx = constants.intern(Constant::String("get".to_string()));
    let set_idx = constants.intern(Constant::String("set".to_string()));
    let locals = vec![
        LocalDescriptor {
            name: "map".to_string(),
            kind: rusty_js_ast::VariableKind::Let,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        },
        LocalDescriptor {
            name: "frag".to_string(),
            kind: rusty_js_ast::VariableKind::Let,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        },
    ];
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, get_idx);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, set_idx);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 2);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::ReturnUndef);

    let mut proto = osr_proto_with_locals(bc, 2);
    proto.constants = constants;
    proto.locals = locals;

    let err = compile_function(&proto);
    assert!(
        !matches!(&err, Err(e) if e.contains("object-result property publication gate")),
        "Map get/set should lower past object-result property publication gate: {err:?}"
    );
}

#[test]
fn host_native_map_get_lowers_before_object_result_gate() {
    let mut constants = ConstantsPool::new();
    let get_idx = constants.intern(Constant::String("get".to_string()));

    let parsed = parse_host_native_object_callmethod(
        &constants,
        Some(Origin::HostNativeObjectProperty {
            object_kind: crate::ic_table::HostNativeObjectKind::Map,
            prop_idx: get_idx,
        }),
        1,
        112,
    )
    .expect("host-native Map.get should be admitted before object-result gate");

    assert!(
        matches!(
            parsed,
            Some(ParsedOp::HostNativeMethod1NumRet { prop_idx }) if prop_idx == get_idx
        ),
        "expected Map.get HostNativeMethod1NumRet, got {parsed:?}"
    );
}

#[test]
fn host_native_map_set_lowers_before_object_result_gate() {
    let mut constants = ConstantsPool::new();
    let set_idx = constants.intern(Constant::String("set".to_string()));

    let parsed = parse_host_native_object_callmethod(
        &constants,
        Some(Origin::HostNativeObjectProperty {
            object_kind: crate::ic_table::HostNativeObjectKind::Map,
            prop_idx: set_idx,
        }),
        2,
        131,
    )
    .expect("host-native Map.set should be admitted before object-result gate");

    assert!(
        matches!(
            parsed,
            Some(ParsedOp::HostNativeMethod2Void {
                receiver_slot: 0,
                prop_idx,
                object_kind: crate::ic_table::HostNativeObjectKind::Map,
            }) if prop_idx == set_idx
        ),
        "expected Map.set HostNativeMethod2Void, got {parsed:?}"
    );
}

#[test]
fn local_map_count_update_rewrites_to_string_key_increment_helper() {
    let mut constants = ConstantsPool::new();
    let get_idx = constants.intern(Constant::String("get".to_string()));
    let set_idx = constants.intern(Constant::String("set".to_string()));
    let locals = vec![
        LocalDescriptor {
            name: "map".to_string(),
            kind: rusty_js_ast::VariableKind::Let,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        },
        LocalDescriptor {
            name: "frag".to_string(),
            kind: rusty_js_ast::VariableKind::Let,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        },
    ];
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, set_idx);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, get_idx);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 2);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::ReturnUndef);

    let parsed =
        parse_bytecode(&bc, &constants, &locals).expect("local Map count update should parse");
    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::HostNativeMapStringKeyIncrement {
                receiver_slot: 0,
                key_slot: 1,
            }
        )),
        "expected fused Map string-key count increment helper, got {parsed:?}"
    );
    assert!(
        !parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::HostNativeMethod1NumRet { .. } | ParsedOp::HostNativeMethod2Void { .. }
        )),
        "count update should not retain split get/set helpers, got {parsed:?}"
    );
}

#[test]
fn substr_result_map_increment_rewrites_to_borrowed_key_helper() {
    let mut constants = ConstantsPool::new();
    let substr_idx = constants.intern(Constant::String("substr".to_string()));
    let mut parsed = vec![
        (
            16,
            ParsedOp::StableStringUpvaluePreload {
                upvalue_slot: 0,
                local_slot: 7,
            },
        ),
        (22, ParsedOp::LoadLocal(7)),
        (25, ParsedOp::Dup),
        (26, ParsedOp::DeadMethodPlaceholder),
        (29, ParsedOp::LoadLocal(3)),
        (32, ParsedOp::LoadLocal(0)),
        (
            35,
            ParsedOp::CallObjectMethod2MixedObjRet {
                prop_idx: substr_idx,
            },
        ),
        (37, ParsedOp::InitLocal(4)),
        (
            40,
            ParsedOp::HostNativeMapStringKeyIncrement {
                receiver_slot: 1,
                key_slot: 4,
            },
        ),
    ];

    rewrite_map_string_key_count_increment(&mut parsed, &constants);

    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::HostNativeMapSubstrKeyIncrement {
                receiver_slot: 1,
                source_slot: 7,
                substr_prop_idx,
            } if *substr_prop_idx == substr_idx
        )),
        "expected fused substr Map-key increment helper, got {parsed:?}"
    );
    assert!(
        !parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::CallObjectMethod2MixedObjRet { .. }
                | ParsedOp::HostNativeMapStringKeyIncrement { .. }
        )),
        "substring materialization path should be consumed by fused helper, got {parsed:?}"
    );
}

#[test]
fn knucleotide_countframes_batch_continuation_contract_names_loop_shell() {
    let mut constants = ConstantsPool::new();
    let substr_idx = constants.intern(Constant::String("substr".to_string()));
    let parsed = vec![
        (0, ParsedOp::LoadLocal(3)),
        (3, ParsedOp::LoadLocal(2)),
        (6, ParsedOp::Lt),
        (7, ParsedOp::JumpIfFalse(118)),
        (12, ParsedOp::TdzSeedLocal(4)),
        (
            16,
            ParsedOp::StableStringUpvaluePreload {
                upvalue_slot: 0,
                local_slot: 7,
            },
        ),
        (22, ParsedOp::LoadLocal(7)),
        (25, ParsedOp::Dup),
        (26, ParsedOp::DeadMethodPlaceholder),
        (29, ParsedOp::LoadLocal(3)),
        (32, ParsedOp::LoadLocal(0)),
        (
            35,
            ParsedOp::CallObjectMethod2MixedObjRet {
                prop_idx: substr_idx,
            },
        ),
        (37, ParsedOp::InitLocal(4)),
        (
            40,
            ParsedOp::HostNativeMapStringKeyIncrement {
                receiver_slot: 1,
                key_slot: 4,
            },
        ),
        (82, ParsedOp::LoadLocal(3)),
        (85, ParsedOp::ResetLocalCellNop),
        (88, ParsedOp::StoreLocal(3)),
        (91, ParsedOp::LoadLocal(3)),
        (94, ParsedOp::ToNumeric),
        (95, ParsedOp::Dup),
        (96, ParsedOp::StoreLocal(5)),
        (99, ParsedOp::Inc),
        (100, ParsedOp::StoreLocal(6)),
        (103, ParsedOp::Pop),
        (104, ParsedOp::LoadLocal(5)),
        (107, ParsedOp::StoreLocal(3)),
        (110, ParsedOp::Nop),
        (111, ParsedOp::Jump(0)),
    ];

    let contract = countframes_batch_continuation_contract(&parsed, 8, 1, 7, 3, 0)
        .expect("countFrames loop shell should publish a continuation contract");

    assert_eq!(contract.receiver_slot, 1);
    assert_eq!(contract.source_slot, 7);
    assert_eq!(contract.induction_slot, 3);
    assert_eq!(contract.bound_slot, 2);
    assert_eq!(contract.count_slot, 0);
    assert_eq!(contract.header_idx, 0);
    assert_eq!(contract.header_pc, 0);
    assert_eq!(contract.fused_idx, 8);
    assert_eq!(contract.induction_update_idx, 14);
    assert_eq!(contract.backedge_idx, 27);
    assert_eq!(contract.backedge_target_pc, 0);
    assert_eq!(contract.exit_pc, 118);

    let route = countframes_batch_continuation_consumer_route(&contract);
    assert_eq!(
        route.first_missing,
        "generated-induction-storeback-and-mid-batch-deopt-consumer"
    );
    assert_eq!(
        route.next_pipeline,
        "P-LEJIT-KNUCLEOTIDE-COUNTFRAMES-BATCHED-MAP-SUBSTR-CONSUMER-2026-10-02"
    );
    assert_eq!(route.parsed_op, "HostNativeMapSubstrKeyIncrementBatch");
    assert_eq!(
        route.helper_symbol,
        "jit_host_map_substr_key_increment_batch"
    );
    assert_eq!(
        route.helper_status_contract,
        "nonnegative-completed-iterations-negative-mid-batch-deopt"
    );
    assert_eq!(route.receiver_slot, 1);
    assert_eq!(route.source_slot, 7);
    assert_eq!(route.induction_slot, 3);
    assert_eq!(route.bound_slot, 2);
    assert_eq!(route.count_slot, 0);
    assert!(route.requires_batched_helper_abi);
    assert!(route.requires_induction_storeback);
    assert!(route.requires_exit_branch_transport);
    assert!(route.requires_mid_batch_deopt_resume);

    let lowering = countframes_batch_lowering_consumer_contract(&contract);
    assert_eq!(
        lowering.first_missing,
        "generated-status-storeback-branch-deopt-lowering"
    );
    assert_eq!(
        lowering.next_pipeline,
        "P-LEJIT-KNUCLEOTIDE-COUNTFRAMES-BATCHED-MAP-SUBSTR-CONSUMER-2026-10-02"
    );
    assert_eq!(lowering.parsed_op, "HostNativeMapSubstrKeyIncrementBatch");
    assert_eq!(
        lowering.helper_ref_field,
        "host_map_substr_key_increment_batch_ref"
    );
    assert_eq!(
        lowering.helper_call_abi,
        "jit_host_map_substr_key_increment_batch(receiver, source, start, count, bound) -> i64"
    );
    assert_eq!(lowering.status_result_domain, "StatusI64");
    assert_eq!(
        lowering.status_nonnegative_meaning,
        "completed-iteration-count"
    );
    assert_eq!(
        lowering.status_negative_meaning,
        "mid-batch-deopt-or-helper-refusal"
    );
    assert_eq!(lowering.receiver_slot, 1);
    assert_eq!(lowering.source_slot, 7);
    assert_eq!(lowering.induction_slot, 3);
    assert_eq!(lowering.bound_slot, 2);
    assert_eq!(lowering.count_slot, 0);
    assert!(lowering.requires_status_to_induction_storeback);
    assert!(lowering.requires_backedge_target_transport);
    assert!(lowering.requires_exit_target_transport);
    assert!(lowering.requires_negative_status_deopt_resume);
    assert!(!lowering.default_hot_admitted);

    let key_domain = countframes_generated_key_domain_carrier_contract(&contract);
    assert_eq!(
        key_domain.first_missing,
        "generated-loop-call-boundary-amortization-contract"
    );
    assert_eq!(
        key_domain.next_pipeline,
        "P-LEJIT-KNUCLEOTIDE-GENERATED-LOOP-CALL-BOUNDARY-AMORTIZATION-2026-10-03"
    );
    assert_eq!(
        key_domain.helper_abi,
        "jit_host_map_storage_slice_key_increment(receiver_or_storage, source_root, key_ptr, key_len) -> i64"
    );
    assert_eq!(
        key_domain.helper_symbol,
        "jit_host_map_storage_slice_key_increment"
    );
    assert_eq!(key_domain.source_slot, 7);
    assert_eq!(key_domain.count_slot, 0);
    assert_eq!(key_domain.induction_slot, 3);
    assert_eq!(key_domain.bound_slot, 2);
    assert!(key_domain.publishes_source_payload_once);
    assert!(key_domain.publishes_count_once);
    assert!(key_domain.requires_count_integer_carrier);
    assert!(key_domain.requires_ascii_len_fact);
    assert!(key_domain.requires_generated_range_lowering);
    assert!(key_domain.requires_generated_key_carrier);
    assert!(key_domain.requires_key_ptr_len_payload);
    assert!(key_domain.requires_source_rooting_payload);
    assert!(key_domain.requires_storage_payload_or_receiver_identity);
    assert!(key_domain.requires_negative_status_deopt);
    assert!(!key_domain.default_hot_admitted);

    let helper_status = countframes_map_storage_slice_helper_status_contract(&contract);
    assert_eq!(
        helper_status.first_missing,
        "generated-loop-call-boundary-amortization-contract"
    );
    assert_eq!(
        helper_status.next_pipeline,
        "P-LEJIT-KNUCLEOTIDE-GENERATED-LOOP-CALL-BOUNDARY-AMORTIZATION-2026-10-03"
    );
    assert_eq!(
        helper_status.helper_symbol,
        "jit_host_map_storage_slice_key_increment"
    );
    assert_eq!(
        helper_status.lowering_arm,
        "translator::HostNativeMapSubstrKeyIncrement"
    );
    assert_eq!(
        helper_status.source_root_payload,
        "owned-string-result-source-root"
    );
    assert_eq!(helper_status.key_payload, "generated-key-ptr-len");
    assert_eq!(
        helper_status.storage_payload,
        "map-storage-identity-or-receiver"
    );
    assert_eq!(helper_status.nonnegative_status, "zero-success");
    assert_eq!(
        helper_status.negative_status,
        "helper-refusal-or-rooting-range-storage-update-deopt"
    );
    assert_eq!(
        helper_status.deopt_contract,
        "negative-status-stackless-reexecute-current-pc"
    );
    assert_eq!(helper_status.receiver_slot, 1);
    assert_eq!(helper_status.source_slot, 7);
    assert_eq!(helper_status.induction_slot, 3);
    assert_eq!(helper_status.bound_slot, 2);
    assert_eq!(helper_status.count_slot, 0);
    assert!(helper_status.helper_body_status_split_published);
    assert!(helper_status.generated_negative_status_deopt_emitted);
    assert!(helper_status.source_rooting_payload_published);
    assert!(helper_status.requires_helper_call_amortization);
    assert!(!helper_status.default_hot_admitted);

    let call_boundary = countframes_call_boundary_amortization_contract(&contract);
    assert_eq!(
        call_boundary.first_missing,
        "generated-loop-call-boundary-amortization-contract"
    );
    assert_eq!(
        call_boundary.next_pipeline,
        "P-LEJIT-KNUCLEOTIDE-GENERATED-LOOP-CALL-BOUNDARY-AMORTIZATION-2026-10-03"
    );
    assert_eq!(
        call_boundary.rejected_shape,
        "whole-countframes-runtime-batch-helper"
    );
    assert_eq!(
        call_boundary.required_shape,
        "generated-loop-body-with-bounded-storage-helper-crossing"
    );
    assert_eq!(call_boundary.receiver_slot, 1);
    assert_eq!(call_boundary.source_slot, 7);
    assert_eq!(call_boundary.induction_slot, 3);
    assert_eq!(call_boundary.bound_slot, 2);
    assert_eq!(call_boundary.count_slot, 0);
    assert!(call_boundary.requires_generated_loop_body_ownership);
    assert!(call_boundary.requires_storage_identity_carrier);
    assert!(call_boundary.requires_source_count_ascii_carrier);
    assert!(call_boundary.requires_bounded_helper_crossing);
    assert!(call_boundary.requires_negative_status_deopt);
    assert!(!call_boundary.default_hot_admitted);

    let bounded_crossing = countframes_generated_loop_bounded_storage_crossing_contract(&contract);
    assert_eq!(
        bounded_crossing.first_missing,
        "source-count-ascii-storage-frame-carrier"
    );
    assert_eq!(
        bounded_crossing.next_pipeline,
        "P-LEJIT-KNUCLEOTIDE-SOURCE-COUNT-ASCII-STORAGE-FRAME-CARRIER-2026-10-03"
    );
    assert_eq!(
        bounded_crossing.required_shape,
        "generated-loop-body-with-bounded-storage-helper-crossing"
    );
    assert_eq!(
        bounded_crossing.helper_symbol,
        "jit_host_map_storage_slice_key_increment"
    );
    assert_eq!(
        bounded_crossing.helper_abi,
        "jit_host_map_storage_slice_key_increment(storage_identity, source_root, key_ptr, key_len) -> i64"
    );
    assert_eq!(
        bounded_crossing.status_contract,
        "nonnegative-count-negative-deopt-status"
    );
    assert_eq!(bounded_crossing.receiver_slot, 1);
    assert_eq!(bounded_crossing.source_slot, 7);
    assert_eq!(bounded_crossing.induction_slot, 3);
    assert_eq!(bounded_crossing.bound_slot, 2);
    assert_eq!(bounded_crossing.count_slot, 0);
    assert!(bounded_crossing.requires_source_payload_once);
    assert!(bounded_crossing.requires_count_integer_once);
    assert!(bounded_crossing.requires_ascii_len_once);
    assert!(bounded_crossing.requires_storage_identity_once);
    assert!(bounded_crossing.requires_generated_range_lowering);
    assert!(bounded_crossing.requires_generated_key_ptr_len_payload);
    assert!(bounded_crossing.requires_bounded_helper_crossing);
    assert!(bounded_crossing.requires_negative_status_deopt);
    assert!(!bounded_crossing.default_hot_admitted);

    let frame_carrier = countframes_source_count_ascii_storage_frame_carrier_contract(&contract);
    assert_eq!(
        frame_carrier.first_missing,
        "generated-loop-carrier-consumer-lowering"
    );
    assert_eq!(
        frame_carrier.next_pipeline,
        "P-LEJIT-KNUCLEOTIDE-SOURCE-COUNT-ASCII-STORAGE-FRAME-CARRIER-2026-10-03"
    );
    assert_eq!(
        frame_carrier.carrier_shape,
        "source-count-ascii-storage-frame-carrier"
    );
    assert_eq!(
        frame_carrier.consumer_shape,
        "generated-loop-body-with-bounded-storage-helper-crossing"
    );
    assert_eq!(
        frame_carrier.source_payload,
        "owned-string-result-source-root"
    );
    assert_eq!(frame_carrier.count_payload, "safe-i64-count");
    assert_eq!(frame_carrier.ascii_len_payload, "owned-string-ascii-len");
    assert_eq!(
        frame_carrier.storage_payload,
        "map-storage-identity-or-receiver"
    );
    assert_eq!(frame_carrier.receiver_slot, 1);
    assert_eq!(frame_carrier.source_slot, 7);
    assert_eq!(frame_carrier.induction_slot, 3);
    assert_eq!(frame_carrier.bound_slot, 2);
    assert_eq!(frame_carrier.count_slot, 0);
    assert!(frame_carrier.source_payload_published_once);
    assert!(frame_carrier.count_integer_published_once);
    assert!(frame_carrier.ascii_len_published_once);
    assert!(frame_carrier.storage_identity_published_once);
    assert!(frame_carrier.generated_loop_consumes_carrier);
    assert!(frame_carrier.helper_crossing_uses_carrier);
    assert!(frame_carrier.negative_status_deopts);
    assert!(!frame_carrier.default_hot_admitted);

    let carrier_consumer = countframes_generated_loop_carrier_consumer_lowering_contract(&contract);
    assert_eq!(
        carrier_consumer.first_missing,
        "compiled-entry-install-gate-before-carrier-consumer-execution"
    );
    assert_eq!(
        carrier_consumer.next_pipeline,
        "P-LEJIT-KNUCLEOTIDE-SOURCE-COUNT-ASCII-STORAGE-FRAME-CARRIER-2026-10-03"
    );
    assert_eq!(
        carrier_consumer.parsed_op,
        "HostNativeMapSubstrKeyIncrement"
    );
    assert_eq!(
        carrier_consumer.lowering_arm,
        "translator::HostNativeMapSubstrKeyIncrement"
    );
    assert_eq!(
        carrier_consumer.carrier_shape,
        "source-count-ascii-storage-frame-carrier"
    );
    assert_eq!(
        carrier_consumer.helper_symbol,
        "jit_host_map_storage_slice_key_increment"
    );
    assert_eq!(
        carrier_consumer.deopt_contract,
        "negative-status-stackless-reexecute-current-pc"
    );
    assert_eq!(carrier_consumer.receiver_slot, 1);
    assert_eq!(carrier_consumer.source_slot, 7);
    assert_eq!(carrier_consumer.induction_slot, 3);
    assert_eq!(carrier_consumer.bound_slot, 2);
    assert_eq!(carrier_consumer.count_slot, 0);
    assert!(carrier_consumer.consumes_source_payload);
    assert!(carrier_consumer.consumes_count_integer);
    assert!(carrier_consumer.consumes_ascii_len);
    assert!(carrier_consumer.consumes_storage_identity);
    assert!(carrier_consumer.emits_generated_key_ptr_len);
    assert!(carrier_consumer.emits_bounded_helper_call);
    assert!(carrier_consumer.emits_negative_status_deopt);
    assert_eq!(
        carrier_consumer.execution_witness_flag,
        "CRUFT_LEJIT_KNUCLEOTIDE_CARRIER_CONSUMER_EXECUTION_WITNESS"
    );
    assert!(!carrier_consumer.default_hot_admitted);
}

#[test]
fn knucleotide_countframes_batch_continuation_contract_rejects_missing_backedge() {
    let mut constants = ConstantsPool::new();
    let substr_idx = constants.intern(Constant::String("substr".to_string()));
    let parsed = vec![
        (0, ParsedOp::LoadLocal(3)),
        (3, ParsedOp::LoadLocal(2)),
        (6, ParsedOp::Lt),
        (7, ParsedOp::JumpIfFalse(118)),
        (
            16,
            ParsedOp::StableStringUpvaluePreload {
                upvalue_slot: 0,
                local_slot: 7,
            },
        ),
        (22, ParsedOp::LoadLocal(7)),
        (25, ParsedOp::Dup),
        (26, ParsedOp::DeadMethodPlaceholder),
        (29, ParsedOp::LoadLocal(3)),
        (32, ParsedOp::LoadLocal(0)),
        (
            35,
            ParsedOp::CallObjectMethod2MixedObjRet {
                prop_idx: substr_idx,
            },
        ),
        (37, ParsedOp::InitLocal(4)),
        (
            40,
            ParsedOp::HostNativeMapStringKeyIncrement {
                receiver_slot: 1,
                key_slot: 4,
            },
        ),
        (82, ParsedOp::LoadLocal(3)),
        (85, ParsedOp::ResetLocalCellNop),
        (88, ParsedOp::StoreLocal(3)),
        (91, ParsedOp::LoadLocal(3)),
        (94, ParsedOp::ToNumeric),
        (95, ParsedOp::Dup),
    ];

    assert_eq!(
        countframes_batch_continuation_contract(&parsed, 8, 1, 7, 3, 0),
        None
    );
}

#[test]
fn knucleotide_countframes_batch_parsed_op_declares_status_consumer_shape() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(3)),
        (3, ParsedOp::LoadLocal(0)),
        (
            6,
            ParsedOp::HostNativeMapSubstrKeyIncrementBatch {
                receiver_slot: 1,
                source_slot: 7,
                induction_slot: 3,
                bound_slot: 2,
                count_slot: 0,
                backedge_target_pc: 0,
                exit_pc: 118,
                substr_prop_idx: 66,
            },
        ),
        (9, ParsedOp::Pop),
        (10, ParsedOp::ReturnUndef),
    ];

    let result = super::admission_sim::simulate_expr_stack(&parsed);
    assert!(
        result.is_some(),
        "batch substr helper parsed op should have the same start/count stack shape as the single-substr status helper"
    );
    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::HostNativeMapSubstrKeyIncrementBatch {
                receiver_slot: 1,
                source_slot: 7,
                induction_slot: 3,
                bound_slot: 2,
                count_slot: 0,
                backedge_target_pc: 0,
                exit_pc: 118,
                substr_prop_idx: 66,
            }
        )),
        "batch parsed op should publish receiver/source/bound/substr fields"
    );
}

#[test]
fn knucleotide_countframes_rewrite_selects_batch_carrier_when_loop_shell_is_visible() {
    let mut constants = ConstantsPool::new();
    let substr_idx = constants.intern(Constant::String("substr".to_string()));
    let mut parsed = vec![
        (0, ParsedOp::LoadLocal(3)),
        (3, ParsedOp::LoadLocal(2)),
        (6, ParsedOp::Lt),
        (7, ParsedOp::JumpIfFalse(118)),
        (12, ParsedOp::TdzSeedLocal(4)),
        (
            16,
            ParsedOp::StableStringUpvaluePreload {
                upvalue_slot: 0,
                local_slot: 7,
            },
        ),
        (22, ParsedOp::LoadLocal(7)),
        (25, ParsedOp::Dup),
        (26, ParsedOp::DeadMethodPlaceholder),
        (29, ParsedOp::LoadLocal(3)),
        (32, ParsedOp::LoadLocal(0)),
        (
            35,
            ParsedOp::CallObjectMethod2MixedObjRet {
                prop_idx: substr_idx,
            },
        ),
        (37, ParsedOp::InitLocal(4)),
        (
            40,
            ParsedOp::HostNativeMapStringKeyIncrement {
                receiver_slot: 1,
                key_slot: 4,
            },
        ),
        (82, ParsedOp::LoadLocal(3)),
        (85, ParsedOp::ResetLocalCellNop),
        (88, ParsedOp::StoreLocal(3)),
        (91, ParsedOp::LoadLocal(3)),
        (94, ParsedOp::ToNumeric),
        (95, ParsedOp::Dup),
        (96, ParsedOp::StoreLocal(5)),
        (99, ParsedOp::Inc),
        (100, ParsedOp::StoreLocal(6)),
        (103, ParsedOp::Pop),
        (104, ParsedOp::LoadLocal(5)),
        (107, ParsedOp::StoreLocal(3)),
        (110, ParsedOp::Nop),
        (111, ParsedOp::Jump(0)),
    ];

    unsafe {
        std::env::set_var(
            "CRUFT_LEJIT_KNUCLEOTIDE_COUNTFRAMES_BATCH_CARRIER_SELECT",
            "1",
        );
    }
    super::admission_rewrite::rewrite_map_string_key_count_increment(&mut parsed, &constants);
    unsafe {
        std::env::remove_var("CRUFT_LEJIT_KNUCLEOTIDE_COUNTFRAMES_BATCH_CARRIER_SELECT");
    }

    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::HostNativeMapSubstrKeyIncrementBatch {
                receiver_slot: 1,
                source_slot: 7,
                induction_slot: 3,
                bound_slot: 2,
                count_slot: 0,
                backedge_target_pc: 0,
                exit_pc: 118,
                substr_prop_idx
            } if *substr_prop_idx == substr_idx
        )),
        "countFrames loop-shell rewrite should select the batch carrier, got {parsed:?}"
    );
    assert!(
        !parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::HostNativeMapSubstrKeyIncrement { .. })),
        "countFrames loop-shell rewrite should not fall back to the single-substr carrier"
    );
}

#[test]
fn node_api_date_now_global_tailcall_is_not_admitted_as_numeric_host_method() {
    let mut constants = ConstantsPool::new();
    let date_idx = constants.intern(Constant::String("Date".to_string()));
    let now_idx = constants.intern(Constant::String("now".to_string()));
    let locals = Vec::new();
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadGlobal);
    encode_u16(&mut bc, date_idx);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, now_idx);
    encode_op(&mut bc, Op::TailCallMethod);
    encode_u8(&mut bc, 0);
    encode_op(&mut bc, Op::Return);

    let err = parse_bytecode(&bc, &constants, &locals)
        .expect_err("Date.now must not be admitted as a numeric host method");
    assert!(
        err.contains("TailCallMethod")
            || err.contains("CallMethod")
            || err.contains("unsupported")
            || err.contains("host method"),
        "unexpected Date.now refusal reason: {err}"
    );
}

#[test]
fn entry_this_finishtoken_tailcall_lowers_to_void_method() {
    let mut constants = ConstantsPool::new();
    let finish_token_idx = constants.intern(Constant::String("finishToken".to_string()));
    let locals = (0..2)
        .map(|i| LocalDescriptor {
            name: format!("local{i}"),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        })
        .collect::<Vec<_>>();
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::PushThis);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, finish_token_idx);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::TailCallMethod);
    encode_u8(&mut bc, 2);
    encode_op(&mut bc, Op::Return);

    let parsed = with_entry_this_object_payload_policy(|| parse_bytecode(&bc, &constants, &locals))
        .expect("entry-this finishToken tailcall should be admitted");
    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::CallObjectMethod2MixedVoid { prop_idx } if *prop_idx == finish_token_idx
        )),
        "expected finishToken tailcall to lower as side-effect void method, got {parsed:?}"
    );

    let mut proto = osr_proto_with_locals(bc, 0);
    proto.constants = constants;
    proto.locals = locals;
    with_entry_this_object_payload_policy(|| compile_function(&proto))
        .expect("entry-this finishToken tailcall body should compile");
}

#[test]
fn node_api_buffer_bytelength_lowers_to_numeric_host_method1() {
    let mut constants = ConstantsPool::new();
    let buffer_idx = constants.intern(Constant::String("Buffer".to_string()));
    let byte_length_idx = constants.intern(Constant::String("byteLength".to_string()));
    let locals = Vec::new();
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadGlobal);
    encode_u16(&mut bc, buffer_idx);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, byte_length_idx);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 7);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Return);

    let parsed = parse_bytecode(&bc, &constants, &locals)
        .expect("Buffer.byteLength arity-1 numeric host method should be admitted");
    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::HostGlobalObject {
                name_idx,
                object_kind: crate::ic_table::HostGlobalObjectKind::Buffer,
                consumes_receiver: false
            } if *name_idx == buffer_idx
        )),
        "expected direct Buffer host-global fact, got {parsed:?}"
    );
    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::HostNativeMethod1NumRet { prop_idx } if *prop_idx == byte_length_idx
        )),
        "expected Buffer.byteLength numeric arity-1 host method bridge, got {parsed:?}"
    );

    let mut proto = osr_proto_with_locals(bc, 0);
    proto.constants = constants;
    compile_function(&proto).expect("Buffer.byteLength method body should compile");
}

#[test]
fn node_api_path_is_absolute_script_global_alias_keeps_generic_receiver_guard() {
    let mut constants = ConstantsPool::new();
    let path_idx = constants.intern(Constant::String("P".to_string()));
    let is_absolute_idx = constants.intern(Constant::String("isAbsolute".to_string()));
    let path_arg_idx = constants.intern(Constant::String("/alpha/beta.txt".to_string()));
    let locals = vec![LocalDescriptor {
        name: "P".to_string(),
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
    encode_u16(&mut bc, is_absolute_idx);
    encode_op(&mut bc, Op::PushConst);
    encode_u16(&mut bc, path_arg_idx);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Return);

    let parsed = parse_bytecode(&bc, &constants, &locals)
        .expect("path.isAbsolute script-global alias should be admitted");
    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::CallObjectMethod1MixedObjRet { prop_idx } if *prop_idx == is_absolute_idx
        )),
        "expected mutable path alias to retain the generic object-method guard, got {parsed:?}"
    );

    let mut proto = osr_proto_with_locals(bc, 1);
    proto.constants = constants;
    proto.locals[0] = locals[0].clone();
    compile_function_osr(&proto).expect("path.isAbsolute mutable-alias method body should compile");
}

#[test]
fn node_api_buffer_from_lowers_to_object_host_method1() {
    let mut constants = ConstantsPool::new();
    let buffer_idx = constants.intern(Constant::String("Buffer".to_string()));
    let from_idx = constants.intern(Constant::String("from".to_string()));
    let locals = Vec::new();
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadGlobal);
    encode_u16(&mut bc, buffer_idx);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, from_idx);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 7);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Return);

    let parsed = parse_bytecode(&bc, &constants, &locals)
        .expect("Buffer.from arity-1 object host method should be admitted");
    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::HostNativeMethod1ObjRet {
                receiver_slot: 0,
                prop_idx,
                object_kind: crate::ic_table::HostNativeObjectKind::Buffer
            } if *prop_idx == from_idx
        )),
        "expected Buffer.from object-return host method bridge, got {parsed:?}"
    );

    let mut proto = osr_proto_with_locals(bc, 0);
    proto.constants = constants;
    compile_function(&proto).expect("Buffer.from arity-1 method body should compile");
}

#[test]
fn node_api_buffer_namespace_upvalue_preload_admits_alloc_alias() {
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
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 0);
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

    let mut stable_host_globals = std::collections::HashMap::new();
    stable_host_globals.insert(0, crate::ic_table::HostGlobalObjectKind::Buffer);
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
    .expect("captured Buffer alias should admit Buffer.alloc host method");
    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::StableHostGlobalObjectPreload {
                upvalue_slot: 0,
                local_slot: 0,
                object_kind: crate::ic_table::HostGlobalObjectKind::Buffer
            }
        )),
        "expected stable Buffer host-global preload, got {parsed:?}"
    );
    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::HostNativeMethod1ObjRet {
                prop_idx,
                object_kind: crate::ic_table::HostNativeObjectKind::Buffer,
                ..
            } if *prop_idx == alloc_idx
        )),
        "expected Buffer.alloc object-return host method bridge, got {parsed:?}"
    );

    let mut proto = osr_proto_with_locals(bc, 1);
    proto.constants = constants;
    proto.locals = locals;
    proto.upvalues.push(UpvalueDescriptor {
        source: rusty_js_bytecode::UpvalueSource::Local(0),
        name: "B".to_string(),
        is_fn_self_name: false,
    });
    let err = compile_function_with_stable_host_global_preloads(
            &proto,
            &[StableHostGlobalObjectPreloadSpec {
                local_slot: 0,
                object_payload: 601,
                object_kind: crate::ic_table::HostGlobalObjectKind::Buffer,
            }],
        )
        .expect_err("captured Buffer.alloc object-return OSR bridge must stay mouth-gated until value-return transport is proven");
    assert!(
        err.contains("object-domain return requires value-return transport"),
        "unexpected compile error: {err}"
    );
}

#[test]
fn node_api_buffer_namespace_local_alias_keeps_generic_receiver_guard() {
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

    let parsed = parse_bytecode(&bc, &constants, &locals)
        .expect("module-local Buffer alias B.alloc should use host method bridge");
    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::CallObjectMethod1MixedObjRet { prop_idx } if *prop_idx == alloc_idx
        )),
        "expected mutable local Buffer alias to retain generic object-method guard, got {parsed:?}"
    );

    let mut proto = osr_proto_with_locals(bc, 1);
    proto.constants = constants;
    proto.locals = locals;
    compile_function_osr(&proto).expect("guarded module-local Buffer alias body should compile");
}

#[test]
fn node_api_buffer_from_to_string_lowers_to_object_method1_string() {
    let mut constants = ConstantsPool::new();
    let buffer_idx = constants.intern(Constant::String("Buffer".to_string()));
    let from_idx = constants.intern(Constant::String("from".to_string()));
    let to_string_idx = constants.intern(Constant::String("toString".to_string()));
    let locals = Vec::new();
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadGlobal);
    encode_u16(&mut bc, buffer_idx);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, from_idx);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 7);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, to_string_idx);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 7);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Return);

    let parsed = parse_bytecode(&bc, &constants, &locals)
        .expect("Buffer.from(...).toString('hex') should be admitted");
    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::HostNativeObjectMethod1String {
                prop_idx,
                object_kind: crate::ic_table::HostNativeObjectKind::Buffer
            } if *prop_idx == to_string_idx
        )),
        "expected Buffer toString arity-1 string host object method bridge, got {parsed:?}"
    );

    let mut proto = osr_proto_with_locals(bc, 0);
    proto.constants = constants;
    compile_function(&proto).expect("Buffer.from toString arity-1 body should compile");
}

#[test]
fn node_api_buffer_from_lowers_to_object_host_method2() {
    let mut constants = ConstantsPool::new();
    let buffer_idx = constants.intern(Constant::String("Buffer".to_string()));
    let from_idx = constants.intern(Constant::String("from".to_string()));
    let length_idx = constants.intern(Constant::String("length".to_string()));
    let locals = Vec::new();
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadGlobal);
    encode_u16(&mut bc, buffer_idx);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, from_idx);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 7);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 8);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 2);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, length_idx);
    encode_op(&mut bc, Op::Return);

    let parsed = parse_bytecode(&bc, &constants, &locals)
        .expect("Buffer.from arity-2 object host method should be admitted");
    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::HostNativeMethod2ObjRet {
                receiver_slot: 0,
                prop_idx,
                object_kind: crate::ic_table::HostNativeObjectKind::Buffer
            } if *prop_idx == from_idx
        )),
        "expected Buffer.from arity-2 object-return host method bridge, got {parsed:?}"
    );
    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::HostNativeObjectProp {
                prop_idx,
                object_kind: crate::ic_table::HostNativeObjectKind::Buffer
            } if *prop_idx == length_idx
        )),
        "expected Buffer.from(...).length host object property bridge, got {parsed:?}"
    );

    let mut proto = osr_proto_with_locals(bc, 0);
    proto.constants = constants;
    compile_function(&proto).expect("Buffer.from arity-2 length body should compile");
}

#[test]
fn node_api_buffer_from_buffer_property_lowers_to_object_payload() {
    let mut constants = ConstantsPool::new();
    let buffer_idx = constants.intern(Constant::String("Buffer".to_string()));
    let from_idx = constants.intern(Constant::String("from".to_string()));
    let buffer_prop_idx = constants.intern(Constant::String("buffer".to_string()));
    let locals = Vec::new();
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadGlobal);
    encode_u16(&mut bc, buffer_idx);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, from_idx);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 7);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 8);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 2);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, buffer_prop_idx);
    encode_op(&mut bc, Op::Return);

    let parsed = parse_bytecode(&bc, &constants, &locals)
        .expect("Buffer.from(...).buffer should parse as host-native object property");
    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::HostNativeObjectProp {
                prop_idx,
                object_kind: crate::ic_table::HostNativeObjectKind::Buffer
            } if *prop_idx == buffer_prop_idx
        )),
        "expected Buffer.from(...).buffer host object property bridge, got {parsed:?}"
    );

    let mut proto = osr_proto_with_locals(bc, 0);
    proto.constants = constants;
    compile_function(&proto)
        .expect("Buffer .buffer should retry through mixed-domain value-return transport");
}

#[test]
fn node_api_buffer_from_byte_offset_property_lowers_to_number() {
    let mut constants = ConstantsPool::new();
    let buffer_idx = constants.intern(Constant::String("Buffer".to_string()));
    let from_idx = constants.intern(Constant::String("from".to_string()));
    let byte_offset_idx = constants.intern(Constant::String("byteOffset".to_string()));
    let locals = Vec::new();
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadGlobal);
    encode_u16(&mut bc, buffer_idx);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, from_idx);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 7);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 8);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 2);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, byte_offset_idx);
    encode_op(&mut bc, Op::Return);

    let parsed = parse_bytecode(&bc, &constants, &locals)
        .expect("Buffer.from(...).byteOffset should parse as numeric host-native object property");
    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::HostNativeObjectProp {
                prop_idx,
                object_kind: crate::ic_table::HostNativeObjectKind::Buffer
            } if *prop_idx == byte_offset_idx
        )),
        "expected Buffer.from(...).byteOffset host object property bridge, got {parsed:?}"
    );

    let mut proto = osr_proto_with_locals(bc, 0);
    proto.constants = constants;
    compile_function(&proto).expect("Buffer.from(...).byteOffset numeric property should compile");
}
