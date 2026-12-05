use super::*;

#[test]
fn getprop_numeric_flow_does_not_cross_immediate_receiver_consumption() {
    for index in [
        ParsedOp::PushI32(1),
        ParsedOp::PushI32(2),
        ParsedOp::LoadLocal(3),
        ParsedOp::LoadArg(0),
    ] {
        let parsed = vec![
            (0, ParsedOp::GetPropOnObject(68)),
            (3, index),
            (6, ParsedOp::GetIndexOnObject),
            (7, ParsedOp::Add),
        ];
        assert!(!getprop_result_flows_to_numeric_use(&parsed, 0));
    }
    let parsed = vec![
        (0, ParsedOp::GetPropOnObject(68)),
        (3, ParsedOp::GetPropOnObject(69)),
        (6, ParsedOp::Add),
    ];
    assert!(!getprop_result_flows_to_numeric_use(&parsed, 0));
    assert!(getprop_result_flows_to_numeric_use(&parsed, 1));
}

#[test]
fn getprop_numeric_flow_scan_accepts_paired_object_field_arithmetic() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(1)),
        (3, ParsedOp::GetPropOnObject(66)),
        (6, ParsedOp::LoadLocal(2)),
        (9, ParsedOp::GetPropOnObject(66)),
        (12, ParsedOp::Sub),
        (13, ParsedOp::Return),
    ];

    assert!(
        getprop_result_flows_to_numeric_use(&parsed, 1),
        "first object-field read in a paired numeric expression should route through the f64 helper"
    );
    assert!(
        getprop_result_flows_to_numeric_use(&parsed, 3),
        "second object-field read in a paired numeric expression should route through the f64 helper"
    );
}

#[test]
fn forof_fastnext_parses_operand_contract() {
    let constants = ConstantsPool::new();
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::ForOfFastNext);
    encode_u16(&mut bc, 27);
    encode_u16(&mut bc, 29);
    encode_i32(&mut bc, 80);
    bc.extend_from_slice(&(-10i16).to_le_bytes());

    let parsed = parse_bytecode(&bc, &constants, &[])
        .expect("ForOfFastNext should parse into a fused iterator-step op");
    assert_eq!(parsed.len(), 1, "unexpected parse: {parsed:?}");
    assert!(matches!(
        parsed[0],
        (
            0,
            ParsedOp::ForOfFastNext {
                iter_slot: 27,
                bind_slot: 29,
                done_target: 91,
                next_iter_target: 1,
            }
        )
    ));
}

#[test]
fn forof_fastnext_value_domain_sites_split_destructuring_iterators() {
    let parsed = vec![
        (
            41,
            ParsedOp::ForOfFastNext {
                iter_slot: 2,
                bind_slot: 6,
                done_target: 473,
                next_iter_target: 81,
            },
        ),
        (
            86,
            ParsedOp::DestructuringIterOpenObj {
                source_slot: 6,
                iter_slot: 7,
            },
        ),
        (
            115,
            ParsedOp::ForOfFastNext {
                iter_slot: 7,
                bind_slot: 9,
                done_target: 162,
                next_iter_target: 172,
            },
        ),
        (
            192,
            ParsedOp::ForOfFastNext {
                iter_slot: 7,
                bind_slot: 10,
                done_target: 239,
                next_iter_target: 249,
            },
        ),
    ];

    let sites = forof_fastnext_value_domain_sites(&parsed);
    assert_eq!(sites.len(), 3);
    assert_eq!(sites[0].pc, 41);
    assert_eq!(sites[0].iterator_source, "ordinary-or-collection");
    assert_eq!(
        sites[0].bind_projection,
        "object-candidate-currently-object-bits"
    );
    assert_eq!(sites[1].pc, 115);
    assert_eq!(sites[1].iterator_source, "destructuring-open");
    assert_eq!(
        sites[1].bind_projection,
        "scalar-candidate-currently-object-bits"
    );
    assert_eq!(sites[2].pc, 192);
    assert_eq!(sites[2].iterator_source, "destructuring-open");
    assert_eq!(
        sites[2].bind_projection,
        "scalar-candidate-currently-object-bits"
    );
}

#[test]
fn forof_fastnext_payload_bind_slots_split_object_from_scalar_candidates() {
    let parsed = vec![
        (
            41,
            ParsedOp::ForOfFastNext {
                iter_slot: 2,
                bind_slot: 6,
                done_target: 473,
                next_iter_target: 81,
            },
        ),
        (
            86,
            ParsedOp::DestructuringIterOpenObj {
                source_slot: 6,
                iter_slot: 7,
            },
        ),
        (
            115,
            ParsedOp::ForOfFastNext {
                iter_slot: 7,
                bind_slot: 9,
                done_target: 162,
                next_iter_target: 172,
            },
        ),
        (
            192,
            ParsedOp::ForOfFastNext {
                iter_slot: 7,
                bind_slot: 10,
                done_target: 239,
                next_iter_target: 249,
            },
        ),
    ];

    assert_eq!(forof_fastnext_object_payload_bind_slots(&parsed), vec![6]);
    assert_eq!(
        forof_fastnext_scalar_payload_bind_slots(&parsed),
        vec![9, 10]
    );
}

#[test]
fn forof_fastnext_eof_done_target_materializes_return_block() {
    let constants = ConstantsPool::new();
    let mut bc = Vec::new();

    encode_op(&mut bc, Op::ForOfFastNext);
    encode_u16(&mut bc, 6);
    encode_u16(&mut bc, 8);
    let done_offset_at = bc.len();
    encode_i32(&mut bc, 0);
    let next_iter_offset_at = bc.len();
    bc.extend_from_slice(&0i16.to_le_bytes());

    encode_op(&mut bc, Op::Nop);
    let body_pc = bc.len();
    encode_op(&mut bc, Op::Jump);
    let backedge_next_pc = bc.len() + 4;
    encode_i32(&mut bc, 0i32 - backedge_next_pc as i32);

    let done_pc = bc.len();
    let fastnext_next_pc = 1 + 2 + 2 + 4 + 2;
    let done_offset = done_pc as i32 - fastnext_next_pc as i32;
    bc[done_offset_at..done_offset_at + 4].copy_from_slice(&done_offset.to_le_bytes());
    let next_iter_offset = body_pc as i16 - fastnext_next_pc as i16;
    bc[next_iter_offset_at..next_iter_offset_at + 2]
        .copy_from_slice(&next_iter_offset.to_le_bytes());

    let parsed = parse_bytecode(&bc, &constants, &[])
        .expect("ForOfFastNext with EOF done target should parse");

    assert!(
        parsed
            .iter()
            .any(|(pc, op)| *pc == done_pc && matches!(op, ParsedOp::ReturnUndef)),
        "EOF done target must materialize an emitted return block: {parsed:?}"
    );
    assert_eq!(
        canonical_lowered_jump_target(&parsed, done_pc),
        done_pc,
        "done edge must canonicalize to the synthetic emitted return block"
    );
}

#[test]
fn forof_fastnext_beyond_slice_done_target_materializes_return_block() {
    let constants = ConstantsPool::new();
    let mut bc = Vec::new();

    encode_op(&mut bc, Op::ForOfFastNext);
    encode_u16(&mut bc, 6);
    encode_u16(&mut bc, 8);
    let done_offset_at = bc.len();
    encode_i32(&mut bc, 0);
    let next_iter_offset_at = bc.len();
    bc.extend_from_slice(&0i16.to_le_bytes());

    encode_op(&mut bc, Op::Nop);
    let body_pc = bc.len();
    encode_op(&mut bc, Op::Jump);
    let backedge_next_pc = bc.len() + 4;
    encode_i32(&mut bc, 0i32 - backedge_next_pc as i32);

    let done_pc = bc.len() + 60;
    let fastnext_next_pc = 1 + 2 + 2 + 4 + 2;
    let done_offset = done_pc as i32 - fastnext_next_pc as i32;
    bc[done_offset_at..done_offset_at + 4].copy_from_slice(&done_offset.to_le_bytes());
    let next_iter_offset = body_pc as i16 - fastnext_next_pc as i16;
    bc[next_iter_offset_at..next_iter_offset_at + 2]
        .copy_from_slice(&next_iter_offset.to_le_bytes());

    let parsed = parse_bytecode(&bc, &constants, &[])
        .expect("ForOfFastNext with beyond-slice done target should parse");

    assert!(
        parsed
            .iter()
            .any(|(pc, op)| *pc == done_pc && matches!(op, ParsedOp::ReturnUndef)),
        "beyond-slice done target must materialize an emitted return block: {parsed:?}"
    );
    assert_eq!(
        canonical_lowered_jump_target(&parsed, done_pc),
        done_pc,
        "done edge must canonicalize to the synthetic emitted return block"
    );
}

#[test]
fn canonical_lowered_jump_target_routes_truncated_forof_done_edge_to_terminal_return() {
    let parsed = vec![
        (
            0,
            ParsedOp::ForOfFastNext {
                iter_slot: 1,
                bind_slot: 5,
                done_target: 323,
                next_iter_target: 40,
            },
        ),
        (40, ParsedOp::Nop),
        (263, ParsedOp::ReturnUndef),
    ];

    assert_eq!(
        canonical_lowered_jump_target(&parsed, 323),
        263,
        "a truncated ForOf done edge must target the slice terminal return"
    );
}

#[test]
fn stable_object_upvalue_preload_is_object_domain_not_i64() {
    let parsed = vec![
        (
            0,
            ParsedOp::StableObjectUpvaluePreload {
                upvalue_slot: 0,
                local_slot: 5,
            },
        ),
        (3, ParsedOp::LoadLocal(5)),
        (6, ParsedOp::LoadLocal(3)),
        (9, ParsedOp::GetIndexOnObject),
        (10, ParsedOp::GetPropOnObject(67)),
        (13, ParsedOp::Return),
    ];

    let slots = mixed_domain_slots(&parsed, &[]);
    assert!(slots.object_slots.contains(&5));
    assert!(
        !slots.i64_slots.contains(&5),
        "stable object preload slot must not be guarded as i64: {slots:?}"
    );
}

#[test]
fn stable_object_upvalue_indexed_property_path_names_shape_proof_coordinate() {
    let parsed = vec![
        (
            0,
            ParsedOp::StableObjectUpvaluePreload {
                upvalue_slot: 0,
                local_slot: 5,
            },
        ),
        (3, ParsedOp::LoadLocal(5)),
        (6, ParsedOp::LoadLocal(3)),
        (9, ParsedOp::GetIndexOnObject),
        (10, ParsedOp::GetPropOnObject(67)),
        (13, ParsedOp::Return),
    ];

    assert_eq!(
        stable_object_upvalue_indexed_property_shape_proofs(&parsed),
        vec![StableObjectUpvalueIndexedPropertyShapeProof {
            upvalue_slot: 0,
            object_local_slot: 5,
            getindex_op_index: 3,
            getprop_op_index: 4,
            prop_idx: 67,
            getprop_site_index: 0,
        }]
    );

    let numeric_indexed_path = vec![
        (0, ParsedOp::LoadLocal(4)),
        (3, ParsedOp::LoadLocal(3)),
        (6, ParsedOp::GetIndexOnObject),
        (7, ParsedOp::GetPropOnObject(67)),
        (10, ParsedOp::Return),
    ];
    assert!(stable_object_upvalue_indexed_property_shape_proofs(&numeric_indexed_path).is_empty());
}

#[test]
fn stable_object_upvalue_indexed_property_proof_counts_prior_getprop_ic_sites() {
    let parsed = vec![
        (
            0,
            ParsedOp::StableObjectUpvaluePreload {
                upvalue_slot: 2,
                local_slot: 4,
            },
        ),
        (3, ParsedOp::LoadLocal(4)),
        (6, ParsedOp::GetPropOnObject(11)),
        (9, ParsedOp::Pop),
        (10, ParsedOp::LoadLocal(4)),
        (13, ParsedOp::LoadLocal(3)),
        (16, ParsedOp::GetIndexOnObject),
        (17, ParsedOp::GetPropOnObject(67)),
        (20, ParsedOp::Return),
    ];

    assert_eq!(
        stable_object_upvalue_indexed_property_shape_proofs(&parsed),
        vec![StableObjectUpvalueIndexedPropertyShapeProof {
            upvalue_slot: 2,
            object_local_slot: 4,
            getindex_op_index: 6,
            getprop_op_index: 7,
            prop_idx: 67,
            getprop_site_index: 1,
        }]
    );
}

#[test]
fn stable_object_upvalue_indexed_property_proof_accepts_materialized_receiver_local() {
    let parsed = vec![
        (
            0,
            ParsedOp::StableObjectUpvaluePreload {
                upvalue_slot: 7,
                local_slot: 1,
            },
        ),
        (3, ParsedOp::LoadLocal(1)),
        (6, ParsedOp::LoadLocal(2)),
        (9, ParsedOp::GetIndexOnObject),
        (10, ParsedOp::StoreLocal(5)),
        (13, ParsedOp::LoadLocal(5)),
        (16, ParsedOp::GetPropOnObject(66)),
        (19, ParsedOp::Return),
    ];

    assert_eq!(
        stable_object_upvalue_indexed_property_shape_proofs(&parsed),
        vec![StableObjectUpvalueIndexedPropertyShapeProof {
            upvalue_slot: 7,
            object_local_slot: 1,
            getindex_op_index: 3,
            getprop_op_index: 6,
            prop_idx: 66,
            getprop_site_index: 0,
        }]
    );
}

#[test]
fn stable_object_upvalue_indexed_property_proof_accepts_runtime_payload_callee_preload_alias() {
    let length_idx = crate::ic_table::lookup_by_key("length").expect("length IC entry");
    let value_idx = u16::from(crate::ic_table::lookup_by_key("value").expect("value IC entry"));
    let parsed = vec![
        (
            0,
            ParsedOp::StableCalleePreload {
                upvalue_slot: 0,
                local_slot: 2,
            },
        ),
        (3, ParsedOp::LoadLocal(2)),
        (6, ParsedOp::LoadLocal(1)),
        (
            9,
            ParsedOp::StableCalleePreload {
                upvalue_slot: 0,
                local_slot: 3,
            },
        ),
        (12, ParsedOp::LoadLocal(3)),
        (15, ParsedOp::IcPropertyGet(length_idx)),
        (18, ParsedOp::Mod),
        (19, ParsedOp::GetIndexOnObject),
        (20, ParsedOp::GetPropOnObject(value_idx)),
        (23, ParsedOp::Return),
    ];

    assert_eq!(
        stable_object_upvalue_indexed_property_shape_proofs(&parsed),
        vec![StableObjectUpvalueIndexedPropertyShapeProof {
            upvalue_slot: 0,
            object_local_slot: 3,
            getindex_op_index: 7,
            getprop_op_index: 8,
            prop_idx: value_idx,
            getprop_site_index: 0,
        }]
    );
}

#[test]
fn array_length_mod_index_receiver_slot_accepts_same_receiver_property_path() {
    let length_idx = crate::ic_table::lookup_by_key("length").expect("length IC entry");
    let parsed = vec![
        (
            0,
            ParsedOp::StableObjectUpvaluePreload {
                upvalue_slot: 0,
                local_slot: 4,
            },
        ),
        (3, ParsedOp::LoadLocal(4)),
        (6, ParsedOp::LoadLocal(3)),
        (9, ParsedOp::LoadLocal(4)),
        (12, ParsedOp::IcPropertyGet(length_idx)),
        (13, ParsedOp::Mod),
        (14, ParsedOp::GetIndexOnObject),
        (15, ParsedOp::GetPropOnObject(67)),
        (18, ParsedOp::Return),
    ];

    assert_eq!(array_length_mod_index_receiver_slot(&parsed, 5), Some(4));
}

#[test]
fn array_length_mod_index_receiver_slot_rejects_different_receiver() {
    let length_idx = crate::ic_table::lookup_by_key("length").expect("length IC entry");
    let parsed = vec![
        (0, ParsedOp::LoadLocal(4)),
        (3, ParsedOp::LoadLocal(3)),
        (6, ParsedOp::LoadLocal(8)),
        (9, ParsedOp::IcPropertyGet(length_idx)),
        (10, ParsedOp::Mod),
        (11, ParsedOp::GetIndexOnObject),
        (12, ParsedOp::GetPropOnObject(67)),
        (15, ParsedOp::Return),
    ];

    assert_eq!(array_length_mod_index_receiver_slot(&parsed, 4), None);
}

#[test]
fn array_length_mod_index_receiver_slot_accepts_stable_upvalue_alias() {
    let length_idx = crate::ic_table::lookup_by_key("length").expect("length IC entry");
    let parsed = vec![
        (0, ParsedOp::LoadLocal(2)),
        (
            3,
            ParsedOp::StableObjectUpvaluePreload {
                upvalue_slot: 0,
                local_slot: 4,
            },
        ),
        (9, ParsedOp::LoadLocal(4)),
        (12, ParsedOp::LoadLocal(3)),
        (
            15,
            ParsedOp::StableObjectUpvaluePreload {
                upvalue_slot: 0,
                local_slot: 5,
            },
        ),
        (21, ParsedOp::LoadLocal(5)),
        (24, ParsedOp::IcPropertyGet(length_idx)),
        (25, ParsedOp::Mod),
        (26, ParsedOp::GetIndexOnObject),
        (27, ParsedOp::GetPropOnObject(67)),
        (30, ParsedOp::Add),
    ];

    assert_eq!(array_length_mod_index_receiver_slot(&parsed, 7), Some(4));
}

fn polymorphic_periodic_storeback_parsed_fixture() -> Vec<(usize, ParsedOp)> {
    let length_idx = crate::ic_table::lookup_by_key("length").expect("length IC entry");
    vec![
        (0, ParsedOp::LoadLocal(3)),
        (3, ParsedOp::PushI32(4_000_000)),
        (8, ParsedOp::Lt),
        (9, ParsedOp::JumpIfFalse(71)),
        (14, ParsedOp::LoadLocal(2)),
        (
            17,
            ParsedOp::StableObjectUpvaluePreload {
                upvalue_slot: 0,
                local_slot: 4,
            },
        ),
        (23, ParsedOp::LoadLocal(4)),
        (26, ParsedOp::LoadLocal(3)),
        (
            29,
            ParsedOp::StableObjectUpvaluePreload {
                upvalue_slot: 0,
                local_slot: 5,
            },
        ),
        (35, ParsedOp::LoadLocal(5)),
        (38, ParsedOp::IcPropertyGet(length_idx)),
        (41, ParsedOp::Mod),
        (42, ParsedOp::GetIndexOnObject),
        (43, ParsedOp::GetPropOnObject(2)),
        (46, ParsedOp::Add),
        (47, ParsedOp::Dup),
        (48, ParsedOp::StoreLocal(2)),
        (51, ParsedOp::Pop),
        (52, ParsedOp::LoadLocal(3)),
        (55, ParsedOp::PushI32(1)),
        (60, ParsedOp::Add),
        (61, ParsedOp::Dup),
        (62, ParsedOp::StoreLocal(3)),
        (65, ParsedOp::Pop),
        (66, ParsedOp::Jump(0)),
        (71, ParsedOp::ReturnUndef),
    ]
}

fn polymorphic_const_period_storeback_parsed_fixture() -> Vec<(usize, ParsedOp)> {
    vec![
        (0, ParsedOp::LoadLocal(3)),
        (3, ParsedOp::PushI32(4_000_000)),
        (8, ParsedOp::Lt),
        (9, ParsedOp::JumpIfFalse(64)),
        (14, ParsedOp::LoadLocal(2)),
        (
            17,
            ParsedOp::StableObjectUpvaluePreload {
                upvalue_slot: 0,
                local_slot: 4,
            },
        ),
        (23, ParsedOp::LoadLocal(4)),
        (26, ParsedOp::LoadLocal(3)),
        (29, ParsedOp::PushI32(96)),
        (34, ParsedOp::Mod),
        (35, ParsedOp::GetIndexOnObject),
        (36, ParsedOp::GetPropOnObject(2)),
        (39, ParsedOp::Add),
        (40, ParsedOp::Dup),
        (41, ParsedOp::StoreLocal(2)),
        (44, ParsedOp::Pop),
        (45, ParsedOp::LoadLocal(3)),
        (48, ParsedOp::PushI32(1)),
        (53, ParsedOp::Add),
        (54, ParsedOp::Dup),
        (55, ParsedOp::StoreLocal(3)),
        (58, ParsedOp::Pop),
        (59, ParsedOp::Jump(0)),
        (64, ParsedOp::ReturnUndef),
    ]
}

fn polymorphic_index_reset_storeback_parsed_fixture() -> Vec<(usize, ParsedOp)> {
    vec![
        (0, ParsedOp::LoadLocal(4)),
        (3, ParsedOp::PushI32(4_000_000)),
        (8, ParsedOp::Lt),
        (9, ParsedOp::JumpIfFalse(96)),
        (14, ParsedOp::LoadLocal(2)),
        (
            17,
            ParsedOp::StableObjectUpvaluePreload {
                upvalue_slot: 0,
                local_slot: 5,
            },
        ),
        (23, ParsedOp::LoadLocal(5)),
        (26, ParsedOp::LoadLocal(3)),
        (29, ParsedOp::GetIndexOnObject),
        (30, ParsedOp::GetPropOnObject(2)),
        (33, ParsedOp::Add),
        (34, ParsedOp::Dup),
        (35, ParsedOp::StoreLocal(2)),
        (38, ParsedOp::Pop),
        (39, ParsedOp::LoadLocal(3)),
        (42, ParsedOp::PushI32(1)),
        (47, ParsedOp::Add),
        (48, ParsedOp::Dup),
        (49, ParsedOp::StoreLocal(3)),
        (52, ParsedOp::Pop),
        (53, ParsedOp::LoadLocal(3)),
        (56, ParsedOp::PushI32(96)),
        (61, ParsedOp::StrictEq),
        (62, ParsedOp::JumpIfFalse(77)),
        (67, ParsedOp::PushI32(0)),
        (72, ParsedOp::Dup),
        (73, ParsedOp::StoreLocal(3)),
        (76, ParsedOp::Pop),
        (77, ParsedOp::LoadLocal(4)),
        (80, ParsedOp::PushI32(1)),
        (85, ParsedOp::Add),
        (86, ParsedOp::Dup),
        (87, ParsedOp::StoreLocal(4)),
        (90, ParsedOp::Pop),
        (91, ParsedOp::Jump(0)),
        (96, ParsedOp::ReturnUndef),
    ]
}

#[test]
fn polymorphic_periodic_storeback_descriptor_accepts_traced_loop_shape() {
    let parsed = polymorphic_periodic_storeback_parsed_fixture();
    let proofs = stable_object_upvalue_indexed_property_shape_proofs(&parsed);

    assert_eq!(
        polymorphic_periodic_storeback_loop_descriptor(&parsed, &proofs),
        Some(PolymorphicPeriodicStorebackLoopDescriptor {
            upvalue_slot: 0,
            receiver_local_slot: 4,
            length_local_slot: Some(5),
            index_cursor_slot: None,
            accumulator_slot: 2,
            induction_slot: 3,
            bound_const: 4_000_000,
            period_const: 96,
            getindex_op_index: 12,
            getprop_op_index: 13,
            prop_idx: 2,
            getprop_site_index: 0,
        })
    );
}

#[test]
fn polymorphic_periodic_storeback_descriptor_accepts_pre_lowering_body() {
    let mut parsed = polymorphic_periodic_storeback_parsed_fixture();
    assert!(matches!(parsed.pop(), Some((71, ParsedOp::ReturnUndef))));
    let proofs = stable_object_upvalue_indexed_property_shape_proofs(&parsed);

    assert!(
        polymorphic_periodic_storeback_loop_descriptor(&parsed, &proofs).is_some(),
        "pre-lowering descriptor should not require synthetic ReturnUndef"
    );
}

#[test]
fn polymorphic_periodic_storeback_descriptor_accepts_const_period_shape() {
    let parsed = polymorphic_const_period_storeback_parsed_fixture();
    let proofs = vec![StableObjectUpvalueIndexedPropertyShapeProof {
        upvalue_slot: 0,
        object_local_slot: 4,
        getindex_op_index: 10,
        getprop_op_index: 11,
        prop_idx: 2,
        getprop_site_index: 0,
    }];

    assert_eq!(
        polymorphic_periodic_storeback_loop_descriptor(&parsed, &proofs),
        Some(PolymorphicPeriodicStorebackLoopDescriptor {
            upvalue_slot: 0,
            receiver_local_slot: 4,
            length_local_slot: None,
            index_cursor_slot: None,
            accumulator_slot: 2,
            induction_slot: 3,
            bound_const: 4_000_000,
            period_const: 96,
            getindex_op_index: 10,
            getprop_op_index: 11,
            prop_idx: 2,
            getprop_site_index: 0,
        })
    );
}

#[test]
fn polymorphic_periodic_storeback_descriptor_accepts_index_reset_shape() {
    let parsed = polymorphic_index_reset_storeback_parsed_fixture();
    let proofs = vec![StableObjectUpvalueIndexedPropertyShapeProof {
        upvalue_slot: 0,
        object_local_slot: 5,
        getindex_op_index: 8,
        getprop_op_index: 9,
        prop_idx: 2,
        getprop_site_index: 0,
    }];

    assert_eq!(
        polymorphic_periodic_storeback_loop_descriptor(&parsed, &proofs),
        Some(PolymorphicPeriodicStorebackLoopDescriptor {
            upvalue_slot: 0,
            receiver_local_slot: 5,
            length_local_slot: None,
            index_cursor_slot: Some(3),
            accumulator_slot: 2,
            induction_slot: 4,
            bound_const: 4_000_000,
            period_const: 96,
            getindex_op_index: 8,
            getprop_op_index: 9,
            prop_idx: 2,
            getprop_site_index: 0,
        })
    );
}

#[test]
fn polymorphic_periodic_storeback_descriptor_rejects_wrong_proof_receiver() {
    let parsed = polymorphic_periodic_storeback_parsed_fixture();
    let proofs = vec![StableObjectUpvalueIndexedPropertyShapeProof {
        upvalue_slot: 0,
        object_local_slot: 5,
        getindex_op_index: 12,
        getprop_op_index: 13,
        prop_idx: 2,
        getprop_site_index: 0,
    }];

    assert_eq!(
        polymorphic_periodic_storeback_loop_descriptor(&parsed, &proofs),
        None
    );
}

#[test]
fn polymorphic_periodic_storeback_descriptor_rejects_different_length_upvalue() {
    let mut parsed = polymorphic_periodic_storeback_parsed_fixture();
    parsed[8].1 = ParsedOp::StableObjectUpvaluePreload {
        upvalue_slot: 1,
        local_slot: 5,
    };
    let proofs = stable_object_upvalue_indexed_property_shape_proofs(&parsed);

    assert_eq!(
        polymorphic_periodic_storeback_loop_descriptor(&parsed, &proofs),
        None
    );
}

#[test]
fn array_length_mod_index_receiver_slot_rejects_unpaired_property_read() {
    let length_idx = crate::ic_table::lookup_by_key("length").expect("length IC entry");
    let parsed = vec![
        (
            0,
            ParsedOp::StableObjectUpvaluePreload {
                upvalue_slot: 0,
                local_slot: 4,
            },
        ),
        (3, ParsedOp::LoadLocal(4)),
        (6, ParsedOp::LoadLocal(3)),
        (9, ParsedOp::LoadLocal(4)),
        (12, ParsedOp::IcPropertyGet(length_idx)),
        (13, ParsedOp::Mod),
        (14, ParsedOp::GetIndexOnObject),
        (15, ParsedOp::Return),
    ];

    assert_eq!(array_length_mod_index_receiver_slot(&parsed, 5), None);
}

#[test]
fn object_index_result_uses_object_helper_when_next_store_is_object_domain() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(3)),
        (1, ParsedOp::LoadLocal(7)),
        (2, ParsedOp::GetIndexOnObject),
        (3, ParsedOp::InitLocal(8)),
        (4, ParsedOp::ReturnUndef),
    ];
    let mut domains = vec![LocalDomain::RawF64; 9];
    domains[3] = LocalDomain::ObjectBits;
    domains[7] = LocalDomain::SafeI64;
    domains[8] = LocalDomain::ObjectBits;

    assert!(getindex_result_flows_to_object_local(
        &parsed,
        2,
        Some(&domains)
    ));

    domains[8] = LocalDomain::NumberF64;
    assert!(!getindex_result_flows_to_object_local(
        &parsed,
        2,
        Some(&domains)
    ));
}

#[test]
fn indexed_object_property_receiver_slots_stop_at_same_slot_overwrite() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(3)),
        (1, ParsedOp::LoadLocal(7)),
        (2, ParsedOp::GetIndexOnObject),
        (3, ParsedOp::InitLocal(8)),
        (4, ParsedOp::PushI32(1)),
        (9, ParsedOp::StoreLocal(8)),
        (12, ParsedOp::LoadLocal(8)),
        (15, ParsedOp::GetPropOnObject(0)),
        (16, ParsedOp::Return),
    ];

    assert_eq!(
        indexed_object_property_receiver_slots(&parsed).collect::<Vec<_>>(),
        Vec::<u16>::new()
    );
}

#[test]
fn entry_initialized_update_object_temps_do_not_require_receiver_entry_guards() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::StoreLocal(3)),
        (6, ParsedOp::LoadLocal(3)),
        (9, ParsedOp::GetPropOnObject(66)),
        (12, ParsedOp::LoadLocal(3)),
        (15, ParsedOp::LoadLocal(5)),
        (18, ParsedOp::SetPropOnObject(66)),
        (21, ParsedOp::LoadLocal(0)),
        (24, ParsedOp::GetPropOnObject(67)),
    ];
    let mut receiver_slots = vec![0, 3];

    remove_entry_initialized_receiver_guard_slots(&parsed, &mut receiver_slots);

    assert_eq!(receiver_slots, vec![0]);
}

#[test]
fn tdz_seeded_indexed_object_temps_do_not_require_receiver_entry_guards() {
    let parsed = vec![
        (0, ParsedOp::TdzSeedLocal(3)),
        (3, ParsedOp::TdzSeedLocal(5)),
        (6, ParsedOp::LoadLocal(0)),
        (9, ParsedOp::LoadLocal(1)),
        (12, ParsedOp::GetIndexOnObject),
        (13, ParsedOp::InitLocal(3)),
        (16, ParsedOp::LoadLocal(0)),
        (19, ParsedOp::LoadLocal(2)),
        (22, ParsedOp::GetIndexOnObject),
        (23, ParsedOp::InitLocal(5)),
        (26, ParsedOp::LoadLocal(3)),
        (29, ParsedOp::GetPropOnObject(66)),
        (32, ParsedOp::LoadLocal(5)),
        (35, ParsedOp::GetPropOnObject(66)),
    ];
    let mut receiver_slots = vec![0, 3, 5];

    remove_entry_initialized_receiver_guard_slots(&parsed, &mut receiver_slots);

    assert_eq!(receiver_slots, vec![0]);
}

#[test]
fn object_index_result_uses_object_helper_when_feeding_index_read() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(3)),
        (1, ParsedOp::LoadLocal(7)),
        (2, ParsedOp::GetIndexOnObject),
        (3, ParsedOp::PushI32(0)),
        (4, ParsedOp::GetIndexOnObject),
        (5, ParsedOp::Return),
    ];

    assert!(getindex_result_flows_to_index_read(&parsed, 2));
    assert!(!getindex_result_flows_to_index_read(&parsed, 4));
}

#[test]
fn stable_object_upvalue_constructor_preload_enters_new3_alphabet() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 2);
    encode_op(&mut bc, Op::New);
    encode_u8(&mut bc, 3);
    encode_op(&mut bc, Op::Return);

    let mut proto = osr_proto_with_locals(bc, 4);
    proto.locals[2].name = "<entry.object-upvalue.0.SourceLocation>".to_string();
    proto.upvalues.push(UpvalueDescriptor {
        source: rusty_js_bytecode::UpvalueSource::Local(32),
        name: "SourceLocation".to_string(),
        is_fn_self_name: false,
    });
    proto.upvalues.push(UpvalueDescriptor {
        source: rusty_js_bytecode::UpvalueSource::Local(33),
        name: "p".to_string(),
        is_fn_self_name: false,
    });

    compile_function_osr_with_facts_and_stable_preloads(
        &proto,
        &[],
        &[],
        &[],
        &[],
        &[],
        &[
            StableObjectUpvaluePreloadSpec {
                upvalue_slot: None,
                local_slot: 2,
                object_payload: 0,
                numeric_return_arity: None,
                object_return_nonnull_guard_factory: false,
                object_arg_param_mask: 1,
                object_mutation_arg_param_mask: 0,
            },
            StableObjectUpvaluePreloadSpec {
                upvalue_slot: None,
                local_slot: 3,
                object_payload: 1,
                numeric_return_arity: None,
                object_return_nonnull_guard_factory: false,
                object_arg_param_mask: 0,
                object_mutation_arg_param_mask: 0,
            },
        ],
        &[],
    )
    .expect("stable object-upvalue constructor preload should enter arity-3 constructor lowering");
}

#[test]
fn stable_object_upvalue_getprop_preload_map_lowers_loadupvalue_getprop() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, 7);
    encode_op(&mut bc, Op::Return);

    let stable_object_slots = std::collections::HashSet::from([2]);
    let specs = [StableObjectUpvaluePreloadSpec {
        upvalue_slot: Some(0),
        local_slot: 2,
        object_payload: 0,
        numeric_return_arity: None,
        object_return_nonnull_guard_factory: false,
        object_arg_param_mask: 0,
        object_mutation_arg_param_mask: 0,
    }];

    let constants = ConstantsPool::new();
    let parsed = with_entry_stable_object_upvalue_preload_specs(&specs, || {
        parse_bytecode_with_stable_callee_preloads(
            &bc,
            &constants,
            &[],
            &std::collections::HashSet::new(),
            &std::collections::HashMap::new(),
            &std::collections::HashMap::new(),
            &stable_object_slots,
            &std::collections::HashSet::new(),
            &std::collections::HashSet::new(),
        )
    })
    .expect("stable object-upvalue preload map should lower LoadUpvalue/GetProp");

    assert_eq!(
        parsed,
        vec![
            (0, ParsedOp::LoadLocal(2)),
            (3, ParsedOp::GetPropOnObject(7)),
            (6, ParsedOp::Return)
        ]
    );
}

#[test]
fn stable_object_upvalue_method0_result_storeupvalue_return_preserves_carrier() {
    let mut constants = ConstantsPool::new();
    let get_token = constants.intern(Constant::String("getToken".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, get_token);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 0);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreUpvalue);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::Return);
    encode_op(&mut bc, Op::ReturnUndef);

    let stable_object_slots = std::collections::HashSet::from([2]);
    let specs = [StableObjectUpvaluePreloadSpec {
        upvalue_slot: Some(0),
        local_slot: 2,
        object_payload: 0,
        numeric_return_arity: None,
        object_return_nonnull_guard_factory: false,
        object_arg_param_mask: 0,
        object_mutation_arg_param_mask: 0,
    }];

    let parsed = with_entry_stable_object_upvalue_preload_specs(&specs, || {
        parse_bytecode_with_stable_callee_preloads(
            &bc,
            &constants,
            &[],
            &std::collections::HashSet::new(),
            &std::collections::HashMap::new(),
            &std::collections::HashMap::new(),
            &stable_object_slots,
            &std::collections::HashSet::new(),
            &std::collections::HashSet::new(),
        )
    })
    .expect("captured object method0 result storeback carrier should parse");

    assert_eq!(
        parsed,
        vec![
            (0, ParsedOp::LoadLocal(2)),
            (3, ParsedOp::Dup),
            (4, ParsedOp::DeadMethodPlaceholder),
            (
                7,
                ParsedOp::CallObjectMethod0NumRet {
                    prop_idx: get_token
                }
            ),
            (9, ParsedOp::Dup),
            (
                10,
                ParsedOp::ValueStoreKeep {
                    upvalue_slot: 1,
                    resume_pc: 13,
                },
            ),
            (13, ParsedOp::Return),
            (14, ParsedOp::ReturnUndef),
        ],
        "the method result must remain live through captured-cell publication"
    );
}

#[test]
fn stable_object_upvalue_indexed_property_length_mod_path_rehydrates_receiver() {
    let value_idx = u16::from(crate::ic_table::lookup_by_key("value").expect("value IC entry"));
    let mut constants = ConstantsPool::new();
    let length_const = constants.intern(Constant::String("length".to_string()));
    let value_const = constants.intern(Constant::String("value".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::GetArrayLengthDirect);
    encode_u16(&mut bc, length_const);
    encode_op(&mut bc, Op::Mod);
    encode_op(&mut bc, Op::GetIndex);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, value_const);
    encode_op(&mut bc, Op::Return);

    let stable_object_slots = std::collections::HashSet::from([2]);
    let specs = [StableObjectUpvaluePreloadSpec {
        upvalue_slot: Some(0),
        local_slot: 2,
        object_payload: 0,
        numeric_return_arity: None,
        object_return_nonnull_guard_factory: false,
        object_arg_param_mask: 0,
        object_mutation_arg_param_mask: 0,
    }];

    let parsed = with_entry_stable_object_upvalue_preload_specs(&specs, || {
        parse_bytecode_with_stable_callee_preloads(
            &bc,
            &constants,
            &[],
            &std::collections::HashSet::new(),
            &std::collections::HashMap::new(),
            &std::collections::HashMap::new(),
            &stable_object_slots,
            &std::collections::HashSet::new(),
            &std::collections::HashSet::new(),
        )
    })
    .expect("stable object-upvalue indexed property path should rehydrate object receiver");

    assert_eq!(
        parsed,
        vec![
            (0, ParsedOp::LoadLocal(2)),
            (3, ParsedOp::LoadLocal(1)),
            (6, ParsedOp::LoadLocal(2)),
            (
                9,
                ParsedOp::IcPropertyGet(
                    crate::ic_table::lookup_by_key("length").expect("length IC entry")
                )
            ),
            (12, ParsedOp::Mod),
            (13, ParsedOp::GetIndexOnObject),
            (14, ParsedOp::GetPropOnObject(value_idx)),
            (17, ParsedOp::Return)
        ]
    );

    let proofs = stable_object_upvalue_indexed_property_shape_proofs(&parsed);
    assert_eq!(
        proofs,
        vec![StableObjectUpvalueIndexedPropertyShapeProof {
            upvalue_slot: 0,
            object_local_slot: 2,
            getindex_op_index: 5,
            getprop_op_index: 6,
            prop_idx: value_idx,
            getprop_site_index: 0,
        }]
    );
}

#[test]
fn stable_object_upvalue_dup_method_receiver_rehydrates_to_local_receiver() {
    let char_idx = crate::ic_table::lookup_by_key("charCodeAt").expect("charCodeAt IC entry");
    let mut constants = ConstantsPool::new();
    let key_idx = constants.intern(Constant::String("charCodeAt".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, key_idx);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Return);

    let stable_object_slots = std::collections::HashSet::from([2]);
    let specs = [StableObjectUpvaluePreloadSpec {
        upvalue_slot: Some(0),
        local_slot: 2,
        object_payload: 0,
        numeric_return_arity: None,
        object_return_nonnull_guard_factory: false,
        object_arg_param_mask: 0,
        object_mutation_arg_param_mask: 0,
    }];

    let parsed = with_entry_stable_object_upvalue_preload_specs(&specs, || {
        parse_bytecode_with_stable_callee_preloads(
            &bc,
            &constants,
            &[],
            &std::collections::HashSet::new(),
            &std::collections::HashMap::new(),
            &std::collections::HashMap::new(),
            &stable_object_slots,
            &std::collections::HashSet::new(),
            &std::collections::HashSet::new(),
        )
    })
    .expect("stable object-upvalue Dup/GetProp receiver should parse through method IC");

    assert_eq!(
        parsed,
        vec![
            (0, ParsedOp::LoadLocal(2)),
            (3, ParsedOp::Dup),
            (4, ParsedOp::IcMethodResolve(char_idx)),
            (7, ParsedOp::LoadLocal(1)),
            (10, ParsedOp::IcMethodCall(char_idx)),
            (12, ParsedOp::Return)
        ]
    );
}

#[test]
fn stable_object_upvalue_constructor_preload_enters_new2_alphabet() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 10);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 20);
    encode_op(&mut bc, Op::New);
    encode_u8(&mut bc, 2);
    encode_op(&mut bc, Op::Return);

    let mut proto = osr_proto_with_locals(bc, 1);
    proto.locals[0].name = "<entry.object-upvalue.0.Position>".to_string();
    proto.upvalues.push(UpvalueDescriptor {
        source: rusty_js_bytecode::UpvalueSource::Local(31),
        name: "Position".to_string(),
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
            local_slot: 0,
            object_payload: 0,
            numeric_return_arity: None,
            object_return_nonnull_guard_factory: false,
            object_arg_param_mask: 0,
            object_mutation_arg_param_mask: 0,
        }],
        &[],
    )
    .expect("stable object-upvalue constructor preload should enter arity-2 constructor lowering");
}

#[test]
fn stable_object_upvalue_indexed_property_number_tag_elision_accepts_read_only_path() {
    let parsed = vec![
        (
            0,
            ParsedOp::StableObjectUpvaluePreload {
                upvalue_slot: 0,
                local_slot: 4,
            },
        ),
        (1, ParsedOp::LoadLocal(2)),
        (2, ParsedOp::LoadLocal(4)),
        (3, ParsedOp::LoadLocal(3)),
        (4, ParsedOp::GetIndexOnObject),
        (5, ParsedOp::GetPropOnObject(7)),
        (6, ParsedOp::Add),
        (7, ParsedOp::StoreLocal(2)),
    ];

    assert!(stable_object_upvalue_indexed_property_number_tag_elision_safe(&parsed));
}

#[test]
fn proved_array_length_mod_nonnegative_slots_accepts_local_lhs_mod_path() {
    let parsed = vec![
        (
            0,
            ParsedOp::StableObjectUpvaluePreload {
                upvalue_slot: 0,
                local_slot: 4,
            },
        ),
        (1, ParsedOp::LoadLocal(4)),
        (2, ParsedOp::LoadLocal(3)),
        (
            3,
            ParsedOp::StableObjectUpvaluePreload {
                upvalue_slot: 0,
                local_slot: 5,
            },
        ),
        (4, ParsedOp::LoadLocal(5)),
        (5, ParsedOp::IcPropertyGet(0)),
        (6, ParsedOp::Mod),
        (7, ParsedOp::GetIndexOnObject),
        (8, ParsedOp::GetPropOnObject(7)),
    ];
    let proofs = stable_object_upvalue_indexed_property_shape_proofs(&parsed);

    assert_eq!(
        proved_array_length_mod_nonnegative_slots(&parsed, &proofs),
        vec![3]
    );
}

#[test]
fn proved_array_length_mod_nonnegative_slots_rejects_nonlocal_lhs() {
    let parsed = vec![
        (
            0,
            ParsedOp::StableObjectUpvaluePreload {
                upvalue_slot: 0,
                local_slot: 4,
            },
        ),
        (1, ParsedOp::LoadLocal(4)),
        (2, ParsedOp::PushI32(0)),
        (
            3,
            ParsedOp::StableObjectUpvaluePreload {
                upvalue_slot: 0,
                local_slot: 5,
            },
        ),
        (4, ParsedOp::LoadLocal(5)),
        (5, ParsedOp::IcPropertyGet(0)),
        (6, ParsedOp::Mod),
        (7, ParsedOp::GetIndexOnObject),
        (8, ParsedOp::GetPropOnObject(7)),
    ];
    let proofs = stable_object_upvalue_indexed_property_shape_proofs(&parsed);

    assert!(proved_array_length_mod_nonnegative_slots(&parsed, &proofs).is_empty());
}

#[test]
fn stable_object_upvalue_indexed_property_number_tag_elision_rejects_effect_boundaries() {
    let base = vec![
        (
            0,
            ParsedOp::StableObjectUpvaluePreload {
                upvalue_slot: 0,
                local_slot: 4,
            },
        ),
        (1, ParsedOp::LoadLocal(2)),
        (2, ParsedOp::LoadLocal(4)),
        (3, ParsedOp::LoadLocal(3)),
        (4, ParsedOp::GetIndexOnObject),
        (5, ParsedOp::GetPropOnObject(7)),
        (6, ParsedOp::Add),
        (7, ParsedOp::StoreLocal(2)),
    ];

    let mut with_write = base.clone();
    with_write.push((8, ParsedOp::SetPropOnObject(7)));
    assert!(!stable_object_upvalue_indexed_property_number_tag_elision_safe(&with_write));

    let mut with_call = base.clone();
    with_call.push((
        8,
        ParsedOp::CallDirect {
            arity: 0,
            callee_slot: 1,
        },
    ));
    assert!(!stable_object_upvalue_indexed_property_number_tag_elision_safe(&with_call));

    let mut with_allocation = base;
    with_allocation.push((8, ParsedOp::NewArrayEmpty));
    assert!(!stable_object_upvalue_indexed_property_number_tag_elision_safe(&with_allocation));
}
