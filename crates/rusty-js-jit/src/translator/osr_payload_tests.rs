use super::*;

#[test]
fn comparison_result_store_materializes_boolean_local_domain() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (1, ParsedOp::LoadLocal(1)),
        (2, ParsedOp::Lt),
        (3, ParsedOp::Dup),
        (4, ParsedOp::StoreLocal(2)),
        (5, ParsedOp::Pop),
        (6, ParsedOp::ReturnUndef),
    ];

    assert_eq!(
        comparison_result_boolean_materialization_slots(&parsed),
        vec![2]
    );
    assert_eq!(
        comparison_result_stored_to_unowned_local(&parsed, &[2]),
        None
    );
    assert_eq!(mixed_domain_slots(&parsed, &[]).boolean_slots, vec![2]);
}

#[test]
fn comparison_result_store_remains_f2_when_slot_has_numeric_write() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (1, ParsedOp::LoadLocal(1)),
        (2, ParsedOp::Lt),
        (3, ParsedOp::StoreLocal(2)),
        (4, ParsedOp::PushI32(7)),
        (5, ParsedOp::StoreLocal(2)),
        (6, ParsedOp::ReturnUndef),
    ];

    assert!(comparison_result_boolean_materialization_slots(&parsed).is_empty());
    assert_eq!(
        comparison_result_stored_to_unowned_local(&parsed, &[]),
        Some((2, 2))
    );
    assert!(!mixed_domain_slots(&parsed, &[]).boolean_slots.contains(&2));
}

#[test]
fn nested_backward_jump_targets_are_sorted_and_deduped() {
    let parsed = vec![
        (0, ParsedOp::PushI32(0)),
        (10, ParsedOp::JumpIfFalse(2)),
        (12, ParsedOp::Jump(2)),
        (30, ParsedOp::JumpIfTrue(18)),
        (40, ParsedOp::JumpIfFalse(0)),
        (50, ParsedOp::Jump(60)),
    ];

    assert_eq!(nested_backward_jump_targets(&parsed), vec![0, 2, 18]);
}

#[test]
fn nested_backward_jump_targets_retains_normalized_outer_target_zero() {
    let parsed = vec![
        (0, ParsedOp::PushI32(0)),
        (10, ParsedOp::Jump(0)),
        (20, ParsedOp::Jump(6)),
    ];

    assert_eq!(nested_backward_jump_targets(&parsed), vec![0, 6]);
}

#[test]
fn deep_nest_f3_admits_only_a_complete_cross_level_payload_contract() {

    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::LoadLocal(1)),
        (6, ParsedOp::JumpIfFalse(24)),
        (11, ParsedOp::LoadLocal(2)),
        (14, ParsedOp::Jump(11)),
        (19, ParsedOp::Jump(0)),
        (24, ParsedOp::ReturnUndef),
    ];
    let locals = ["text", "count", "item"]
        .into_iter()
        .map(|name| LocalDescriptor {
            name: name.to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: true,
        })
        .collect::<Vec<_>>();
    let no_preloads = std::collections::HashSet::new();
    let incomplete = OsrScalarStorebackContract {
        payload_slots: vec![0, 1],
        i64_payload_slots: Vec::new(),
        object_payload_slots: Vec::new(),
        string_payload_slots: vec![0],
        storeback_slots: Some(Vec::new()),
        storeback_suffix_literals: Vec::new(),
    };
    assert!(validate_osr_admission_falsifiers(
        &parsed,
        &locals,
        Some(&incomplete),
        &no_preloads,
        &no_preloads,
        &no_preloads,
    )
    .expect_err("a nested result carrier may not be read from a stale frame")
    .contains("deep-nest OSR"));

    let complete = OsrScalarStorebackContract {
        payload_slots: vec![0, 1, 2],
        i64_payload_slots: Vec::new(),
        object_payload_slots: vec![2],
        string_payload_slots: vec![0],
        storeback_slots: Some(Vec::new()),
        storeback_suffix_literals: Vec::new(),
    };
    validate_osr_admission_falsifiers(
        &parsed,
        &locals,
        Some(&complete),
        &no_preloads,
        &no_preloads,
        &no_preloads,
    )
    .expect("a complete cross-level payload clears only the F3 admission gate");
}

#[test]
fn nested_backedge_payload_audit_conservatively_retains_inner_carriers() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::LoadLocal(1)),
        (6, ParsedOp::JumpIfFalse(24)),
        (11, ParsedOp::LoadLocal(2)),
        (14, ParsedOp::Jump(11)),
        (19, ParsedOp::Jump(0)),
        (24, ParsedOp::ReturnUndef),
    ];
    let locals = ["text", "count", "item"]
        .into_iter()
        .map(|name| LocalDescriptor {
            name: name.to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: true,
        })
        .collect::<Vec<_>>();
    let contract = OsrScalarStorebackContract {
        payload_slots: vec![0, 1],
        i64_payload_slots: Vec::new(),
        object_payload_slots: Vec::new(),
        string_payload_slots: vec![0],
        storeback_slots: Some(Vec::new()),
        storeback_suffix_literals: Vec::new(),
    };
    let no_preloads = std::collections::HashSet::new();
    let audit = nested_backedge_payload_audit(
        &parsed,
        &locals,
        Some(&contract),
        &no_preloads,
        &no_preloads,
        &no_preloads,
    )
    .expect("two backedges require an audit");

    assert_eq!(audit.targets, vec![0, 11]);
    assert_eq!(
        audit.missing_payload_by_target,

        vec![(0, vec![2]), (11, vec![2])]
    );
    assert_eq!(audit.residual_payload_slots, vec![2]);
    assert_eq!(audit.extended_payload_slots, vec![0, 1, 2]);
}

#[test]
fn osr_backward_livein_slots_at_targets_kills_stores_and_seeds_storeback() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (2, ParsedOp::StoreLocal(1)),
        (4, ParsedOp::LoadLocal(2)),
        (6, ParsedOp::InitLocal(3)),
        (8, ParsedOp::LoadLocal(1)),
        (10, ParsedOp::ReturnUndef),
    ];

    assert_eq!(
        osr_backward_livein_slots_at_targets(&parsed, 5, &[3, 4], &[0, 4, 8]),
        vec![(0, vec![0, 2, 4]), (4, vec![1, 2, 4]), (8, vec![1, 3, 4])]
    );
}

#[test]
fn osr_changed_live_slots_at_target_keeps_only_previously_written_source_live_state() {

    let parsed = vec![
        (0, ParsedOp::LoadLocal(2)),
        (3, ParsedOp::LoadLocal(1)),
        (6, ParsedOp::PushI32(1)),
        (9, ParsedOp::StoreLocal(1)),
        (12, ParsedOp::LoadLocal(2)),
        (15, ParsedOp::PushI32(1)),
        (18, ParsedOp::AddI64),
        (19, ParsedOp::InitLocal(4)),
        (22, ParsedOp::LoadLocal(1)),
        (25, ParsedOp::Return),
    ];

    assert_eq!(
        osr_changed_live_slots_at_targets(&parsed, 5, &[19]),
        vec![(19, vec![1])]
    );
}

#[test]
fn osr_changed_live_slots_at_target_carries_backedge_writes_to_later_iterations() {

    let parsed = vec![
        (0, ParsedOp::LoadLocal(1)),
        (3, ParsedOp::PushI32(1)),
        (6, ParsedOp::AddI64),
        (7, ParsedOp::InitLocal(2)),
        (10, ParsedOp::LoadLocal(1)),
        (13, ParsedOp::StoreLocal(1)),
        (16, ParsedOp::Jump(0)),
    ];

    assert_eq!(
        osr_changed_live_slots_at_targets(&parsed, 3, &[7]),
        vec![(7, vec![1])]
    );
}

#[test]
fn direct_exit_domain_map_refuses_integer_overflow_even_when_lanes_fit() {
    use super::direct_call_exit_domains::{describe, PayloadDomain};
    use crate::deopt::{DeoptLiveLocal, DeoptReason, DeoptSite, JitLocation};

    let site = DeoptSite {
        reason: DeoptReason::IntegerOverflow { op_pc: 98 },
        resume_pc: 99,
        live_locals: vec![DeoptLiveLocal {
            interp_slot: 1,
            jit_location: JitLocation::Register(0),
        }],
        stack_depth: 1,
        stack_slots: vec![DeoptLiveLocal {
            interp_slot: 0,
            jit_location: JitLocation::Register(1),
        }],
    };

    let map = describe(
        &site,
        &[
            PayloadDomain::Unsupported,
            PayloadDomain::F64Bits,
            PayloadDomain::SafeI64,
        ],
        &[PayloadDomain::SafeI64],
    );

    assert!(
        map.is_none(),
        "a SideEffectCallError map must not be reused for IntegerOverflow"
    );
}

#[test]
fn safe_int_overflow_map_requires_unique_exact_emitter_site() {
    use crate::deopt::{DeoptLiveLocal, DeoptReason, DeoptSite, JitLocation};

    let site = DeoptSite {
        reason: DeoptReason::IntegerOverflow { op_pc: 98 },
        resume_pc: 99,
        live_locals: vec![DeoptLiveLocal {
            interp_slot: 1,
            jit_location: JitLocation::Register(0),
        }],
        stack_depth: 1,
        stack_slots: vec![DeoptLiveLocal {
            interp_slot: 0,
            jit_location: JitLocation::Register(1),
        }],
    };
    let map = SafeIntOverflowDeoptDomainMap {
        site_id: 4,
        op_pc: 98,
        resume_pc: 99,
        safe_i64_local_slots: vec![1],
        safe_i64_stack_indices: vec![0],
        f64_bits_stack_indices: Vec::new(),
        object_stack_indices: Vec::new(),
    };

    assert_eq!(
        safe_int_overflow_deopt_domain_map_for_site(&[map.clone()], 4, &site),
        Some(&map)
    );
    assert!(safe_int_overflow_deopt_domain_map_for_site(&[], 4, &site).is_none());
    assert!(safe_int_overflow_deopt_domain_map_for_site(&[map.clone(), map], 4, &site).is_none());
}

#[test]
fn safe_int_overflow_map_accepts_exact_stack_only_packet() {
    use crate::deopt::{DeoptLiveLocal, DeoptReason, DeoptSite, JitLocation};

    let site = DeoptSite {
        reason: DeoptReason::IntegerOverflow { op_pc: 113 },
        resume_pc: 124,
        live_locals: Vec::new(),
        stack_depth: 1,
        stack_slots: vec![DeoptLiveLocal {
            interp_slot: 0,
            jit_location: JitLocation::Register(0),
        }],
    };
    let map = SafeIntOverflowDeoptDomainMap {
        site_id: 3,
        op_pc: 113,
        resume_pc: 124,
        safe_i64_local_slots: Vec::new(),
        safe_i64_stack_indices: vec![0],
        f64_bits_stack_indices: Vec::new(),
        object_stack_indices: Vec::new(),
    };

    assert_eq!(
        safe_int_overflow_deopt_domain_map_for_site(&[map.clone()], 3, &site),
        Some(&map)
    );
}

#[test]
fn safe_int_overflow_map_accepts_mixed_accumulator_receiver_index_packet() {
    use crate::deopt::{DeoptLiveLocal, DeoptReason, DeoptSite, JitLocation};

    let site = DeoptSite {
        reason: DeoptReason::IntegerOverflow { op_pc: 79 },
        resume_pc: 80,
        live_locals: vec![DeoptLiveLocal {
            interp_slot: 3,
            jit_location: JitLocation::Register(0),
        }],
        stack_depth: 3,
        stack_slots: vec![
            DeoptLiveLocal {
                interp_slot: 0,
                jit_location: JitLocation::Register(1),
            },
            DeoptLiveLocal {
                interp_slot: 1,
                jit_location: JitLocation::Register(2),
            },
            DeoptLiveLocal {
                interp_slot: 2,
                jit_location: JitLocation::Register(3),
            },
        ],
    };
    let map = SafeIntOverflowDeoptDomainMap {
        site_id: 1,
        op_pc: 79,
        resume_pc: 80,
        safe_i64_local_slots: vec![3],
        safe_i64_stack_indices: vec![2],
        f64_bits_stack_indices: vec![0],
        object_stack_indices: vec![1],
    };

    assert_eq!(
        safe_int_overflow_deopt_domain_map_for_site(&[map.clone()], 1, &site),
        Some(&map)
    );
    let overlapping_map = SafeIntOverflowDeoptDomainMap {
        object_stack_indices: vec![2],
        ..map
    };
    assert!(safe_int_overflow_deopt_domain_map_for_site(&[overlapping_map], 1, &site).is_none());
}

#[test]
fn safe_int_overflow_map_tracks_canonicalized_deopt_resume_pc() {
    use crate::deopt::{DeoptReason, DeoptSite};

    let mut maps = vec![SafeIntOverflowDeoptDomainMap {
        site_id: 0,
        op_pc: 113,
        resume_pc: 114,
        safe_i64_local_slots: Vec::new(),
        safe_i64_stack_indices: vec![0],
        f64_bits_stack_indices: Vec::new(),
        object_stack_indices: Vec::new(),
    }];
    let sites = vec![DeoptSite {
        reason: DeoptReason::IntegerOverflow { op_pc: 113 },
        resume_pc: 124,
        live_locals: Vec::new(),
        stack_depth: 1,
        stack_slots: Vec::new(),
    }];

    super::osr_metadata::canonicalize_safe_int_overflow_deopt_domain_map_resume_pcs(
        &mut maps, &sites,
    );

    assert_eq!(maps[0].resume_pc, 124);
}

#[test]
fn safe_int_overflow_map_refuses_mismatched_or_unregistered_packet_lanes() {
    use crate::deopt::{DeoptLiveLocal, DeoptReason, DeoptSite, JitLocation};

    let site = DeoptSite {
        reason: DeoptReason::IntegerOverflow { op_pc: 98 },
        resume_pc: 99,
        live_locals: vec![DeoptLiveLocal {
            interp_slot: 1,
            jit_location: JitLocation::Register(0),
        }],
        stack_depth: 1,
        stack_slots: vec![DeoptLiveLocal {
            interp_slot: 0,
            jit_location: JitLocation::Register(1),
        }],
    };
    let mismatched_coordinate = SafeIntOverflowDeoptDomainMap {
        site_id: 4,
        op_pc: 97,
        resume_pc: 99,
        safe_i64_local_slots: vec![1],
        safe_i64_stack_indices: vec![0],
        f64_bits_stack_indices: Vec::new(),
        object_stack_indices: Vec::new(),
    };
    let unregistered_lane = SafeIntOverflowDeoptDomainMap {
        site_id: 4,
        op_pc: 98,
        resume_pc: 99,
        safe_i64_local_slots: vec![2],
        safe_i64_stack_indices: vec![0],
        f64_bits_stack_indices: Vec::new(),
        object_stack_indices: Vec::new(),
    };

    assert!(
        safe_int_overflow_deopt_domain_map_for_site(&[mismatched_coordinate], 4, &site).is_none()
    );
    assert!(safe_int_overflow_deopt_domain_map_for_site(&[unregistered_lane], 4, &site).is_none());
}

#[test]
fn safe_int_overflow_map_resolves_only_an_unambiguous_recovered_packet() {
    use crate::deopt::{DeoptLiveLocal, DeoptReason, DeoptRecoveredState, DeoptSite, JitLocation};

    let site = DeoptSite {
        reason: DeoptReason::IntegerOverflow { op_pc: 98 },
        resume_pc: 99,
        live_locals: vec![DeoptLiveLocal {
            interp_slot: 1,
            jit_location: JitLocation::Register(0),
        }],
        stack_depth: 1,
        stack_slots: vec![DeoptLiveLocal {
            interp_slot: 0,
            jit_location: JitLocation::Register(1),
        }],
    };
    let map = SafeIntOverflowDeoptDomainMap {
        site_id: 0,
        op_pc: 98,
        resume_pc: 99,
        safe_i64_local_slots: vec![1],
        safe_i64_stack_indices: vec![0],
        f64_bits_stack_indices: Vec::new(),
        object_stack_indices: Vec::new(),
    };
    let state = DeoptRecoveredState {
        reason: DeoptReason::IntegerOverflow { op_pc: 98 },
        resume_pc: 99,
        local_values: vec![(1, 12)],
        stack_values: vec![(0, 34)],
    };

    assert_eq!(
        safe_int_overflow_deopt_domain_map_for_recovered_state(
            &[map.clone()],
            &[site.clone()],
            &state,
        ),
        Some(&map)
    );
    assert!(safe_int_overflow_deopt_domain_map_for_recovered_state(
        &[map.clone(), map.clone()],
        &[site.clone(), site.clone()],
        &state,
    )
    .is_none());
    let wrong_lane_state = DeoptRecoveredState {
        local_values: vec![(2, 12)],
        ..state
    };
    assert!(safe_int_overflow_deopt_domain_map_for_recovered_state(
        &[map],
        &[site],
        &wrong_lane_state,
    )
    .is_none());
}

#[test]
fn site135_packed_read_map_resolves_only_an_unambiguous_recovered_packet() {
    use crate::deopt::{DeoptLiveLocal, DeoptReason, DeoptRecoveredState, DeoptSite, JitLocation};
    use crate::translator::direct_call_facts::{
        site135_packed_read_deopt_domain_map_for_recovered_state, Site135PackedReadDeoptDomainMap,
    };

    let site135 = DeoptSite {
        reason: DeoptReason::Site135HolePrototypeMiss { read_pc: 80 },
        resume_pc: 80,
        live_locals: Vec::new(),
        stack_depth: 2,
        stack_slots: vec![
            DeoptLiveLocal {
                interp_slot: 0,
                jit_location: JitLocation::Register(0),
            },
            DeoptLiveLocal {
                interp_slot: 1,
                jit_location: JitLocation::Register(1),
            },
        ],
    };
    let colliding_overflow = DeoptSite {
        reason: DeoptReason::IntegerOverflow { op_pc: 79 },
        resume_pc: 80,
        live_locals: vec![DeoptLiveLocal {
            interp_slot: 3,
            jit_location: JitLocation::Register(0),
        }],
        stack_depth: 1,
        stack_slots: vec![DeoptLiveLocal {
            interp_slot: 0,
            jit_location: JitLocation::Register(1),
        }],
    };
    let map = Site135PackedReadDeoptDomainMap {
        site_id: 1,
        read_pc: 80,
        resume_pc: 80,
        safe_i64_prefix_stack_index: None,
        object_stack_index: 0,
        numeric_stack_index: 1,
    };
    let state = DeoptRecoveredState {
        reason: DeoptReason::Site135HolePrototypeMiss { read_pc: 80 },
        resume_pc: 80,
        local_values: Vec::new(),
        stack_values: vec![(0, 7), (1, 11)],
    };

    assert_eq!(
        site135_packed_read_deopt_domain_map_for_recovered_state(
            &[map.clone()],
            &[colliding_overflow, site135.clone()],
            &state,
        ),
        Some(&map)
    );
    assert!(site135_packed_read_deopt_domain_map_for_recovered_state(
        &[map.clone(), map.clone()],
        &[site135.clone(), site135.clone()],
        &state,
    )
    .is_none());
    let wrong_lane_state = DeoptRecoveredState {
        stack_values: vec![(1, 7), (0, 11)],
        ..state
    };
    assert!(site135_packed_read_deopt_domain_map_for_recovered_state(
        &[map],
        &[site135],
        &wrong_lane_state,
    )
    .is_none());
}

#[test]
fn integer_overflow_domain_map_publishes_changed_f64_local_and_safe_i64_init_stack() {
    use crate::deopt::{DeoptLiveLocal, DeoptReason, DeoptSite, JitLocation};

    let parsed = vec![(99, ParsedOp::InitLocal(4)), (102, ParsedOp::Return)];
    let mut domains = vec![LocalDomain::RawF64; 5];
    domains[1] = LocalDomain::NumberF64;
    domains[4] = LocalDomain::SafeI64;
    let sites = vec![DeoptSite {
        reason: DeoptReason::IntegerOverflow { op_pc: 98 },
        resume_pc: 99,
        live_locals: vec![DeoptLiveLocal {
            interp_slot: 1,
            jit_location: JitLocation::Register(0),
        }],
        stack_depth: 1,
        stack_slots: vec![DeoptLiveLocal {
            interp_slot: 0,
            jit_location: JitLocation::Register(1),
        }],
    }];

    let maps = super::object_rmw_contracts::object_field_rmw_deopt_domain_maps(
        &parsed,
        &[],
        &sites,
        5,
        Some(&domains),
    );

    assert!(maps.iter().any(|map| {
        map.resume_pc == 99
            && map.f64_bits_local_slots == [1]
            && map.materialized_local_slots == [1]
            && map.object_stack_indices.is_empty()
            && map.f64_bits_stack_indices.is_empty()
            && map.ready_for_mixed_domain_frame_snapshot
    }));
}

#[test]
fn osr_livein_missing_payload_by_target_reports_slots_not_in_contract() {
    let livein_by_target = vec![
        (24, vec![1, 2, 3, 5]),
        (1375, vec![2, 3, 4, 5]),
        (2822, vec![1, 4]),
    ];

    assert_eq!(
        osr_livein_missing_payload_by_target(&livein_by_target, &[1, 3, 5]),
        vec![(24, vec![2]), (1375, vec![2, 4]), (2822, vec![4])]
    );
}

#[test]
fn osr_missing_payload_named_by_target_reports_descriptor_names() {
    let local = |name: &str, kind, depth| rusty_js_bytecode::compiler::LocalDescriptor {
        name: name.to_string(),
        kind,
        depth,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: false,
    };
    let locals = vec![
        local("text", rusty_js_ast::VariableKind::Var, 0),
        local("pos", rusty_js_ast::VariableKind::Let, 1),
    ];

    assert_eq!(
        osr_missing_payload_named_by_target(&[(24, vec![0, 1, 7])], &locals),
        vec![(
            24,
            vec![
                "0:text:Var:depth0".to_string(),
                "1:pos:Let:depth1".to_string(),
                "7:<unknown-local>".to_string()
            ]
        )]
    );
}

#[test]
fn osr_missing_payload_transport_by_target_classifies_stable_rehydration() {
    let mut object_slots = std::collections::HashSet::new();
    object_slots.insert(10);
    let mut string_slots = std::collections::HashSet::new();
    string_slots.insert(11);
    let mut numeric_slots = std::collections::HashSet::new();
    numeric_slots.insert(12);

    assert_eq!(
        osr_missing_payload_transport_by_target(
            &[(24, vec![10, 11, 12, 13])],
            &object_slots,
            &string_slots,
            &numeric_slots,
        ),
        vec![(
            24,
            vec![
                "10:stable-object-upvalue-rehydrate".to_string(),
                "11:stable-string-upvalue-rehydrate".to_string(),
                "12:stable-numeric-upvalue-rehydrate".to_string(),
                "13:requires-payload".to_string()
            ]
        )]
    );
}

#[test]
fn osr_residual_payload_by_target_removes_stable_rehydratable_slots() {
    let mut object_slots = std::collections::HashSet::new();
    object_slots.insert(10);
    let mut string_slots = std::collections::HashSet::new();
    string_slots.insert(11);
    let mut numeric_slots = std::collections::HashSet::new();
    numeric_slots.insert(12);
    let missing = vec![(24, vec![10, 11, 13]), (1375, vec![10, 12, 14])];

    let residual =
        osr_residual_payload_by_target(&missing, &object_slots, &string_slots, &numeric_slots);
    assert_eq!(residual, vec![(24, vec![13]), (1375, vec![14])]);
    assert_eq!(osr_residual_payload_slots(&residual), vec![13, 14]);
}

#[test]
fn osr_extended_payload_slots_adds_residual_scalars_once() {
    assert_eq!(
        osr_extended_payload_slots(&[39, 203, 204, 205, 206, 207, 208, 217, 232, 235], &[0, 37]),
        vec![0, 37, 39, 203, 204, 205, 206, 207, 208, 217, 232, 235]
    );
    assert_eq!(
        osr_extended_payload_slots(&[0, 39], &[0, 37]),
        vec![0, 37, 39]
    );
}

#[test]
fn osr_snapshot_live_slots_narrows_non_deopt_arithmetic_region() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(1)),
        (3, ParsedOp::PushI32(1)),
        (8, ParsedOp::Add),
        (9, ParsedOp::StoreLocal(2)),
        (12, ParsedOp::ReturnUndef),
    ];

    assert_eq!(osr_snapshot_live_slots_for(&parsed, 5, &[2]), vec![1, 2]);
}

#[test]
fn osr_snapshot_live_slots_includes_storeback_only_slot() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(1)),
        (3, ParsedOp::PushI32(1)),
        (8, ParsedOp::Add),
        (9, ParsedOp::ReturnUndef),
    ];

    assert_eq!(osr_snapshot_live_slots_for(&parsed, 5, &[4]), vec![1, 4]);
}

#[test]
fn osr_snapshot_live_slots_narrows_pure_direct_leaf_region() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(4)),
        (3, ParsedOp::PushI32(4000000)),
        (8, ParsedOp::Lt),
        (9, ParsedOp::JumpIfFalse(56)),
        (14, ParsedOp::LoadLocal(3)),
        (17, ParsedOp::LoadLocal(2)),
        (20, ParsedOp::LoadLocal(4)),
        (23, ParsedOp::PushI32(31)),
        (28, ParsedOp::BitAnd),
        (
            29,
            ParsedOp::CallDirectLeaf {
                callee_slot: 2,
                leaf: DirectCallLeaf::Arg0AddConst(3.0),
            },
        ),
        (31, ParsedOp::Add),
        (32, ParsedOp::StoreLocal(3)),
        (35, ParsedOp::LoadLocal(4)),
        (38, ParsedOp::PushI32(1)),
        (43, ParsedOp::Add),
        (44, ParsedOp::StoreLocal(4)),
        (47, ParsedOp::ReturnUndef),
    ];

    assert_eq!(
        osr_snapshot_live_slots_for(&parsed, 5, &[3, 4]),
        vec![2, 3, 4]
    );
}

#[test]
fn osr_snapshot_live_slots_narrows_const_captured_sink_leaf_region() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(4)),
        (3, ParsedOp::LoadLocal(2)),
        (
            6,
            ParsedOp::CallDirectLeaf {
                callee_slot: 2,
                leaf: DirectCallLeaf::CapturedConstNumberSinkStore {
                    cell_ptr: 1,
                    value: 4.0,
                },
            },
        ),
        (9, ParsedOp::StoreLocal(3)),
        (12, ParsedOp::ReturnUndef),
    ];

    assert_eq!(osr_snapshot_live_slots_for(&parsed, 5, &[3]), vec![2, 3, 4]);
}

#[test]
fn osr_snapshot_live_slots_stays_full_for_impure_direct_leaf_region() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(4)),
        (3, ParsedOp::LoadLocal(2)),
        (6, ParsedOp::LoadLocal(4)),
        (
            9,
            ParsedOp::CallDirectLeaf {
                callee_slot: 2,
                leaf: DirectCallLeaf::CapturedAddArgStore { cell_ptr: 0 },
            },
        ),
        (12, ParsedOp::StoreLocal(3)),
        (15, ParsedOp::ReturnUndef),
    ];

    assert_eq!(
        osr_snapshot_live_slots_for(&parsed, 5, &[3]),
        vec![0, 1, 2, 3, 4]
    );
}

#[test]
fn osr_snapshot_live_slots_stays_full_for_deopt_capable_region() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(1)),
        (3, ParsedOp::LoadLocal(2)),
        (6, ParsedOp::IcMethodResolve(1)),
        (9, ParsedOp::LoadLocal(3)),
        (12, ParsedOp::IcMethodCall(1)),
        (15, ParsedOp::StoreLocal(4)),
        (18, ParsedOp::ReturnUndef),
    ];

    assert_eq!(
        osr_snapshot_live_slots_for(&parsed, 6, &[4]),
        vec![0, 1, 2, 3, 4, 5]
    );
}

#[test]
fn osr_snapshot_policy_only_arguments_probe_drops_untouched_arguments() {
    let _guard = ENV_TEST_LOCK.lock().unwrap();
    std::env::set_var("CRUFT_LEJIT_OSR_POLICY_ONLY_ARGUMENTS_NARROWING_PROBE", "1");
    let parsed = vec![
        (0, ParsedOp::LoadLocal(1)),
        (3, ParsedOp::IcPropertyGet(0)),
        (6, ParsedOp::StoreLocal(3)),
        (9, ParsedOp::ReturnUndef),
    ];
    let locals = (0..5)
        .map(|slot| LocalDescriptor {
            name: if slot == 2 {
                "arguments".to_string()
            } else {
                format!("slot{slot}")
            },
            kind: rusty_js_ast::VariableKind::Let,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        })
        .collect::<Vec<_>>();
    let narrowed = osr_snapshot_live_slots_policy_only_arguments_narrowed(
        &parsed,
        &locals,
        osr_snapshot_live_slots_for(&parsed, locals.len(), &[3]),
    );
    assert_eq!(narrowed, vec![0, 1, 3, 4]);

    let touched_arguments = vec![
        (0, ParsedOp::LoadLocal(2)),
        (3, ParsedOp::IcPropertyGet(0)),
        (6, ParsedOp::StoreLocal(3)),
        (9, ParsedOp::ReturnUndef),
    ];
    let kept = osr_snapshot_live_slots_policy_only_arguments_narrowed(
        &touched_arguments,
        &locals,
        osr_snapshot_live_slots_for(&touched_arguments, locals.len(), &[3]),
    );
    assert_eq!(kept, vec![0, 1, 2, 3, 4]);
    std::env::remove_var("CRUFT_LEJIT_OSR_POLICY_ONLY_ARGUMENTS_NARROWING_PROBE");
}

#[test]
fn scalar_osr_payload_slots_selects_direct_leaf_arity2_shape() {
    let _guard = ENV_TEST_LOCK.lock().unwrap();
    std::env::set_var("CRUFT_LEJIT_SCALAR_OSR", "1");
    let parsed = vec![
        (0, ParsedOp::LoadLocal(4)),
        (3, ParsedOp::PushI32(4000000)),
        (8, ParsedOp::Lt),
        (9, ParsedOp::JumpIfFalse(56)),
        (14, ParsedOp::LoadLocal(3)),
        (17, ParsedOp::LoadLocal(2)),
        (20, ParsedOp::LoadLocal(4)),
        (23, ParsedOp::PushI32(31)),
        (28, ParsedOp::BitAnd),
        (
            29,
            ParsedOp::CallDirectLeaf {
                callee_slot: 2,
                leaf: DirectCallLeaf::Arg0AddConst(3.0),
            },
        ),
        (31, ParsedOp::Add),
        (32, ParsedOp::StoreLocal(3)),
        (35, ParsedOp::LoadLocal(4)),
        (38, ParsedOp::PushI32(1)),
        (43, ParsedOp::Add),
        (44, ParsedOp::StoreLocal(4)),
        (47, ParsedOp::ReturnUndef),
    ];
    let snapshot = osr_snapshot_live_slots_for(&parsed, 5, &[3, 4]);
    let written_slots = [3_u16, 4_u16]
        .into_iter()
        .collect::<std::collections::HashSet<_>>();

    assert_eq!(
        scalar_osr_payload_slots_for(true, false, true, &parsed, &snapshot, &written_slots, 5),
        vec![3, 4]
    );
    std::env::remove_var("CRUFT_LEJIT_SCALAR_OSR");
}

#[test]
fn scalar_osr_payload_slots_refuses_scanner_predicate_materialized_temp_payload() {
    let _guard = ENV_TEST_LOCK.lock().unwrap();
    std::env::set_var("CRUFT_LEJIT_SCALAR_OSR", "1");
    let char_idx = crate::ic_table::lookup_by_key("charCodeAt").expect("charCodeAt IC entry");
    let length_idx = crate::ic_table::lookup_by_key("length").expect("length IC entry");
    let parsed = vec![
        (0, ParsedOp::LoadLocal(10)),
        (3, ParsedOp::LoadLocal(6)),
        (6, ParsedOp::IcPropertyGet(length_idx)),
        (9, ParsedOp::Lt),
        (10, ParsedOp::JumpIfFalse(335)),
        (15, ParsedOp::LoadLocal(6)),
        (18, ParsedOp::Dup),
        (19, ParsedOp::IcMethodResolve(char_idx)),
        (22, ParsedOp::LoadLocal(10)),
        (25, ParsedOp::IcMethodCall(char_idx)),
        (27, ParsedOp::InitLocal(11)),
        (
            30,
            ParsedOp::ScannerAsciiWordPredicate {
                tested_slot: 11,
                materialized_slot: 12,
            },
        ),
        (132, ParsedOp::LoadLocal(12)),
        (135, ParsedOp::JumpIfFalse(176)),
        (140, ParsedOp::LoadLocal(9)),
        (143, ParsedOp::LoadLocal(6)),
        (146, ParsedOp::LoadLocal(10)),
        (
            149,
            ParsedOp::StringAppendPrimitiveAsciiIdentRun {
                left_slot: 9,
                receiver_slot: 6,
                index_slot: 10,
            },
        ),
        (153, ParsedOp::StoreLocal(9)),
        (176, ParsedOp::LoadLocal(9)),
        (179, ParsedOp::IcPropertyGet(length_idx)),
        (182, ParsedOp::JumpIfFalse(295)),
        (212, ParsedOp::LoadLocal(7)),
        (215, ParsedOp::Inc),
        (216, ParsedOp::StoreLocal(7)),
        (252, ParsedOp::LoadLocal(8)),
        (255, ParsedOp::Inc),
        (256, ParsedOp::StoreLocal(8)),
        (295, ParsedOp::LoadLocal(10)),
        (298, ParsedOp::Inc),
        (299, ParsedOp::StoreLocal(10)),
        (330, ParsedOp::Jump(0)),
        (335, ParsedOp::ReturnUndef),
    ];
    let written_slots = [7_u16, 8, 9, 10, 11]
        .into_iter()
        .collect::<std::collections::HashSet<_>>();
    let snapshot = vec![6, 7, 8, 9, 10, 11, 12];

    assert_eq!(scanner_predicate_materialized_slots(&parsed), vec![12]);
    assert!(scalar_osr_payload_slots_for(
        true,
        false,
        true,
        &parsed,
        &snapshot,
        &written_slots,
        13
    )
    .is_empty());
    std::env::remove_var("CRUFT_LEJIT_SCALAR_OSR");
}

#[test]
fn jumpifx_residual_payloads_refuse_scanner_predicate_materialized_branch_block() {
    let length_idx = crate::ic_table::lookup_by_key("length").expect("length IC entry");
    let parsed = vec![
        (0, ParsedOp::LoadLocal(10)),
        (3, ParsedOp::LoadLocal(6)),
        (6, ParsedOp::IcPropertyGet(length_idx)),
        (9, ParsedOp::Lt),
        (10, ParsedOp::JumpIfFalse(335)),
        (27, ParsedOp::InitLocal(11)),
        (
            30,
            ParsedOp::ScannerAsciiWordPredicate {
                tested_slot: 11,
                materialized_slot: 12,
            },
        ),
        (132, ParsedOp::LoadLocal(12)),
        (135, ParsedOp::JumpIfFalse(176)),
        (140, ParsedOp::LoadLocal(9)),
        (143, ParsedOp::LoadLocal(6)),
        (146, ParsedOp::LoadLocal(10)),
        (
            149,
            ParsedOp::StringAppendPrimitiveAsciiIdentRun {
                left_slot: 9,
                receiver_slot: 6,
                index_slot: 10,
            },
        ),
        (153, ParsedOp::StoreLocal(9)),
        (176, ParsedOp::LoadLocal(9)),
        (179, ParsedOp::IcPropertyGet(length_idx)),
        (182, ParsedOp::JumpIfFalse(295)),
        (295, ParsedOp::LoadLocal(10)),
        (298, ParsedOp::Inc),
        (299, ParsedOp::StoreLocal(10)),
        (330, ParsedOp::Jump(0)),
        (335, ParsedOp::ReturnUndef),
    ];

    let payloads = jumpifx_residual_block_payloads(&parsed, None);
    assert!(
        !payloads.contains_key(&140),
        "scanner predicate true arm must not receive generic residual block payloads: {payloads:?}"
    );
    assert!(
        !payloads.contains_key(&176),
        "scanner predicate false arm must not receive generic residual block payloads: {payloads:?}"
    );
}

#[test]
fn scalar_osr_payload_slots_selects_pure_numeric_arity5_shape() {
    let _guard = ENV_TEST_LOCK.lock().unwrap();
    std::env::remove_var("CRUFT_LEJIT_PURE_NUMERIC_SCALAR_OSR");
    let parsed = vec![
        (0, ParsedOp::LoadLocal(4)),
        (3, ParsedOp::LoadLocal(0)),
        (6, ParsedOp::Lt),
        (7, ParsedOp::JumpIfFalse(60)),
        (12, ParsedOp::LoadLocal(3)),
        (15, ParsedOp::LoadLocal(4)),
        (18, ParsedOp::Add),
        (19, ParsedOp::Dup),
        (20, ParsedOp::StoreLocal(3)),
        (23, ParsedOp::Pop),
        (24, ParsedOp::LoadLocal(4)),
        (27, ParsedOp::ResetLocalCellNop),
        (30, ParsedOp::StoreLocal(4)),
        (33, ParsedOp::LoadLocal(4)),
        (36, ParsedOp::ToNumeric),
        (37, ParsedOp::Dup),
        (38, ParsedOp::StoreLocal(5)),
        (41, ParsedOp::Inc),
        (42, ParsedOp::StoreLocal(6)),
        (45, ParsedOp::LoadLocal(6)),
        (48, ParsedOp::StoreLocal(4)),
        (51, ParsedOp::LoadLocal(5)),
        (54, ParsedOp::Pop),
        (55, ParsedOp::Jump(0)),
        (60, ParsedOp::ReturnUndef),
    ];
    let written_slots = [3_u16, 4_u16, 5_u16, 6_u16]
        .into_iter()
        .collect::<std::collections::HashSet<_>>();
    let full_snapshot = (0..7).collect::<Vec<_>>();

    assert_eq!(
        scalar_osr_payload_slots_for(
            true,
            false,
            false,
            &parsed,
            &full_snapshot,
            &written_slots,
            7,
        ),
        vec![0, 3, 4, 5, 6]
    );
    assert_eq!(
        pure_numeric_scalar_osr_storeback_slots_for(&parsed, &written_slots, &[0, 3, 4, 5, 6], 7,),
        vec![3, 4, 5, 6]
    );
}

#[test]
fn scalar_osr_payload_slots_selects_pure_numeric_arity3_shape() {
    let _guard = ENV_TEST_LOCK.lock().unwrap();
    std::env::remove_var("CRUFT_LEJIT_PURE_NUMERIC_SCALAR_OSR");
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::LoadLocal(1)),
        (6, ParsedOp::BitXor),
        (7, ParsedOp::StoreLocal(1)),
        (10, ParsedOp::LoadLocal(2)),
        (13, ParsedOp::PushI32(1)),
        (18, ParsedOp::Add),
        (19, ParsedOp::StoreLocal(2)),
        (22, ParsedOp::Jump(0)),
        (27, ParsedOp::ReturnUndef),
    ];
    let written_slots = [1_u16, 2]
        .into_iter()
        .collect::<std::collections::HashSet<_>>();

    assert_eq!(
        scalar_osr_payload_slots_for(true, false, false, &parsed, &[0, 1, 2], &written_slots, 3,),
        vec![0, 1, 2]
    );
    assert_eq!(
        pure_numeric_scalar_osr_storeback_slots_for(&parsed, &written_slots, &[0, 1, 2], 3),
        vec![1, 2]
    );
}

#[test]
fn scalar_osr_payload_slots_rejects_pure_numeric_helper_boundary() {
    let _guard = ENV_TEST_LOCK.lock().unwrap();
    std::env::remove_var("CRUFT_LEJIT_PURE_NUMERIC_SCALAR_OSR");
    let parsed = vec![
        (0, ParsedOp::LoadLocal(3)),
        (3, ParsedOp::LoadLocal(2)),
        (
            6,
            ParsedOp::CallDirectLeaf {
                callee_slot: 2,
                leaf: DirectCallLeaf::Arg0AddConst(3.0),
            },
        ),
        (8, ParsedOp::StoreLocal(3)),
        (11, ParsedOp::ReturnUndef),
    ];
    let written_slots = [3_u16]
        .into_iter()
        .collect::<std::collections::HashSet<_>>();

    assert!(scalar_osr_payload_slots_for(
        true,
        false,
        false,
        &parsed,
        &[0, 1, 2, 3, 4],
        &written_slots,
        5,
    )
    .is_empty());
}

#[test]
fn scalar_osr_payload_slots_rejects_typed_i64_shape() {
    let _guard = ENV_TEST_LOCK.lock().unwrap();
    std::env::set_var("CRUFT_LEJIT_SCALAR_OSR", "1");
    let parsed = vec![
        (0, ParsedOp::LoadLocal(4)),
        (3, ParsedOp::LoadLocal(2)),
        (
            6,
            ParsedOp::CallDirectLeaf {
                callee_slot: 2,
                leaf: DirectCallLeaf::Arg0AddConst(3.0),
            },
        ),
        (8, ParsedOp::StoreLocal(4)),
        (11, ParsedOp::ReturnUndef),
    ];
    let written_slots = [4_u16]
        .into_iter()
        .collect::<std::collections::HashSet<_>>();

    assert!(
        scalar_osr_payload_slots_for(true, true, true, &parsed, &[2, 4], &written_slots, 5,)
            .is_empty()
    );
    std::env::remove_var("CRUFT_LEJIT_SCALAR_OSR");
}

#[test]
fn scalar_osr_i64_payload_requires_opt_in_and_safe_i64_domains() {
    let _guard = ENV_TEST_LOCK.lock().unwrap();
    std::env::remove_var("CRUFT_LEJIT_SCALAR_OSR_I64");
    let safe_domains = vec![
        LocalDomain::RawF64,
        LocalDomain::SafeI64,
        LocalDomain::SafeI64,
    ];
    assert!(!scalar_osr_i64_payload_enabled(
        &[1, 2],
        Some(&safe_domains)
    ));

    std::env::set_var("CRUFT_LEJIT_SCALAR_OSR_I64", "1");
    assert!(scalar_osr_i64_payload_enabled(&[1, 2], Some(&safe_domains)));

    let mixed_domains = vec![
        LocalDomain::RawF64,
        LocalDomain::SafeI64,
        LocalDomain::NumberF64,
    ];
    assert!(!scalar_osr_i64_payload_enabled(
        &[1, 2],
        Some(&mixed_domains)
    ));
    std::env::remove_var("CRUFT_LEJIT_SCALAR_OSR_I64");
}

#[test]
fn scalar_osr_payload_slots_selects_generated_loop_leaf_shape() {
    let _guard = ENV_TEST_LOCK.lock().unwrap();
    std::env::set_var("CRUFT_LEJIT_SCALAR_OSR", "1");
    let parsed = vec![
        (0, ParsedOp::LoadLocal(2)),
        (3, ParsedOp::PushI32(25000)),
        (8, ParsedOp::Lt),
        (9, ParsedOp::JumpIfFalse(61)),
        (14, ParsedOp::LoadLocal(1)),
        (17, ParsedOp::LoadLocal(0)),
        (20, ParsedOp::LoadLocal(2)),
        (
            23,
            ParsedOp::CallDirectLeaf {
                callee_slot: 0,
                leaf: DirectCallLeaf::Arg0LoopSumMulMod {
                    mul: 17,
                    modulus: 97,
                    step: 1,
                },
            },
        ),
        (25, ParsedOp::Add),
        (26, ParsedOp::StoreLocal(1)),
        (29, ParsedOp::LoadLocal(2)),
        (32, ParsedOp::PushI32(1)),
        (37, ParsedOp::Add),
        (38, ParsedOp::StoreLocal(2)),
        (41, ParsedOp::ReturnUndef),
    ];
    let written_slots = [1_u16, 2_u16]
        .into_iter()
        .collect::<std::collections::HashSet<_>>();

    assert_eq!(
        scalar_osr_payload_slots_for(
            true,
            false,
            true,
            &parsed,
            &[0, 1, 2, 3, 4],
            &written_slots,
            5,
        ),
        vec![1, 2, 3, 4]
    );
    std::env::remove_var("CRUFT_LEJIT_SCALAR_OSR");
}

#[test]
fn plain_jump_single_stack_carry_maps_join_payload() {
    let parsed = vec![
        (
            0,
            ParsedOp::StableObjectUpvaluePreload {
                upvalue_slot: 0,
                local_slot: 2,
            },
        ),
        (3, ParsedOp::LoadLocal(2)),
        (6, ParsedOp::GetPropOnObject(66)),
        (9, ParsedOp::Jump(21)),
        (
            14,
            ParsedOp::StableObjectUpvaluePreload {
                upvalue_slot: 0,
                local_slot: 3,
            },
        ),
        (17, ParsedOp::LoadLocal(3)),
        (20, ParsedOp::GetPropOnObject(67)),
        (21, ParsedOp::InitLocal(4)),
    ];

    let payloads = jumpifx_residual_block_payloads(&parsed, None);
    assert_eq!(
        payloads.get(&21),
        Some(&vec![LocalDomain::RawF64]),
        "plain jump merge should carry the single proved stack value using its inferred domain"
    );
}

#[test]
fn plain_backedge_keeps_fused_increment_status_payload() {
    let parsed = vec![
        (
            52,
            ParsedOp::HostNativeMapStringKeyIncrement {
                receiver_slot: 1,
                key_slot: 7,
            },
        ),
        (95, ParsedOp::Dup),
        (96, ParsedOp::StoreLocal(5)),
        (99, ParsedOp::Inc),
        (100, ParsedOp::StoreLocal(6)),
        (103, ParsedOp::LoadLocal(6)),
        (106, ParsedOp::StoreLocal(3)),
        (109, ParsedOp::LoadLocal(5)),
        (112, ParsedOp::Pop),
        (113, ParsedOp::Jump(0)),
        (118, ParsedOp::ReturnUndef),
    ];

    assert!(
        plain_backedge_discards_fused_increment_status(&parsed, 9, 0),
        "the fused increment status lane is consumed by the synthetic suffix and must be normalized before the backedge"
    );
}

#[test]
fn plain_backedge_keeps_substr_fused_increment_status_payload() {
    let parsed = vec![
        (
            35,
            ParsedOp::HostNativeMapSubstrKeyIncrement {
                receiver_slot: 1,
                source_slot: 7,
                substr_prop_idx: 66,
            },
        ),
        (95, ParsedOp::Dup),
        (96, ParsedOp::StoreLocal(5)),
        (99, ParsedOp::Inc),
        (100, ParsedOp::StoreLocal(6)),
        (103, ParsedOp::LoadLocal(6)),
        (106, ParsedOp::StoreLocal(3)),
        (109, ParsedOp::LoadLocal(5)),
        (112, ParsedOp::Pop),
        (113, ParsedOp::Jump(0)),
        (118, ParsedOp::ReturnUndef),
    ];

    assert!(
        plain_backedge_discards_fused_increment_status(&parsed, 9, 0),
        "the substr fused increment status lane is consumed by the synthetic suffix and must be normalized before the backedge"
    );
}

#[test]
fn nonzero_backedge_fused_increment_status_names_blockparam_commutation() {
    let parsed = vec![
        (
            52,
            ParsedOp::HostNativeMapSubstrKeyIncrement {
                receiver_slot: 1,
                source_slot: 7,
                substr_prop_idx: 66,
            },
        ),
        (141, ParsedOp::Dup),
        (142, ParsedOp::StoreLocal(5)),
        (145, ParsedOp::Inc),
        (146, ParsedOp::StoreLocal(6)),
        (149, ParsedOp::LoadLocal(6)),
        (152, ParsedOp::StoreLocal(3)),
        (155, ParsedOp::LoadLocal(5)),
        (158, ParsedOp::Pop),
        (159, ParsedOp::Jump(52)),
        (164, ParsedOp::Return),
    ];

    assert!(
        nonzero_backedge_fused_increment_status_requires_blockparam_commutation(&parsed, 9, 52),
        "nonzero loop-header backedges need a block-param payload contract, not the pc0 status discard shortcut"
    );
    assert!(
        !plain_backedge_discards_fused_increment_status(&parsed, 9, 52),
        "the old pc0 shortcut must stay refused for nonzero loop headers"
    );
}

#[test]
fn nonzero_backedge_fused_increment_status_refuses_forward_jump() {
    let parsed = vec![
        (
            52,
            ParsedOp::HostNativeMapSubstrKeyIncrement {
                receiver_slot: 1,
                source_slot: 7,
                substr_prop_idx: 66,
            },
        ),
        (141, ParsedOp::Dup),
        (142, ParsedOp::StoreLocal(5)),
        (145, ParsedOp::Inc),
        (146, ParsedOp::StoreLocal(6)),
        (149, ParsedOp::LoadLocal(6)),
        (152, ParsedOp::StoreLocal(3)),
        (155, ParsedOp::LoadLocal(5)),
        (158, ParsedOp::Pop),
        (159, ParsedOp::Jump(164)),
        (164, ParsedOp::Return),
    ];

    assert!(
        !nonzero_backedge_fused_increment_status_requires_blockparam_commutation(&parsed, 9, 164),
        "forward jumps must not enter the backedge block-param mouth"
    );
}

#[test]
fn plain_jump_carries_incoming_payload_plus_arm_value_to_object_literal_join() {
    let parsed = vec![
        (202, ParsedOp::NewObjectLiteral { capacity: 3 }),
        (205, ParsedOp::Dup),
        (206, ParsedOp::StoreLocal(8)),
        (209, ParsedOp::LoadLocal(4)),
        (212, ParsedOp::PushI32(1)),
        (217, ParsedOp::BitAnd),
        (218, ParsedOp::JumpIfFalse(231)),
        (223, ParsedOp::PushStringConst { ptr: 1, len: 14 }),
        (226, ParsedOp::Jump(234)),
        (231, ParsedOp::PushStringConst { ptr: 2, len: 10 }),
        (
            234,
            ParsedOp::InitPropStaticObject {
                prop_idx: 74,
                slot: 0,
                receiver_home_slot: Some(8),
            },
        ),
        (239, ParsedOp::LoadLocal(4)),
        (
            242,
            ParsedOp::InitPropStaticObject {
                prop_idx: 75,
                slot: 1,
                receiver_home_slot: Some(8),
            },
        ),
        (265, ParsedOp::InitLocal(5)),
    ];

    let mut domains = vec![LocalDomain::RawF64; 9];
    domains[4] = LocalDomain::SafeI64;
    domains[8] = LocalDomain::ObjectBits;
    let payloads = jumpifx_residual_block_payloads(&parsed, Some(&domains));
    assert_eq!(payloads.get(&223), Some(&vec![LocalDomain::ObjectBits]));
    assert_eq!(payloads.get(&231), Some(&vec![LocalDomain::ObjectBits]));
    assert_eq!(
        payloads.get(&234),
        Some(&vec![
            LocalDomain::ObjectBits,
            LocalDomain::OwnedStringResult
        ]),
        "object literal property-value join must preserve receiver plus selected string value"
    );
}

#[test]
fn comparison_residual_branch_payload_preserves_boolean_domain() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::PushI32(50)),
        (8, ParsedOp::Lt),
        (9, ParsedOp::Dup),
        (10, ParsedOp::JumpIfFalse(30)),
        (15, ParsedOp::Pop),
        (16, ParsedOp::LoadLocal(1)),
        (19, ParsedOp::PushI32(4)),
        (24, ParsedOp::Le),
        (25, ParsedOp::Jump(30)),
        (30, ParsedOp::JumpIfTrue(0)),
        (35, ParsedOp::ReturnUndef),
    ];
    let plain_payloads = jumpifx_residual_block_payloads(&parsed, None);
    assert_eq!(plain_payloads.get(&15), Some(&vec![LocalDomain::RawF64]));
    assert_eq!(plain_payloads.get(&30), Some(&vec![LocalDomain::RawF64]));
    let domains = [LocalDomain::NumberF64, LocalDomain::NumberF64];
    let payloads = jumpifx_residual_block_payloads(&parsed, Some(&domains));
    assert_eq!(payloads.get(&15), Some(&vec![LocalDomain::BooleanI64]));
    assert_eq!(payloads.get(&30), Some(&vec![LocalDomain::BooleanI64]));
}

#[test]
fn comparison_origin_preserves_explicit_integer_and_helper_float_contracts() {
    for (op, expected) in [
        (ParsedOp::LtI64, Origin::StatusI64),
        (ParsedOp::EqI64, Origin::StatusI64),
        (ParsedOp::StrictEq, Origin::ComparisonResult),
        (
            ParsedOp::StringLocalConstStrictEq {
                slot: 0,
                ptr: 0,
                len: 0,
            },
            Origin::Other,
        ),
    ] {
        let parsed = vec![
            (0, ParsedOp::LoadLocal(0)),
            (3, ParsedOp::LoadLocal(1)),
            (6, op),
        ];
        let stack = simulate_expr_stack(&parsed).expect("comparison stack");
        assert_eq!(stack.len(), 1);
        assert_eq!(stack[0].origin, expected);
    }
}
