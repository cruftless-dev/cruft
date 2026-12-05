use super::*;

#[test]
fn typed_array_length_bound_classifies_same_receiver_affine_site() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(1)),
        (1, ParsedOp::LoadLocal(0)),
        (2, ParsedOp::IcPropertyGet(0)),
        (3, ParsedOp::Lt),
        (4, ParsedOp::JumpIfFalse(0)),
        (5, ParsedOp::LoadLocal(0)),
        (6, ParsedOp::LoadLocal(1)),
        (7, ParsedOp::GetIndexOnObject),
        (8, ParsedOp::StoreLocal(2)),
        (9, ParsedOp::ReturnUndef),
    ];
    let sites = typed_array_affine_index_sites(&parsed);
    let groups = packed_read_affine_index_groups(&sites);
    let proofs = packed_read_affine_loop_bound_proofs(&parsed, &groups);

    assert_eq!(typed_array_length_bound_index_sites(&parsed), vec![7]);
    assert_eq!(proofs.len(), 1);
    assert_eq!(
        proofs[0],
        PackedReadAffineLoopBoundProof {
            receiver_slot: 0,
            index_slot: 1,
            max_non_negative_offset: 0,
            exclusive_upper_bound: PackedReadAffineUpperBound::TypedArrayLength {
                receiver_slot: 0,
            },
        }
    );
}

#[test]
fn typed_array_length_bound_rejects_different_receiver_site() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(1)),
        (1, ParsedOp::LoadLocal(0)),
        (2, ParsedOp::IcPropertyGet(0)),
        (3, ParsedOp::Lt),
        (4, ParsedOp::JumpIfFalse(0)),
        (5, ParsedOp::LoadLocal(3)),
        (6, ParsedOp::LoadLocal(1)),
        (7, ParsedOp::GetIndexOnObject),
        (8, ParsedOp::StoreLocal(2)),
        (9, ParsedOp::ReturnUndef),
    ];

    assert!(typed_array_length_bound_index_sites(&parsed).is_empty());
}

#[test]
fn typed_array_reduction_classifies_bound_canonical_sum_shape() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(1)),
        (1, ParsedOp::LoadLocal(0)),
        (2, ParsedOp::IcPropertyGet(0)),
        (3, ParsedOp::Lt),
        (4, ParsedOp::JumpIfFalse(0)),
        (5, ParsedOp::LoadLocal(4)),
        (6, ParsedOp::LoadLocal(0)),
        (7, ParsedOp::LoadLocal(1)),
        (8, ParsedOp::GetIndexOnObject),
        (9, ParsedOp::Add),
        (10, ParsedOp::Dup),
        (11, ParsedOp::StoreLocal(4)),
        (12, ParsedOp::Pop),
        (13, ParsedOp::ReturnUndef),
    ];

    assert_eq!(
        typed_array_reduction_sites(&parsed),
        vec![TypedArrayReductionSite {
            get_index_site: 8,
            add_site: 9,
            receiver_slot: 0,
            index_slot: 1,
            index_offset: 0,
            accumulator_slot: 4,
            bound_elided: true,
        }]
    );
}

#[test]
fn typed_array_direct_entry_candidate_requires_kind_fact() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(1)),
        (1, ParsedOp::LoadLocal(0)),
        (2, ParsedOp::IcPropertyGet(0)),
        (3, ParsedOp::Lt),
        (4, ParsedOp::JumpIfFalse(0)),
        (5, ParsedOp::LoadLocal(4)),
        (6, ParsedOp::LoadLocal(0)),
        (7, ParsedOp::LoadLocal(1)),
        (8, ParsedOp::GetIndexOnObject),
        (9, ParsedOp::Add),
        (10, ParsedOp::Dup),
        (11, ParsedOp::StoreLocal(4)),
        (12, ParsedOp::Pop),
        (13, ParsedOp::ReturnUndef),
    ];

    assert!(typed_array_direct_entry_candidates(&parsed, &[]).is_empty());
    assert_eq!(
        typed_array_direct_entry_candidates(
            &parsed,
            &[TypedArrayKindSpec {
                receiver_slot: 0,
                kind: 4,
            }],
        ),
        vec![TypedArrayDirectEntryCandidate {
            get_index_site: 8,
            add_site: 9,
            receiver_slot: 0,
            index_slot: 1,
            accumulator_slot: 4,
            kind: 4,
            bound_elided: true,
        }]
    );
}

#[test]
fn typed_array_kind_specs_drop_receivers_written_inside_osr_slice() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (1, ParsedOp::PushI32(8)),
        (
            2,
            ParsedOp::HostNativeMethod1ObjRet {
                receiver_slot: 0,
                prop_idx: 0,
                object_kind: crate::ic_table::HostNativeObjectKind::Buffer,
            },
        ),
        (3, ParsedOp::InitLocal(7)),
        (4, ParsedOp::LoadLocal(7)),
        (5, ParsedOp::PushI32(0)),
        (6, ParsedOp::GetIndexOnObject),
        (7, ParsedOp::ReturnUndef),
    ];
    let specs = entry_stable_typed_array_kind_specs(
        &parsed,
        &[
            TypedArrayKindSpec {
                receiver_slot: 2,
                kind: 6,
            },
            TypedArrayKindSpec {
                receiver_slot: 7,
                kind: 6,
            },
        ],
    );

    assert_eq!(
        specs,
        vec![TypedArrayKindSpec {
            receiver_slot: 2,
            kind: 6,
        }]
    );
}

#[test]
fn typed_array_known_uint8_direct_read_compiles() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::GetIndex);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::ReturnUndef);

    let proto = osr_proto_with_locals(bc, 1);
    let jit = compile_function_inner_with_facts(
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
    .expect("known Uint8Array/Buffer indexed read should lower without helper rejection");
    assert!(jit.packed_read_all_safe_i64_slots.is_empty());
    assert!(jit.masked_accumulator_u30_guards.is_empty());
    assert!(jit.packed_read_accumulator_range_guards.is_empty());
}

#[test]
fn typed_array_reduction_rejects_store_to_different_accumulator() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(1)),
        (1, ParsedOp::LoadLocal(0)),
        (2, ParsedOp::IcPropertyGet(0)),
        (3, ParsedOp::Lt),
        (4, ParsedOp::JumpIfFalse(0)),
        (5, ParsedOp::LoadLocal(4)),
        (6, ParsedOp::LoadLocal(0)),
        (7, ParsedOp::LoadLocal(1)),
        (8, ParsedOp::GetIndexOnObject),
        (9, ParsedOp::Add),
        (10, ParsedOp::Dup),
        (11, ParsedOp::StoreLocal(5)),
        (12, ParsedOp::Pop),
        (13, ParsedOp::ReturnUndef),
    ];

    assert!(typed_array_reduction_sites(&parsed).is_empty());
}

#[test]
fn mixed_domain_slots_admits_int_typed_array_reduction_accumulator_by_default() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(1)),
        (1, ParsedOp::LoadLocal(0)),
        (2, ParsedOp::IcPropertyGet(0)),
        (3, ParsedOp::Lt),
        (4, ParsedOp::JumpIfFalse(0)),
        (5, ParsedOp::LoadLocal(4)),
        (6, ParsedOp::LoadLocal(0)),
        (7, ParsedOp::LoadLocal(1)),
        (8, ParsedOp::GetIndexOnObject),
        (9, ParsedOp::Add),
        (10, ParsedOp::Dup),
        (11, ParsedOp::StoreLocal(4)),
        (12, ParsedOp::Pop),
        (13, ParsedOp::LoadLocal(1)),
        (14, ParsedOp::Inc),
        (15, ParsedOp::StoreLocal(1)),
        (16, ParsedOp::ReturnUndef),
    ];
    let specs = vec![TypedArrayKindSpec {
        receiver_slot: 0,
        kind: 1,
    }];

    std::env::remove_var("CRUFT_LEJIT_MDOA_INT_REDUCTION");
    assert!(mixed_domain_slots(&parsed, &specs).i64_slots.contains(&4));

    std::env::set_var("CRUFT_LEJIT_MDOA_INT_REDUCTION", "0");
    assert!(!mixed_domain_slots(&parsed, &specs).i64_slots.contains(&4));

    std::env::set_var("CRUFT_LEJIT_MDOA_INT_REDUCTION", "true");
    assert!(mixed_domain_slots(&parsed, &specs).i64_slots.contains(&4));
    std::env::remove_var("CRUFT_LEJIT_MDOA_INT_REDUCTION");
}

#[test]
fn ushr_opcode_compiles_numeric_surface() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::UShr);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::ReturnUndef);

    let proto = osr_proto_with_locals(bc, 2);
    compile_function_osr(&proto).expect("UShr numeric surface should compile");
}

#[test]
fn ushr_opcode_compiles_dynamic_numeric_shift_count() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::UShr);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::ReturnUndef);

    let proto = osr_proto_with_locals(bc, 3);
    compile_function_osr(&proto).expect("dynamic UShr count should compile");
}
