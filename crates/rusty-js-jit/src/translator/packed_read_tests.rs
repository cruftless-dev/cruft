use super::*;

#[test]
fn stube_ext11_packed_read_helper_flag_parser_is_truthy_only() {
    std::env::remove_var("CRUFT_LEJIT_PACKED_READ_HELPER");
    assert!(!env_flag_truthy("CRUFT_LEJIT_PACKED_READ_HELPER"));

    std::env::set_var("CRUFT_LEJIT_PACKED_READ_HELPER", "1");
    assert!(env_flag_truthy("CRUFT_LEJIT_PACKED_READ_HELPER"));

    std::env::set_var("CRUFT_LEJIT_PACKED_READ_HELPER", "true");
    assert!(env_flag_truthy("CRUFT_LEJIT_PACKED_READ_HELPER"));

    std::env::set_var("CRUFT_LEJIT_PACKED_READ_HELPER", "0");
    assert!(!env_flag_truthy("CRUFT_LEJIT_PACKED_READ_HELPER"));

    std::env::remove_var("CRUFT_LEJIT_PACKED_READ_HELPER");
}

#[test]
fn rpar_ext9_packed_read_raw_flag_parser_is_truthy_only() {
    std::env::remove_var("CRUFT_LEJIT_PACKED_READ_RAW");
    assert!(!env_flag_truthy("CRUFT_LEJIT_PACKED_READ_RAW"));

    std::env::set_var("CRUFT_LEJIT_PACKED_READ_RAW", "1");
    assert!(env_flag_truthy("CRUFT_LEJIT_PACKED_READ_RAW"));

    std::env::set_var("CRUFT_LEJIT_PACKED_READ_RAW", "true");
    assert!(env_flag_truthy("CRUFT_LEJIT_PACKED_READ_RAW"));

    std::env::set_var("CRUFT_LEJIT_PACKED_READ_RAW", "false");
    assert!(!env_flag_truthy("CRUFT_LEJIT_PACKED_READ_RAW"));

    std::env::remove_var("CRUFT_LEJIT_PACKED_READ_RAW");
}

#[test]
fn rpar_ext9_raw_packed_read_import_compiles_under_opt_in() {
    compile_raw_packed_read_import(false);
}

#[test]
fn rpar_ext11_raw_packed_read_probe_import_compiles_under_opt_in() {
    compile_raw_packed_read_import(true);
}

#[test]
fn rpar_ext11_mdoa_osr_takes_precedence_over_ti64_for_raw_candidate() {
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

    std::env::set_var("CRUFT_LEJIT_MDOA", "1");
    std::env::remove_var("CRUFT_LEJIT_TI64");

    let proto = osr_proto_with_locals(bc, 3);
    let jit = compile_function_osr(&proto)
        .expect("MDOA opt-in should select the mixed-domain OSR path first");

    std::env::remove_var("CRUFT_LEJIT_MDOA");

    assert!(jit.mixed_domain_osr);
    assert!(!jit.typed_i64);
    assert_eq!(jit.packed_read_elision_slots, vec![0]);
}

#[test]
fn rpar_ext11_mdoa_accepts_induction_bitand_index_candidate() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 3);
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

    let proto = osr_proto_with_locals(bc, 3);
    let jit = compile_function_osr(&proto)
        .expect("MDOA should accept packed reads with computed bitwise indices");

    std::env::remove_var("CRUFT_LEJIT_MDOA");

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
    assert_eq!(jit.packed_read_elision_slots, vec![0]);
}

#[test]
fn mdoa_ext8_accepts_safe_i64_add_index_expression() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1023);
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

    let proto = osr_proto_with_locals(bc, 3);
    let jit = compile_function_osr(&proto)
        .expect("MDOA should accept packed reads with SafeI64 add indices");

    std::env::remove_var("CRUFT_LEJIT_MDOA");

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
    assert_eq!(jit.packed_read_elision_slots, vec![0]);
}

#[test]
fn mdoa_ext11_packed_read_admits_tonumeric_only_with_numeric_domain_proof() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::LoadLocal(1)),
        (6, ParsedOp::ToNumeric),
        (7, ParsedOp::GetIndexOnObject),
        (8, ParsedOp::StoreLocal(2)),
        (11, ParsedOp::ReturnUndef),
    ];
    let numeric_domains = vec![
        LocalDomain::ObjectBits,
        LocalDomain::SafeI64,
        LocalDomain::NumberF64,
    ];
    let object_index_domains = vec![
        LocalDomain::ObjectBits,
        LocalDomain::ObjectBits,
        LocalDomain::NumberF64,
    ];

    assert_eq!(
        packed_read_elision_slots(&parsed, Some(&numeric_domains)),
        vec![0]
    );
    assert!(
        packed_read_elision_slots(&parsed, None).is_empty(),
        "no domain proof must preserve the old syntactic rejection"
    );
    assert!(
        packed_read_elision_slots(&parsed, Some(&object_index_domains)).is_empty(),
        "object-domain ToNumeric may observe object-to-primitive coercion"
    );
}

#[test]
fn mdoa_ext15_classifies_constant_mask_bounded_index_site() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1023);
    encode_op(&mut bc, Op::BitAnd);
    encode_op(&mut bc, Op::GetIndex);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::ReturnUndef);

    let proto = osr_proto_with_locals(bc, 3);
    let jit = compile_function_osr(&proto).expect("constant-mask packed read body should compile");

    assert_eq!(jit.packed_read_elision_slots, vec![0]);
    assert_eq!(jit.packed_read_bounded_index_sites.len(), 1);
    assert_eq!(
        jit.packed_read_bounded_index_sites[0].mask,
        PackedReadIndexMask::I32(1023)
    );
    assert_eq!(jit.packed_read_bounded_index_sites[0].receiver_slot, 0);
}

#[test]
fn siper_classifies_additive_induction_masked_array_read() {
    let mut bc = Vec::new();

    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 7);
    encode_op(&mut bc, Op::BitAnd);
    encode_op(&mut bc, Op::GetIndex);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 2);

    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::ToNumeric);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::ReturnUndef);

    let proto = osr_proto_with_locals(bc, 3);
    let jit = compile_function_osr(&proto)
        .expect("additive self-update should enter mixed-domain masked packed-read path");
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
    assert_eq!(jit.packed_read_bounded_index_sites.len(), 1);
    assert_eq!(
        jit.packed_read_bounded_index_sites[0].mask,
        PackedReadIndexMask::I32(7)
    );
}

#[test]
fn mdoa_ext15_classifies_local_mask_computed_index_site() {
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
    encode_op(&mut bc, Op::ReturnUndef);

    let proto = osr_proto_with_locals(bc, 5);
    let jit = compile_function_osr(&proto).expect("local-mask packed read body should compile");

    assert_eq!(jit.packed_read_elision_slots, vec![0]);
    assert_eq!(jit.packed_read_bounded_index_sites.len(), 1);
    assert_eq!(
        jit.packed_read_bounded_index_sites[0].mask,
        PackedReadIndexMask::Local(4)
    );
    assert_eq!(jit.packed_read_bounded_index_sites[0].receiver_slot, 0);
}

#[test]
fn siper_classifies_masked_local_as_bounded_index_site() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(2)),
        (1, ParsedOp::PushI32(5)),
        (2, ParsedOp::Add),
        (3, ParsedOp::PushI32(15)),
        (4, ParsedOp::BitAnd),
        (5, ParsedOp::StoreLocal(2)),
        (6, ParsedOp::LoadLocal(0)),
        (7, ParsedOp::LoadLocal(2)),
        (8, ParsedOp::GetIndexOnObject),
        (9, ParsedOp::ReturnUndef),
    ];
    let domains = [
        LocalDomain::ObjectBits,
        LocalDomain::NumberF64,
        LocalDomain::SafeI64,
    ];

    assert_eq!(
        packed_read_bounded_index_sites(&parsed, Some(&domains)),
        vec![PackedReadBoundedIndexSite {
            site_index: 8,
            receiver_slot: 0,
            mask: PackedReadIndexMask::I32(15),
            index_slot_bound: Some(2),
        }]
    );
}

#[test]
fn siper_classifies_packed_read_accumulator_range_guard() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(5)),
        (1, ParsedOp::PushI32(7000000)),
        (2, ParsedOp::Lt),
        (3, ParsedOp::JumpIfFalse(69)),
        (4, ParsedOp::LoadLocal(4)),
        (5, ParsedOp::PushI32(5)),
        (6, ParsedOp::Add),
        (7, ParsedOp::PushI32(15)),
        (8, ParsedOp::BitAnd),
        (9, ParsedOp::Dup),
        (10, ParsedOp::StoreLocal(4)),
        (11, ParsedOp::Pop),
        (12, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(2)),
        (14, ParsedOp::LoadLocal(4)),
        (15, ParsedOp::GetIndexOnObject),
        (16, ParsedOp::Add),
        (17, ParsedOp::Dup),
        (18, ParsedOp::StoreLocal(3)),
        (19, ParsedOp::Pop),
        (20, ParsedOp::LoadLocal(5)),
        (21, ParsedOp::PushI32(1)),
        (22, ParsedOp::Add),
        (23, ParsedOp::Dup),
        (24, ParsedOp::StoreLocal(5)),
        (25, ParsedOp::Pop),
        (26, ParsedOp::Jump(0)),
        (27, ParsedOp::ReturnUndef),
    ];

    assert_eq!(
        packed_read_accumulator_range_guards(&parsed),
        vec![PackedReadAccumulatorRangeGuard {
            accumulator_slot: 3,
            induction_slot: 5,
            bound_slot: 0,
            bound_const: Some(7000000),
            receiver_slot: 2,
            read_site_index: 15,
            add_site_index: 16,
        }]
    );
}

#[test]
fn mdoa_ext22_classifies_direct_local_affine_index_site() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::GetIndex);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::ReturnUndef);

    let proto = osr_proto_with_locals(bc, 3);
    let jit = compile_function_osr(&proto).expect("direct affine packed read should compile");

    assert_eq!(jit.packed_read_elision_slots, vec![0]);
    assert_eq!(jit.packed_read_affine_index_sites.len(), 1);
    assert_eq!(jit.packed_read_affine_index_sites[0].receiver_slot, 0);
    assert_eq!(
        jit.packed_read_affine_index_sites[0].index,
        PackedReadAffineIndex { slot: 1, offset: 0 }
    );
}

#[test]
fn mdoa_ext22_classifies_local_plus_i32_affine_index_site() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 2);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::GetIndex);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::ReturnUndef);

    let proto = osr_proto_with_locals(bc, 3);
    let jit = compile_function_osr(&proto).expect("affine packed read should compile");

    assert_eq!(jit.packed_read_elision_slots, vec![0]);
    assert_eq!(jit.packed_read_affine_index_sites.len(), 1);
    assert_eq!(jit.packed_read_affine_index_sites[0].receiver_slot, 0);
    assert_eq!(
        jit.packed_read_affine_index_sites[0].index,
        PackedReadAffineIndex { slot: 1, offset: 2 }
    );
}

#[test]
fn mdoa_ext23_groups_affine_index_sites_by_receiver_and_index_slot() {
    let mut bc = Vec::new();
    for offset in [0, 1, 2] {
        encode_op(&mut bc, Op::LoadLocal);
        encode_u16(&mut bc, 0);
        encode_op(&mut bc, Op::LoadLocal);
        encode_u16(&mut bc, 1);
        if offset > 0 {
            encode_op(&mut bc, Op::PushI32);
            encode_i32(&mut bc, offset);
            encode_op(&mut bc, Op::Add);
        }
        encode_op(&mut bc, Op::GetIndex);
        encode_op(&mut bc, Op::StoreLocal);
        encode_u16(&mut bc, 2);
    }
    encode_op(&mut bc, Op::ReturnUndef);

    let proto = osr_proto_with_locals(bc, 3);
    let jit = compile_function_osr(&proto).expect("affine packed reads should compile");

    assert_eq!(jit.packed_read_affine_index_sites.len(), 3);
    assert_eq!(jit.packed_read_affine_index_groups.len(), 1);
    assert_eq!(
        jit.packed_read_affine_index_groups[0],
        PackedReadAffineIndexGroup {
            receiver_slot: 0,
            index_slot: 1,
            max_non_negative_offset: 2,
            site_indices: jit
                .packed_read_affine_index_sites
                .iter()
                .map(|site| site.site_index)
                .collect(),
        }
    );
}

#[test]
fn r206_classifies_affine_index_safe_i64_guard_elision_sites() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (1, ParsedOp::LoadLocal(1)),
        (2, ParsedOp::GetIndexOnObject),
        (3, ParsedOp::LoadLocal(0)),
        (4, ParsedOp::LoadLocal(1)),
        (5, ParsedOp::PushI32(1)),
        (6, ParsedOp::Add),
        (7, ParsedOp::GetIndexOnObject),
        (8, ParsedOp::LoadLocal(0)),
        (9, ParsedOp::LoadLocal(1)),
        (10, ParsedOp::PushI32(2)),
        (11, ParsedOp::Add),
        (12, ParsedOp::GetIndexOnObject),
    ];
    let fast_sites: std::collections::HashSet<usize> = [2usize, 7, 12].into_iter().collect();
    let elide = packed_read_affine_index_safe_i64_guard_elision_sites(&parsed, &fast_sites);

    assert!(!elide.contains(&2));
    assert_eq!(elide, [6usize, 11].into_iter().collect());
}

#[test]
fn r325_classifies_affine_index_value_materialization_elision_sites() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (1, ParsedOp::LoadLocal(1)),
        (2, ParsedOp::GetIndexOnObject),
        (3, ParsedOp::LoadLocal(0)),
        (4, ParsedOp::LoadLocal(1)),
        (5, ParsedOp::PushI32(1)),
        (6, ParsedOp::Add),
        (7, ParsedOp::GetIndexOnObject),
        (8, ParsedOp::LoadLocal(0)),
        (9, ParsedOp::LoadLocal(1)),
        (10, ParsedOp::PushI32(2)),
        (11, ParsedOp::Add),
        (12, ParsedOp::StoreLocal(2)),
    ];
    let fast_sites: std::collections::HashSet<usize> = [2usize, 7].into_iter().collect();

    assert_eq!(
        packed_read_affine_index_value_materialization_elision_sites(&parsed, &fast_sites),
        [6usize].into_iter().collect()
    );
}

#[test]
fn r208_classifies_masked_index_guard_candidate_sites() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (1, ParsedOp::LoadLocal(1)),
        (2, ParsedOp::LoadLocal(2)),
        (3, ParsedOp::Add),
        (4, ParsedOp::LoadLocal(3)),
        (5, ParsedOp::BitAnd),
        (6, ParsedOp::GetIndexOnObject),
        (7, ParsedOp::LoadLocal(0)),
        (8, ParsedOp::LoadLocal(1)),
        (9, ParsedOp::PushI32(2)),
        (10, ParsedOp::Mul),
        (11, ParsedOp::LoadLocal(3)),
        (12, ParsedOp::BitAnd),
        (13, ParsedOp::GetIndexOnObject),
    ];
    let bounded_sites = packed_read_bounded_index_sites(
        &parsed,
        Some(&[
            LocalDomain::ObjectBits,
            LocalDomain::SafeI64,
            LocalDomain::SafeI64,
            LocalDomain::SafeI64,
        ]),
    );

    assert_eq!(bounded_sites.len(), 2);
    assert_eq!(
        packed_read_masked_index_guard_candidate_sites(&parsed, &bounded_sites),
        vec![3, 10]
    );
    assert_eq!(
        packed_read_masked_index_bound_requirements(&parsed, &bounded_sites),
        vec![
            PackedReadMaskedIndexBoundRequirement {
                read_site_index: 6,
                receiver_slot: 0,
                mask: PackedReadIndexMask::Local(3),
                guard_site_indices: vec![3],
                guard_sites: vec![PackedReadMaskedIndexGuardSite {
                    site_index: 3,
                    op: PackedReadMaskedIndexGuardOp::Add,
                    operand_slots: vec![1, 2],
                }],
                operand_slots: vec![1, 2],
                operand_bounds: Vec::new(),
            },
            PackedReadMaskedIndexBoundRequirement {
                read_site_index: 13,
                receiver_slot: 0,
                mask: PackedReadIndexMask::Local(3),
                guard_site_indices: vec![10],
                guard_sites: vec![PackedReadMaskedIndexGuardSite {
                    site_index: 10,
                    op: PackedReadMaskedIndexGuardOp::Mul,
                    operand_slots: vec![1],
                }],
                operand_slots: vec![1],
                operand_bounds: Vec::new(),
            },
        ]
    );
}

#[test]
fn r249_classifies_masked_index_safe_i64_guard_elision_sites() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (1, ParsedOp::LoadLocal(1)),
        (2, ParsedOp::LoadLocal(2)),
        (3, ParsedOp::Add),
        (4, ParsedOp::LoadLocal(3)),
        (5, ParsedOp::BitAnd),
        (6, ParsedOp::GetIndexOnObject),
        (7, ParsedOp::LoadLocal(0)),
        (8, ParsedOp::LoadLocal(1)),
        (9, ParsedOp::PushI32(2)),
        (10, ParsedOp::Mul),
        (11, ParsedOp::LoadLocal(3)),
        (12, ParsedOp::BitAnd),
        (13, ParsedOp::GetIndexOnObject),
        (14, ParsedOp::LoadLocal(0)),
        (15, ParsedOp::LoadLocal(1)),
        (16, ParsedOp::PushI32(7)),
        (17, ParsedOp::BitXor),
        (18, ParsedOp::LoadLocal(3)),
        (19, ParsedOp::BitAnd),
        (20, ParsedOp::GetIndexOnObject),
    ];
    let bounded_sites = packed_read_bounded_index_sites(
        &parsed,
        Some(&[
            LocalDomain::ObjectBits,
            LocalDomain::SafeI64,
            LocalDomain::SafeI64,
            LocalDomain::SafeI64,
        ]),
    );

    assert_eq!(bounded_sites.len(), 3);
    assert_eq!(
        packed_read_masked_index_safe_i64_guard_elision_sites(&parsed, &bounded_sites),
        [3usize, 10, 17].into_iter().collect()
    );
}

#[test]
fn r122_classifies_readonly_packed_read_receiver_addr_hoist_slots() {
    let domains = [
        LocalDomain::RawF64,
        LocalDomain::SafeI64,
        LocalDomain::ObjectBits,
    ];
    let read_only = vec![
        (0, ParsedOp::LoadLocal(1)),
        (1, ParsedOp::PushI32(10)),
        (2, ParsedOp::Lt),
        (3, ParsedOp::JumpIfFalse(0)),
        (4, ParsedOp::LoadLocal(2)),
        (5, ParsedOp::LoadLocal(1)),
        (6, ParsedOp::GetIndexOnObject),
        (7, ParsedOp::StoreLocal(0)),
    ];
    let assigned_receiver = vec![
        (0, ParsedOp::LoadLocal(1)),
        (1, ParsedOp::PushI32(10)),
        (2, ParsedOp::Lt),
        (3, ParsedOp::JumpIfFalse(0)),
        (4, ParsedOp::LoadLocal(2)),
        (5, ParsedOp::LoadLocal(1)),
        (6, ParsedOp::GetIndexOnObject),
        (7, ParsedOp::StoreLocal(0)),
        (8, ParsedOp::LoadLocal(0)),
        (9, ParsedOp::StoreLocal(2)),
    ];

    assert_eq!(
        hoistable_packed_read_obj_addr_slots(&read_only, Some(&domains)),
        vec![2]
    );
    assert!(hoistable_packed_read_obj_addr_slots(&assigned_receiver, Some(&domains)).is_empty());
}

#[test]
fn r250_classifies_local_mask_assignment_safe_i64_guard_elision_sites() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(1)),
        (1, ParsedOp::PushI32(5)),
        (2, ParsedOp::Add),
        (3, ParsedOp::LoadLocal(3)),
        (4, ParsedOp::BitAnd),
        (5, ParsedOp::StoreLocal(2)),
        (6, ParsedOp::LoadLocal(0)),
        (7, ParsedOp::LoadLocal(2)),
        (8, ParsedOp::GetIndexOnObject),
    ];
    let bounded_sites = packed_read_bounded_index_sites(
        &parsed,
        Some(&[
            LocalDomain::ObjectBits,
            LocalDomain::SafeI64,
            LocalDomain::SafeI64,
            LocalDomain::SafeI64,
        ]),
    );

    assert_eq!(bounded_sites.len(), 1);
    assert_eq!(
        bounded_sites[0].index_slot_bound,
        Some(2),
        "the read must be tied to the local-mask assignment slot"
    );
    assert_eq!(
        packed_read_local_mask_assignment_safe_i64_guard_elision_sites(&parsed, &bounded_sites),
        [2usize].into_iter().collect()
    );
}

#[test]
fn r252_splits_strict_inbounds_from_oob_absence_bounded_sites() {
    let strict_parsed = vec![
        (0, ParsedOp::LoadLocal(1)),
        (1, ParsedOp::PushI32(5)),
        (2, ParsedOp::Add),
        (3, ParsedOp::PushI32(15)),
        (4, ParsedOp::BitAnd),
        (5, ParsedOp::StoreLocal(2)),
        (6, ParsedOp::LoadLocal(0)),
        (7, ParsedOp::LoadLocal(2)),
        (8, ParsedOp::GetIndexOnObject),
    ];
    let oob_absence_parsed = vec![
        (0, ParsedOp::LoadLocal(1)),
        (1, ParsedOp::PushI32(5)),
        (2, ParsedOp::Add),
        (3, ParsedOp::LoadLocal(3)),
        (4, ParsedOp::BitAnd),
        (5, ParsedOp::StoreLocal(2)),
        (6, ParsedOp::LoadLocal(0)),
        (7, ParsedOp::LoadLocal(2)),
        (8, ParsedOp::GetIndexOnObject),
    ];
    let domains = [
        LocalDomain::ObjectBits,
        LocalDomain::SafeI64,
        LocalDomain::SafeI64,
        LocalDomain::SafeI64,
    ];
    let strict_sites = packed_read_bounded_index_sites(&strict_parsed, Some(&domains));
    let oob_absence_sites = packed_read_bounded_index_sites(&oob_absence_parsed, Some(&domains));

    assert_eq!(strict_sites.len(), 1);
    assert_eq!(strict_sites[0].mask, PackedReadIndexMask::I32(15));
    assert_eq!(
        packed_read_strict_inbounds_site_indices(&strict_sites),
        [8usize].into_iter().collect()
    );

    assert_eq!(oob_absence_sites.len(), 1);
    assert_eq!(oob_absence_sites[0].mask, PackedReadIndexMask::Local(3));
    assert!(packed_read_strict_inbounds_site_indices(&oob_absence_sites).is_empty());
}

#[test]
fn r251_classifies_unit_induction_safe_i64_guard_elision_sites() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(1)),
        (1, ParsedOp::PushI32(1_000)),
        (2, ParsedOp::Lt),
        (3, ParsedOp::JumpIfFalse(0)),
        (4, ParsedOp::LoadLocal(1)),
        (5, ParsedOp::PushI32(1)),
        (6, ParsedOp::Add),
        (7, ParsedOp::Dup),
        (8, ParsedOp::StoreLocal(1)),
    ];

    assert_eq!(
        unit_induction_safe_i64_guard_elision_sites(&parsed),
        [6usize].into_iter().collect()
    );
}

#[test]
fn r253_classifies_bounded_induction_const_mul_safe_i64_guard_elision_sites() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(1)),
        (1, ParsedOp::PushI32(600)),
        (2, ParsedOp::Lt),
        (3, ParsedOp::JumpIfFalse(0)),
        (4, ParsedOp::LoadLocal(1)),
        (5, ParsedOp::PushI32(7)),
        (6, ParsedOp::Mul),
        (7, ParsedOp::LoadLocal(1)),
        (8, ParsedOp::PushI32(3)),
        (9, ParsedOp::Mul),
        (10, ParsedOp::LoadLocal(1)),
        (11, ParsedOp::ToNumeric),
        (12, ParsedOp::Dup),
        (13, ParsedOp::StoreLocal(2)),
        (14, ParsedOp::Inc),
        (15, ParsedOp::StoreLocal(3)),
        (16, ParsedOp::LoadLocal(3)),
        (17, ParsedOp::StoreLocal(1)),
    ];

    assert_eq!(
        bounded_induction_const_mul_safe_i64_guard_elision_sites(&parsed),
        [6usize, 9].into_iter().collect()
    );
}

#[test]
fn r253b_classifies_bounded_induction_pushconst_mul_safe_i64_guard_elision_sites() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(1)),
        (1, ParsedOp::PushI32(1200)),
        (2, ParsedOp::Lt),
        (3, ParsedOp::JumpIfFalse(0)),
        (4, ParsedOp::LoadLocal(1)),
        (5, ParsedOp::PushConst(2_654_435_761.0)),
        (6, ParsedOp::Mul),
        (7, ParsedOp::PushI32(8)),
        (8, ParsedOp::UShr),
        (9, ParsedOp::LoadLocal(1)),
        (10, ParsedOp::ToNumeric),
        (11, ParsedOp::Dup),
        (12, ParsedOp::StoreLocal(2)),
        (13, ParsedOp::Inc),
        (14, ParsedOp::StoreLocal(3)),
        (15, ParsedOp::LoadLocal(3)),
        (16, ParsedOp::StoreLocal(1)),
    ];

    assert_eq!(
        bounded_induction_const_mul_safe_i64_guard_elision_sites(&parsed),
        [6usize].into_iter().collect()
    );
}

#[test]
fn r254_classifies_uint32_recurrence_const_mul_safe_i64_guard_elision_sites() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(7)),
        (1, ParsedOp::PushI32(33)),
        (2, ParsedOp::Mul),
        (3, ParsedOp::LoadLocal(6)),
        (4, ParsedOp::LoadLocal(12)),
        (5, ParsedOp::IcMethodCall(1)),
        (6, ParsedOp::Add),
        (7, ParsedOp::PushI32(0)),
        (8, ParsedOp::UShr),
        (9, ParsedOp::Dup),
        (10, ParsedOp::StoreLocal(7)),
        (11, ParsedOp::Pop),
    ];

    assert_eq!(
        uint32_recurrence_const_mul_safe_i64_guard_elision_sites(&parsed),
        [2usize].into_iter().collect()
    );
}

#[test]
fn plain_add_recurrence_candidate_matches_compiler_loop_shape() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(1)),
        (3, ParsedOp::PushI32(100000)),
        (8, ParsedOp::Lt),
        (9, ParsedOp::JumpIfFalse(68)),
        (14, ParsedOp::LoadLocal(0)),
        (17, ParsedOp::PushI32(1)),
        (22, ParsedOp::Add),
        (23, ParsedOp::Dup),
        (24, ParsedOp::StoreLocal(0)),
        (27, ParsedOp::Pop),
        (28, ParsedOp::LoadLocal(1)),
        (31, ParsedOp::ToNumeric),
        (32, ParsedOp::Dup),
        (33, ParsedOp::StoreLocal(2)),
        (36, ParsedOp::Inc),
        (37, ParsedOp::StoreLocal(3)),
        (40, ParsedOp::LoadLocal(3)),
        (43, ParsedOp::StoreLocal(1)),
        (46, ParsedOp::ResetLocalCellNop),
        (59, ParsedOp::LoadLocal(2)),
        (62, ParsedOp::Pop),
        (63, ParsedOp::Jump(0)),
        (68, ParsedOp::ReturnUndef),
    ];

    assert!(plain_add_recurrence_loop_candidate(&parsed));
    std::env::remove_var("CRUFT_LEJIT_MDOA_PLAIN_ADD_RECURRENCE");
    let slots = mixed_domain_slots(&parsed, &[]);
    assert_eq!(slots.object_slots, Vec::<u16>::new());
    assert_eq!(slots.i64_slots, vec![0, 1, 2, 3]);
    assert!(slots.f64_slots.is_empty());

    std::env::set_var("CRUFT_LEJIT_MDOA_PLAIN_ADD_RECURRENCE", "0");
    assert_eq!(
        mixed_domain_slots(&parsed, &[]),
        MixedDomainSlots {
            object_slots: vec![],
            object_or_null_slots: Vec::new(),

            i64_slots: vec![0, 1, 2, 3],
            f64_slots: vec![],
            string_slots: vec![],
            boolean_slots: vec![],
        }
    );
    std::env::remove_var("CRUFT_LEJIT_MDOA_PLAIN_ADD_RECURRENCE");
}

#[test]
fn bitwise_int_control_candidate_classifies_loop_bound() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(4)),
        (3, ParsedOp::LoadLocal(0)),
        (6, ParsedOp::Lt),
        (7, ParsedOp::JumpIfFalse(93)),
        (12, ParsedOp::LoadLocal(3)),
        (15, ParsedOp::LoadLocal(4)),
        (18, ParsedOp::PushConst(2_654_435_761.0)),
        (21, ParsedOp::Mul),
        (22, ParsedOp::PushI32(0)),
        (27, ParsedOp::BitOr),
        (28, ParsedOp::BitXor),
        (29, ParsedOp::Dup),
        (30, ParsedOp::StoreLocal(3)),
        (33, ParsedOp::Pop),
        (
            34,
            ParsedOp::HostGlobalObject {
                name_idx: 16,
                object_kind: crate::ic_table::HostGlobalObjectKind::Math,
                consumes_receiver: false,
            },
        ),
        (37, ParsedOp::Dup),
        (
            38,
            ParsedOp::HostGlobalObjectProp {
                global_kind: crate::ic_table::HostGlobalObjectKind::Math,
                prop_idx: 66,
            },
        ),
        (41, ParsedOp::LoadLocal(3)),
        (44, ParsedOp::PushI32(16_777_619)),
        (49, ParsedOp::MathImul),
        (51, ParsedOp::Dup),
        (52, ParsedOp::StoreLocal(3)),
        (55, ParsedOp::Pop),
        (56, ParsedOp::LoadLocal(3)),
        (59, ParsedOp::LoadLocal(3)),
        (62, ParsedOp::PushI32(13)),
        (67, ParsedOp::UShr),
        (68, ParsedOp::BitXor),
        (69, ParsedOp::Dup),
        (70, ParsedOp::StoreLocal(3)),
        (73, ParsedOp::Pop),
        (74, ParsedOp::LoadLocal(4)),
        (77, ParsedOp::PushI32(1)),
        (82, ParsedOp::Add),
        (83, ParsedOp::Dup),
        (84, ParsedOp::StoreLocal(4)),
        (87, ParsedOp::Pop),
        (88, ParsedOp::Jump(0)),
        (93, ParsedOp::ReturnUndef),
    ];

    assert!(bitwise_int_control_loop_candidate(&parsed));
    std::env::remove_var("CRUFT_LEJIT_MDOA_BITWISE_INT_CONTROL");
    let slots = mixed_domain_slots(&parsed, &[]);
    assert_eq!(slots.object_slots, Vec::<u16>::new());
    assert!(slots.i64_slots.contains(&0));
    assert!(slots.i64_slots.contains(&3));
    assert!(slots.i64_slots.contains(&4));

    std::env::set_var("CRUFT_LEJIT_MDOA_BITWISE_INT_CONTROL", "0");
    let disabled = mixed_domain_slots(&parsed, &[]);
    assert!(!disabled.i64_slots.contains(&0));
    assert!(disabled.i64_slots.contains(&3));
    assert!(disabled.i64_slots.contains(&4));
    std::env::remove_var("CRUFT_LEJIT_MDOA_BITWISE_INT_CONTROL");
}

#[test]
fn r219_classifies_xor_masked_index_guard_site() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (1, ParsedOp::LoadLocal(1)),
        (2, ParsedOp::PushI32(7)),
        (3, ParsedOp::BitXor),
        (4, ParsedOp::LoadLocal(2)),
        (5, ParsedOp::BitAnd),
        (6, ParsedOp::GetIndexOnObject),
    ];
    let bounded_sites = packed_read_bounded_index_sites(
        &parsed,
        Some(&[
            LocalDomain::ObjectBits,
            LocalDomain::SafeI64,
            LocalDomain::SafeI64,
        ]),
    );

    assert_eq!(bounded_sites.len(), 1);
    assert_eq!(
        packed_read_masked_index_guard_candidate_sites(&parsed, &bounded_sites),
        vec![3]
    );
    assert_eq!(
        packed_read_masked_index_bound_requirements(&parsed, &bounded_sites),
        vec![PackedReadMaskedIndexBoundRequirement {
            read_site_index: 6,
            receiver_slot: 0,
            mask: PackedReadIndexMask::Local(2),
            guard_site_indices: vec![3],
            guard_sites: vec![PackedReadMaskedIndexGuardSite {
                site_index: 3,
                op: PackedReadMaskedIndexGuardOp::Xor,
                operand_slots: vec![1],
            }],
            operand_slots: vec![1],
            operand_bounds: Vec::new(),
        }]
    );
}

#[test]
fn mdoa_ext25_classifies_constant_loop_bound_for_affine_group() {
    let mut bc = Vec::new();
    let loop_top = bc.len();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1022);
    encode_op(&mut bc, Op::Lt);
    encode_op(&mut bc, Op::JumpIfFalse);
    let jif_disp_at = bc.len();
    encode_i32(&mut bc, 0);
    for offset in [0, 1, 2] {
        encode_op(&mut bc, Op::LoadLocal);
        encode_u16(&mut bc, 0);
        encode_op(&mut bc, Op::LoadLocal);
        encode_u16(&mut bc, 1);
        if offset > 0 {
            encode_op(&mut bc, Op::PushI32);
            encode_i32(&mut bc, offset);
            encode_op(&mut bc, Op::Add);
        }
        encode_op(&mut bc, Op::GetIndex);
        encode_op(&mut bc, Op::StoreLocal);
        encode_u16(&mut bc, 2);
    }
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::Inc);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::Jump);
    let jump_disp_at = bc.len();
    let jump_next_pc = bc.len() + 4;
    encode_i32(&mut bc, loop_top as i32 - jump_next_pc as i32);
    let exit_pc = bc.len();
    let jif_disp = exit_pc as i32 - (jif_disp_at + 4) as i32;
    bc[jif_disp_at..jif_disp_at + 4].copy_from_slice(&jif_disp.to_le_bytes());
    encode_op(&mut bc, Op::ReturnUndef);
    let _ = jump_disp_at;

    let proto = osr_proto_with_locals(bc, 3);
    let jit = compile_function_osr(&proto).expect("affine loop-bound proof should compile");

    assert_eq!(jit.packed_read_affine_index_groups.len(), 1);
    assert_eq!(jit.packed_read_affine_loop_bound_proofs.len(), 1);
    assert_eq!(
        jit.packed_read_affine_loop_bound_proofs[0],
        PackedReadAffineLoopBoundProof {
            receiver_slot: 0,
            index_slot: 1,
            max_non_negative_offset: 2,
            exclusive_upper_bound: PackedReadAffineUpperBound::Constant(1022),
        }
    );
}

#[test]
fn packed_array_unrolled_scalar_loop_shape_selects_affine() {
    let parsed = packed_array_affine_scalar_loop_parsed_fixture();
    let contract = OsrScalarReturnContract {
        payload_slots: vec![2, 3, 4],
        i64_payload_slots: vec![2, 3, 4],
        return_slot: 3,
    };

    assert_eq!(
        packed_array_unrolled_scalar_loop_shape(
            &parsed,
            Some(3),
            &[2, 3, 4],
            Some(&contract),
            Some(2)
        ),
        Some(PackedArrayUnrolledScalarLoopShape::Affine {
            receiver_slot: 2,
            accumulator_slot: 3,
            induction_slot: 4,
            bound_const: 8_000_000,
            mask_const: 7,
        })
    );
}

#[test]
fn packed_periodic_descriptor_accepts_affine_mask_shape() {
    let parsed = packed_array_affine_scalar_loop_parsed_fixture();
    let shape = PackedArrayUnrolledScalarLoopShape::Affine {
        receiver_slot: 2,
        accumulator_slot: 3,
        induction_slot: 4,
        bound_const: 8_000_000,
        mask_const: 7,
    };

    assert_eq!(
        packed_periodic_loop_descriptor(&parsed, shape),
        Some(PackedPeriodicLoopDescriptor::AffineMask {
            receiver_slot: 2,
            accumulator_slot: 3,
            induction_slot: 4,
            bound_const: 8_000_000,
            mask_const: 7,
            period_len: 8,
        })
    );
}

#[test]
fn packed_array_unrolled_scalar_loop_shape_selects_computed() {
    let parsed = packed_array_computed_scalar_loop_parsed_fixture();
    let contract = OsrScalarReturnContract {
        payload_slots: vec![2, 3, 4, 5],
        i64_payload_slots: vec![2, 3, 4, 5],
        return_slot: 3,
    };

    assert_eq!(
        packed_array_unrolled_scalar_loop_shape(
            &parsed,
            Some(3),
            &[2, 3, 4, 5],
            Some(&contract),
            Some(2)
        ),
        Some(PackedArrayUnrolledScalarLoopShape::Computed {
            receiver_slot: 2,
            accumulator_slot: 3,
            state_slot: 4,
            induction_slot: 5,
            bound_const: 7_000_000,
            step_const: 5,
            mask_const: 15,
        })
    );
}

#[test]
fn packed_array_computed_scalar_loop_publishes_masked_local_bound_requirement() {
    let parsed = packed_array_computed_scalar_loop_parsed_fixture();
    let bounded_sites = packed_read_bounded_index_sites(
        &parsed,
        Some(&[
            LocalDomain::SafeI64,
            LocalDomain::SafeI64,
            LocalDomain::ObjectBits,
            LocalDomain::SafeI64,
            LocalDomain::SafeI64,
            LocalDomain::SafeI64,
        ]),
    );

    assert_eq!(bounded_sites.len(), 1);
    assert_eq!(bounded_sites[0].index_slot_bound, Some(4));
    assert_eq!(bounded_sites[0].mask, PackedReadIndexMask::I32(15));
    assert_eq!(
        packed_read_masked_index_bound_requirements(&parsed, &bounded_sites),
        vec![PackedReadMaskedIndexBoundRequirement {
            read_site_index: 15,
            receiver_slot: 2,
            mask: PackedReadIndexMask::I32(15),
            guard_site_indices: vec![6],
            guard_sites: vec![PackedReadMaskedIndexGuardSite {
                site_index: 6,
                op: PackedReadMaskedIndexGuardOp::Add,
                operand_slots: vec![4],
            }],
            operand_slots: vec![4],
            operand_bounds: vec![PackedReadMaskedIndexOperandBound {
                operand_slot: 4,
                exclusive_upper_bound: PackedReadAffineUpperBound::Constant(16),
            }],
        }]
    );
}

#[test]
fn packed_periodic_descriptor_accepts_computed_mask_shape() {
    let parsed = packed_array_computed_scalar_loop_parsed_fixture();
    let shape = PackedArrayUnrolledScalarLoopShape::Computed {
        receiver_slot: 2,
        accumulator_slot: 3,
        state_slot: 4,
        induction_slot: 5,
        bound_const: 7_000_000,
        step_const: 5,
        mask_const: 15,
    };

    assert_eq!(
        packed_periodic_loop_descriptor(&parsed, shape),
        Some(PackedPeriodicLoopDescriptor::ComputedMask {
            receiver_slot: 2,
            accumulator_slot: 3,
            state_slot: 4,
            induction_slot: 5,
            bound_const: 7_000_000,
            step_const: 5,
            mask_const: 15,
            period_len: 16,
        })
    );
}

#[test]
fn packed_periodic_descriptor_rejects_heap_write_or_call_body() {
    let mut parsed = packed_array_affine_scalar_loop_parsed_fixture();
    parsed.insert(10, (30, ParsedOp::SetIndexOnObject));
    let shape = PackedArrayUnrolledScalarLoopShape::Affine {
        receiver_slot: 2,
        accumulator_slot: 3,
        induction_slot: 4,
        bound_const: 8_000_000,
        mask_const: 7,
    };

    assert_eq!(packed_periodic_loop_descriptor(&parsed, shape), None);
}

#[test]
fn packed_periodic_descriptor_rejects_non_period_mask() {
    let parsed = packed_array_affine_scalar_loop_parsed_fixture();
    let shape = PackedArrayUnrolledScalarLoopShape::Affine {
        receiver_slot: 2,
        accumulator_slot: 3,
        induction_slot: 4,
        bound_const: 8_000_000,
        mask_const: 6,
    };

    assert_eq!(packed_periodic_loop_descriptor(&parsed, shape), None);
}

#[test]
fn packed_array_unrolled_scalar_loop_shape_rejects_missing_metadata_contract() {
    let parsed = packed_array_affine_scalar_loop_parsed_fixture();
    let contract = OsrScalarReturnContract {
        payload_slots: vec![2, 3, 4],
        i64_payload_slots: vec![2, 3, 4],
        return_slot: 3,
    };

    assert_eq!(
        packed_array_unrolled_scalar_loop_shape(
            &parsed,
            Some(3),
            &[2, 3, 4],
            Some(&contract),
            None
        ),
        None
    );
    assert_eq!(
        packed_array_unrolled_scalar_loop_shape(
            &parsed,
            Some(3),
            &[2, 3, 4],
            Some(&contract),
            Some(1)
        ),
        None
    );
}

#[test]
fn packed_array_unrolled_scalar_factor_allows_only_probe_values() {
    std::env::remove_var("CRUFT_LEJIT_PACKED_ARRAY_UNROLLED_SCALAR_FACTOR");
    assert_eq!(packed_array_unrolled_scalar_factor(), 4);

    std::env::set_var("CRUFT_LEJIT_PACKED_ARRAY_UNROLLED_SCALAR_FACTOR", "8");
    assert_eq!(packed_array_unrolled_scalar_factor(), 8);

    std::env::set_var("CRUFT_LEJIT_PACKED_ARRAY_UNROLLED_SCALAR_FACTOR", "16");
    assert_eq!(packed_array_unrolled_scalar_factor(), 16);

    std::env::set_var("CRUFT_LEJIT_PACKED_ARRAY_UNROLLED_SCALAR_FACTOR", "12");
    assert_eq!(packed_array_unrolled_scalar_factor(), 4);
    std::env::remove_var("CRUFT_LEJIT_PACKED_ARRAY_UNROLLED_SCALAR_FACTOR");
}

fn packed_array_affine_scalar_loop_parsed_fixture() -> Vec<(usize, ParsedOp)> {
    vec![
        (0, ParsedOp::LoadLocal(4)),
        (3, ParsedOp::PushI32(8_000_000)),
        (8, ParsedOp::Lt),
        (9, ParsedOp::JumpIfFalse(55)),
        (14, ParsedOp::LoadLocal(3)),
        (17, ParsedOp::LoadLocal(2)),
        (20, ParsedOp::LoadLocal(4)),
        (23, ParsedOp::PushI32(7)),
        (28, ParsedOp::BitAnd),
        (29, ParsedOp::GetIndexOnObject),
        (30, ParsedOp::Add),
        (31, ParsedOp::Dup),
        (32, ParsedOp::StoreLocal(3)),
        (35, ParsedOp::Pop),
        (36, ParsedOp::LoadLocal(4)),
        (39, ParsedOp::PushI32(1)),
        (44, ParsedOp::Add),
        (45, ParsedOp::Dup),
        (46, ParsedOp::StoreLocal(4)),
        (49, ParsedOp::Pop),
        (50, ParsedOp::Jump(0)),
        (55, ParsedOp::ReturnUndef),
    ]
}

fn packed_array_computed_scalar_loop_parsed_fixture() -> Vec<(usize, ParsedOp)> {
    vec![
        (0, ParsedOp::LoadLocal(5)),
        (3, ParsedOp::PushI32(7_000_000)),
        (8, ParsedOp::Lt),
        (9, ParsedOp::JumpIfFalse(69)),
        (14, ParsedOp::LoadLocal(4)),
        (17, ParsedOp::PushI32(5)),
        (22, ParsedOp::Add),
        (23, ParsedOp::PushI32(15)),
        (28, ParsedOp::BitAnd),
        (29, ParsedOp::Dup),
        (30, ParsedOp::StoreLocal(4)),
        (33, ParsedOp::Pop),
        (34, ParsedOp::LoadLocal(3)),
        (37, ParsedOp::LoadLocal(2)),
        (40, ParsedOp::LoadLocal(4)),
        (43, ParsedOp::GetIndexOnObject),
        (44, ParsedOp::Add),
        (45, ParsedOp::Dup),
        (46, ParsedOp::StoreLocal(3)),
        (49, ParsedOp::Pop),
        (50, ParsedOp::LoadLocal(5)),
        (53, ParsedOp::PushI32(1)),
        (58, ParsedOp::Add),
        (59, ParsedOp::Dup),
        (60, ParsedOp::StoreLocal(5)),
        (63, ParsedOp::Pop),
        (64, ParsedOp::Jump(0)),
        (69, ParsedOp::ReturnUndef),
    ]
}

#[test]
fn mdoa_ext26_classifies_local_minus_i32_loop_bound_for_affine_group() {
    let mut bc = Vec::new();
    let loop_top = bc.len();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 2);
    encode_op(&mut bc, Op::Sub);
    encode_op(&mut bc, Op::Lt);
    encode_op(&mut bc, Op::JumpIfFalse);
    let jif_disp_at = bc.len();
    encode_i32(&mut bc, 0);
    for offset in [0, 1, 2] {
        encode_op(&mut bc, Op::LoadLocal);
        encode_u16(&mut bc, 0);
        encode_op(&mut bc, Op::LoadLocal);
        encode_u16(&mut bc, 1);
        if offset > 0 {
            encode_op(&mut bc, Op::PushI32);
            encode_i32(&mut bc, offset);
            encode_op(&mut bc, Op::Add);
        }
        encode_op(&mut bc, Op::GetIndex);
        encode_op(&mut bc, Op::StoreLocal);
        encode_u16(&mut bc, 2);
    }
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::Inc);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::Jump);
    let jump_disp_at = bc.len();
    let jump_next_pc = bc.len() + 4;
    encode_i32(&mut bc, loop_top as i32 - jump_next_pc as i32);
    let exit_pc = bc.len();
    let jif_disp = exit_pc as i32 - (jif_disp_at + 4) as i32;
    bc[jif_disp_at..jif_disp_at + 4].copy_from_slice(&jif_disp.to_le_bytes());
    encode_op(&mut bc, Op::ReturnUndef);
    let _ = jump_disp_at;

    let proto = osr_proto_with_locals(bc, 4);
    let jit = compile_function_osr(&proto).expect("derived affine loop-bound proof should compile");

    assert_eq!(jit.packed_read_affine_index_groups.len(), 1);
    assert_eq!(jit.packed_read_affine_loop_bound_proofs.len(), 1);
    assert_eq!(
        jit.packed_read_affine_loop_bound_proofs[0],
        PackedReadAffineLoopBoundProof {
            receiver_slot: 0,
            index_slot: 1,
            max_non_negative_offset: 2,
            exclusive_upper_bound: PackedReadAffineUpperBound::LocalMinusI32 {
                slot: 3,
                subtrahend: 2,
            },
        }
    );
}

#[test]
fn mdoa_ext27_affine_fast_compiles_under_loop_bound_proof() {
    crate::deopt::set_inline_ic_layout(crate::deopt::InlineIcLayout {
        slot_stride: 64,
        slot_payload_off: 8,
        object_shape_off: 0,
        object_shape_values_off: 0,
        vec_ptr_off: 0,
        value_size: 16,
        value_number_payload_off: 8,
        value_payload_off: 8,
        value_tag_number: 1,
        value_tag_boolean: 2,
        value_tag_string: 4,
        value_tag_object: 7,
        verified: true,
        object_array_dense_off: 16,
        object_dense_elements_off: 24,
        vec_len_off: 8,
        vec_cap_off: 16,
        array_verified: true,
        object_array_packed_all_safe_i64_off: 31,
        object_array_packed_off: 32,
        object_dense_doubles_off: 40,
        object_dense_i64_sidecar_valid_off: 33,
    });
    std::env::set_var("CRUFT_AGE_PACKED_READ", "1");
    std::env::remove_var("CRUFT_LEJIT_PACKED_READ_AFFINE_FAST");
    assert!(env_flag_enabled_by_default(
        "CRUFT_LEJIT_PACKED_READ_AFFINE_FAST"
    ));
    std::env::set_var("CRUFT_LEJIT_PACKED_READ_AFFINE_FAST", "0");
    assert!(!env_flag_enabled_by_default(
        "CRUFT_LEJIT_PACKED_READ_AFFINE_FAST"
    ));
    std::env::remove_var("CRUFT_LEJIT_PACKED_READ_AFFINE_FAST");

    let mut bc = Vec::new();
    let loop_top = bc.len();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 2);
    encode_op(&mut bc, Op::Sub);
    encode_op(&mut bc, Op::Lt);
    encode_op(&mut bc, Op::JumpIfFalse);
    let jif_disp_at = bc.len();
    encode_i32(&mut bc, 0);
    for offset in [0, 1, 2] {
        encode_op(&mut bc, Op::LoadLocal);
        encode_u16(&mut bc, 0);
        encode_op(&mut bc, Op::LoadLocal);
        encode_u16(&mut bc, 1);
        if offset > 0 {
            encode_op(&mut bc, Op::PushI32);
            encode_i32(&mut bc, offset);
            encode_op(&mut bc, Op::Add);
        }
        encode_op(&mut bc, Op::GetIndex);
        encode_op(&mut bc, Op::StoreLocal);
        encode_u16(&mut bc, 2);
    }
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::Inc);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::Jump);
    let jump_disp_at = bc.len();
    let jump_next_pc = bc.len() + 4;
    encode_i32(&mut bc, loop_top as i32 - jump_next_pc as i32);
    let exit_pc = bc.len();
    let jif_disp = exit_pc as i32 - (jif_disp_at + 4) as i32;
    bc[jif_disp_at..jif_disp_at + 4].copy_from_slice(&jif_disp.to_le_bytes());
    encode_op(&mut bc, Op::ReturnUndef);
    let _ = jump_disp_at;

    let proto = osr_proto_with_locals(bc, 4);
    let jit = compile_function_inner(&proto, true, false, true)
        .expect("affine fast should compile under loop-bound proof");
    std::env::set_var("CRUFT_LEJIT_PACKED_READ_I64_REDUCTION_PROBE", "1");
    let i64_jit = compile_function_inner(&proto, true, false, true)
        .expect("affine i64 metadata should compile under loop-bound proof");
    let f64_fallback_jit = compile_function_osr_mdoa_f64(&proto)
        .expect("affine f64 fallback should compile under loop-bound proof");

    std::env::remove_var("CRUFT_AGE_PACKED_READ");
    std::env::remove_var("CRUFT_LEJIT_PACKED_READ_AFFINE_FAST");
    std::env::remove_var("CRUFT_LEJIT_PACKED_READ_I64_REDUCTION_PROBE");
    crate::deopt::set_inline_ic_layout(crate::deopt::InlineIcLayout::default());

    assert_eq!(jit.packed_read_affine_loop_bound_proofs.len(), 1);
    assert_eq!(i64_jit.packed_read_all_safe_i64_slots, vec![0]);
    assert!(f64_fallback_jit.packed_read_all_safe_i64_slots.is_empty());
}

#[test]
fn mdoa_ext10_guard_strip_probe_still_compiles_index_operands() {
    std::env::set_var("CRUFT_LEJIT_MDOA_STRIP_SAFE_GUARD", "1");
    mdoa_ext9_classifies_read_only_integer_index_operands();
    std::env::remove_var("CRUFT_LEJIT_MDOA_STRIP_SAFE_GUARD");
}

fn compile_raw_packed_read_import(observe: bool) {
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

    crate::deopt::set_inline_ic_layout(crate::deopt::InlineIcLayout {
        slot_stride: 64,
        slot_payload_off: 8,
        object_shape_off: 0,
        object_shape_values_off: 0,
        vec_ptr_off: 0,
        value_size: 16,
        value_number_payload_off: 8,
        value_payload_off: 8,
        value_tag_number: 1,
        value_tag_boolean: 2,
        value_tag_string: 4,
        value_tag_object: 7,
        verified: true,
        object_array_dense_off: 16,
        object_dense_elements_off: 24,
        vec_len_off: 8,
        vec_cap_off: 16,
        array_verified: true,
        object_array_packed_all_safe_i64_off: 31,
        object_array_packed_off: 32,
        object_dense_doubles_off: 40,
        object_dense_i64_sidecar_valid_off: 33,
    });
    std::env::set_var("CRUFT_LEJIT_PACKED_READ_RAW", "1");
    if observe {
        std::env::set_var("CRUFT_LEJIT_PACKED_READ_RAW_PROBE", "1");
    } else {
        std::env::remove_var("CRUFT_LEJIT_PACKED_READ_RAW_PROBE");
    }

    let proto = osr_proto_with_locals(bc, 3);
    let jit = compile_function_inner(&proto, true, false, true)
        .expect("raw packed-read thunk import should compile under opt-in");

    std::env::remove_var("CRUFT_LEJIT_PACKED_READ_RAW");
    std::env::remove_var("CRUFT_LEJIT_PACKED_READ_RAW_PROBE");
    crate::deopt::set_inline_ic_layout(crate::deopt::InlineIcLayout::default());

    assert!(jit.mixed_domain_osr);
    assert_eq!(jit.packed_read_elision_slots, vec![0]);
}
