use super::*;

#[test]
fn indexed_object_callee_callmethod_parses_as_indexed_direct1() {
    let constants = ConstantsPool::new();
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::GetIndex);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 4);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 255);
    encode_op(&mut bc, Op::BitAnd);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Return);

    let parsed = parse_bytecode(&bc, &constants, &[]).expect("indexed closure call should parse");
    assert!(
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::CallIndexedDirect1)),
        "expected indexed CallMethod to become CallIndexedDirect1, got {parsed:?}"
    );
    let getindex_idx = parsed
        .iter()
        .position(|(_, op)| matches!(op, ParsedOp::GetIndexOnObject))
        .expect("GetIndex should parse");
    assert!(getindex_result_flows_to_indexed_direct_call(
        &parsed,
        getindex_idx
    ));
}

#[test]
fn indexed_object_callee_leaf_compiles_for_stable_receiver_slot() {
    let constants = ConstantsPool::new();
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::GetIndex);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 4);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 255);
    encode_op(&mut bc, Op::BitAnd);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Return);

    let mut proto = FunctionProto {
        bytecode: bc,
        constants,
        params: 0,
        display_name: "indexed-leaf-test".to_string(),
        function_length: 0,
        has_simple_parameters: true,
        locals: Vec::new(),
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
        is_async: false,
        is_method: false,
        arguments_forbidden: false,
        is_class_constructor: false,
        source_url: String::new(),
        source_text: None,
        diagnostic_source_text: None,
        line_starts: Vec::new().into(),
        source_map: Vec::new(),
        call_method_sites: Vec::new(),
        construct_tags: Vec::new(),
        strict: false,
    };
    for name in ["sum", "i", "funcs", "tmp", "x"] {
        proto
            .locals
            .push(rusty_js_bytecode::compiler::LocalDescriptor {
                name: name.to_string(),
                kind: rusty_js_ast::VariableKind::Var,
                depth: 0,
                top_level_lexical: false,
                script_global_var: false,
                pure_local_no_mirror: true,
            });
    }

    compile_function_osr_with_direct_call_leafs(
        &proto,
        &[DirectCallLeafSpec {
            callee_slot: 2,
            leaf: DirectCallLeaf::Arg0AddConst(7.0),
        }],
    )
    .expect("indexed singleton closure leaf should compile as generated arithmetic");
}

#[test]
fn indexed_leaf_array_preserves_guarded_captured_numeric_leaves() {
    let specs = [
        DirectCallLeafSpec {
            callee_slot: 2,
            leaf: DirectCallLeaf::GuardedCapturedArg0AddConst {
                add: 1.0,
                cell_ptr: 0x1000,
                value_bits: 1.0f64.to_bits(),
            },
        },
        DirectCallLeafSpec {
            callee_slot: 2,
            leaf: DirectCallLeaf::GuardedCapturedArg0AddConst {
                add: 3.0,
                cell_ptr: 0x2000,
                value_bits: 3.0f64.to_bits(),
            },
        },
    ];

    assert_eq!(
        indexed_leaf_arrays_from_direct_specs(&specs),
        vec![IndexedDirectCallLeafArraySpec {
            receiver_slot: 2,
            leaves: specs.iter().map(|spec| spec.leaf).collect(),
        }]
    );
}

#[test]
fn guarded_captured_leaf_refuses_unresolved_indexed_side_effect_call_in_osr() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::GetIndex);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Return);

    let proto = osr_proto_with_locals(bc, 4);
    let err = compile_function_osr_with_direct_call_leafs(
        &proto,
        &[DirectCallLeafSpec {
            callee_slot: 2,
            leaf: DirectCallLeaf::GuardedCapturedArg0AddConst {
                add: 7.0,
                cell_ptr: 0x1000,
                value_bits: 7.0f64.to_bits(),
            },
        }],
    )
    .expect_err("unresolved indexed call must block a guarded captured-leaf OSR body");
    assert!(
        err.contains("unresolved indexed direct call"),
        "unexpected error: {err}"
    );
}

#[test]
fn guarded_captured_leaf_uses_wide_frame_packet_for_live_continuation() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 6);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Pop);
    for slot in [0, 1, 3, 4, 5, 7] {
        encode_op(&mut bc, Op::LoadLocal);
        encode_u16(&mut bc, slot);
        encode_op(&mut bc, Op::Pop);
    }
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::Return);

    let proto = osr_proto_with_locals(bc, 8);
    let jit = compile_function_osr_with_direct_call_leafs(
        &proto,
        &[DirectCallLeafSpec {
            callee_slot: 2,
            leaf: DirectCallLeaf::GuardedCapturedArg0AddConst {
                add: 7.0,
                cell_ptr: 0x1000,
                value_bits: 7.0f64.to_bits(),
            },
        }],
    )
    .expect("six live locals plus call operands should fit the frame packet");

    let site = jit
        .deopt_sites
        .iter()
        .find(|site| matches!(site.reason, crate::deopt::DeoptReason::RuntimeHelperBailout { helper_id } if helper_id == crate::deopt::RUNTIME_HELPER_BAILOUT_GUARDED_CAPTURED_DIRECT_LEAF_CALL))
        .expect("guarded leaf must publish a deopt site");
    assert_eq!(site.live_locals.len(), 6);
    assert_eq!(site.stack_depth, 2);
    assert_eq!(site.stack_slots.len(), 2);
    assert_eq!(jit.guarded_captured_cell_facts.len(), 1);
    assert_eq!(jit.guarded_captured_cell_facts[0].cell_ptr, 0x1000);
    assert_eq!(
        jit.guarded_captured_cell_facts[0].expected_bits,
        7.0f64.to_bits()
    );
}

#[test]
fn entry_validated_captured_leaf_emits_without_a_hot_deopt_site() {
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
            leaf: DirectCallLeaf::EntryValidatedCapturedArg0AddConst {
                add: 7.0,
                cell_ptr: 0x1000,
                value_bits: 7.0f64.to_bits(),
            },
        }],
    )
    .expect("entry-validated captured leaf should compile as direct numeric add");
    assert!(
        jit.deopt_sites.is_empty(),
        "the entry-validated leaf must not emit a per-call guard/deopt edge"
    );
    assert!(jit
        .guarded_captured_leaf_numeric_continuation_contracts
        .is_empty());
    assert_eq!(jit.guarded_captured_cell_facts.len(), 1);
    assert_eq!(jit.guarded_captured_cell_facts[0].cell_ptr, 0x1000);
    assert_eq!(
        jit.guarded_captured_cell_facts[0].expected_bits,
        7.0f64.to_bits(),
        "the separately keyed artifact must carry the entry fact it consumes"
    );
}

#[test]
fn guarded_captured_leaf_publishes_one_continuation_contract_per_exit() {
    let mut bc = Vec::new();
    for callee_slot in [2, 3] {
        encode_op(&mut bc, Op::LoadLocal);
        encode_u16(&mut bc, 4);
        encode_op(&mut bc, Op::LoadLocal);
        encode_u16(&mut bc, callee_slot);
        encode_op(&mut bc, Op::LoadLocal);
        encode_u16(&mut bc, 6);
        encode_op(&mut bc, Op::Call);
        encode_u8(&mut bc, 1);
        encode_op(&mut bc, Op::Add);
        encode_op(&mut bc, Op::Pop);
    }
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::Return);

    let proto = osr_proto_with_locals(bc, 7);
    let jit = compile_function_osr_with_direct_call_leafs(
        &proto,
        &[
            DirectCallLeafSpec {
                callee_slot: 2,
                leaf: DirectCallLeaf::GuardedCapturedArg0AddConst {
                    add: 1.0,
                    cell_ptr: 0x1000,
                    value_bits: 1.0f64.to_bits(),
                },
            },
            DirectCallLeafSpec {
                callee_slot: 3,
                leaf: DirectCallLeaf::GuardedCapturedArg0AddConst {
                    add: 3.0,
                    cell_ptr: 0x2000,
                    value_bits: 3.0f64.to_bits(),
                },
            },
        ],
    )
    .expect("two guarded leaves should publish both replay packets");

    assert_eq!(
        jit.guarded_captured_leaf_numeric_continuation_contracts
            .len(),
        2
    );
    assert!(jit
        .guarded_captured_leaf_numeric_continuation_contracts
        .iter()
        .all(|contract| {
            contract.normal_result_is_f64
                && contract.normal_operand_stack_empty
                && contract.replay_stack_prefix_local_slots == [4]
        }));
    assert_ne!(
        jit.guarded_captured_leaf_numeric_continuation_contracts[0].replay_pc,
        jit.guarded_captured_leaf_numeric_continuation_contracts[1].replay_pc
    );
}

#[test]
fn predicate_obj_num_leaf2_admits_object_arg0_safe_i64_arg1() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::GetIndex);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 4);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 2);
    encode_op(&mut bc, Op::Return);

    let proto = osr_proto_with_locals(bc, 5);
    compile_function_with_entry_object_params_and_direct_call_leafs_and_stable_preloads(
        &proto,
        &[3],
        &[DirectCallLeafSpec {
            callee_slot: 2,
            leaf: DirectCallLeaf::PredicateObjNum,
        }],
        &[],
        &[],
        &[],
        &[],
        &[],
    )
    .expect("object/number predicate leaf should compile for object arg0 and SafeI64 arg1");
}

#[test]
fn indexed_object_callee_leaf_switch_compiles_for_masked_index() {
    let constants = ConstantsPool::new();
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 4);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 3);
    encode_op(&mut bc, Op::BitAnd);
    encode_op(&mut bc, Op::GetIndex);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 4);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 255);
    encode_op(&mut bc, Op::BitAnd);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Return);

    let mut proto = FunctionProto {
        bytecode: bc,
        constants,
        params: 0,
        display_name: "indexed-leaf-switch-test".to_string(),
        function_length: 0,
        has_simple_parameters: true,
        locals: Vec::new(),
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
        is_async: false,
        is_method: false,
        arguments_forbidden: false,
        is_class_constructor: false,
        source_url: String::new(),
        source_text: None,
        diagnostic_source_text: None,
        line_starts: Vec::new().into(),
        source_map: Vec::new(),
        call_method_sites: Vec::new(),
        construct_tags: Vec::new(),
        strict: false,
    };
    for name in ["sum", "run", "funcs", "tmp", "i"] {
        proto
            .locals
            .push(rusty_js_bytecode::compiler::LocalDescriptor {
                name: name.to_string(),
                kind: rusty_js_ast::VariableKind::Var,
                depth: 0,
                top_level_lexical: false,
                script_global_var: false,
                pure_local_no_mirror: true,
            });
    }

    compile_function_inner_with_facts(
        &proto,
        true,
        false,
        true,
        &[
            DirectCallLeafSpec {
                callee_slot: 2,
                leaf: DirectCallLeaf::Arg0AddConst(1.0),
            },
            DirectCallLeafSpec {
                callee_slot: 2,
                leaf: DirectCallLeaf::Arg0AddConst(3.0),
            },
            DirectCallLeafSpec {
                callee_slot: 2,
                leaf: DirectCallLeaf::Arg0AddConst(7.0),
            },
            DirectCallLeafSpec {
                callee_slot: 2,
                leaf: DirectCallLeaf::Arg0AddConst(11.0),
            },
        ],
        &[],
        &[],
        &[],
    )
    .expect("masked indexed closure leaf vector should compile as generated switch");
}

#[test]
fn indexed_add_const_zero_special_tail_affine_accepts_closure_factory_vector() {
    let mut leaves = [DirectCallLeaf::Arg0AddConst(0.0); 16];
    leaves[..4].copy_from_slice(&[
        DirectCallLeaf::Arg0AddConst(1.0),
        DirectCallLeaf::Arg0AddConst(3.0),
        DirectCallLeaf::Arg0AddConst(7.0),
        DirectCallLeaf::Arg0AddConst(11.0),
    ]);
    assert_eq!(
        indexed_add_const_zero_special_tail_affine(&leaves[..4]),
        Some(IndexedAddConstZeroSpecialTailAffine {
            zero_const: 1.0,
            tail_slope: 4.0,
            tail_intercept: -1.0,
        })
    );
}

#[test]
fn indexed_add_const_zero_special_tail_affine_rejects_plain_affine_vector() {
    let leaves = [
        DirectCallLeaf::Arg0AddConst(1.0),
        DirectCallLeaf::Arg0AddConst(5.0),
        DirectCallLeaf::Arg0AddConst(9.0),
        DirectCallLeaf::Arg0AddConst(13.0),
    ];
    assert_eq!(indexed_add_const_zero_special_tail_affine(&leaves), None);
}

#[test]
fn indexed_additive_closure_loop_descriptor_accepts_closure_factory_shape() {
    let mut leaves = [DirectCallLeaf::Arg0AddConst(0.0); 16];
    leaves[..4].copy_from_slice(&[
        DirectCallLeaf::Arg0AddConst(1.0),
        DirectCallLeaf::Arg0AddConst(3.0),
        DirectCallLeaf::Arg0AddConst(7.0),
        DirectCallLeaf::Arg0AddConst(11.0),
    ]);
    let parsed = vec![
        (0, ParsedOp::LoadLocal(4)),
        (3, ParsedOp::PushI32(3_000_000)),
        (8, ParsedOp::Lt),
        (9, ParsedOp::JumpIfFalse(67)),
        (14, ParsedOp::LoadLocal(3)),
        (17, ParsedOp::LoadLocal(2)),
        (20, ParsedOp::Dup),
        (21, ParsedOp::LoadLocal(4)),
        (24, ParsedOp::PushI32(3)),
        (29, ParsedOp::BitAnd),
        (30, ParsedOp::GetIndexOnObject),
        (31, ParsedOp::LoadLocal(4)),
        (34, ParsedOp::PushI32(255)),
        (39, ParsedOp::BitAnd),
        (
            40,
            ParsedOp::CallIndexedDirectLeafSwitch1 {
                receiver_slot: 2,
                index_mask: Some(PackedReadIndexMask::I32(3)),
                index_slot: Some(4),
                leaf_count: 4,
                leaves,
            },
        ),
        (42, ParsedOp::Add),
        (43, ParsedOp::Dup),
        (44, ParsedOp::StoreLocal(3)),
        (47, ParsedOp::Pop),
        (48, ParsedOp::LoadLocal(4)),
        (51, ParsedOp::PushI32(1)),
        (56, ParsedOp::Add),
        (57, ParsedOp::Dup),
        (58, ParsedOp::StoreLocal(4)),
        (61, ParsedOp::Pop),
        (62, ParsedOp::Jump(0)),
        (67, ParsedOp::ReturnUndef),
    ];

    assert_eq!(
        indexed_additive_closure_loop_descriptors(&parsed),
        vec![IndexedAdditiveClosureLoopDescriptor {
            accumulator_slot: 3,
            induction_slot: 4,
            bound_const: 3_000_000,
            induction_step_const: 1,
            arg_mask_const: 255,
            leaf_mask_const: 3,
            leaf_constants: vec![1, 3, 7, 11],
        }]
    );
}

#[test]
fn guarded_captured_entry_vector_candidate_requires_the_straight_body_alphabet() {
    let mut leaves = [DirectCallLeaf::Arg0AddConst(0.0); 16];
    leaves[..4].copy_from_slice(&[
        DirectCallLeaf::GuardedCapturedArg0AddConst {
            add: 1.0,
            cell_ptr: 0x1000,
            value_bits: 0.0f64.to_bits(),
        },
        DirectCallLeaf::GuardedCapturedArg0AddConst {
            add: 3.0,
            cell_ptr: 0x2000,
            value_bits: 0.0f64.to_bits(),
        },
        DirectCallLeaf::GuardedCapturedArg0AddConst {
            add: 7.0,
            cell_ptr: 0x3000,
            value_bits: 0.0f64.to_bits(),
        },
        DirectCallLeaf::GuardedCapturedArg0AddConst {
            add: 11.0,
            cell_ptr: 0x4000,
            value_bits: 0.0f64.to_bits(),
        },
    ]);
    let mut parsed = vec![
        (0, ParsedOp::LoadLocal(4)),
        (3, ParsedOp::PushI32(3_000_000)),
        (8, ParsedOp::Lt),
        (9, ParsedOp::JumpIfFalse(67)),
        (14, ParsedOp::LoadLocal(3)),
        (17, ParsedOp::LoadLocal(2)),
        (20, ParsedOp::Dup),
        (21, ParsedOp::LoadLocal(4)),
        (24, ParsedOp::PushI32(3)),
        (29, ParsedOp::BitAnd),
        (30, ParsedOp::GetIndexOnObject),
        (31, ParsedOp::LoadLocal(4)),
        (34, ParsedOp::PushI32(255)),
        (39, ParsedOp::BitAnd),
        (
            40,
            ParsedOp::CallIndexedDirectLeafSwitch1 {
                receiver_slot: 2,
                index_mask: Some(PackedReadIndexMask::I32(3)),
                index_slot: Some(4),
                leaf_count: 4,
                leaves,
            },
        ),
        (42, ParsedOp::Add),
        (43, ParsedOp::Dup),
        (44, ParsedOp::StoreLocal(3)),
        (47, ParsedOp::Pop),
        (48, ParsedOp::LoadLocal(4)),
        (51, ParsedOp::PushI32(1)),
        (56, ParsedOp::Add),
        (57, ParsedOp::Dup),
        (58, ParsedOp::StoreLocal(4)),
        (61, ParsedOp::Pop),
        (62, ParsedOp::Jump(0)),
        (67, ParsedOp::ReturnUndef),
    ];

    assert!(guarded_captured_entry_vector_straight_body_candidate(
        &parsed
    ));
    assert_eq!(
        guarded_captured_entry_vector_read_receiver_slots(&parsed),
        Some(vec![2])
    );
    assert_eq!(
        guarded_captured_dense_read_descriptors(&parsed),
        vec![GuardedCapturedDenseReadDescriptor {
            read_site_index: 10,
            receiver_slot: 2,
            index: GuardedCapturedDenseReadIndex::MaskedLocal { slot: 4, mask: 3 },
        }]
    );
    assert_eq!(
        guarded_captured_indexed_leaf_facts(&parsed),
        vec![GuardedCapturedIndexedLeafFact {
            receiver_slot: 2,
            leaves: parsed
                .iter()
                .find_map(|(_, op)| match op {
                    ParsedOp::CallIndexedDirectLeafSwitch1 {
                        leaf_count, leaves, ..
                    } => {
                        Some(leaves[..usize::from(*leaf_count)].to_vec())
                    }
                    _ => None,
                })
                .expect("candidate has one indexed guarded leaf vector"),
        }]
    );
    let (_, ParsedOp::CallIndexedDirectLeafSwitch1 { leaves, .. }) = &mut parsed[14] else {
        panic!("candidate must retain its indexed leaf vector");
    };
    leaves[0] = DirectCallLeaf::EntryValidatedCapturedArg0AddConst {
        add: 1.0,
        cell_ptr: 0x1000,
        value_bits: 0.0f64.to_bits(),
    };
    assert!(guarded_captured_entry_vector_straight_body_candidate(
        &parsed
    ));
    parsed.insert(14, (40, ParsedOp::PushUndefined));
    assert!(!guarded_captured_entry_vector_straight_body_candidate(
        &parsed
    ));
    assert_eq!(
        guarded_captured_entry_vector_read_receiver_slots(&parsed),
        None
    );
    assert!(guarded_captured_dense_read_descriptors(&parsed).is_empty());
    assert!(guarded_captured_indexed_leaf_facts(&parsed).is_empty());
}

#[test]
fn guarded_captured_round_robin_branch_body_requires_closed_four_arm_cfg() {
    let leaf = |callee_slot, add| ParsedOp::CallDirectLeaf {
        callee_slot,
        leaf: DirectCallLeaf::GuardedCapturedArg0AddConst {
            add,
            cell_ptr: 0x1000 + i64::from(callee_slot),
            value_bits: 0.0f64.to_bits(),
        },
    };
    let mut parsed = vec![
        (0, ParsedOp::LoadLocal(5)),
        (3, ParsedOp::PushI32(3_000_000)),
        (8, ParsedOp::Lt),
        (9, ParsedOp::JumpIfFalse(182)),
        (14, ParsedOp::LoadLocal(5)),
        (17, ParsedOp::PushI32(255)),
        (22, ParsedOp::BitAnd),
        (23, ParsedOp::InitLocal(6)),
        (26, ParsedOp::LoadLocal(5)),
        (29, ParsedOp::PushI32(3)),
        (34, ParsedOp::BitAnd),
        (35, ParsedOp::InitLocal(7)),
        (38, ParsedOp::LoadLocal(7)),
        (41, ParsedOp::PushI32(0)),
        (46, ParsedOp::StrictEq),
        (47, ParsedOp::JumpIfFalse(74)),
        (52, ParsedOp::LoadLocal(4)),
        (55, ParsedOp::LoadLocal(0)),
        (58, ParsedOp::LoadLocal(6)),
        (61, leaf(0, 1.0)),
        (63, ParsedOp::Add),
        (64, ParsedOp::Dup),
        (65, ParsedOp::StoreLocal(4)),
        (68, ParsedOp::Pop),
        (69, ParsedOp::Jump(163)),
        (74, ParsedOp::LoadLocal(7)),
        (77, ParsedOp::PushI32(1)),
        (82, ParsedOp::StrictEq),
        (83, ParsedOp::JumpIfFalse(110)),
        (88, ParsedOp::LoadLocal(4)),
        (91, ParsedOp::LoadLocal(1)),
        (94, ParsedOp::LoadLocal(6)),
        (97, leaf(1, 3.0)),
        (99, ParsedOp::Add),
        (100, ParsedOp::Dup),
        (101, ParsedOp::StoreLocal(4)),
        (104, ParsedOp::Pop),
        (105, ParsedOp::Jump(163)),
        (110, ParsedOp::LoadLocal(7)),
        (113, ParsedOp::PushI32(2)),
        (118, ParsedOp::StrictEq),
        (119, ParsedOp::JumpIfFalse(146)),
        (124, ParsedOp::LoadLocal(4)),
        (127, ParsedOp::LoadLocal(2)),
        (130, ParsedOp::LoadLocal(6)),
        (133, leaf(2, 7.0)),
        (135, ParsedOp::Add),
        (136, ParsedOp::Dup),
        (137, ParsedOp::StoreLocal(4)),
        (140, ParsedOp::Pop),
        (141, ParsedOp::Jump(163)),
        (146, ParsedOp::LoadLocal(4)),
        (149, ParsedOp::LoadLocal(3)),
        (152, ParsedOp::LoadLocal(6)),
        (155, leaf(3, 11.0)),
        (157, ParsedOp::Add),
        (158, ParsedOp::Dup),
        (159, ParsedOp::StoreLocal(4)),
        (162, ParsedOp::Pop),
        (163, ParsedOp::LoadLocal(5)),
        (166, ParsedOp::PushI32(1)),
        (171, ParsedOp::Add),
        (172, ParsedOp::Dup),
        (173, ParsedOp::StoreLocal(5)),
        (176, ParsedOp::Pop),
        (177, ParsedOp::Jump(0)),
        (182, ParsedOp::ReturnUndef),
    ];
    assert!(guarded_captured_round_robin_branch_body_candidate(&parsed));

    parsed[32].1 = ParsedOp::CallDirectLeaf {
        callee_slot: 1,
        leaf: DirectCallLeaf::Arg0AddConst(3.0),
    };
    assert!(!guarded_captured_round_robin_branch_body_candidate(&parsed));

    parsed[32].1 = ParsedOp::CallDirectLeaf {
        callee_slot: 1,
        leaf: DirectCallLeaf::EntryValidatedCapturedArg0AddConst {
            add: 3.0,
            cell_ptr: 0x1000,
            value_bits: 3.0f64.to_bits(),
        },
    };
    assert!(
        guarded_captured_round_robin_branch_body_candidate(&parsed),
        "the paired entry-validated artifact retains the exact CFG certificate"
    );
}

#[test]
fn indexed_additive_closure_loop_descriptor_accepts_sixteen_leaf_shape() {
    let mut leaves = [DirectCallLeaf::Arg0AddConst(0.0); 16];
    for (idx, leaf) in leaves.iter_mut().enumerate() {
        *leaf = DirectCallLeaf::Arg0AddConst(idx as f64);
    }
    let parsed = vec![
        (0, ParsedOp::LoadLocal(4)),
        (3, ParsedOp::PushI32(3_000_000)),
        (8, ParsedOp::Lt),
        (9, ParsedOp::JumpIfFalse(67)),
        (14, ParsedOp::LoadLocal(3)),
        (17, ParsedOp::LoadLocal(2)),
        (20, ParsedOp::Dup),
        (21, ParsedOp::LoadLocal(4)),
        (24, ParsedOp::PushI32(15)),
        (29, ParsedOp::BitAnd),
        (30, ParsedOp::GetIndexOnObject),
        (31, ParsedOp::LoadLocal(4)),
        (34, ParsedOp::PushI32(255)),
        (39, ParsedOp::BitAnd),
        (
            40,
            ParsedOp::CallIndexedDirectLeafSwitch1 {
                receiver_slot: 2,
                index_mask: Some(PackedReadIndexMask::I32(15)),
                index_slot: Some(4),
                leaf_count: 16,
                leaves,
            },
        ),
        (42, ParsedOp::Add),
        (43, ParsedOp::Dup),
        (44, ParsedOp::StoreLocal(3)),
        (47, ParsedOp::Pop),
        (48, ParsedOp::LoadLocal(4)),
        (51, ParsedOp::PushI32(1)),
        (56, ParsedOp::Add),
        (57, ParsedOp::Dup),
        (58, ParsedOp::StoreLocal(4)),
        (61, ParsedOp::Pop),
        (62, ParsedOp::Jump(0)),
        (67, ParsedOp::ReturnUndef),
    ];

    assert_eq!(
        indexed_additive_closure_loop_descriptors(&parsed),
        vec![IndexedAdditiveClosureLoopDescriptor {
            accumulator_slot: 3,
            induction_slot: 4,
            bound_const: 3_000_000,
            induction_step_const: 1,
            arg_mask_const: 255,
            leaf_mask_const: 15,
            leaf_constants: (0..16).collect(),
        }]
    );
}

#[test]
fn indexed_additive_closure_loop_descriptor_accepts_singleton_constant_index() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(4)),
        (3, ParsedOp::PushI32(3_000_000)),
        (8, ParsedOp::Lt),
        (9, ParsedOp::JumpIfFalse(59)),
        (14, ParsedOp::LoadLocal(3)),
        (17, ParsedOp::LoadLocal(2)),
        (20, ParsedOp::Dup),
        (21, ParsedOp::PushI32(0)),
        (26, ParsedOp::GetIndexOnObject),
        (27, ParsedOp::LoadLocal(4)),
        (30, ParsedOp::PushI32(255)),
        (35, ParsedOp::BitAnd),
        (
            36,
            ParsedOp::CallIndexedDirectLeaf1 {
                receiver_slot: 2,
                leaf: DirectCallLeaf::Arg0AddConst(7.0),
            },
        ),
        (38, ParsedOp::Add),
        (39, ParsedOp::Dup),
        (40, ParsedOp::StoreLocal(3)),
        (43, ParsedOp::Pop),
        (44, ParsedOp::LoadLocal(4)),
        (47, ParsedOp::PushI32(1)),
        (52, ParsedOp::Add),
        (53, ParsedOp::Dup),
        (54, ParsedOp::StoreLocal(4)),
        (57, ParsedOp::Pop),
        (58, ParsedOp::Jump(0)),
        (59, ParsedOp::ReturnUndef),
    ];

    assert_eq!(
        indexed_additive_closure_loop_descriptors(&parsed),
        vec![IndexedAdditiveClosureLoopDescriptor {
            accumulator_slot: 3,
            induction_slot: 4,
            bound_const: 3_000_000,
            induction_step_const: 1,
            arg_mask_const: 255,
            leaf_mask_const: 0,
            leaf_constants: vec![7],
        }]
    );
}

#[test]
fn indexed_additive_closure_loop_descriptor_accepts_direct_singleton_leaf_shape() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(2)),
        (3, ParsedOp::PushI32(4_000_000)),
        (8, ParsedOp::Lt),
        (9, ParsedOp::JumpIfFalse(56)),
        (14, ParsedOp::LoadLocal(1)),
        (17, ParsedOp::LoadLocal(0)),
        (20, ParsedOp::LoadLocal(2)),
        (23, ParsedOp::PushI32(31)),
        (28, ParsedOp::BitAnd),
        (
            29,
            ParsedOp::CallDirectLeaf {
                callee_slot: 0,
                leaf: DirectCallLeaf::Arg0AddConst(3.0),
            },
        ),
        (31, ParsedOp::Add),
        (32, ParsedOp::Dup),
        (33, ParsedOp::StoreLocal(1)),
        (36, ParsedOp::Pop),
        (37, ParsedOp::LoadLocal(2)),
        (40, ParsedOp::PushI32(1)),
        (45, ParsedOp::Add),
        (46, ParsedOp::Dup),
        (47, ParsedOp::StoreLocal(2)),
        (50, ParsedOp::Pop),
        (51, ParsedOp::Jump(0)),
        (56, ParsedOp::ReturnUndef),
    ];

    assert_eq!(
        indexed_additive_closure_loop_descriptors(&parsed),
        vec![IndexedAdditiveClosureLoopDescriptor {
            accumulator_slot: 1,
            induction_slot: 2,
            bound_const: 4_000_000,
            induction_step_const: 1,
            arg_mask_const: 31,
            leaf_mask_const: 0,
            leaf_constants: vec![3],
        }]
    );
}

#[test]
fn indexed_additive_closure_loop_descriptor_rejects_nonzero_singleton_index() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(4)),
        (3, ParsedOp::PushI32(100)),
        (8, ParsedOp::Lt),
        (9, ParsedOp::JumpIfFalse(59)),
        (14, ParsedOp::LoadLocal(3)),
        (17, ParsedOp::LoadLocal(2)),
        (20, ParsedOp::Dup),
        (21, ParsedOp::PushI32(1)),
        (26, ParsedOp::GetIndexOnObject),
        (27, ParsedOp::LoadLocal(4)),
        (30, ParsedOp::PushI32(255)),
        (35, ParsedOp::BitAnd),
        (
            36,
            ParsedOp::CallIndexedDirectLeaf1 {
                receiver_slot: 2,
                leaf: DirectCallLeaf::Arg0AddConst(7.0),
            },
        ),
        (38, ParsedOp::Add),
        (39, ParsedOp::Dup),
        (40, ParsedOp::StoreLocal(3)),
        (43, ParsedOp::Pop),
        (44, ParsedOp::LoadLocal(4)),
        (47, ParsedOp::PushI32(1)),
        (52, ParsedOp::Add),
        (53, ParsedOp::Dup),
        (54, ParsedOp::StoreLocal(4)),
        (57, ParsedOp::Pop),
        (58, ParsedOp::Jump(0)),
        (59, ParsedOp::ReturnUndef),
    ];

    assert!(indexed_additive_closure_loop_descriptors(&parsed).is_empty());
}

#[test]
fn indexed_additive_closure_loop_descriptor_rejects_non_unit_step() {
    let mut leaves = [DirectCallLeaf::Arg0AddConst(0.0); 16];
    leaves[..4].copy_from_slice(&[
        DirectCallLeaf::Arg0AddConst(1.0),
        DirectCallLeaf::Arg0AddConst(3.0),
        DirectCallLeaf::Arg0AddConst(7.0),
        DirectCallLeaf::Arg0AddConst(11.0),
    ]);
    let parsed = vec![
        (0, ParsedOp::LoadLocal(4)),
        (3, ParsedOp::PushI32(100)),
        (8, ParsedOp::Lt),
        (9, ParsedOp::JumpIfFalse(67)),
        (14, ParsedOp::LoadLocal(3)),
        (17, ParsedOp::LoadLocal(2)),
        (20, ParsedOp::Dup),
        (21, ParsedOp::LoadLocal(4)),
        (24, ParsedOp::PushI32(3)),
        (29, ParsedOp::BitAnd),
        (30, ParsedOp::GetIndexOnObject),
        (31, ParsedOp::LoadLocal(4)),
        (34, ParsedOp::PushI32(255)),
        (39, ParsedOp::BitAnd),
        (
            40,
            ParsedOp::CallIndexedDirectLeafSwitch1 {
                receiver_slot: 2,
                index_mask: Some(PackedReadIndexMask::I32(3)),
                index_slot: Some(4),
                leaf_count: 4,
                leaves,
            },
        ),
        (42, ParsedOp::Add),
        (43, ParsedOp::Dup),
        (44, ParsedOp::StoreLocal(3)),
        (47, ParsedOp::Pop),
        (48, ParsedOp::LoadLocal(4)),
        (51, ParsedOp::PushI32(2)),
        (56, ParsedOp::Add),
        (57, ParsedOp::Dup),
        (58, ParsedOp::StoreLocal(4)),
        (61, ParsedOp::Pop),
        (62, ParsedOp::Jump(0)),
        (67, ParsedOp::ReturnUndef),
    ];

    assert!(indexed_additive_closure_loop_descriptors(&parsed).is_empty());
}

#[test]
fn indexed_object_callee_callmethod_only_admits_arity_one() {
    let constants = ConstantsPool::new();
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::GetIndex);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 0);

    let err = parse_bytecode(&bc, &constants, &[])
        .expect_err("arity-0 indexed method call should stay outside the rung");
    assert!(
        err.contains("no preceding IcMethodResolve"),
        "unexpected parse error: {err}"
    );
}
use super::direct_call_facts::{GuardedCapturedDenseReadDescriptor, GuardedCapturedDenseReadIndex};
