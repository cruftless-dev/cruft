use super::*;

#[test]
fn mixed_domain_object_identity_wins_over_string_result_overlap() {
    let mut slots = MixedDomainSlots::default();
    slots.string_slots.push(6);
    slots.object_slots.push(6);

    assert_eq!(local_domains(7, &slots)[6], LocalDomain::ObjectBits);
}

#[test]
fn exec_receiver_projection_overrides_a_preexisting_string_hint() {
    let exec_idx = crate::ic_table::lookup_by_key("exec").expect("regexp exec IC entry") as u8;
    let parsed = vec![
        (0, ParsedOp::LoadLocal(6)),
        (3, ParsedOp::Dup),
        (4, ParsedOp::IcMethodResolve(exec_idx)),
    ];
    let mut slots = MixedDomainSlots::default();
    slots.string_slots.push(6);

    apply_exec_receiver_object_domain_projection(&parsed, &mut slots);

    assert_eq!(local_domains(7, &slots)[6], LocalDomain::ObjectBits);
    assert!(!slots.string_slots.contains(&6));
}

#[test]
fn mixed_domain_slots_propagates_object_copy_temporaries() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::GetPropOnObject(66)),
        (16, ParsedOp::Pop),
        (19, ParsedOp::LoadLocal(3)),
        (22, ParsedOp::StoreLocal(11)),
        (25, ParsedOp::LoadLocal(11)),
        (28, ParsedOp::GetPropOnObject(70)),
        (31, ParsedOp::Return),
    ];

    let slots = mixed_domain_slots(&parsed, &[]);

    assert!(slots.object_slots.contains(&3));
    assert!(slots.object_slots.contains(&11));
    assert!(!slots.f64_slots.contains(&11));
    assert!(!slots.i64_slots.contains(&11));
}

#[test]
fn mixed_domain_slots_marks_method0_receiver_local_object() {
    let parsed = vec![
        (20, ParsedOp::LoadLocal(0)),
        (23, ParsedOp::Dup),
        (24, ParsedOp::DeadMethodPlaceholder),
        (27, ParsedOp::CallObjectMethod0ObjRet { prop_idx: 4 }),
        (29, ParsedOp::StoreLocal(2)),
        (32, ParsedOp::Return),
    ];

    let slots = mixed_domain_slots(&parsed, &[]);

    assert!(
        slots.object_slots.contains(&0),
        "method0 receiver local must enter generated code as object bits"
    );
}

#[test]
fn mixed_domain_slots_marks_push_this_branch_temporaries_object() {
    let parsed = vec![
        (0, ParsedOp::PushThis),
        (1, ParsedOp::StoreLocal(0)),
        (4, ParsedOp::LoadLocal(0)),
        (7, ParsedOp::GetPropOnObject(67)),
        (10, ParsedOp::PushThis),
        (11, ParsedOp::Dup),
        (12, ParsedOp::DeadMethodPlaceholder),
        (15, ParsedOp::CallObjectMethod0NumRet { prop_idx: 68 }),
        (17, ParsedOp::Sub),
        (18, ParsedOp::SetPropOnObject(67)),
        (21, ParsedOp::Pop),
        (22, ParsedOp::Jump(84)),
        (53, ParsedOp::PushThis),
        (54, ParsedOp::StoreLocal(2)),
        (57, ParsedOp::LoadLocal(2)),
        (60, ParsedOp::GetPropOnObject(67)),
        (63, ParsedOp::PushThis),
        (64, ParsedOp::Dup),
        (65, ParsedOp::DeadMethodPlaceholder),
        (68, ParsedOp::CallObjectMethod0NumRet { prop_idx: 68 }),
        (70, ParsedOp::Sub),
        (71, ParsedOp::StoreLocal(3)),
        (74, ParsedOp::LoadLocal(2)),
        (77, ParsedOp::LoadLocal(3)),
        (80, ParsedOp::SetPropOnObject(67)),
        (83, ParsedOp::Pop),
    ];

    let slots = mixed_domain_slots(&parsed, &[]);

    assert!(
        slots.object_slots.contains(&0),
        "entry this temporary must enter generated code as object bits"
    );
    assert!(
        slots.object_slots.contains(&2),
        "branch-local this temporary must enter generated code as object bits"
    );
    assert!(
        !slots.object_slots.contains(&3),
        "numeric branch result must not be promoted to object bits"
    );
}

#[test]
fn mixed_domain_slots_rejects_reused_string_local_with_numeric_store() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::GetPropStringOnObject(66)),
        (6, ParsedOp::StoreLocal(2)),
        (9, ParsedOp::PushI32(32)),
        (11, ParsedOp::StoreLocal(2)),
        (14, ParsedOp::LoadLocal(2)),
        (
            17,
            ParsedOp::IcPropertyGet(
                crate::ic_table::lookup_by_key("length").expect("length IC entry"),
            ),
        ),
        (20, ParsedOp::Return),
    ];

    let slots = mixed_domain_slots(&parsed, &[]);

    assert!(
        !slots.string_slots.contains(&2),
        "a local with a later numeric store must not retain OwnedStringResult domain"
    );
    assert!(
        local_domains(3, &slots)[2] != LocalDomain::OwnedStringResult,
        "the reused numeric discriminator local must not lower as OwnedStringResult"
    );
}

#[test]
fn generic_ic_domain_marks_string_repeat_as_owned_string_result() {
    let mut stack_domains = vec![
        LocalDomain::OwnedStringResult,
        LocalDomain::RawF64,
        LocalDomain::SafeI64,
    ];

    generic_ic_mixed_domain_update(
        &mut stack_domains,
        crate::ic_table::IcEntryKind::MethodCall { arity: 1 },
        "repeat",
    )
    .expect("repeat domain update should consume receiver/sentinel/count");

    assert_eq!(stack_domains, vec![LocalDomain::OwnedStringResult]);
    let repeat_idx = crate::ic_table::lookup_by_key("repeat").expect("repeat IC entry");
    assert_eq!(
        ic_method_result_origin(repeat_idx),
        Some(Origin::OwnedStringResult)
    );
}

#[test]
fn mdoa_ext1_classifies_object_index_and_accumulator_slots() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::GetIndex);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::Inc);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::ReturnUndef);

    let proto = osr_proto_with_locals(bc, 3);
    let jit = compile_function_osr(&proto).expect("mixed-domain OSR body should compile");
    assert_eq!(
        jit.mixed_domain_slots,
        MixedDomainSlots {
            object_slots: vec![0],
            object_or_null_slots: Vec::new(),
            i64_slots: vec![1],
            f64_slots: vec![2],
            string_slots: vec![],
            boolean_slots: vec![],
        }
    );
}

#[test]
fn mdoa_getprop_receiver_uses_object_domain_and_restores_number_domain() {
    let mut constants = ConstantsPool::new();
    let e_idx = constants.intern(Constant::String("e".to_string()));
    let mut bc = Vec::new();

    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::GetIndex);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 3);

    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, e_idx);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::ReturnUndef);

    let mut proto = osr_proto_with_locals(bc, 4);
    proto.constants = constants;
    let jit = compile_function_osr(&proto)
        .expect("mixed-domain GetProp receiver/result domains should compile");
    assert!(jit.mixed_domain_osr);
    assert!(
        jit.mixed_domain_slots.object_slots.contains(&0),
        "array receiver should be object-domain: {:?}",
        jit.mixed_domain_slots
    );
    assert!(
        jit.mixed_domain_slots.object_slots.contains(&3),
        "row loaded from arr[i] should remain object-domain: {:?}",
        jit.mixed_domain_slots
    );
    assert!(
        jit.mixed_domain_slots.i64_slots.contains(&1),
        "index slot should be SafeI64: {:?}",
        jit.mixed_domain_slots
    );
    assert!(
        jit.mixed_domain_slots.f64_slots.contains(&2),
        "accumulator should stay numeric: {:?}",
        jit.mixed_domain_slots
    );
}

#[test]
fn mwor_mdoa_classifies_single_write_receiver_and_postinc_slots() {
    let mut constants = ConstantsPool::new();
    let x_idx = constants.intern(Constant::String("x".to_string()));
    let mut bc = Vec::new();

    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 4);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Lt);
    encode_op(&mut bc, Op::JumpIfFalse);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 4);
    encode_op(&mut bc, Op::SetProp);
    encode_u16(&mut bc, x_idx);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 4);
    encode_op(&mut bc, Op::ToNumeric);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 6);
    encode_op(&mut bc, Op::Inc);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 7);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 7);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 4);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 6);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::ReturnUndef);

    let parsed = parse_bytecode(&bc, &constants, &[]).expect("single-write loop should parse");
    let slots = mixed_domain_slots(&parsed, &[]);
    assert_eq!(slots.object_slots, vec![3]);
    assert!(
        slots.i64_slots.contains(&0)
            && slots.i64_slots.contains(&4)
            && slots.i64_slots.contains(&6)
            && slots.i64_slots.contains(&7),
        "expected loop bound, induction, and postinc temps to be SafeI64, got {slots:?}"
    );
    assert!(
        !slots.f64_slots.contains(&4)
            && !slots.f64_slots.contains(&6)
            && !slots.f64_slots.contains(&7),
        "SafeI64 loop slots must not also be f64 slots: {slots:?}"
    );

    let mut proto = osr_proto_with_locals(bc, 8);
    proto.constants = constants;
    let jit = compile_function_osr(&proto)
        .expect("single-write loop should compile with MWOR-backed MDOA");
    assert_eq!(jit.mixed_domain_slots.object_slots, vec![3]);
    assert!(jit.mixed_domain_slots.i64_slots.contains(&0));
    assert!(jit.mixed_domain_slots.i64_slots.contains(&4));
}

#[test]
fn mdoa_ext3a_maps_mixed_slots_to_local_domains() {
    let slots = MixedDomainSlots {
        object_slots: vec![0],
        object_or_null_slots: Vec::new(),
        i64_slots: vec![1, 4],
        f64_slots: vec![2],
        string_slots: vec![],
        boolean_slots: vec![],
    };
    assert_eq!(
        local_domains(5, &slots),
        vec![
            LocalDomain::ObjectBits,
            LocalDomain::SafeI64,
            LocalDomain::NumberF64,
            LocalDomain::RawF64,
            LocalDomain::SafeI64,
        ]
    );
}

#[test]
fn mdoa_return_local_numeric_overwrite_sheds_stale_object_domain() {
    let parsed = vec![
        (
            0,
            ParsedOp::StableCalleePreload {
                upvalue_slot: 1,
                local_slot: 3,
            },
        ),
        (6, ParsedOp::LoadLocal(3)),
        (
            9,
            ParsedOp::CallDirect {
                arity: 0,
                callee_slot: 3,
            },
        ),
        (11, ParsedOp::InitLocal(0)),
        (14, ParsedOp::LoadLocal(0)),
        (17, ParsedOp::PushI32(33)),
        (22, ParsedOp::Mul),
        (
            23,
            ParsedOp::StableCalleePreload {
                upvalue_slot: 1,
                local_slot: 6,
            },
        ),
        (29, ParsedOp::LoadLocal(6)),
        (
            32,
            ParsedOp::CallDirect {
                arity: 0,
                callee_slot: 6,
            },
        ),
        (34, ParsedOp::BitXor),
        (35, ParsedOp::PushI32(0)),
        (40, ParsedOp::UShr),
        (41, ParsedOp::Dup),
        (42, ParsedOp::StoreLocal(0)),
        (45, ParsedOp::LoadLocal(0)),
        (48, ParsedOp::Return),
        (49, ParsedOp::ReturnUndef),
    ];

    let slots = mixed_domain_slots(&parsed, &[]);
    assert!(
        !slots.object_slots.contains(&0),
        "returned numeric overwrite must not require object value-return transport: {slots:?}"
    );
    assert!(
        slots.f64_slots.contains(&0),
        "returned accumulator should stay NumberF64 to avoid integer overflow deopt poisoning: {slots:?}"
    );
}

#[test]
fn stable_direct0_numeric_return_fact_sheds_result_object_domain() {
    let parsed = vec![
        (
            0,
            ParsedOp::StableCalleePreload {
                upvalue_slot: 1,
                local_slot: 5,
            },
        ),
        (6, ParsedOp::LoadLocal(5)),
        (
            9,
            ParsedOp::CallDirect {
                arity: 0,
                callee_slot: 5,
            },
        ),
        (11, ParsedOp::InitLocal(0)),
        (14, ParsedOp::LoadLocal(0)),
        (17, ParsedOp::PushI32(97)),
        (22, ParsedOp::Ge),
        (23, ParsedOp::JumpIfFalse(40)),
        (28, ParsedOp::LoadLocal(0)),
        (31, ParsedOp::Return),
        (40, ParsedOp::PushI32(0)),
        (45, ParsedOp::Return),
    ];
    let stable_callee_preloads = vec![StableCalleePreloadSpec {
        callee_slot: 5,
        callee_payload: 42,
        object_return_nonnull_guard_factory: false,
        string_return_arity: None,
        numeric_return_arity: Some(0),
        object_arg_param_mask: 0,
        object_mutation_arg_param_mask: 0,
        bytecode_effect_descriptor: None,
        pure_primitive_boolean_predicate_effect: false,
    }];
    let mut slots = mixed_domain_slots(&parsed, &[]);
    for (_, _, dst_slot) in direct_call_numeric_return_store_sites(&parsed, &stable_callee_preloads)
    {
        push_unique_sorted(&mut slots.f64_slots, dst_slot);
        slots.object_slots.retain(|slot| *slot != dst_slot);
    }

    assert!(
        !slots.object_slots.contains(&0),
        "stable direct0 numeric-return fact must clear stale object result taint: {slots:?}"
    );
    assert!(
        slots.f64_slots.contains(&0),
        "stable direct0 numeric-return fact should publish NumberF64 result: {slots:?}"
    );
}

#[test]
fn siper_classifies_owned_string_writeback_slot_outside_f64_guard() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::LoadLocal(4)),
        (
            6,
            ParsedOp::PrimitiveStringIndexRead {
                predicate_pc: 0,
                accumulator_slot: 3,
                receiver_slot: 0,
                index_slot: 4,
            },
        ),
        (7, ParsedOp::StoreLocal(5)),
        (10, ParsedOp::StringConcatOwnedResult { left_slot: 3 }),
        (11, ParsedOp::StoreLocal(3)),
        (14, ParsedOp::ReturnUndef),
    ];

    assert_eq!(
        mixed_domain_slots(&parsed, &[]),
        MixedDomainSlots {
            object_slots: vec![],
            object_or_null_slots: Vec::new(),
            i64_slots: vec![],
            f64_slots: vec![],

            string_slots: vec![0, 3, 5],
            boolean_slots: vec![],
        }
    );
    assert_eq!(
        local_domains(6, &mixed_domain_slots(&parsed, &[]))[3],
        LocalDomain::OwnedStringResult
    );
}

#[test]
fn primitive_string_index_dup_store_classifies_owned_string_writeback_slot() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::LoadLocal(4)),
        (
            6,
            ParsedOp::PrimitiveStringIndexRead {
                predicate_pc: 135,
                accumulator_slot: 5,
                receiver_slot: 0,
                index_slot: 4,
            },
        ),
        (7, ParsedOp::Dup),
        (8, ParsedOp::StoreLocal(5)),
        (11, ParsedOp::Pop),
        (12, ParsedOp::ReturnUndef),
    ];

    let slots = mixed_domain_slots(&parsed, &[]);
    assert!(
        slots.string_slots.contains(&5),
        "PrimitiveStringIndexRead value stored through Dup must remain string-domain: {slots:?}"
    );
    assert!(
        !slots.f64_slots.contains(&5),
        "PrimitiveStringIndexRead value stored through Dup must not be f64-domain: {slots:?}"
    );
}

#[test]
fn mdoa_ext3b_marks_opt_in_mixed_osr_compile_path() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::GetIndex);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::ReturnUndef);

    let proto = osr_proto_with_locals(bc, 3);
    let jit = compile_function_inner(&proto, true, false, true)
        .expect("mixed-domain OSR path should accept classified indexed-read body");
    assert!(jit.mixed_domain_osr);
    assert_eq!(
        jit.mixed_domain_slots,
        MixedDomainSlots {
            object_slots: vec![0],
            object_or_null_slots: Vec::new(),
            i64_slots: vec![1],
            f64_slots: vec![2],
            string_slots: vec![],
            boolean_slots: vec![],
        }
    );
}

#[test]
fn mdoa_ext75_default_compile_path_preserves_opt_out() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::GetIndex);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::ReturnUndef);

    let proto = osr_proto_with_locals(bc.clone(), 3);
    std::env::remove_var("CRUFT_LEJIT_MDOA");
    let default_jit =
        compile_function_osr(&proto).expect("default MDOA path should compile mixed body");
    assert!(default_jit.mixed_domain_osr);

    std::env::set_var("CRUFT_LEJIT_MDOA", "0");
    let opt_out_proto = osr_proto_with_locals(bc, 3);
    let opt_out_jit =
        compile_function_osr(&opt_out_proto).expect("MDOA opt-out should still compile body");
    std::env::remove_var("CRUFT_LEJIT_MDOA");

    assert!(!opt_out_jit.mixed_domain_osr);
}

#[test]
fn mdoa_ext3b_accepts_i64_only_slot_map_without_object_domains() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::ReturnUndef);

    let proto = osr_proto_with_locals(bc, 1);
    let jit = compile_function_inner(&proto, true, false, true)
        .expect("i64-only mixed-domain path is currently accepted and routed by policy");
    assert!(jit.mixed_domain_osr);
    assert_eq!(
        jit.mixed_domain_slots,
        MixedDomainSlots {
            object_slots: vec![],
            object_or_null_slots: Vec::new(),
            i64_slots: vec![0],
            f64_slots: vec![],
            string_slots: vec![],
            boolean_slots: vec![],
        }
    );
}

#[test]
pub(super) fn mdoa_ext9_classifies_read_only_integer_index_operands() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 4);
    encode_op(&mut bc, Op::BitAnd);
    encode_op(&mut bc, Op::GetIndex);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::Inc);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::ReturnUndef);

    std::env::set_var("CRUFT_LEJIT_MDOA", "1");

    let proto = osr_proto_with_locals(bc, 5);
    let jit = compile_function_osr(&proto)
        .expect("MDOA should classify read-only integer index operands");

    std::env::remove_var("CRUFT_LEJIT_MDOA");

    assert!(jit.mixed_domain_osr);
    assert_eq!(
        jit.mixed_domain_slots,
        MixedDomainSlots {
            object_slots: vec![0],
            object_or_null_slots: Vec::new(),
            i64_slots: vec![1, 3, 4],
            f64_slots: vec![2],
            string_slots: vec![],
            boolean_slots: vec![],
        }
    );
    assert_eq!(jit.packed_read_elision_slots, vec![0]);
}

#[test]
fn mdoa_admits_param1_numeric_listener_writeback_shape() {
    let parsed = vec![
        (0, ParsedOp::LoadArg(1)),
        (3, ParsedOp::InitLocal(1)),
        (6, ParsedOp::LoadLocal(1)),
        (9, ParsedOp::LoadLocal(0)),
        (12, ParsedOp::Add),
        (13, ParsedOp::Dup),
        (14, ParsedOp::StoreLocal(1)),
        (17, ParsedOp::Pop),
        (18, ParsedOp::LoadLocal(1)),
        (21, ParsedOp::Return),
    ];

    assert_eq!(
        mixed_domain_slots(&parsed, &[]),
        MixedDomainSlots {
            object_slots: vec![],
            object_or_null_slots: Vec::new(),
            i64_slots: vec![],
            f64_slots: vec![0, 1],
            string_slots: vec![],
            boolean_slots: vec![],
        }
    );

    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadArg);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::Return);

    let proto = empty_proto(bc, 2);
    let jit = compile_function_inner(&proto, false, false, true)
        .expect("param1 listener writeback shape should admit mixed-domain f64 slots");

    assert!(jit.mixed_domain_osr);
    assert_eq!(
        jit.mixed_domain_slots,
        MixedDomainSlots {
            object_slots: vec![],
            object_or_null_slots: Vec::new(),
            i64_slots: vec![],
            f64_slots: vec![0, 1],
            string_slots: vec![],
            boolean_slots: vec![],
        }
    );
    assert_eq!(jit.func.call2(5.0_f64, 7.0_f64), 12.0_f64);
}

#[test]
fn r252_classifies_pure_i64_computed_control_loop_by_default_with_opt_out() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(6)),
        (1, ParsedOp::LoadLocal(5)),
        (2, ParsedOp::Lt),
        (3, ParsedOp::JumpIfFalse(140)),
        (4, ParsedOp::PushI32(0)),
        (5, ParsedOp::InitLocal(7)),
        (6, ParsedOp::LoadLocal(7)),
        (7, ParsedOp::LoadLocal(2)),
        (8, ParsedOp::Lt),
        (9, ParsedOp::JumpIfFalse(113)),
        (10, ParsedOp::LoadLocal(4)),
        (11, ParsedOp::LoadLocal(7)),
        (12, ParsedOp::LoadLocal(6)),
        (13, ParsedOp::Add),
        (14, ParsedOp::LoadLocal(3)),
        (15, ParsedOp::BitAnd),
        (16, ParsedOp::Add),
        (17, ParsedOp::LoadLocal(7)),
        (18, ParsedOp::PushI32(2)),
        (19, ParsedOp::Mul),
        (20, ParsedOp::LoadLocal(3)),
        (21, ParsedOp::BitAnd),
        (22, ParsedOp::Add),
        (23, ParsedOp::LoadLocal(7)),
        (24, ParsedOp::PushI32(7)),
        (25, ParsedOp::BitXor),
        (26, ParsedOp::LoadLocal(3)),
        (27, ParsedOp::BitAnd),
        (28, ParsedOp::Add),
        (29, ParsedOp::PushI32(1_073_741_823)),
        (30, ParsedOp::BitAnd),
        (31, ParsedOp::Dup),
        (32, ParsedOp::StoreLocal(4)),
        (33, ParsedOp::Pop),
        (34, ParsedOp::LoadLocal(7)),
        (35, ParsedOp::ToNumeric),
        (36, ParsedOp::Dup),
        (37, ParsedOp::StoreLocal(8)),
        (38, ParsedOp::Inc),
        (39, ParsedOp::StoreLocal(9)),
        (40, ParsedOp::LoadLocal(9)),
        (41, ParsedOp::StoreLocal(7)),
        (42, ParsedOp::LoadLocal(8)),
        (43, ParsedOp::Pop),
        (44, ParsedOp::Jump(20)),
        (45, ParsedOp::LoadLocal(6)),
        (46, ParsedOp::ToNumeric),
        (47, ParsedOp::Dup),
        (48, ParsedOp::StoreLocal(10)),
        (49, ParsedOp::Inc),
        (50, ParsedOp::StoreLocal(11)),
        (51, ParsedOp::LoadLocal(11)),
        (52, ParsedOp::StoreLocal(6)),
        (53, ParsedOp::LoadLocal(10)),
        (54, ParsedOp::Pop),
        (55, ParsedOp::Jump(0)),
        (56, ParsedOp::ReturnUndef),
    ];

    std::env::remove_var("CRUFT_LEJIT_MDOA_PURE_I64_CONTROL");
    assert_eq!(
        mixed_domain_slots(&parsed, &[]),
        MixedDomainSlots {
            object_slots: vec![],
            object_or_null_slots: Vec::new(),
            i64_slots: vec![2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
            f64_slots: vec![],
            string_slots: vec![],
            boolean_slots: vec![],
        }
    );

    std::env::set_var("CRUFT_LEJIT_MDOA_PURE_I64_CONTROL", "0");
    assert_eq!(
        mixed_domain_slots(&parsed, &[]),
        MixedDomainSlots {
            object_slots: vec![],
            object_or_null_slots: Vec::new(),

            i64_slots: vec![4, 6, 7, 8, 9, 10, 11],
            f64_slots: vec![],
            string_slots: vec![],
            boolean_slots: vec![],
        }
    );
    std::env::remove_var("CRUFT_LEJIT_MDOA_PURE_I64_CONTROL");
}

#[test]
fn mdoa_ext40_classifies_postinc_update_temporaries_by_default_with_opt_out() {
    let mut bc = Vec::new();

    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 4);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 6);
    encode_op(&mut bc, Op::GetIndex);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 4);
    encode_op(&mut bc, Op::Pop);

    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 6);
    encode_op(&mut bc, Op::ToNumeric);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 7);
    encode_op(&mut bc, Op::Inc);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 8);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 8);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 6);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 7);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::ReturnUndef);

    std::env::set_var("CRUFT_LEJIT_MDOA", "1");

    let proto = osr_proto_with_locals(bc.clone(), 11);
    let default_jit = compile_function_osr(&proto)
        .expect("MDOA should accept typed-array postinc temporary classifier shape");

    assert!(default_jit.mixed_domain_osr);
    assert_eq!(
        default_jit.mixed_domain_slots,
        MixedDomainSlots {
            object_slots: vec![0],
            object_or_null_slots: Vec::new(),
            i64_slots: vec![6, 7, 8],
            f64_slots: vec![4],
            string_slots: vec![],
            boolean_slots: vec![],
        }
    );

    std::env::set_var("CRUFT_LEJIT_MDOA_POSTINC_TEMPS", "0");
    let opt_out_proto = osr_proto_with_locals(bc, 11);
    let opt_out_jit = compile_function_osr(&opt_out_proto)
        .expect("MDOA should still compile without postinc temporary classification");

    std::env::remove_var("CRUFT_LEJIT_MDOA");
    std::env::remove_var("CRUFT_LEJIT_MDOA_POSTINC_TEMPS");

    assert!(opt_out_jit.mixed_domain_osr);
    assert_eq!(
        opt_out_jit.mixed_domain_slots,
        MixedDomainSlots {
            object_slots: vec![0],
            object_or_null_slots: Vec::new(),
            i64_slots: vec![6],
            f64_slots: vec![4, 7, 8],
            string_slots: vec![],
            boolean_slots: vec![],
        }
    );
}

#[test]
fn mdoa_ext40_classifies_postinc_update_temporaries_across_reset_nop() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(2)),
        (3, ParsedOp::PushI32(5_000_000)),
        (8, ParsedOp::Lt),
        (9, ParsedOp::JumpIfFalse(67)),
        (
            14,
            ParsedOp::CallDirectLeaf {
                callee_slot: 0,
                leaf: DirectCallLeaf::Arg0AddConst(1.0),
            },
        ),
        (22, ParsedOp::Dup),
        (23, ParsedOp::StoreLocal(1)),
        (27, ParsedOp::LoadLocal(2)),
        (30, ParsedOp::ToNumeric),
        (31, ParsedOp::Dup),
        (32, ParsedOp::StoreLocal(3)),
        (35, ParsedOp::Inc),
        (36, ParsedOp::StoreLocal(4)),
        (39, ParsedOp::LoadLocal(4)),
        (42, ParsedOp::StoreLocal(2)),
        (45, ParsedOp::ResetLocalCellNop),
        (58, ParsedOp::LoadLocal(3)),
        (61, ParsedOp::Pop),
        (62, ParsedOp::Jump(0)),
    ];

    assert_eq!(
        mixed_domain_slots(&parsed, &[]),
        MixedDomainSlots {
            object_slots: vec![0],
            object_or_null_slots: Vec::new(),
            i64_slots: vec![2, 3, 4],
            f64_slots: vec![1],
            string_slots: vec![],
            boolean_slots: vec![],
        }
    );
}

#[test]
fn mdoa_classifies_postinc_induction_across_reset_self_store() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(6)),
        (3, ParsedOp::LoadLocal(12)),
        (6, ParsedOp::GetIndexOnObject),
        (7, ParsedOp::PushI32(1)),
        (12, ParsedOp::Add),
        (13, ParsedOp::SetIndexOnObject),
        (14, ParsedOp::LoadLocal(11)),
        (17, ParsedOp::ResetLocalCellNop),
        (20, ParsedOp::StoreLocal(11)),
        (23, ParsedOp::LoadLocal(11)),
        (26, ParsedOp::ToNumeric),
        (27, ParsedOp::Dup),
        (28, ParsedOp::StoreLocal(13)),
        (31, ParsedOp::Inc),
        (32, ParsedOp::StoreLocal(14)),
        (35, ParsedOp::LoadLocal(14)),
        (38, ParsedOp::StoreLocal(11)),
        (41, ParsedOp::LoadLocal(13)),
        (44, ParsedOp::Pop),
        (45, ParsedOp::Jump(0)),
        (50, ParsedOp::ReturnUndef),
    ];

    assert_eq!(
        mixed_domain_slots(&parsed, &[]),
        MixedDomainSlots {
            object_slots: vec![6],
            object_or_null_slots: Vec::new(),
            i64_slots: vec![11, 12, 13, 14],
            f64_slots: Vec::new(),
            string_slots: Vec::new(),
            boolean_slots: Vec::new(),
        }
    );
}

#[test]
fn mdoa_storeback_defaults_to_written_slots_with_opt_out() {
    let written_slots = [4_u16, 3_u16, 99_u16]
        .into_iter()
        .collect::<std::collections::HashSet<_>>();

    std::env::remove_var("CRUFT_LEJIT_MDOA_STORE_WRITTEN");
    assert_eq!(
        osr_storeback_slots_for(true, 5, &written_slots, false),
        vec![3, 4]
    );

    std::env::set_var("CRUFT_LEJIT_MDOA_STORE_WRITTEN", "0");
    assert_eq!(
        osr_storeback_slots_for(true, 5, &written_slots, false),
        vec![0, 1, 2, 3, 4]
    );

    assert_eq!(
        osr_storeback_slots_for(true, 5, &written_slots, true),
        vec![3, 4]
    );
    assert_eq!(
        osr_storeback_slots_for(false, 5, &written_slots, true),
        vec![0, 1, 2, 3, 4]
    );

    std::env::remove_var("CRUFT_LEJIT_MDOA_STORE_WRITTEN");
}

#[test]
fn mdoa_postinc_temp_storeback_excludes_only_self_contained_temps() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(4)),
        (3, ParsedOp::ToNumeric),
        (4, ParsedOp::Dup),
        (5, ParsedOp::StoreLocal(6)),
        (8, ParsedOp::Inc),
        (9, ParsedOp::StoreLocal(7)),
        (12, ParsedOp::LoadLocal(7)),
        (15, ParsedOp::StoreLocal(4)),
        (18, ParsedOp::LoadLocal(6)),
        (21, ParsedOp::Pop),
    ];
    assert_eq!(postinc_temp_storeback_exclusions(&parsed), vec![6, 7]);

    let with_reset = vec![
        (0, ParsedOp::LoadLocal(4)),
        (3, ParsedOp::ToNumeric),
        (4, ParsedOp::Dup),
        (5, ParsedOp::StoreLocal(6)),
        (8, ParsedOp::Inc),
        (9, ParsedOp::StoreLocal(7)),
        (12, ParsedOp::LoadLocal(7)),
        (15, ParsedOp::StoreLocal(4)),
        (18, ParsedOp::ResetLocalCellNop),
        (19, ParsedOp::LoadLocal(6)),
        (22, ParsedOp::Pop),
    ];
    assert_eq!(postinc_temp_storeback_exclusions(&with_reset), vec![6, 7]);

    let externally_read = vec![
        (0, ParsedOp::LoadLocal(4)),
        (3, ParsedOp::ToNumeric),
        (4, ParsedOp::Dup),
        (5, ParsedOp::StoreLocal(6)),
        (8, ParsedOp::Inc),
        (9, ParsedOp::StoreLocal(7)),
        (12, ParsedOp::LoadLocal(7)),
        (15, ParsedOp::StoreLocal(4)),
        (18, ParsedOp::LoadLocal(6)),
        (21, ParsedOp::Pop),
        (22, ParsedOp::LoadLocal(6)),
        (25, ParsedOp::Pop),
    ];
    assert_eq!(postinc_temp_storeback_exclusions(&externally_read), vec![7]);
}

#[test]
fn pure_numeric_storeback_retains_postinc_base_payload_slot() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(10)),
        (3, ParsedOp::ToNumeric),
        (4, ParsedOp::Dup),
        (5, ParsedOp::StoreLocal(14)),
        (8, ParsedOp::Inc),
        (9, ParsedOp::StoreLocal(15)),
        (12, ParsedOp::LoadLocal(15)),
        (15, ParsedOp::StoreLocal(10)),
        (18, ParsedOp::LoadLocal(14)),
        (21, ParsedOp::Pop),
        (22, ParsedOp::LoadLocal(11)),
        (25, ParsedOp::ToNumeric),
        (26, ParsedOp::Dup),
        (27, ParsedOp::StoreLocal(16)),
        (30, ParsedOp::Inc),
        (31, ParsedOp::StoreLocal(17)),
        (34, ParsedOp::LoadLocal(17)),
        (37, ParsedOp::StoreLocal(11)),
        (40, ParsedOp::LoadLocal(16)),
        (43, ParsedOp::Pop),
    ];
    let written_slots = [10_u16]
        .into_iter()
        .collect::<std::collections::HashSet<_>>();

    assert_eq!(
        pure_numeric_scalar_osr_storeback_slots_for(
            &parsed,
            &written_slots,
            &[10, 11, 14, 15, 16, 17],
            20,
        ),
        vec![10, 11]
    );
}

#[test]
fn scalar_i64_postinc_temp_slots_requires_i64_base_payload() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(4)),
        (3, ParsedOp::ToNumeric),
        (4, ParsedOp::Dup),
        (5, ParsedOp::StoreLocal(6)),
        (8, ParsedOp::Inc),
        (9, ParsedOp::StoreLocal(7)),
        (12, ParsedOp::LoadLocal(7)),
        (15, ParsedOp::StoreLocal(4)),
        (18, ParsedOp::LoadLocal(6)),
        (21, ParsedOp::Pop),
    ];

    assert_eq!(scalar_i64_postinc_temp_slots(&parsed, &[4]), vec![6, 7]);
    assert!(scalar_i64_postinc_temp_slots(&parsed, &[3]).is_empty());
}

#[test]
fn scalar_i64_postinc_temp_slots_covers_mandelbrot_xloop_bitnum_and_x() {
    let parsed = vec![
        (261, ParsedOp::LoadLocal(6)),
        (264, ParsedOp::ToNumeric),
        (265, ParsedOp::Dup),
        (266, ParsedOp::StoreLocal(16)),
        (269, ParsedOp::Inc),
        (270, ParsedOp::StoreLocal(17)),
        (273, ParsedOp::LoadLocal(17)),
        (276, ParsedOp::StoreLocal(6)),
        (279, ParsedOp::LoadLocal(16)),
        (282, ParsedOp::Pop),
        (350, ParsedOp::LoadLocal(7)),
        (353, ParsedOp::ToNumeric),
        (354, ParsedOp::Dup),
        (355, ParsedOp::StoreLocal(18)),
        (358, ParsedOp::Inc),
        (359, ParsedOp::StoreLocal(19)),
        (362, ParsedOp::LoadLocal(19)),
        (365, ParsedOp::StoreLocal(7)),
        (368, ParsedOp::LoadLocal(18)),
        (371, ParsedOp::Pop),
    ];

    assert_eq!(
        scalar_i64_postinc_temp_slots(&parsed, &[2, 5, 6, 7, 13]),
        vec![16, 17, 18, 19],
        "Mandelbrot x-loop scalar i64 payload contract must carry both bitNum++ and x++ temps as SafeI64"
    );
}

#[test]
fn setprop_value_stability_accepts_postinc_base_slot() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 4);
    encode_op(&mut bc, Op::SetProp);
    encode_u16(&mut bc, 0);

    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 4);
    encode_op(&mut bc, Op::ToNumeric);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 5);
    encode_op(&mut bc, Op::Inc);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 6);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 6);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 4);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 5);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::ReturnUndef);

    let proto = osr_proto_with_locals(bc, 7);
    let jit = compile_function_osr(&proto)
        .expect("SetProp value slot updated by postinc should remain numeric-stable");

    assert_eq!(jit.value_number_slots, vec![4]);
}

#[test]
fn arithmetic_operand_number_slots_guards_comparison_locals() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(2)),
        (3, ParsedOp::PushI32(5)),
        (6, ParsedOp::Lt),
        (7, ParsedOp::Pop),
        (8, ParsedOp::ReturnUndef),
    ];

    assert_eq!(arithmetic_operand_number_slots(&parsed), vec![2]);
}

#[test]
fn mdoa_ext42_accepts_local_mask_computed_index_with_postinc_base_store() {
    let mut bc = Vec::new();

    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 5);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 8);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 7);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 4);
    encode_op(&mut bc, Op::BitAnd);
    encode_op(&mut bc, Op::GetIndex);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 5);

    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 8);
    encode_op(&mut bc, Op::ToNumeric);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 11);
    encode_op(&mut bc, Op::Inc);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 12);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 12);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 8);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 11);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::ReturnUndef);

    std::env::set_var("CRUFT_LEJIT_MDOA", "1");
    std::env::set_var("CRUFT_LEJIT_PACKED_READ_I64_REDUCTION_PROBE", "0");

    let proto = osr_proto_with_locals(bc, 13);
    let jit =
        compile_function_osr(&proto).expect("MDOA should accept CRB computed-index postinc shape");
    std::env::set_var("CRUFT_LEJIT_PACKED_READ_I64_REDUCTION_PROBE", "1");
    let i64_jit =
        compile_function_osr(&proto).expect("MDOA local-mask i64 metadata should compile");

    std::env::remove_var("CRUFT_LEJIT_MDOA");
    std::env::remove_var("CRUFT_LEJIT_PACKED_READ_I64_REDUCTION_PROBE");

    assert!(jit.mixed_domain_osr);
    assert_eq!(
        jit.mixed_domain_slots,
        MixedDomainSlots {
            object_slots: vec![3],
            object_or_null_slots: Vec::new(),
            i64_slots: vec![4, 7, 8, 11, 12],
            f64_slots: vec![5],
            string_slots: vec![],
            boolean_slots: vec![],
        }
    );
    assert_eq!(jit.packed_read_elision_slots, vec![3]);
    assert_eq!(jit.packed_read_bounded_index_sites.len(), 1);
    assert_eq!(
        jit.packed_read_bounded_index_sites[0].mask,
        PackedReadIndexMask::Local(4)
    );
    assert_eq!(jit.packed_read_masked_index_guard_candidate_sites, vec![4]);
    assert!(jit.packed_read_masked_index_bound_requirements.is_empty());
    assert_eq!(i64_jit.packed_read_masked_index_bound_requirements.len(), 1);
    assert_eq!(
        i64_jit.packed_read_masked_index_bound_requirements[0].mask,
        PackedReadIndexMask::Local(4)
    );
    assert_eq!(
        i64_jit.packed_read_masked_index_bound_requirements[0].receiver_slot,
        3
    );
    assert_eq!(
        i64_jit.packed_read_masked_index_bound_requirements[0].guard_site_indices,
        vec![4]
    );
    assert_eq!(i64_jit.packed_read_all_safe_i64_slots, vec![3]);
}

#[test]
fn mdoa_ext41_counts_bridge_domains_for_trace() {
    let domains = [
        LocalDomain::RawF64,
        LocalDomain::ObjectBits,
        LocalDomain::SafeI64,
        LocalDomain::NumberF64,
        LocalDomain::SafeI64,
    ];
    assert_eq!(
        domain_counts(domains.iter()),
        DomainCounts {
            raw_f64: 1,
            object_bits: 1,
            safe_i64: 2,
            number_f64: 1,
        }
    );
    assert_eq!(
        domain_counts([&domains[1], &domains[2], &domains[4]]),
        DomainCounts {
            raw_f64: 0,
            object_bits: 1,
            safe_i64: 2,
            number_f64: 0,
        }
    );
}
