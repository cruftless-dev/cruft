use super::*;

#[test]
fn predicate_obj_obj_leaf_is_branch_deopt_arity_two() {
    assert_eq!(direct_call_leaf_arity(DirectCallLeaf::PredicateObjObj), 2);
    assert!(direct_call_leaf_may_deopt(DirectCallLeaf::PredicateObjObj));
    assert_eq!(direct_call_leaf_arity(DirectCallLeaf::PredicateObjNum), 2);
    assert!(direct_call_leaf_may_deopt(DirectCallLeaf::PredicateObjNum));
}

#[test]
fn spectral_fused_read_map_requires_exact_three_lane_packet() {
    let site = crate::deopt::DeoptSite {
        reason: crate::deopt::DeoptReason::IntegerOverflow { op_pc: 77 },
        resume_pc: 77,
        live_locals: Vec::new(),
        stack_depth: 3,
        stack_slots: vec![
            crate::deopt::DeoptLiveLocal {
                interp_slot: 0,
                jit_location: crate::deopt::JitLocation::Register(0),
            },
            crate::deopt::DeoptLiveLocal {
                interp_slot: 1,
                jit_location: crate::deopt::JitLocation::Register(1),
            },
            crate::deopt::DeoptLiveLocal {
                interp_slot: 2,
                jit_location: crate::deopt::JitLocation::Register(2),
            },
        ],
    };
    let map = SpectralFusedReadDeoptDomainMap {
        site_id: 4,
        generated_resume_pc: 77,
        source_read_resume_pc: 85,
        f64_bits_stack_indices: vec![0, 2],
        object_stack_indices: vec![1],
    };
    assert!(map.matches_site(4, &site));
    assert!(!map.matches_site(3, &site));
    let mut malformed = site;
    malformed.stack_depth = 2;
    assert!(!map.matches_site(4, &malformed));
}

#[test]
fn call_direct_leaf2_indexed_mul_accumulator_stays_f64() {
    let length_idx = crate::ic_table::lookup_by_key("length").expect("length IC entry");
    let parsed = vec![
        (0, ParsedOp::LoadLocal(4)),
        (3, ParsedOp::LoadLocal(0)),
        (6, ParsedOp::IcPropertyGet(length_idx)),
        (9, ParsedOp::Lt),
        (10, ParsedOp::JumpIfFalse(176)),
        (15, ParsedOp::TdzSeedLocal(5)),
        (19, ParsedOp::PushI32(0)),
        (24, ParsedOp::InitLocal(5)),
        (27, ParsedOp::PushI32(0)),
        (32, ParsedOp::InitLocal(6)),
        (35, ParsedOp::LoadLocal(6)),
        (38, ParsedOp::ResetLocalCellNop),
        (41, ParsedOp::StoreLocal(6)),
        (44, ParsedOp::LoadLocal(6)),
        (47, ParsedOp::LoadLocal(0)),
        (50, ParsedOp::IcPropertyGet(length_idx)),
        (53, ParsedOp::Lt),
        (54, ParsedOp::JumpIfFalse(129)),
        (59, ParsedOp::LoadLocal(5)),
        (
            62,
            ParsedOp::StableCalleePreload {
                upvalue_slot: 0,
                local_slot: 11,
            },
        ),
        (68, ParsedOp::LoadLocal(11)),
        (71, ParsedOp::LoadLocal(4)),
        (74, ParsedOp::LoadLocal(6)),
        (
            77,
            ParsedOp::CallDirectLeaf2 {
                callee_slot: 11,
                leaf: DirectCallLeaf::Arg0Arg1SpectralNormA,
            },
        ),
        (79, ParsedOp::LoadLocal(0)),
        (82, ParsedOp::LoadLocal(6)),
        (85, ParsedOp::GetIndexOnObject),
        (86, ParsedOp::Mul),
        (87, ParsedOp::Add),
        (88, ParsedOp::Dup),
        (89, ParsedOp::StoreLocal(5)),
        (92, ParsedOp::Pop),
        (93, ParsedOp::LoadLocal(6)),
        (96, ParsedOp::ResetLocalCellNop),
        (99, ParsedOp::StoreLocal(6)),
        (102, ParsedOp::LoadLocal(6)),
        (105, ParsedOp::ToNumeric),
        (106, ParsedOp::Dup),
        (107, ParsedOp::StoreLocal(7)),
        (110, ParsedOp::Inc),
        (111, ParsedOp::StoreLocal(8)),
        (114, ParsedOp::LoadLocal(8)),
        (117, ParsedOp::StoreLocal(6)),
        (120, ParsedOp::LoadLocal(7)),
        (123, ParsedOp::Pop),
        (124, ParsedOp::Jump(44)),
        (129, ParsedOp::LoadLocal(1)),
        (132, ParsedOp::LoadLocal(4)),
        (135, ParsedOp::LoadLocal(5)),
        (138, ParsedOp::SetIndexOnObject),
        (139, ParsedOp::Pop),
        (140, ParsedOp::ReturnUndef),
    ];

    let slots = mixed_domain_slots(&parsed, &[]);
    assert!(
        !slots.i64_slots.contains(&5),
        "spectral accumulator slot stores fractional CallDirectLeaf2 * indexed-read values"
    );
    assert!(slots.f64_slots.contains(&5));
    assert!(slots.i64_slots.contains(&6));
}

#[test]
fn stable_calldirect_spectral_accumulator_slot_is_f64() {
    let length_idx = crate::ic_table::lookup_by_key("length").expect("length IC");
    let parsed = vec![
        (0, ParsedOp::LoadLocal(3)),
        (3, ParsedOp::LoadLocal(0)),
        (6, ParsedOp::IcPropertyGet(length_idx)),
        (9, ParsedOp::Lt),
        (10, ParsedOp::JumpIfFalse(176)),
        (15, ParsedOp::TdzSeedLocal(4)),
        (19, ParsedOp::PushI32(0)),
        (24, ParsedOp::InitLocal(4)),
        (27, ParsedOp::PushI32(0)),
        (32, ParsedOp::InitLocal(5)),
        (35, ParsedOp::LoadLocal(5)),
        (38, ParsedOp::ResetLocalCellNop),
        (41, ParsedOp::StoreLocal(5)),
        (44, ParsedOp::LoadLocal(5)),
        (47, ParsedOp::LoadLocal(0)),
        (50, ParsedOp::IcPropertyGet(length_idx)),
        (53, ParsedOp::Lt),
        (54, ParsedOp::JumpIfFalse(129)),
        (59, ParsedOp::LoadLocal(4)),
        (
            62,
            ParsedOp::StableCalleePreload {
                upvalue_slot: 0,
                local_slot: 10,
            },
        ),
        (68, ParsedOp::LoadLocal(10)),
        (71, ParsedOp::LoadLocal(3)),
        (74, ParsedOp::LoadLocal(5)),
        (
            77,
            ParsedOp::CallDirect {
                arity: 2,
                callee_slot: 10,
            },
        ),
        (79, ParsedOp::LoadLocal(0)),
        (82, ParsedOp::LoadLocal(5)),
        (85, ParsedOp::GetIndexOnObject),
        (86, ParsedOp::Mul),
        (87, ParsedOp::Add),
        (88, ParsedOp::Dup),
        (89, ParsedOp::StoreLocal(4)),
        (92, ParsedOp::Pop),
        (93, ParsedOp::LoadLocal(5)),
        (96, ParsedOp::ResetLocalCellNop),
        (99, ParsedOp::StoreLocal(5)),
        (102, ParsedOp::LoadLocal(5)),
        (105, ParsedOp::ToNumeric),
        (106, ParsedOp::Dup),
        (107, ParsedOp::StoreLocal(6)),
        (110, ParsedOp::Inc),
        (111, ParsedOp::StoreLocal(7)),
        (114, ParsedOp::LoadLocal(7)),
        (117, ParsedOp::StoreLocal(5)),
        (120, ParsedOp::LoadLocal(6)),
        (123, ParsedOp::Pop),
        (124, ParsedOp::Jump(44)),
        (129, ParsedOp::LoadLocal(1)),
        (132, ParsedOp::LoadLocal(3)),
        (135, ParsedOp::LoadLocal(4)),
        (138, ParsedOp::SetIndexOnObject),
        (139, ParsedOp::Pop),
        (140, ParsedOp::LoadLocal(3)),
        (143, ParsedOp::ResetLocalCellNop),
        (146, ParsedOp::StoreLocal(3)),
        (149, ParsedOp::LoadLocal(3)),
        (152, ParsedOp::ToNumeric),
        (153, ParsedOp::Dup),
        (154, ParsedOp::StoreLocal(8)),
        (157, ParsedOp::Inc),
        (158, ParsedOp::StoreLocal(9)),
        (161, ParsedOp::LoadLocal(9)),
        (164, ParsedOp::StoreLocal(3)),
        (167, ParsedOp::LoadLocal(8)),
        (170, ParsedOp::Pop),
        (171, ParsedOp::Jump(0)),
        (176, ParsedOp::ReturnUndef),
    ];

    let slots = mixed_domain_slots(&parsed, &[]);
    assert!(
        !slots.i64_slots.contains(&4),
        "stable CallDirect spectral accumulator slot stores fractional products: {slots:?}"
    );
    assert!(slots.f64_slots.contains(&4), "{slots:?}");
    assert!(
        slots.i64_slots.contains(&5),
        "inner induction slot should remain SafeI64: {slots:?}"
    );
}

#[test]
fn spectral_call_read_mul_fusion_probe_names_producer_consumer_window() {
    let parsed = vec![
        (59, ParsedOp::LoadLocal(5)),
        (
            62,
            ParsedOp::StableCalleePreload {
                upvalue_slot: 0,
                local_slot: 11,
            },
        ),
        (68, ParsedOp::LoadLocal(11)),
        (71, ParsedOp::LoadLocal(4)),
        (74, ParsedOp::LoadLocal(6)),
        (
            77,
            ParsedOp::CallDirectLeaf2 {
                callee_slot: 11,
                leaf: DirectCallLeaf::Arg0Arg1SpectralNormA,
            },
        ),
        (79, ParsedOp::LoadLocal(0)),
        (82, ParsedOp::LoadLocal(6)),
        (85, ParsedOp::GetIndexOnObject),
        (86, ParsedOp::Mul),
        (87, ParsedOp::Add),
        (88, ParsedOp::Dup),
        (89, ParsedOp::StoreLocal(5)),
        (92, ParsedOp::Pop),
    ];

    assert_eq!(
        spectral_call_read_mul_fusion_sites(&parsed, &[]),
        vec![(
            77,
            85,
            11,
            DirectCallLeaf::Arg0Arg1SpectralNormA,
            4,
            6,
            0,
            6,
            5
        )]
    );
}

#[test]
fn spectral_call_read_mul_fusion_keeps_call_arg_and_read_index_distinct() {
    let parsed = vec![
        (59, ParsedOp::LoadLocal(5)),
        (
            62,
            ParsedOp::StableCalleePreload {
                upvalue_slot: 0,
                local_slot: 11,
            },
        ),
        (68, ParsedOp::LoadLocal(11)),
        (71, ParsedOp::LoadLocal(6)),
        (74, ParsedOp::LoadLocal(4)),
        (
            77,
            ParsedOp::CallDirectLeaf2 {
                callee_slot: 11,
                leaf: DirectCallLeaf::Arg0Arg1SpectralNormA,
            },
        ),
        (79, ParsedOp::LoadLocal(0)),
        (82, ParsedOp::LoadLocal(6)),
        (85, ParsedOp::GetIndexOnObject),
        (86, ParsedOp::Mul),
        (87, ParsedOp::Add),
        (88, ParsedOp::Dup),
        (89, ParsedOp::StoreLocal(5)),
        (92, ParsedOp::Pop),
    ];

    assert_eq!(
        spectral_call_read_mul_fusion_sites(&parsed, &[]),
        vec![(
            77,
            85,
            11,
            DirectCallLeaf::Arg0Arg1SpectralNormA,
            6,
            4,
            0,
            6,
            5
        )]
    );
}

#[test]
fn spectral_call_read_mul_fusion_accepts_affine_div_leaf() {
    let parsed = vec![
        (59, ParsedOp::LoadLocal(5)),
        (
            62,
            ParsedOp::StableCalleePreload {
                upvalue_slot: 0,
                local_slot: 11,
            },
        ),
        (68, ParsedOp::LoadLocal(11)),
        (71, ParsedOp::LoadLocal(4)),
        (74, ParsedOp::LoadLocal(6)),
        (
            77,
            ParsedOp::CallDirectLeaf2 {
                callee_slot: 11,
                leaf: DirectCallLeaf::Arg0Arg1AffineDiv {
                    arg0_add: 1.0,
                    arg0_mul: 2.0,
                    arg1_add: 3.0,
                    arg1_mul: 4.0,
                    denom_add: 5.0,
                },
            },
        ),
        (79, ParsedOp::LoadLocal(0)),
        (82, ParsedOp::LoadLocal(6)),
        (85, ParsedOp::GetIndexOnObject),
        (86, ParsedOp::Mul),
        (87, ParsedOp::Add),
        (88, ParsedOp::Dup),
        (89, ParsedOp::StoreLocal(5)),
        (92, ParsedOp::Pop),
    ];

    assert_eq!(
        spectral_call_read_mul_fusion_sites(&parsed, &[]),
        vec![(
            77,
            85,
            11,
            DirectCallLeaf::Arg0Arg1AffineDiv {
                arg0_add: 1.0,
                arg0_mul: 2.0,
                arg1_add: 3.0,
                arg1_mul: 4.0,
                denom_add: 5.0,
            },
            4,
            6,
            0,
            6,
            5,
        )]
    );
}

#[test]
fn spectral_call_read_mul_fusion_rewrite_keeps_call_arg_and_read_index_distinct() {
    let mut parsed = vec![
        (59, ParsedOp::LoadLocal(5)),
        (
            62,
            ParsedOp::StableCalleePreload {
                upvalue_slot: 0,
                local_slot: 11,
            },
        ),
        (68, ParsedOp::LoadLocal(11)),
        (71, ParsedOp::LoadLocal(6)),
        (74, ParsedOp::LoadLocal(4)),
        (
            77,
            ParsedOp::CallDirectLeaf2 {
                callee_slot: 11,
                leaf: DirectCallLeaf::Arg0Arg1SpectralNormA,
            },
        ),
        (79, ParsedOp::LoadLocal(0)),
        (82, ParsedOp::LoadLocal(6)),
        (85, ParsedOp::GetIndexOnObject),
        (86, ParsedOp::Mul),
        (87, ParsedOp::Add),
        (88, ParsedOp::Dup),
        (89, ParsedOp::StoreLocal(5)),
        (92, ParsedOp::Pop),
    ];

    std::env::set_var("CRUFT_LEJIT_SPECTRAL_CALL_READ_MUL_FUSED_LOWERING", "1");
    rewrite_spectral_call_read_mul_fusion(&mut parsed, &[]);
    std::env::remove_var("CRUFT_LEJIT_SPECTRAL_CALL_READ_MUL_FUSED_LOWERING");

    assert_eq!(parsed.len(), 1);
    assert!(matches!(
        parsed[0],
        (
            77,
            ParsedOp::SpectralCallReadMulAccumulate {
                leaf: DirectCallLeaf::Arg0Arg1SpectralNormA,
                row_slot: 6,
                arg1_slot: 4,
                receiver_slot: 0,
                read_index_slot: 6,
                accumulator_slot: 5,
                read_resume_pc: 85,
            }
        )
    ));
}

#[test]
fn spectral_call_read_mul_fusion_marks_accumulator_written_for_storeback() {
    let parsed = vec![
        (
            77,
            ParsedOp::SpectralCallReadMulAccumulate {
                leaf: DirectCallLeaf::Arg0Arg1SpectralNormA,
                read_resume_pc: 85,
                row_slot: 6,
                arg1_slot: 4,
                receiver_slot: 0,
                read_index_slot: 6,
                accumulator_slot: 5,
            },
        ),
        (94, ParsedOp::LoadLocal(5)),
    ];

    let written = parsed_written_slots(&parsed);
    assert!(written.contains(&5));
    assert!(!written.contains(&4));
    assert!(!written.contains(&6));
}

#[test]
fn spectral_call_read_mul_fusion_counts_as_indexed_heap_read() {
    let op = ParsedOp::SpectralCallReadMulAccumulate {
        leaf: DirectCallLeaf::Arg0Arg1SpectralNormA,
        read_resume_pc: 85,
        row_slot: 6,
        arg1_slot: 4,
        receiver_slot: 0,
        read_index_slot: 6,
        accumulator_slot: 5,
    };

    assert!(parsed_op_reads_indexed_heap(&op));
    assert!(parsed_op_reads_indexed_heap(&ParsedOp::GetIndexOnObject));
    assert!(!parsed_op_reads_indexed_heap(&ParsedOp::SetIndexOnObject));
}

#[test]
fn spectral_call_read_mul_fusion_rewrite_collapses_window() {
    let mut parsed = vec![
        (59, ParsedOp::LoadLocal(5)),
        (
            62,
            ParsedOp::StableCalleePreload {
                upvalue_slot: 0,
                local_slot: 11,
            },
        ),
        (68, ParsedOp::LoadLocal(11)),
        (71, ParsedOp::LoadLocal(4)),
        (74, ParsedOp::LoadLocal(6)),
        (
            77,
            ParsedOp::CallDirectLeaf2 {
                callee_slot: 11,
                leaf: DirectCallLeaf::Arg0Arg1SpectralNormA,
            },
        ),
        (79, ParsedOp::LoadLocal(0)),
        (82, ParsedOp::LoadLocal(6)),
        (85, ParsedOp::GetIndexOnObject),
        (86, ParsedOp::Mul),
        (87, ParsedOp::Add),
        (88, ParsedOp::Dup),
        (89, ParsedOp::StoreLocal(5)),
        (92, ParsedOp::Pop),
    ];

    std::env::set_var("CRUFT_LEJIT_SPECTRAL_CALL_READ_MUL_FUSED_LOWERING", "1");
    rewrite_spectral_call_read_mul_fusion(&mut parsed, &[]);
    std::env::remove_var("CRUFT_LEJIT_SPECTRAL_CALL_READ_MUL_FUSED_LOWERING");

    assert_eq!(parsed.len(), 1);
    assert!(matches!(
        parsed[0],
        (
            77,
            ParsedOp::SpectralCallReadMulAccumulate {
                leaf: DirectCallLeaf::Arg0Arg1SpectralNormA,
                row_slot: 4,
                arg1_slot: 6,
                receiver_slot: 0,
                read_index_slot: 6,
                accumulator_slot: 5,
                read_resume_pc: 85,
            }
        )
    ));
}

#[test]
fn setindex_receiver_stays_object_domain_in_mixed_osr() {
    let parsed = vec![
        (0, ParsedOp::PushI32(0)),
        (1, ParsedOp::StoreLocal(4)),
        (2, ParsedOp::PushI32(0)),
        (3, ParsedOp::StoreLocal(5)),
        (4, ParsedOp::LoadLocal(5)),
        (
            5,
            ParsedOp::StableCalleePreload {
                upvalue_slot: 0,
                local_slot: 11,
            },
        ),
        (6, ParsedOp::LoadLocal(11)),
        (7, ParsedOp::LoadLocal(4)),
        (8, ParsedOp::LoadLocal(6)),
        (
            9,
            ParsedOp::CallDirectLeaf2 {
                callee_slot: 11,
                leaf: DirectCallLeaf::Arg0Arg1SpectralNormA,
            },
        ),
        (10, ParsedOp::LoadLocal(0)),
        (11, ParsedOp::LoadLocal(6)),
        (12, ParsedOp::GetIndexOnObject),
        (13, ParsedOp::Mul),
        (14, ParsedOp::Add),
        (15, ParsedOp::Dup),
        (16, ParsedOp::StoreLocal(5)),
        (17, ParsedOp::Pop),
        (18, ParsedOp::LoadLocal(1)),
        (19, ParsedOp::LoadLocal(4)),
        (20, ParsedOp::LoadLocal(5)),
        (21, ParsedOp::SetIndexOnObject),
        (22, ParsedOp::Pop),
        (23, ParsedOp::ReturnUndef),
    ];

    let slots = mixed_domain_slots(&parsed, &[]);
    assert!(
        slots.object_slots.contains(&1),
        "SetIndexOnObject receiver must be carried as object-domain: {slots:?}"
    );
    assert!(
        !slots.f64_slots.contains(&1),
        "SetIndexOnObject receiver must not be reclassified as numeric f64: {slots:?}"
    );
}
