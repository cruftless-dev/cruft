
use super::lejit_osr_invoke_payload::{
    osr_call_tagged_runtime_payload_with_roots, osr_commit_tagged_payload_deopt_to_frame,
    osr_execute_tagged_numeric_storeback_normal_return,
    osr_execute_tagged_zero_storeback_normal_return, osr_materialize_tagged_payload_deopt,
    osr_materialize_tagged_payload_side_exit, osr_materialize_tagged_runtime_payload_side_exit,
    osr_prepare_tagged_payload_side_exit_resume,
    osr_prepare_tagged_runtime_payload_side_exit_resume, osr_retained_typed_payload_from_snapshot,
    osr_tagged_entry_compile_admission, osr_tagged_normal_return_admission,
    osr_tagged_numeric_storeback_commit_plan, osr_tagged_payload_side_exit_domain_map,
    osr_tagged_payload_side_exit_source_resume_pc, osr_tagged_runtime_payload_side_exit_domain_map,
    osr_tagged_typed_storeback_commit_plan, osr_tagged_typed_storeback_plan,
    osr_tagged_zero_storeback_normal_return_admission, osr_typed_runtime_payload_snapshot_admitted,
    OsrTaggedRuntimePayloadCallOutcome,
};
use super::*;

static TAGGED_RUNTIME_PAYLOAD_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn owned_string_push_status_commits_once_and_refuses_invalid_handle_precommit() {
    let mut rt = Runtime::new();
    let destination = rt.alloc_object(crate::value::Object::new_array());
    rt.obj_mut(destination).array_dense = true;
    let mut owned = OsrOwnedStringResults::default();
    let handle = owned.push(Rc::new(crate::value::JsString::from(String::from("x"))));

    rusty_js_jit::set_current_runtime(&mut rt as *mut Runtime as usize);
    set_current_osr_owned_string_results(&mut owned);
    let committed = super::runtime_array_push1_owned_string_status(destination.0 as i64, handle);
    let refused = super::runtime_array_push1_owned_string_status(destination.0 as i64, f64::NAN);
    clear_current_osr_owned_string_results();
    rusty_js_jit::set_current_runtime(0);

    assert_eq!(committed, 0, "success must report one committed append");
    assert_ne!(refused, 0, "invalid handles must be pre-commit failures");
    let destination = rt.obj(destination);
    assert_eq!(destination.array_store_len(), 1);
    assert!(matches!(destination.array_store_get(0), Value::String(s) if s.as_str() == "x"));
}

#[test]
fn entry_string_return_token_is_distinct_and_one_shot() {
    let mut owned = OsrOwnedStringResults::default();
    let scratch = owned.push(Rc::new(crate::value::JsString::from(String::from("final"))));
    let final_token = owned
        .finalize_entry_return(scratch)
        .expect("live scratch string should mint a final token");

    assert_eq!(extract_boxed_tag(scratch) as u64, VD_TAG_OSR_STRING_RESULT);
    assert_eq!(
        extract_boxed_tag(final_token) as u64,
        super::lejit_value_domain::VD_TAG_ENTRY_STRING_RETURN
    );
    assert_eq!(owned.take_entry_return(scratch), None);
    assert_eq!(
        owned.take_entry_return(final_token),
        Some(Value::String(Rc::new(crate::value::JsString::from(
            String::from("final")
        ))))
    );
    assert_eq!(owned.take_entry_return(final_token), None);
    assert!(matches!(owned.peek(scratch), Some(Value::String(_))));
}

#[test]
fn mixed_string_payload_roots_aliased_snapshot_entries_independently() {
    let shared = Rc::new(crate::value::JsString::from(String::from("payload")));
    let weak = Rc::downgrade(&shared);
    let snapshot = vec![Value::String(shared.clone()), Value::String(shared.clone())];
    let mut owned = OsrOwnedStringResults::default();
    let payload = osr_mixed_i64_payload_from_snapshot(
        &[0, 1],
        &[],
        &[],
        &[0, 1],
        &snapshot,
        |_| None,
        |_| None,
        |_| None,
        &mut owned,
        false,
    )
    .expect("string payload should be rooted");
    drop(snapshot);
    drop(shared);
    assert!(weak.upgrade().is_some());
    let first = f64::from_bits(payload[0] as u64);
    let second = f64::from_bits(payload[1] as u64);
    assert_ne!(first.to_bits(), second.to_bits());
    let mut scope = osr_owned_string_result_scope(&mut owned);
    assert_eq!(super::runtime_owned_string_result_len(first), 7.0);
    assert_eq!(super::runtime_owned_string_result_len(second), 7.0);
    assert!(owned.take_rc(first).is_some());
    assert_eq!(super::runtime_owned_string_result_len(second), 7.0);
    scope.clear_current();
    drop(owned);
    assert!(weak.upgrade().is_none());
}

#[test]
fn retained_typed_payload_carrier_retains_typed_nonnumeric_values() {
    use rusty_js_jit::{OsrRuntimePayloadKind, OsrRuntimePayloadSlot};

    let string = Rc::new(crate::value::JsString::from(String::from("payload")));
    let weak = Rc::downgrade(&string);
    let snapshot = vec![
        Value::String(string.clone()),
        Value::Object(rusty_js_gc::ObjectId(41)),
        Value::Number(7.5),
    ];
    let mut owned = OsrOwnedStringResults::default();
    let carrier = osr_retained_typed_payload_from_snapshot(
        &[
            OsrRuntimePayloadSlot {
                slot: 0,
                kind: OsrRuntimePayloadKind::String,
            },
            OsrRuntimePayloadSlot {
                slot: 1,
                kind: OsrRuntimePayloadKind::ObjectIdentity,
            },
            OsrRuntimePayloadSlot {
                slot: 2,
                kind: OsrRuntimePayloadKind::NumericF64,
            },
        ],
        &snapshot,
        &mut owned,
    )
    .expect("typed packet should materialize");
    drop(snapshot);
    drop(string);

    assert_eq!(carrier.typed_slots.len(), 3);
    assert_eq!(carrier.f64_payload[2], 7.5);
    assert_eq!(carrier.raw_i64_payload[1], 41);
    assert!(matches!(
        carrier.root_values(),
        [Value::String(_), Value::Object(_)]
    ));
    assert!(
        super::lejit_osr_invoke_payload::osr_tagged_vector_abi_matches_carrier(
            &rusty_js_jit::OsrTaggedRuntimePayloadVectorAbi {
                lane_count: 3,
                kinds: vec![
                    OsrRuntimePayloadKind::String,
                    OsrRuntimePayloadKind::ObjectIdentity,
                    OsrRuntimePayloadKind::NumericF64,
                ],
            },
            &carrier,
        )
    );
    assert!(weak.upgrade().is_some());
}

#[test]
fn retained_typed_payload_carrier_rejects_value_kind_mismatch() {
    use rusty_js_jit::{OsrRuntimePayloadKind, OsrRuntimePayloadSlot};

    let mut owned = OsrOwnedStringResults::default();
    assert!(osr_retained_typed_payload_from_snapshot(
        &[OsrRuntimePayloadSlot {
            slot: 0,
            kind: OsrRuntimePayloadKind::ObjectIdentity,
        }],
        &[Value::Number(1.0)],
        &mut owned,
    )
    .is_none());
}

#[test]
fn tagged_packet_admission_is_not_a_scalar_numeric_preflight() {
    use rusty_js_jit::{OsrRuntimePayloadKind, OsrRuntimePayloadSlot};

    let slots = [
        OsrRuntimePayloadSlot {
            slot: 0,
            kind: OsrRuntimePayloadKind::String,
        },
        OsrRuntimePayloadSlot {
            slot: 1,
            kind: OsrRuntimePayloadKind::ObjectIdentity,
        },
        OsrRuntimePayloadSlot {
            slot: 2,
            kind: OsrRuntimePayloadKind::NumericF64,
        },
    ];
    let admitted = vec![
        Value::String(Rc::new(crate::value::JsString::from("bases"))),
        Value::Object(rusty_js_gc::ObjectId(41)),
        Value::Number(1.0),
    ];
    assert!(osr_typed_runtime_payload_snapshot_admitted(
        &slots, &admitted
    ));

    let rejected = vec![
        Value::Number(0.0),
        Value::Object(rusty_js_gc::ObjectId(41)),
        Value::Number(1.0),
    ];
    assert!(!osr_typed_runtime_payload_snapshot_admitted(
        &slots, &rejected
    ));
}

#[test]
fn tagged_runtime_payload_rooted_call_invokes_generated_entry() {
    let _guard = TAGGED_RUNTIME_PAYLOAD_TEST_LOCK.lock().unwrap();
    use rusty_js_bytecode::compiler::{FunctionProto, LocalDescriptor};
    use rusty_js_bytecode::constants::ConstantsPool;
    use rusty_js_bytecode::op::{encode_op, encode_u16, Op};
    use rusty_js_jit::{OsrRuntimePayloadContinuationContract, OsrScalarStorebackContract};

    let mut bytecode = Vec::new();
    encode_op(&mut bytecode, Op::LoadLocal);
    encode_u16(&mut bytecode, 2);
    encode_op(&mut bytecode, Op::Return);
    let proto = FunctionProto {
        bytecode,
        constants: ConstantsPool::new(),
        params: 0,
        display_name: "tagged_payload_rooted_call".to_string(),
        function_length: 0,
        has_simple_parameters: true,
        locals: (0..3)
            .map(|i| LocalDescriptor {
                name: format!("l{i}"),
                kind: rusty_js_ast::VariableKind::Var,
                depth: 0,
                top_level_lexical: false,
                script_global_var: false,
                pure_local_no_mirror: false,
            })
            .collect(),
        catch_param_names: Vec::new(),
        upvalues: Vec::new(),
        upvalue_binding_origins: None,
        declaration_binding_origin: None,
        rest_param_slot: None,
        arguments_slot: None,
        self_name_slot: None,
        self_name_is_immutable: false,
        param_prologue_end: 0,
        is_generator: false,
        line_starts: Vec::new().into(),
        source_map: Vec::new(),
        call_method_sites: Vec::new(),
        construct_tags: Vec::new(),
        source_url: String::new(),
        source_text: None,
        diagnostic_source_text: None,
        is_async: false,
        strict: false,
        is_method: false,
        arguments_forbidden: false,
        is_class_constructor: false,
    };
    let scalar = OsrScalarStorebackContract {
        payload_slots: vec![0, 1, 2],
        i64_payload_slots: vec![1],
        object_payload_slots: vec![1],
        string_payload_slots: vec![0],
        storeback_slots: Some(vec![2]),
        storeback_suffix_literals: Vec::new(),
    };
    let contract = OsrRuntimePayloadContinuationContract {
        payload_slots: scalar.payload_slots.clone(),
        object_payload_slots: scalar.object_payload_slots.clone(),
        string_payload_slots: scalar.string_payload_slots.clone(),
        runtime_numeric_payload_slots: vec![2],
        storeback_slots: vec![2],
    };
    let compiled =
        rusty_js_jit::compile_function_osr_mixed_scalar_storeback_with_runtime_payload_contract(
            &proto,
            &[],
            &scalar,
            &contract,
            &[],
            &[],
            &[],
            &[],
            &[],
            &[],
        )
        .expect("tagged runtime payload body should compile");
    let mut owned = OsrOwnedStringResults::default();
    let carrier = osr_retained_typed_payload_from_snapshot(
        &contract.typed_slots().expect("mixed typed slots"),
        &[
            Value::String(Rc::new(crate::value::JsString::from("text"))),
            Value::Object(rusty_js_gc::ObjectId(41)),
            Value::Number(7.5),
        ],
        &mut owned,
    )
    .expect("matching snapshot should retain typed lanes");
    let abi = contract.tagged_entry_abi().expect("mixed tagged ABI");
    let mut rt = Runtime::new();
    let mut out = [0.0];
    assert!(matches!(
        osr_call_tagged_runtime_payload_with_roots(&mut rt, &compiled, &abi, &carrier, &mut out),
        Some(OsrTaggedRuntimePayloadCallOutcome::Returned(value)) if value == 7.5
    ));
    assert_eq!(out, [7.5]);
    assert!(osr_call_tagged_runtime_payload_with_roots(
        &mut rt,
        &compiled,
        &abi,
        &carrier,
        &mut [],
    )
    .is_none());
}

#[test]
fn tagged_zero_storeback_normal_return_admission_requires_published_terminal_contract() {
    let _guard = TAGGED_RUNTIME_PAYLOAD_TEST_LOCK.lock().unwrap();
    use rusty_js_bytecode::compiler::{FunctionProto, LocalDescriptor};
    use rusty_js_bytecode::constants::ConstantsPool;
    use rusty_js_bytecode::op::{encode_op, Op};
    use rusty_js_jit::{OsrRuntimePayloadContinuationContract, OsrScalarStorebackContract};

    let mut bytecode = Vec::new();
    encode_op(&mut bytecode, Op::ReturnUndef);
    let proto = FunctionProto {
        bytecode,
        constants: ConstantsPool::new(),
        params: 0,
        display_name: "tagged_zero_storeback_normal_return".to_string(),
        function_length: 0,
        has_simple_parameters: true,
        locals: (0..3)
            .map(|i| LocalDescriptor {
                name: format!("l{i}"),
                kind: rusty_js_ast::VariableKind::Var,
                depth: 0,
                top_level_lexical: false,
                script_global_var: false,
                pure_local_no_mirror: false,
            })
            .collect(),
        catch_param_names: Vec::new(),
        upvalues: Vec::new(),
        upvalue_binding_origins: None,
        declaration_binding_origin: None,
        rest_param_slot: None,
        arguments_slot: None,
        self_name_slot: None,
        self_name_is_immutable: false,
        param_prologue_end: 0,
        is_generator: false,
        line_starts: Vec::new().into(),
        source_map: Vec::new(),
        call_method_sites: Vec::new(),
        construct_tags: Vec::new(),
        source_url: String::new(),
        source_text: None,
        diagnostic_source_text: None,
        is_async: false,
        strict: false,
        is_method: false,
        arguments_forbidden: false,
        is_class_constructor: false,
    };
    let scalar = OsrScalarStorebackContract {
        payload_slots: vec![0, 1, 2],
        i64_payload_slots: vec![1],
        object_payload_slots: vec![1],
        string_payload_slots: vec![0],
        storeback_slots: Some(Vec::new()),
        storeback_suffix_literals: Vec::new(),
    };
    let contract = OsrRuntimePayloadContinuationContract {
        payload_slots: scalar.payload_slots.clone(),
        object_payload_slots: scalar.object_payload_slots.clone(),
        string_payload_slots: scalar.string_payload_slots.clone(),
        runtime_numeric_payload_slots: vec![2],
        storeback_slots: Vec::new(),
    };
    let mut compiled =
        rusty_js_jit::compile_function_osr_mixed_scalar_storeback_with_runtime_payload_contract(
            &proto,
            &[],
            &scalar,
            &contract,
            &[],
            &[],
            &[],
            &[],
            &[],
            &[],
        )
        .expect("tagged zero-storeback terminal body should compile");
    let admission = osr_tagged_zero_storeback_normal_return_admission(&compiled)
        .expect("published terminal tagged body should admit");
    assert_eq!(admission.abi.storeback_lane_count, 0);
    assert_eq!(admission.typed_slots, contract.typed_slots().unwrap());

    let snapshot = [
        Value::String(Rc::new(crate::value::JsString::from("text"))),
        Value::Object(rusty_js_gc::ObjectId(41)),
        Value::Number(7.5),
    ];
    let mut owned = OsrOwnedStringResults::default();
    let mut rt = Runtime::new();
    assert!(matches!(
        osr_execute_tagged_zero_storeback_normal_return(&mut rt, &compiled, &snapshot, &mut owned,),
        Some(OsrTaggedRuntimePayloadCallOutcome::Returned(_))
    ));

    compiled.osr_resume_mode = true;
    assert!(osr_tagged_zero_storeback_normal_return_admission(&compiled).is_none());
}

#[test]
fn tagged_runtime_payload_normal_return_admits_exact_numeric_storeback() {
    let _guard = TAGGED_RUNTIME_PAYLOAD_TEST_LOCK.lock().unwrap();
    use rusty_js_bytecode::compiler::{FunctionProto, LocalDescriptor};
    use rusty_js_bytecode::constants::ConstantsPool;
    use rusty_js_bytecode::op::{encode_op, encode_u16, Op};
    use rusty_js_jit::{OsrRuntimePayloadContinuationContract, OsrScalarStorebackContract};

    let mut bytecode = Vec::new();
    encode_op(&mut bytecode, Op::LoadLocal);
    encode_u16(&mut bytecode, 1);
    encode_op(&mut bytecode, Op::Return);
    let proto = FunctionProto {
        bytecode,
        constants: ConstantsPool::new(),
        params: 0,
        display_name: "tagged_numeric_storeback_normal_return".to_string(),
        function_length: 0,
        has_simple_parameters: true,
        locals: (0..2)
            .map(|i| LocalDescriptor {
                name: format!("l{i}"),
                kind: rusty_js_ast::VariableKind::Var,
                depth: 0,
                top_level_lexical: false,
                script_global_var: false,
                pure_local_no_mirror: false,
            })
            .collect(),
        catch_param_names: Vec::new(),
        upvalues: Vec::new(),
        upvalue_binding_origins: None,
        declaration_binding_origin: None,
        rest_param_slot: None,
        arguments_slot: None,
        self_name_slot: None,
        self_name_is_immutable: false,
        param_prologue_end: 0,
        is_generator: false,
        line_starts: Vec::new().into(),
        source_map: Vec::new(),
        call_method_sites: Vec::new(),
        construct_tags: Vec::new(),
        source_url: String::new(),
        source_text: None,
        diagnostic_source_text: None,
        is_async: false,
        strict: false,
        is_method: false,
        arguments_forbidden: false,
        is_class_constructor: false,
    };
    let scalar = OsrScalarStorebackContract {
        payload_slots: vec![0, 1],
        i64_payload_slots: Vec::new(),
        object_payload_slots: Vec::new(),
        string_payload_slots: vec![0],
        storeback_slots: Some(vec![1]),
        storeback_suffix_literals: Vec::new(),
    };
    let contract = OsrRuntimePayloadContinuationContract {
        payload_slots: scalar.payload_slots.clone(),
        object_payload_slots: Vec::new(),
        string_payload_slots: scalar.string_payload_slots.clone(),
        runtime_numeric_payload_slots: vec![1],
        storeback_slots: vec![1],
    };
    let compiled =
        rusty_js_jit::compile_function_osr_mixed_scalar_storeback_with_runtime_payload_contract(
            &proto,
            &[],
            &scalar,
            &contract,
            &[],
            &[],
            &[],
            &[],
            &[],
            &[],
        )
        .expect("tagged numeric-storeback normal return should compile");

    let admission = osr_tagged_normal_return_admission(&compiled)
        .expect("exact numeric storeback should admit");
    assert_eq!(admission.abi.storeback_lane_count, 1);
    assert_eq!(admission.storeback_slots, vec![1]);
    assert_eq!(admission.typed_slots, contract.typed_slots().unwrap());
    assert!(osr_tagged_entry_compile_admission(&scalar, &contract).is_some());
    let mut nonnumeric_storeback = contract.clone();
    nonnumeric_storeback.runtime_numeric_payload_slots.clear();
    assert!(osr_tagged_entry_compile_admission(&scalar, &nonnumeric_storeback).is_none());
    let module = rusty_js_bytecode::compile_module("var s = ''; var n = 0;")
        .expect("frame fixture should compile");
    let mut frame = Frame::new_module(&module);
    frame.locals.resize(2, Value::Undefined);
    let mut rt = Runtime::new();
    let mut owned = OsrOwnedStringResults::default();
    assert!(osr_execute_tagged_numeric_storeback_normal_return(
        &mut rt,
        &mut frame,
        &compiled,
        0,
        &[
            Value::String(Rc::new(crate::value::JsString::from("text"))),
            Value::Number(41.5),
        ],
        &mut owned,
    )
    .is_some());
    assert_eq!(frame.locals[1], Value::Number(41.5));
    assert_eq!(
        osr_tagged_numeric_storeback_commit_plan(&admission, &[41.5], 2),
        Some(vec![(1, Value::Number(41.5))])
    );
    let typed_plan = osr_tagged_typed_storeback_plan(&compiled)
        .expect("compiler-published tagged output lanes should project");
    assert_eq!(
        osr_tagged_typed_storeback_commit_plan(&rt, &typed_plan, &[41.5], 2),
        Some(vec![(1, Value::Number(41.5))])
    );
    assert!(osr_tagged_numeric_storeback_commit_plan(&admission, &[], 2).is_none());
    assert!(osr_tagged_numeric_storeback_commit_plan(&admission, &[41.5], 1).is_none());
    assert!(osr_tagged_zero_storeback_normal_return_admission(&compiled).is_none());
}

#[test]
fn tagged_runtime_payload_rooted_call_reports_generated_side_exit() {
    let _guard = TAGGED_RUNTIME_PAYLOAD_TEST_LOCK.lock().unwrap();
    use rusty_js_bytecode::compiler::{FunctionProto, LocalDescriptor};
    use rusty_js_bytecode::constants::ConstantsPool;
    use rusty_js_bytecode::op::{encode_op, Op};
    use rusty_js_jit::deopt::ShapeTripFrameBaseCarrierRequest;
    use rusty_js_jit::{OsrRuntimePayloadContinuationContract, OsrScalarStorebackContract};

    let mut bytecode = Vec::new();
    encode_op(&mut bytecode, Op::ReturnUndef);
    let proto = FunctionProto {
        bytecode,
        constants: ConstantsPool::new(),
        params: 0,
        display_name: "tagged_payload_rooted_side_exit".to_string(),
        function_length: 0,
        has_simple_parameters: true,
        locals: (0..10)
            .map(|i| LocalDescriptor {
                name: format!("l{i}"),
                kind: rusty_js_ast::VariableKind::Var,
                depth: 0,
                top_level_lexical: false,
                script_global_var: false,
                pure_local_no_mirror: false,
            })
            .collect(),
        catch_param_names: Vec::new(),
        upvalues: Vec::new(),
        upvalue_binding_origins: None,
        declaration_binding_origin: None,
        rest_param_slot: None,
        arguments_slot: None,
        self_name_slot: None,
        self_name_is_immutable: false,
        param_prologue_end: 0,
        is_generator: false,
        line_starts: Vec::new().into(),
        source_map: Vec::new(),
        call_method_sites: Vec::new(),
        construct_tags: Vec::new(),
        source_url: String::new(),
        source_text: None,
        diagnostic_source_text: None,
        is_async: false,
        strict: false,
        is_method: false,
        arguments_forbidden: false,
        is_class_constructor: false,
    };
    let scalar = OsrScalarStorebackContract {
        payload_slots: vec![4, 5, 6, 7, 8],
        i64_payload_slots: Vec::new(),
        object_payload_slots: vec![5],
        string_payload_slots: Vec::new(),
        storeback_slots: Some(Vec::new()),
        storeback_suffix_literals: Vec::new(),
    };
    let contract = OsrRuntimePayloadContinuationContract {
        payload_slots: scalar.payload_slots.clone(),
        object_payload_slots: scalar.object_payload_slots.clone(),
        string_payload_slots: scalar.string_payload_slots.clone(),
        runtime_numeric_payload_slots: vec![4, 6, 7, 8],
        storeback_slots: Vec::new(),
    };
    let request = ShapeTripFrameBaseCarrierRequest::new(5, 0, 5, 1, 5)
        .expect("object carrier must remain rooted in its source slot");
    std::env::set_var("CRUFT_JIT_FORCE_SHAPE_TRIP", "1");
    let compiled = rusty_js_jit::compile_function_osr_mixed_scalar_storeback_runtime_payload_shape_trip_frame_base_carrier(
        &proto, &[], &scalar, &contract, &[], &[], &[], &[], &[], &[], &request,
    )
    .expect("tagged side-exit body should compile");
    std::env::remove_var("CRUFT_JIT_FORCE_SHAPE_TRIP");

    let mut owned = OsrOwnedStringResults::default();
    let mut snapshot = vec![Value::Undefined; 9];
    snapshot[4] = Value::Number(4.0);
    snapshot[5] = Value::Object(rusty_js_gc::ObjectId(0x5eed));
    snapshot[6] = Value::Number(6.0);
    snapshot[7] = Value::Number(7.0);
    snapshot[8] = Value::Number(8.0);
    let carrier = osr_retained_typed_payload_from_snapshot(
        &contract.typed_slots().expect("mixed typed slots"),
        &snapshot,
        &mut owned,
    )
    .expect("matching snapshot should retain tagged lanes");
    let abi = contract.tagged_entry_abi().expect("mixed tagged ABI");
    let mut rt = Runtime::new();
    rusty_js_jit::set_force_shape_trip(true);
    let outcome =
        osr_call_tagged_runtime_payload_with_roots(&mut rt, &compiled, &abi, &carrier, &mut []);
    rusty_js_jit::set_force_shape_trip(false);

    let OsrTaggedRuntimePayloadCallOutcome::Deopted(state) =
        outcome.expect("forced tagged shape trip should deopt")
    else {
        panic!("forced tagged shape trip must not return normally");
    };
    assert!(matches!(
        state.reason,
        rusty_js_jit::DeoptReason::ICShapeMismatch { ic_id: 0 }
    ));
    assert_eq!(state.resume_pc, 1);
    assert_eq!(state.local_values, vec![(5, 0x5eed)]);
    assert!(compiled.object_field_rmw_deopt_domain_maps.is_empty());
    let map = osr_tagged_runtime_payload_side_exit_domain_map(
        &compiled.deopt_sites,
        &compiled.tagged_runtime_payload_deopt_domain_maps,
        &state,
    )
    .expect("exact tagged side exit should select its compiler-owned map");
    assert_eq!(map.object_local_slots, vec![5]);
}

#[test]
fn tagged_side_exit_domain_map_requires_one_exact_compiled_frame() {
    use rusty_js_jit::deopt::{DeoptLiveLocal, DeoptReason, JitLocation};
    use rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap;

    let site = rusty_js_jit::DeoptSite {
        reason: DeoptReason::IntegerOverflow { op_pc: 16 },
        resume_pc: 17,
        live_locals: vec![DeoptLiveLocal {
            interp_slot: 2,
            jit_location: JitLocation::Register(0),
        }],
        stack_depth: 1,
        stack_slots: vec![DeoptLiveLocal {
            interp_slot: 0,
            jit_location: JitLocation::Register(1),
        }],
    };
    let map = ObjectFieldRmwDeoptDomainMap {
        resume_pc: 17,
        object_local_slots: Vec::new(),
        numeric_local_slots: vec![2],
        f64_bits_local_slots: Vec::new(),
        owned_string_local_slots: Vec::new(),
        materialized_local_slots: vec![2],
        object_stack_indices: Vec::new(),
        f64_bits_stack_indices: vec![0],
        owned_string_stack_indices: Vec::new(),
        ready_for_mixed_domain_frame_snapshot: true,
    };
    let state = rusty_js_jit::DeoptRecoveredState {
        reason: site.reason,
        resume_pc: site.resume_pc,
        local_values: vec![(2, 41)],
        stack_values: vec![(0, 7.5_f64.to_bits() as i64)],
    };

    assert!(
        osr_tagged_payload_side_exit_domain_map(&[site.clone()], &[map.clone()], &state).is_some()
    );

    assert!(osr_tagged_payload_side_exit_domain_map(
        &[site.clone()],
        &[map.clone(), map.clone()],
        &state
    )
    .is_none());

    let malformed_state = rusty_js_jit::DeoptRecoveredState {
        stack_values: vec![(1, 7)],
        ..state
    };
    assert!(osr_tagged_payload_side_exit_domain_map(&[site], &[map], &malformed_state).is_none());
}

#[test]
fn tagged_side_exit_materialization_uses_recovered_typed_lanes() {
    use rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap;

    let map = ObjectFieldRmwDeoptDomainMap {
        resume_pc: 17,
        object_local_slots: Vec::new(),
        numeric_local_slots: vec![2],
        f64_bits_local_slots: vec![3],
        owned_string_local_slots: Vec::new(),
        materialized_local_slots: vec![2, 3],
        object_stack_indices: Vec::new(),
        f64_bits_stack_indices: vec![0],
        owned_string_stack_indices: Vec::new(),
        ready_for_mixed_domain_frame_snapshot: true,
    };
    let state = rusty_js_jit::DeoptRecoveredState {
        reason: rusty_js_jit::DeoptReason::IntegerOverflow { op_pc: 16 },
        resume_pc: 17,
        local_values: vec![(2, 41), (3, 7.5_f64.to_bits() as i64)],
        stack_values: vec![(0, (-0.0_f64).to_bits() as i64)],
    };

    let packet = osr_materialize_tagged_payload_side_exit(&Runtime::new(), &state, &map)
        .expect("typed recovered values should materialize");
    assert_eq!(packet.resume_pc, 17);
    assert_eq!(
        packet.local_values,
        vec![(2, Value::Number(41.0)), (3, Value::Number(7.5))]
    );
    assert_eq!(packet.stack_values, vec![(0, Value::Number(-0.0))]);
}

#[test]
fn tagged_side_exit_materialization_preserves_owned_string_carrier() {
    use super::lejit_value_domain::{
        clear_current_osr_owned_string_results, set_current_osr_owned_string_results,
    };
    use rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap;

    let mut owned = OsrOwnedStringResults::default();
    let handle = owned
        .push(Rc::new(crate::value::JsString::from("side-exit")))
        .to_bits() as i64;
    set_current_osr_owned_string_results(&mut owned);
    let state = rusty_js_jit::DeoptRecoveredState {
        reason: rusty_js_jit::DeoptReason::ICShapeMismatch { ic_id: 0 },
        resume_pc: 1,
        local_values: vec![(1, handle)],
        stack_values: Vec::new(),
    };
    let map = ObjectFieldRmwDeoptDomainMap {
        resume_pc: 1,
        object_local_slots: Vec::new(),
        numeric_local_slots: Vec::new(),
        f64_bits_local_slots: Vec::new(),
        owned_string_local_slots: vec![1],
        materialized_local_slots: vec![1],
        object_stack_indices: Vec::new(),
        f64_bits_stack_indices: Vec::new(),
        owned_string_stack_indices: Vec::new(),
        ready_for_mixed_domain_frame_snapshot: true,
    };
    let packet = osr_materialize_tagged_payload_side_exit(&Runtime::new(), &state, &map)
        .expect("owned string carrier should materialize");
    assert_eq!(
        packet.local_values,
        vec![(
            1,
            Value::String(Rc::new(crate::value::JsString::from("side-exit")))
        )]
    );
    assert!(owned.peek(f64::from_bits(handle as u64)).is_some());
    clear_current_osr_owned_string_results();
}

#[test]
fn tagged_runtime_payload_map_materialization_preserves_owned_string_carrier() {
    use super::lejit_value_domain::{
        clear_current_osr_owned_string_results, set_current_osr_owned_string_results,
    };
    use rusty_js_jit::translator::TaggedRuntimePayloadDeoptDomainMap;

    let mut owned = OsrOwnedStringResults::default();
    let handle = owned
        .push(Rc::new(crate::value::JsString::from("tagged-side-exit")))
        .to_bits() as i64;
    set_current_osr_owned_string_results(&mut owned);
    let state = rusty_js_jit::DeoptRecoveredState {
        reason: rusty_js_jit::DeoptReason::ICShapeMismatch { ic_id: 0 },
        resume_pc: 1,
        local_values: vec![(1, handle)],
        stack_values: Vec::new(),
    };
    let map = TaggedRuntimePayloadDeoptDomainMap {
        resume_pc: 1,
        object_local_slots: Vec::new(),
        numeric_local_slots: Vec::new(),
        f64_bits_local_slots: Vec::new(),
        owned_string_local_slots: vec![1],
        materialized_local_slots: vec![1],
        object_stack_indices: Vec::new(),
        f64_bits_stack_indices: Vec::new(),
        owned_string_stack_indices: Vec::new(),
    };
    let packet = osr_materialize_tagged_runtime_payload_side_exit(&Runtime::new(), &state, &map)
        .expect("tagged map should preserve the owned carrier");
    assert_eq!(
        packet.local_values,
        vec![(
            1,
            Value::String(Rc::new(crate::value::JsString::from("tagged-side-exit")))
        )]
    );
    assert!(owned.peek(f64::from_bits(handle as u64)).is_some());
    clear_current_osr_owned_string_results();
}

#[test]
fn tagged_runtime_payload_map_preparation_composes_tier_d_facts() {
    use rusty_js_bytecode::op::{encode_op, Op};
    use rusty_js_jit::deopt::{DeoptLiveLocal, DeoptReason, JitLocation};
    use rusty_js_jit::translator::TaggedRuntimePayloadDeoptDomainMap;

    let mut bytecode = Vec::new();
    encode_op(&mut bytecode, Op::Nop);
    encode_op(&mut bytecode, Op::Return);
    let sites = vec![rusty_js_jit::DeoptSite {
        reason: DeoptReason::IntegerOverflow { op_pc: 0 },
        resume_pc: 1,
        live_locals: vec![DeoptLiveLocal {
            interp_slot: 0,
            jit_location: JitLocation::Register(0),
        }],
        stack_depth: 0,
        stack_slots: Vec::new(),
    }];
    let maps = vec![TaggedRuntimePayloadDeoptDomainMap {
        resume_pc: 1,
        object_local_slots: Vec::new(),
        numeric_local_slots: vec![0],
        f64_bits_local_slots: Vec::new(),
        owned_string_local_slots: Vec::new(),
        materialized_local_slots: vec![0],
        object_stack_indices: Vec::new(),
        f64_bits_stack_indices: Vec::new(),
        owned_string_stack_indices: Vec::new(),
    }];
    let state = rusty_js_jit::DeoptRecoveredState {
        reason: DeoptReason::IntegerOverflow { op_pc: 0 },
        resume_pc: 1,
        local_values: vec![(0, 41)],
        stack_values: Vec::new(),
    };
    let packet = osr_prepare_tagged_runtime_payload_side_exit_resume(
        &Runtime::new(),
        &sites,
        &maps,
        &state,
        None,
        0,
        bytecode.len(),
        &bytecode,
    )
    .expect("tagged map should compose all Tier-D facts");
    assert_eq!(packet.resume_pc, 1);
    assert_eq!(packet.local_values, vec![(0, Value::Number(41.0))]);
}

#[test]
fn tagged_side_exit_source_resume_requires_exact_boundary_mapping() {
    use rusty_js_bytecode::op::{encode_op, Op};

    let state = rusty_js_jit::DeoptRecoveredState {
        reason: rusty_js_jit::DeoptReason::IntegerOverflow { op_pc: 0 },
        resume_pc: 1,
        local_values: Vec::new(),
        stack_values: Vec::new(),
    };
    let mut source = Vec::new();
    encode_op(&mut source, Op::Nop);
    encode_op(&mut source, Op::Return);
    assert_eq!(
        osr_tagged_payload_side_exit_source_resume_pc(&state, None, 0, source.len(), &source),
        Some(1)
    );

    let map =
        super::lejit_osr_preload::rewrite_coordinates::RewritePcMap::new(vec![(0, 0), (1, 2)])
            .expect("well-formed rewrite map");
    let mapped_state = rusty_js_jit::DeoptRecoveredState {
        resume_pc: 2,
        ..state.clone()
    };
    assert_eq!(
        osr_tagged_payload_side_exit_source_resume_pc(
            &mapped_state,
            Some(&map),
            0,
            source.len(),
            &source
        ),
        Some(1)
    );
    assert!(osr_tagged_payload_side_exit_source_resume_pc(
        &state,
        Some(&map),
        0,
        source.len(),
        &source
    )
    .is_none());
}

#[test]
fn tagged_side_exit_resume_preparation_joins_all_tier_d_facts() {
    use rusty_js_bytecode::op::{encode_op, Op};
    use rusty_js_jit::deopt::{DeoptLiveLocal, DeoptReason, JitLocation};
    use rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap;

    let mut bytecode = Vec::new();
    encode_op(&mut bytecode, Op::Nop);
    encode_op(&mut bytecode, Op::Return);
    let deopt_sites = vec![rusty_js_jit::DeoptSite {
        reason: DeoptReason::IntegerOverflow { op_pc: 0 },
        resume_pc: 1,
        live_locals: vec![DeoptLiveLocal {
            interp_slot: 0,
            jit_location: JitLocation::Register(0),
        }],
        stack_depth: 0,
        stack_slots: Vec::new(),
    }];
    let domain_maps = vec![ObjectFieldRmwDeoptDomainMap {
        resume_pc: 1,
        object_local_slots: Vec::new(),
        numeric_local_slots: vec![0],
        f64_bits_local_slots: Vec::new(),
        owned_string_local_slots: Vec::new(),
        materialized_local_slots: vec![0],
        object_stack_indices: Vec::new(),
        f64_bits_stack_indices: Vec::new(),
        owned_string_stack_indices: Vec::new(),
        ready_for_mixed_domain_frame_snapshot: true,
    }];
    let state = rusty_js_jit::DeoptRecoveredState {
        reason: DeoptReason::IntegerOverflow { op_pc: 0 },
        resume_pc: 1,
        local_values: vec![(0, 41)],
        stack_values: Vec::new(),
    };

    let packet = osr_prepare_tagged_payload_side_exit_resume(
        &Runtime::new(),
        &deopt_sites,
        &domain_maps,
        &state,
        None,
        0,
        bytecode.len(),
        &bytecode,
    )
    .expect("all compiler and runtime facts should compose");
    assert_eq!(packet.resume_pc, 1);
    assert_eq!(packet.local_values, vec![(0, Value::Number(41.0))]);
    assert!(packet.stack_values.is_empty());
}

#[test]
fn tagged_string_side_exit_resume_preparation_preserves_owned_carrier() {
    use super::lejit_value_domain::{
        clear_current_osr_owned_string_results, set_current_osr_owned_string_results,
    };
    use rusty_js_bytecode::op::{encode_op, Op};
    use rusty_js_jit::deopt::{DeoptLiveLocal, DeoptReason, JitLocation};
    use rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap;

    let mut bytecode = Vec::new();
    encode_op(&mut bytecode, Op::Nop);
    encode_op(&mut bytecode, Op::Return);
    let sites = vec![rusty_js_jit::DeoptSite {
        reason: DeoptReason::ICShapeMismatch { ic_id: 0 },
        resume_pc: 1,
        live_locals: vec![DeoptLiveLocal {
            interp_slot: 1,
            jit_location: JitLocation::StackSlot(0),
        }],
        stack_depth: 0,
        stack_slots: Vec::new(),
    }];
    let maps = vec![ObjectFieldRmwDeoptDomainMap {
        resume_pc: 1,
        object_local_slots: Vec::new(),
        numeric_local_slots: Vec::new(),
        f64_bits_local_slots: Vec::new(),
        owned_string_local_slots: vec![1],
        materialized_local_slots: vec![1],
        object_stack_indices: Vec::new(),
        f64_bits_stack_indices: Vec::new(),
        owned_string_stack_indices: Vec::new(),
        ready_for_mixed_domain_frame_snapshot: true,
    }];
    let mut owned = OsrOwnedStringResults::default();
    let handle = owned
        .push(Rc::new(crate::value::JsString::from("resume")))
        .to_bits() as i64;
    set_current_osr_owned_string_results(&mut owned);
    let state = rusty_js_jit::DeoptRecoveredState {
        reason: DeoptReason::ICShapeMismatch { ic_id: 0 },
        resume_pc: 1,
        local_values: vec![(1, handle)],
        stack_values: Vec::new(),
    };
    let packet = osr_prepare_tagged_payload_side_exit_resume(
        &Runtime::new(),
        &sites,
        &maps,
        &state,
        None,
        0,
        bytecode.len(),
        &bytecode,
    )
    .expect("string carrier should prepare");
    assert_eq!(
        packet.local_values,
        vec![(
            1,
            Value::String(Rc::new(crate::value::JsString::from("resume")))
        )]
    );
    assert!(owned.peek(f64::from_bits(handle as u64)).is_some());
    clear_current_osr_owned_string_results();
}

#[test]
fn tagged_side_exit_atomic_commit_updates_frame_only_after_validation() {
    let module =
        rusty_js_bytecode::compile_module("var state = 0;").expect("frame fixture should compile");
    let mut frame = Frame::new_module(&module);
    assert!(!frame.locals.is_empty());
    frame.locals[0] = Value::Number(3.0);
    frame.operand_stack.push(Value::Number(9.0));

    let packet = super::lejit_osr_invoke_payload::OsrTaggedRuntimePayloadDeoptMaterialization {
        resume_pc: 0,
        local_values: vec![(0, Value::Number(41.0))],
        stack_values: vec![(0, Value::Number(7.5))],
    };
    assert!(osr_commit_tagged_payload_deopt_to_frame(
        &mut frame, &packet
    ));
    assert_eq!(frame.pc, 0);
    assert_eq!(frame.locals[0], Value::Number(41.0));
    assert_eq!(frame.operand_stack, vec![Value::Number(7.5)]);

    let invalid = super::lejit_osr_invoke_payload::OsrTaggedRuntimePayloadDeoptMaterialization {
        resume_pc: (module.bytecode.len() + 1) as u32,
        local_values: vec![(0, Value::Number(99.0))],
        stack_values: Vec::new(),
    };
    assert!(!osr_commit_tagged_payload_deopt_to_frame(
        &mut frame, &invalid
    ));
    assert_eq!(frame.locals[0], Value::Number(41.0));
    assert_eq!(frame.operand_stack, vec![Value::Number(7.5)]);
}

#[test]
fn retained_typed_payload_carrier_materializes_tagged_deopt_values_in_lane_order() {
    use rusty_js_jit::{
        OsrRuntimePayloadKind, OsrRuntimePayloadSlot, OsrTaggedRuntimePayloadDeoptContract,
        OsrTaggedRuntimePayloadDeoptSlot, OsrTaggedRuntimePayloadVectorAbi,
    };

    let mut owned = OsrOwnedStringResults::default();
    let carrier = osr_retained_typed_payload_from_snapshot(
        &[
            OsrRuntimePayloadSlot {
                slot: 0,
                kind: OsrRuntimePayloadKind::String,
            },
            OsrRuntimePayloadSlot {
                slot: 1,
                kind: OsrRuntimePayloadKind::ObjectIdentity,
            },
            OsrRuntimePayloadSlot {
                slot: 2,
                kind: OsrRuntimePayloadKind::NumericF64,
            },
        ],
        &[
            Value::String(Rc::new(crate::value::JsString::from(String::from("text")))),
            Value::Object(rusty_js_gc::ObjectId(41)),
            Value::Number(7.5),
        ],
        &mut owned,
    )
    .expect("typed packet should materialize");
    let contract = OsrTaggedRuntimePayloadDeoptContract::new(
        91,
        OsrTaggedRuntimePayloadVectorAbi {
            lane_count: 3,
            kinds: vec![
                OsrRuntimePayloadKind::String,
                OsrRuntimePayloadKind::ObjectIdentity,
                OsrRuntimePayloadKind::NumericF64,
            ],
        },
        2,
        vec![
            OsrTaggedRuntimePayloadDeoptSlot::Local {
                interp_slot: 4,
                payload_lane: 1,
            },
            OsrTaggedRuntimePayloadDeoptSlot::Stack {
                stack_slot: 0,
                payload_lane: 0,
            },
            OsrTaggedRuntimePayloadDeoptSlot::Stack {
                stack_slot: 1,
                payload_lane: 2,
            },
        ],
    )
    .expect("typed projection should be valid");

    let values = osr_materialize_tagged_payload_deopt(&contract, &carrier)
        .expect("matching ABI should materialize");
    assert_eq!(values.resume_pc, 91);
    assert_eq!(
        values.local_values,
        vec![(4, Value::Object(rusty_js_gc::ObjectId(41)))]
    );
    assert!(matches!(values.stack_values[0].1, Value::String(_)));
    assert_eq!(values.stack_values[1], (1, Value::Number(7.5)));
}

#[test]
fn osr_owned_string_handle_requires_its_current_arena_scope() {
    let mut outer = OsrOwnedStringResults::default();
    let outer_handle = outer.push(Rc::new(crate::value::JsString::from(String::from("outer"))));
    let mut inner = OsrOwnedStringResults::default();
    let inner_handle = inner.push(Rc::new(crate::value::JsString::from(String::from("in"))));
    assert_ne!(outer.scope_id(), inner.scope_id());
    assert_eq!(outer_handle.to_bits(), inner_handle.to_bits());

    let mut outer_scope = osr_owned_string_result_scope(&mut outer);
    assert_eq!(super::runtime_owned_string_result_len(outer_handle), 5.0);
    {
        let _inner_scope = osr_owned_string_result_scope(&mut inner);
        assert_eq!(super::runtime_owned_string_result_len(inner_handle), 2.0);
        assert_eq!(super::runtime_owned_string_result_len(outer_handle), 2.0);
    }
    assert_eq!(super::runtime_owned_string_result_len(outer_handle), 5.0);
    outer_scope.clear_current();
}

#[test]
fn generated_string_length_uses_real_owned_arena_and_records_missing_handle() {
    use rusty_js_bytecode::compiler::{FunctionProto, LocalDescriptor};
    use rusty_js_bytecode::constants::{Constant, ConstantsPool};
    use rusty_js_bytecode::op::{encode_i32, encode_op, encode_u16, Op};

    let mut bytecode = Vec::new();
    encode_op(&mut bytecode, Op::LoadLocal);
    encode_u16(&mut bytecode, 0);
    encode_op(&mut bytecode, Op::GetProp);
    encode_u16(&mut bytecode, 0);
    encode_op(&mut bytecode, Op::StoreLocal);
    encode_u16(&mut bytecode, 1);
    encode_op(&mut bytecode, Op::ReturnUndef);
    let mut constants = ConstantsPool::new();
    constants.intern(Constant::String("length".to_string()));
    let proto = FunctionProto {
        bytecode,
        constants,
        params: 0,
        display_name: "test".to_string(),
        function_length: 0,
        has_simple_parameters: true,
        locals: (0..2)
            .map(|i| LocalDescriptor {
                name: format!("l{i}"),
                kind: rusty_js_ast::VariableKind::Var,
                depth: 0,
                top_level_lexical: false,
                script_global_var: false,
                pure_local_no_mirror: false,
            })
            .collect(),
        catch_param_names: Vec::new(),
        upvalues: Vec::new(),
        upvalue_binding_origins: None,
        declaration_binding_origin: None,
        rest_param_slot: None,
        arguments_slot: None,
        self_name_slot: None,
        self_name_is_immutable: false,
        param_prologue_end: 0,
        is_generator: false,
        line_starts: Vec::new().into(),
        source_map: Vec::new(),
        call_method_sites: Vec::new(),
        construct_tags: Vec::new(),
        source_url: String::new(),
        source_text: None,
        diagnostic_source_text: None,
        is_async: false,
        strict: false,
        is_method: false,
        arguments_forbidden: false,
        is_class_constructor: false,
    };
    let contract = rusty_js_jit::OsrScalarStorebackContract {
        payload_slots: vec![0, 1],
        i64_payload_slots: Vec::new(),
        object_payload_slots: Vec::new(),
        string_payload_slots: vec![0],
        storeback_slots: Some(vec![1]),
        storeback_suffix_literals: Vec::new(),
    };
    let compiled = rusty_js_jit::compile_function_osr_mixed_scalar_storeback(
        &proto,
        &[],
        &contract,
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
    )
    .expect("string-length fixture should compile");
    rusty_js_jit::deopt::set_active_owned_string_result_len_i64_fn(
        super::runtime_owned_string_result_len_i64,
    );
    let mut owned = OsrOwnedStringResults::default();
    let handle = owned.push(Rc::new(crate::value::JsString::from(String::from("hello"))));
    set_current_osr_owned_string_results(&mut owned);
    rusty_js_jit::deopt::set_current_deopt_sites(&compiled.deopt_sites);
    let _ = rusty_js_jit::take_last_deopt();
    let mut output = [0.0];
    assert!(compiled
        .func
        .call_osr_scalar_mixed_i64_storeback(
            &[handle, 0.0],
            &[handle.to_bits() as i64, 0],
            output.as_mut_ptr(),
        )
        .is_some());
    assert_eq!(output[0], 5.0);
    assert!(rusty_js_jit::take_last_deopt().is_none());
    clear_current_osr_owned_string_results();
    output[0] = 0.0;
    assert!(compiled
        .func
        .call_osr_scalar_mixed_i64_storeback(
            &[handle, 0.0],
            &[handle.to_bits() as i64, 0],
            output.as_mut_ptr(),
        )
        .is_some());
    assert_eq!(output[0], -1.0);
    let state = rusty_js_jit::take_last_deopt().expect("missing arena must record deopt");
    assert!(matches!(
        state.reason,
        rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id: 0 }
    ));
    assert_eq!(state.resume_pc, 0);
    assert!(state.local_values.is_empty());
    assert!(state.stack_values.is_empty());
    rusty_js_jit::deopt::clear_current_deopt_sites();

    let mut continuation = proto.clone();
    continuation.bytecode.pop();
    encode_op(&mut continuation.bytecode, Op::PushI32);
    encode_i32(&mut continuation.bytecode, 42);
    encode_op(&mut continuation.bytecode, Op::StoreLocal);
    encode_u16(&mut continuation.bytecode, 1);
    encode_op(&mut continuation.bytecode, Op::ReturnUndef);
    let compiled_continuation = rusty_js_jit::compile_function_osr_mixed_scalar_storeback(
        &continuation,
        &[],
        &contract,
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
    )
    .expect("post-helper continuation should compile");
    rusty_js_jit::deopt::set_current_deopt_sites(&compiled_continuation.deopt_sites);
    let _ = rusty_js_jit::take_last_deopt();
    output[0] = 0.0;
    assert!(compiled_continuation
        .func
        .call_osr_scalar_mixed_i64_storeback(
            &[handle, 0.0],
            &[handle.to_bits() as i64, 0],
            output.as_mut_ptr(),
        )
        .is_some());
    assert_eq!(
        output[0], 42.0,
        "generated instructions continued after helper failure"
    );
    assert!(rusty_js_jit::take_last_deopt().is_some());
    rusty_js_jit::deopt::clear_current_deopt_sites();
}

#[test]
fn osr_string_from_char_code_helper_requires_owned_result_table() {
    rusty_js_jit::deopt::set_active_string_from_char_code_fn(
        super::runtime_string_from_char_code_result,
    );
    let _ = rusty_js_jit::take_last_deopt();

    let result = rusty_js_jit::deopt::call_string_from_char_code(65.0);

    assert!(result.is_nan(), "no OSR result table should return NaN");
    assert!(
        rusty_js_jit::take_last_deopt().is_some(),
        "no OSR result table should record a deopt"
    );
}

#[test]
fn osr_string_from_char_code_helper_publishes_owned_result() {
    rusty_js_jit::deopt::set_active_string_from_char_code_fn(
        super::runtime_string_from_char_code_result,
    );
    let _ = rusty_js_jit::take_last_deopt();
    let snapshot = Value::String(Rc::new(crate::value::JsString::from(String::from("old"))));
    let mut owned = OsrOwnedStringResults::default();
    set_current_osr_owned_string_results(&mut owned);

    let handle = rusty_js_jit::deopt::call_string_from_char_code(65.0);

    clear_current_osr_owned_string_results();
    assert!(
        rusty_js_jit::take_last_deopt().is_none(),
        "active OSR result table should not deopt"
    );
    let result = box_to_value_with_owned_strings(handle, &snapshot, &mut owned);
    match &result {
        Value::String(s) => assert_eq!(
            s.as_str(),
            "A",
            "String.fromCharCode helper should publish an owned string result"
        ),
        other => panic!("expected Value::String, got {:?}", other),
    }
    let second = box_to_value_with_owned_strings(handle, &snapshot, &mut owned);
    match &second {
        Value::String(s) => assert_eq!(
            s.as_str(),
            "old",
            "published owned string result handle should be one-shot"
        ),
        other => panic!("expected Value::String fallback, got {:?}", other),
    }
}

#[test]
fn osr_getindex_string_helper_reads_lazy_regexp_result_slot() {
    rusty_js_jit::deopt::set_active_getindex_string_fn(super::runtime_getindex_string_on_object);
    let _ = rusty_js_jit::take_last_deopt();
    let mut rt = Runtime::new();
    let input = Rc::new(crate::value::JsString::from(String::from("ab12cd")));
    let arr = rt.alloc_object(crate::value::Object::new_array());
    {
        let o = rt.obj_mut(arr);
        o.array_dense = true;
        o.regexp_result_slots = Some(Box::new(crate::value::RegExpResultSlots::Captures {
            input,
            positions: Rc::new(vec![Some((2, 4))]),
        }));
    }
    let snapshot = Value::String(Rc::new(crate::value::JsString::from(String::from("old"))));
    let mut owned = OsrOwnedStringResults::default();
    let rt_ptr = &mut rt as *mut Runtime as usize;
    rusty_js_jit::set_current_runtime(rt_ptr);
    set_current_osr_owned_string_results(&mut owned);

    let handle = rusty_js_jit::deopt::call_getindex_string_on_object(arr.0 as i64, 0);
    let len = super::runtime_owned_string_result_len(handle);

    clear_current_osr_owned_string_results();
    rusty_js_jit::set_current_runtime(0);
    assert!(
        rusty_js_jit::take_last_deopt().is_none(),
        "lazy regexp result string read should not deopt"
    );
    assert_eq!(len, 2.0);
    let result = box_to_value_with_owned_strings(handle, &snapshot, &mut owned);
    match &result {
        Value::String(s) => assert_eq!(
            s.as_str(),
            "12",
            "lazy regexp result slot should publish the matched substring"
        ),
        other => panic!("expected Value::String, got {:?}", other),
    }
}

#[test]
fn indexed_write_status_preserves_packed_inbounds_and_refuses_oob() {
    let mut rt = Runtime::new();
    let array = rt.alloc_object(crate::value::Object::new_array());
    {
        let object = rt.obj_mut(array);
        object.array_dense = true;
        object.array_packed = true;
        object.array_packed_all_safe_i64 = true;
        object.dense_doubles.extend([1.0, 2.0]);
    }

    let _ = rusty_js_jit::take_last_deopt();
    rusty_js_jit::set_current_runtime(&mut rt as *mut Runtime as usize);

    let inbounds = super::runtime_setindex_on_object_status(array.0 as i64, 1, 7.0);
    assert_eq!(inbounds, rusty_js_jit::deopt::JIT_SETINDEX_STATUS_OK);
    assert_eq!(rt.obj(array).dense_doubles, vec![1.0, 7.0]);
    assert!(
        rusty_js_jit::take_last_deopt().is_none(),
        "in-bounds packed writes must not deopt"
    );

    let oob = super::runtime_setindex_on_object_status(array.0 as i64, 4, 9.0);
    rusty_js_jit::set_current_runtime(0);
    assert_eq!(oob, rusty_js_jit::deopt::JIT_SETINDEX_STATUS_MISS);
    assert_eq!(rt.obj(array).dense_doubles, vec![1.0, 7.0]);
    assert!(
        rusty_js_jit::take_last_deopt().is_some(),
        "out-of-bounds packed writes must signal the recovery path"
    );
}

#[test]
fn osr_owned_string_result_len_accepts_borrowed_string_domain_local() {
    let borrowed = Value::String(Rc::new(crate::value::JsString::from(String::from("token"))));
    let handle = unbox_arg_f64(&borrowed);
    let mut owned = OsrOwnedStringResults::default();
    set_current_osr_owned_string_results(&mut owned);

    let len = super::runtime_owned_string_result_len(handle);

    clear_current_osr_owned_string_results();
    assert!(
        rusty_js_jit::take_last_deopt().is_none(),
        "borrowed string-domain local length must not deopt through the owned-result bridge"
    );
    assert_eq!(len, 5.0);
}

#[test]
fn osr_owned_string_result_len_accepts_quieted_raw_borrowed_string_pointer() {
    let borrowed = Rc::new(crate::value::JsString::from(String::from("token")));
    let handle = f64::from_bits(Rc::as_ptr(&borrowed) as u64);
    let mut owned = OsrOwnedStringResults::default();
    set_current_osr_owned_string_results(&mut owned);

    let len = super::runtime_owned_string_result_len(handle);

    clear_current_osr_owned_string_results();
    assert!(
        rusty_js_jit::take_last_deopt().is_none(),
        "quieted raw borrowed string pointer length must not deopt"
    );
    assert_eq!(len, 5.0);
}

#[test]
fn osr_string_literal_helper_accepts_empty_null_pointer_payload() {
    let mut owned = OsrOwnedStringResults::default();
    set_current_osr_owned_string_results(&mut owned);

    let handle = super::runtime_string_literal_result(0, 0);

    clear_current_osr_owned_string_results();
    assert!(
        rusty_js_jit::take_last_deopt().is_none(),
        "empty string literals carry no bytes, so ptr=0,len=0 must stay in the literal ABI"
    );
    match owned.peek(handle) {
        Some(Value::String(s)) => assert_eq!(s.as_str(), ""),
        other => panic!("expected empty string literal handle, got {other:?}"),
    }
}

#[test]
fn osr_string_literal_helper_rejects_nonempty_null_pointer_payload() {
    let mut owned = OsrOwnedStringResults::default();
    set_current_osr_owned_string_results(&mut owned);

    let handle = super::runtime_string_literal_result(0, 1);

    clear_current_osr_owned_string_results();
    assert!(handle.is_nan());
    assert!(
        rusty_js_jit::take_last_deopt().is_some(),
        "non-empty string literals still require a valid borrowed byte pointer"
    );
}

#[test]
fn osr_quieted_borrowed_string_contract_reads_length_and_literal_eq() {
    let borrowed = Value::String(Rc::new(crate::value::JsString::from(String::from(
        "export",
    ))));
    let handle = unbox_arg_f64(&borrowed);
    let quieted = f64::from_bits(
        (handle.to_bits() & !((0xFu64) << VD_TAG_SHIFT))
            | ((VD_TAG_STRING | VD_TAG_OSR_STRING_RESULT) << VD_TAG_SHIFT),
    );

    assert_eq!(
        extract_boxed_tag(quieted),
        (VD_TAG_STRING | VD_TAG_OSR_STRING_RESULT) as u8
    );
    assert_eq!(osr_quieted_borrowed_string_len(quieted), Some(6));
    assert_eq!(
        osr_quieted_borrowed_string_eq_literal(quieted, "export"),
        Some(true)
    );
    assert_eq!(
        osr_quieted_borrowed_string_eq_literal(quieted, "function"),
        Some(false)
    );
}

#[test]
fn osr_quieted_borrowed_string_contract_reads_direct_byte_view() {
    let borrowed = Value::String(Rc::new(crate::value::JsString::from(String::from(
        "function",
    ))));
    let handle = unbox_arg_f64(&borrowed);
    let quieted = f64::from_bits(
        (handle.to_bits() & !((0xFu64) << VD_TAG_SHIFT))
            | ((VD_TAG_STRING | VD_TAG_OSR_STRING_RESULT) << VD_TAG_SHIFT),
    );

    let ptr = runtime_owned_string_result_direct_data_ptr(quieted);
    assert_ne!(ptr, 0);
    assert_eq!(runtime_owned_string_result_direct_len(quieted), 8);
    unsafe {
        assert_eq!(*((ptr as *const u8).add(0)), b'f');
        assert_eq!(*((ptr as *const u8).add(7)), b'n');
    }
}

#[test]
fn osr_quieted_borrowed_string_contract_rejects_owned_result_handles() {
    let mut owned = OsrOwnedStringResults::default();
    let handle = owned.push(Rc::new(crate::value::JsString::from(String::from(
        "export",
    ))));

    assert_eq!(extract_boxed_tag(handle), VD_TAG_OSR_STRING_RESULT as u8);
    assert_eq!(osr_quieted_borrowed_string_len(handle), None);
    assert_eq!(
        osr_quieted_borrowed_string_eq_literal(handle, "export"),
        None
    );
}

#[test]
fn site874_token_finalization_string_consumers_pack_branch_and_checksum() {
    let export = site874_token_finalization_pack("export");
    let function = site874_token_finalization_pack("function");
    let konst = site874_token_finalization_pack("const");
    let other = site874_token_finalization_pack("identifier");
    let empty = site874_token_finalization_pack("");

    assert_ne!(export, SITE874_TOKEN_FINALIZATION_DEOPT_SENTINEL);
    assert_eq!(
        site874_token_finalization_kind(export),
        SITE874_TOKEN_KIND_EXPORT
    );
    assert_eq!(
        site874_token_finalization_kind(function),
        SITE874_TOKEN_KIND_FUNCTION
    );
    assert_eq!(
        site874_token_finalization_kind(konst),
        SITE874_TOKEN_KIND_CONST
    );
    assert_eq!(
        site874_token_finalization_kind(other),
        SITE874_TOKEN_KIND_OTHER
    );
    assert_eq!(
        site874_token_finalization_kind(empty),
        SITE874_TOKEN_KIND_OTHER
    );
    assert_ne!((export as u64) & SITE874_TOKEN_FINALIZATION_NONEMPTY_BIT, 0);
    assert_eq!((empty as u64) & SITE874_TOKEN_FINALIZATION_NONEMPTY_BIT, 0);
    assert_eq!(
        site874_token_finalization_checksum_delta(export),
        13171,
        "export checksum contribution is sum(charCodeAt(j) * (j + 17))"
    );
    assert_eq!(site874_token_finalization_checksum_delta(function), 17849);
    assert_eq!(site874_token_finalization_checksum_delta(konst), 10507);
}

#[test]
fn site874_token_finalization_string_consumers_accept_borrowed_quieted_and_owned_tokens() {
    let borrowed = Value::String(Rc::new(crate::value::JsString::from(String::from(
        "export",
    ))));
    let handle = unbox_arg_f64(&borrowed);
    let quieted = f64::from_bits(
        (handle.to_bits() & !((0xFu64) << VD_TAG_SHIFT))
            | ((VD_TAG_STRING | VD_TAG_OSR_STRING_RESULT) << VD_TAG_SHIFT),
    );
    let mut owned = OsrOwnedStringResults::default();
    let owned_handle = owned.push(Rc::new(crate::value::JsString::from(String::from(
        "function",
    ))));
    set_current_osr_owned_string_results(&mut owned);

    let borrowed_pack = super::runtime_site874_token_finalization_string_consumers(handle);
    let quieted_pack = super::runtime_site874_token_finalization_string_consumers(quieted);
    let owned_pack = super::runtime_site874_token_finalization_string_consumers(owned_handle);

    clear_current_osr_owned_string_results();
    assert!(rusty_js_jit::take_last_deopt().is_none());
    assert_eq!(
        site874_token_finalization_kind(borrowed_pack),
        SITE874_TOKEN_KIND_EXPORT
    );
    assert_eq!(
        site874_token_finalization_kind(quieted_pack),
        SITE874_TOKEN_KIND_EXPORT
    );
    assert_eq!(
        site874_token_finalization_kind(owned_pack),
        SITE874_TOKEN_KIND_FUNCTION
    );
}

#[test]
fn site874_token_finalization_string_consumers_deopts_on_non_string_token() {
    let packed = super::runtime_site874_token_finalization_string_consumers(42.0);
    assert_eq!(packed, SITE874_TOKEN_FINALIZATION_DEOPT_SENTINEL);
    assert!(
        rusty_js_jit::take_last_deopt().is_some(),
        "non-string token must produce a synthetic deopt sentinel"
    );
}

#[test]
fn site874_word_run_continuation_packs_suffix_kind_and_checksum() {
    let packed = site874_word_run_continuation_pack("export const value", "cons", 7)
        .expect("word-run continuation should pack the completed token");

    assert_eq!(
        site874_word_run_continuation_consumed_units(packed),
        1,
        "only the residual 't' remains when entering at p=7"
    );
    assert_eq!(
        site874_token_finalization_kind(packed),
        SITE874_TOKEN_KIND_CONST
    );
    assert_eq!(
        site874_token_finalization_checksum_delta(packed),
        10507,
        "completed token must classify/checksum as the same 'const' token"
    );
}

#[test]
fn site874_word_run_continuation_accepts_borrowed_and_owned_strings() {
    let source = Value::String(Rc::new(crate::value::JsString::from(String::from(
        "export const value",
    ))));
    let token = Value::String(Rc::new(crate::value::JsString::from(String::from("cons"))));
    let source_handle = unbox_arg_f64(&source);
    let token_borrowed_handle = unbox_arg_f64(&token);
    let mut owned = OsrOwnedStringResults::default();
    let token_owned_handle =
        owned.push(Rc::new(crate::value::JsString::from(String::from("cons"))));
    set_current_osr_owned_string_results(&mut owned);

    let borrowed_pack = super::runtime_site874_word_run_continuation_pack(
        source_handle,
        token_borrowed_handle,
        7.0,
    );
    let owned_pack =
        super::runtime_site874_word_run_continuation_pack(source_handle, token_owned_handle, 7.0);

    clear_current_osr_owned_string_results();
    assert!(rusty_js_jit::take_last_deopt().is_none());
    assert_eq!(
        site874_word_run_continuation_consumed_units(borrowed_pack),
        1
    );
    assert_eq!(site874_word_run_continuation_consumed_units(owned_pack), 1);
    assert_eq!(
        site874_token_finalization_kind(borrowed_pack),
        SITE874_TOKEN_KIND_CONST
    );
    assert_eq!(
        site874_token_finalization_kind(owned_pack),
        SITE874_TOKEN_KIND_CONST
    );
}

#[test]
fn regexp_exec_arg_reuses_owned_string_handle() {
    let input = Rc::new(crate::value::JsString::from(String::from("alpha beta")));
    let mut owned = OsrOwnedStringResults::default();
    let handle = owned.push(input.clone());
    set_current_osr_owned_string_results(&mut owned);

    let first = super::runtime_regexp_exec_arg_to_jsstring(handle);
    let second = super::runtime_regexp_exec_arg_to_jsstring(handle);

    clear_current_osr_owned_string_results();
    assert_eq!(first.as_ref().map(|s| s.as_str()), Some("alpha beta"));
    assert_eq!(second.as_ref().map(|s| s.as_str()), Some("alpha beta"));
    match owned.peek(handle) {
        Some(Value::String(s)) => assert_eq!(s.as_str(), "alpha beta"),
        other => panic!("RegExp exec argument conversion consumed payload: {other:?}"),
    }
}

#[test]
fn osr_string_concat_helper_requires_owned_result_table() {
    rusty_js_jit::deopt::set_active_string_concat_owned_result_fn(
        super::runtime_string_concat_owned_result,
    );
    let _ = rusty_js_jit::take_last_deopt();
    let left = Value::String(Rc::new(crate::value::JsString::from(String::from("a"))));
    let right = Value::String(Rc::new(crate::value::JsString::from(String::from("b"))));

    let result = rusty_js_jit::deopt::call_string_concat_owned_result(
        unbox_arg_f64(&left),
        unbox_arg_f64(&right),
    );

    assert!(result.is_nan(), "no OSR result table should return NaN");
    assert!(
        rusty_js_jit::take_last_deopt().is_some(),
        "no OSR result table should record a deopt"
    );
}

#[test]
fn osr_string_concat_helper_combines_borrowed_and_owned_result() {
    rusty_js_jit::deopt::set_active_string_concat_owned_result_fn(
        super::runtime_string_concat_owned_result,
    );
    let _ = rusty_js_jit::take_last_deopt();
    let left = Value::String(Rc::new(crate::value::JsString::from(String::from("A"))));
    let right = Rc::new(crate::value::JsString::from(String::from("B")));
    let snapshot = Value::String(Rc::new(crate::value::JsString::from(String::from("old"))));
    let mut owned = OsrOwnedStringResults::default();
    let right_handle = owned.push(right);
    set_current_osr_owned_string_results(&mut owned);

    let handle =
        rusty_js_jit::deopt::call_string_concat_owned_result(unbox_arg_f64(&left), right_handle);

    clear_current_osr_owned_string_results();
    assert!(
        rusty_js_jit::take_last_deopt().is_none(),
        "borrowed+owned concat should not deopt"
    );
    let result = box_to_value_with_owned_strings(handle, &snapshot, &mut owned);
    match &result {
        Value::String(s) => assert_eq!(s.as_str(), "AB"),
        other => panic!("expected Value::String, got {:?}", other),
    }
}

#[test]
fn osr_string_concat_helper_combines_owned_result_chain() {
    rusty_js_jit::deopt::set_active_string_concat_owned_result_fn(
        super::runtime_string_concat_owned_result,
    );
    let _ = rusty_js_jit::take_last_deopt();
    let snapshot = Value::String(Rc::new(crate::value::JsString::from(String::from("old"))));
    let mut owned = OsrOwnedStringResults::default();
    let left_handle = owned.push(Rc::new(crate::value::JsString::from(String::from("AB"))));
    let right_handle = owned.push(Rc::new(crate::value::JsString::from(String::from("C"))));
    set_current_osr_owned_string_results(&mut owned);

    let handle = rusty_js_jit::deopt::call_string_concat_owned_result(left_handle, right_handle);

    clear_current_osr_owned_string_results();
    assert!(
        rusty_js_jit::take_last_deopt().is_none(),
        "owned+owned concat should not deopt"
    );
    let result = box_to_value_with_owned_strings(handle, &snapshot, &mut owned);
    match &result {
        Value::String(s) => assert_eq!(s.as_str(), "ABC"),
        other => panic!("expected Value::String, got {:?}", other),
    }
}

#[test]
fn osr_string_concat_preserve_right_keeps_reused_owned_handle_live() {
    rusty_js_jit::deopt::set_active_string_concat_owned_value_preserve_right_fn(
        super::runtime_string_concat_owned_value_preserve_right,
    );
    let _ = rusty_js_jit::take_last_deopt();
    let mut owned = OsrOwnedStringResults::default();
    let left_handle = owned.push(Rc::new(crate::value::JsString::from(String::from("pre"))));
    let right_handle = owned.push(Rc::new(crate::value::JsString::from(String::from("fix"))));
    set_current_osr_owned_string_results(&mut owned);

    let combined = rusty_js_jit::deopt::call_string_concat_owned_value_preserve_right(
        left_handle,
        right_handle,
    );
    let right_len = super::runtime_owned_string_result_len(right_handle);

    clear_current_osr_owned_string_results();
    assert!(
        rusty_js_jit::take_last_deopt().is_none(),
        "preserve-right concat should not consume the reused RHS handle"
    );
    assert_eq!(right_len, 3.0);
    match owned.peek(combined) {
        Some(Value::String(s)) => assert_eq!(s.as_str(), "prefix"),
        other => panic!("expected combined owned string, got {:?}", other),
    }
    match owned.peek(right_handle) {
        Some(Value::String(s)) => assert_eq!(s.as_str(), "fix"),
        other => panic!("expected RHS handle to remain live, got {:?}", other),
    }
}

#[test]
fn osr_owned_string_result_direct_view_exposes_ascii_bytes() {
    rusty_js_jit::deopt::set_active_owned_string_result_direct_data_ptr_fn(
        super::runtime_owned_string_result_direct_data_ptr,
    );
    rusty_js_jit::deopt::set_active_owned_string_result_direct_len_fn(
        super::runtime_owned_string_result_direct_len,
    );
    let mut owned = OsrOwnedStringResults::default();
    let handle = owned.push(Rc::new(crate::value::JsString::from(String::from("ABC"))));
    set_current_osr_owned_string_results(&mut owned);

    let len = rusty_js_jit::deopt::call_owned_string_result_direct_len(handle);
    let ptr = rusty_js_jit::deopt::call_owned_string_result_direct_data_ptr(handle) as *const u8;

    clear_current_osr_owned_string_results();
    assert_eq!(len, 3);
    assert!(
        !ptr.is_null(),
        "owned ASCII direct view should expose bytes"
    );

    let bytes = unsafe { std::slice::from_raw_parts(ptr, 3) };
    assert_eq!(bytes, b"ABC");
}

#[test]
fn osr_string_direct_view_exposes_ascii_bytes() {
    rusty_js_jit::deopt::set_active_string_direct_kind_fn(super::runtime_string_direct_kind);
    rusty_js_jit::deopt::set_active_string_direct_data_ptr_fn(
        super::runtime_string_direct_data_ptr,
    );
    rusty_js_jit::deopt::set_active_string_direct_len_fn(super::runtime_string_direct_len);
    let s = Rc::new(crate::value::JsString::from(String::from("ABC")));
    let _keepalive = Value::String(s.clone());
    let encoded = unbox_arg_f64(&_keepalive);
    let payload = extract_boxed_payload(encoded) as i64;

    assert_eq!(rusty_js_jit::deopt::call_string_direct_kind(payload), 1);
    assert_eq!(rusty_js_jit::deopt::call_string_direct_len(payload), 3);
    let ptr = rusty_js_jit::deopt::call_string_direct_data_ptr(payload) as *const u8;
    assert!(!ptr.is_null(), "ASCII direct view should expose a data ptr");

    let bytes = unsafe { std::slice::from_raw_parts(ptr, 3) };
    assert_eq!(bytes, b"ABC");
}

#[test]
fn lejit_char_code_fallback_uses_utf16_units() {
    let astral = Rc::new(crate::value::JsString::from(String::from("a😀é")));
    let astral_ptr = Rc::as_ptr(&astral) as i64;
    assert_eq!(super::runtime_string_len(astral_ptr), 4.0);
    assert_eq!(super::runtime_string_char_code_at(astral_ptr, 0), 97.0);
    assert_eq!(
        super::runtime_string_char_code_at(astral_ptr, 1),
        0xD83D as f64
    );
    assert_eq!(
        super::runtime_string_char_code_at(astral_ptr, 2),
        0xDE00 as f64
    );
    assert_eq!(
        super::runtime_string_char_code_at(astral_ptr, 3),
        0x00E9 as f64
    );
    assert!(super::runtime_string_char_code_at(astral_ptr, 4).is_nan());

    let mut rt = Runtime::new();
    let value = Value::String(astral.clone());
    assert!(matches!(
        rt.string_proto_char_code_at_via(&value, &Value::Number(1.0)),
        Ok(Value::Number(n)) if n == 0xD83D as f64
    ));
    assert!(matches!(
        rt.string_proto_char_code_at_via(&value, &Value::Number(2.0)),
        Ok(Value::Number(n)) if n == 0xDE00 as f64
    ));

    let lone = Rc::new(crate::value::JsString::from_code_units(vec![
        0xD800,
        b'x' as u16,
    ]));
    let lone_ptr = Rc::as_ptr(&lone) as i64;
    assert_eq!(super::runtime_string_len(lone_ptr), 2.0);
    assert_eq!(
        super::runtime_string_char_code_at(lone_ptr, 0),
        0xD800 as f64
    );
    assert_eq!(super::runtime_string_char_code_at(lone_ptr, 1), b'x' as f64);
}

#[test]
fn osr_string_direct_view_rejects_non_ascii_wellformed() {
    rusty_js_jit::deopt::set_active_string_direct_kind_fn(super::runtime_string_direct_kind);
    rusty_js_jit::deopt::set_active_string_direct_data_ptr_fn(
        super::runtime_string_direct_data_ptr,
    );
    rusty_js_jit::deopt::set_active_string_direct_len_fn(super::runtime_string_direct_len);
    let s = Rc::new(crate::value::JsString::from(String::from("é")));
    let _keepalive = Value::String(s.clone());
    let encoded = unbox_arg_f64(&_keepalive);
    let payload = extract_boxed_payload(encoded) as i64;

    assert_eq!(rusty_js_jit::deopt::call_string_direct_kind(payload), 0);
    assert_eq!(rusty_js_jit::deopt::call_string_direct_len(payload), 0);
    assert_eq!(rusty_js_jit::deopt::call_string_direct_data_ptr(payload), 0);
}

#[test]
fn osr_string_direct_view_rejects_wtf16() {
    rusty_js_jit::deopt::set_active_string_direct_kind_fn(super::runtime_string_direct_kind);
    rusty_js_jit::deopt::set_active_string_direct_data_ptr_fn(
        super::runtime_string_direct_data_ptr,
    );
    rusty_js_jit::deopt::set_active_string_direct_len_fn(super::runtime_string_direct_len);
    let s = Rc::new(crate::value::JsString::from_code_units(vec![0xD800]));
    let _keepalive = Value::String(s.clone());
    let encoded = unbox_arg_f64(&_keepalive);
    let payload = extract_boxed_payload(encoded) as i64;

    assert_eq!(rusty_js_jit::deopt::call_string_direct_kind(payload), 0);
    assert_eq!(rusty_js_jit::deopt::call_string_direct_len(payload), 0);
    assert_eq!(rusty_js_jit::deopt::call_string_direct_data_ptr(payload), 0);
}

#[test]
fn osr_string_direct_entry_guard_accepts_byte_backed_strings_only() {
    let ascii = Value::String(Rc::new(crate::value::JsString::from(String::from("ABC"))));
    let latin1 = Value::String(Rc::new(crate::value::JsString::from_latin1_bytes(vec![
        0, 0x7f, 0x80, 0xff,
    ])));
    let utf8_non_ascii = Value::String(Rc::new(crate::value::JsString::from(String::from("é"))));
    let wtf16 = Value::String(Rc::new(crate::value::JsString::from_code_units(vec![
        0xD800,
    ])));

    assert!(super::string_direct_byte_value_supported(&ascii));
    assert!(super::string_direct_byte_value_supported(&latin1));
    assert!(!super::string_direct_byte_value_supported(&utf8_non_ascii));
    assert!(!super::string_direct_byte_value_supported(&wtf16));
    assert!(!super::string_direct_byte_value_supported(&Value::Number(
        3.0
    )));
}

#[test]
fn osr_box_to_value_object_snapshot_preserved() {
    let snapshot = Value::Object(rusty_js_gc::ObjectId(42));
    let result = box_to_value(0.0, &snapshot);
    match result {
        Value::Object(id) => assert_eq!(
            id.0, 42,
            "Object snapshot should round-trip as identical id"
        ),
        _ => panic!("expected Value::Object, got {:?}", result),
    }
}

#[test]
fn osr_box_to_value_undefined_snapshot_preserved() {
    let snapshot = Value::Undefined;
    let result = box_to_value(99.0, &snapshot);
    assert!(
        matches!(result, Value::Undefined),
        "Undefined snapshot should be preserved regardless of f64 value"
    );
}

#[test]
fn jit_object_push_remembers_young_value() {
    let mut rt = Runtime::new();
    let root = rt.alloc_object(crate::value::Object::new_ordinary());
    let array = rt.alloc_object(crate::value::Object::new_array());
    rt.obj_mut(array).array_dense = true;
    rt.global_object = Some(root);
    rt.object_set(root, "array".into(), Value::Object(array));

    assert!(rt.begin_young_cohort_at_safepoint());
    let retained = rt.alloc_object(crate::value::Object::new_ordinary());
    let unrelated = rt.alloc_object(crate::value::Object::new_ordinary());
    rusty_js_jit::set_current_runtime(&mut rt as *mut Runtime as usize);
    let length = super::runtime_array_push1_obj(array.0 as i64, retained.0 as i64);
    rusty_js_jit::set_current_runtime(0);

    assert_eq!(length, 1.0);
    assert_eq!(rt.collect_young_cohort_at_safepoint_for_test(), Some(1));
    assert!(rt.heap.get(retained).is_some());
    assert!(rt.heap.get(unrelated).is_none());
}
