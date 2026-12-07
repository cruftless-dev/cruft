use super::*;

#[test]
fn sideeffect_setprop_status_miss_stays_outside_generated_admission() {
    let parsed = vec![
        (170, ParsedOp::LoadLocal(0)),
        (173, ParsedOp::LoadLocal(1)),
        (176, ParsedOp::SetPropOnObject(55)),
        (179, ParsedOp::Pop),
    ];

    assert!(sideeffect_setprop_continuation_candidate_sites(&parsed).is_empty());
}

#[test]
fn local_array_indexed_predicate_read_materialization_proof_names_datacontains_shape() {
    let parsed = vec![
        (29, ParsedOp::LoadLocal(0)),
        (32, ParsedOp::LoadLocal(3)),
        (35, ParsedOp::GetIndexOnObject),
        (37, ParsedOp::StoreLocal(5)),
        (59, ParsedOp::LoadLocal(1)),
        (62, ParsedOp::LoadLocal(5)),
        (65, ParsedOp::Ge),
        (66, ParsedOp::JumpIfFalseKeep(8)),
        (41, ParsedOp::LoadLocal(0)),
        (44, ParsedOp::LoadLocal(3)),
        (47, ParsedOp::PushI32(1)),
        (52, ParsedOp::Add),
        (53, ParsedOp::GetIndexOnObject),
        (55, ParsedOp::StoreLocal(6)),
        (72, ParsedOp::LoadLocal(1)),
        (75, ParsedOp::LoadLocal(6)),
        (78, ParsedOp::Lt),
        (79, ParsedOp::JumpIfFalse(2)),
        (86, ParsedOp::LoadLocal(5)),
        (89, ParsedOp::LoadLocal(1)),
        (92, ParsedOp::Gt),
        (93, ParsedOp::JumpIfFalse(2)),
    ];

    let proofs = local_array_indexed_predicate_read_materialization_proofs(&parsed);

    assert_eq!(proofs.len(), 3);
    assert_eq!(proofs[0].object_local_slot, 0);
    assert_eq!(proofs[0].value_local_slot, 5);
    assert_eq!(proofs[0].compared_local_slot, 1);
    assert_eq!(proofs[0].getindex_op_index, 2);
    assert_eq!(proofs[0].store_op_index, 3);
    assert_eq!(proofs[0].relational_op_index, 6);
    assert_eq!(proofs[0].relational_cmp, "Ge");
    assert!(!proofs[0].value_is_lhs);
    assert_eq!(proofs[0].branch_op_index, Some(7));

    assert_eq!(proofs[1].value_local_slot, 5);
    assert_eq!(proofs[1].relational_cmp, "Gt");
    assert!(proofs[1].value_is_lhs);
    assert_eq!(proofs[1].branch_op_index, Some(21));

    assert_eq!(proofs[2].object_local_slot, 0);
    assert_eq!(proofs[2].value_local_slot, 6);
    assert_eq!(proofs[2].compared_local_slot, 1);
    assert_eq!(proofs[2].getindex_op_index, 12);
    assert_eq!(proofs[2].relational_cmp, "Lt");
    assert!(!proofs[2].value_is_lhs);
    assert_eq!(
        proofs[2].first_missing,
        "local-array-indexed-predicate-read-frame-base-deopt-contract"
    );
    assert_eq!(
        proofs[2].next_pipeline,
        "P-LEJIT-V8-WEBTOOLING-BABEL-DATACONTAINS-PREDICATE-ENTRY-INDEXED-READ-FRAMEBASE-DEOPT-CONSUMER-2026-10-13"
    );

    let contracts =
        local_array_indexed_predicate_read_frame_base_deopt_contracts(&proofs, &[1, 5, 6]);
    assert_eq!(contracts.len(), 3);
    assert_eq!(
        contracts[0].first_missing,
        "local-array-indexed-predicate-read-frame-base-deopt-consumer"
    );
    assert_eq!(
        contracts[0].next_pipeline,
        "P-LEJIT-V8-WEBTOOLING-BABEL-DATACONTAINS-PREDICATE-ENTRY-INDEXED-READ-FRAMEBASE-DEOPT-CONSUMER-2026-10-13"
    );
    assert_eq!(contracts[0].resume_pc, 3);
    assert_eq!(contracts[0].live_local_slots, vec![0, 1, 5]);
    assert_eq!(
        contracts[0]
            .frame_base_deopt_plan
            .memory_payload_local_slots,
        vec![0, 1, 5]
    );
    assert_eq!(
        contracts[0].frame_base_deopt_plan.f64_bitcast_local_slots,
        vec![1, 5]
    );
    assert_eq!(
        contracts[0].frame_base_deopt_plan.helper_name,
        "jit_getindex_obj_on_object_with_deopt_site"
    );
    assert_eq!(contracts[0].helper_arg_count, 4);
    assert_eq!(contracts[0].site_id_arg_index, 2);
    assert_eq!(contracts[0].frame_base_arg_index, 3);
    assert!(contracts[0].deopt_site_publication_missing);
    assert!(contracts[0].executable_emission_withheld);

    assert_eq!(contracts[2].resume_pc, 13);
    assert_eq!(contracts[2].live_local_slots, vec![0, 1, 6]);
    assert_eq!(
        contracts[2].frame_base_deopt_plan.f64_bitcast_local_slots,
        vec![1, 6]
    );

    let publications = local_array_indexed_predicate_read_deopt_site_publications(&contracts);
    assert_eq!(publications.len(), 3);
    assert_eq!(
        publications[0].first_missing,
        "local-array-indexed-predicate-read-deopt-site-lowering-consumer"
    );
    assert_eq!(
        publications[0].next_pipeline,
        "P-LEJIT-V8-WEBTOOLING-BABEL-DATACONTAINS-PREDICATE-ENTRY-INDEXED-READ-DEOPT-SITE-LOWERING-CONSUMER-2026-10-13"
    );
    assert_eq!(publications[0].deopt_site_id, 0);
    assert_eq!(publications[0].resume_pc, 3);
    assert_eq!(publications[0].live_local_slots, vec![0, 1, 5]);
    assert_eq!(
        publications[0].helper_name,
        "jit_getindex_obj_on_object_with_deopt_site"
    );
    assert_eq!(publications[0].site_id_arg_index, 2);
    assert_eq!(publications[0].frame_base_arg_index, 3);
    assert!(matches!(
        publications[0].deopt_site.reason,
        crate::deopt::DeoptReason::RuntimeHelperBailout { helper_id }
            if helper_id == crate::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT
    ));
    assert_eq!(publications[0].deopt_site.resume_pc, 3);
    assert_eq!(
        publications[0].deopt_site.live_locals,
        vec![
            crate::deopt::DeoptLiveLocal {
                interp_slot: 0,
                jit_location: crate::deopt::JitLocation::StackSlot(0),
            },
            crate::deopt::DeoptLiveLocal {
                interp_slot: 1,
                jit_location: crate::deopt::JitLocation::StackSlot(8),
            },
            crate::deopt::DeoptLiveLocal {
                interp_slot: 5,
                jit_location: crate::deopt::JitLocation::StackSlot(16),
            },
        ]
    );
    assert_eq!(publications[0].deopt_site.stack_depth, 0);
    assert!(publications[0].deopt_site.stack_slots.is_empty());
    assert!(publications[0].lowering_consumer_missing);
    assert!(publications[0].executable_emission_withheld);

    assert_eq!(publications[2].deopt_site_id, 2);
    assert_eq!(publications[2].deopt_site.resume_pc, 13);
    assert_eq!(
        publications[2].deopt_site.live_locals,
        vec![
            crate::deopt::DeoptLiveLocal {
                interp_slot: 0,
                jit_location: crate::deopt::JitLocation::StackSlot(0),
            },
            crate::deopt::DeoptLiveLocal {
                interp_slot: 1,
                jit_location: crate::deopt::JitLocation::StackSlot(8),
            },
            crate::deopt::DeoptLiveLocal {
                interp_slot: 6,
                jit_location: crate::deopt::JitLocation::StackSlot(16),
            },
        ]
    );

    let emission_contracts =
        local_array_indexed_predicate_read_active_helper_emission_contracts(&publications);
    assert_eq!(emission_contracts.len(), 3);
    assert_eq!(
        emission_contracts[0].first_missing,
        "local-array-indexed-predicate-read-active-helper-emission"
    );
    assert_eq!(
        emission_contracts[0].next_pipeline,
        "P-LEJIT-V8-WEBTOOLING-BABEL-DATACONTAINS-PREDICATE-ENTRY-INDEXED-READ-ACTIVE-HELPER-EMISSION-2026-10-13"
    );
    assert_eq!(emission_contracts[0].deopt_site_id, 0);
    assert_eq!(emission_contracts[0].resume_pc, 3);
    assert_eq!(emission_contracts[0].live_local_slots, vec![0, 1, 5]);
    assert_eq!(
        emission_contracts[0].helper_name,
        "jit_getindex_obj_on_object_with_deopt_site"
    );
    assert_eq!(emission_contracts[0].helper_arg_count, 4);
    assert_eq!(emission_contracts[0].site_id_arg_index, 2);
    assert_eq!(emission_contracts[0].frame_base_arg_index, 3);
    assert_eq!(
        emission_contracts[0].existing_helper_result_domain,
        "object-payload-or-deopt-sentinel"
    );
    assert_eq!(emission_contracts[0].required_result_domain, "number-f64");
    assert_eq!(
        emission_contracts[0].frame_base_payload_emitter_name,
        "emit_local_array_indexed_helper_frame_base_payload"
    );
    assert!(emission_contracts[0].existing_payload_emitter_ready);
    assert!(emission_contracts[0].deopt_site_published);
    assert!(emission_contracts[0].executable_emission_withheld);

    assert_eq!(emission_contracts[2].deopt_site_id, 2);
    assert_eq!(emission_contracts[2].resume_pc, 13);
    assert_eq!(emission_contracts[2].live_local_slots, vec![0, 1, 6]);

    let numeric_helper_gaps =
        local_array_indexed_predicate_read_numeric_helper_abi_gap_contracts(&emission_contracts);
    assert_eq!(numeric_helper_gaps.len(), 3);
    assert_eq!(
        numeric_helper_gaps[0].first_missing,
        "local-array-indexed-predicate-read-actual-deopt-site-id-publication"
    );
    assert_eq!(
        numeric_helper_gaps[0].next_pipeline,
        "P-LEJIT-V8-WEBTOOLING-BABEL-DATACONTAINS-PREDICATE-ENTRY-ACTUAL-DEOPT-SITE-ID-PUBLICATION-2026-10-13"
    );
    assert_eq!(
        numeric_helper_gaps[0].existing_helper_name,
        "jit_getindex_obj_on_object_with_deopt_site"
    );
    assert_eq!(
        numeric_helper_gaps[0].existing_helper_result_domain,
        "object-payload-or-deopt-sentinel"
    );
    assert_eq!(numeric_helper_gaps[0].required_result_domain, "number-f64");
    assert_eq!(
        numeric_helper_gaps[0].required_helper_name,
        "jit_getindex_number_f64_on_object_with_deopt_site"
    );
    assert_eq!(numeric_helper_gaps[0].required_helper_arg_count, 4);
    assert_eq!(numeric_helper_gaps[0].site_id_arg_index, 2);
    assert_eq!(numeric_helper_gaps[0].frame_base_arg_index, 3);
    assert!(numeric_helper_gaps[0].object_payload_helper_unsound_for_numeric_predicate);
    assert!(numeric_helper_gaps[0].numeric_helper_abi_ready);
    assert!(numeric_helper_gaps[0].active_emission_blocked_on_actual_deopt_site_ids);
    assert!(numeric_helper_gaps[0].executable_emission_withheld);

    assert_eq!(numeric_helper_gaps[2].getindex_op_index, 12);
    assert_eq!(numeric_helper_gaps[2].resume_pc, 13);

    let mut deopt_sites = vec![crate::deopt::DeoptSite {
        reason: crate::deopt::DeoptReason::IntegerOverflow { op_pc: 999 },
        resume_pc: 999,
        live_locals: Vec::new(),
        stack_depth: 0,
        stack_slots: Vec::new(),
    }];
    let actual_deopt_site_ids =
        publish_local_array_indexed_predicate_read_deopt_sites(&mut deopt_sites, &publications);
    assert_eq!(actual_deopt_site_ids, vec![1, 2, 3]);
    assert_eq!(deopt_sites.len(), 4);
    assert_eq!(
        deopt_sites[1].resume_pc,
        publications[0].deopt_site.resume_pc
    );
    assert_eq!(
        deopt_sites[1].live_locals,
        publications[0].deopt_site.live_locals
    );
    assert_eq!(
        deopt_sites[3].resume_pc,
        publications[2].deopt_site.resume_pc
    );
    assert_eq!(
        deopt_sites[3].live_locals,
        publications[2].deopt_site.live_locals
    );

    let actual_publications = local_array_indexed_predicate_read_actual_deopt_site_publications(
        &publications,
        &actual_deopt_site_ids,
    );
    assert_eq!(actual_publications.len(), 3);
    assert_eq!(
        actual_publications[0].first_missing,
        "local-array-indexed-predicate-read-active-numeric-helper-emission"
    );
    assert_eq!(
        actual_publications[0].next_pipeline,
        "P-LEJIT-V8-WEBTOOLING-BABEL-DATACONTAINS-PREDICATE-ENTRY-ACTIVE-NUMERIC-HELPER-EMISSION-2026-10-13"
    );
    assert_eq!(actual_publications[0].row_deopt_site_id, 0);
    assert_eq!(actual_publications[0].actual_deopt_site_id, 1);
    assert_eq!(
        actual_publications[0].helper_name,
        "jit_getindex_number_f64_on_object_with_deopt_site"
    );
    assert_eq!(actual_publications[0].helper_result_domain, "number-f64");
    assert_eq!(actual_publications[0].site_id_arg_index, 2);
    assert_eq!(actual_publications[0].frame_base_arg_index, 3);
    assert!(actual_publications[0].actual_deopt_site_published);
    assert!(actual_publications[0].active_emission_withheld);
    assert_eq!(actual_publications[2].row_deopt_site_id, 2);
    assert_eq!(actual_publications[2].actual_deopt_site_id, 3);
}

#[test]
fn direct_object_field_rmw_pre_write_runtime_resume_consumer_names_side_effect_blocker() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
        (28, ParsedOp::LoadLocal(1)),
        (31, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let contract =
        direct_object_field_rmw_pre_write_runtime_resume_consumer_contract(&parsed, &segments, 16)
            .expect("side-effecting pre-write deopt requires runtime resume consumption");

    assert_eq!(
        contract.first_missing,
        "direct-object-field-rmw-pre-write-runtime-resume-consumer"
    );
    assert_eq!(
        contract.current_standard_entry_deopt_behavior,
        "whole-call-fallback-after-deopt"
    );
    assert!(contract.side_effecting_prefix_commits_before_deopt);
    assert!(contract.whole_call_fallback_duplicates_prefix_writes);
    assert!(contract.requires_runtime_resume_from_deopt_state);
    assert!(contract.requires_mixed_domain_deopt_value_recovery);

    let summary = direct_object_field_rmw_pre_write_runtime_resume_consumer_contract_summary(
        &parsed, &segments, 16,
    );
    assert!(
        summary.contains("current_standard_entry_deopt_behavior=whole-call-fallback-after-deopt"),
        "{summary}"
    );
}

#[test]
fn heterogeneous_rmw_recovery_plan_requires_distinct_replay_no_replay_and_overflow_rows() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::SetPropOnObject(7)),
        (6, ParsedOp::Pop),
        (7, ParsedOp::InitLocal(4)),
    ];
    let helper = crate::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT;
    let prewrite = crate::deopt::DeoptSite {
        reason: crate::deopt::DeoptReason::RuntimeHelperBailout { helper_id: helper },
        resume_pc: 3,
        live_locals: vec![crate::deopt::DeoptLiveLocal {
            interp_slot: 0,
            jit_location: crate::deopt::JitLocation::Register(0),
        }],
        stack_depth: 2,
        stack_slots: vec![
            crate::deopt::DeoptLiveLocal {
                interp_slot: 0,
                jit_location: crate::deopt::JitLocation::Register(1),
            },
            crate::deopt::DeoptLiveLocal {
                interp_slot: 1,
                jit_location: crate::deopt::JitLocation::Register(2),
            },
        ],
    };
    let postwrite = crate::deopt::DeoptSite {
        reason: crate::deopt::DeoptReason::RuntimeHelperBailout { helper_id: helper },
        resume_pc: 6,
        live_locals: prewrite.live_locals.clone(),
        stack_depth: 0,
        stack_slots: Vec::new(),
    };
    let overflow = crate::deopt::DeoptSite {
        reason: crate::deopt::DeoptReason::IntegerOverflow { op_pc: 6 },
        resume_pc: 7,
        live_locals: Vec::new(),
        stack_depth: 1,
        stack_slots: vec![crate::deopt::DeoptLiveLocal {
            interp_slot: 4,
            jit_location: crate::deopt::JitLocation::Register(0),
        }],
    };
    let map = |resume_pc, object_stack_indices, f64_bits_stack_indices| {
        crate::translator::ObjectFieldRmwDeoptDomainMap {
            resume_pc,
            object_local_slots: vec![0],
            numeric_local_slots: Vec::new(),
            f64_bits_local_slots: Vec::new(),
            owned_string_local_slots: Vec::new(),
            materialized_local_slots: vec![0],
            object_stack_indices,
            f64_bits_stack_indices,
            owned_string_stack_indices: Vec::new(),
            ready_for_mixed_domain_frame_snapshot: true,
        }
    };
    let plan = heterogeneous_rmw_recovery_plan(
        &parsed,
        &[prewrite.clone(), postwrite.clone(), overflow.clone()],
        &[
            map(3, vec![0], vec![1]),
            map(6, Vec::new(), Vec::new()),
            map(7, Vec::new(), vec![0]),
        ],
    )
    .expect("complete mixed exit table must preserve every distinct recovery action");

    assert_eq!(plan.prewrite_replay_count, 1);
    assert_eq!(plan.postwrite_no_replay_count, 1);
    assert_eq!(plan.overflow_f64_materialization_count, 1);
    assert_eq!(
        plan.rows.iter().map(|row| &row.action).collect::<Vec<_>>(),
        vec![
            &HeterogeneousRmwRecoveryAction::ReplayPrewriteSetProp,
            &HeterogeneousRmwRecoveryAction::ResumePostwritePopWithoutReplay,
            &HeterogeneousRmwRecoveryAction::MaterializeOverflowF64StackForInitLocal,
        ]
    );
    assert!(!plan.ready_for_execution);

    assert!(heterogeneous_rmw_recovery_plan(
        &parsed,
        &[prewrite, postwrite, overflow],
        &[
            map(3, vec![0], vec![1]),
            map(6, Vec::new(), Vec::new()),
            map(7, vec![0], Vec::new()),
        ],
    )
    .is_none());
}

#[test]
fn paired_object_field_rmw_recovery_plan_requires_complete_bijective_helper_pairs() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::SetPropOnObject(7)),
        (6, ParsedOp::Pop),
        (7, ParsedOp::LoadLocal(1)),
        (10, ParsedOp::SetPropOnObject(8)),
        (13, ParsedOp::Pop),
    ];
    let helper = crate::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT;
    let site = |resume_pc, stack_depth, stack_slots| crate::deopt::DeoptSite {
        reason: crate::deopt::DeoptReason::RuntimeHelperBailout { helper_id: helper },
        resume_pc,
        live_locals: vec![crate::deopt::DeoptLiveLocal {
            interp_slot: 0,
            jit_location: crate::deopt::JitLocation::Register(0),
        }],
        stack_depth,
        stack_slots,
    };
    let stack_slots = || {
        vec![
            crate::deopt::DeoptLiveLocal {
                interp_slot: 0,
                jit_location: crate::deopt::JitLocation::Register(1),
            },
            crate::deopt::DeoptLiveLocal {
                interp_slot: 1,
                jit_location: crate::deopt::JitLocation::Register(2),
            },
        ]
    };
    let map = |resume_pc, object_stack_indices, f64_bits_stack_indices| {
        crate::translator::ObjectFieldRmwDeoptDomainMap {
            resume_pc,
            object_local_slots: Vec::new(),
            numeric_local_slots: vec![0],
            f64_bits_local_slots: vec![0],
            owned_string_local_slots: Vec::new(),
            materialized_local_slots: vec![0],
            object_stack_indices,
            f64_bits_stack_indices,
            owned_string_stack_indices: Vec::new(),
            ready_for_mixed_domain_frame_snapshot: true,
        }
    };
    let sites = vec![
        site(3, 2, stack_slots()),
        site(6, 0, Vec::new()),
        site(10, 2, stack_slots()),
        site(13, 0, Vec::new()),
    ];
    let plan = paired_object_field_rmw_recovery_plan(
        &parsed,
        &sites,
        &[
            map(3, vec![0], vec![1]),
            map(6, Vec::new(), Vec::new()),
            map(10, vec![0], vec![1]),
            map(13, Vec::new(), Vec::new()),
        ],
    )
    .expect("complete paired helper transaction must publish a passive recovery plan");
    assert_eq!(plan.prewrite_replay_count, 2);
    assert_eq!(plan.postwrite_no_replay_count, 2);
    assert_eq!(
        plan.pairs,
        vec![
            PairedObjectFieldRmwRecoveryPair {
                prewrite_resume_pc: 3,
                postwrite_resume_pc: 6,
            },
            PairedObjectFieldRmwRecoveryPair {
                prewrite_resume_pc: 10,
                postwrite_resume_pc: 13,
            },
        ]
    );
    assert!(!plan.ready_for_execution);
    assert_eq!(
        plan.rows.iter().map(|row| &row.action).collect::<Vec<_>>(),
        vec![
            &PairedObjectFieldRmwRecoveryAction::ReplayPrewriteSetProp,
            &PairedObjectFieldRmwRecoveryAction::ResumePostwritePopWithoutReplay,
            &PairedObjectFieldRmwRecoveryAction::ReplayPrewriteSetProp,
            &PairedObjectFieldRmwRecoveryAction::ResumePostwritePopWithoutReplay,
        ]
    );

    assert!(paired_object_field_rmw_recovery_plan(
        &parsed,
        &sites[..3],
        &[
            map(3, vec![0], vec![1]),
            map(6, Vec::new(), Vec::new()),
            map(10, vec![0], vec![1]),
        ],
    )
    .is_none());
}

#[test]
fn object_field_rmw_callsite_receiver_role_requires_mutated_object_arg() {
    let _guard = ENV_TEST_LOCK.lock().unwrap();
    let publication_probe = "CRUFT_LEJIT_OBJECT_FIELD_RMW_VALUE_CELL_PUBLICATION";
    let prior_publication_probe = std::env::var_os(publication_probe);
    std::env::remove_var(publication_probe);
    let site = CallDirectPopSideEffectSite {
        pc: 812,
        arity: 2,
        callee_slot: 17,
        callee_origin: Origin::Local(17),
        arg_origins: vec![Origin::Local(4), Origin::Local(5)],
        arg_local_slots: vec![Some(4), Some(5)],
    };
    let mut domains = vec![LocalDomain::RawF64; 18];
    domains[4] = LocalDomain::ObjectBits;
    domains[5] = LocalDomain::NumberF64;

    assert_eq!(
        object_field_rmw_callsite_receiver_role(&site, Some(&domains), 0b01, 0b01),
        ObjectFieldRmwCallsiteReceiverRole::Ready {
            arg_index: 0,
            local_slot: 4,
        }
    );
    assert_eq!(
        object_field_rmw_callsite_receiver_role(&site, Some(&domains), 0b10, 0b10),
        ObjectFieldRmwCallsiteReceiverRole::MissingObjectDomain
    );
    assert_eq!(
        object_field_rmw_callsite_receiver_role(&site, Some(&domains), 0b01, 0),
        ObjectFieldRmwCallsiteReceiverRole::MissingMutatedObjectParam
    );
    let mut transported_descriptor =
        test_effect_descriptor(CalleeBytecodeEffectKind::ObjectFieldNumericRmw);
    transported_descriptor.object_field_rmw_field_count = 2;
    transported_descriptor.object_field_rmw_field_prop_idxs = [11, 12, 0, 0, 0, 0, 0, 0];
    transported_descriptor.first_call2_pc = Some(44);
    transported_descriptor.first_getindex_pc = Some(88);
    transported_descriptor.first_setindex_pc = Some(132);
    transported_descriptor.arithmetic_ops = 7;
    transported_descriptor.numeric_arithmetic_ops = 6;
    transported_descriptor.math_sqrt_reads = 1;
    transported_descriptor.math_sqrt_call_ops = 1;
    transported_descriptor.first_math_sqrt_operand_local = Some(14);
    transported_descriptor.first_math_sqrt_result_local = Some(15);
    transported_descriptor.numeric_read_value_count = 4;
    transported_descriptor.numeric_write_plan_count = 2;
    transported_descriptor.setindex_receiver_param = Some(0);
    transported_descriptor.setindex_index_local = Some(10);
    transported_descriptor.setindex_value_local = Some(13);
    transported_descriptor.first_call2_arg0_local = Some(8);
    transported_descriptor.first_call2_arg1_local = Some(9);
    transported_descriptor.first_getindex_receiver_param = Some(0);
    transported_descriptor.first_getindex_index_local = Some(10);
    transported_descriptor.length_getprop_ops = 2;
    transported_descriptor.first_length_receiver_param = Some(0);
    transported_descriptor.forward_conditional_jump_ops = 2;
    transported_descriptor.backward_jump_ops = 2;
    transported_descriptor.first_forward_conditional_jump_pc = Some(120);
    transported_descriptor.first_backward_jump_pc = Some(188);
    transported_descriptor.outer_index_local = Some(11);
    transported_descriptor.inner_index_local = Some(12);
    transported_descriptor.accumulator_local = Some(13);
    transported_descriptor.outer_backedge_pc = Some(144);
    transported_descriptor.inner_backedge_pc = Some(188);
    assert!(object_field_rmw_descriptor_field_set_ready(Some(
        transported_descriptor
    )));
    assert_eq!(
        object_field_rmw_callsite_first_missing(
            object_field_rmw_callsite_receiver_role(&site, Some(&domains), 0b01, 0b01),
            Some(transported_descriptor)
        ),
        "object-field-rmw-live-shape-value-facts"
    );
    assert!(
        !call_direct_pop_side_effect_void_contract_ready(
            &site,
            Some(&domains),
            0b01,
            0b01,
            Some(transported_descriptor),
            &std::collections::HashSet::new()
        ),
        "ObjectFieldNumericRmw stays refused until an explicit publication probe is armed"
    );
    std::env::set_var(publication_probe, "1");
    assert!(call_direct_pop_side_effect_void_contract_ready(
        &site,
        Some(&domains),
        0b01,
        0b01,
        Some(transported_descriptor),
        &std::collections::HashSet::new(),
    ));
    match prior_publication_probe {
        Some(value) => std::env::set_var(publication_probe, value),
        None => std::env::remove_var(publication_probe),
    }
    let facts = object_field_rmw_descriptor_facts(
        &[
            (800, ParsedOp::LoadLocal(17)),
            (803, ParsedOp::LoadLocal(4)),
            (806, ParsedOp::LoadLocal(5)),
            (
                812,
                ParsedOp::CallDirect {
                    arity: 2,
                    callee_slot: 17,
                },
            ),
            (814, ParsedOp::Pop),
        ],
        Some(&domains),
        &[StableCalleePreloadSpec {
            callee_slot: 17,
            callee_payload: 42,
            object_return_nonnull_guard_factory: false,
            object_arg_param_mask: 0b01,
            object_mutation_arg_param_mask: 0b01,
            bytecode_effect_descriptor: Some(transported_descriptor),
            pure_primitive_boolean_predicate_effect: false,
            string_return_arity: None,
            numeric_return_arity: None,
        }],
    );
    assert_eq!(
        facts,
        vec![ObjectFieldRmwDescriptorFact {
            callee_slot: 17,
            object_mutation_local_slot: 4,
            object_arg_param_mask: 0b01,
            object_mutation_arg_param_mask: 0b01,
            field_count: 2,
            field_prop_idxs: [11, 12, 0, 0, 0, 0, 0, 0],
            first_call2_pc: Some(44),
            first_getindex_pc: Some(88),
            first_setindex_pc: Some(132),
            arithmetic_ops: 7,
            numeric_arithmetic_ops: 6,
            math_sqrt_reads: 1,
            math_sqrt_call_ops: 1,
            first_math_sqrt_operand_local: Some(14),
            first_math_sqrt_result_local: Some(15),
            numeric_read_value_count: 4,
            numeric_write_plan_count: 2,
            setindex_receiver_param: Some(0),
            setindex_index_local: Some(10),
            setindex_value_local: Some(13),
            first_call2_arg0_local: Some(8),
            first_call2_arg1_local: Some(9),
            first_getindex_receiver_param: Some(0),
            first_getindex_index_local: Some(10),
            length_getprop_ops: 2,
            first_length_receiver_param: Some(0),
            forward_conditional_jump_ops: 2,
            backward_jump_ops: 2,
            first_forward_conditional_jump_pc: Some(120),
            first_backward_jump_pc: Some(188),
            outer_index_local: Some(11),
            inner_index_local: Some(12),
            accumulator_local: Some(13),
            outer_backedge_pc: Some(144),
            inner_backedge_pc: Some(188),
        }]
    );
}

#[test]
fn direct_object_field_rmw_segments_split_at_method_boundary() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(0)),
        (13, ParsedOp::GetPropOnObject(11)),
        (16, ParsedOp::LoadLocal(0)),
        (19, ParsedOp::GetPropOnObject(12)),
        (22, ParsedOp::Add),
        (23, ParsedOp::LoadLocal(0)),
        (26, ParsedOp::SetPropOnObject(13)),
        (29, ParsedOp::JumpIfTrue(13)),
        (32, ParsedOp::LoadLocal(1)),
        (35, ParsedOp::CallObjectMethod0ObjRet { prop_idx: 4 }),
        (38, ParsedOp::LoadLocal(0)),
        (41, ParsedOp::GetPropOnObject(21)),
        (44, ParsedOp::LoadLocal(0)),
        (47, ParsedOp::SetPropOnObject(22)),
        (50, ParsedOp::JumpIfFalse(38)),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    assert_eq!(segments.len(), 2);
    assert_eq!(
        segments[0],
        DirectObjectFieldRmwSegment {
            first_site: 1,
            last_site: 6,
            first_pc: 13,
            last_pc: 26,
            get_count: 2,
            set_count: 1,
            read_props: vec![11, 12],
            write_props: vec![13],
            write_receiver_slots: Vec::new(),
            entry_this_write_receiver_count: 0,
            write_value_local_slots: vec![0],
            write_value_expression_count: 0,
            this_property_write_value_count: 0,
            write_origin_unknown_count: 1,
            has_method_boundary: true,
            has_backward_jump: true,
        }
    );
    assert_eq!(
        segments[1],
        DirectObjectFieldRmwSegment {
            first_site: 11,
            last_site: 13,
            first_pc: 41,
            last_pc: 47,
            get_count: 1,
            set_count: 1,
            read_props: vec![21],
            write_props: vec![22],
            write_receiver_slots: Vec::new(),
            entry_this_write_receiver_count: 0,
            write_value_local_slots: Vec::new(),
            write_value_expression_count: 0,
            this_property_write_value_count: 0,
            write_origin_unknown_count: 1,
            has_method_boundary: false,
            has_backward_jump: true,
        }
    );
    let summary = direct_object_field_rmw_segments_summary(&parsed);
    assert!(summary.contains("read_props=[11, 12]"), "{summary}");
    assert!(summary.contains("write_props=[22]"), "{summary}");
}

#[test]
fn direct_object_field_rmw_segments_recover_write_coordinates_after_backedge() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(4)),
        (13, ParsedOp::PushI32(3200)),
        (18, ParsedOp::Lt),
        (19, ParsedOp::JumpIfFalse(80)),
        (24, ParsedOp::LoadLocal(0)),
        (27, ParsedOp::Dup),
        (28, ParsedOp::IcMethodResolve(5)),
        (31, ParsedOp::LoadLocal(5)),
        (34, ParsedOp::IcMethodCall(5)),
        (36, ParsedOp::Pop),
        (37, ParsedOp::Jump(10)),
        (80, ParsedOp::LoadLocal(0)),
        (83, ParsedOp::PushI32(0)),
        (88, ParsedOp::SetPropOnObject(0)),
        (91, ParsedOp::Pop),
        (92, ParsedOp::LoadLocal(1)),
        (95, ParsedOp::PushI32(0)),
        (100, ParsedOp::SetPropOnObject(0)),
        (103, ParsedOp::Pop),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    assert_eq!(segments.len(), 1);
    assert_eq!(segments[0].set_count, 2);
    assert_eq!(segments[0].write_receiver_slots, vec![0, 1]);
    assert_eq!(segments[0].write_value_expression_count, 2);
    assert_eq!(segments[0].write_origin_unknown_count, 0);

    let summary = direct_object_field_rmw_segment_resume_contract_summary(&segments);
    assert!(
        summary.contains(
            "first_missing=direct-object-field-rmw-expression-value-local-materialization"
        ),
        "{summary}"
    );
    assert!(summary.contains("unknown_count=0"), "{summary}");

    let plan = direct_object_field_rmw_expression_value_materialization_plan(&parsed, &segments)
        .expect("backedge reset writes should publish expression payload lanes");
    assert_eq!(plan.expression_write_site_count, 2);
    assert_eq!(
        plan.write_site_to_receiver_prop,
        vec![(13, 0, 0), (17, 1, 0)]
    );
    assert_eq!(plan.expression_payload_slots.len(), 2);
    assert_eq!(plan.expression_payload_slots[0].stack_slot_offset, 0);
    assert_eq!(plan.expression_payload_slots[1].stack_slot_offset, 8);

    let plan_summary =
        direct_object_field_rmw_expression_value_materialization_plan_summary(&parsed, &segments);
    assert!(
        plan_summary
            .contains("first_missing=direct-object-field-rmw-expression-value-lowering-consumer"),
        "{plan_summary}"
    );
    assert!(
        plan_summary.contains("write_site_to_receiver_prop=[(13, 0, 0), (17, 1, 0)]"),
        "{plan_summary}"
    );
    assert!(
        direct_object_field_rmw_mixed_domain_admission_allowed(&parsed, &segments, 13),
        "expression-valued reset writes should admit only after framebase lowering publication"
    );
}

#[test]
fn direct_object_field_rmw_mixed_domain_admission_refuses_iterator_flow() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(0)),
        (13, ParsedOp::GetPropOnObject(11)),
        (16, ParsedOp::LoadLocal(1)),
        (19, ParsedOp::Add),
        (20, ParsedOp::StoreLocal(2)),
        (23, ParsedOp::LoadLocal(0)),
        (26, ParsedOp::LoadLocal(2)),
        (29, ParsedOp::SetPropOnObject(11)),
        (32, ParsedOp::Pop),
        (35, ParsedOp::LoadLocal(0)),
        (38, ParsedOp::GetPropOnObject(12)),
        (41, ParsedOp::LoadLocal(1)),
        (44, ParsedOp::Add),
        (45, ParsedOp::StoreLocal(3)),
        (48, ParsedOp::LoadLocal(0)),
        (51, ParsedOp::LoadLocal(3)),
        (54, ParsedOp::SetPropOnObject(12)),
        (57, ParsedOp::Pop),
        (60, ParsedOp::JumpIfTrue(13)),
    ];
    let segments = direct_object_field_rmw_segments(&parsed);
    assert!(
        direct_object_field_rmw_mixed_domain_admission_allowed(&parsed, &segments, 4),
        "pure multi-write object-field RMW should remain admissible"
    );

    let with_method = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
        (28, ParsedOp::CallObjectMethod0ObjRet { prop_idx: 4 }),
        (31, ParsedOp::LoadLocal(29)),
        (34, ParsedOp::LoadLocal(31)),
        (37, ParsedOp::SetPropOnObject(66)),
        (40, ParsedOp::LoadLocal(29)),
        (43, ParsedOp::LoadLocal(33)),
        (46, ParsedOp::SetPropOnObject(67)),
        (49, ParsedOp::Return),
    ];
    let method_segments = direct_object_field_rmw_segments(&with_method);
    assert!(
        !direct_object_field_rmw_mixed_domain_admission_allowed(&with_method, &method_segments, 40),
        "object-return method flow still needs iterator suffix writeback correctness proof"
    );

    let mut with_fastnext = with_method.clone();
    with_fastnext.insert(
        7,
        (
            30,
            ParsedOp::ForOfFastNext {
                iter_slot: 27,
                bind_slot: 29,
                done_target: 120,
                next_iter_target: 31,
            },
        ),
    );
    let fastnext_segments = direct_object_field_rmw_segments(&with_fastnext);
    assert!(
        !direct_object_field_rmw_mixed_domain_admission_allowed(
            &with_fastnext,
            &fastnext_segments,
            40
        ),
        "fast iterator flow without proved suffix pop/backedge shape remains refused"
    );

    let proved_fastnext = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
        (28, ParsedOp::CallObjectMethod0ObjRet { prop_idx: 4 }),
        (
            30,
            ParsedOp::ForOfFastNext {
                iter_slot: 27,
                bind_slot: 29,
                done_target: 120,
                next_iter_target: 31,
            },
        ),
        (31, ParsedOp::LoadLocal(29)),
        (34, ParsedOp::LoadLocal(31)),
        (37, ParsedOp::SetPropOnObject(66)),
        (40, ParsedOp::Pop),
        (41, ParsedOp::LoadLocal(29)),
        (44, ParsedOp::LoadLocal(33)),
        (47, ParsedOp::SetPropOnObject(67)),
        (50, ParsedOp::Pop),
        (51, ParsedOp::LoadLocal(29)),
        (54, ParsedOp::LoadLocal(35)),
        (57, ParsedOp::SetPropOnObject(68)),
        (60, ParsedOp::Pop),
        (61, ParsedOp::Jump(30)),
        (120, ParsedOp::Return),
    ];
    let proved_fastnext_segments = direct_object_field_rmw_segments(&proved_fastnext);
    assert!(
        direct_object_field_rmw_mixed_domain_admission_allowed(
            &proved_fastnext,
            &proved_fastnext_segments,
            40
        ),
        "proved iterator suffix object-field RMW shape is now admissible"
    );

    let mut unresolved_fastnext = parsed;
    unresolved_fastnext.insert(
        6,
        (
            24,
            ParsedOp::ForOfFastNext {
                iter_slot: 7,
                bind_slot: 8,
                done_target: 120,
                next_iter_target: 24,
            },
        ),
    );
    unresolved_fastnext.push((63, ParsedOp::LoadLocal(0)));
    unresolved_fastnext.push((66, ParsedOp::PushConst(99.0)));
    unresolved_fastnext.push((69, ParsedOp::SetPropOnObject(13)));
    let unresolved_segments = direct_object_field_rmw_segments(&unresolved_fastnext);
    assert!(
        !direct_object_field_rmw_mixed_domain_admission_allowed(
            &unresolved_fastnext,
            &unresolved_segments,
            40
        ),
        "iterator flow without local value write coordinates remains refused"
    );

    let expression_value_fastnext = vec![
        (
            10,
            ParsedOp::ForOfFastNext {
                iter_slot: 7,
                bind_slot: 8,
                done_target: 80,
                next_iter_target: 11,
            },
        ),
        (11, ParsedOp::LoadLocal(4)),
        (14, ParsedOp::PushI32(3200)),
        (19, ParsedOp::Lt),
        (20, ParsedOp::JumpIfFalse(80)),
        (24, ParsedOp::LoadLocal(0)),
        (27, ParsedOp::Dup),
        (28, ParsedOp::IcMethodResolve(5)),
        (31, ParsedOp::LoadLocal(5)),
        (34, ParsedOp::IcMethodCall(5)),
        (36, ParsedOp::Pop),
        (37, ParsedOp::Jump(11)),
        (80, ParsedOp::LoadLocal(0)),
        (83, ParsedOp::PushI32(0)),
        (88, ParsedOp::SetPropOnObject(0)),
        (91, ParsedOp::Pop),
        (92, ParsedOp::LoadLocal(1)),
        (95, ParsedOp::PushI32(0)),
        (100, ParsedOp::SetPropOnObject(0)),
        (103, ParsedOp::Pop),
    ];
    let expression_value_segments = direct_object_field_rmw_segments(&expression_value_fastnext);
    let final_suffix_materialization =
        direct_object_field_rmw_expression_iterator_final_suffix_state_materialization(
            &expression_value_fastnext,
            &expression_value_segments,
        )
        .expect("expression-valued iterator RMW should name final-suffix materialization");
    assert_eq!(
        final_suffix_materialization.next_pipeline,
        "P-LEJIT-V8-WEBTOOLING-ACORN-OBJECT-FIELD-RMW-EXPRESSION-ITERATOR-FINAL-SUFFIX-STATE-MATERIALIZATION-2026-09-11"
    );
    assert_eq!(
        final_suffix_materialization.expression_write_site_indices,
        vec![14, 18]
    );
    assert!(final_suffix_materialization.zero_iteration_final_suffix_edge_possible);
    let final_suffix_payloads =
        direct_object_field_rmw_expression_iterator_final_suffix_local_payloads(
            &expression_value_fastnext,
            &expression_value_segments,
        );
    assert_eq!(final_suffix_payloads.get(&80), Some(&vec![0, 1]));
    let acorn_method_loop_without_rmw_segment = vec![
        (166, ParsedOp::LoadLocal(3)),
        (169, ParsedOp::PushI32(36)),
        (174, ParsedOp::Lt),
        (175, ParsedOp::JumpIfFalse(502)),
        (268, ParsedOp::LoadLocal(0)),
        (271, ParsedOp::Dup),
        (272, ParsedOp::IcMethodResolve(77)),
        (275, ParsedOp::LoadLocal(5)),
        (278, ParsedOp::IcMethodCall(77)),
        (280, ParsedOp::Pop),
        (319, ParsedOp::JumpIfFalse(398)),
        (324, ParsedOp::LoadLocal(0)),
        (327, ParsedOp::Dup),
        (328, ParsedOp::IcMethodResolve(78)),
        (331, ParsedOp::IcMethodCall(78)),
        (333, ParsedOp::InitLocal(6)),
        (348, ParsedOp::LoadLocal(2)),
        (351, ParsedOp::LoadLocal(6)),
        (354, ParsedOp::IcPropertyGet(75)),
        (393, ParsedOp::Dup),
        (394, ParsedOp::StoreLocal(2)),
        (397, ParsedOp::Pop),
        (398, ParsedOp::LoadLocal(4)),
        (401, ParsedOp::ToNumeric),
        (402, ParsedOp::Dup),
        (403, ParsedOp::StoreLocal(9)),
        (433, ParsedOp::Jump(166)),
        (502, ParsedOp::PushI32(0)),
        (507, ParsedOp::Pop),
        (512, ParsedOp::LoadLocal(2)),
        (515, ParsedOp::PushI32(0)),
        (520, ParsedOp::UShr),
        (521, ParsedOp::LoadLocal(0)),
        (524, ParsedOp::IcPropertyGet(0)),
        (527, ParsedOp::LoadLocal(1)),
        (530, ParsedOp::IcPropertyGet(0)),
        (536, ParsedOp::ReturnUndef),
    ];
    let acorn_segments = direct_object_field_rmw_segments(&acorn_method_loop_without_rmw_segment);
    assert!(
        acorn_segments.is_empty(),
        "Acorn method-loop final suffix may have no direct object-field RMW segment"
    );
    let acorn_payloads = direct_object_field_rmw_expression_iterator_final_suffix_local_payloads(
        &acorn_method_loop_without_rmw_segment,
        &acorn_segments,
    );
    assert_eq!(acorn_payloads.get(&502), Some(&vec![0, 1, 2]));
    assert_eq!(acorn_payloads.get(&324), Some(&vec![0, 2, 3, 4, 5, 6, 9]));
    assert_eq!(acorn_payloads.get(&398), Some(&vec![0, 2, 3, 4, 5, 6, 9]));
    assert!(
        !direct_object_field_rmw_mixed_domain_admission_allowed(
            &expression_value_fastnext,
            &expression_value_segments,
            12
        ),
        "iterator object-field RMW with expression-valued writes waits for final-suffix loop-carried state materialization"
    );
}

#[test]
fn direct_object_field_rmw_segment_records_write_receiver_and_value_local() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(7)),
        (16, ParsedOp::SetPropOnObject(44)),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    assert_eq!(
        segments,
        vec![DirectObjectFieldRmwSegment {
            first_site: 2,
            last_site: 2,
            first_pc: 16,
            last_pc: 16,
            get_count: 0,
            set_count: 1,
            read_props: Vec::new(),
            write_props: vec![44],
            write_receiver_slots: vec![3],
            entry_this_write_receiver_count: 0,
            write_value_local_slots: vec![7],
            write_value_expression_count: 0,
            this_property_write_value_count: 0,
            write_origin_unknown_count: 0,
            has_method_boundary: false,
            has_backward_jump: false,
        }]
    );
    assert!(
        direct_object_field_rmw_mixed_domain_admission_allowed(&parsed, &segments, 8),
        "one-write own segments with stable receiver/value coordinates are admissible; executable lowering remains gated by prewrite/postwrite contracts"
    );
}

#[test]
fn direct_object_field_rmw_own_segment_facts_publish_loop_local_coordinates() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(7)),
        (16, ParsedOp::SetPropOnObject(44)),
        (19, ParsedOp::LoadLocal(3)),
        (22, ParsedOp::LoadLocal(8)),
        (25, ParsedOp::SetPropOnObject(45)),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let facts = object_field_rmw_own_segment_facts(&segments);

    assert_eq!(object_field_rmw_own_segment_fact_count(&segments), 1);
    assert_eq!(
        facts,
        vec![ObjectFieldRmwOwnSegmentFact {
            segment_index: 0,
            first_pc: 16,
            last_pc: 25,
            write_receiver_slots: vec![3],
            write_prop_idxs: vec![44, 45],
            write_value_local_slots: vec![7, 8],
        }]
    );
}

#[test]
fn direct_object_field_rmw_segment_value_replay_contract_publishes_deopt_table() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(7)),
        (16, ParsedOp::SetPropOnObject(44)),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let contracts = direct_object_field_rmw_segment_value_replay_contracts(&segments);
    assert_eq!(contracts.len(), 1);
    assert_eq!(contracts[0].resume_pc, 16);
    assert_eq!(contracts[0].live_local_slots, vec![3, 7]);
    assert_eq!(contracts[0].write_receiver_slots, vec![3]);
    assert_eq!(contracts[0].write_value_local_slots, vec![7]);
    assert_eq!(contracts[0].stack_depth, 0);
    assert_eq!(
        contracts[0].deopt_live_local_table,
        vec![
            crate::deopt::DeoptLiveLocal {
                interp_slot: 3,
                jit_location: crate::deopt::JitLocation::Register(0),
            },
            crate::deopt::DeoptLiveLocal {
                interp_slot: 7,
                jit_location: crate::deopt::JitLocation::Register(1),
            },
        ]
    );
    let summary = direct_object_field_rmw_segment_value_replay_contract_summary(&segments);
    assert!(
        summary.contains("first_missing=direct-object-field-rmw-generated-consumer"),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_generated_consumer_route_names_setprop_boundary() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(7)),
        (16, ParsedOp::SetPropOnObject(44)),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let route = direct_object_field_rmw_generated_consumer_route(&segments)
        .expect("route after replay contract");
    assert_eq!(route.segment_count, 1);
    assert_eq!(route.replay_contract_count, 1);
    assert_eq!(route.write_prop_count, 1);
    assert_eq!(route.write_receiver_slots, vec![3]);
    assert_eq!(route.write_value_local_slots, vec![7]);
    assert_eq!(
        route.first_missing,
        "direct-setprop-status-generated-lowering"
    );
    assert!(route.requires_direct_setprop_status_lowering);
    assert!(route.requires_post_write_field_forwarding);
    assert!(route.requires_segment_deopt_site_publication);
    assert!(!route.requires_spill_backed_deopt_consumption);
    assert!(route.existing_generic_setprop_lowers_but_does_not_consume_segment);
    let summary = direct_object_field_rmw_generated_consumer_route_summary(&segments);
    assert!(
        summary.contains("first_missing=direct-setprop-status-generated-lowering"),
        "{summary}"
    );
}

#[test]
fn direct_setprop_status_generated_lowering_contract_routes_osr_admission() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(7)),
        (16, ParsedOp::SetPropOnObject(44)),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let route = direct_object_field_rmw_generated_consumer_route(&segments)
        .expect("route after replay contract");
    let contract = direct_setprop_status_generated_lowering_contract(&route, false);
    assert_eq!(
        contract.first_missing,
        "direct-setprop-status-osr-admission-contract"
    );
    assert!(contract.existing_status_helper_available);
    assert!(contract.existing_function_tier_status_lowering_available);
    assert!(!contract.osr_status_lowering_enabled);
    assert!(contract.segment_replay_contract_required);
    assert!(contract.segment_deopt_site_publication_required);
    assert!(contract.status_miss_must_deopt_after_no_partial_commit);

    let summary = direct_setprop_status_generated_lowering_contract_summary(&segments, false);
    assert!(
        summary.contains("first_missing=direct-setprop-status-osr-admission-contract"),
        "{summary}"
    );
}

#[test]
fn direct_setprop_status_generated_lowering_contract_admits_osr_when_replay_ready() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(7)),
        (16, ParsedOp::SetPropOnObject(44)),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let route = direct_object_field_rmw_generated_consumer_route(&segments)
        .expect("route after replay contract");
    let contract = direct_setprop_status_generated_lowering_contract(&route, true);

    assert!(contract.osr_status_lowering_enabled);
    assert!(contract.segment_replay_contract_required);
    assert!(contract.segment_deopt_site_publication_required);

    let summary = direct_setprop_status_generated_lowering_contract_summary(&segments, true);
    assert!(
        summary.contains("osr_status_lowering_enabled=true"),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_segment_deopt_site_publication_route_names_resume_pcs() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(7)),
        (16, ParsedOp::SetPropOnObject(44)),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let consumer_route = direct_object_field_rmw_generated_consumer_route(&segments)
        .expect("consumer route after replay contract");
    let status_contract = direct_setprop_status_generated_lowering_contract(&consumer_route, true);
    let route =
        direct_object_field_rmw_segment_deopt_site_publication_route(&segments, &status_contract)
            .expect("deopt-site publication route after status admission");

    assert_eq!(
        route.first_missing,
        "direct-object-field-rmw-segment-deopt-trip-call-emission"
    );
    assert_eq!(route.segment_count, 1);
    assert_eq!(route.replay_contract_count, 1);
    assert_eq!(route.deopt_site_count, 1);
    assert!(route.status_lowering_available);
    assert!(route.segment_deopt_site_publication_required);
    assert!(!route.requires_spill_backed_deopt_consumption);
    assert_eq!(route.resume_pcs, vec![16]);

    let contracts = direct_object_field_rmw_segment_value_replay_contracts(&segments);
    let site = direct_object_field_rmw_segment_deopt_site_from_contract(&contracts[0]);
    assert_eq!(site.resume_pc, 16);
    assert_eq!(site.stack_depth, 0);
    assert!(site.stack_slots.is_empty());
    assert!(matches!(
        site.reason,
        crate::deopt::DeoptReason::RuntimeHelperBailout {
            helper_id: crate::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT
        }
    ));
    assert_eq!(
        site.live_locals,
        vec![
            crate::deopt::DeoptLiveLocal {
                interp_slot: 3,
                jit_location: crate::deopt::JitLocation::Register(0),
            },
            crate::deopt::DeoptLiveLocal {
                interp_slot: 7,
                jit_location: crate::deopt::JitLocation::Register(1),
            },
        ]
    );

    let summary =
        direct_object_field_rmw_segment_deopt_site_publication_route_summary(&segments, true);
    assert!(
        summary.contains("first_missing=direct-object-field-rmw-segment-deopt-trip-call-emission"),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_segment_deopt_trip_call_route_selects_frame_base_helper() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
        (28, ParsedOp::LoadLocal(7)),
        (31, ParsedOp::LoadLocal(16)),
        (34, ParsedOp::SetPropOnObject(73)),
        (37, ParsedOp::LoadLocal(9)),
        (40, ParsedOp::LoadLocal(18)),
        (43, ParsedOp::SetPropOnObject(70)),
        (46, ParsedOp::LoadLocal(11)),
        (49, ParsedOp::LoadLocal(20)),
        (52, ParsedOp::SetPropOnObject(72)),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let route = direct_object_field_rmw_segment_deopt_trip_call_emission_route(&segments, true)
        .expect("trip-call ABI route after deopt-site publication");

    assert_eq!(
        route.first_missing,
        "direct-object-field-rmw-generated-setprop-status-branch-consumption"
    );
    assert_eq!(route.helper_name, "deopt_trip_with_frame_base");
    assert_eq!(route.helper_arg_count, 10);
    assert_eq!(route.site_id_arg_index, 0);
    assert_eq!(route.frame_base_arg_index, 9);
    assert_eq!(route.deopt_site_count, 1);
    assert_eq!(route.fixed_trip_segment_count, 0);
    assert_eq!(route.frame_base_segment_count, 1);
    assert_eq!(route.max_live_local_count, 10);
    assert!(route.requires_frame_base_helper);
    assert!(route.helper_can_carry_all_segments);
    assert!(route.requires_generated_setprop_status_branch_consumption);

    let summary =
        direct_object_field_rmw_segment_deopt_trip_call_emission_route_summary(&segments, true);
    assert!(
        summary.contains("helper_name=deopt_trip_with_frame_base"),
        "{summary}"
    );
    assert!(
        summary.contains(
            "first_missing=direct-object-field-rmw-generated-setprop-status-branch-consumption"
        ),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_setprop_status_branch_maps_writes_to_segment_sites() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let route = direct_object_field_rmw_generated_setprop_status_branch_consumption(
        &parsed, &segments, true,
    )
    .expect("branch consumption route after trip-call ABI");

    assert_eq!(
        route.first_missing,
        "direct-object-field-rmw-refusal-relaxation-for-generated-branch"
    );
    assert_eq!(route.segment_count, 1);
    assert_eq!(route.setprop_site_count, 1);
    assert_eq!(route.branch_site_to_deopt_site, vec![(2, 0)]);
    assert!(route.all_setprops_have_segment_deopt_site);
    assert!(route.requires_refusal_relaxation);
    assert!(route.requires_segment_trip_call_emitter);

    let summary = direct_object_field_rmw_generated_setprop_status_branch_consumption_summary(
        &parsed, &segments, true,
    );
    assert!(
        summary.contains("branch_site_to_deopt_site=[(2, 0)]"),
        "{summary}"
    );
    assert!(
        summary.contains(
            "first_missing=direct-object-field-rmw-refusal-relaxation-for-generated-branch"
        ),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_setprop_status_branch_refuses_multi_write_segment() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    assert_eq!(segments.len(), 1);
    assert_eq!(segments[0].set_count, 2);
    assert!(
        direct_object_field_rmw_generated_setprop_status_branch_consumption(
            &parsed, &segments, true,
        )
        .is_none()
    );

    let summary = direct_object_field_rmw_generated_setprop_status_branch_consumption_summary(
        &parsed, &segments, true,
    );
    assert_eq!(
        summary,
        "direct_object_field_rmw_generated_setprop_status_branch_consumption=None"
    );
}

#[test]
fn direct_object_field_rmw_multiwrite_post_write_resume_contract_names_each_write() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
        (28, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let contract =
        direct_object_field_rmw_multiwrite_post_write_resume_contract(&parsed, &segments)
            .expect("multi-write segment publishes post-write resume coordinates");

    assert_eq!(
        contract.first_missing,
        "direct-object-field-rmw-post-write-value-writeback"
    );
    assert_eq!(contract.segment_count, 1);
    assert_eq!(contract.multiwrite_segment_count, 1);
    assert_eq!(contract.write_site_count, 2);
    assert_eq!(contract.write_site_to_resume_pc, vec![(2, 19), (5, 28)]);
    assert_eq!(
        contract.write_site_to_receiver_value_prop,
        vec![(2, 3, 12, 70), (5, 5, 14, 72)]
    );
    assert_eq!(contract.committed_prior_write_counts, vec![0, 1]);
    assert!(contract.requires_post_write_resume_site_publication);
    assert!(contract.requires_post_write_value_writeback);

    let summary =
        direct_object_field_rmw_multiwrite_post_write_resume_contract_summary(&parsed, &segments);
    assert!(
        summary.contains("write_site_to_resume_pc=[(2, 19), (5, 28)]"),
        "{summary}"
    );
    assert!(
        summary.contains("write_site_to_receiver_value_prop=[(2, 3, 12, 70), (5, 5, 14, 72)]"),
        "{summary}"
    );
    assert!(
        summary.contains("committed_prior_write_counts=[0, 1]"),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_multiwrite_expression_value_names_materialization_receiver() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(3)),
        (22, ParsedOp::LoadLocal(3)),
        (25, ParsedOp::GetPropOnObject(71)),
        (28, ParsedOp::LoadLocal(12)),
        (31, ParsedOp::Add),
        (32, ParsedOp::SetPropOnObject(72)),
        (35, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    assert_eq!(segments.len(), 1);
    assert_eq!(segments[0].set_count, 2);
    assert_eq!(segments[0].write_value_expression_count, 1);
    assert!(
        direct_object_field_rmw_multiwrite_post_write_resume_contract(&parsed, &segments).is_none(),
        "expression-valued writes cannot publish local-only post-write replay yet"
    );

    let summary =
        direct_object_field_rmw_multiwrite_post_write_resume_contract_summary(&parsed, &segments);
    assert!(
        summary.contains(
            "first_missing=direct-object-field-rmw-expression-value-local-materialization"
        ),
        "{summary}"
    );
    assert!(summary.contains("expression_write_count=1"), "{summary}");
    assert!(
        summary.contains("requires_write_value_local_or_expression_payload=true"),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_expression_value_materialization_plan_names_payload_lane() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(3)),
        (22, ParsedOp::GetPropOnObject(71)),
        (25, ParsedOp::LoadLocal(12)),
        (28, ParsedOp::Add),
        (29, ParsedOp::SetPropOnObject(72)),
        (32, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let plan = direct_object_field_rmw_expression_value_materialization_plan(&parsed, &segments)
        .expect("expression-valued write should publish a payload plan");
    assert_eq!(plan.expression_write_site_count, 1);
    assert_eq!(plan.write_site_to_receiver_prop, vec![(7, 3, 72)]);
    assert_eq!(plan.helper_name, "deopt_trip_with_frame_base");
    assert!(plan.materialization_plan_published);
    assert!(plan.execution_still_withheld);
    assert_eq!(
        plan.expression_payload_slots,
        vec![CwcSuffixExpressionPayloadSlot {
            interp_slot: u16::MAX,
            source_local_slot: 3,
            stack_slot_offset: 0,
            source_site_index: 7,
            capture_before_site_index: 7,
            f64_bitcast: true,
        }]
    );

    let summary =
        direct_object_field_rmw_expression_value_materialization_plan_summary(&parsed, &segments);
    assert!(
        summary.contains("expression_write_site_count=1"),
        "{summary}"
    );
    assert!(
        summary.contains("write_site_to_receiver_prop=[(7, 3, 72)]"),
        "{summary}"
    );
    assert!(
        summary.contains("execution_still_withheld=true"),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_expression_value_materialization_plan_accepts_single_entry_this_write() {
    let parsed = vec![
        (0, ParsedOp::PushThis),
        (1, ParsedOp::PushThis),
        (2, ParsedOp::GetPropOnObject(66)),
        (5, ParsedOp::PushI32(1)),
        (10, ParsedOp::Add),
        (11, ParsedOp::SetPropOnObject(66)),
        (14, ParsedOp::Pop),
        (15, ParsedOp::PushThis),
        (16, ParsedOp::GetPropOnObject(66)),
        (19, ParsedOp::Return),
        (20, ParsedOp::ReturnUndef),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    assert_eq!(segments.len(), 1);
    assert_eq!(segments[0].set_count, 1);
    assert_eq!(segments[0].entry_this_write_receiver_count, 1);
    assert_eq!(segments[0].write_value_expression_count, 1);

    let plan = direct_object_field_rmw_expression_value_materialization_plan(&parsed, &segments)
        .expect("single expression-valued entry-this write should publish a payload plan");
    assert_eq!(plan.expression_write_site_count, 1);
    assert_eq!(plan.write_site_to_receiver_prop, vec![(5, u16::MAX, 66)]);
    assert_eq!(
        plan.expression_payload_slots,
        vec![CwcSuffixExpressionPayloadSlot {
            interp_slot: u16::MAX,
            source_local_slot: u16::MAX,
            stack_slot_offset: 0,
            source_site_index: 5,
            capture_before_site_index: 5,
            f64_bitcast: true,
        }]
    );
    assert!(plan.materialization_plan_published);
    assert!(plan.execution_still_withheld);

    let summary =
        direct_object_field_rmw_expression_value_materialization_plan_summary(&parsed, &segments);
    assert!(
        summary.contains("write_site_to_receiver_prop=[(5, 65535, 66)]"),
        "{summary}"
    );
    assert!(
        summary.contains("execution_still_withheld=true"),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_expression_value_named_writeback_accepts_single_entry_this_write() {
    let parsed = vec![
        (0, ParsedOp::PushThis),
        (1, ParsedOp::PushThis),
        (2, ParsedOp::GetPropOnObject(66)),
        (5, ParsedOp::PushI32(1)),
        (10, ParsedOp::Add),
        (11, ParsedOp::SetPropOnObject(66)),
        (14, ParsedOp::Pop),
        (15, ParsedOp::PushThis),
        (16, ParsedOp::GetPropOnObject(66)),
        (19, ParsedOp::Return),
        (20, ParsedOp::ReturnUndef),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let admission = direct_object_field_rmw_expression_value_generated_setprop_execution_admission(
        &parsed, &segments, 0,
    )
    .expect("single expression-valued entry-this write should publish admission facts");
    assert_eq!(admission.branch_site_count, 1);
    assert!(!admission.multiwrite_expression_value_row);
    assert!(admission.executable_dual_status_layout_ready);
    assert!(admission.admission_candidate);

    let named_writeback = direct_object_field_rmw_expression_value_named_writeback_deopt_contract(
        &parsed, &segments, 0,
    )
    .expect(
        "single expression-valued entry-this write should publish named writeback/deopt contract",
    );
    assert_eq!(named_writeback.branch_site_count, 1);
    assert_eq!(
        named_writeback.write_site_to_receiver_prop,
        vec![(5, u16::MAX, 66)]
    );
    assert_eq!(
        named_writeback.branch_site_to_no_write_resume_pc,
        vec![(5, 11)]
    );
    assert_eq!(
        named_writeback.branch_site_to_after_write_resume_pc,
        vec![(5, 14)]
    );
    assert!(named_writeback.all_named_writes_have_deopt_contract);
    assert!(named_writeback.no_duplicate_side_effect_sites);
    assert!(named_writeback.contract_publishable);
}

#[test]
fn direct_object_field_rmw_expression_value_materialization_accepts_stable_constructor_value() {
    let parsed = vec![
        (0, ParsedOp::PushThis),
        (1, ParsedOp::LoadLocal(0)),
        (4, ParsedOp::StableConstructor1ObjRet { ctor_slot: 3 }),
        (7, ParsedOp::SetPropOnObject(66)),
        (10, ParsedOp::ReturnUndef),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    assert_eq!(segments.len(), 1);
    assert_eq!(segments[0].set_count, 1);
    assert_eq!(segments[0].entry_this_write_receiver_count, 1);
    assert_eq!(segments[0].write_value_expression_count, 1);
    assert_eq!(segments[0].write_origin_unknown_count, 0);

    let plan = direct_object_field_rmw_expression_value_materialization_plan(&parsed, &segments)
        .expect("stable constructed object writes should publish an expression payload");
    assert_eq!(plan.expression_write_site_count, 1);
    assert_eq!(plan.write_site_to_receiver_prop, vec![(3, u16::MAX, 66)]);
    assert!(plan.materialization_plan_published);
    assert!(plan.execution_still_withheld);
}

#[test]
fn direct_object_field_rmw_expression_value_lowering_consumer_maps_payload_slot() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(3)),
        (22, ParsedOp::GetPropOnObject(71)),
        (25, ParsedOp::LoadLocal(12)),
        (28, ParsedOp::Add),
        (29, ParsedOp::SetPropOnObject(72)),
        (32, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let contract =
        direct_object_field_rmw_expression_value_lowering_consumer_contract(&parsed, &segments)
            .expect("materialized expression payload should publish lowering consumer");
    assert_eq!(contract.expression_write_site_count, 1);
    assert_eq!(contract.consumed_payload_slot_count, 1);
    assert_eq!(
        contract.branch_site_to_expression_payload_slot,
        vec![(7, 0)]
    );
    assert!(contract.lowering_can_capture_value_before_status_helper);
    assert!(contract.requires_post_write_resume_local_bridge);
    assert!(contract.executable_branch_emission_withheld);

    let summary = direct_object_field_rmw_expression_value_lowering_consumer_contract_summary(
        &parsed, &segments,
    );
    assert!(
        summary.contains(
            "first_missing=direct-object-field-rmw-expression-value-postwrite-local-bridge"
        ),
        "{summary}"
    );
    assert!(
        summary.contains("branch_site_to_expression_payload_slot=[(7, 0)]"),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_expression_value_materialization_plans_writebackrmw_shape() {
    let parsed = vec![
        (56, ParsedOp::LoadLocal(1)),
        (59, ParsedOp::LoadLocal(1)),
        (62, ParsedOp::GetPropOnObject(66)),
        (65, ParsedOp::LoadLocal(2)),
        (68, ParsedOp::PushI32(3)),
        (73, ParsedOp::BitAnd),
        (74, ParsedOp::PushI32(1)),
        (79, ParsedOp::Add),
        (80, ParsedOp::Add),
        (81, ParsedOp::SetPropOnObject(66)),
        (84, ParsedOp::Pop),
        (85, ParsedOp::LoadLocal(1)),
        (88, ParsedOp::LoadLocal(1)),
        (91, ParsedOp::GetPropOnObject(67)),
        (94, ParsedOp::LoadLocal(1)),
        (97, ParsedOp::GetPropOnObject(66)),
        (100, ParsedOp::PushI32(7)),
        (105, ParsedOp::BitAnd),
        (106, ParsedOp::Add),
        (107, ParsedOp::SetPropOnObject(67)),
        (110, ParsedOp::Pop),
        (200, ParsedOp::LoadLocal(3)),
        (203, ParsedOp::LoadLocal(3)),
        (206, ParsedOp::GetPropOnObject(66)),
        (209, ParsedOp::LoadLocal(4)),
        (212, ParsedOp::PushI32(1)),
        (217, ParsedOp::BitAnd),
        (218, ParsedOp::Sub),
        (219, ParsedOp::SetPropOnObject(66)),
        (222, ParsedOp::Pop),
        (223, ParsedOp::LoadLocal(3)),
        (226, ParsedOp::LoadLocal(3)),
        (229, ParsedOp::GetPropOnObject(67)),
        (232, ParsedOp::LoadLocal(3)),
        (235, ParsedOp::GetPropOnObject(66)),
        (238, ParsedOp::PushI32(3)),
        (243, ParsedOp::BitAnd),
        (244, ParsedOp::Add),
        (245, ParsedOp::SetPropOnObject(67)),
        (248, ParsedOp::Pop),
        (249, ParsedOp::Jump(56)),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    assert_eq!(segments.len(), 1);
    assert_eq!(segments[0].set_count, 4);
    assert_eq!(segments[0].write_receiver_slots, vec![1, 3]);
    assert_eq!(segments[0].write_value_expression_count, 4);
    assert_eq!(segments[0].write_origin_unknown_count, 0);

    let plan = direct_object_field_rmw_expression_value_materialization_plan(&parsed, &segments)
        .expect("writebackRmw expression-valued writes should publish payload lanes");
    assert_eq!(plan.expression_write_site_count, 4);
    assert_eq!(
        plan.write_site_to_receiver_prop,
        vec![(9, 1, 66), (19, 1, 67), (28, 3, 66), (38, 3, 67)]
    );
    assert_eq!(
        plan.expression_payload_slots
            .iter()
            .map(|payload| (
                payload.source_site_index,
                payload.capture_before_site_index,
                payload.stack_slot_offset,
                payload.f64_bitcast,
            ))
            .collect::<Vec<_>>(),
        vec![
            (9, 9, 0, true),
            (19, 19, 8, true),
            (28, 28, 16, true),
            (38, 38, 24, true)
        ]
    );
    assert!(plan.materialization_plan_published);
    assert!(plan.execution_still_withheld);

    let consumer =
        direct_object_field_rmw_expression_value_lowering_consumer_contract(&parsed, &segments)
            .expect("writebackRmw materialization should publish lowering consumer");
    assert_eq!(
        consumer.branch_site_to_expression_payload_slot,
        vec![(9, 0), (19, 8), (28, 16), (38, 24)]
    );
    assert!(consumer.requires_post_write_resume_local_bridge);
    assert!(consumer.executable_branch_emission_withheld);

    let bridge = direct_object_field_rmw_expression_value_postwrite_local_bridge_contract(
        &parsed, &segments,
    )
    .expect("writebackRmw expression-valued writes should publish postwrite bridge lanes");
    assert_eq!(bridge.bridged_write_site_count, 4);
    assert_eq!(
        bridge.branch_site_to_receiver_value_prop,
        vec![
            (9, 1, u16::MAX - 1024, 66),
            (19, 1, u16::MAX - 1023, 67),
            (28, 3, u16::MAX - 1022, 66),
            (38, 3, u16::MAX - 1021, 67)
        ]
    );
    assert_eq!(
        bridge.branch_site_to_expression_payload_slot,
        vec![(9, 0), (19, 8), (28, 16), (38, 24)]
    );
    assert!(bridge.all_expression_writes_have_postwrite_value_lane);
    assert!(bridge.requires_post_write_deopt_site_publication_reentry);
    assert!(bridge.executable_branch_emission_withheld);

    let reentry = direct_object_field_rmw_expression_value_postwrite_deopt_publication_reentry(
        &parsed, &segments,
    )
    .expect("writebackRmw expression-valued writes should publish postwrite deopt rows");
    assert_eq!(reentry.deopt_site_count, 4);
    assert_eq!(reentry.resume_pcs, vec![84, 110, 222, 248]);
    assert_eq!(
        reentry.live_local_slots,
        vec![
            vec![1, u16::MAX - 1024],
            vec![1, u16::MAX - 1023],
            vec![3, u16::MAX - 1022],
            vec![3, u16::MAX - 1021]
        ]
    );
    assert_eq!(
        reentry.write_site_to_deopt_site,
        vec![(9, 0), (19, 1), (28, 2), (38, 3)]
    );
    assert_eq!(
        reentry.branch_site_to_expression_payload_slot,
        vec![(9, 0), (19, 8), (28, 16), (38, 24)]
    );
    assert!(reentry.all_bridged_writes_publish_postwrite_deopt_site);
    assert!(reentry.requires_generated_branch_consumption_reentry);
    assert!(reentry.executable_branch_emission_withheld);

    let branch_consumer =
        direct_object_field_rmw_expression_value_generated_branch_consumption_reentry(
            &parsed, &segments,
        )
        .expect("writebackRmw expression-valued writes should publish branch consumer rows");
    assert_eq!(
        branch_consumer.branch_site_to_post_write_deopt_site,
        vec![(9, 0), (19, 1), (28, 2), (38, 3)]
    );
    assert_eq!(
        branch_consumer.branch_site_to_resume_pc,
        vec![(9, 84), (19, 110), (28, 222), (38, 248)]
    );
    assert_eq!(
        branch_consumer.branch_site_to_live_local_slots,
        vec![
            (9, vec![1, u16::MAX - 1024]),
            (19, vec![1, u16::MAX - 1023]),
            (28, vec![3, u16::MAX - 1022]),
            (38, vec![3, u16::MAX - 1021])
        ]
    );
    assert!(branch_consumer.all_multiwrite_setprops_have_post_write_site);
    assert!(branch_consumer.executable_emission_withheld);

    let table =
        direct_object_field_rmw_expression_value_executable_deopt_table_reentry(&parsed, &segments)
            .expect(
                "writebackRmw expression-valued writes should publish executable deopt table rows",
            );
    assert_eq!(table.deopt_site_count, 4);
    assert_eq!(table.resume_pcs, vec![84, 110, 222, 248]);
    assert_eq!(
        table.live_local_tables,
        vec![
            vec![
                crate::deopt::DeoptLiveLocal {
                    interp_slot: 1,
                    jit_location: crate::deopt::JitLocation::Register(0),
                },
                crate::deopt::DeoptLiveLocal {
                    interp_slot: u16::MAX - 1024,
                    jit_location: crate::deopt::JitLocation::Register(1),
                },
            ],
            vec![
                crate::deopt::DeoptLiveLocal {
                    interp_slot: 1,
                    jit_location: crate::deopt::JitLocation::Register(0),
                },
                crate::deopt::DeoptLiveLocal {
                    interp_slot: u16::MAX - 1023,
                    jit_location: crate::deopt::JitLocation::Register(1),
                },
            ],
            vec![
                crate::deopt::DeoptLiveLocal {
                    interp_slot: 3,
                    jit_location: crate::deopt::JitLocation::Register(0),
                },
                crate::deopt::DeoptLiveLocal {
                    interp_slot: u16::MAX - 1022,
                    jit_location: crate::deopt::JitLocation::Register(1),
                },
            ],
            vec![
                crate::deopt::DeoptLiveLocal {
                    interp_slot: 3,
                    jit_location: crate::deopt::JitLocation::Register(0),
                },
                crate::deopt::DeoptLiveLocal {
                    interp_slot: u16::MAX - 1021,
                    jit_location: crate::deopt::JitLocation::Register(1),
                },
            ],
        ]
    );
    assert_eq!(
        table.helper_id,
        crate::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT
    );
    assert!(table.table_materialized_but_unregistered);
    assert!(table.requires_trip_helper_lane_consumption);

    let trip = direct_object_field_rmw_expression_value_trip_helper_lane_consumption_reentry(
        &parsed, &segments,
    )
    .expect("writebackRmw expression-valued writes should publish trip helper lanes");
    assert_eq!(trip.helper_name, "deopt_trip");
    assert_eq!(trip.helper_arg_count, 5);
    assert_eq!(trip.site_id_arg_index, 0);
    assert_eq!(trip.receiver_arg_index, 1);
    assert_eq!(trip.value_arg_index, 2);
    assert_eq!(trip.receiver_lane_kind, "i64-object-id");
    assert_eq!(trip.value_lane_kind, "f64-bits-expression-payload");
    assert_eq!(
        trip.branch_site_to_helper_args,
        vec![
            (9, 0, 1, u16::MAX - 1024),
            (19, 1, 1, u16::MAX - 1023),
            (28, 2, 3, u16::MAX - 1022),
            (38, 3, 3, u16::MAX - 1021)
        ]
    );
    assert!(trip.requires_executable_branch_emission);

    let status = direct_object_field_rmw_expression_value_status_helper_commit_order_reentry(
        &parsed, &segments,
    )
    .expect("writebackRmw expression-valued writes should publish status commit order");
    assert_eq!(
        status.existing_status_helper_name,
        "jit_setprop_on_object_status"
    );
    assert_eq!(
        status.existing_status_helper_failure_order,
        "mixed:nonfinite-prewrite-miss/finite-attempted-write-miss"
    );
    assert!(status.finite_attempted_write_lane);
    assert!(status.nonfinite_prewrite_miss_lane);
    assert!(status.post_write_resume_requires_committed_write);
    assert!(status.requires_post_write_status_helper);
    assert!(status.executable_branch_emission_withheld);

    let lattice =
        direct_object_field_rmw_expression_value_status_lattice_reentry(&parsed, &segments)
            .expect("writebackRmw expression-valued writes should publish status lattice");
    assert_eq!(
        lattice.first_missing,
        "direct-object-field-rmw-expression-value-status-branch-consumption-reentry"
    );
    assert_eq!(
        lattice.required_helper_name,
        "jit_setprop_on_object_post_write_status"
    );
    assert_eq!(
        lattice.required_status_lattice,
        "ok/no-write-miss/after-write-miss"
    );
    assert!(lattice.required_helper_available);
    assert_eq!(lattice.existing_helper_name, "jit_setprop_on_object_status");
    assert_eq!(lattice.existing_status_lattice, "ok/miss");
    assert!(lattice.no_write_miss_must_resume_prewrite);
    assert!(lattice.after_write_miss_must_resume_postwrite);
    assert!(lattice.nonfinite_value_is_no_write_miss);
    assert!(lattice.finite_helper_deopt_can_be_after_write_miss);
    assert!(lattice.executable_branch_emission_withheld);

    let status_branch = direct_object_field_rmw_expression_value_status_branch_consumption_reentry(
        &parsed, &segments,
    )
    .expect("writebackRmw expression-valued writes should publish status branches");
    assert_eq!(
        status_branch.first_missing,
        "direct-object-field-rmw-expression-value-dual-status-branch-emission-reentry"
    );
    assert_eq!(
        status_branch.helper_name,
        "jit_setprop_on_object_post_write_status"
    );
    assert_eq!(
        status_branch.ok_status,
        crate::deopt::JIT_SETPROP_POST_WRITE_STATUS_OK
    );
    assert_eq!(
        status_branch.no_write_miss_status,
        crate::deopt::JIT_SETPROP_POST_WRITE_STATUS_NO_WRITE_MISS
    );
    assert_eq!(
        status_branch.after_write_miss_status,
        crate::deopt::JIT_SETPROP_POST_WRITE_STATUS_AFTER_WRITE_MISS
    );
    assert_eq!(
        status_branch.branch_site_to_no_write_resume_pc,
        vec![(9, 81), (19, 107), (28, 219), (38, 245)]
    );
    assert_eq!(
        status_branch.branch_site_to_after_write_resume_pc,
        vec![(9, 84), (19, 110), (28, 222), (38, 248)]
    );
    assert_eq!(
        status_branch.branch_site_to_post_write_deopt_site,
        vec![(9, 0), (19, 1), (28, 2), (38, 3)]
    );
    assert_eq!(
        status_branch.branch_site_to_prewrite_helper_args,
        vec![
            (9, 0, 1, u16::MAX - 1024),
            (19, 1, 1, u16::MAX - 1023),
            (28, 2, 3, u16::MAX - 1022),
            (38, 3, 3, u16::MAX - 1021)
        ]
    );
    assert!(status_branch.all_branches_have_dual_resume);
    assert!(status_branch.requires_dual_status_branch_emission);
    assert!(status_branch.executable_branch_emission_withheld);

    let emission = direct_object_field_rmw_expression_value_dual_status_branch_emission_reentry(
        &parsed, &segments,
    )
    .expect("writebackRmw expression-valued writes should publish emission gate");
    assert_eq!(
        emission.first_missing,
        "direct-object-field-rmw-expression-value-dual-status-branch-lowering-priority-reentry"
    );
    assert_eq!(
        emission.helper_name,
        "jit_setprop_on_object_post_write_status"
    );
    assert_eq!(emission.branch_site_count, 4);
    assert!(emission.lowering_must_precede_prewrite_arm);
    assert!(emission.no_write_lane_requires_prewrite_deopt_site);
    assert!(emission.after_write_lane_requires_postwrite_deopt_site);
    assert!(emission.all_branches_have_dual_resume);
    assert!(emission.executable_branch_emission_withheld);

    let priority =
        direct_object_field_rmw_expression_value_dual_status_branch_lowering_priority_reentry(
            &parsed, &segments,
        )
        .expect("writebackRmw expression-valued writes should publish priority gate");
    assert_eq!(
        priority.first_missing,
        "direct-object-field-rmw-expression-value-framebase-deopt-publication-reentry"
    );
    assert_eq!(
        priority.helper_name,
        "jit_setprop_on_object_post_write_status"
    );
    assert_eq!(priority.branch_site_count, 4);
    assert!(priority.lowering_must_precede_prewrite_arm);
    assert!(priority.expression_prewrite_frame_base_required);
    assert!(priority.expression_postwrite_full_resume_required);
    assert!(priority.expression_deopt_site_ids_required);
    assert!(priority.shared_local_valued_lowering_arm_available);
    assert!(priority.executable_branch_emission_withheld);

    let framebase = direct_object_field_rmw_expression_value_framebase_deopt_publication_reentry(
        &parsed, &segments, 7,
    )
    .expect("writebackRmw expression-valued writes should publish frame-base deopt rows");
    assert_eq!(
        framebase.first_missing,
        "direct-object-field-rmw-expression-value-framebase-deopt-lowering-consumer-reentry"
    );
    assert_eq!(
        framebase.branch_site_to_prewrite_resume_pc,
        vec![(9, 81), (19, 107), (28, 219), (38, 245)]
    );
    assert_eq!(
        framebase.branch_site_to_postwrite_resume_pc,
        vec![(9, 84), (19, 110), (28, 222), (38, 248)]
    );
    assert_eq!(
        framebase.branch_site_to_prewrite_live_local_slots,
        vec![
            (9, vec![1, 3, 4]),
            (19, vec![3, 4]),
            (28, vec![3]),
            (38, vec![])
        ]
    );
    assert_eq!(
        framebase.branch_site_to_postwrite_live_local_slots,
        vec![
            (9, vec![1, 3, 4]),
            (19, vec![3, 4]),
            (28, vec![3]),
            (38, vec![])
        ]
    );
    assert_eq!(
        framebase.branch_site_to_prewrite_memory_payload_slots,
        vec![(9, vec![]), (19, vec![]), (28, vec![]), (38, vec![])]
    );
    assert_eq!(
        framebase.branch_site_to_postwrite_deopt_site,
        vec![(9, 0), (19, 1), (28, 2), (38, 3)]
    );
    assert_eq!(
        framebase.branch_site_to_helper_args,
        vec![
            (9, 0, 1, u16::MAX - 1024),
            (19, 1, 1, u16::MAX - 1023),
            (28, 2, 3, u16::MAX - 1022),
            (38, 3, 3, u16::MAX - 1021)
        ]
    );
    assert!(framebase.prewrite_frame_base_required);
    assert!(framebase.postwrite_frame_base_required);
    assert!(framebase.deopt_site_rows_publishable);
    assert!(framebase.executable_branch_emission_withheld);

    let framebase_consumer =
        direct_object_field_rmw_expression_value_framebase_deopt_lowering_consumer_reentry(
            &parsed, &segments, 7,
        )
        .expect("writebackRmw expression-valued writes should publish frame-base consumer rows");
    assert_eq!(
        framebase_consumer.first_missing,
        "direct-object-field-rmw-expression-value-executable-dual-status-branch-emission-reentry"
    );
    assert_eq!(
        framebase_consumer.helper_name,
        "jit_setprop_on_object_post_write_status"
    );
    assert_eq!(framebase_consumer.branch_site_count, 4);
    assert_eq!(
        framebase_consumer.branch_site_to_prewrite_resume_pc,
        vec![(9, 81), (19, 107), (28, 219), (38, 245)]
    );
    assert_eq!(
        framebase_consumer.branch_site_to_postwrite_resume_pc,
        vec![(9, 84), (19, 110), (28, 222), (38, 248)]
    );
    assert_eq!(
        framebase_consumer.branch_site_to_postwrite_deopt_site,
        vec![(9, 0), (19, 1), (28, 2), (38, 3)]
    );
    assert_eq!(
        framebase_consumer.branch_site_to_helper_args,
        vec![
            (9, 0, 1, u16::MAX - 1024),
            (19, 1, 1, u16::MAX - 1023),
            (28, 2, 3, u16::MAX - 1022),
            (38, 3, 3, u16::MAX - 1021)
        ]
    );
    assert!(framebase_consumer.consumes_expression_publication);
    assert!(framebase_consumer.substitutes_prewrite_frame_base_contract);
    assert!(framebase_consumer.substitutes_postwrite_frame_base_contract);
    assert!(framebase_consumer.lowering_consumer_publishable);
    assert!(framebase_consumer.executable_branch_emission_withheld);

    let executable_emission =
        direct_object_field_rmw_expression_value_executable_dual_status_branch_emission_reentry(
            &parsed, &segments, 7,
        )
        .expect("writebackRmw expression-valued writes should publish executable dual-status emission rows");
    assert_eq!(
        executable_emission.first_missing,
        "direct-object-field-rmw-expression-value-generated-setprop-execution-admission"
    );
    assert_eq!(
        executable_emission.helper_name,
        "jit_setprop_on_object_post_write_status"
    );
    assert_eq!(executable_emission.branch_site_count, 4);
    assert_eq!(
        executable_emission.branch_site_to_no_write_resume_pc,
        vec![(9, 81), (19, 107), (28, 219), (38, 245)]
    );
    assert_eq!(
        executable_emission.branch_site_to_after_write_resume_pc,
        vec![(9, 84), (19, 110), (28, 222), (38, 248)]
    );
    assert_eq!(
        executable_emission.branch_site_to_postwrite_deopt_site,
        vec![(9, 0), (19, 1), (28, 2), (38, 3)]
    );
    assert_eq!(
        executable_emission.branch_site_to_helper_args,
        vec![
            (9, 0, 1, u16::MAX - 1024),
            (19, 1, 1, u16::MAX - 1023),
            (28, 2, 3, u16::MAX - 1022),
            (38, 3, 3, u16::MAX - 1021)
        ]
    );
    assert!(executable_emission.consumes_expression_framebase_consumer);
    assert!(executable_emission.emits_no_write_prewrite_arm);
    assert!(executable_emission.emits_after_write_postwrite_arm);
    assert!(executable_emission.all_branches_have_executable_dual_status_layout);
    assert!(executable_emission.generated_setprop_execution_still_withheld);

    let execution_admission =
        direct_object_field_rmw_expression_value_generated_setprop_execution_admission(
            &parsed, &segments, 7,
        )
        .expect("writebackRmw expression-valued writes should publish execution admission split");
    assert_eq!(
        execution_admission.first_missing,
        "direct-object-field-rmw-expression-value-named-writeback-deopt-contract"
    );
    assert_eq!(
        execution_admission.helper_name,
        "jit_setprop_on_object_post_write_status"
    );
    assert_eq!(execution_admission.branch_site_count, 4);
    assert!(execution_admission.executable_dual_status_layout_ready);
    assert!(execution_admission.generated_status_helper_available);
    assert!(execution_admission.named_writeback_deopt_contract_required);
    assert!(execution_admission.multiwrite_expression_value_row);
    assert!(execution_admission.raw_object_id_carrier_forbidden);
    assert!(execution_admission.admission_candidate);
    assert!(!execution_admission.admission_ready);
    assert!(execution_admission.generated_setprop_execution_still_withheld);

    let named_writeback = direct_object_field_rmw_expression_value_named_writeback_deopt_contract(
        &parsed, &segments, 7,
    )
    .expect("writebackRmw expression-valued writes should publish named writeback/deopt contract");
    assert_eq!(
        named_writeback.first_missing,
        "direct-object-field-rmw-expression-value-function-tier-refusal-relaxation"
    );
    assert_eq!(
        named_writeback.helper_name,
        "jit_setprop_on_object_post_write_status"
    );
    assert_eq!(named_writeback.branch_site_count, 4);
    assert_eq!(
        named_writeback.write_site_to_receiver_prop,
        vec![(9, 1, 66), (19, 1, 67), (28, 3, 66), (38, 3, 67)]
    );
    assert_eq!(
        named_writeback.branch_site_to_no_write_resume_pc,
        vec![(9, 81), (19, 107), (28, 219), (38, 245)]
    );
    assert_eq!(
        named_writeback.branch_site_to_after_write_resume_pc,
        vec![(9, 84), (19, 110), (28, 222), (38, 248)]
    );
    assert_eq!(
        named_writeback.branch_site_to_postwrite_deopt_site,
        vec![(9, 0), (19, 1), (28, 2), (38, 3)]
    );
    assert_eq!(
        named_writeback.branch_site_to_helper_args,
        vec![
            (9, 0, 1, u16::MAX - 1024),
            (19, 1, 1, u16::MAX - 1023),
            (28, 2, 3, u16::MAX - 1022),
            (38, 3, 3, u16::MAX - 1021)
        ]
    );
    assert!(named_writeback.all_named_writes_have_deopt_contract);
    assert!(named_writeback.no_duplicate_side_effect_sites);
    assert!(named_writeback.raw_object_id_carrier_forbidden);
    assert!(named_writeback.contract_publishable);
    assert!(named_writeback.generated_setprop_execution_still_withheld);
}

#[test]
fn direct_object_field_rmw_expression_value_postwrite_bridge_names_synthetic_value_lane() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(3)),
        (22, ParsedOp::GetPropOnObject(71)),
        (25, ParsedOp::LoadLocal(12)),
        (28, ParsedOp::Add),
        (29, ParsedOp::SetPropOnObject(72)),
        (32, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let contract = direct_object_field_rmw_expression_value_postwrite_local_bridge_contract(
        &parsed, &segments,
    )
    .expect("expression-valued write should bridge to a postwrite value lane");
    assert_eq!(contract.bridged_write_site_count, 1);
    assert_eq!(
        contract.branch_site_to_receiver_value_prop,
        vec![(7, 3, u16::MAX - 1024, 72)]
    );
    assert_eq!(
        contract.branch_site_to_expression_payload_slot,
        vec![(7, 0)]
    );
    assert!(contract.all_expression_writes_have_postwrite_value_lane);
    assert!(contract.requires_post_write_deopt_site_publication_reentry);
    assert!(contract.executable_branch_emission_withheld);

    let summary = direct_object_field_rmw_expression_value_postwrite_local_bridge_contract_summary(
        &parsed, &segments,
    );
    assert!(summary.contains("bridged_write_site_count=1"), "{summary}");
    assert!(
        summary.contains("requires_post_write_deopt_site_publication_reentry=true"),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_expression_value_postwrite_reentry_publishes_deopt_site() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(3)),
        (22, ParsedOp::GetPropOnObject(71)),
        (25, ParsedOp::LoadLocal(12)),
        (28, ParsedOp::Add),
        (29, ParsedOp::SetPropOnObject(72)),
        (32, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let contract = direct_object_field_rmw_expression_value_postwrite_deopt_publication_reentry(
        &parsed, &segments,
    )
    .expect("bridged expression write should publish postwrite deopt reentry");
    assert_eq!(contract.deopt_site_count, 1);
    assert_eq!(contract.resume_pcs, vec![32]);
    assert_eq!(contract.live_local_slots, vec![vec![3, u16::MAX - 1024]]);
    assert_eq!(contract.write_site_to_deopt_site, vec![(7, 0)]);
    assert_eq!(
        contract.branch_site_to_expression_payload_slot,
        vec![(7, 0)]
    );
    assert!(contract.all_bridged_writes_publish_postwrite_deopt_site);
    assert!(contract.requires_generated_branch_consumption_reentry);
    assert!(contract.executable_branch_emission_withheld);

    let summary =
        direct_object_field_rmw_expression_value_postwrite_deopt_publication_reentry_summary(
            &parsed, &segments,
        );
    assert!(summary.contains("deopt_site_count=1"), "{summary}");
    assert!(summary.contains("resume_pcs=[32]"), "{summary}");
    assert!(
        summary.contains("requires_generated_branch_consumption_reentry=true"),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_expression_value_generated_branch_consumption_reenters_site_map() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(3)),
        (22, ParsedOp::GetPropOnObject(71)),
        (25, ParsedOp::LoadLocal(12)),
        (28, ParsedOp::Add),
        (29, ParsedOp::SetPropOnObject(72)),
        (32, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let consumption =
        direct_object_field_rmw_expression_value_generated_branch_consumption_reentry(
            &parsed, &segments,
        )
        .expect("expression-valued postwrite publication should reenter branch consumption");
    assert_eq!(
        consumption.first_missing,
        "direct-object-field-rmw-expression-value-executable-deopt-table-reentry"
    );
    assert_eq!(
        consumption.branch_site_to_post_write_deopt_site,
        vec![(7, 0)]
    );
    assert_eq!(consumption.branch_site_to_resume_pc, vec![(7, 32)]);
    assert_eq!(
        consumption.branch_site_to_live_local_slots,
        vec![(7, vec![3, u16::MAX - 1024])]
    );
    assert!(consumption.all_multiwrite_setprops_have_post_write_site);
    assert!(consumption.executable_emission_withheld);

    let summary =
        direct_object_field_rmw_expression_value_generated_branch_consumption_reentry_summary(
            &parsed, &segments,
        );
    assert!(
        summary.contains("branch_site_to_post_write_deopt_site=[(7, 0)]"),
        "{summary}"
    );
    assert!(
        summary.contains("all_expression_setprops_have_post_write_site=true"),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_expression_value_executable_deopt_table_reentry_materializes_rows() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(3)),
        (22, ParsedOp::GetPropOnObject(71)),
        (25, ParsedOp::LoadLocal(12)),
        (28, ParsedOp::Add),
        (29, ParsedOp::SetPropOnObject(72)),
        (32, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let table =
        direct_object_field_rmw_expression_value_executable_deopt_table_reentry(&parsed, &segments)
            .expect("expression-valued branch consumer should publish executable deopt rows");
    assert_eq!(
        table.first_missing,
        "direct-object-field-rmw-expression-value-trip-helper-lane-consumption-reentry"
    );
    assert_eq!(table.deopt_site_count, 1);
    assert_eq!(table.resume_pcs, vec![32]);
    assert_eq!(
        table.live_local_tables,
        vec![vec![
            crate::deopt::DeoptLiveLocal {
                interp_slot: 3,
                jit_location: crate::deopt::JitLocation::Register(0),
            },
            crate::deopt::DeoptLiveLocal {
                interp_slot: u16::MAX - 1024,
                jit_location: crate::deopt::JitLocation::Register(1),
            },
        ]]
    );
    assert_eq!(
        table.helper_id,
        crate::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT
    );
    assert!(table.table_materialized_but_unregistered);
    assert!(table.requires_trip_helper_lane_consumption);

    let summary = direct_object_field_rmw_expression_value_executable_deopt_table_reentry_summary(
        &parsed, &segments,
    );
    assert!(summary.contains("deopt_site_count=1"), "{summary}");
    assert!(summary.contains("resume_pcs=[32]"), "{summary}");
    assert!(summary.contains("helper_id=86018"), "{summary}");
}

#[test]
fn direct_object_field_rmw_expression_value_trip_helper_reentry_consumes_synthetic_lane() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(3)),
        (22, ParsedOp::GetPropOnObject(71)),
        (25, ParsedOp::LoadLocal(12)),
        (28, ParsedOp::Add),
        (29, ParsedOp::SetPropOnObject(72)),
        (32, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let consumption =
        direct_object_field_rmw_expression_value_trip_helper_lane_consumption_reentry(
            &parsed, &segments,
        )
        .expect("expression-valued deopt table should map to helper ABI lanes");
    assert_eq!(
        consumption.first_missing,
        "direct-object-field-rmw-expression-value-post-write-status-helper-commit-order-reentry"
    );
    assert_eq!(consumption.helper_name, "deopt_trip");
    assert_eq!(consumption.helper_arg_count, 5);
    assert_eq!(consumption.site_id_arg_index, 0);
    assert_eq!(consumption.receiver_arg_index, 1);
    assert_eq!(consumption.value_arg_index, 2);
    assert_eq!(consumption.receiver_lane_kind, "i64-object-id");
    assert_eq!(consumption.value_lane_kind, "f64-bits-expression-payload");
    assert_eq!(
        consumption.branch_site_to_helper_args,
        vec![(7, 0, 3, u16::MAX - 1024)]
    );
    assert!(consumption.requires_executable_branch_emission);

    let summary =
        direct_object_field_rmw_expression_value_trip_helper_lane_consumption_reentry_summary(
            &parsed, &segments,
        );
    assert!(
        summary.contains("value_lane_kind=f64-bits-expression-payload"),
        "{summary}"
    );
    assert!(
        summary.contains("branch_site_to_helper_args=[(7, 0, 3, 64511)]"),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_expression_value_status_helper_commit_order_reentry_routes_lattice() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(3)),
        (22, ParsedOp::GetPropOnObject(71)),
        (25, ParsedOp::LoadLocal(12)),
        (28, ParsedOp::Add),
        (29, ParsedOp::SetPropOnObject(72)),
        (32, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let contract = direct_object_field_rmw_expression_value_status_helper_commit_order_reentry(
        &parsed, &segments,
    )
    .expect("expression-valued helper lane must route status commit ordering");
    assert_eq!(
        contract.first_missing,
        "direct-object-field-rmw-expression-value-post-write-status-lattice-reentry"
    );
    assert_eq!(
        contract.existing_status_helper_name,
        "jit_setprop_on_object_status"
    );
    assert_eq!(
        contract.existing_status_helper_failure_order,
        "mixed:nonfinite-prewrite-miss/finite-attempted-write-miss"
    );
    assert!(contract.finite_attempted_write_lane);
    assert!(contract.nonfinite_prewrite_miss_lane);
    assert!(contract.post_write_resume_requires_committed_write);
    assert!(contract.requires_post_write_status_helper);
    assert!(contract.executable_branch_emission_withheld);

    let summary =
        direct_object_field_rmw_expression_value_status_helper_commit_order_reentry_summary(
            &parsed, &segments,
        );
    assert!(
        summary.contains("existing_status_helper_name=jit_setprop_on_object_status"),
        "{summary}"
    );
    assert!(
        summary.contains("requires_post_write_status_helper=true"),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_expression_value_status_lattice_reentry_names_three_way_helper() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(3)),
        (22, ParsedOp::GetPropOnObject(71)),
        (25, ParsedOp::LoadLocal(12)),
        (28, ParsedOp::Add),
        (29, ParsedOp::SetPropOnObject(72)),
        (32, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let requirement =
        direct_object_field_rmw_expression_value_status_lattice_reentry(&parsed, &segments)
            .expect("expression-valued postwrite status should require three-way lattice");
    assert_eq!(
        requirement.first_missing,
        "direct-object-field-rmw-expression-value-status-branch-consumption-reentry"
    );
    assert_eq!(
        requirement.required_helper_name,
        "jit_setprop_on_object_post_write_status"
    );
    assert_eq!(
        requirement.required_status_lattice,
        "ok/no-write-miss/after-write-miss"
    );
    assert!(requirement.required_helper_available);
    assert_eq!(
        requirement.existing_helper_name,
        "jit_setprop_on_object_status"
    );
    assert_eq!(requirement.existing_status_lattice, "ok/miss");
    assert!(requirement.no_write_miss_must_resume_prewrite);
    assert!(requirement.after_write_miss_must_resume_postwrite);
    assert!(requirement.nonfinite_value_is_no_write_miss);
    assert!(requirement.finite_helper_deopt_can_be_after_write_miss);
    assert!(requirement.executable_branch_emission_withheld);

    let summary =
        direct_object_field_rmw_expression_value_status_lattice_reentry_summary(&parsed, &segments);
    assert!(
        summary.contains("required_helper_name=jit_setprop_on_object_post_write_status"),
        "{summary}"
    );
    assert!(
        summary.contains("required_status_lattice=ok/no-write-miss/after-write-miss"),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_expression_value_status_branch_consumption_reentry_maps_dual_resume() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(3)),
        (22, ParsedOp::GetPropOnObject(71)),
        (25, ParsedOp::LoadLocal(12)),
        (28, ParsedOp::Add),
        (29, ParsedOp::SetPropOnObject(72)),
        (32, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let consumption = direct_object_field_rmw_expression_value_status_branch_consumption_reentry(
        &parsed, &segments,
    )
    .expect("expression-valued three-way status should map dual resume branches");
    assert_eq!(
        consumption.first_missing,
        "direct-object-field-rmw-expression-value-dual-status-branch-emission-reentry"
    );
    assert_eq!(
        consumption.helper_name,
        "jit_setprop_on_object_post_write_status"
    );
    assert_eq!(
        consumption.ok_status,
        crate::deopt::JIT_SETPROP_POST_WRITE_STATUS_OK
    );
    assert_eq!(
        consumption.no_write_miss_status,
        crate::deopt::JIT_SETPROP_POST_WRITE_STATUS_NO_WRITE_MISS
    );
    assert_eq!(
        consumption.after_write_miss_status,
        crate::deopt::JIT_SETPROP_POST_WRITE_STATUS_AFTER_WRITE_MISS
    );
    assert_eq!(consumption.branch_site_to_no_write_resume_pc, vec![(7, 29)]);
    assert_eq!(
        consumption.branch_site_to_after_write_resume_pc,
        vec![(7, 32)]
    );
    assert_eq!(
        consumption.branch_site_to_post_write_deopt_site,
        vec![(7, 0)]
    );
    assert_eq!(
        consumption.branch_site_to_prewrite_helper_args,
        vec![(7, 0, 3, 64511)]
    );
    assert!(consumption.all_branches_have_dual_resume);
    assert!(consumption.requires_dual_status_branch_emission);
    assert!(consumption.executable_branch_emission_withheld);

    let summary =
        direct_object_field_rmw_expression_value_status_branch_consumption_reentry_summary(
            &parsed, &segments,
        );
    assert!(
        summary.contains("helper_name=jit_setprop_on_object_post_write_status"),
        "{summary}"
    );
    assert!(
        summary.contains("branch_site_to_prewrite_helper_args=[(7, 0, 3, 64511)]"),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_expression_value_dual_status_branch_emission_reentry_requires_priority()
{
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(3)),
        (22, ParsedOp::GetPropOnObject(71)),
        (25, ParsedOp::LoadLocal(12)),
        (28, ParsedOp::Add),
        (29, ParsedOp::SetPropOnObject(72)),
        (32, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let gate = direct_object_field_rmw_expression_value_dual_status_branch_emission_reentry(
        &parsed, &segments,
    )
    .expect("complete expression dual-status map should surface an emission priority gate");
    assert_eq!(
        gate.first_missing,
        "direct-object-field-rmw-expression-value-dual-status-branch-lowering-priority-reentry"
    );
    assert_eq!(gate.helper_name, "jit_setprop_on_object_post_write_status");
    assert_eq!(gate.branch_site_count, 1);
    assert!(gate.lowering_must_precede_prewrite_arm);
    assert!(gate.no_write_lane_requires_prewrite_deopt_site);
    assert!(gate.after_write_lane_requires_postwrite_deopt_site);
    assert!(gate.all_branches_have_dual_resume);
    assert!(gate.executable_branch_emission_withheld);

    let summary =
        direct_object_field_rmw_expression_value_dual_status_branch_emission_reentry_summary(
            &parsed, &segments,
        );
    assert!(
        summary.contains(
            "first_missing=direct-object-field-rmw-expression-value-dual-status-branch-lowering-priority-reentry"
        ),
        "{summary}"
    );
    assert!(
        summary.contains("lowering_must_precede_prewrite_arm=true"),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_expression_value_dual_status_branch_lowering_priority_reentry_routes_framebase(
) {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(3)),
        (22, ParsedOp::GetPropOnObject(71)),
        (25, ParsedOp::LoadLocal(12)),
        (28, ParsedOp::Add),
        (29, ParsedOp::SetPropOnObject(72)),
        (32, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let priority =
        direct_object_field_rmw_expression_value_dual_status_branch_lowering_priority_reentry(
            &parsed, &segments,
        )
        .expect("expression dual-status gate should route frame-base deopt publication");
    assert_eq!(
        priority.first_missing,
        "direct-object-field-rmw-expression-value-framebase-deopt-publication-reentry"
    );
    assert_eq!(
        priority.helper_name,
        "jit_setprop_on_object_post_write_status"
    );
    assert_eq!(priority.branch_site_count, 1);
    assert!(priority.lowering_must_precede_prewrite_arm);
    assert!(priority.expression_prewrite_frame_base_required);
    assert!(priority.expression_postwrite_full_resume_required);
    assert!(priority.expression_deopt_site_ids_required);
    assert!(priority.shared_local_valued_lowering_arm_available);
    assert!(priority.executable_branch_emission_withheld);

    let summary =
        direct_object_field_rmw_expression_value_dual_status_branch_lowering_priority_reentry_summary(
            &parsed, &segments,
        );
    assert!(
        summary.contains("expression_prewrite_frame_base_required=true"),
        "{summary}"
    );
    assert!(
        summary.contains("expression_postwrite_full_resume_required=true"),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_expression_value_framebase_deopt_publication_reentry_maps_sites() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(3)),
        (22, ParsedOp::GetPropOnObject(71)),
        (25, ParsedOp::LoadLocal(12)),
        (28, ParsedOp::Add),
        (29, ParsedOp::SetPropOnObject(72)),
        (32, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let publication = direct_object_field_rmw_expression_value_framebase_deopt_publication_reentry(
        &parsed, &segments, 64_512,
    )
    .expect("expression branch should publish frame-base deopt rows");
    assert_eq!(
        publication.first_missing,
        "direct-object-field-rmw-expression-value-framebase-deopt-lowering-consumer-reentry"
    );
    assert_eq!(publication.branch_site_to_prewrite_resume_pc, vec![(7, 29)]);
    assert_eq!(
        publication.branch_site_to_postwrite_resume_pc,
        vec![(7, 32)]
    );
    assert_eq!(
        publication.branch_site_to_postwrite_deopt_site,
        vec![(7, 0)]
    );
    assert_eq!(
        publication.branch_site_to_helper_args,
        vec![(7, 0, 3, 64511)]
    );
    assert_eq!(
        publication.branch_site_to_prewrite_live_local_slots.len(),
        1
    );
    assert_eq!(
        publication.branch_site_to_postwrite_live_local_slots.len(),
        1
    );
    assert!(publication.prewrite_frame_base_required);
    assert!(publication.postwrite_frame_base_required);
    assert!(publication.deopt_site_rows_publishable);
    assert!(publication.executable_branch_emission_withheld);

    let summary =
        direct_object_field_rmw_expression_value_framebase_deopt_publication_reentry_summary(
            &parsed, &segments, 64_512,
        );
    assert!(
        summary.contains("deopt_site_rows_publishable=true"),
        "{summary}"
    );
    assert!(
        summary.contains("branch_site_to_helper_args=[(7, 0, 3, 64511)]"),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_expression_value_framebase_deopt_lowering_consumer_reentry_maps_sites() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(3)),
        (22, ParsedOp::GetPropOnObject(71)),
        (25, ParsedOp::LoadLocal(12)),
        (28, ParsedOp::Add),
        (29, ParsedOp::SetPropOnObject(72)),
        (32, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let consumer =
        direct_object_field_rmw_expression_value_framebase_deopt_lowering_consumer_reentry(
            &parsed, &segments, 64_512,
        )
        .expect("expression publication should be consumable by lowering");
    assert_eq!(
        consumer.first_missing,
        "direct-object-field-rmw-expression-value-executable-dual-status-branch-emission-reentry"
    );
    assert_eq!(
        consumer.helper_name,
        "jit_setprop_on_object_post_write_status"
    );
    assert_eq!(consumer.branch_site_count, 1);
    assert_eq!(consumer.branch_site_to_prewrite_resume_pc, vec![(7, 29)]);
    assert_eq!(consumer.branch_site_to_postwrite_resume_pc, vec![(7, 32)]);
    assert_eq!(consumer.branch_site_to_postwrite_deopt_site, vec![(7, 0)]);
    assert_eq!(consumer.branch_site_to_helper_args, vec![(7, 0, 3, 64511)]);
    assert!(consumer.consumes_expression_publication);
    assert!(consumer.substitutes_prewrite_frame_base_contract);
    assert!(consumer.substitutes_postwrite_frame_base_contract);
    assert!(consumer.lowering_consumer_publishable);
    assert!(consumer.executable_branch_emission_withheld);

    let summary =
        direct_object_field_rmw_expression_value_framebase_deopt_lowering_consumer_reentry_summary(
            &parsed, &segments, 64_512,
        );
    assert!(
        summary.contains("lowering_consumer_publishable=true"),
        "{summary}"
    );
    assert!(
        summary.contains("substitutes_postwrite_frame_base_contract=true"),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_post_write_deopt_site_publication_maps_write_lanes() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
        (28, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let publication = direct_object_field_rmw_post_write_deopt_site_publication(&parsed, &segments)
        .expect("multi-write post-write sites publish deopt coordinates");

    assert_eq!(
        publication.first_missing,
        "direct-object-field-rmw-post-write-generated-branch-consumption"
    );
    assert_eq!(publication.deopt_site_count, 2);
    assert_eq!(publication.resume_pcs, vec![19, 28]);
    assert_eq!(publication.live_local_slots, vec![vec![3, 12], vec![5, 14]]);
    assert_eq!(publication.write_site_to_deopt_site, vec![(2, 0), (5, 1)]);
    assert!(publication.requires_generated_branch_consumption);

    let summary =
        direct_object_field_rmw_post_write_deopt_site_publication_summary(&parsed, &segments);
    assert!(summary.contains("resume_pcs=[19, 28]"), "{summary}");
    assert!(
        summary.contains("live_local_slots=[[3, 12], [5, 14]]"),
        "{summary}"
    );
    assert!(
        summary.contains("write_site_to_deopt_site=[(2, 0), (5, 1)]"),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_post_write_generated_branch_consumption_maps_sites() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
        (28, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let consumption =
        direct_object_field_rmw_post_write_generated_branch_consumption(&parsed, &segments)
            .expect("multi-write sites map to post-write branch targets");

    assert_eq!(
        consumption.first_missing,
        "direct-object-field-rmw-post-write-executable-deopt-table"
    );
    assert_eq!(
        consumption.branch_site_to_post_write_deopt_site,
        vec![(2, 0), (5, 1)]
    );
    assert_eq!(consumption.branch_site_to_resume_pc, vec![(2, 19), (5, 28)]);
    assert_eq!(
        consumption.branch_site_to_live_local_slots,
        vec![(2, vec![3, 12]), (5, vec![5, 14])]
    );
    assert!(consumption.all_multiwrite_setprops_have_post_write_site);
    assert!(consumption.executable_emission_withheld);

    let summary =
        direct_object_field_rmw_post_write_generated_branch_consumption_summary(&parsed, &segments);
    assert!(
        summary.contains("branch_site_to_post_write_deopt_site=[(2, 0), (5, 1)]"),
        "{summary}"
    );
    assert!(
        summary.contains("branch_site_to_resume_pc=[(2, 19), (5, 28)]"),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_post_write_executable_deopt_table_materializes_rows() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
        (28, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let table = direct_object_field_rmw_post_write_executable_deopt_table(&parsed, &segments)
        .expect("post-write branch consumption publishes executable deopt rows");

    assert_eq!(
        table.first_missing,
        "direct-object-field-rmw-post-write-trip-helper-lane-consumption"
    );
    assert_eq!(table.deopt_site_count, 2);
    assert_eq!(table.resume_pcs, vec![19, 28]);
    assert_eq!(
        table.live_local_tables,
        vec![
            vec![
                crate::deopt::DeoptLiveLocal {
                    interp_slot: 3,
                    jit_location: crate::deopt::JitLocation::Register(0),
                },
                crate::deopt::DeoptLiveLocal {
                    interp_slot: 12,
                    jit_location: crate::deopt::JitLocation::Register(1),
                },
            ],
            vec![
                crate::deopt::DeoptLiveLocal {
                    interp_slot: 5,
                    jit_location: crate::deopt::JitLocation::Register(0),
                },
                crate::deopt::DeoptLiveLocal {
                    interp_slot: 14,
                    jit_location: crate::deopt::JitLocation::Register(1),
                },
            ],
        ]
    );
    assert_eq!(
        table.helper_id,
        crate::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT
    );
    assert!(table.table_materialized_but_unregistered);
    assert!(table.requires_trip_helper_lane_consumption);

    let summary =
        direct_object_field_rmw_post_write_executable_deopt_table_summary(&parsed, &segments);
    assert!(summary.contains("resume_pcs=[19, 28]"), "{summary}");
    assert!(summary.contains("helper_id=86018"), "{summary}");
}

#[test]
fn direct_object_field_rmw_post_write_executable_deopt_table_snaps_operand_resume_pc() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
        (28, ParsedOp::Return),
    ];

    assert_eq!(
        canonical_deopt_resume_pc(&parsed, 17),
        19,
        "operand-interior resume PCs must publish the next bytecode boundary"
    );
    assert_eq!(
        canonical_deopt_resume_pc(&parsed, 19),
        19,
        "valid resume PCs are already canonical"
    );
}

#[test]
fn deopt_site_resume_pcs_snap_to_raw_bytecode_boundaries() {
    let bytecode = vec![
        Op::PushThis as u8,
        Op::Dup as u8,
        Op::GetProp as u8,
        7,
        0,
        Op::Return as u8,
    ];
    let mut sites = vec![crate::deopt::DeoptSite {
        reason: crate::deopt::DeoptReason::RuntimeHelperBailout { helper_id: 7 },
        resume_pc: 3,
        live_locals: Vec::new(),
        stack_depth: 0,
        stack_slots: Vec::new(),
    }];

    canonicalize_deopt_site_resume_pcs_to_bytecode(&mut sites, &bytecode);

    assert_eq!(
        sites[0].resume_pc, 5,
        "raw bytecode operand-interior resume PCs publish the next instruction boundary"
    );
}

#[test]
fn direct_object_field_rmw_post_write_trip_helper_consumes_receiver_value_lanes() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
        (28, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let consumption =
        direct_object_field_rmw_post_write_trip_helper_lane_consumption(&parsed, &segments)
            .expect("post-write executable table maps to deopt_trip ABI lanes");

    assert_eq!(
        consumption.first_missing,
        "direct-object-field-rmw-post-write-executable-branch-emission"
    );
    assert_eq!(consumption.helper_name, "deopt_trip");
    assert_eq!(consumption.helper_arg_count, 5);
    assert_eq!(consumption.site_id_arg_index, 0);
    assert_eq!(consumption.receiver_arg_index, 1);
    assert_eq!(consumption.value_arg_index, 2);
    assert_eq!(consumption.receiver_lane_kind, "i64-object-id");
    assert_eq!(consumption.value_lane_kind, "f64-bits");
    assert_eq!(
        consumption.branch_site_to_helper_args,
        vec![(2, 0, 3, 12), (5, 1, 5, 14)]
    );
    assert!(consumption.requires_executable_branch_emission);

    let summary =
        direct_object_field_rmw_post_write_trip_helper_lane_consumption_summary(&parsed, &segments);
    assert!(summary.contains("helper_name=deopt_trip"), "{summary}");
    assert!(summary.contains("value_lane_kind=f64-bits"), "{summary}");
    assert!(
        summary.contains("branch_site_to_helper_args=[(2, 0, 3, 12), (5, 1, 5, 14)]"),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_post_write_status_helper_commit_order_withholds_emission() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
        (28, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let contract =
        direct_object_field_rmw_post_write_status_helper_commit_order(&parsed, &segments)
            .expect("post-write branch emission must prove helper commit ordering");

    assert_eq!(
        contract.first_missing,
        "direct-object-field-rmw-post-write-status-helper-commit-order"
    );
    assert_eq!(
        contract.existing_status_helper_name,
        "jit_setprop_on_object_status"
    );
    assert_eq!(
        contract.existing_status_helper_failure_order,
        "mixed:nonfinite-prewrite-miss/finite-attempted-write-miss"
    );
    assert!(contract.finite_attempted_write_lane);
    assert!(contract.nonfinite_prewrite_miss_lane);
    assert!(contract.post_write_resume_requires_committed_write);
    assert!(contract.requires_post_write_status_helper);
    assert!(contract.executable_branch_emission_withheld);

    let summary =
        direct_object_field_rmw_post_write_status_helper_commit_order_summary(&parsed, &segments);
    assert!(
        summary.contains("existing_status_helper_failure_order=mixed:nonfinite-prewrite-miss/finite-attempted-write-miss"),
        "{summary}"
    );
    assert!(
        summary.contains("finite_attempted_write_lane=true"),
        "{summary}"
    );
    assert!(
        summary.contains("nonfinite_prewrite_miss_lane=true"),
        "{summary}"
    );
    assert!(
        summary.contains("executable_branch_emission_withheld=true"),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_post_write_executable_branch_blocker_routes_status_helper() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
        (28, ParsedOp::CallObjectMethod0ObjRet { prop_idx: 4 }),
        (31, ParsedOp::LoadLocal(29)),
        (34, ParsedOp::LoadLocal(31)),
        (37, ParsedOp::SetPropOnObject(66)),
        (40, ParsedOp::LoadLocal(29)),
        (43, ParsedOp::LoadLocal(33)),
        (46, ParsedOp::SetPropOnObject(67)),
        (49, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let blocker =
        direct_object_field_rmw_post_write_executable_branch_emission_blocker(&parsed, &segments)
            .expect("post-write branch emission should name the status helper legality blocker");

    assert_eq!(
        blocker.first_missing,
        "direct-object-field-rmw-post-write-status-helper-commit-order"
    );
    assert_eq!(
        blocker.next_pipeline,
        "P-LEJIT-OBJECT-FIELD-RMW-ITERATION-SUFFIX-WRITEBACK-CONTROL-2026-09-02"
    );
    assert_eq!(blocker.post_write_site_count, 4);
    assert_eq!(
        blocker.existing_status_helper_name,
        "jit_setprop_on_object_status"
    );
    assert_eq!(
        blocker.existing_status_helper_failure_order,
        "mixed:nonfinite-prewrite-miss/finite-attempted-write-miss"
    );
    assert!(blocker.finite_attempted_write_lane);
    assert!(blocker.nonfinite_prewrite_miss_lane);
    assert!(blocker.post_write_resume_requires_committed_write);
    assert!(!blocker.existing_status_helper_can_legally_post_write_resume_all_misses);
    assert!(blocker.requires_post_write_status_helper);
    assert!(blocker.executable_branch_emission_withheld);

    let summary = direct_object_field_rmw_post_write_executable_branch_emission_blocker_summary(
        &parsed, &segments,
    );
    assert!(summary.contains("post_write_site_count=4"), "{summary}");
    assert!(
        summary.contains("existing_status_helper_can_legally_post_write_resume_all_misses=false"),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_post_write_status_lattice_requirement_names_three_way_helper() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
        (28, ParsedOp::CallObjectMethod0ObjRet { prop_idx: 4 }),
        (31, ParsedOp::LoadLocal(29)),
        (34, ParsedOp::LoadLocal(31)),
        (37, ParsedOp::SetPropOnObject(66)),
        (40, ParsedOp::LoadLocal(29)),
        (43, ParsedOp::LoadLocal(33)),
        (46, ParsedOp::SetPropOnObject(67)),
        (49, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let requirement =
        direct_object_field_rmw_post_write_status_lattice_requirement(&parsed, &segments)
            .expect("post-write object-field RMW must name the required status lattice");

    assert_eq!(
        requirement.first_missing,
        "direct-object-field-rmw-post-write-status-branch-consumption"
    );
    assert_eq!(
        requirement.next_pipeline,
        "P-LEJIT-OBJECT-FIELD-RMW-ITERATION-SUFFIX-WRITEBACK-CONTROL-2026-09-02"
    );
    assert_eq!(
        requirement.required_helper_name,
        "jit_setprop_on_object_post_write_status"
    );
    assert_eq!(
        requirement.required_status_lattice,
        "ok/no-write-miss/after-write-miss"
    );
    assert!(requirement.required_helper_available);
    assert_eq!(
        requirement.existing_helper_name,
        "jit_setprop_on_object_status"
    );
    assert_eq!(requirement.existing_status_lattice, "ok/miss");
    assert!(requirement.no_write_miss_must_resume_prewrite);
    assert!(requirement.after_write_miss_must_resume_postwrite);
    assert!(requirement.nonfinite_value_is_no_write_miss);
    assert!(requirement.finite_helper_deopt_can_be_after_write_miss);
    assert!(requirement.executable_branch_emission_withheld);

    let summary =
        direct_object_field_rmw_post_write_status_lattice_requirement_summary(&parsed, &segments);
    assert!(
        summary.contains("required_status_lattice=ok/no-write-miss/after-write-miss"),
        "{summary}"
    );
    assert!(
        summary.contains("required_helper_available=true"),
        "{summary}"
    );
    assert!(
        summary.contains("existing_status_lattice=ok/miss"),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_post_write_status_branch_consumption_maps_dual_resume() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
        (28, ParsedOp::CallObjectMethod0ObjRet { prop_idx: 4 }),
        (
            30,
            ParsedOp::ForOfFastNext {
                iter_slot: 27,
                bind_slot: 29,
                done_target: 120,
                next_iter_target: 31,
            },
        ),
        (31, ParsedOp::LoadLocal(29)),
        (34, ParsedOp::LoadLocal(31)),
        (37, ParsedOp::SetPropOnObject(66)),
        (40, ParsedOp::LoadLocal(29)),
        (43, ParsedOp::LoadLocal(33)),
        (46, ParsedOp::SetPropOnObject(67)),
        (49, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let consumption =
        direct_object_field_rmw_post_write_status_branch_consumption(&parsed, &segments)
            .expect("three-way post-write helper should map dual resume branches");

    assert_eq!(
        consumption.first_missing,
        "direct-object-field-rmw-dual-status-branch-emission"
    );
    assert_eq!(
        consumption.helper_name,
        "jit_setprop_on_object_post_write_status"
    );
    assert_eq!(
        consumption.ok_status,
        crate::deopt::JIT_SETPROP_POST_WRITE_STATUS_OK
    );
    assert_eq!(
        consumption.no_write_miss_status,
        crate::deopt::JIT_SETPROP_POST_WRITE_STATUS_NO_WRITE_MISS
    );
    assert_eq!(
        consumption.after_write_miss_status,
        crate::deopt::JIT_SETPROP_POST_WRITE_STATUS_AFTER_WRITE_MISS
    );
    assert_eq!(
        consumption.branch_site_to_no_write_resume_pc,
        vec![(2, 16), (5, 25), (10, 37), (13, 46)]
    );
    assert_eq!(
        consumption.branch_site_to_after_write_resume_pc,
        vec![(2, 19), (5, 28), (10, 40), (13, 49)]
    );
    assert_eq!(
        consumption.branch_site_to_post_write_deopt_site,
        vec![(2, 0), (5, 1), (10, 2), (13, 3)]
    );
    assert_eq!(
        consumption.branch_site_to_prewrite_helper_args,
        vec![
            (2, 0, 3, 12),
            (5, 1, 5, 14),
            (10, 2, 29, 31),
            (13, 3, 29, 33)
        ]
    );
    assert!(consumption.all_branches_have_dual_resume);
    assert!(consumption.requires_dual_status_branch_emission);
    assert!(consumption.executable_branch_emission_withheld);

    let summary =
        direct_object_field_rmw_post_write_status_branch_consumption_summary(&parsed, &segments);
    assert!(
        summary.contains("helper_name=jit_setprop_on_object_post_write_status"),
        "{summary}"
    );
    assert!(
        summary.contains("all_branches_have_dual_resume=true"),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_dual_status_branch_emission_gate_requires_priority() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
        (28, ParsedOp::CallObjectMethod0ObjRet { prop_idx: 4 }),
        (
            30,
            ParsedOp::ForOfFastNext {
                iter_slot: 27,
                bind_slot: 29,
                done_target: 120,
                next_iter_target: 31,
            },
        ),
        (31, ParsedOp::LoadLocal(29)),
        (34, ParsedOp::LoadLocal(31)),
        (37, ParsedOp::SetPropOnObject(66)),
        (40, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let gate = direct_object_field_rmw_dual_status_branch_emission_gate(&parsed, &segments)
        .expect("complete dual-status map should surface an emission priority gate");

    assert_eq!(
        gate.first_missing,
        "direct-object-field-rmw-dual-status-branch-lowering-priority"
    );
    assert_eq!(gate.helper_name, "jit_setprop_on_object_post_write_status");
    assert_eq!(gate.branch_site_count, 2);
    assert!(gate.lowering_must_precede_prewrite_arm);
    assert!(gate.no_write_lane_requires_prewrite_deopt_site);
    assert!(gate.after_write_lane_requires_postwrite_deopt_site);
    assert!(gate.all_branches_have_dual_resume);
    assert!(gate.executable_branch_emission_withheld);

    let summary =
        direct_object_field_rmw_dual_status_branch_emission_gate_summary(&parsed, &segments);
    assert!(
        summary.contains("lowering_must_precede_prewrite_arm=true"),
        "{summary}"
    );
    assert!(
        summary
            .contains("first_missing=direct-object-field-rmw-dual-status-branch-lowering-priority"),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_post_write_full_resume_state_publishes_required_frame_base_payload() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
        (28, ParsedOp::CallObjectMethod0ObjRet { prop_idx: 4 }),
        (
            30,
            ParsedOp::ForOfFastNext {
                iter_slot: 27,
                bind_slot: 29,
                done_target: 120,
                next_iter_target: 31,
            },
        ),
        (31, ParsedOp::LoadLocal(29)),
        (34, ParsedOp::LoadLocal(31)),
        (37, ParsedOp::SetPropOnObject(66)),
        (40, ParsedOp::LoadLocal(29)),
        (43, ParsedOp::LoadLocal(33)),
        (46, ParsedOp::SetPropOnObject(67)),
        (49, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let contract =
        direct_object_field_rmw_post_write_full_resume_state_contract(&parsed, &segments, 40)
            .expect("postwrite dual-status map should expose resume-state payload");

    assert_eq!(
        contract.first_missing,
        "direct-object-field-rmw-post-write-frame-base-emitter"
    );
    assert_eq!(
        contract.next_pipeline,
        "P-LEJIT-OBJECT-FIELD-RMW-POSTWRITE-FRAMEBASE-RESUME-STATE-2026-09-03"
    );
    assert_eq!(
        contract.branch_site_to_published_live_local_slots,
        contract.branch_site_to_required_live_local_slots
    );
    assert!(
        contract
            .branch_site_to_missing_live_local_slots
            .iter()
            .all(|(_, slots)| slots.is_empty()),
        "{contract:?}"
    );
    assert!(contract.all_post_write_sites_have_full_resume_state);
    assert!(contract.requires_frame_base_post_write_deopt);
    assert!(contract.executable_branch_emission_withheld);

    let summary = direct_object_field_rmw_post_write_full_resume_state_contract_summary(
        &parsed, &segments, 40,
    );
    assert!(
        summary.contains(
            "next_pipeline=P-LEJIT-OBJECT-FIELD-RMW-POSTWRITE-FRAMEBASE-RESUME-STATE-2026-09-03"
        ),
        "{summary}"
    );
    assert!(
        summary.contains("requires_frame_base_post_write_deopt=true"),
        "{summary}"
    );
    assert!(
        summary.contains("all_post_write_sites_have_full_resume_state=true"),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_post_write_frame_base_plan_and_site_preserve_zero_stack_resume() {
    let live_local_slots = vec![0, 1, 2, 3, 4, 5, 6, 7, 8, 10];
    let plan =
        direct_object_field_rmw_post_write_frame_base_deopt_plan(&live_local_slots, &[2, 4, 8, 10]);

    assert_eq!(plan.helper_name, "deopt_trip_with_frame_base");
    assert_eq!(plan.helper_arg_count, 10);
    assert_eq!(plan.register_local_slots, vec![0, 1, 2, 3, 4, 5, 6, 7]);
    assert_eq!(plan.memory_payload_local_slots, vec![8, 10]);
    assert!(plan.expression_payload_slots.is_empty());
    assert_eq!(plan.f64_bitcast_local_slots, vec![2, 4, 8, 10]);

    let site = direct_object_field_rmw_post_write_frame_base_deopt_site(49, &live_local_slots);
    assert!(matches!(
        site.reason,
        crate::deopt::DeoptReason::RuntimeHelperBailout { helper_id }
            if helper_id == crate::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT
    ));
    assert_eq!(site.resume_pc, 49);
    assert_eq!(site.stack_depth, 0);
    assert!(site.stack_slots.is_empty());
    assert_eq!(site.live_locals.len(), live_local_slots.len());
    assert_eq!(
        site.live_locals[8],
        crate::deopt::DeoptLiveLocal {
            interp_slot: 8,
            jit_location: crate::deopt::JitLocation::StackSlot(0),
        }
    );
    assert_eq!(
        site.live_locals[9],
        crate::deopt::DeoptLiveLocal {
            interp_slot: 10,
            jit_location: crate::deopt::JitLocation::StackSlot(8),
        }
    );
}

#[test]
fn direct_object_field_rmw_iterator_suffix_writeback_contract_names_resume_receiver() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
        (28, ParsedOp::CallObjectMethod0ObjRet { prop_idx: 4 }),
        (31, ParsedOp::LoadLocal(29)),
        (34, ParsedOp::LoadLocal(31)),
        (37, ParsedOp::SetPropOnObject(66)),
        (40, ParsedOp::LoadLocal(29)),
        (43, ParsedOp::LoadLocal(33)),
        (46, ParsedOp::SetPropOnObject(67)),
        (49, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let contract =
        direct_object_field_rmw_iterator_suffix_writeback_control_contract(&parsed, &segments)
            .expect("iterator-bearing multiwrite object-field RMW should publish suffix contract");

    assert_eq!(
        contract.first_missing,
        "direct-object-field-rmw-iterator-suffix-runtime-resume-consumer"
    );
    assert_eq!(
        contract.next_pipeline,
        "P-LEJIT-OBJECT-FIELD-RMW-ITERATION-SUFFIX-WRITEBACK-CONTROL-2026-09-02"
    );
    assert_eq!(contract.method_flow_site_count, 1);
    assert_eq!(contract.fastnext_site_count, 0);
    assert_eq!(contract.segment_count, 2);
    assert_eq!(contract.multiwrite_segment_count, 2);
    assert_eq!(contract.write_site_count, 4);
    assert_eq!(contract.post_write_branch_site_count, 4);
    assert_eq!(contract.post_write_helper_lane_count, 4);
    assert!(contract.all_write_sites_have_post_write_control);
    assert!(contract.requires_post_write_status_helper);
    assert!(contract.requires_runtime_resume_consumer);
    assert!(contract.executable_emission_withheld);
    assert!(
        !direct_object_field_rmw_mixed_domain_admission_allowed(&parsed, &segments, 40),
        "iterator-bearing object-field RMW must remain default-withheld until the runtime resume consumer is derived"
    );

    let summary = direct_object_field_rmw_iterator_suffix_writeback_control_contract_summary(
        &parsed, &segments,
    );
    assert!(
        summary.contains(
            "next_pipeline=P-LEJIT-OBJECT-FIELD-RMW-ITERATION-SUFFIX-WRITEBACK-CONTROL-2026-09-02"
        ),
        "{summary}"
    );
    assert!(
        summary.contains("all_write_sites_have_post_write_control=true"),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_generated_fast_arm_write_sequence_names_suffix_receiver() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
        (28, ParsedOp::CallObjectMethod0ObjRet { prop_idx: 4 }),
        (
            30,
            ParsedOp::ForOfFastNext {
                iter_slot: 27,
                bind_slot: 29,
                done_target: 120,
                next_iter_target: 31,
            },
        ),
        (31, ParsedOp::LoadLocal(29)),
        (34, ParsedOp::LoadLocal(31)),
        (37, ParsedOp::SetPropOnObject(66)),
        (40, ParsedOp::LoadLocal(29)),
        (43, ParsedOp::LoadLocal(33)),
        (46, ParsedOp::SetPropOnObject(67)),
        (49, ParsedOp::LoadLocal(29)),
        (52, ParsedOp::LoadLocal(35)),
        (55, ParsedOp::SetPropOnObject(68)),
        (58, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let contract = direct_object_field_rmw_generated_fast_arm_write_sequence_parity_contract(
        &parsed, &segments,
    )
    .expect("iterator suffix with generated RMW writes should route fast-arm parity");

    assert_eq!(
        contract.first_missing,
        "direct-object-field-rmw-generated-fast-arm-suffix-loop-continuation"
    );
    assert_eq!(
        contract.next_pipeline,
        "P-LEJIT-OBJECT-FIELD-RMW-GENERATED-FAST-ARM-WRITE-SEQUENCE-PARITY-2026-09-03"
    );
    assert_eq!(contract.method_flow_site_count, 1);
    assert_eq!(contract.fastnext_site_count, 1);
    assert_eq!(contract.suffix_setprop_static_count, 3);
    assert!(contract.forced_cached_entry_has_frame_base_postwrite_sites);
    assert_eq!(contract.observed_forced_call16_suffix_helper_writes, 1);
    assert_eq!(
        contract.expected_call16_suffix_helper_writes_for_five_bodies,
        15
    );
    assert_eq!(contract.observed_node_output, "nbody -0.169071691");
    assert_eq!(contract.observed_forced_output, "nbody -0.169029039");
    assert!(contract.default_admission_withheld);

    let summary = direct_object_field_rmw_generated_fast_arm_write_sequence_parity_contract_summary(
        &parsed, &segments,
    );
    assert!(
        summary.contains(
            "first_missing=direct-object-field-rmw-generated-fast-arm-suffix-loop-continuation"
        ),
        "{summary}"
    );
    assert!(
        summary.contains("observed_forced_call16_suffix_helper_writes=1"),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_compact_generated_emitter_spec_stays_default_withheld() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
        (28, ParsedOp::CallObjectMethod0ObjRet { prop_idx: 4 }),
        (
            30,
            ParsedOp::ForOfFastNext {
                iter_slot: 27,
                bind_slot: 29,
                done_target: 120,
                next_iter_target: 31,
            },
        ),
        (31, ParsedOp::LoadLocal(29)),
        (34, ParsedOp::LoadLocal(31)),
        (37, ParsedOp::SetPropOnObject(66)),
        (40, ParsedOp::LoadLocal(29)),
        (43, ParsedOp::LoadLocal(33)),
        (46, ParsedOp::SetPropOnObject(67)),
        (49, ParsedOp::LoadLocal(29)),
        (52, ParsedOp::LoadLocal(35)),
        (55, ParsedOp::SetPropOnObject(68)),
        (58, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let spec = direct_object_field_rmw_compact_generated_emitter_spec(&parsed, &segments)
        .expect("compact postwrite RMW suffix should publish generated emitter spec");

    assert_eq!(
        spec.first_missing,
        "direct-object-field-rmw-compact-generated-emitter-execution-probe"
    );
    assert_eq!(
        spec.next_pipeline,
        "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-EXECUTION-PROBE"
    );
    assert_eq!(spec.helper_name, "jit_setprop_numeric_post_write_status");
    assert_eq!(spec.branch_site_count, 5);
    assert_eq!(spec.compact_slot_count, 10);
    assert_eq!(spec.method_flow_site_count, 1);
    assert_eq!(spec.fastnext_site_count, 1);
    assert_eq!(spec.suffix_setprop_static_count, 3);
    assert!(spec.generated_emitter_available);
    assert!(!spec.write_sequence_parity_proven);
    assert!(spec.default_execution_withheld);

    let summary =
        direct_object_field_rmw_compact_generated_emitter_spec_summary(&parsed, &segments);
    assert!(
        summary.contains("generated_emitter_available=true"),
        "{summary}"
    );
    assert!(
        summary.contains("write_sequence_parity_proven=false"),
        "{summary}"
    );
    assert!(
        summary.contains("default_execution_withheld=true"),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_compact_generated_execution_probe_routes_suffix_loop_gap() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
        (28, ParsedOp::CallObjectMethod0ObjRet { prop_idx: 4 }),
        (
            30,
            ParsedOp::ForOfFastNext {
                iter_slot: 27,
                bind_slot: 29,
                done_target: 120,
                next_iter_target: 31,
            },
        ),
        (31, ParsedOp::LoadLocal(29)),
        (34, ParsedOp::LoadLocal(31)),
        (37, ParsedOp::SetPropOnObject(66)),
        (40, ParsedOp::LoadLocal(29)),
        (43, ParsedOp::LoadLocal(33)),
        (46, ParsedOp::SetPropOnObject(67)),
        (49, ParsedOp::LoadLocal(29)),
        (52, ParsedOp::LoadLocal(35)),
        (55, ParsedOp::SetPropOnObject(68)),
        (58, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let result =
        direct_object_field_rmw_compact_generated_execution_probe_result(&parsed, &segments)
            .expect("compact generated emitter should classify execution-probe parity");

    assert_eq!(
        result.first_missing,
        "direct-object-field-rmw-generated-fast-arm-suffix-loop-continuation"
    );
    assert_eq!(
        result.next_pipeline,
        "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-SUFFIX-LOOP-CONTINUATION"
    );
    assert_eq!(result.helper_name, "jit_setprop_numeric_post_write_status");
    assert_eq!(result.branch_site_count, 5);
    assert_eq!(result.suffix_setprop_static_count, 3);
    assert_eq!(result.observed_helper_writes, 1);
    assert_eq!(result.expected_helper_writes, 15);
    assert!(!result.helper_write_count_parity);
    assert_eq!(result.observed_node_output, "nbody -0.169071691");
    assert_eq!(result.observed_generated_output, "nbody -0.169029039");
    assert!(!result.output_parity);
    assert!(!result.generated_execution_parity_proven);
    assert!(result.default_execution_withheld);

    let summary = direct_object_field_rmw_compact_generated_execution_probe_result_summary(
        &parsed, &segments,
    );
    assert!(
        summary.contains("generated_execution_parity_proven=false"),
        "{summary}"
    );
    assert!(
        summary.contains("next_pipeline=P-LEJIT-GC-WRITEBACK-RMW-COMPACT-SUFFIX-LOOP-CONTINUATION"),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_compact_suffix_loop_continuation_routes_entry_descriptor_source() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
        (28, ParsedOp::CallObjectMethod0ObjRet { prop_idx: 4 }),
        (
            30,
            ParsedOp::ForOfFastNext {
                iter_slot: 27,
                bind_slot: 29,
                done_target: 120,
                next_iter_target: 31,
            },
        ),
        (31, ParsedOp::LoadLocal(29)),
        (34, ParsedOp::LoadLocal(31)),
        (37, ParsedOp::SetPropOnObject(66)),
        (40, ParsedOp::Pop),
        (41, ParsedOp::LoadLocal(29)),
        (44, ParsedOp::LoadLocal(33)),
        (47, ParsedOp::SetPropOnObject(67)),
        (50, ParsedOp::Pop),
        (51, ParsedOp::LoadLocal(29)),
        (54, ParsedOp::LoadLocal(35)),
        (57, ParsedOp::SetPropOnObject(68)),
        (60, ParsedOp::Pop),
        (61, ParsedOp::Jump(30)),
        (120, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let contract =
        direct_object_field_rmw_compact_suffix_loop_continuation_contract(&parsed, &segments)
            .expect("compact RMW suffix loop should publish continuation contract");

    assert_eq!(
        contract.first_missing,
        "direct-object-field-rmw-entry-descriptor-fact-source"
    );
    assert_eq!(
        contract.next_pipeline,
        "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-ENTRY-DESCRIPTOR-FACT-SOURCE"
    );
    assert_eq!(contract.fastnext_pc, 30);
    assert_eq!(contract.next_iter_target, 31);
    assert_eq!(contract.suffix_first_setprop_pc, 37);
    assert_eq!(contract.suffix_backedge_pc, 61);
    assert_eq!(contract.suffix_backedge_target, 30);
    assert_eq!(contract.suffix_setprop_static_count, 3);
    assert!(contract.suffix_loop_shape_ready);
    assert_eq!(contract.observed_helper_writes, 1);
    assert_eq!(contract.expected_helper_writes, 15);
    assert!(!contract.generated_execution_parity_proven);
    assert!(contract.default_execution_withheld);

    let summary = direct_object_field_rmw_compact_suffix_loop_continuation_contract_summary(
        &parsed, &segments,
    );
    assert!(
        summary.contains("suffix_loop_shape_ready=true"),
        "{summary}"
    );
    assert!(
        summary.contains(
            "next_pipeline=P-LEJIT-GC-WRITEBACK-RMW-COMPACT-ENTRY-DESCRIPTOR-FACT-SOURCE"
        ),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_compact_entry_descriptor_source_routes_own_segment_publisher() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
        (28, ParsedOp::CallObjectMethod0ObjRet { prop_idx: 4 }),
        (
            30,
            ParsedOp::ForOfFastNext {
                iter_slot: 27,
                bind_slot: 29,
                done_target: 120,
                next_iter_target: 31,
            },
        ),
        (31, ParsedOp::LoadLocal(29)),
        (34, ParsedOp::LoadLocal(31)),
        (37, ParsedOp::SetPropOnObject(66)),
        (40, ParsedOp::Pop),
        (41, ParsedOp::LoadLocal(29)),
        (44, ParsedOp::LoadLocal(33)),
        (47, ParsedOp::SetPropOnObject(67)),
        (50, ParsedOp::Pop),
        (51, ParsedOp::LoadLocal(29)),
        (54, ParsedOp::LoadLocal(35)),
        (57, ParsedOp::SetPropOnObject(68)),
        (60, ParsedOp::Pop),
        (61, ParsedOp::Jump(30)),
        (120, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let contract = direct_object_field_rmw_compact_entry_descriptor_fact_source_contract(
        &parsed, &segments, 0,
    )
    .expect("compact suffix RMW should publish entry descriptor fact-source contract");

    assert_eq!(
        contract.first_missing,
        "direct-object-field-rmw-loop-local-own-segment-runtime-publisher-consumption"
    );
    assert_eq!(
        contract.next_pipeline,
        "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-LOOP-LOCAL-OWN-SEGMENT-PUBLISHER"
    );
    assert_eq!(contract.own_segment_fact_count, 2);
    assert_eq!(contract.transported_descriptor_fact_count, 0);
    assert!(contract.suffix_loop_shape_ready);
    assert!(contract.suffix_forof_continuation_present);
    assert!(contract.entry_publisher_walks_own_segments);
    assert!(contract.existing_transported_descriptor_only_gap);
    assert!(contract.executable_emission_withheld);
    assert!(
        direct_object_field_rmw_compact_entry_descriptor_fact_source_contract(
            &parsed, &segments, 1,
        )
        .is_none()
    );

    let summary = direct_object_field_rmw_compact_entry_descriptor_fact_source_contract_summary(
        &parsed, &segments, 0,
    );
    assert!(summary.contains("own_segment_fact_count=2"), "{summary}");
    assert!(
        summary.contains(
            "next_pipeline=P-LEJIT-GC-WRITEBACK-RMW-COMPACT-LOOP-LOCAL-OWN-SEGMENT-PUBLISHER"
        ),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_compact_loop_local_own_segment_publisher_routes_body_consumer() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
        (28, ParsedOp::CallObjectMethod0ObjRet { prop_idx: 4 }),
        (
            30,
            ParsedOp::ForOfFastNext {
                iter_slot: 27,
                bind_slot: 29,
                done_target: 120,
                next_iter_target: 31,
            },
        ),
        (31, ParsedOp::LoadLocal(29)),
        (34, ParsedOp::LoadLocal(31)),
        (37, ParsedOp::SetPropOnObject(66)),
        (40, ParsedOp::Pop),
        (41, ParsedOp::LoadLocal(29)),
        (44, ParsedOp::LoadLocal(33)),
        (47, ParsedOp::SetPropOnObject(67)),
        (50, ParsedOp::Pop),
        (51, ParsedOp::LoadLocal(29)),
        (54, ParsedOp::LoadLocal(35)),
        (57, ParsedOp::SetPropOnObject(68)),
        (60, ParsedOp::Pop),
        (61, ParsedOp::Jump(30)),
        (120, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let contract = direct_object_field_rmw_compact_loop_local_own_segment_publisher_contract(
        &parsed, &segments, 0,
    )
    .expect("compact suffix RMW should publish loop-local own-segment facts");

    assert_eq!(
        contract.first_missing,
        "direct-object-field-rmw-compact-generated-suffix-body-own-segment-consumer"
    );
    assert_eq!(
        contract.next_pipeline,
        "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-OWN-SEGMENT-CONSUMER"
    );
    assert_eq!(contract.own_segment_fact_count, 2);
    assert_eq!(contract.transported_descriptor_fact_count, 0);
    assert!(contract.suffix_loop_shape_ready);
    assert!(contract.entry_publisher_walks_own_segments);
    assert!(contract.runtime_publisher_consumes_loop_local_own_segments);
    assert!(!contract.generated_suffix_body_consumes_own_segments);
    assert!(contract.executable_emission_withheld);
    assert_eq!(contract.own_segment_facts.len(), 2);
    assert_eq!(contract.own_segment_facts[0].segment_index, 0);
    assert_eq!(contract.own_segment_facts[0].first_pc, 16);
    assert_eq!(contract.own_segment_facts[0].last_pc, 25);
    assert_eq!(
        contract.own_segment_facts[0].write_receiver_slots,
        vec![3, 5]
    );
    assert_eq!(contract.own_segment_facts[0].write_prop_idxs, vec![70, 72]);
    assert_eq!(
        contract.own_segment_facts[0].write_value_local_slots,
        vec![12, 14]
    );
    assert_eq!(contract.own_segment_facts[1].segment_index, 2);
    assert_eq!(contract.own_segment_facts[1].first_pc, 37);
    assert_eq!(contract.own_segment_facts[1].last_pc, 57);
    assert_eq!(contract.own_segment_facts[1].write_receiver_slots, vec![29]);
    assert_eq!(
        contract.own_segment_facts[1].write_prop_idxs,
        vec![66, 67, 68]
    );
    assert_eq!(
        contract.own_segment_facts[1].write_value_local_slots,
        vec![31, 33, 35]
    );
    assert!(
        direct_object_field_rmw_compact_loop_local_own_segment_publisher_contract(
            &parsed, &segments, 1,
        )
        .is_none()
    );

    let summary = direct_object_field_rmw_compact_loop_local_own_segment_publisher_contract_summary(
        &parsed, &segments, 0,
    );
    assert!(
        summary.contains("runtime_publisher_consumes_loop_local_own_segments=true"),
        "{summary}"
    );
    assert!(
        summary.contains("generated_suffix_body_consumes_own_segments=false"),
        "{summary}"
    );
    assert!(
        summary.contains(
            "next_pipeline=P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-OWN-SEGMENT-CONSUMER"
        ),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_compact_generated_suffix_body_consumes_own_segment_fact() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
        (28, ParsedOp::CallObjectMethod0ObjRet { prop_idx: 4 }),
        (
            30,
            ParsedOp::ForOfFastNext {
                iter_slot: 27,
                bind_slot: 29,
                done_target: 120,
                next_iter_target: 31,
            },
        ),
        (31, ParsedOp::LoadLocal(29)),
        (34, ParsedOp::LoadLocal(31)),
        (37, ParsedOp::SetPropOnObject(66)),
        (40, ParsedOp::Pop),
        (41, ParsedOp::LoadLocal(29)),
        (44, ParsedOp::LoadLocal(33)),
        (47, ParsedOp::SetPropOnObject(67)),
        (50, ParsedOp::Pop),
        (51, ParsedOp::LoadLocal(29)),
        (54, ParsedOp::LoadLocal(35)),
        (57, ParsedOp::SetPropOnObject(68)),
        (60, ParsedOp::Pop),
        (61, ParsedOp::Jump(30)),
        (120, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let contract =
        direct_object_field_rmw_compact_generated_suffix_body_own_segment_consumer_contract(
            &parsed, &segments, 0,
        )
        .expect("compact generated suffix body should consume the suffix own-segment fact");

    assert_eq!(
        contract.first_missing,
        "direct-object-field-rmw-compact-generated-suffix-body-execution-parity"
    );
    assert_eq!(
        contract.next_pipeline,
        "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-EXECUTION-PARITY"
    );
    assert_eq!(contract.suffix_own_segment_index, 2);
    assert_eq!(contract.suffix_first_setprop_pc, 37);
    assert_eq!(contract.suffix_backedge_pc, 61);
    assert_eq!(contract.suffix_backedge_target, 30);
    assert_eq!(contract.suffix_setprop_static_count, 3);
    assert_eq!(contract.suffix_receiver_slots, vec![29]);
    assert_eq!(contract.suffix_prop_idxs, vec![66, 67, 68]);
    assert_eq!(contract.suffix_value_local_slots, vec![31, 33, 35]);
    assert_eq!(contract.own_segment_fact_count, 2);
    assert!(contract.runtime_publisher_consumes_loop_local_own_segments);
    assert!(contract.generated_suffix_body_consumes_own_segments);
    assert!(!contract.generated_execution_parity_proven);
    assert!(contract.default_execution_withheld);
    assert!(
        direct_object_field_rmw_compact_generated_suffix_body_own_segment_consumer_contract(
            &parsed, &segments, 1,
        )
        .is_none()
    );

    let summary =
        direct_object_field_rmw_compact_generated_suffix_body_own_segment_consumer_contract_summary(
            &parsed, &segments, 0,
        );
    assert!(
        summary.contains("generated_suffix_body_consumes_own_segments=true"),
        "{summary}"
    );
    assert!(
        summary.contains("suffix_prop_idxs=[66, 67, 68]"),
        "{summary}"
    );
    assert!(
        summary.contains(
            "next_pipeline=P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-EXECUTION-PARITY"
        ),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_compact_generated_suffix_body_execution_parity_routes_write_sequence() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
        (28, ParsedOp::CallObjectMethod0ObjRet { prop_idx: 4 }),
        (
            30,
            ParsedOp::ForOfFastNext {
                iter_slot: 27,
                bind_slot: 29,
                done_target: 120,
                next_iter_target: 31,
            },
        ),
        (31, ParsedOp::LoadLocal(29)),
        (34, ParsedOp::LoadLocal(31)),
        (37, ParsedOp::SetPropOnObject(66)),
        (40, ParsedOp::Pop),
        (41, ParsedOp::LoadLocal(29)),
        (44, ParsedOp::LoadLocal(33)),
        (47, ParsedOp::SetPropOnObject(67)),
        (50, ParsedOp::Pop),
        (51, ParsedOp::LoadLocal(29)),
        (54, ParsedOp::LoadLocal(35)),
        (57, ParsedOp::SetPropOnObject(68)),
        (60, ParsedOp::Pop),
        (61, ParsedOp::Jump(30)),
        (120, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let contract = direct_object_field_rmw_compact_generated_suffix_body_execution_parity_contract(
        &parsed, &segments, 0,
    )
    .expect("compact generated suffix body should classify execution parity");

    assert_eq!(
        contract.first_missing,
        "direct-object-field-rmw-compact-generated-suffix-body-multi-iteration-write-sequence"
    );
    assert_eq!(
        contract.next_pipeline,
        "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-MULTI-ITERATION-WRITE-SEQUENCE"
    );
    assert_eq!(contract.suffix_own_segment_index, 2);
    assert_eq!(contract.suffix_setprop_static_count, 3);
    assert_eq!(contract.observed_helper_writes, 1);
    assert_eq!(contract.expected_helper_writes, 15);
    assert_eq!(contract.expected_suffix_write_count, 15);
    assert!(!contract.helper_write_count_parity);
    assert!(!contract.output_parity);
    assert_eq!(contract.observed_node_output, "nbody -0.169071691");
    assert_eq!(contract.observed_generated_output, "nbody -0.169029039");
    assert!(contract.generated_suffix_body_consumes_own_segments);
    assert!(!contract.generated_execution_parity_proven);
    assert!(contract.default_execution_withheld);
    assert!(
        direct_object_field_rmw_compact_generated_suffix_body_execution_parity_contract(
            &parsed, &segments, 1,
        )
        .is_none()
    );

    let summary =
        direct_object_field_rmw_compact_generated_suffix_body_execution_parity_contract_summary(
            &parsed, &segments, 0,
        );
    assert!(summary.contains("observed_helper_writes=1"), "{summary}");
    assert!(
        summary.contains("expected_suffix_write_count=15"),
        "{summary}"
    );
    assert!(
        summary.contains(
            "next_pipeline=P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-MULTI-ITERATION-WRITE-SEQUENCE"
        ),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_compact_generated_suffix_body_multi_iteration_write_sequence_routes_iteration_driver(
) {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
        (28, ParsedOp::CallObjectMethod0ObjRet { prop_idx: 4 }),
        (
            30,
            ParsedOp::ForOfFastNext {
                iter_slot: 27,
                bind_slot: 29,
                done_target: 120,
                next_iter_target: 31,
            },
        ),
        (31, ParsedOp::LoadLocal(29)),
        (34, ParsedOp::LoadLocal(31)),
        (37, ParsedOp::SetPropOnObject(66)),
        (40, ParsedOp::Pop),
        (41, ParsedOp::LoadLocal(29)),
        (44, ParsedOp::LoadLocal(33)),
        (47, ParsedOp::SetPropOnObject(67)),
        (50, ParsedOp::Pop),
        (51, ParsedOp::LoadLocal(29)),
        (54, ParsedOp::LoadLocal(35)),
        (57, ParsedOp::SetPropOnObject(68)),
        (60, ParsedOp::Pop),
        (61, ParsedOp::Jump(30)),
        (120, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let contract =
        direct_object_field_rmw_compact_generated_suffix_body_multi_iteration_write_sequence_contract(
            &parsed, &segments, 0,
        )
        .expect("compact generated suffix body should quantify the multi-iteration write gap");

    assert_eq!(
        contract.first_missing,
        "direct-object-field-rmw-compact-generated-suffix-body-iteration-driver"
    );
    assert_eq!(
        contract.next_pipeline,
        "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-ITERATION-DRIVER"
    );
    assert_eq!(contract.suffix_own_segment_index, 2);
    assert_eq!(contract.per_iteration_write_count, 3);
    assert_eq!(contract.required_iteration_count, 5);
    assert_eq!(contract.expected_total_write_count, 15);
    assert_eq!(contract.observed_total_write_count, 1);
    assert_eq!(contract.observed_complete_suffix_iterations, 0);
    assert_eq!(contract.observed_partial_suffix_writes, 1);
    assert!(!contract.write_sequence_iteration_parity);
    assert!(!contract.output_parity);
    assert!(!contract.generated_execution_parity_proven);
    assert!(contract.default_execution_withheld);
    assert!(
        direct_object_field_rmw_compact_generated_suffix_body_multi_iteration_write_sequence_contract(
            &parsed, &segments, 1,
        )
        .is_none()
    );

    let summary =
        direct_object_field_rmw_compact_generated_suffix_body_multi_iteration_write_sequence_contract_summary(
            &parsed, &segments, 0,
        );
    assert!(summary.contains("per_iteration_write_count=3"), "{summary}");
    assert!(summary.contains("required_iteration_count=5"), "{summary}");
    assert!(
        summary.contains("observed_complete_suffix_iterations=0"),
        "{summary}"
    );
    assert!(
        summary.contains(
            "next_pipeline=P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-ITERATION-DRIVER"
        ),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_compact_generated_suffix_body_iteration_driver_routes_backedge_carrier()
{
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
        (28, ParsedOp::CallObjectMethod0ObjRet { prop_idx: 4 }),
        (
            30,
            ParsedOp::ForOfFastNext {
                iter_slot: 27,
                bind_slot: 29,
                done_target: 120,
                next_iter_target: 31,
            },
        ),
        (31, ParsedOp::LoadLocal(29)),
        (34, ParsedOp::LoadLocal(31)),
        (37, ParsedOp::SetPropOnObject(66)),
        (40, ParsedOp::Pop),
        (41, ParsedOp::LoadLocal(29)),
        (44, ParsedOp::LoadLocal(33)),
        (47, ParsedOp::SetPropOnObject(67)),
        (50, ParsedOp::Pop),
        (51, ParsedOp::LoadLocal(29)),
        (54, ParsedOp::LoadLocal(35)),
        (57, ParsedOp::SetPropOnObject(68)),
        (60, ParsedOp::Pop),
        (61, ParsedOp::Jump(30)),
        (120, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let contract = direct_object_field_rmw_compact_generated_suffix_body_iteration_driver_contract(
        &parsed, &segments, 0,
    )
    .expect("compact generated suffix body should classify the missing iteration driver");

    assert_eq!(
        contract.first_missing,
        "direct-object-field-rmw-compact-generated-suffix-body-loop-backedge-carrier"
    );
    assert_eq!(
        contract.next_pipeline,
        "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-LOOP-BACKEDGE-CARRIER"
    );
    assert_eq!(contract.suffix_own_segment_index, 2);
    assert_eq!(contract.per_iteration_write_count, 3);
    assert_eq!(contract.required_iteration_count, 5);
    assert_eq!(contract.expected_total_write_count, 15);
    assert_eq!(contract.observed_total_write_count, 1);
    assert_eq!(contract.missing_complete_suffix_iterations, 5);
    assert!(contract.loop_driver_required);
    assert!(contract.suffix_body_fact_consumed);
    assert!(!contract.generated_loop_backedge_carrier_present);
    assert!(!contract.output_parity);
    assert!(!contract.generated_execution_parity_proven);
    assert!(contract.default_execution_withheld);
    assert!(
        direct_object_field_rmw_compact_generated_suffix_body_iteration_driver_contract(
            &parsed, &segments, 1,
        )
        .is_none()
    );

    let summary =
        direct_object_field_rmw_compact_generated_suffix_body_iteration_driver_contract_summary(
            &parsed, &segments, 0,
        );
    assert!(summary.contains("loop_driver_required=true"), "{summary}");
    assert!(
        summary.contains("generated_loop_backedge_carrier_present=false"),
        "{summary}"
    );
    assert!(
        summary.contains("missing_complete_suffix_iterations=5"),
        "{summary}"
    );
    assert!(
        summary.contains(
            "next_pipeline=P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-LOOP-BACKEDGE-CARRIER"
        ),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_compact_generated_suffix_body_loop_backedge_carrier_routes_iteration_state(
) {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
        (28, ParsedOp::CallObjectMethod0ObjRet { prop_idx: 4 }),
        (
            30,
            ParsedOp::ForOfFastNext {
                iter_slot: 27,
                bind_slot: 29,
                done_target: 120,
                next_iter_target: 31,
            },
        ),
        (31, ParsedOp::LoadLocal(29)),
        (34, ParsedOp::LoadLocal(31)),
        (37, ParsedOp::SetPropOnObject(66)),
        (40, ParsedOp::Pop),
        (41, ParsedOp::LoadLocal(29)),
        (44, ParsedOp::LoadLocal(33)),
        (47, ParsedOp::SetPropOnObject(67)),
        (50, ParsedOp::Pop),
        (51, ParsedOp::LoadLocal(29)),
        (54, ParsedOp::LoadLocal(35)),
        (57, ParsedOp::SetPropOnObject(68)),
        (60, ParsedOp::Pop),
        (61, ParsedOp::Jump(30)),
        (120, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let contract =
        direct_object_field_rmw_compact_generated_suffix_body_loop_backedge_carrier_contract(
            &parsed, &segments, 0,
        )
        .expect("compact generated suffix body should classify the missing backedge carrier");

    assert_eq!(
        contract.first_missing,
        "direct-object-field-rmw-compact-generated-suffix-body-iteration-state-carrier"
    );
    assert_eq!(
        contract.next_pipeline,
        "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-ITERATION-STATE-CARRIER"
    );
    assert_eq!(contract.suffix_own_segment_index, 2);
    assert_eq!(contract.per_iteration_write_count, 3);
    assert_eq!(contract.required_iteration_count, 5);
    assert_eq!(contract.expected_total_write_count, 15);
    assert_eq!(contract.observed_total_write_count, 1);
    assert_eq!(contract.missing_complete_suffix_iterations, 5);
    assert!(contract.loop_backedge_source_pc_known);
    assert!(contract.loop_backedge_targets_fastnext);
    assert!(!contract.generated_loop_backedge_carrier_present);
    assert!(!contract.generated_iteration_state_carrier_present);
    assert!(contract.suffix_body_fact_consumed);
    assert!(!contract.output_parity);
    assert!(!contract.generated_execution_parity_proven);
    assert!(contract.default_execution_withheld);
    assert!(
        direct_object_field_rmw_compact_generated_suffix_body_loop_backedge_carrier_contract(
            &parsed, &segments, 1,
        )
        .is_none()
    );

    let summary =
        direct_object_field_rmw_compact_generated_suffix_body_loop_backedge_carrier_contract_summary(
            &parsed, &segments, 0,
        );
    assert!(
        summary.contains("loop_backedge_targets_fastnext=true"),
        "{summary}"
    );
    assert!(
        summary.contains("generated_iteration_state_carrier_present=false"),
        "{summary}"
    );
    assert!(
        summary.contains(
            "next_pipeline=P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-ITERATION-STATE-CARRIER"
        ),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_compact_generated_suffix_body_iteration_state_carrier_routes_induction_vector(
) {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
        (28, ParsedOp::CallObjectMethod0ObjRet { prop_idx: 4 }),
        (
            30,
            ParsedOp::ForOfFastNext {
                iter_slot: 27,
                bind_slot: 29,
                done_target: 120,
                next_iter_target: 31,
            },
        ),
        (31, ParsedOp::LoadLocal(29)),
        (34, ParsedOp::LoadLocal(31)),
        (37, ParsedOp::SetPropOnObject(66)),
        (40, ParsedOp::Pop),
        (41, ParsedOp::LoadLocal(29)),
        (44, ParsedOp::LoadLocal(33)),
        (47, ParsedOp::SetPropOnObject(67)),
        (50, ParsedOp::Pop),
        (51, ParsedOp::LoadLocal(29)),
        (54, ParsedOp::LoadLocal(35)),
        (57, ParsedOp::SetPropOnObject(68)),
        (60, ParsedOp::Pop),
        (61, ParsedOp::Jump(30)),
        (120, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let contract =
        direct_object_field_rmw_compact_generated_suffix_body_iteration_state_carrier_contract(
            &parsed, &segments, 0,
        )
        .expect("compact generated suffix body should classify missing iteration state");

    assert_eq!(
        contract.first_missing,
        "direct-object-field-rmw-compact-generated-suffix-body-induction-state-vector"
    );
    assert_eq!(
        contract.next_pipeline,
        "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-INDUCTION-STATE-VECTOR"
    );
    assert_eq!(contract.suffix_own_segment_index, 2);
    assert_eq!(contract.per_iteration_write_count, 3);
    assert_eq!(contract.required_iteration_count, 5);
    assert_eq!(contract.expected_total_write_count, 15);
    assert_eq!(contract.observed_total_write_count, 1);
    assert_eq!(contract.missing_complete_suffix_iterations, 5);
    assert!(contract.loop_backedge_targets_fastnext);
    assert_eq!(contract.iteration_state_slots_required, 3);
    assert!(!contract.induction_state_vector_present);
    assert!(!contract.generated_iteration_state_carrier_present);
    assert!(contract.suffix_body_fact_consumed);
    assert!(!contract.output_parity);
    assert!(!contract.generated_execution_parity_proven);
    assert!(contract.default_execution_withheld);
    assert!(
        direct_object_field_rmw_compact_generated_suffix_body_iteration_state_carrier_contract(
            &parsed, &segments, 1,
        )
        .is_none()
    );

    let summary =
        direct_object_field_rmw_compact_generated_suffix_body_iteration_state_carrier_contract_summary(
            &parsed, &segments, 0,
        );
    assert!(
        summary.contains("iteration_state_slots_required=3"),
        "{summary}"
    );
    assert!(
        summary.contains("induction_state_vector_present=false"),
        "{summary}"
    );
    assert!(
        summary.contains(
            "next_pipeline=P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-INDUCTION-STATE-VECTOR"
        ),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_compact_generated_suffix_body_induction_state_vector_routes_cursor_tuple(
) {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
        (28, ParsedOp::CallObjectMethod0ObjRet { prop_idx: 4 }),
        (
            30,
            ParsedOp::ForOfFastNext {
                iter_slot: 27,
                bind_slot: 29,
                done_target: 120,
                next_iter_target: 31,
            },
        ),
        (31, ParsedOp::LoadLocal(29)),
        (34, ParsedOp::LoadLocal(31)),
        (37, ParsedOp::SetPropOnObject(66)),
        (40, ParsedOp::Pop),
        (41, ParsedOp::LoadLocal(29)),
        (44, ParsedOp::LoadLocal(33)),
        (47, ParsedOp::SetPropOnObject(67)),
        (50, ParsedOp::Pop),
        (51, ParsedOp::LoadLocal(29)),
        (54, ParsedOp::LoadLocal(35)),
        (57, ParsedOp::SetPropOnObject(68)),
        (60, ParsedOp::Pop),
        (61, ParsedOp::Jump(30)),
        (120, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let contract =
        direct_object_field_rmw_compact_generated_suffix_body_induction_state_vector_contract(
            &parsed, &segments, 0,
        )
        .expect("compact generated suffix body should classify missing induction vector");

    assert_eq!(
        contract.first_missing,
        "direct-object-field-rmw-compact-generated-suffix-body-cursor-update-tuple"
    );
    assert_eq!(
        contract.next_pipeline,
        "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-CURSOR-UPDATE-TUPLE"
    );
    assert_eq!(contract.suffix_own_segment_index, 2);
    assert_eq!(contract.per_iteration_write_count, 3);
    assert_eq!(contract.required_iteration_count, 5);
    assert_eq!(contract.expected_total_write_count, 15);
    assert_eq!(contract.observed_total_write_count, 1);
    assert_eq!(contract.missing_complete_suffix_iterations, 5);
    assert_eq!(contract.iteration_state_slots_required, 3);
    assert!(!contract.induction_state_vector_present);
    assert!(!contract.cursor_update_tuple_present);
    assert!(!contract.generated_iteration_state_carrier_present);
    assert!(contract.suffix_body_fact_consumed);
    assert!(!contract.output_parity);
    assert!(!contract.generated_execution_parity_proven);
    assert!(contract.default_execution_withheld);
    assert!(
        direct_object_field_rmw_compact_generated_suffix_body_induction_state_vector_contract(
            &parsed, &segments, 1,
        )
        .is_none()
    );

    let summary =
        direct_object_field_rmw_compact_generated_suffix_body_induction_state_vector_contract_summary(
            &parsed, &segments, 0,
        );
    assert!(
        summary.contains("cursor_update_tuple_present=false"),
        "{summary}"
    );
    assert!(
        summary.contains(
            "next_pipeline=P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-CURSOR-UPDATE-TUPLE"
        ),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_compact_generated_suffix_body_cursor_update_tuple_routes_cursor_consumer(
) {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
        (28, ParsedOp::CallObjectMethod0ObjRet { prop_idx: 4 }),
        (
            30,
            ParsedOp::ForOfFastNext {
                iter_slot: 27,
                bind_slot: 29,
                done_target: 120,
                next_iter_target: 31,
            },
        ),
        (31, ParsedOp::LoadLocal(29)),
        (34, ParsedOp::LoadLocal(31)),
        (37, ParsedOp::SetPropOnObject(66)),
        (40, ParsedOp::Pop),
        (41, ParsedOp::LoadLocal(29)),
        (44, ParsedOp::LoadLocal(33)),
        (47, ParsedOp::SetPropOnObject(67)),
        (50, ParsedOp::Pop),
        (51, ParsedOp::LoadLocal(29)),
        (54, ParsedOp::LoadLocal(35)),
        (57, ParsedOp::SetPropOnObject(68)),
        (60, ParsedOp::Pop),
        (61, ParsedOp::Jump(30)),
        (120, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let contract =
        direct_object_field_rmw_compact_generated_suffix_body_cursor_update_tuple_contract(
            &parsed, &segments, 0,
        )
        .expect("compact generated suffix body should classify missing cursor tuple");

    assert_eq!(
        contract.first_missing,
        "direct-object-field-rmw-compact-generated-suffix-body-cursor-advance-consumer"
    );
    assert_eq!(
        contract.next_pipeline,
        "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-CURSOR-ADVANCE-CONSUMER"
    );
    assert_eq!(contract.suffix_own_segment_index, 2);
    assert_eq!(contract.per_iteration_write_count, 3);
    assert_eq!(contract.required_iteration_count, 5);
    assert_eq!(contract.expected_total_write_count, 15);
    assert_eq!(contract.observed_total_write_count, 1);
    assert_eq!(contract.missing_complete_suffix_iterations, 5);
    assert_eq!(contract.iteration_state_slots_required, 3);
    assert_eq!(contract.cursor_bind_slot, 29);
    assert_eq!(contract.cursor_next_iter_target, 31);
    assert_eq!(contract.cursor_update_tuple_width, 2);
    assert!(!contract.cursor_update_tuple_present);
    assert!(!contract.cursor_advance_consumer_present);
    assert!(!contract.induction_state_vector_present);
    assert!(contract.suffix_body_fact_consumed);
    assert!(!contract.output_parity);
    assert!(!contract.generated_execution_parity_proven);
    assert!(contract.default_execution_withheld);
    assert!(
        direct_object_field_rmw_compact_generated_suffix_body_cursor_update_tuple_contract(
            &parsed, &segments, 1,
        )
        .is_none()
    );

    let summary =
        direct_object_field_rmw_compact_generated_suffix_body_cursor_update_tuple_contract_summary(
            &parsed, &segments, 0,
        );
    assert!(summary.contains("cursor_bind_slot=29"), "{summary}");
    assert!(
        summary.contains("cursor_advance_consumer_present=false"),
        "{summary}"
    );
    assert!(
        summary.contains(
            "next_pipeline=P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-CURSOR-ADVANCE-CONSUMER"
        ),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_compact_generated_suffix_body_cursor_advance_consumer_routes_repeated_write(
) {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
        (28, ParsedOp::CallObjectMethod0ObjRet { prop_idx: 4 }),
        (
            30,
            ParsedOp::ForOfFastNext {
                iter_slot: 27,
                bind_slot: 29,
                done_target: 120,
                next_iter_target: 31,
            },
        ),
        (31, ParsedOp::LoadLocal(29)),
        (34, ParsedOp::LoadLocal(31)),
        (37, ParsedOp::SetPropOnObject(66)),
        (40, ParsedOp::Pop),
        (41, ParsedOp::LoadLocal(29)),
        (44, ParsedOp::LoadLocal(33)),
        (47, ParsedOp::SetPropOnObject(67)),
        (50, ParsedOp::Pop),
        (51, ParsedOp::LoadLocal(29)),
        (54, ParsedOp::LoadLocal(35)),
        (57, ParsedOp::SetPropOnObject(68)),
        (60, ParsedOp::Pop),
        (61, ParsedOp::Jump(30)),
        (120, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let contract =
        direct_object_field_rmw_compact_generated_suffix_body_cursor_advance_consumer_contract(
            &parsed, &segments, 0,
        )
        .expect("compact generated suffix body should classify missing cursor consumer");

    assert_eq!(
        contract.first_missing,
        "direct-object-field-rmw-compact-generated-suffix-body-repeated-write-consumer"
    );
    assert_eq!(
        contract.next_pipeline,
        "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-REPEATED-WRITE-CONSUMER"
    );
    assert_eq!(contract.suffix_own_segment_index, 2);
    assert_eq!(contract.per_iteration_write_count, 3);
    assert_eq!(contract.required_iteration_count, 5);
    assert_eq!(contract.expected_total_write_count, 15);
    assert_eq!(contract.observed_total_write_count, 1);
    assert_eq!(contract.missing_complete_suffix_iterations, 5);
    assert_eq!(contract.iteration_state_slots_required, 3);
    assert_eq!(contract.cursor_bind_slot, 29);
    assert_eq!(contract.cursor_next_iter_target, 31);
    assert_eq!(contract.cursor_update_tuple_width, 2);
    assert!(!contract.cursor_advance_consumer_present);
    assert!(!contract.repeated_write_consumer_present);
    assert!(!contract.cursor_update_tuple_present);
    assert!(contract.suffix_body_fact_consumed);
    assert!(!contract.output_parity);
    assert!(!contract.generated_execution_parity_proven);
    assert!(contract.default_execution_withheld);
    assert!(
        direct_object_field_rmw_compact_generated_suffix_body_cursor_advance_consumer_contract(
            &parsed, &segments, 1,
        )
        .is_none()
    );

    let summary =
        direct_object_field_rmw_compact_generated_suffix_body_cursor_advance_consumer_contract_summary(
            &parsed, &segments, 0,
        );
    assert!(
        summary.contains("repeated_write_consumer_present=false"),
        "{summary}"
    );
    assert!(
        summary.contains(
            "next_pipeline=P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-REPEATED-WRITE-CONSUMER"
        ),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_compact_generated_suffix_body_repeated_write_consumer_routes_write_count_parity(
) {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
        (28, ParsedOp::CallObjectMethod0ObjRet { prop_idx: 4 }),
        (
            30,
            ParsedOp::ForOfFastNext {
                iter_slot: 27,
                bind_slot: 29,
                done_target: 120,
                next_iter_target: 31,
            },
        ),
        (31, ParsedOp::LoadLocal(29)),
        (34, ParsedOp::LoadLocal(31)),
        (37, ParsedOp::SetPropOnObject(66)),
        (40, ParsedOp::Pop),
        (41, ParsedOp::LoadLocal(29)),
        (44, ParsedOp::LoadLocal(33)),
        (47, ParsedOp::SetPropOnObject(67)),
        (50, ParsedOp::Pop),
        (51, ParsedOp::LoadLocal(29)),
        (54, ParsedOp::LoadLocal(35)),
        (57, ParsedOp::SetPropOnObject(68)),
        (60, ParsedOp::Pop),
        (61, ParsedOp::Jump(30)),
        (120, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let contract =
        direct_object_field_rmw_compact_generated_suffix_body_repeated_write_consumer_contract(
            &parsed, &segments, 0,
        )
        .expect("compact generated suffix body should classify missing repeated write consumer");

    assert_eq!(
        contract.first_missing,
        "direct-object-field-rmw-compact-generated-suffix-body-write-count-parity-accumulator"
    );
    assert_eq!(
        contract.next_pipeline,
        "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-WRITE-COUNT-PARITY-ACCUMULATOR"
    );
    assert_eq!(contract.suffix_own_segment_index, 2);
    assert_eq!(contract.per_iteration_write_count, 3);
    assert_eq!(contract.required_iteration_count, 5);
    assert_eq!(contract.expected_total_write_count, 15);
    assert_eq!(contract.observed_total_write_count, 1);
    assert_eq!(contract.missing_complete_suffix_iterations, 5);
    assert_eq!(contract.repeated_write_gap, 14);
    assert_eq!(contract.iteration_state_slots_required, 3);
    assert_eq!(contract.cursor_bind_slot, 29);
    assert_eq!(contract.cursor_next_iter_target, 31);
    assert!(!contract.repeated_write_consumer_present);
    assert!(!contract.write_count_parity_accumulator_present);
    assert!(!contract.cursor_advance_consumer_present);
    assert!(contract.suffix_body_fact_consumed);
    assert!(!contract.output_parity);
    assert!(!contract.generated_execution_parity_proven);
    assert!(contract.default_execution_withheld);
    assert!(
        direct_object_field_rmw_compact_generated_suffix_body_repeated_write_consumer_contract(
            &parsed, &segments, 1,
        )
        .is_none()
    );

    let summary =
        direct_object_field_rmw_compact_generated_suffix_body_repeated_write_consumer_contract_summary(
            &parsed, &segments, 0,
        );
    assert!(summary.contains("repeated_write_gap=14"), "{summary}");
    assert!(
        summary.contains("write_count_parity_accumulator_present=false"),
        "{summary}"
    );
    assert!(
        summary.contains(
            "next_pipeline=P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-WRITE-COUNT-PARITY-ACCUMULATOR"
        ),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_compact_generated_suffix_body_write_count_parity_routes_execution_gate()
{
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
        (28, ParsedOp::CallObjectMethod0ObjRet { prop_idx: 4 }),
        (
            30,
            ParsedOp::ForOfFastNext {
                iter_slot: 27,
                bind_slot: 29,
                done_target: 120,
                next_iter_target: 31,
            },
        ),
        (31, ParsedOp::LoadLocal(29)),
        (34, ParsedOp::LoadLocal(31)),
        (37, ParsedOp::SetPropOnObject(66)),
        (40, ParsedOp::Pop),
        (41, ParsedOp::LoadLocal(29)),
        (44, ParsedOp::LoadLocal(33)),
        (47, ParsedOp::SetPropOnObject(67)),
        (50, ParsedOp::Pop),
        (51, ParsedOp::LoadLocal(29)),
        (54, ParsedOp::LoadLocal(35)),
        (57, ParsedOp::SetPropOnObject(68)),
        (60, ParsedOp::Pop),
        (61, ParsedOp::Jump(30)),
        (120, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let contract =
        direct_object_field_rmw_compact_generated_suffix_body_write_count_parity_accumulator_contract(
            &parsed, &segments, 0,
        )
        .expect("compact generated suffix body should classify missing write parity");

    assert_eq!(
        contract.first_missing,
        "direct-object-field-rmw-compact-generated-suffix-body-execution-parity-gate"
    );
    assert_eq!(
        contract.next_pipeline,
        "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-EXECUTION-PARITY-GATE"
    );
    assert_eq!(contract.suffix_own_segment_index, 2);
    assert_eq!(contract.per_iteration_write_count, 3);
    assert_eq!(contract.required_iteration_count, 5);
    assert_eq!(contract.expected_total_write_count, 15);
    assert_eq!(contract.observed_total_write_count, 1);
    assert_eq!(contract.missing_complete_suffix_iterations, 5);
    assert_eq!(contract.repeated_write_gap, 14);
    assert!(!contract.write_count_parity_accumulator_present);
    assert!(!contract.execution_parity_gate_present);
    assert!(!contract.repeated_write_consumer_present);
    assert!(contract.suffix_body_fact_consumed);
    assert!(!contract.output_parity);
    assert!(!contract.generated_execution_parity_proven);
    assert!(contract.default_execution_withheld);
    assert!(
        direct_object_field_rmw_compact_generated_suffix_body_write_count_parity_accumulator_contract(
            &parsed, &segments, 1,
        )
        .is_none()
    );

    let summary =
        direct_object_field_rmw_compact_generated_suffix_body_write_count_parity_accumulator_contract_summary(
            &parsed, &segments, 0,
        );
    assert!(
        summary.contains("execution_parity_gate_present=false"),
        "{summary}"
    );
    assert!(
        summary.contains(
            "next_pipeline=P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-EXECUTION-PARITY-GATE"
        ),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_compact_generated_suffix_body_execution_parity_gate_routes_policy_proof()
{
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
        (28, ParsedOp::CallObjectMethod0ObjRet { prop_idx: 4 }),
        (
            30,
            ParsedOp::ForOfFastNext {
                iter_slot: 27,
                bind_slot: 29,
                done_target: 120,
                next_iter_target: 31,
            },
        ),
        (31, ParsedOp::LoadLocal(29)),
        (34, ParsedOp::LoadLocal(31)),
        (37, ParsedOp::SetPropOnObject(66)),
        (40, ParsedOp::Pop),
        (41, ParsedOp::LoadLocal(29)),
        (44, ParsedOp::LoadLocal(33)),
        (47, ParsedOp::SetPropOnObject(67)),
        (50, ParsedOp::Pop),
        (51, ParsedOp::LoadLocal(29)),
        (54, ParsedOp::LoadLocal(35)),
        (57, ParsedOp::SetPropOnObject(68)),
        (60, ParsedOp::Pop),
        (61, ParsedOp::Jump(30)),
        (120, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let contract =
        direct_object_field_rmw_compact_generated_suffix_body_execution_parity_gate_contract(
            &parsed, &segments, 0,
        )
        .expect("compact generated suffix body should classify missing execution parity gate");

    assert_eq!(
        contract.first_missing,
        "direct-object-field-rmw-compact-generated-suffix-body-default-policy-proof"
    );
    assert_eq!(
        contract.next_pipeline,
        "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-DEFAULT-POLICY-PROOF"
    );
    assert_eq!(contract.suffix_own_segment_index, 2);
    assert_eq!(contract.per_iteration_write_count, 3);
    assert_eq!(contract.required_iteration_count, 5);
    assert_eq!(contract.expected_total_write_count, 15);
    assert_eq!(contract.observed_total_write_count, 1);
    assert_eq!(contract.missing_complete_suffix_iterations, 5);
    assert_eq!(contract.repeated_write_gap, 14);
    assert!(!contract.execution_parity_gate_present);
    assert!(!contract.default_policy_proof_present);
    assert!(!contract.write_count_parity_accumulator_present);
    assert!(contract.suffix_body_fact_consumed);
    assert!(!contract.output_parity);
    assert!(!contract.generated_execution_parity_proven);
    assert!(contract.default_execution_withheld);
    assert!(
        direct_object_field_rmw_compact_generated_suffix_body_execution_parity_gate_contract(
            &parsed, &segments, 1,
        )
        .is_none()
    );

    let summary =
        direct_object_field_rmw_compact_generated_suffix_body_execution_parity_gate_contract_summary(
            &parsed, &segments, 0,
        );
    assert!(
        summary.contains("default_policy_proof_present=false"),
        "{summary}"
    );
    assert!(
        summary.contains(
            "next_pipeline=P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-DEFAULT-POLICY-PROOF"
        ),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_compact_generated_suffix_body_default_policy_proof_requires_parity() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
        (28, ParsedOp::CallObjectMethod0ObjRet { prop_idx: 4 }),
        (
            30,
            ParsedOp::ForOfFastNext {
                iter_slot: 27,
                bind_slot: 29,
                done_target: 120,
                next_iter_target: 31,
            },
        ),
        (31, ParsedOp::LoadLocal(29)),
        (34, ParsedOp::LoadLocal(31)),
        (37, ParsedOp::SetPropOnObject(66)),
        (40, ParsedOp::Pop),
        (41, ParsedOp::LoadLocal(29)),
        (44, ParsedOp::LoadLocal(33)),
        (47, ParsedOp::SetPropOnObject(67)),
        (50, ParsedOp::Pop),
        (51, ParsedOp::LoadLocal(29)),
        (54, ParsedOp::LoadLocal(35)),
        (57, ParsedOp::SetPropOnObject(68)),
        (60, ParsedOp::Pop),
        (61, ParsedOp::Jump(30)),
        (120, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let contract =
        direct_object_field_rmw_compact_generated_suffix_body_default_policy_proof_contract(
            &parsed, &segments, 0,
        )
        .expect("compact generated suffix body should classify missing default policy proof");

    assert_eq!(
        contract.first_missing,
        "direct-object-field-rmw-compact-generated-suffix-body-default-policy-rollout"
    );
    assert_eq!(
        contract.next_pipeline,
        "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-DEFAULT-POLICY-ROLLOUT"
    );
    assert_eq!(contract.suffix_own_segment_index, 2);
    assert_eq!(contract.per_iteration_write_count, 3);
    assert_eq!(contract.required_iteration_count, 5);
    assert_eq!(contract.expected_total_write_count, 15);
    assert_eq!(contract.observed_total_write_count, 1);
    assert_eq!(contract.missing_complete_suffix_iterations, 5);
    assert_eq!(contract.repeated_write_gap, 14);
    assert!(!contract.execution_parity_gate_present);
    assert!(!contract.default_policy_proof_present);
    assert!(!contract.default_policy_rollout_present);
    assert!(contract.write_count_parity_accumulator_present);
    assert!(contract.suffix_body_fact_consumed);
    assert!(!contract.output_parity);
    assert!(!contract.generated_execution_parity_proven);
    assert!(contract.parity_required_before_default);
    assert!(contract.policy_proof_blocked_by_parity_gap);
    assert!(contract.default_execution_withheld);
    assert!(
        direct_object_field_rmw_compact_generated_suffix_body_default_policy_proof_contract(
            &parsed, &segments, 1,
        )
        .is_none()
    );

    let summary =
        direct_object_field_rmw_compact_generated_suffix_body_default_policy_proof_contract_summary(
            &parsed, &segments, 0,
        );
    assert!(
        summary.contains("parity_required_before_default=true"),
        "{summary}"
    );
    assert!(
        summary.contains("policy_proof_blocked_by_parity_gap=true"),
        "{summary}"
    );
    assert!(
        summary.contains("write_count_parity_accumulator_present=true"),
        "{summary}"
    );
    assert!(
        summary.contains(
            "next_pipeline=P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-DEFAULT-POLICY-ROLLOUT"
        ),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_compact_generated_suffix_body_default_policy_rollout_refuses_without_parity(
) {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
        (28, ParsedOp::CallObjectMethod0ObjRet { prop_idx: 4 }),
        (
            30,
            ParsedOp::ForOfFastNext {
                iter_slot: 27,
                bind_slot: 29,
                done_target: 120,
                next_iter_target: 31,
            },
        ),
        (31, ParsedOp::LoadLocal(29)),
        (34, ParsedOp::LoadLocal(31)),
        (37, ParsedOp::SetPropOnObject(66)),
        (40, ParsedOp::Pop),
        (41, ParsedOp::LoadLocal(29)),
        (44, ParsedOp::LoadLocal(33)),
        (47, ParsedOp::SetPropOnObject(67)),
        (50, ParsedOp::Pop),
        (51, ParsedOp::LoadLocal(29)),
        (54, ParsedOp::LoadLocal(35)),
        (57, ParsedOp::SetPropOnObject(68)),
        (60, ParsedOp::Pop),
        (61, ParsedOp::Jump(30)),
        (120, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let contract =
        direct_object_field_rmw_compact_generated_suffix_body_default_policy_rollout_contract(
            &parsed, &segments, 0,
        )
        .expect("compact generated suffix body should classify default rollout refusal");

    assert_eq!(
        contract.first_missing,
        "direct-object-field-rmw-compact-generated-suffix-body-default-policy-refusal-record"
    );
    assert_eq!(
        contract.next_pipeline,
        "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-DEFAULT-POLICY-REFUSAL-RECORD"
    );
    assert_eq!(contract.suffix_own_segment_index, 2);
    assert_eq!(contract.per_iteration_write_count, 3);
    assert_eq!(contract.required_iteration_count, 5);
    assert_eq!(contract.expected_total_write_count, 15);
    assert_eq!(contract.observed_total_write_count, 1);
    assert_eq!(contract.missing_complete_suffix_iterations, 5);
    assert_eq!(contract.repeated_write_gap, 14);
    assert!(!contract.default_policy_proof_present);
    assert!(!contract.default_policy_rollout_present);
    assert!(contract.write_count_parity_accumulator_present);
    assert!(contract.rollout_refused_because_parity_missing);
    assert!(contract.parity_required_before_default);
    assert!(contract.policy_proof_blocked_by_parity_gap);
    assert!(!contract.output_parity);
    assert!(!contract.generated_execution_parity_proven);
    assert!(contract.default_execution_withheld);
    assert!(
        direct_object_field_rmw_compact_generated_suffix_body_default_policy_rollout_contract(
            &parsed, &segments, 1,
        )
        .is_none()
    );

    let summary =
        direct_object_field_rmw_compact_generated_suffix_body_default_policy_rollout_contract_summary(
            &parsed, &segments, 0,
        );
    assert!(
        summary.contains("rollout_refused_because_parity_missing=true"),
        "{summary}"
    );
    assert!(
        summary.contains("policy_proof_blocked_by_parity_gap=true"),
        "{summary}"
    );
    assert!(
        summary.contains("write_count_parity_accumulator_present=true"),
        "{summary}"
    );
    assert!(
        summary.contains(
            "next_pipeline=P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-DEFAULT-POLICY-REFUSAL-RECORD"
        ),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_compact_generated_suffix_body_default_policy_refusal_routes_tier_e_parity(
) {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
        (28, ParsedOp::CallObjectMethod0ObjRet { prop_idx: 4 }),
        (
            30,
            ParsedOp::ForOfFastNext {
                iter_slot: 27,
                bind_slot: 29,
                done_target: 120,
                next_iter_target: 31,
            },
        ),
        (31, ParsedOp::LoadLocal(29)),
        (34, ParsedOp::LoadLocal(31)),
        (37, ParsedOp::SetPropOnObject(66)),
        (40, ParsedOp::Pop),
        (41, ParsedOp::LoadLocal(29)),
        (44, ParsedOp::LoadLocal(33)),
        (47, ParsedOp::SetPropOnObject(67)),
        (50, ParsedOp::Pop),
        (51, ParsedOp::LoadLocal(29)),
        (54, ParsedOp::LoadLocal(35)),
        (57, ParsedOp::SetPropOnObject(68)),
        (60, ParsedOp::Pop),
        (61, ParsedOp::Jump(30)),
        (120, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let contract =
        direct_object_field_rmw_compact_generated_suffix_body_default_policy_refusal_record_contract(
            &parsed, &segments, 0,
        )
        .expect("compact generated suffix body should record default policy refusal");

    assert_eq!(
        contract.first_missing,
        "direct-object-field-rmw-compact-generated-suffix-body-execution-parity-closure"
    );
    assert_eq!(
        contract.next_pipeline,
        "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-EXECUTION-PARITY-CLOSURE"
    );
    assert_eq!(contract.suffix_own_segment_index, 2);
    assert_eq!(contract.per_iteration_write_count, 3);
    assert_eq!(contract.required_iteration_count, 5);
    assert_eq!(contract.expected_total_write_count, 15);
    assert_eq!(contract.observed_total_write_count, 1);
    assert_eq!(contract.missing_complete_suffix_iterations, 5);
    assert_eq!(contract.repeated_write_gap, 14);
    assert!(contract.refusal_record_present);
    assert!(contract.rollout_refused_because_parity_missing);
    assert!(contract.write_count_parity_accumulator_present);
    assert!(contract.routes_back_to_tier_e_parity);
    assert!(contract.parity_required_before_default);
    assert!(contract.policy_proof_blocked_by_parity_gap);
    assert!(!contract.output_parity);
    assert!(!contract.generated_execution_parity_proven);
    assert!(contract.default_execution_withheld);
    assert!(
        direct_object_field_rmw_compact_generated_suffix_body_default_policy_refusal_record_contract(
            &parsed, &segments, 1,
        )
        .is_none()
    );

    let summary =
        direct_object_field_rmw_compact_generated_suffix_body_default_policy_refusal_record_contract_summary(
            &parsed, &segments, 0,
        );
    assert!(
        summary.contains("routes_back_to_tier_e_parity=true"),
        "{summary}"
    );
    assert!(
        summary.contains("policy_proof_blocked_by_parity_gap=true"),
        "{summary}"
    );
    assert!(
        summary.contains("write_count_parity_accumulator_present=true"),
        "{summary}"
    );
    assert!(
        summary.contains(
            "next_pipeline=P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-EXECUTION-PARITY-CLOSURE"
        ),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_compact_generated_suffix_body_execution_parity_closure_routes_generated_witness(
) {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
        (28, ParsedOp::CallObjectMethod0ObjRet { prop_idx: 4 }),
        (
            30,
            ParsedOp::ForOfFastNext {
                iter_slot: 27,
                bind_slot: 29,
                done_target: 120,
                next_iter_target: 31,
            },
        ),
        (31, ParsedOp::LoadLocal(29)),
        (34, ParsedOp::LoadLocal(31)),
        (37, ParsedOp::SetPropOnObject(66)),
        (40, ParsedOp::Pop),
        (41, ParsedOp::LoadLocal(29)),
        (44, ParsedOp::LoadLocal(33)),
        (47, ParsedOp::SetPropOnObject(67)),
        (50, ParsedOp::Pop),
        (51, ParsedOp::LoadLocal(29)),
        (54, ParsedOp::LoadLocal(35)),
        (57, ParsedOp::SetPropOnObject(68)),
        (60, ParsedOp::Pop),
        (61, ParsedOp::Jump(30)),
        (120, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let contract =
        direct_object_field_rmw_compact_generated_suffix_body_execution_parity_closure_contract(
            &parsed, &segments, 0,
        )
        .expect("compact generated suffix body should route to generated parity witness");

    assert_eq!(
        contract.first_missing,
        "direct-object-field-rmw-compact-generated-suffix-body-generated-parity-witness"
    );
    assert_eq!(
        contract.next_pipeline,
        "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-GENERATED-PARITY-WITNESS"
    );
    assert_eq!(contract.suffix_own_segment_index, 2);
    assert_eq!(contract.per_iteration_write_count, 3);
    assert_eq!(contract.required_iteration_count, 5);
    assert_eq!(contract.expected_total_write_count, 15);
    assert_eq!(contract.observed_total_write_count, 1);
    assert_eq!(contract.missing_complete_suffix_iterations, 5);
    assert_eq!(contract.repeated_write_gap, 14);
    assert!(!contract.parity_closure_present);
    assert!(!contract.generated_parity_witness_present);
    assert!(contract.refusal_record_present);
    assert!(contract.rollout_refused_because_parity_missing);
    assert!(contract.write_count_parity_accumulator_present);
    assert!(contract.routes_back_to_tier_e_parity);
    assert!(contract.policy_proof_blocked_by_parity_gap);
    assert!(!contract.output_parity);
    assert!(!contract.generated_execution_parity_proven);
    assert!(contract.default_execution_withheld);
    assert!(
        direct_object_field_rmw_compact_generated_suffix_body_execution_parity_closure_contract(
            &parsed, &segments, 1,
        )
        .is_none()
    );

    let summary =
        direct_object_field_rmw_compact_generated_suffix_body_execution_parity_closure_contract_summary(
            &parsed, &segments, 0,
        );
    assert!(
        summary.contains("generated_parity_witness_present=false"),
        "{summary}"
    );
    assert!(
        summary.contains("rollout_refused_because_parity_missing=true"),
        "{summary}"
    );
    assert!(
        summary.contains("policy_proof_blocked_by_parity_gap=true"),
        "{summary}"
    );
    assert!(
        summary.contains("write_count_parity_accumulator_present=true"),
        "{summary}"
    );
    assert!(
        summary.contains(
            "next_pipeline=P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-GENERATED-PARITY-WITNESS"
        ),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_compact_generated_suffix_body_generated_parity_witness_routes_loop_emission(
) {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
        (28, ParsedOp::CallObjectMethod0ObjRet { prop_idx: 4 }),
        (
            30,
            ParsedOp::ForOfFastNext {
                iter_slot: 27,
                bind_slot: 29,
                done_target: 120,
                next_iter_target: 31,
            },
        ),
        (31, ParsedOp::LoadLocal(29)),
        (34, ParsedOp::LoadLocal(31)),
        (37, ParsedOp::SetPropOnObject(66)),
        (40, ParsedOp::Pop),
        (41, ParsedOp::LoadLocal(29)),
        (44, ParsedOp::LoadLocal(33)),
        (47, ParsedOp::SetPropOnObject(67)),
        (50, ParsedOp::Pop),
        (51, ParsedOp::LoadLocal(29)),
        (54, ParsedOp::LoadLocal(35)),
        (57, ParsedOp::SetPropOnObject(68)),
        (60, ParsedOp::Pop),
        (61, ParsedOp::Jump(30)),
        (120, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let contract =
        direct_object_field_rmw_compact_generated_suffix_body_generated_parity_witness_contract(
            &parsed, &segments, 0,
        )
        .expect("compact generated suffix body should name generated writeback loop emission");

    assert_eq!(
        contract.first_missing,
        "direct-object-field-rmw-compact-generated-suffix-body-generated-writeback-loop-emission"
    );
    assert_eq!(
        contract.next_pipeline,
        "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-GENERATED-WRITEBACK-LOOP-EMISSION"
    );
    assert_eq!(contract.suffix_own_segment_index, 2);
    assert_eq!(contract.per_iteration_write_count, 3);
    assert_eq!(contract.required_iteration_count, 5);
    assert_eq!(contract.expected_total_write_count, 15);
    assert_eq!(contract.observed_total_write_count, 1);
    assert_eq!(contract.missing_complete_suffix_iterations, 5);
    assert_eq!(contract.repeated_write_gap, 14);
    assert_eq!(
        contract.fact_source,
        "compact-loop-local-own-segment-publisher"
    );
    assert_eq!(
        contract.generated_consumer,
        "compact-generated-suffix-body-repeated-writeback-loop"
    );
    assert!(contract.witness_required);
    assert!(!contract.generated_parity_witness_present);
    assert!(!contract.generated_writeback_loop_emission_present);
    assert!(contract.refusal_record_present);
    assert!(contract.rollout_refused_because_parity_missing);
    assert!(contract.write_count_parity_accumulator_present);
    assert!(contract.routes_back_to_tier_e_parity);
    assert!(contract.policy_proof_blocked_by_parity_gap);
    assert!(!contract.output_parity);
    assert!(!contract.generated_execution_parity_proven);
    assert!(contract.default_execution_withheld);
    assert!(
        direct_object_field_rmw_compact_generated_suffix_body_generated_parity_witness_contract(
            &parsed, &segments, 1,
        )
        .is_none()
    );

    let summary =
        direct_object_field_rmw_compact_generated_suffix_body_generated_parity_witness_contract_summary(
            &parsed, &segments, 0,
        );
    assert!(
        summary.contains("generated_writeback_loop_emission_present=false"),
        "{summary}"
    );
    assert!(summary.contains("refusal_record_present=true"), "{summary}");
    assert!(
        summary.contains("rollout_refused_because_parity_missing=true"),
        "{summary}"
    );
    assert!(
        summary.contains("write_count_parity_accumulator_present=true"),
        "{summary}"
    );
    assert!(
        summary.contains("policy_proof_blocked_by_parity_gap=true"),
        "{summary}"
    );
    assert!(
        summary.contains(
            "next_pipeline=P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-GENERATED-WRITEBACK-LOOP-EMISSION"
        ),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_compact_generated_suffix_body_writeback_loop_emission_routes_counter_carrier(
) {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
        (28, ParsedOp::CallObjectMethod0ObjRet { prop_idx: 4 }),
        (
            30,
            ParsedOp::ForOfFastNext {
                iter_slot: 27,
                bind_slot: 29,
                done_target: 120,
                next_iter_target: 31,
            },
        ),
        (31, ParsedOp::LoadLocal(29)),
        (34, ParsedOp::LoadLocal(31)),
        (37, ParsedOp::SetPropOnObject(66)),
        (40, ParsedOp::Pop),
        (41, ParsedOp::LoadLocal(29)),
        (44, ParsedOp::LoadLocal(33)),
        (47, ParsedOp::SetPropOnObject(67)),
        (50, ParsedOp::Pop),
        (51, ParsedOp::LoadLocal(29)),
        (54, ParsedOp::LoadLocal(35)),
        (57, ParsedOp::SetPropOnObject(68)),
        (60, ParsedOp::Pop),
        (61, ParsedOp::Jump(30)),
        (120, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let contract =
        direct_object_field_rmw_compact_generated_suffix_body_generated_writeback_loop_emission_contract(
            &parsed, &segments, 0,
        )
        .expect("compact generated suffix body should route to emitted loop counter carrier");

    assert_eq!(
        contract.first_missing,
        "direct-object-field-rmw-compact-generated-suffix-body-emitted-loop-counter-carrier"
    );
    assert_eq!(
        contract.next_pipeline,
        "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-EMITTED-LOOP-COUNTER-CARRIER"
    );
    assert_eq!(contract.suffix_own_segment_index, 2);
    assert_eq!(contract.per_iteration_write_count, 3);
    assert_eq!(contract.required_iteration_count, 5);
    assert_eq!(contract.expected_total_write_count, 15);
    assert_eq!(contract.observed_total_write_count, 1);
    assert_eq!(contract.missing_complete_suffix_iterations, 5);
    assert_eq!(contract.repeated_write_gap, 14);
    assert_eq!(
        contract.fact_source,
        "compact-loop-local-own-segment-publisher"
    );
    assert_eq!(
        contract.generated_consumer,
        "compact-generated-suffix-body-repeated-writeback-loop"
    );
    assert!(!contract.generated_writeback_loop_emission_present);
    assert!(!contract.emitted_loop_counter_carrier_present);
    assert_eq!(contract.emitted_loop_body_writeback_count, 1);
    assert_eq!(contract.required_loop_body_writeback_count, 15);
    assert!(!contract.loop_body_writeback_parity);
    assert!(contract.refusal_record_present);
    assert!(contract.rollout_refused_because_parity_missing);
    assert!(contract.write_count_parity_accumulator_present);
    assert!(contract.routes_back_to_tier_e_parity);
    assert!(contract.policy_proof_blocked_by_parity_gap);
    assert!(!contract.output_parity);
    assert!(!contract.generated_execution_parity_proven);
    assert!(contract.default_execution_withheld);
    assert!(
        direct_object_field_rmw_compact_generated_suffix_body_generated_writeback_loop_emission_contract(
            &parsed, &segments, 1,
        )
        .is_none()
    );

    let summary =
        direct_object_field_rmw_compact_generated_suffix_body_generated_writeback_loop_emission_contract_summary(
            &parsed, &segments, 0,
        );
    assert!(
        summary.contains("emitted_loop_counter_carrier_present=false"),
        "{summary}"
    );
    assert!(summary.contains("refusal_record_present=true"), "{summary}");
    assert!(
        summary.contains("rollout_refused_because_parity_missing=true"),
        "{summary}"
    );
    assert!(
        summary.contains("write_count_parity_accumulator_present=true"),
        "{summary}"
    );
    assert!(
        summary.contains("policy_proof_blocked_by_parity_gap=true"),
        "{summary}"
    );
    assert!(
        summary.contains(
            "next_pipeline=P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-EMITTED-LOOP-COUNTER-CARRIER"
        ),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_compact_generated_suffix_body_emitted_loop_counter_carrier_routes_counter_update(
) {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
        (28, ParsedOp::CallObjectMethod0ObjRet { prop_idx: 4 }),
        (
            30,
            ParsedOp::ForOfFastNext {
                iter_slot: 27,
                bind_slot: 29,
                done_target: 120,
                next_iter_target: 31,
            },
        ),
        (31, ParsedOp::LoadLocal(29)),
        (34, ParsedOp::LoadLocal(31)),
        (37, ParsedOp::SetPropOnObject(66)),
        (40, ParsedOp::Pop),
        (41, ParsedOp::LoadLocal(29)),
        (44, ParsedOp::LoadLocal(33)),
        (47, ParsedOp::SetPropOnObject(67)),
        (50, ParsedOp::Pop),
        (51, ParsedOp::LoadLocal(29)),
        (54, ParsedOp::LoadLocal(35)),
        (57, ParsedOp::SetPropOnObject(68)),
        (60, ParsedOp::Pop),
        (61, ParsedOp::Jump(30)),
        (120, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let contract =
        direct_object_field_rmw_compact_generated_suffix_body_emitted_loop_counter_carrier_contract(
            &parsed, &segments, 0,
        )
        .expect("compact generated suffix body should route to emitted counter update");

    assert_eq!(
        contract.first_missing,
        "direct-object-field-rmw-compact-generated-suffix-body-emitted-counter-update"
    );
    assert_eq!(
        contract.next_pipeline,
        "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-EMITTED-COUNTER-UPDATE"
    );
    assert_eq!(contract.suffix_own_segment_index, 2);
    assert_eq!(contract.per_iteration_write_count, 3);
    assert_eq!(contract.required_iteration_count, 5);
    assert_eq!(contract.expected_total_write_count, 15);
    assert_eq!(contract.observed_total_write_count, 1);
    assert_eq!(contract.missing_complete_suffix_iterations, 5);
    assert_eq!(contract.repeated_write_gap, 14);
    assert_eq!(
        contract.fact_source,
        "compact-loop-local-own-segment-publisher"
    );
    assert_eq!(
        contract.generated_consumer,
        "compact-generated-suffix-body-repeated-writeback-loop"
    );
    assert!(!contract.emitted_loop_counter_carrier_present);
    assert!(!contract.emitted_counter_update_present);
    assert_eq!(contract.counter_initial_value, 0);
    assert_eq!(contract.counter_terminal_value, 5);
    assert_eq!(contract.observed_counter_iterations, 0);
    assert_eq!(contract.required_counter_iterations, 5);
    assert!(!contract.loop_body_writeback_parity);
    assert!(contract.refusal_record_present);
    assert!(contract.rollout_refused_because_parity_missing);
    assert!(contract.write_count_parity_accumulator_present);
    assert!(contract.routes_back_to_tier_e_parity);
    assert!(contract.policy_proof_blocked_by_parity_gap);
    assert!(!contract.output_parity);
    assert!(!contract.generated_execution_parity_proven);
    assert!(contract.default_execution_withheld);
    assert!(
        direct_object_field_rmw_compact_generated_suffix_body_emitted_loop_counter_carrier_contract(
            &parsed, &segments, 1,
        )
        .is_none()
    );

    let summary =
        direct_object_field_rmw_compact_generated_suffix_body_emitted_loop_counter_carrier_contract_summary(
            &parsed, &segments, 0,
        );
    assert!(
        summary.contains("emitted_counter_update_present=false"),
        "{summary}"
    );
    assert!(summary.contains("refusal_record_present=true"), "{summary}");
    assert!(
        summary.contains("rollout_refused_because_parity_missing=true"),
        "{summary}"
    );
    assert!(
        summary.contains("write_count_parity_accumulator_present=true"),
        "{summary}"
    );
    assert!(
        summary.contains("policy_proof_blocked_by_parity_gap=true"),
        "{summary}"
    );
    assert!(
        summary.contains(
            "next_pipeline=P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-EMITTED-COUNTER-UPDATE"
        ),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_compact_generated_suffix_body_emitted_counter_update_routes_bound_check()
{
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
        (28, ParsedOp::CallObjectMethod0ObjRet { prop_idx: 4 }),
        (
            30,
            ParsedOp::ForOfFastNext {
                iter_slot: 27,
                bind_slot: 29,
                done_target: 120,
                next_iter_target: 31,
            },
        ),
        (31, ParsedOp::LoadLocal(29)),
        (34, ParsedOp::LoadLocal(31)),
        (37, ParsedOp::SetPropOnObject(66)),
        (40, ParsedOp::Pop),
        (41, ParsedOp::LoadLocal(29)),
        (44, ParsedOp::LoadLocal(33)),
        (47, ParsedOp::SetPropOnObject(67)),
        (50, ParsedOp::Pop),
        (51, ParsedOp::LoadLocal(29)),
        (54, ParsedOp::LoadLocal(35)),
        (57, ParsedOp::SetPropOnObject(68)),
        (60, ParsedOp::Pop),
        (61, ParsedOp::Jump(30)),
        (120, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let contract =
        direct_object_field_rmw_compact_generated_suffix_body_emitted_counter_update_contract(
            &parsed, &segments, 0,
        )
        .expect("compact generated suffix body should route to emitted counter bound check");

    assert_eq!(
        contract.first_missing,
        "direct-object-field-rmw-compact-generated-suffix-body-emitted-counter-bound-check"
    );
    assert_eq!(
        contract.next_pipeline,
        "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-EMITTED-COUNTER-BOUND-CHECK"
    );
    assert_eq!(contract.suffix_own_segment_index, 2);
    assert_eq!(contract.per_iteration_write_count, 3);
    assert_eq!(contract.required_iteration_count, 5);
    assert_eq!(contract.expected_total_write_count, 15);
    assert_eq!(contract.observed_total_write_count, 1);
    assert_eq!(contract.missing_complete_suffix_iterations, 5);
    assert_eq!(contract.repeated_write_gap, 14);
    assert_eq!(
        contract.fact_source,
        "compact-loop-local-own-segment-publisher"
    );
    assert_eq!(
        contract.generated_consumer,
        "compact-generated-suffix-body-repeated-writeback-loop"
    );
    assert!(!contract.emitted_counter_update_present);
    assert!(!contract.emitted_counter_bound_check_present);
    assert_eq!(contract.counter_initial_value, 0);
    assert_eq!(contract.counter_terminal_value, 5);
    assert_eq!(contract.observed_counter_iterations, 0);
    assert_eq!(contract.required_counter_iterations, 5);
    assert_eq!(contract.counter_iteration_gap, 5);
    assert!(!contract.loop_body_writeback_parity);
    assert!(contract.routes_back_to_tier_e_parity);
    assert!(!contract.output_parity);
    assert!(!contract.generated_execution_parity_proven);
    assert!(contract.default_execution_withheld);
    assert!(
        direct_object_field_rmw_compact_generated_suffix_body_emitted_counter_update_contract(
            &parsed, &segments, 1,
        )
        .is_none()
    );

    let summary =
        direct_object_field_rmw_compact_generated_suffix_body_emitted_counter_update_contract_summary(
            &parsed, &segments, 0,
        );
    assert!(
        summary.contains("emitted_counter_bound_check_present=false"),
        "{summary}"
    );
    assert!(
        summary.contains(
            "next_pipeline=P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-EMITTED-COUNTER-BOUND-CHECK"
        ),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_compact_generated_suffix_body_emitted_counter_bound_check_routes_loop_exit(
) {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
        (28, ParsedOp::CallObjectMethod0ObjRet { prop_idx: 4 }),
        (
            30,
            ParsedOp::ForOfFastNext {
                iter_slot: 27,
                bind_slot: 29,
                done_target: 120,
                next_iter_target: 31,
            },
        ),
        (31, ParsedOp::LoadLocal(29)),
        (34, ParsedOp::LoadLocal(31)),
        (37, ParsedOp::SetPropOnObject(66)),
        (40, ParsedOp::Pop),
        (41, ParsedOp::LoadLocal(29)),
        (44, ParsedOp::LoadLocal(33)),
        (47, ParsedOp::SetPropOnObject(67)),
        (50, ParsedOp::Pop),
        (51, ParsedOp::LoadLocal(29)),
        (54, ParsedOp::LoadLocal(35)),
        (57, ParsedOp::SetPropOnObject(68)),
        (60, ParsedOp::Pop),
        (61, ParsedOp::Jump(30)),
        (120, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let contract =
        direct_object_field_rmw_compact_generated_suffix_body_emitted_counter_bound_check_contract(
            &parsed, &segments, 0,
        )
        .expect("compact generated suffix body should route to emitted counter loop exit");

    assert_eq!(
        contract.first_missing,
        "direct-object-field-rmw-compact-generated-suffix-body-emitted-counter-loop-exit"
    );
    assert_eq!(
        contract.next_pipeline,
        "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-EMITTED-COUNTER-LOOP-EXIT"
    );
    assert_eq!(contract.suffix_own_segment_index, 2);
    assert_eq!(contract.per_iteration_write_count, 3);
    assert_eq!(contract.required_iteration_count, 5);
    assert_eq!(contract.expected_total_write_count, 15);
    assert_eq!(contract.observed_total_write_count, 1);
    assert_eq!(contract.missing_complete_suffix_iterations, 5);
    assert_eq!(contract.repeated_write_gap, 14);
    assert_eq!(
        contract.fact_source,
        "compact-loop-local-own-segment-publisher"
    );
    assert_eq!(
        contract.generated_consumer,
        "compact-generated-suffix-body-repeated-writeback-loop"
    );
    assert!(contract.emitted_counter_update_present);
    assert!(!contract.emitted_counter_bound_check_present);
    assert!(!contract.emitted_counter_loop_exit_present);
    assert_eq!(contract.counter_initial_value, 0);
    assert_eq!(contract.counter_terminal_value, 5);
    assert_eq!(contract.observed_counter_iterations, 0);
    assert_eq!(contract.required_counter_iterations, 5);
    assert_eq!(contract.counter_iteration_gap, 5);
    assert_eq!(contract.counter_bound_check_lower_bound, 0);
    assert_eq!(contract.counter_bound_check_upper_bound, 5);
    assert!(!contract.loop_body_writeback_parity);
    assert!(contract.routes_back_to_tier_e_parity);
    assert!(!contract.output_parity);
    assert!(!contract.generated_execution_parity_proven);
    assert!(contract.default_execution_withheld);
    assert!(
        direct_object_field_rmw_compact_generated_suffix_body_emitted_counter_bound_check_contract(
            &parsed, &segments, 1,
        )
        .is_none()
    );

    let summary =
        direct_object_field_rmw_compact_generated_suffix_body_emitted_counter_bound_check_contract_summary(
            &parsed, &segments, 0,
        );
    assert!(
        summary.contains("emitted_counter_update_present=true"),
        "{summary}"
    );
    assert!(
        summary.contains("emitted_counter_loop_exit_present=false"),
        "{summary}"
    );
    assert!(
        summary.contains(
            "next_pipeline=P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-EMITTED-COUNTER-LOOP-EXIT"
        ),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_compact_generated_suffix_body_emitted_counter_loop_exit_routes_writeback_parity(
) {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
        (28, ParsedOp::CallObjectMethod0ObjRet { prop_idx: 4 }),
        (
            30,
            ParsedOp::ForOfFastNext {
                iter_slot: 27,
                bind_slot: 29,
                done_target: 120,
                next_iter_target: 31,
            },
        ),
        (31, ParsedOp::LoadLocal(29)),
        (34, ParsedOp::LoadLocal(31)),
        (37, ParsedOp::SetPropOnObject(66)),
        (40, ParsedOp::Pop),
        (41, ParsedOp::LoadLocal(29)),
        (44, ParsedOp::LoadLocal(33)),
        (47, ParsedOp::SetPropOnObject(67)),
        (50, ParsedOp::Pop),
        (51, ParsedOp::LoadLocal(29)),
        (54, ParsedOp::LoadLocal(35)),
        (57, ParsedOp::SetPropOnObject(68)),
        (60, ParsedOp::Pop),
        (61, ParsedOp::Jump(30)),
        (120, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let contract =
        direct_object_field_rmw_compact_generated_suffix_body_emitted_counter_loop_exit_contract(
            &parsed, &segments, 0,
        )
        .expect("compact generated suffix body should route to loop body writeback parity");

    assert_eq!(
        contract.first_missing,
        "direct-object-field-rmw-compact-generated-suffix-body-loop-body-writeback-parity"
    );
    assert_eq!(
        contract.next_pipeline,
        "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-LOOP-BODY-WRITEBACK-PARITY"
    );
    assert_eq!(contract.suffix_own_segment_index, 2);
    assert_eq!(contract.per_iteration_write_count, 3);
    assert_eq!(contract.required_iteration_count, 5);
    assert_eq!(contract.expected_total_write_count, 15);
    assert_eq!(contract.observed_total_write_count, 1);
    assert_eq!(contract.missing_complete_suffix_iterations, 5);
    assert_eq!(contract.repeated_write_gap, 14);
    assert_eq!(
        contract.fact_source,
        "compact-loop-local-own-segment-publisher"
    );
    assert_eq!(
        contract.generated_consumer,
        "compact-generated-suffix-body-repeated-writeback-loop"
    );
    assert!(contract.emitted_counter_update_present);
    assert!(contract.emitted_counter_bound_check_present);
    assert!(!contract.emitted_counter_loop_exit_present);
    assert_eq!(contract.counter_initial_value, 0);
    assert_eq!(contract.counter_terminal_value, 5);
    assert_eq!(contract.observed_counter_iterations, 0);
    assert_eq!(contract.required_counter_iterations, 5);
    assert_eq!(contract.counter_iteration_gap, 5);
    assert_eq!(contract.counter_bound_check_lower_bound, 0);
    assert_eq!(contract.counter_bound_check_upper_bound, 5);
    assert_eq!(contract.loop_exit_target_pc, None);
    assert_eq!(contract.loop_backedge_pc, Some(61));
    assert!(!contract.loop_body_writeback_parity);
    assert!(contract.routes_back_to_tier_e_parity);
    assert!(!contract.output_parity);
    assert!(!contract.generated_execution_parity_proven);
    assert!(contract.default_execution_withheld);
    assert!(
        direct_object_field_rmw_compact_generated_suffix_body_emitted_counter_loop_exit_contract(
            &parsed, &segments, 1,
        )
        .is_none()
    );

    let summary =
        direct_object_field_rmw_compact_generated_suffix_body_emitted_counter_loop_exit_contract_summary(
            &parsed, &segments, 0,
        );
    assert!(
        summary.contains("emitted_counter_bound_check_present=true"),
        "{summary}"
    );
    assert!(summary.contains("loop_backedge_pc=Some(61)"), "{summary}");
    assert!(
        summary.contains(
            "next_pipeline=P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-LOOP-BODY-WRITEBACK-PARITY"
        ),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_compact_generated_suffix_body_loop_body_writeback_parity_routes_generated_execution_parity(
) {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
        (28, ParsedOp::CallObjectMethod0ObjRet { prop_idx: 4 }),
        (
            30,
            ParsedOp::ForOfFastNext {
                iter_slot: 27,
                bind_slot: 29,
                done_target: 120,
                next_iter_target: 31,
            },
        ),
        (31, ParsedOp::LoadLocal(29)),
        (34, ParsedOp::LoadLocal(31)),
        (37, ParsedOp::SetPropOnObject(66)),
        (40, ParsedOp::Pop),
        (41, ParsedOp::LoadLocal(29)),
        (44, ParsedOp::LoadLocal(33)),
        (47, ParsedOp::SetPropOnObject(67)),
        (50, ParsedOp::Pop),
        (51, ParsedOp::LoadLocal(29)),
        (54, ParsedOp::LoadLocal(35)),
        (57, ParsedOp::SetPropOnObject(68)),
        (60, ParsedOp::Pop),
        (61, ParsedOp::Jump(30)),
        (120, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let contract =
        direct_object_field_rmw_compact_generated_suffix_body_loop_body_writeback_parity_contract(
            &parsed, &segments, 0,
        )
        .expect("compact generated suffix body should route to generated execution parity");

    assert_eq!(
        contract.first_missing,
        "direct-object-field-rmw-compact-generated-suffix-body-generated-execution-parity"
    );
    assert_eq!(
        contract.next_pipeline,
        "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-GENERATED-EXECUTION-PARITY"
    );
    assert_eq!(contract.suffix_own_segment_index, 2);
    assert_eq!(contract.per_iteration_write_count, 3);
    assert_eq!(contract.required_iteration_count, 5);
    assert_eq!(contract.expected_total_write_count, 15);
    assert_eq!(contract.observed_total_write_count, 1);
    assert_eq!(contract.missing_complete_suffix_iterations, 5);
    assert_eq!(contract.repeated_write_gap, 14);
    assert_eq!(
        contract.fact_source,
        "compact-loop-local-own-segment-publisher"
    );
    assert_eq!(
        contract.generated_consumer,
        "compact-generated-suffix-body-repeated-writeback-loop"
    );
    assert!(contract.emitted_counter_update_present);
    assert!(contract.emitted_counter_bound_check_present);
    assert!(contract.emitted_counter_loop_exit_present);
    assert_eq!(contract.counter_initial_value, 0);
    assert_eq!(contract.counter_terminal_value, 5);
    assert_eq!(contract.observed_counter_iterations, 0);
    assert_eq!(contract.required_counter_iterations, 5);
    assert_eq!(contract.counter_iteration_gap, 5);
    assert_eq!(contract.counter_bound_check_lower_bound, 0);
    assert_eq!(contract.counter_bound_check_upper_bound, 5);
    assert_eq!(contract.loop_exit_target_pc, Some(120));
    assert_eq!(contract.loop_backedge_pc, Some(61));
    assert_eq!(contract.emitted_loop_body_writeback_count, 1);
    assert_eq!(contract.required_loop_body_writeback_count, 15);
    assert!(!contract.loop_body_writeback_parity);
    assert!(!contract.output_parity);
    assert!(contract.routes_back_to_tier_e_parity);
    assert!(!contract.generated_execution_parity_proven);
    assert!(contract.default_execution_withheld);
    assert!(
        direct_object_field_rmw_compact_generated_suffix_body_loop_body_writeback_parity_contract(
            &parsed, &segments, 1,
        )
        .is_none()
    );

    let summary =
        direct_object_field_rmw_compact_generated_suffix_body_loop_body_writeback_parity_contract_summary(
            &parsed, &segments, 0,
        );
    assert!(
        summary.contains("emitted_counter_loop_exit_present=true"),
        "{summary}"
    );
    assert!(
        summary.contains("required_loop_body_writeback_count=15"),
        "{summary}"
    );
    assert!(
        summary.contains(
            "next_pipeline=P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-GENERATED-EXECUTION-PARITY"
        ),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_compact_generated_suffix_body_generated_execution_parity_routes_gate() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
        (28, ParsedOp::CallObjectMethod0ObjRet { prop_idx: 4 }),
        (
            30,
            ParsedOp::ForOfFastNext {
                iter_slot: 27,
                bind_slot: 29,
                done_target: 120,
                next_iter_target: 31,
            },
        ),
        (31, ParsedOp::LoadLocal(29)),
        (34, ParsedOp::LoadLocal(31)),
        (37, ParsedOp::SetPropOnObject(66)),
        (40, ParsedOp::Pop),
        (41, ParsedOp::LoadLocal(29)),
        (44, ParsedOp::LoadLocal(33)),
        (47, ParsedOp::SetPropOnObject(67)),
        (50, ParsedOp::Pop),
        (51, ParsedOp::LoadLocal(29)),
        (54, ParsedOp::LoadLocal(35)),
        (57, ParsedOp::SetPropOnObject(68)),
        (60, ParsedOp::Pop),
        (61, ParsedOp::Jump(30)),
        (120, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let contract =
        direct_object_field_rmw_compact_generated_suffix_body_generated_execution_parity_contract(
            &parsed, &segments, 0,
        )
        .expect("compact generated suffix body should route to execution parity gate");

    assert_eq!(
        contract.first_missing,
        "direct-object-field-rmw-compact-generated-suffix-body-execution-parity-gate"
    );
    assert_eq!(
        contract.next_pipeline,
        "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-EXECUTION-PARITY-GATE"
    );
    assert_eq!(contract.suffix_own_segment_index, 2);
    assert_eq!(contract.per_iteration_write_count, 3);
    assert_eq!(contract.required_iteration_count, 5);
    assert_eq!(contract.expected_total_write_count, 15);
    assert_eq!(contract.observed_total_write_count, 1);
    assert_eq!(contract.missing_complete_suffix_iterations, 5);
    assert_eq!(contract.repeated_write_gap, 14);
    assert_eq!(
        contract.fact_source,
        "compact-loop-local-own-segment-publisher"
    );
    assert_eq!(
        contract.generated_consumer,
        "compact-generated-suffix-body-repeated-writeback-loop"
    );
    assert!(contract.emitted_counter_update_present);
    assert!(contract.emitted_counter_bound_check_present);
    assert!(contract.emitted_counter_loop_exit_present);
    assert_eq!(contract.emitted_loop_body_writeback_count, 1);
    assert_eq!(contract.required_loop_body_writeback_count, 15);
    assert!(!contract.loop_body_writeback_parity);
    assert!(!contract.output_parity);
    assert!(!contract.execution_parity_gate_present);
    assert!(!contract.generated_execution_parity_proven);
    assert!(contract.routes_back_to_tier_e_parity);
    assert!(contract.default_execution_withheld);
    assert!(
        direct_object_field_rmw_compact_generated_suffix_body_generated_execution_parity_contract(
            &parsed, &segments, 1,
        )
        .is_none()
    );

    let summary =
        direct_object_field_rmw_compact_generated_suffix_body_generated_execution_parity_contract_summary(
            &parsed, &segments, 0,
        );
    assert!(
        summary.contains("execution_parity_gate_present=false"),
        "{summary}"
    );
    assert!(
        summary.contains("generated_execution_parity_proven=false"),
        "{summary}"
    );
    assert!(
        summary.contains(
            "next_pipeline=P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-EXECUTION-PARITY-GATE"
        ),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_getprop_number_postwrite_payload_contract_names_site_aware_helper() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
        (28, ParsedOp::CallObjectMethod0ObjRet { prop_idx: 4 }),
        (
            30,
            ParsedOp::ForOfFastNext {
                iter_slot: 27,
                bind_slot: 29,
                done_target: 120,
                next_iter_target: 31,
            },
        ),
        (31, ParsedOp::LoadLocal(29)),
        (34, ParsedOp::LoadLocal(31)),
        (37, ParsedOp::SetPropOnObject(66)),
        (40, ParsedOp::LoadLocal(29)),
        (43, ParsedOp::LoadLocal(33)),
        (46, ParsedOp::SetPropOnObject(67)),
        (49, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let contract = direct_object_field_rmw_getprop_number_post_write_deopt_payload_contract(
        &parsed, &segments, 40,
    )
    .expect("postwrite getprop-number synthetic bailout should name site-aware payload ABI");

    assert_eq!(
        contract.first_missing,
        "direct-object-field-rmw-getprop-number-site-aware-helper-lowering"
    );
    assert_eq!(
        contract.next_pipeline,
        "P-LEJIT-NBODY-OBJECT-FIELD-RMW-GETPROP-NUMBER-SITE-AWARE-DEOPT-HELPER-2026-09-03"
    );
    assert_eq!(contract.helper_name, "jit_getprop_number_f64_on_object");
    assert_eq!(
        contract.required_helper_name,
        "jit_getprop_number_f64_on_object_with_deopt_site"
    );
    assert_eq!(contract.required_helper_arg_count, 4);
    assert_eq!(contract.receiver_arg_index, 0);
    assert_eq!(contract.prop_arg_index, 1);
    assert_eq!(contract.site_id_arg_index, 2);
    assert_eq!(contract.frame_base_arg_index, 3);
    assert_eq!(contract.post_write_resume_pc_count, 4);
    assert_eq!(contract.live_local_payload_count, 5);
    assert_eq!(contract.stack_depth, 0);
    assert_eq!(contract.synthetic_helper_resume_pc, 0);
    assert_eq!(contract.synthetic_helper_local_count, 0);
    assert_eq!(contract.synthetic_helper_stack_count, 0);
    assert!(contract.executable_emission_withheld);

    let summary = direct_object_field_rmw_getprop_number_post_write_deopt_payload_contract_summary(
        &parsed, &segments, 40,
    );
    assert!(
        summary.contains("required_helper_name=jit_getprop_number_f64_on_object_with_deopt_site"),
        "{summary}"
    );
    assert!(summary.contains("site_id_arg_index=2"), "{summary}");
    assert!(
        summary.contains("executable_emission_withheld=true"),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_getprop_number_postwrite_lowering_consumer_inherits_setprop_site() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
        (28, ParsedOp::CallObjectMethod0ObjRet { prop_idx: 4 }),
        (
            30,
            ParsedOp::ForOfFastNext {
                iter_slot: 27,
                bind_slot: 29,
                done_target: 120,
                next_iter_target: 31,
            },
        ),
        (31, ParsedOp::LoadLocal(29)),
        (34, ParsedOp::LoadLocal(31)),
        (37, ParsedOp::SetPropOnObject(66)),
        (40, ParsedOp::LoadLocal(29)),
        (43, ParsedOp::LoadLocal(33)),
        (46, ParsedOp::SetPropOnObject(67)),
        (49, ParsedOp::LoadLocal(29)),
        (52, ParsedOp::LoadLocal(35)),
        (55, ParsedOp::SetPropOnObject(68)),
        (58, ParsedOp::LoadLocal(29)),
        (61, ParsedOp::GetPropOnObject(68)),
        (64, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let contract = direct_object_field_rmw_getprop_number_post_write_lowering_consumer_contract(
        &parsed, &segments,
    )
    .expect("postwrite numeric GetProp should inherit owning SetProp deopt site");

    assert_eq!(
        contract.first_missing,
        "direct-object-field-rmw-getprop-number-generated-nan-deopt-check"
    );
    assert_eq!(
        contract.next_pipeline,
        "P-LEJIT-NBODY-OBJECT-FIELD-RMW-GETPROP-NUMBER-POSTWRITE-DEOPT-FIRE-EVIDENCE-2026-09-03"
    );
    assert_eq!(contract.setprop_site_index, 16);
    assert_eq!(contract.getprop_site_indices, vec![18]);
    assert_eq!(contract.inherited_postwrite_deopt_site_index, 4);
    assert_eq!(contract.helper_name, "jit_getprop_number_f64_on_object");
    assert_eq!(contract.deopt_helper_name, "deopt_trip_with_frame_base");
    assert!(contract.resumes_after_committed_write);
    assert!(contract.generated_emission_enabled);

    let summary =
        direct_object_field_rmw_getprop_number_post_write_lowering_consumer_contract_summary(
            &parsed, &segments,
        );
    assert!(summary.contains("setprop_site_index=16"), "{summary}");
    assert!(summary.contains("getprop_site_indices=[18]"), "{summary}");
    assert!(
        summary.contains("inherited_postwrite_deopt_site_index=4"),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_postwrite_synthetic_helper_blocker_names_getprop_resume_gap() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
        (28, ParsedOp::CallObjectMethod0ObjRet { prop_idx: 4 }),
        (
            30,
            ParsedOp::ForOfFastNext {
                iter_slot: 27,
                bind_slot: 29,
                done_target: 120,
                next_iter_target: 31,
            },
        ),
        (31, ParsedOp::LoadLocal(29)),
        (34, ParsedOp::LoadLocal(31)),
        (37, ParsedOp::SetPropOnObject(66)),
        (40, ParsedOp::LoadLocal(29)),
        (43, ParsedOp::LoadLocal(33)),
        (46, ParsedOp::SetPropOnObject(67)),
        (49, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let blocker =
        direct_object_field_rmw_post_write_synthetic_helper_resume_blocker(&parsed, &segments)
            .expect("iterator object-field RMW suffix should name synthetic helper resume gap");

    assert_eq!(
        blocker.first_missing,
        "direct-object-field-rmw-postwrite-synthetic-helper-resume-payload"
    );
    assert_eq!(
        blocker.next_pipeline,
        "P-LEJIT-NBODY-OBJECT-FIELD-RMW-POSTWRITE-RESUME-STATE-RECONSTRUCTION-2026-09-03"
    );
    assert_eq!(blocker.method_flow_site_count, 1);
    assert_eq!(blocker.fastnext_site_count, 1);
    assert_eq!(blocker.post_write_branch_site_count, 4);
    assert_eq!(blocker.synthetic_helper_site_count, 1);
    assert_eq!(
        blocker.synthetic_helper_names,
        vec!["runtime_getprop_number_f64_on_object"]
    );
    assert_eq!(blocker.observed_helper_id, 3);
    assert_eq!(blocker.observed_synthetic_resume_pc, 0);
    assert_eq!(blocker.observed_synthetic_local_count, 0);
    assert_eq!(blocker.observed_synthetic_stack_count, 0);
    assert!(blocker.raw_publisher_default_withheld);

    let summary = direct_object_field_rmw_post_write_synthetic_helper_resume_blocker_summary(
        &parsed, &segments,
    );
    assert!(
        summary.contains(
            "first_missing=direct-object-field-rmw-postwrite-synthetic-helper-resume-payload"
        ),
        "{summary}"
    );
    assert!(
        summary.contains("synthetic_helper_names=[\"runtime_getprop_number_f64_on_object\"]"),
        "{summary}"
    );
    assert!(
        summary.contains("observed_synthetic_resume_pc=0"),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_suffix_forof_continuation_routes_to_entry_descriptor_fact_source() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
        (28, ParsedOp::CallObjectMethod0ObjRet { prop_idx: 4 }),
        (
            30,
            ParsedOp::ForOfFastNext {
                iter_slot: 27,
                bind_slot: 29,
                done_target: 120,
                next_iter_target: 31,
            },
        ),
        (31, ParsedOp::LoadLocal(29)),
        (34, ParsedOp::LoadLocal(31)),
        (37, ParsedOp::SetPropOnObject(66)),
        (40, ParsedOp::Pop),
        (41, ParsedOp::LoadLocal(29)),
        (44, ParsedOp::LoadLocal(33)),
        (47, ParsedOp::SetPropOnObject(67)),
        (50, ParsedOp::Pop),
        (51, ParsedOp::LoadLocal(29)),
        (54, ParsedOp::LoadLocal(35)),
        (57, ParsedOp::SetPropOnObject(68)),
        (60, ParsedOp::Pop),
        (61, ParsedOp::Jump(30)),
        (120, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let contract =
        direct_object_field_rmw_suffix_forof_continuation_placement_contract(&parsed, &segments)
            .expect("suffix ForOf RMW body should name continuation placement receiver");

    assert_eq!(
        contract.first_missing,
        "direct-object-field-rmw-entry-descriptor-fact-source"
    );
    assert_eq!(
        contract.next_pipeline,
        "P-LEJIT-NBODY-OBJECT-FIELD-RMW-ENTRY-DESCRIPTOR-FACT-SOURCE-2026-09-03"
    );
    assert_eq!(contract.fastnext_site_index, 7);
    assert_eq!(contract.fastnext_pc, 30);
    assert_eq!(contract.next_iter_target, 31);
    assert_eq!(contract.suffix_first_setprop_site_index, 10);
    assert_eq!(contract.suffix_first_setprop_pc, 37);
    assert!(contract.suffix_first_setprop_followed_by_pop);
    assert_eq!(contract.suffix_backedge_site_index, 20);
    assert_eq!(contract.suffix_backedge_pc, 61);
    assert_eq!(contract.suffix_backedge_target, 30);
    assert!(contract.suffix_backedge_targets_fastnext);
    assert_eq!(contract.suffix_setprop_static_count, 3);
    assert_eq!(
        contract.observed_forced_generated_helper_calls_after_cache,
        1
    );
    assert_eq!(
        contract.observed_forced_generated_suffix_writes_after_cache,
        1
    );
    assert_eq!(
        contract.expected_suffix_helper_value_calls_for_five_bodies,
        5
    );
    assert!(!contract.default_admission_withheld);

    let summary = direct_object_field_rmw_suffix_forof_continuation_placement_contract_summary(
        &parsed, &segments,
    );
    assert!(
        summary.contains("first_missing=direct-object-field-rmw-entry-descriptor-fact-source"),
        "{summary}"
    );
    assert!(
        summary.contains(
            "next_pipeline=P-LEJIT-NBODY-OBJECT-FIELD-RMW-ENTRY-DESCRIPTOR-FACT-SOURCE-2026-09-03"
        ),
        "{summary}"
    );
    assert!(
        summary.contains("suffix_first_setprop_followed_by_pop=true"),
        "{summary}"
    );
    assert!(
        summary.contains("suffix_backedge_targets_fastnext=true"),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_entry_descriptor_fact_source_routes_to_own_segment_publication() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
        (28, ParsedOp::CallObjectMethod0ObjRet { prop_idx: 4 }),
        (
            30,
            ParsedOp::ForOfFastNext {
                iter_slot: 27,
                bind_slot: 29,
                done_target: 120,
                next_iter_target: 31,
            },
        ),
        (31, ParsedOp::LoadLocal(29)),
        (34, ParsedOp::LoadLocal(31)),
        (37, ParsedOp::SetPropOnObject(66)),
        (40, ParsedOp::Pop),
        (41, ParsedOp::LoadLocal(29)),
        (44, ParsedOp::LoadLocal(33)),
        (47, ParsedOp::SetPropOnObject(67)),
        (50, ParsedOp::Pop),
        (51, ParsedOp::LoadLocal(29)),
        (54, ParsedOp::LoadLocal(35)),
        (57, ParsedOp::SetPropOnObject(68)),
        (60, ParsedOp::Pop),
        (61, ParsedOp::Jump(30)),
        (120, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let contract = direct_object_field_rmw_entry_descriptor_fact_source_contract(
        &parsed,
        &segments,
        0,
    )
    .expect("entry with own RMW segments but no transported facts should route to own segment publication");

    assert_eq!(
        contract.first_missing,
        "direct-object-field-rmw-loop-local-own-segment-runtime-publisher-consumption"
    );
    assert_eq!(
        contract.next_pipeline,
        "P-LEJIT-NBODY-OBJECT-FIELD-RMW-LOOP-LOCAL-OWN-SEGMENT-RUNTIME-PUBLISHER-CONSUMPTION-2026-09-04"
    );
    assert_eq!(contract.own_segment_fact_count, 2);
    assert_eq!(contract.transported_descriptor_fact_count, 0);
    assert!(contract.suffix_forof_continuation_present);
    assert!(!contract.existing_entry_publisher_walks_transported_descriptor_facts_only);
    assert!(!contract.requires_loop_local_own_segment_publication_coordinate);
    assert!(contract.own_segment_runtime_publisher_available);
    assert!(contract.executable_emission_withheld);

    assert!(
        direct_object_field_rmw_entry_descriptor_fact_source_contract(&parsed, &segments, 1)
            .is_none()
    );

    let summary = direct_object_field_rmw_entry_descriptor_fact_source_contract_summary(
        &parsed, &segments, 0,
    );
    assert!(
        summary.contains(
            "first_missing=direct-object-field-rmw-loop-local-own-segment-runtime-publisher-consumption"
        ),
        "{summary}"
    );
    assert!(
        summary.contains(
            "next_pipeline=P-LEJIT-NBODY-OBJECT-FIELD-RMW-LOOP-LOCAL-OWN-SEGMENT-RUNTIME-PUBLISHER-CONSUMPTION-2026-09-04"
        ),
        "{summary}"
    );
    assert!(summary.contains("own_segment_fact_count=2"), "{summary}");
    assert!(
        summary.contains("transported_descriptor_fact_count=0"),
        "{summary}"
    );
    assert!(
        summary.contains("own_segment_runtime_publisher_available=true"),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_iterator_prewrite_admission_falsifier_names_output_divergence() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
        (28, ParsedOp::CallObjectMethod0ObjRet { prop_idx: 4 }),
        (
            30,
            ParsedOp::ForOfFastNext {
                iter_slot: 27,
                bind_slot: 29,
                done_target: 120,
                next_iter_target: 31,
            },
        ),
        (31, ParsedOp::LoadLocal(29)),
        (34, ParsedOp::LoadLocal(31)),
        (37, ParsedOp::SetPropOnObject(66)),
        (40, ParsedOp::LoadLocal(29)),
        (43, ParsedOp::LoadLocal(33)),
        (46, ParsedOp::SetPropOnObject(67)),
        (49, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let falsifier =
        direct_object_field_rmw_iterator_prewrite_admission_falsifier(&parsed, &segments)
            .expect("iterator prewrite admission should carry the negative nbody witness");

    assert_eq!(
        falsifier.first_missing,
        "direct-object-field-rmw-iterator-suffix-writeback-correctness-proof"
    );
    assert_eq!(
        falsifier.next_pipeline,
        "P-LEJIT-OBJECT-FIELD-RMW-ITERATION-SUFFIX-WRITEBACK-CONTROL-2026-09-02"
    );
    assert_eq!(falsifier.method_flow_site_count, 1);
    assert_eq!(falsifier.fastnext_site_count, 1);
    assert_eq!(falsifier.prewrite_branch_sites, 4);
    assert!(falsifier.branch_resume_contract_present);
    assert_eq!(falsifier.observed_node_output, "nbody -0.169071691");
    assert_eq!(
        falsifier.observed_forced_prewrite_output,
        "nbody -0.169029039"
    );
    assert!(falsifier.default_admission_withheld);

    let summary =
        direct_object_field_rmw_iterator_prewrite_admission_falsifier_summary(&parsed, &segments);
    assert!(
        summary.contains("observed_forced_prewrite_output=nbody -0.169029039"),
        "{summary}"
    );
    assert!(
        summary.contains("default_admission_withheld=true"),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_pre_write_stack_resume_maps_setprop_operands() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
        (28, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let contract = direct_object_field_rmw_pre_write_stack_resume_contract(&parsed, &segments)
        .expect("pre-write status misses can resume at SetProp with stack operands");

    assert_eq!(
        contract.first_missing,
        "direct-object-field-rmw-pre-write-stack-deopt-site-registration"
    );
    assert_eq!(contract.branch_site_to_resume_pc, vec![(2, 16), (5, 25)]);
    assert_eq!(
        contract.branch_site_to_helper_args,
        vec![(2, 0, 3, 12), (5, 1, 5, 14)]
    );
    assert_eq!(contract.stack_depth, 2);
    assert!(contract.prior_committed_writes_preserved);
    assert!(contract.requires_pre_write_deopt_site_registration);
    assert!(contract.requires_executable_branch_emission);
    for (_, stack_slots) in &contract.branch_site_to_stack_slots {
        assert_eq!(
            stack_slots,
            &vec![
                crate::deopt::DeoptLiveLocal {
                    interp_slot: 0,
                    jit_location: crate::deopt::JitLocation::Register(0),
                },
                crate::deopt::DeoptLiveLocal {
                    interp_slot: 1,
                    jit_location: crate::deopt::JitLocation::Register(1),
                },
            ]
        );
    }

    let summary =
        direct_object_field_rmw_pre_write_stack_resume_contract_summary(&parsed, &segments);
    assert!(
        summary.contains("branch_site_to_resume_pc=[(2, 16), (5, 25)]"),
        "{summary}"
    );
    assert!(summary.contains("stack_depth=2"), "{summary}");
}

#[test]
fn getprop_number_pre_write_contract_maps_pending_setprop_receiver_stack() {
    let parsed = vec![
        (22, ParsedOp::PushThis),
        (23, ParsedOp::PushThis),
        (24, ParsedOp::GetPropOnObject(67)),
        (27, ParsedOp::PushI32(1)),
        (32, ParsedOp::Add),
        (33, ParsedOp::SetPropOnObject(67)),
        (36, ParsedOp::Pop),
    ];

    let contracts =
        direct_object_field_rmw_getprop_number_pre_write_lowering_consumer_contracts(&parsed);
    assert_eq!(contracts.len(), 1);
    let contract = &contracts[0];
    assert_eq!(
        contract.first_missing,
        "direct-object-field-rmw-getprop-number-prewrite-site-aware-deopt-helper"
    );
    assert_eq!(
        contract.next_pipeline,
        "P-LEJIT-V8-WEBTOOLING-NUMERIC-GETPROP-POS-DEOPT-PAYLOAD-2026-09-11"
    );
    assert_eq!(contract.getprop_site_index, 2);
    assert_eq!(contract.getprop_pc, 24);
    assert_eq!(contract.setprop_site_index, 5);
    assert_eq!(contract.prop_idx, 67);
    assert_eq!(contract.resume_pc, 24);
    assert_eq!(contract.stack_depth, 2);
    assert_eq!(
        contract.required_helper_name,
        "jit_getprop_number_f64_on_object_with_deopt_site"
    );
    assert_eq!(contract.deopt_site.resume_pc, 24);
    assert_eq!(contract.deopt_site.stack_depth, 2);
    assert_eq!(contract.deopt_site.live_locals.len(), 0);
    assert_eq!(contract.deopt_site.stack_slots.len(), 2);
    assert_eq!(
        contract.deopt_site.stack_slots[0].jit_location,
        crate::deopt::JitLocation::StackSlot(0)
    );
    assert_eq!(
        contract.deopt_site.stack_slots[1].jit_location,
        crate::deopt::JitLocation::StackSlot(8)
    );
    assert_eq!(contract.frame_base_deopt_plan.helper_arg_count, 4);
    assert_eq!(
        contract.frame_base_deopt_plan.helper_name,
        "jit_getprop_number_f64_on_object_with_deopt_site"
    );
    assert_eq!(
        contract
            .frame_base_deopt_plan
            .expression_payload_slots
            .len(),
        2
    );
    assert!(!contract.frame_base_deopt_plan.expression_payload_slots[0].f64_bitcast);
    assert!(!contract.frame_base_deopt_plan.expression_payload_slots[1].f64_bitcast);

    let summary =
        direct_object_field_rmw_getprop_number_pre_write_lowering_consumer_contract_summary(
            &parsed,
        );
    assert!(summary.contains("getprop_site_index=2"), "{summary}");
    assert!(summary.contains("stack_depth=2"), "{summary}");
    assert!(
        summary.contains("required_helper_name=jit_getprop_number_f64_on_object_with_deopt_site"),
        "{summary}"
    );
}

#[test]
fn direct_object_field_rmw_pre_write_live_local_frame_base_names_payload() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
        (28, ParsedOp::LoadLocal(1)),
        (31, ParsedOp::LoadLocal(2)),
        (34, ParsedOp::LoadLocal(3)),
        (37, ParsedOp::LoadLocal(4)),
        (40, ParsedOp::LoadLocal(5)),
        (43, ParsedOp::LoadLocal(6)),
        (46, ParsedOp::LoadLocal(7)),
        (49, ParsedOp::Return),
    ];

    let segments = direct_object_field_rmw_segments(&parsed);
    let contract =
        direct_object_field_rmw_pre_write_live_local_frame_base_contract(&parsed, &segments, 16)
            .expect("pre-write SetProp route names live locals at each resume pc");

    assert_eq!(
        contract.first_missing,
        "direct-object-field-rmw-pre-write-expression-frame-base-emitter"
    );
    assert_eq!(contract.register_payload_capacity_for_locals, 8);
    assert_eq!(contract.call_frame_register_capacity, 8);
    assert!(contract.requires_frame_base_helper);
    assert!(contract.requires_expression_aware_deopt_emitter);
    assert_eq!(
        contract.branch_site_to_live_local_slots,
        vec![
            (2, vec![1, 2, 3, 4, 5, 6, 7, 14]),
            (5, vec![1, 2, 3, 4, 5, 6, 7])
        ]
    );
    assert_eq!(
        contract.branch_site_to_memory_payload_slots,
        vec![(2, vec![]), (5, vec![])]
    );

    let summary = direct_object_field_rmw_pre_write_live_local_frame_base_contract_summary(
        &parsed, &segments, 16,
    );
    assert!(
        summary.contains("register_payload_capacity_for_locals=8"),
        "{summary}"
    );
    assert!(
        summary.contains("branch_site_to_memory_payload_slots=[(2, []), (5, [])]"),
        "{summary}"
    );
}

#[test]
fn object_field_rmw_deopt_domain_maps_partition_live_locals_and_stack_lanes() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(5)),
        (22, ParsedOp::LoadLocal(14)),
        (25, ParsedOp::SetPropOnObject(72)),
        (28, ParsedOp::LoadLocal(1)),
        (31, ParsedOp::LoadLocal(2)),
        (34, ParsedOp::LoadLocal(3)),
        (37, ParsedOp::LoadLocal(4)),
        (40, ParsedOp::LoadLocal(5)),
        (43, ParsedOp::LoadLocal(6)),
        (46, ParsedOp::LoadLocal(7)),
        (49, ParsedOp::Return),
    ];
    let segments = direct_object_field_rmw_segments(&parsed);
    let mut domains = vec![LocalDomain::RawF64; 16];
    domains[3] = LocalDomain::ObjectBits;
    domains[5] = LocalDomain::ObjectBits;
    domains[1] = LocalDomain::NumberF64;
    domains[2] = LocalDomain::SafeI64;
    domains[4] = LocalDomain::NumberF64;
    domains[6] = LocalDomain::NumberF64;
    domains[7] = LocalDomain::NumberF64;
    domains[14] = LocalDomain::NumberF64;

    let maps = object_field_rmw_deopt_domain_maps(&parsed, &segments, &[], 16, Some(&domains));

    assert_eq!(maps.len(), 4);
    assert_eq!(maps[0].resume_pc, 16);
    assert_eq!(maps[0].object_local_slots, vec![3, 5]);
    assert_eq!(maps[0].numeric_local_slots, vec![1, 2, 4, 6, 7, 14]);
    assert_eq!(maps[0].f64_bits_local_slots, vec![1, 4, 6, 7, 14]);
    assert!(maps[0].owned_string_local_slots.is_empty());
    assert_eq!(
        maps[0].materialized_local_slots,
        vec![1, 2, 3, 4, 5, 6, 7, 14]
    );
    assert_eq!(maps[0].object_stack_indices, vec![0]);
    assert_eq!(maps[0].f64_bits_stack_indices, vec![1]);
    assert!(maps[0].ready_for_mixed_domain_frame_snapshot);
    assert_eq!(maps[1].resume_pc, 25);
    assert_eq!(maps[1].object_local_slots, vec![3, 5]);
    assert_eq!(maps[1].numeric_local_slots, vec![1, 2, 4, 6, 7]);
    assert_eq!(maps[1].f64_bits_local_slots, vec![1, 4, 6, 7]);
    assert!(maps[1].owned_string_local_slots.is_empty());
    assert!(maps[1].ready_for_mixed_domain_frame_snapshot);
    let zero_stack_maps = maps
        .iter()
        .filter(|map| map.object_stack_indices.is_empty() && map.f64_bits_stack_indices.is_empty())
        .collect::<Vec<_>>();
    assert_eq!(zero_stack_maps.len(), 2);
    assert!(zero_stack_maps.iter().any(|map| {
        map.object_local_slots == vec![3]
            && map.numeric_local_slots == vec![12]
            && map.f64_bits_local_slots == vec![12]
            && map.owned_string_local_slots.is_empty()
            && map.materialized_local_slots == vec![3, 12]
            && map.ready_for_mixed_domain_frame_snapshot
    }));
    assert!(zero_stack_maps.iter().any(|map| {
        map.object_local_slots == vec![5]
            && map.numeric_local_slots == vec![14]
            && map.f64_bits_local_slots == vec![14]
            && map.owned_string_local_slots.is_empty()
            && map.materialized_local_slots == vec![5, 14]
            && map.ready_for_mixed_domain_frame_snapshot
    }));
}

#[test]
fn post_write_domain_map_does_not_shadow_incompatible_emitted_helper_exit() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::LoadLocal(12)),
        (16, ParsedOp::SetPropOnObject(70)),
        (19, ParsedOp::LoadLocal(0)),
        (22, ParsedOp::Return),
    ];
    let segments = direct_object_field_rmw_segments(&parsed);
    let deopt_sites = vec![crate::deopt::DeoptSite {
        reason: crate::deopt::DeoptReason::RuntimeHelperBailout {
            helper_id: crate::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
        },
        resume_pc: 19,
        live_locals: vec![
            crate::deopt::DeoptLiveLocal {
                interp_slot: 0,
                jit_location: crate::deopt::JitLocation::Register(0),
            },
            crate::deopt::DeoptLiveLocal {
                interp_slot: 1,
                jit_location: crate::deopt::JitLocation::Register(1),
            },
        ],
        stack_depth: 0,
        stack_slots: Vec::new(),
    }];
    let mut domains = vec![LocalDomain::RawF64; 13];
    domains[0] = LocalDomain::ObjectBits;
    domains[3] = LocalDomain::ObjectBits;

    let maps = object_field_rmw_deopt_domain_maps(
        &parsed,
        &segments,
        &deopt_sites,
        domains.len(),
        Some(&domains),
    );

    let maps_at_resume = maps
        .iter()
        .filter(|map| map.resume_pc == 19)
        .collect::<Vec<_>>();
    assert_eq!(maps_at_resume.len(), 1);
    assert_eq!(maps_at_resume[0].materialized_local_slots, vec![0, 1]);
    assert_eq!(maps_at_resume[0].object_local_slots, vec![0]);
    assert_eq!(maps_at_resume[0].numeric_local_slots, vec![1]);
    assert!(maps_at_resume[0].object_stack_indices.is_empty());
    assert!(maps_at_resume[0].f64_bits_stack_indices.is_empty());
}

#[test]
fn object_field_rmw_domain_maps_publish_forof_fastnext_live_local_domains() {
    let parsed = vec![
        (
            41,
            ParsedOp::ForOfFastNext {
                iter_slot: 2,
                bind_slot: 3,
                done_target: 97,
                next_iter_target: 52,
            },
        ),
        (52, ParsedOp::LoadLocal(2)),
        (55, ParsedOp::LoadLocal(3)),
    ];
    let mut domains = vec![LocalDomain::RawF64; 11];
    domains[1] = LocalDomain::SafeI64;
    domains[2] = LocalDomain::ObjectBits;
    domains[9] = LocalDomain::SafeI64;
    domains[10] = LocalDomain::SafeI64;
    let deopt_sites = vec![crate::deopt::DeoptSite {
        reason: crate::deopt::DeoptReason::SideEffectCallError { call_pc: 41 },
        resume_pc: 41,
        live_locals: vec![
            crate::deopt::DeoptLiveLocal {
                interp_slot: 1,
                jit_location: crate::deopt::JitLocation::Register(0),
            },
            crate::deopt::DeoptLiveLocal {
                interp_slot: 2,
                jit_location: crate::deopt::JitLocation::Register(1),
            },
            crate::deopt::DeoptLiveLocal {
                interp_slot: 9,
                jit_location: crate::deopt::JitLocation::Register(2),
            },
            crate::deopt::DeoptLiveLocal {
                interp_slot: 10,
                jit_location: crate::deopt::JitLocation::Register(3),
            },
        ],
        stack_depth: 0,
        stack_slots: Vec::new(),
    }];

    let maps = object_field_rmw_deopt_domain_maps(&parsed, &[], &deopt_sites, 11, Some(&domains));

    assert!(maps.iter().any(|map| {
        map.resume_pc == 41
            && map.object_local_slots == vec![2]
            && map.numeric_local_slots == vec![1, 9, 10]
            && map.f64_bits_local_slots.is_empty()
            && map.materialized_local_slots == vec![1, 2, 9, 10]
            && map.ready_for_mixed_domain_frame_snapshot
    }));
}

#[test]
fn object_field_rmw_domain_maps_publish_object_getprop_contract_without_mixed_domains() {
    let parsed = vec![
        (0, ParsedOp::LoadArg(0)),
        (3, ParsedOp::InitLocal(0)),
        (7, ParsedOp::LoadArg(1)),
        (10, ParsedOp::InitLocal(1)),
        (37, ParsedOp::PushThis),
        (38, ParsedOp::GetPropOnObject(68)),
        (41, ParsedOp::Dup),
        (42, ParsedOp::IcMethodResolve(5)),
        (45, ParsedOp::LoadLocal(1)),
        (48, ParsedOp::IcMethodCall(5)),
        (50, ParsedOp::Pop),
    ];

    let maps = object_field_rmw_deopt_domain_maps(&parsed, &[], &[], 2, None);

    assert_eq!(maps.len(), 1);
    assert_eq!(maps[0].resume_pc, 37);
    assert_eq!(maps[0].object_local_slots, vec![1]);
    assert!(maps[0].numeric_local_slots.is_empty());
    assert!(maps[0].f64_bits_local_slots.is_empty());
    assert!(maps[0].owned_string_local_slots.is_empty());
    assert_eq!(maps[0].materialized_local_slots, vec![1]);
    assert!(maps[0].object_stack_indices.is_empty());
    assert!(maps[0].f64_bits_stack_indices.is_empty());
    assert!(maps[0].ready_for_mixed_domain_frame_snapshot);
}

#[test]
fn object_field_rmw_domain_maps_publish_numeric_getprop_prewrite_stack_contract() {
    let parsed = vec![
        (22, ParsedOp::PushThis),
        (23, ParsedOp::PushThis),
        (24, ParsedOp::GetPropOnObject(67)),
        (27, ParsedOp::PushI32(1)),
        (32, ParsedOp::Add),
        (33, ParsedOp::SetPropOnObject(67)),
        (36, ParsedOp::Pop),
    ];

    let maps = object_field_rmw_deopt_domain_maps(&parsed, &[], &[], 0, None);

    assert_eq!(maps.len(), 1);
    assert_eq!(maps[0].resume_pc, 24);
    assert!(maps[0].object_local_slots.is_empty());
    assert!(maps[0].numeric_local_slots.is_empty());
    assert!(maps[0].owned_string_local_slots.is_empty());
    assert!(maps[0].materialized_local_slots.is_empty());
    assert_eq!(maps[0].object_stack_indices, vec![0]);
    assert_eq!(maps[0].f64_bits_stack_indices, vec![1]);
    assert!(maps[0].ready_for_mixed_domain_frame_snapshot);
}

#[test]
fn object_field_rmw_domain_maps_publish_object_rhs_setprop_stack_contract() {
    let parsed = vec![
        (0, ParsedOp::PushThis),
        (1, ParsedOp::NewArrayEmpty),
        (2, ParsedOp::SetPropOnObject(68)),
        (5, ParsedOp::Pop),
    ];

    assert_eq!(
        setprop_prewrite_object_stack_indices(&parsed, 2, true),
        vec![0, 1]
    );
    assert!(setprop_prewrite_object_stack_indices(&parsed, 2, false).is_empty());
}

#[test]
fn object_field_rmw_domain_maps_publish_entry_this_parser_state_rmw_rows() {
    let parsed = vec![
        (0, ParsedOp::LoadArg(0)),
        (3, ParsedOp::InitLocal(0)),
        (7, ParsedOp::LoadArg(1)),
        (10, ParsedOp::InitLocal(1)),
        (22, ParsedOp::PushThis),
        (23, ParsedOp::PushThis),
        (24, ParsedOp::GetPropOnObject(67)),
        (27, ParsedOp::PushI32(1)),
        (32, ParsedOp::Add),
        (33, ParsedOp::SetPropOnObject(67)),
        (36, ParsedOp::Pop),
        (37, ParsedOp::PushThis),
        (38, ParsedOp::GetPropOnObject(68)),
        (41, ParsedOp::Dup),
        (42, ParsedOp::IcMethodResolve(5)),
        (45, ParsedOp::LoadLocal(1)),
        (48, ParsedOp::IcMethodCall(5)),
        (50, ParsedOp::Pop),
    ];
    let segments = direct_object_field_rmw_segments(&parsed);

    let maps = object_field_rmw_deopt_domain_maps(&parsed, &segments, &[], 2, None);

    assert!(maps.iter().any(|map| {
        map.resume_pc == 33
            && map.object_local_slots == vec![1]
            && map.materialized_local_slots == vec![1]
            && map.object_stack_indices == vec![0]
            && map.f64_bits_stack_indices == vec![1]
            && map.ready_for_mixed_domain_frame_snapshot
    }));
    assert!(maps.iter().any(|map| {
        map.resume_pc == 36
            && map.object_local_slots == vec![1]
            && map.materialized_local_slots == vec![1]
            && map.object_stack_indices.is_empty()
            && map.f64_bits_stack_indices.is_empty()
            && map.ready_for_mixed_domain_frame_snapshot
    }));
}

#[test]
fn object_field_rmw_domain_maps_publish_stackless_segment_without_mixed_domains() {
    let parsed = vec![
        (0, ParsedOp::LoadArg(0)),
        (3, ParsedOp::InitLocal(3)),
        (6, ParsedOp::LoadArg(1)),
        (9, ParsedOp::InitLocal(5)),
        (12, ParsedOp::LoadLocal(3)),
        (15, ParsedOp::GetPropOnObject(67)),
        (18, ParsedOp::LoadLocal(5)),
        (21, ParsedOp::Add),
        (22, ParsedOp::LoadLocal(3)),
        (25, ParsedOp::LoadLocal(5)),
        (28, ParsedOp::SetPropOnObject(67)),
        (31, ParsedOp::Pop),
    ];
    let segments = direct_object_field_rmw_segments(&parsed);

    let maps = object_field_rmw_deopt_domain_maps(&parsed, &segments, &[], 6, None);

    assert!(maps.iter().any(|map| {
        map.resume_pc == 15
            && map.object_local_slots.is_empty()
            && map.numeric_local_slots.is_empty()
            && map.f64_bits_local_slots.is_empty()
            && map.owned_string_local_slots.is_empty()
            && map.materialized_local_slots == vec![3, 5]
            && map.object_stack_indices.is_empty()
            && map.f64_bits_stack_indices.is_empty()
            && map.ready_for_mixed_domain_frame_snapshot
    }));
}

#[test]
fn object_field_rmw_domain_maps_publish_uncovered_stackless_segment_with_mixed_domains() {
    let parsed = vec![
        (0, ParsedOp::LoadArg(0)),
        (3, ParsedOp::InitLocal(3)),
        (6, ParsedOp::LoadArg(1)),
        (9, ParsedOp::InitLocal(5)),
        (12, ParsedOp::LoadLocal(3)),
        (15, ParsedOp::GetPropOnObject(67)),
        (18, ParsedOp::LoadLocal(5)),
        (21, ParsedOp::Add),
        (22, ParsedOp::LoadLocal(3)),
        (25, ParsedOp::LoadLocal(5)),
        (28, ParsedOp::SetPropOnObject(67)),
        (31, ParsedOp::Pop),
    ];
    let segments = direct_object_field_rmw_segments(&parsed);
    let mut domains = vec![LocalDomain::RawF64; 6];
    domains[3] = LocalDomain::ObjectBits;
    domains[5] = LocalDomain::SafeI64;

    let maps = object_field_rmw_deopt_domain_maps(&parsed, &segments, &[], 6, Some(&domains));

    assert!(maps.iter().any(|map| {
        map.resume_pc == 15
            && map.object_local_slots == vec![3]
            && map.numeric_local_slots == vec![5]
            && map.f64_bits_local_slots.is_empty()
            && map.owned_string_local_slots.is_empty()
            && map.materialized_local_slots == vec![3, 5]
            && map.object_stack_indices.is_empty()
            && map.f64_bits_stack_indices.is_empty()
            && map.ready_for_mixed_domain_frame_snapshot
    }));
}

#[test]
fn object_field_rmw_domain_maps_publish_callmethod6_stack_prefix_domain_map() {
    let parsed = vec![(222, ParsedOp::CallObjectMethod6MixedVoid { prop_idx: 68 })];
    let deopt_sites = vec![crate::deopt::DeoptSite {
        reason: crate::deopt::DeoptReason::SideEffectCallError { call_pc: 220 },
        resume_pc: 222,
        live_locals: Vec::new(),
        stack_depth: 7,
        stack_slots: (0..7)
            .map(|idx| crate::deopt::DeoptLiveLocal {
                interp_slot: idx as u16,
                jit_location: crate::deopt::JitLocation::StackSlot(idx * 8),
            })
            .collect(),
    }];

    let domains = Vec::new();
    let maps = object_field_rmw_deopt_domain_maps(&parsed, &[], &deopt_sites, 0, Some(&domains));

    assert_eq!(maps.len(), 1);
    assert_eq!(maps[0].resume_pc, 222);
    assert!(maps[0].object_stack_indices.is_empty());
    assert_eq!(maps[0].f64_bits_stack_indices, vec![0, 1, 4, 5, 6]);
    assert_eq!(maps[0].owned_string_stack_indices, vec![3]);
    assert!(maps[0].ready_for_mixed_domain_frame_snapshot);
}

#[test]
fn object_field_rmw_domain_maps_publish_stackless_helper86018_live_local_resume() {
    let parsed = vec![(14, ParsedOp::InitLocal(5)), (29, ParsedOp::LoadLocal(5))];
    let deopt_sites = vec![
        crate::deopt::DeoptSite {
            reason: crate::deopt::DeoptReason::RuntimeHelperBailout {
                helper_id: crate::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
            },
            resume_pc: 14,
            live_locals: vec![
                crate::deopt::DeoptLiveLocal {
                    interp_slot: 0,
                    jit_location: crate::deopt::JitLocation::Register(0),
                },
                crate::deopt::DeoptLiveLocal {
                    interp_slot: 1,
                    jit_location: crate::deopt::JitLocation::Register(1),
                },
                crate::deopt::DeoptLiveLocal {
                    interp_slot: 5,
                    jit_location: crate::deopt::JitLocation::Register(2),
                },
            ],
            stack_depth: 0,
            stack_slots: Vec::new(),
        },
        crate::deopt::DeoptSite {
            reason: crate::deopt::DeoptReason::RuntimeHelperBailout {
                helper_id: crate::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
            },
            resume_pc: 29,
            live_locals: vec![
                crate::deopt::DeoptLiveLocal {
                    interp_slot: 0,
                    jit_location: crate::deopt::JitLocation::Register(0),
                },
                crate::deopt::DeoptLiveLocal {
                    interp_slot: 1,
                    jit_location: crate::deopt::JitLocation::Register(1),
                },
                crate::deopt::DeoptLiveLocal {
                    interp_slot: 5,
                    jit_location: crate::deopt::JitLocation::Register(2),
                },
            ],
            stack_depth: 0,
            stack_slots: Vec::new(),
        },
    ];
    let mut domains = vec![LocalDomain::RawF64; 6];
    domains[0] = LocalDomain::ObjectBits;
    domains[1] = LocalDomain::NumberF64;
    domains[5] = LocalDomain::NumberF64;

    let maps = object_field_rmw_deopt_domain_maps(&parsed, &[], &deopt_sites, 6, Some(&domains));

    let init_map = maps
        .iter()
        .find(|map| map.resume_pc == 14)
        .expect("stackless helper86018 InitLocal resume should publish a domain map");
    assert_eq!(init_map.object_local_slots, vec![0]);
    assert_eq!(init_map.numeric_local_slots, vec![1, 5]);
    assert_eq!(init_map.f64_bits_local_slots, vec![1, 5]);
    assert_eq!(init_map.materialized_local_slots, vec![0, 1, 5]);
    assert!(init_map.object_stack_indices.is_empty());
    assert!(init_map.f64_bits_stack_indices.is_empty());
    assert!(init_map.owned_string_stack_indices.is_empty());
    assert!(init_map.ready_for_mixed_domain_frame_snapshot);

    let load_map = maps
        .iter()
        .find(|map| map.resume_pc == 29)
        .expect("stackless helper86018 LoadLocal resume should publish a domain map");
    assert_eq!(load_map.object_local_slots, vec![0]);
    assert_eq!(load_map.numeric_local_slots, vec![1, 5]);
    assert_eq!(load_map.f64_bits_local_slots, vec![1, 5]);
    assert_eq!(load_map.materialized_local_slots, vec![0, 1, 5]);
    assert!(load_map.ready_for_mixed_domain_frame_snapshot);
}

#[test]
fn callmethod_stack_prefix_domain_map_gap_names_countframes_loadlocal_resume() {
    let parsed = vec![
        (132, ParsedOp::LoadLocal(1)),
        (135, ParsedOp::FunctionCallMethod { receiver_slot: 0 }),
        (143, ParsedOp::Pop),
        (146, ParsedOp::LoadLocal(0)),
        (149, ParsedOp::ResetLocalCellNop),
    ];
    let deopt_site = crate::deopt::DeoptSite {
        reason: crate::deopt::DeoptReason::SideEffectCallError { call_pc: 135 },
        resume_pc: 146,
        live_locals: vec![
            crate::deopt::DeoptLiveLocal {
                interp_slot: 0,
                jit_location: crate::deopt::JitLocation::Register(0),
            },
            crate::deopt::DeoptLiveLocal {
                interp_slot: 1,
                jit_location: crate::deopt::JitLocation::Register(1),
            },
        ],
        stack_depth: 2,
        stack_slots: vec![
            crate::deopt::DeoptLiveLocal {
                interp_slot: 0,
                jit_location: crate::deopt::JitLocation::StackSlot(0),
            },
            crate::deopt::DeoptLiveLocal {
                interp_slot: 1,
                jit_location: crate::deopt::JitLocation::StackSlot(8),
            },
        ],
    };

    let gap = callmethod_stack_prefix_domain_map_gap(&parsed, &deopt_site)
        .expect("countFrames CallMethod/Pop/LoadLocal side-effect shape must be named");

    assert_eq!(gap.call_pc, 135);
    assert_eq!(gap.resume_pc, 146);
    assert_eq!(gap.stack_depth, 2);
    assert_eq!(gap.stack_slot_count, 2);
    assert_eq!(gap.live_local_count, 2);
    assert_eq!(gap.call_op, "FunctionCallMethod");
    assert_eq!(gap.resume_op, "LoadLocal");
    assert_eq!(
        gap.first_missing,
        "callmethod-stack-prefix-domain-map-and-no-replay-continuation"
    );
    assert_eq!(
        gap.next_pipeline,
        "P-LEJIT-KNUCLEOTIDE-COUNTFRAMES-OBJECT-RETURN-SIDEEFFECT-DEOPT-MATERIALIZATION-2026-10-03"
    );

    let domains = vec![LocalDomain::ObjectBits, LocalDomain::ObjectBits];
    let maps = object_field_rmw_deopt_domain_maps(&parsed, &[], &[deopt_site], 2, Some(&domains));
    assert!(
        maps.iter().all(|map| map.resume_pc != 146),
        "LoadLocal replay gap must not publish an unsafe stack-prefix domain map"
    );
}

#[test]
fn callmethod_stack_prefix_gap_routes_empty_stack_slots_to_payload_transport() {
    let parsed = vec![
        (23, ParsedOp::FunctionCallMethod { receiver_slot: 0 }),
        (25, ParsedOp::Pop),
        (26, ParsedOp::PushThis),
        (27, ParsedOp::Dup),
    ];
    let deopt_site = crate::deopt::DeoptSite {
        reason: crate::deopt::DeoptReason::SideEffectCallError { call_pc: 23 },
        resume_pc: 26,
        live_locals: vec![crate::deopt::DeoptLiveLocal {
            interp_slot: 3,
            jit_location: crate::deopt::JitLocation::Register(0),
        }],
        stack_depth: 2,
        stack_slots: Vec::new(),
    };

    let gap = callmethod_stack_prefix_domain_map_gap(&parsed, &deopt_site)
        .expect("stack-depth without stack-slots must be named before map publication");

    assert_eq!(gap.call_pc, 23);
    assert_eq!(gap.resume_pc, 26);
    assert_eq!(gap.stack_depth, 2);
    assert_eq!(gap.stack_slot_count, 0);
    assert_eq!(gap.live_local_count, 1);
    assert_eq!(gap.call_op, "FunctionCallMethod");
    assert_eq!(gap.resume_op, "PushThis");
    assert_eq!(
        gap.first_missing,
        "fixed-register-stack-prefix-payload-transport"
    );
    assert_eq!(
        gap.next_pipeline,
        "P-LEJIT-KNUCLEOTIDE-RUNTIME-PAYLOAD-CALLMETHOD-FIXED-REGISTER-STACK-PREFIX-TRANSPORT-2026-10-01"
    );

    let mut domains = vec![LocalDomain::RawF64; 4];
    domains[3] = LocalDomain::ObjectBits;
    let maps = object_field_rmw_deopt_domain_maps(&parsed, &[], &[deopt_site], 4, Some(&domains));
    assert!(
        maps.iter().all(|map| map.resume_pc != 26),
        "empty stack-slot payload cannot publish stack-domain map: {maps:?}"
    );
}

#[test]
fn callmethod_stack_prefix_frame_base_handoff_contract_publishes_payload_abi() {
    let contract = callmethod_stack_prefix_frame_base_handoff_contract(&[
        LocalDomain::ObjectBits,
        LocalDomain::ObjectBits,
        LocalDomain::OwnedStringResult,
    ]);

    assert_eq!(contract.stack_depth, 3);
    assert_eq!(contract.stack_slot_count, 3);
    assert_eq!(contract.stack_slot_stride_bytes, 8);
    assert_eq!(contract.stack_payload_bytes, 24);
    assert_eq!(contract.frame_base_arg_index, 9);
    assert_eq!(contract.fixed_register_payload_arg_count, 8);
    assert_eq!(
        contract.domains,
        vec![
            LocalDomain::ObjectBits,
            LocalDomain::ObjectBits,
            LocalDomain::OwnedStringResult
        ]
    );
    assert!(contract.frame_base_handoff_ready);
    assert_eq!(contract.first_missing, "none");
}

#[test]
fn callmethod_stack_prefix_frame_base_handoff_contract_rejects_empty_payload() {
    let contract = callmethod_stack_prefix_frame_base_handoff_contract(&[]);

    assert_eq!(contract.stack_depth, 0);
    assert_eq!(contract.stack_payload_bytes, 0);
    assert!(!contract.frame_base_handoff_ready);
    assert_eq!(contract.first_missing, "callmethod-stack-prefix-payload");
}

#[test]
fn callmethod_stack_prefix_fixed_register_transport_accepts_small_payload() {
    let contract = callmethod_stack_prefix_fixed_register_transport_contract(1, 2);

    assert_eq!(contract.live_local_count, 1);
    assert_eq!(contract.stack_depth, 2);
    assert_eq!(contract.total_payload_count, 3);
    assert_eq!(contract.fixed_register_arg_capacity, 4);
    assert!(contract.fixed_register_transport_ready);
    assert_eq!(contract.first_missing, "none");
}

#[test]
fn callmethod_stack_prefix_fixed_register_transport_routes_oversized_payload() {
    let contract = callmethod_stack_prefix_fixed_register_transport_contract(3, 2);

    assert_eq!(contract.total_payload_count, 5);
    assert!(!contract.fixed_register_transport_ready);
    assert_eq!(
        contract.first_missing,
        "callmethod-stack-prefix-frame-base-transport"
    );
}

#[test]
fn callobjectmethod0_stack_prefix_domain_maps_publish_object_payload_slots() {
    let parsed = vec![
        (10, ParsedOp::CallObjectMethod0ObjRet { prop_idx: 68 }),
        (12, ParsedOp::InitLocal(2)),
        (15, ParsedOp::PushThis),
    ];
    let deopt_sites = vec![crate::deopt::DeoptSite {
        reason: crate::deopt::DeoptReason::SideEffectCallError { call_pc: 10 },
        resume_pc: 12,
        live_locals: Vec::new(),
        stack_depth: 2,
        stack_slots: vec![
            crate::deopt::DeoptLiveLocal {
                interp_slot: 0,
                jit_location: crate::deopt::JitLocation::StackSlot(0),
            },
            crate::deopt::DeoptLiveLocal {
                interp_slot: 1,
                jit_location: crate::deopt::JitLocation::StackSlot(8),
            },
        ],
    }];
    let stack_domains = [
        LocalDomain::ObjectBits,
        LocalDomain::ObjectBits,
        LocalDomain::RawF64,
    ];

    let maps =
        object_field_rmw_deopt_domain_maps(&parsed, &[], &deopt_sites, 0, Some(&stack_domains));

    assert_eq!(maps.len(), 1);
    assert_eq!(maps[0].resume_pc, 12);
    assert_eq!(maps[0].object_stack_indices, vec![0, 1]);
    assert!(maps[0].f64_bits_stack_indices.is_empty());
    assert!(maps[0].owned_string_stack_indices.is_empty());
    assert!(maps[0].ready_for_mixed_domain_frame_snapshot);
}

#[test]
fn callobjectmethod0_pop_stack_prefix_gap_routes_without_domain_map_publication() {
    let parsed = vec![
        (10, ParsedOp::CallObjectMethod0ObjRet { prop_idx: 68 }),
        (12, ParsedOp::Pop),
        (13, ParsedOp::PushThis),
    ];
    let deopt_site = crate::deopt::DeoptSite {
        reason: crate::deopt::DeoptReason::SideEffectCallError { call_pc: 10 },
        resume_pc: 12,
        live_locals: Vec::new(),
        stack_depth: 2,
        stack_slots: vec![
            crate::deopt::DeoptLiveLocal {
                interp_slot: 0,
                jit_location: crate::deopt::JitLocation::StackSlot(0),
            },
            crate::deopt::DeoptLiveLocal {
                interp_slot: 1,
                jit_location: crate::deopt::JitLocation::StackSlot(8),
            },
        ],
    };

    let gap = callmethod_stack_prefix_domain_map_gap(&parsed, &deopt_site)
        .expect("CallObjectMethod0ObjRet -> Pop stack-prefix replay must be named");

    assert_eq!(gap.call_pc, 10);
    assert_eq!(gap.resume_pc, 12);
    assert_eq!(gap.call_op, "CallObjectMethod0ObjRet");
    assert_eq!(gap.resume_op, "Pop");
    assert_eq!(
        gap.first_missing,
        "callobjectmethod0-pop-stack-prefix-replay-consumer"
    );
    assert_eq!(
        gap.next_pipeline,
        "P-LEJIT-V8-WEBTOOLING-PRETTIER-PARSER-BABYLON-CALLOBJECTMETHOD0-POP-STACK-PREFIX-REPLAY-CONSUMER-2026-10-08"
    );

    let domains = [LocalDomain::ObjectBits, LocalDomain::ObjectBits];
    let maps = object_field_rmw_deopt_domain_maps(&parsed, &[], &[deopt_site], 0, Some(&domains));
    assert!(
        maps.iter().all(|map| map.resume_pc != 12),
        "Pop replay is routed to runtime no-replay consumption, not unsafe map publication: {maps:?}"
    );
}

#[test]
fn object_field_rmw_domain_maps_do_not_publish_entry_this_rmw_without_parser_cross_proof() {
    let parsed = vec![
        (90, ParsedOp::PushThis),
        (91, ParsedOp::PushThis),
        (92, ParsedOp::GetPropOnObject(67)),
        (95, ParsedOp::PushI32(1)),
        (100, ParsedOp::Add),
        (101, ParsedOp::SetPropOnObject(67)),
        (104, ParsedOp::Pop),
    ];
    let segments = direct_object_field_rmw_segments(&parsed);

    let maps = object_field_rmw_deopt_domain_maps(&parsed, &segments, &[], 1, None);

    assert!(
        !maps.iter().any(|map| map.resume_pc == 101 || map.resume_pc == 104),
        "entry-this RMW rows without the parser-family object-getprop cross-proof stay unmapped: {maps:?}"
    );
}

#[test]
fn object_field_rmw_domain_maps_publish_entry_this_constructor_init_rows() {
    let parsed = vec![
        (0, ParsedOp::PushThis),
        (1, ParsedOp::LoadLocal(0)),
        (4, ParsedOp::GetPropOnObject(66)),
        (7, ParsedOp::SetPropOnObject(66)),
        (10, ParsedOp::Pop),
        (11, ParsedOp::PushThis),
        (12, ParsedOp::LoadLocal(0)),
        (15, ParsedOp::GetPropOnObject(67)),
        (18, ParsedOp::SetPropOnObject(67)),
        (21, ParsedOp::Pop),
    ];
    let segments = direct_object_field_rmw_segments(&parsed);
    let deopt_sites = vec![
        crate::deopt::DeoptSite {
            reason: crate::deopt::DeoptReason::RuntimeHelperBailout {
                helper_id: crate::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
            },
            resume_pc: 7,
            live_locals: vec![
                crate::deopt::DeoptLiveLocal {
                    interp_slot: 0,
                    jit_location: crate::deopt::JitLocation::Register(0),
                },
                crate::deopt::DeoptLiveLocal {
                    interp_slot: 3,
                    jit_location: crate::deopt::JitLocation::Register(1),
                },
            ],
            stack_depth: 2,
            stack_slots: vec![
                crate::deopt::DeoptLiveLocal {
                    interp_slot: 0,
                    jit_location: crate::deopt::JitLocation::StackSlot(0),
                },
                crate::deopt::DeoptLiveLocal {
                    interp_slot: 1,
                    jit_location: crate::deopt::JitLocation::StackSlot(8),
                },
            ],
        },
        crate::deopt::DeoptSite {
            reason: crate::deopt::DeoptReason::RuntimeHelperBailout {
                helper_id: crate::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
            },
            resume_pc: 10,
            live_locals: vec![
                crate::deopt::DeoptLiveLocal {
                    interp_slot: 0,
                    jit_location: crate::deopt::JitLocation::Register(0),
                },
                crate::deopt::DeoptLiveLocal {
                    interp_slot: 3,
                    jit_location: crate::deopt::JitLocation::Register(1),
                },
            ],
            stack_depth: 0,
            stack_slots: Vec::new(),
        },
    ];
    let mut domains = vec![LocalDomain::RawF64; 4];
    domains[0] = LocalDomain::ObjectBits;
    domains[3] = LocalDomain::ObjectBits;

    let maps =
        object_field_rmw_deopt_domain_maps(&parsed, &segments, &deopt_sites, 4, Some(&domains));

    assert!(maps.iter().any(|map| {
        map.resume_pc == 7
            && map.object_local_slots == vec![0, 3]
            && map.materialized_local_slots == vec![0, 3]
            && map.object_stack_indices == vec![0]
            && map.f64_bits_stack_indices == vec![1]
            && map.ready_for_mixed_domain_frame_snapshot
    }));
    assert!(maps.iter().any(|map| {
        map.resume_pc == 10
            && map.object_local_slots == vec![0, 3]
            && map.materialized_local_slots == vec![0, 3]
            && map.object_stack_indices.is_empty()
            && map.f64_bits_stack_indices.is_empty()
            && map.ready_for_mixed_domain_frame_snapshot
    }));
}

#[test]
fn mwor_ext1_classifies_multi_write_shaped_object_candidate() {
    let mut constants = ConstantsPool::new();
    let x_idx = constants.intern(Constant::String("x".to_string()));
    let y_idx = constants.intern(Constant::String("y".to_string()));
    let mut bc = Vec::new();

    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, x_idx);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::SetProp);
    encode_u16(&mut bc, x_idx);
    encode_op(&mut bc, Op::Pop);

    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, y_idx);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::SetProp);
    encode_u16(&mut bc, y_idx);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::ReturnUndef);

    let parsed = parse_bytecode(&bc, &constants, &[]).expect("object update body should parse");
    let candidate = multi_write_osr_candidate(&parsed)
        .expect("two shaped SetProp sites on a direct-local receiver should classify");
    assert_eq!(candidate.receiver_slots, vec![0]);
    assert_eq!(candidate.prop_indices, vec![x_idx, y_idx]);
    assert_eq!(candidate.getprop_site_indices.len(), 2);
    assert_eq!(candidate.setprop_site_indices.len(), 2);

    let mut proto = osr_proto_with_locals(bc, 3);
    proto.constants = constants;
    std::env::remove_var("CRUFT_MWOR_GUARD_PROBE");
    let jit = compile_function_osr(&proto)
        .expect("MWOR-EXT 6 default-on path should carry MWOR metadata");
    assert_eq!(
        jit.multi_write_osr_candidate,
        Some(MultiWriteOsrCandidate {
            receiver_slots: vec![0],
            prop_indices: vec![x_idx, y_idx],
            getprop_site_indices: candidate.getprop_site_indices.clone(),
            setprop_site_indices: candidate.setprop_site_indices.clone(),
        })
    );

    std::env::set_var("CRUFT_MWOR_GUARD_PROBE", "0");
    let jit = compile_function_osr(&proto).expect(
        "MWOR opt-out may still compile through an independently admissible direct-RMW route",
    );
    assert!(
        jit.multi_write_osr_candidate.is_none(),
        "MWOR opt-out must suppress only MWOR candidate publication"
    );

    std::env::set_var("CRUFT_MWOR_GUARD_PROBE", "1");
    let jit =
        compile_function_osr(&proto).expect("explicit guard-probe path should carry MWOR metadata");
    std::env::remove_var("CRUFT_MWOR_GUARD_PROBE");
    assert_eq!(
        jit.multi_write_osr_candidate,
        Some(MultiWriteOsrCandidate {
            receiver_slots: vec![0],
            prop_indices: vec![x_idx, y_idx],
            getprop_site_indices: candidate.getprop_site_indices,
            setprop_site_indices: candidate.setprop_site_indices,
        })
    );
}

#[test]
fn mwor_ext_single_write_classifies_direct_local_setprop_candidate() {
    let mut constants = ConstantsPool::new();
    let x_idx = constants.intern(Constant::String("x".to_string()));
    let mut bc = Vec::new();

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

    let parsed = parse_bytecode(&bc, &constants, &[]).expect("single-write body should parse");
    let candidate = multi_write_osr_candidate(&parsed)
        .expect("single direct-local SetProp should publish raw write metadata");
    assert_eq!(candidate.receiver_slots, vec![3]);
    assert_eq!(candidate.prop_indices, vec![x_idx]);
    assert!(candidate.getprop_site_indices.is_empty());
    assert_eq!(candidate.setprop_site_indices, vec![2]);

    let mut proto = osr_proto_with_locals(bc, 8);
    proto.constants = constants;
    let jit =
        compile_function_osr(&proto).expect("single-write body should carry raw write metadata");
    assert_eq!(
        jit.multi_write_osr_candidate,
        Some(MultiWriteOsrCandidate {
            receiver_slots: vec![3],
            prop_indices: vec![x_idx],
            getprop_site_indices: Vec::new(),
            setprop_site_indices: vec![2],
        })
    );
}

#[test]
fn committed_write_continuation_classifies_same_prop_post_write_read() {
    let row = 8;
    let checksum = 2;
    let a_idx = 10;
    let b_idx = 11;
    let e_idx = 12;
    let parsed = vec![
        (0, ParsedOp::LoadLocal(row)),
        (3, ParsedOp::LoadLocal(row)),
        (6, ParsedOp::GetPropOnObject(a_idx)),
        (9, ParsedOp::LoadLocal(row)),
        (12, ParsedOp::GetPropOnObject(b_idx)),
        (15, ParsedOp::Add),
        (16, ParsedOp::SetPropOnObject(e_idx)),
        (19, ParsedOp::Pop),
        (20, ParsedOp::LoadLocal(checksum)),
        (23, ParsedOp::LoadLocal(row)),
        (26, ParsedOp::GetPropOnObject(e_idx)),
        (29, ParsedOp::Add),
        (30, ParsedOp::StoreLocal(checksum)),
    ];

    assert_eq!(
        committed_write_continuation_candidate(&parsed),
        Some(CommittedWriteContinuationCandidate {
            receiver_slot: row,
            prop_idx: e_idx,
            setprop_site_index: 6,
            post_write_getprop_site_indices: vec![10],
            other_post_write_getprop_site_indices: vec![],
            other_post_write_prop_indices: vec![],
            string_length_prop_indices: vec![],
            boolean_prop_indices: vec![],
        })
    );
}

#[test]
fn committed_write_continuation_tracks_other_same_receiver_post_write_props() {
    let row = 8;
    let e_idx = 12;
    let c_idx = 13;
    let parsed = vec![
        (0, ParsedOp::LoadLocal(row)),
        (3, ParsedOp::PushI32(1)),
        (6, ParsedOp::SetPropOnObject(e_idx)),
        (9, ParsedOp::Pop),
        (10, ParsedOp::LoadLocal(row)),
        (13, ParsedOp::GetPropOnObject(e_idx)),
        (16, ParsedOp::LoadLocal(row)),
        (19, ParsedOp::GetPropOnObject(c_idx)),
        (22, ParsedOp::Add),
    ];

    assert_eq!(
        committed_write_continuation_candidate(&parsed),
        Some(CommittedWriteContinuationCandidate {
            receiver_slot: row,
            prop_idx: e_idx,
            setprop_site_index: 2,
            post_write_getprop_site_indices: vec![5],
            other_post_write_getprop_site_indices: vec![7],
            other_post_write_prop_indices: vec![c_idx],
            string_length_prop_indices: vec![],
            boolean_prop_indices: vec![],
        })
    );
}

#[test]
fn straight_line_local_publication_rmw_classifies_tobuffer_join_shape() {
    let result_slot = 1;
    let metadata_prop_idx = 66;
    let parsed = vec![
        (0, ParsedOp::LoadLocal(2)),
        (3, ParsedOp::PushI32(1)),
        (4, ParsedOp::SetPropOnObject(metadata_prop_idx)),
        (7, ParsedOp::Pop),
        (8, ParsedOp::LoadLocal(0)),
        (11, ParsedOp::JumpIfFalse(30)),
        (16, ParsedOp::LoadLocal(3)),
        (19, ParsedOp::LoadLocal(0)),
        (
            22,
            ParsedOp::HostNativeConstructor1ObjRet {
                ctor_slot: 3,
                object_kind: crate::ic_table::HostNativeObjectKind::Buffer,
            },
        ),
        (24, ParsedOp::Dup),
        (25, ParsedOp::StoreLocal(result_slot)),
        (28, ParsedOp::Pop),
        (29, ParsedOp::Jump(72)),
        (30, ParsedOp::LoadLocal(4)),
        (33, ParsedOp::LoadLocal(0)),
        (36, ParsedOp::GetPropOnObject(71)),
        (39, ParsedOp::LoadLocal(0)),
        (42, ParsedOp::GetPropOnObject(72)),
        (
            45,
            ParsedOp::HostNativeConstructor3ObjNumNumObjRet {
                ctor_slot: 4,
                object_kind: crate::ic_table::HostNativeObjectKind::Buffer,
            },
        ),
        (47, ParsedOp::Dup),
        (48, ParsedOp::StoreLocal(result_slot)),
        (51, ParsedOp::Pop),
        (52, ParsedOp::Jump(72)),
        (57, ParsedOp::LoadLocal(2)),
        (60, ParsedOp::PushI32(0)),
        (61, ParsedOp::SetPropOnObject(metadata_prop_idx)),
        (64, ParsedOp::Pop),
        (65, ParsedOp::LoadLocal(result_slot)),
        (68, ParsedOp::Return),
    ];

    assert_eq!(
        straight_line_local_publication_rmw_candidate(&parsed),
        Some(StraightLineLocalPublicationRmwCandidate {
            result_slot,
            result_store_site_indices: vec![10, 20],
            metadata_setprop_site_index: 25,
            return_site_index: 28,
        })
    );
}

#[test]
fn straight_line_publication_consumer_routes_object_result_transport() {
    let result_slot = 1;
    let metadata_prop_idx = 66;
    let parsed = vec![
        (0, ParsedOp::LoadLocal(2)),
        (3, ParsedOp::PushI32(1)),
        (4, ParsedOp::SetPropOnObject(metadata_prop_idx)),
        (7, ParsedOp::Pop),
        (8, ParsedOp::LoadLocal(0)),
        (11, ParsedOp::JumpIfFalse(30)),
        (16, ParsedOp::LoadLocal(3)),
        (19, ParsedOp::LoadLocal(0)),
        (
            22,
            ParsedOp::HostNativeConstructor1ObjRet {
                ctor_slot: 3,
                object_kind: crate::ic_table::HostNativeObjectKind::Buffer,
            },
        ),
        (24, ParsedOp::StoreLocal(result_slot)),
        (27, ParsedOp::Jump(72)),
        (30, ParsedOp::LoadLocal(4)),
        (33, ParsedOp::LoadLocal(0)),
        (36, ParsedOp::GetPropOnObject(71)),
        (39, ParsedOp::LoadLocal(0)),
        (42, ParsedOp::GetPropOnObject(72)),
        (
            45,
            ParsedOp::HostNativeConstructor3ObjNumNumObjRet {
                ctor_slot: 4,
                object_kind: crate::ic_table::HostNativeObjectKind::Buffer,
            },
        ),
        (47, ParsedOp::StoreLocal(result_slot)),
        (50, ParsedOp::Jump(72)),
        (57, ParsedOp::LoadLocal(2)),
        (60, ParsedOp::PushI32(0)),
        (61, ParsedOp::SetPropOnObject(metadata_prop_idx)),
        (64, ParsedOp::Pop),
        (65, ParsedOp::LoadLocal(result_slot)),
        (68, ParsedOp::Return),
    ];
    let candidate = straight_line_local_publication_rmw_candidate(&parsed)
        .expect("toBuffer publication shape should classify");

    let route = straight_line_publication_consumer_route(&parsed, &candidate);

    assert_eq!(route.first_missing, "object-return-value-transport");
    assert_eq!(
        route.next_pipeline,
        "P-LEJIT-WS-TOBUFFER-OBJECT-RETURN-TRANSPORT-CONSUMER"
    );
    assert_eq!(route.result_slot, result_slot);
    assert_eq!(route.result_store_site_indices, vec![9, 17]);
    assert_eq!(route.metadata_setprop_site_index, 21);
    assert_eq!(route.return_site_index, 24);
    assert!(route.requires_object_return_transport);
}

#[test]
fn straight_line_publication_object_entry_return_requires_host_object_producers() {
    let result_slot = 1;
    let metadata_prop_idx = 66;
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::JumpIfFalse(30)),
        (8, ParsedOp::LoadLocal(3)),
        (11, ParsedOp::LoadLocal(0)),
        (
            14,
            ParsedOp::HostNativeConstructor1ObjRet {
                ctor_slot: 3,
                object_kind: crate::ic_table::HostNativeObjectKind::Buffer,
            },
        ),
        (16, ParsedOp::StoreLocal(result_slot)),
        (19, ParsedOp::Jump(72)),
        (30, ParsedOp::LoadLocal(4)),
        (33, ParsedOp::LoadLocal(0)),
        (36, ParsedOp::GetPropOnObject(71)),
        (39, ParsedOp::LoadLocal(0)),
        (42, ParsedOp::GetPropOnObject(72)),
        (
            45,
            ParsedOp::HostNativeConstructor3ObjNumNumObjRet {
                ctor_slot: 4,
                object_kind: crate::ic_table::HostNativeObjectKind::Buffer,
            },
        ),
        (47, ParsedOp::StoreLocal(result_slot)),
        (50, ParsedOp::Jump(72)),
        (57, ParsedOp::LoadLocal(2)),
        (60, ParsedOp::PushI32(0)),
        (61, ParsedOp::SetPropOnObject(metadata_prop_idx)),
        (64, ParsedOp::Pop),
        (65, ParsedOp::LoadLocal(result_slot)),
        (68, ParsedOp::Return),
    ];
    let candidate = straight_line_local_publication_rmw_candidate(&parsed)
        .expect("branch-published host object return should classify");

    assert!(straight_line_publication_object_entry_return_candidate(
        &parsed,
        Some(&candidate)
    ));

    let mut negative = parsed.clone();
    negative[4] = (14, ParsedOp::PushI32(1));
    let negative_candidate = straight_line_local_publication_rmw_candidate(&negative)
        .expect("publication topology should still classify");
    assert!(!straight_line_publication_object_entry_return_candidate(
        &negative,
        Some(&negative_candidate)
    ));
}

#[test]
fn straight_line_publication_final_metadata_setprop_routes_deopt_publication() {
    let result_slot = 1;
    let metadata_prop_idx = 66;
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::JumpIfFalse(30)),
        (8, ParsedOp::LoadLocal(3)),
        (11, ParsedOp::LoadLocal(0)),
        (
            14,
            ParsedOp::HostNativeConstructor1ObjRet {
                ctor_slot: 3,
                object_kind: crate::ic_table::HostNativeObjectKind::Buffer,
            },
        ),
        (16, ParsedOp::StoreLocal(result_slot)),
        (19, ParsedOp::Jump(72)),
        (30, ParsedOp::LoadLocal(4)),
        (33, ParsedOp::LoadLocal(0)),
        (36, ParsedOp::GetPropOnObject(71)),
        (39, ParsedOp::LoadLocal(0)),
        (42, ParsedOp::GetPropOnObject(72)),
        (
            45,
            ParsedOp::HostNativeConstructor3ObjNumNumObjRet {
                ctor_slot: 4,
                object_kind: crate::ic_table::HostNativeObjectKind::Buffer,
            },
        ),
        (47, ParsedOp::StoreLocal(result_slot)),
        (50, ParsedOp::Jump(72)),
        (57, ParsedOp::LoadLocal(2)),
        (60, ParsedOp::PushI32(0)),
        (61, ParsedOp::SetPropOnObject(metadata_prop_idx)),
        (64, ParsedOp::Pop),
        (65, ParsedOp::LoadLocal(result_slot)),
        (68, ParsedOp::Return),
    ];
    let candidate = straight_line_local_publication_rmw_candidate(&parsed)
        .expect("straight-line publication should classify");

    let route = straight_line_final_metadata_setprop_route(&parsed, &candidate)
        .expect("final metadata SetProp should route");

    assert_eq!(route.first_missing, "metadata-setprop-deopt-publication");
    assert_eq!(
        route.next_pipeline,
        "P-LEJIT-WS-TOBUFFER-METADATA-SETPROP-DEOPT-PUBLICATION"
    );
    assert_eq!(route.metadata_setprop_site_index, 17);
    assert_eq!(route.receiver_origin, Some(Origin::Local(2)));
    assert_eq!(route.value_origin, Some(Origin::Other));
    assert_eq!(route.result_slot, result_slot);
    assert_eq!(route.return_site_index, 20);
}

#[test]
fn metadata_setprop_deopt_publication_routes_stack_payload() {
    let result_slot = 1;
    let metadata_prop_idx = 66;
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::JumpIfFalse(30)),
        (8, ParsedOp::LoadLocal(3)),
        (11, ParsedOp::LoadLocal(0)),
        (
            14,
            ParsedOp::HostNativeConstructor1ObjRet {
                ctor_slot: 3,
                object_kind: crate::ic_table::HostNativeObjectKind::Buffer,
            },
        ),
        (16, ParsedOp::StoreLocal(result_slot)),
        (19, ParsedOp::Jump(72)),
        (30, ParsedOp::LoadLocal(4)),
        (33, ParsedOp::LoadLocal(0)),
        (36, ParsedOp::GetPropOnObject(71)),
        (39, ParsedOp::LoadLocal(0)),
        (42, ParsedOp::GetPropOnObject(72)),
        (
            45,
            ParsedOp::HostNativeConstructor3ObjNumNumObjRet {
                ctor_slot: 4,
                object_kind: crate::ic_table::HostNativeObjectKind::Buffer,
            },
        ),
        (47, ParsedOp::StoreLocal(result_slot)),
        (50, ParsedOp::Jump(72)),
        (57, ParsedOp::LoadLocal(2)),
        (60, ParsedOp::PushI32(0)),
        (61, ParsedOp::SetPropOnObject(metadata_prop_idx)),
        (64, ParsedOp::Pop),
        (65, ParsedOp::LoadLocal(result_slot)),
        (68, ParsedOp::Return),
    ];
    let candidate = straight_line_local_publication_rmw_candidate(&parsed)
        .expect("straight-line publication should classify");
    let setprop_route = straight_line_final_metadata_setprop_route(&parsed, &candidate)
        .expect("final metadata SetProp should route");

    let route = metadata_setprop_deopt_publication_route(&parsed, &setprop_route)
        .expect("metadata SetProp deopt publication should route");

    assert_eq!(
        route.first_missing,
        "post-setprop-stack-value-deopt-payload"
    );
    assert_eq!(
        route.next_pipeline,
        "P-LEJIT-WS-TOBUFFER-METADATA-SETPROP-STACK-PAYLOAD-DEOPT"
    );
    assert_eq!(route.setprop_site_index, 17);
    assert_eq!(route.resume_pc_after_setprop, 64);
    assert_eq!(route.live_local_slots, vec![result_slot]);
    assert_eq!(route.stack_depth_after_setprop, 1);
    assert!(route.requires_stack_payload);
}

#[test]
fn metadata_setprop_stack_payload_deopt_routes_stack_slot_materialization() {
    let result_slot = 1;
    let metadata_prop_idx = 66;
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::JumpIfFalse(30)),
        (8, ParsedOp::LoadLocal(3)),
        (11, ParsedOp::LoadLocal(0)),
        (
            14,
            ParsedOp::HostNativeConstructor1ObjRet {
                ctor_slot: 3,
                object_kind: crate::ic_table::HostNativeObjectKind::Buffer,
            },
        ),
        (16, ParsedOp::StoreLocal(result_slot)),
        (19, ParsedOp::Jump(72)),
        (30, ParsedOp::LoadLocal(4)),
        (33, ParsedOp::LoadLocal(0)),
        (36, ParsedOp::GetPropOnObject(71)),
        (39, ParsedOp::LoadLocal(0)),
        (42, ParsedOp::GetPropOnObject(72)),
        (
            45,
            ParsedOp::HostNativeConstructor3ObjNumNumObjRet {
                ctor_slot: 4,
                object_kind: crate::ic_table::HostNativeObjectKind::Buffer,
            },
        ),
        (47, ParsedOp::StoreLocal(result_slot)),
        (50, ParsedOp::Jump(72)),
        (57, ParsedOp::LoadLocal(2)),
        (60, ParsedOp::PushI32(0)),
        (61, ParsedOp::SetPropOnObject(metadata_prop_idx)),
        (64, ParsedOp::Pop),
        (65, ParsedOp::LoadLocal(result_slot)),
        (68, ParsedOp::Return),
    ];
    let candidate = straight_line_local_publication_rmw_candidate(&parsed)
        .expect("straight-line publication should classify");
    let setprop_route = straight_line_final_metadata_setprop_route(&parsed, &candidate)
        .expect("final metadata SetProp should route");
    let stack_payload_route = metadata_setprop_deopt_publication_route(&parsed, &setprop_route)
        .expect("metadata SetProp deopt publication should route");

    let route = metadata_setprop_stack_payload_deopt_route(&stack_payload_route)
        .expect("stack payload deopt should route");

    assert_eq!(route.first_missing, "deopt-stack-slot-materialization");
    assert_eq!(
        route.next_pipeline,
        "P-LEJIT-WS-TOBUFFER-METADATA-SETPROP-STACK-SLOT-MATERIALIZATION"
    );
    assert_eq!(route.setprop_site_index, 17);
    assert_eq!(route.resume_pc_after_setprop, 64);
    assert_eq!(route.live_local_slots, vec![result_slot]);
    assert_eq!(route.stack_depth_after_setprop, 1);
    assert_eq!(route.stack_payload_slots, vec![0]);
    assert!(route.requires_stack_slot_materialization);
}

#[test]
fn metadata_setprop_stack_slot_materialization_reconstructs_pop_payload() {
    let result_slot = 1;
    let metadata_prop_idx = 66;
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::JumpIfFalse(30)),
        (8, ParsedOp::LoadLocal(3)),
        (11, ParsedOp::LoadLocal(0)),
        (
            14,
            ParsedOp::HostNativeConstructor1ObjRet {
                ctor_slot: 3,
                object_kind: crate::ic_table::HostNativeObjectKind::Buffer,
            },
        ),
        (16, ParsedOp::StoreLocal(result_slot)),
        (19, ParsedOp::Jump(72)),
        (30, ParsedOp::LoadLocal(4)),
        (33, ParsedOp::LoadLocal(0)),
        (36, ParsedOp::GetPropOnObject(71)),
        (39, ParsedOp::LoadLocal(0)),
        (42, ParsedOp::GetPropOnObject(72)),
        (
            45,
            ParsedOp::HostNativeConstructor3ObjNumNumObjRet {
                ctor_slot: 4,
                object_kind: crate::ic_table::HostNativeObjectKind::Buffer,
            },
        ),
        (47, ParsedOp::StoreLocal(result_slot)),
        (50, ParsedOp::Jump(72)),
        (57, ParsedOp::LoadLocal(2)),
        (60, ParsedOp::PushI32(0)),
        (61, ParsedOp::SetPropOnObject(metadata_prop_idx)),
        (64, ParsedOp::Pop),
        (65, ParsedOp::LoadLocal(result_slot)),
        (68, ParsedOp::Return),
    ];
    let candidate = straight_line_local_publication_rmw_candidate(&parsed)
        .expect("straight-line publication should classify");
    let setprop_route = straight_line_final_metadata_setprop_route(&parsed, &candidate)
        .expect("final metadata SetProp should route");
    let stack_payload_route = metadata_setprop_deopt_publication_route(&parsed, &setprop_route)
        .expect("metadata SetProp deopt publication should route");
    let stack_slot_route = metadata_setprop_stack_payload_deopt_route(&stack_payload_route)
        .expect("stack payload deopt should route");
    let site = metadata_setprop_stack_slot_materialized_deopt_site(&stack_slot_route)
        .expect("stack slot materialized deopt site should build");

    assert_eq!(site.resume_pc, 64);
    assert_eq!(site.stack_depth, 1);
    assert_eq!(site.live_locals.len(), 1);
    assert_eq!(site.stack_slots.len(), 1);
    assert_eq!(site.live_locals[0].interp_slot, result_slot);
    assert_eq!(site.stack_slots[0].interp_slot, 0);

    let frame = crate::deopt::DeoptCallFrame {
        site_id: 0,
        regs: [0, 0x5a5a, 0, 0, 0, 0, 0, 0],
        frame_base: 0,
    };
    let recovered = crate::deopt::reconstruct_state(&[site], &frame)
        .expect("materialized SetProp deopt site should reconstruct");

    assert_eq!(recovered.resume_pc, 64);
    assert_eq!(recovered.stack_values, vec![(0, 0)]);
    assert_eq!(recovered.local_values, vec![(result_slot, 0x5a5a)]);
}

#[test]
fn metadata_setprop_deopt_trip_call_abi_routes_generated_call_emission() {
    let result_slot = 1;
    let metadata_prop_idx = 66;
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::JumpIfFalse(30)),
        (8, ParsedOp::LoadLocal(3)),
        (11, ParsedOp::LoadLocal(0)),
        (
            14,
            ParsedOp::HostNativeConstructor1ObjRet {
                ctor_slot: 3,
                object_kind: crate::ic_table::HostNativeObjectKind::Buffer,
            },
        ),
        (16, ParsedOp::StoreLocal(result_slot)),
        (19, ParsedOp::Jump(72)),
        (30, ParsedOp::LoadLocal(4)),
        (33, ParsedOp::LoadLocal(0)),
        (36, ParsedOp::GetPropOnObject(71)),
        (39, ParsedOp::LoadLocal(0)),
        (42, ParsedOp::GetPropOnObject(72)),
        (
            45,
            ParsedOp::HostNativeConstructor3ObjNumNumObjRet {
                ctor_slot: 4,
                object_kind: crate::ic_table::HostNativeObjectKind::Buffer,
            },
        ),
        (47, ParsedOp::StoreLocal(result_slot)),
        (50, ParsedOp::Jump(72)),
        (57, ParsedOp::LoadLocal(2)),
        (60, ParsedOp::PushI32(0)),
        (61, ParsedOp::SetPropOnObject(metadata_prop_idx)),
        (64, ParsedOp::Pop),
        (65, ParsedOp::LoadLocal(result_slot)),
        (68, ParsedOp::Return),
    ];
    let candidate = straight_line_local_publication_rmw_candidate(&parsed)
        .expect("straight-line publication should classify");
    let setprop_route = straight_line_final_metadata_setprop_route(&parsed, &candidate)
        .expect("final metadata SetProp should route");
    let stack_payload_route = metadata_setprop_deopt_publication_route(&parsed, &setprop_route)
        .expect("metadata SetProp deopt publication should route");
    let stack_slot_route = metadata_setprop_stack_payload_deopt_route(&stack_payload_route)
        .expect("stack payload deopt should route");

    let route = metadata_setprop_deopt_trip_call_abi_route(&stack_slot_route)
        .expect("deopt trip call ABI should route");

    assert_eq!(route.first_missing, "generated-setprop-trip-call-emission");
    assert_eq!(
        route.next_pipeline,
        "P-LEJIT-WS-TOBUFFER-METADATA-SETPROP-GENERATED-TRIP-CALL-EMISSION"
    );
    assert_eq!(route.helper_name, "deopt_trip");
    assert_eq!(route.helper_arg_count, 3);
    assert_eq!(route.site_id_arg_index, 0);
    assert_eq!(route.assigned_value_register_arg_index, 1);
    assert_eq!(route.live_buf_register_arg_index, 2);
    assert_eq!(route.resume_pc_after_setprop, 64);
}

#[test]
fn metadata_setprop_generated_trip_call_emission_routes_status_helper_abi() {
    let result_slot = 1;
    let metadata_prop_idx = 66;
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::JumpIfFalse(30)),
        (8, ParsedOp::LoadLocal(3)),
        (11, ParsedOp::LoadLocal(0)),
        (
            14,
            ParsedOp::HostNativeConstructor1ObjRet {
                ctor_slot: 3,
                object_kind: crate::ic_table::HostNativeObjectKind::Buffer,
            },
        ),
        (16, ParsedOp::StoreLocal(result_slot)),
        (19, ParsedOp::Jump(72)),
        (30, ParsedOp::LoadLocal(4)),
        (33, ParsedOp::LoadLocal(0)),
        (36, ParsedOp::GetPropOnObject(71)),
        (39, ParsedOp::LoadLocal(0)),
        (42, ParsedOp::GetPropOnObject(72)),
        (
            45,
            ParsedOp::HostNativeConstructor3ObjNumNumObjRet {
                ctor_slot: 4,
                object_kind: crate::ic_table::HostNativeObjectKind::Buffer,
            },
        ),
        (47, ParsedOp::StoreLocal(result_slot)),
        (50, ParsedOp::Jump(72)),
        (57, ParsedOp::LoadLocal(2)),
        (60, ParsedOp::PushI32(0)),
        (61, ParsedOp::SetPropOnObject(metadata_prop_idx)),
        (64, ParsedOp::Pop),
        (65, ParsedOp::LoadLocal(result_slot)),
        (68, ParsedOp::Return),
    ];
    let candidate = straight_line_local_publication_rmw_candidate(&parsed)
        .expect("straight-line publication should classify");
    let setprop_route = straight_line_final_metadata_setprop_route(&parsed, &candidate)
        .expect("final metadata SetProp should route");
    let stack_payload_route = metadata_setprop_deopt_publication_route(&parsed, &setprop_route)
        .expect("metadata SetProp deopt publication should route");
    let stack_slot_route = metadata_setprop_stack_payload_deopt_route(&stack_payload_route)
        .expect("stack payload deopt should route");
    let trip_abi_route = metadata_setprop_deopt_trip_call_abi_route(&stack_slot_route)
        .expect("deopt trip call ABI should route");

    let route = metadata_setprop_generated_trip_call_emission_route(&trip_abi_route)
        .expect("generated trip-call emission should route");

    assert_eq!(route.first_missing, "setprop-status-helper-abi");
    assert_eq!(
        route.next_pipeline,
        "P-LEJIT-WS-TOBUFFER-METADATA-SETPROP-STATUS-HELPER-ABI"
    );
    assert!(!route.setprop_helper_returns_status);
    assert_eq!(route.deopt_trip_fixed_arg_count, 5);
    assert_eq!(route.logical_payload_arg_count, 3);
    assert!(route.requires_setprop_status_helper);
}

#[test]
fn nested_indexed_rmw_classifies_spectral_outer_slice_shape() {
    let length_idx = 10;
    let u = 0;
    let v = 1;
    let i_slot = 4;
    let t_slot = 5;
    let j_slot = 6;
    let parsed = vec![
        (0, ParsedOp::LoadLocal(i_slot)),
        (3, ParsedOp::LoadLocal(u)),
        (6, ParsedOp::GetPropOnObject(length_idx)),
        (9, ParsedOp::Lt),
        (10, ParsedOp::JumpIfFalse(90)),
        (15, ParsedOp::PushI32(0)),
        (20, ParsedOp::InitLocal(t_slot)),
        (23, ParsedOp::PushI32(0)),
        (28, ParsedOp::InitLocal(j_slot)),
        (31, ParsedOp::LoadLocal(j_slot)),
        (34, ParsedOp::LoadLocal(u)),
        (37, ParsedOp::GetPropOnObject(length_idx)),
        (40, ParsedOp::Lt),
        (41, ParsedOp::JumpIfFalse(70)),
        (46, ParsedOp::LoadLocal(t_slot)),
        (49, ParsedOp::LoadLocal(u)),
        (52, ParsedOp::LoadLocal(j_slot)),
        (55, ParsedOp::GetIndexOnObject),
        (56, ParsedOp::Mul),
        (57, ParsedOp::Add),
        (58, ParsedOp::Dup),
        (59, ParsedOp::StoreLocal(t_slot)),
        (62, ParsedOp::Pop),
        (63, ParsedOp::LoadLocal(j_slot)),
        (66, ParsedOp::PushI32(1)),
        (71, ParsedOp::Add),
        (72, ParsedOp::StoreLocal(j_slot)),
        (75, ParsedOp::Jump(31)),
        (80, ParsedOp::LoadLocal(v)),
        (83, ParsedOp::LoadLocal(i_slot)),
        (86, ParsedOp::LoadLocal(t_slot)),
        (89, ParsedOp::SetIndexOnObject),
        (90, ParsedOp::Pop),
    ];

    assert_eq!(
        nested_indexed_rmw_candidate(&parsed),
        Some(NestedIndexedRmwCandidate {
            receiver_slot: v,
            index_slot: i_slot,
            value_slot: t_slot,
            setindex_site_index: 31,
            nested_backedge_site_index: 27,
            read_site_indices: vec![2, 11, 17],
        })
    );
}

#[test]
fn nested_indexed_rmw_classifies_fused_spectral_outer_slice_shape() {
    let length_idx = 10;
    let u = 0;
    let v = 1;
    let i_slot = 4;
    let t_slot = 5;
    let j_slot = 6;
    let parsed = vec![
        (0, ParsedOp::LoadLocal(i_slot)),
        (3, ParsedOp::LoadLocal(u)),
        (6, ParsedOp::GetPropOnObject(length_idx)),
        (9, ParsedOp::Lt),
        (10, ParsedOp::JumpIfFalse(90)),
        (15, ParsedOp::PushI32(0)),
        (20, ParsedOp::InitLocal(t_slot)),
        (23, ParsedOp::PushI32(0)),
        (28, ParsedOp::InitLocal(j_slot)),
        (31, ParsedOp::LoadLocal(j_slot)),
        (34, ParsedOp::LoadLocal(u)),
        (37, ParsedOp::GetPropOnObject(length_idx)),
        (40, ParsedOp::Lt),
        (41, ParsedOp::JumpIfFalse(70)),
        (
            46,
            ParsedOp::SpectralCallReadMulAccumulate {
                leaf: DirectCallLeaf::Arg0Arg1SpectralNormA,
                read_resume_pc: 0,
                row_slot: i_slot,
                arg1_slot: j_slot,
                receiver_slot: u,
                read_index_slot: j_slot,
                accumulator_slot: t_slot,
            },
        ),
        (63, ParsedOp::LoadLocal(j_slot)),
        (66, ParsedOp::PushI32(1)),
        (71, ParsedOp::Add),
        (72, ParsedOp::StoreLocal(j_slot)),
        (75, ParsedOp::Jump(31)),
        (80, ParsedOp::LoadLocal(v)),
        (83, ParsedOp::LoadLocal(i_slot)),
        (86, ParsedOp::LoadLocal(t_slot)),
        (89, ParsedOp::SetIndexOnObject),
        (90, ParsedOp::Pop),
    ];

    assert_eq!(
        nested_indexed_rmw_candidate(&parsed),
        Some(NestedIndexedRmwCandidate {
            receiver_slot: v,
            index_slot: i_slot,
            value_slot: t_slot,
            setindex_site_index: 23,
            nested_backedge_site_index: 19,
            read_site_indices: vec![2, 11, 14],
        })
    );
}

#[test]
fn indexed_object_property_accumulation_requires_accumulator_storeback() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(10)),
        (3, ParsedOp::LoadLocal(0)),
        (6, ParsedOp::LoadLocal(9)),
        (9, ParsedOp::GetIndexOnObject),
        (10, ParsedOp::GetPropOnObject(0)),
        (13, ParsedOp::Lt),
        (14, ParsedOp::JumpIfFalse(112)),
        (19, ParsedOp::LoadLocal(2)),
        (22, ParsedOp::LoadLocal(0)),
        (25, ParsedOp::LoadLocal(9)),
        (28, ParsedOp::GetIndexOnObject),
        (29, ParsedOp::LoadLocal(10)),
        (32, ParsedOp::GetIndexOnObject),
        (33, ParsedOp::GetPropOnObject(68)),
        (36, ParsedOp::LoadLocal(0)),
        (39, ParsedOp::LoadLocal(9)),
        (42, ParsedOp::GetIndexOnObject),
        (43, ParsedOp::LoadLocal(10)),
        (46, ParsedOp::GetIndexOnObject),
        (47, ParsedOp::GetPropOnObject(76)),
        (50, ParsedOp::Add),
        (51, ParsedOp::Add),
        (52, ParsedOp::Dup),
        (53, ParsedOp::Dup),
        (54, ParsedOp::StoreLocal(2)),
        (57, ParsedOp::ResetLocalCellNop),
        (70, ParsedOp::Pop),
        (71, ParsedOp::Pop),
        (72, ParsedOp::LoadLocal(10)),
        (75, ParsedOp::Inc),
        (76, ParsedOp::StoreLocal(10)),
        (77, ParsedOp::ResetLocalCellNop),
        (80, ParsedOp::ResetLocalCellNop),
        (107, ParsedOp::Jump(0)),
        (112, ParsedOp::ReturnUndef),
    ];

    assert_eq!(
        indexed_object_property_accumulation_storeback_requirement(&parsed, &[10]),
        Some(IndexedObjectPropertyAccumulationStorebackRequirement {
            receiver_slot: 0,
            outer_index_slot: 9,
            induction_slot: 10,
            accumulator_slot: 2,
            length_prop_idx: 0,
            lhs_prop_idx: 68,
            rhs_prop_idx: 76,
        })
    );
    assert_eq!(
        indexed_object_property_accumulation_storeback_requirement(&parsed, &[2, 10]),
        None,
        "carrying the accumulator closes this refusal mouth"
    );
    assert!(indexed_object_property_accumulation_storeback_ready(
        &parsed,
        &[2, 10]
    ));
    assert!(!indexed_object_property_accumulation_storeback_ready(
        &parsed,
        &[10]
    ));
}

#[test]
fn nested_indexed_rmw_rejects_post_write_heap_read() {
    let mut parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::LoadLocal(1)),
        (6, ParsedOp::GetIndexOnObject),
        (7, ParsedOp::StoreLocal(2)),
        (10, ParsedOp::Jump(3)),
        (13, ParsedOp::LoadLocal(0)),
        (16, ParsedOp::LoadLocal(1)),
        (19, ParsedOp::LoadLocal(2)),
        (22, ParsedOp::SetIndexOnObject),
    ];
    parsed.push((23, ParsedOp::LoadLocal(0)));
    parsed.push((26, ParsedOp::GetPropOnObject(9)));

    assert_eq!(nested_indexed_rmw_candidate(&parsed), None);
}

#[test]
fn nested_indexed_rmw_rejects_nonlocal_write_value() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::LoadLocal(1)),
        (6, ParsedOp::GetIndexOnObject),
        (7, ParsedOp::StoreLocal(2)),
        (10, ParsedOp::Jump(3)),
        (13, ParsedOp::LoadLocal(0)),
        (16, ParsedOp::LoadLocal(1)),
        (19, ParsedOp::PushI32(1)),
        (24, ParsedOp::SetIndexOnObject),
    ];

    assert_eq!(nested_indexed_rmw_candidate(&parsed), None);
}

#[test]
fn indexed_overwrite_bound_evidence_accepts_same_receiver_length_bound() {
    let mut constants = ConstantsPool::new();
    let length_idx = constants.intern(Constant::String("length".to_string()));
    let parsed = vec![
        (0, ParsedOp::LoadLocal(1)),
        (3, ParsedOp::LoadLocal(0)),
        (6, ParsedOp::GetPropOnObject(length_idx)),
        (9, ParsedOp::Lt),
        (10, ParsedOp::JumpIfFalse(40)),
        (15, ParsedOp::LoadLocal(2)),
        (18, ParsedOp::LoadLocal(0)),
        (21, ParsedOp::LoadLocal(1)),
        (24, ParsedOp::GetIndexOnObject),
        (25, ParsedOp::Add),
        (26, ParsedOp::StoreLocal(2)),
        (29, ParsedOp::Jump(15)),
        (32, ParsedOp::LoadLocal(0)),
        (35, ParsedOp::LoadLocal(1)),
        (38, ParsedOp::LoadLocal(2)),
        (41, ParsedOp::SetIndexOnObject),
    ];
    let candidate = nested_indexed_rmw_candidate(&parsed).expect("candidate");

    assert_eq!(
        indexed_overwrite_bound_evidence(&parsed, &constants, &candidate),
        Some(IndexedOverwriteBoundEvidence {
            receiver_slot: 0,
            index_slot: 1,
            value_slot: 2,
            setindex_site_index: 15,
            bound_receiver_slot: 0,
            bound_site_index: 3,
            bound_matches_write_receiver: true,
        })
    );
}

#[test]
fn indexed_overwrite_bound_evidence_marks_spectral_cross_receiver_bound() {
    let mut constants = ConstantsPool::new();
    let length_idx = constants.intern(Constant::String("length".to_string()));
    let u = 0;
    let v = 1;
    let i_slot = 4;
    let t_slot = 5;
    let j_slot = 6;
    let parsed = vec![
        (0, ParsedOp::LoadLocal(i_slot)),
        (3, ParsedOp::LoadLocal(u)),
        (6, ParsedOp::GetPropOnObject(length_idx)),
        (9, ParsedOp::Lt),
        (10, ParsedOp::JumpIfFalse(90)),
        (15, ParsedOp::PushI32(0)),
        (20, ParsedOp::InitLocal(t_slot)),
        (23, ParsedOp::PushI32(0)),
        (28, ParsedOp::InitLocal(j_slot)),
        (31, ParsedOp::LoadLocal(j_slot)),
        (34, ParsedOp::LoadLocal(u)),
        (37, ParsedOp::GetPropOnObject(length_idx)),
        (40, ParsedOp::Lt),
        (41, ParsedOp::JumpIfFalse(70)),
        (46, ParsedOp::LoadLocal(t_slot)),
        (49, ParsedOp::LoadLocal(u)),
        (52, ParsedOp::LoadLocal(j_slot)),
        (55, ParsedOp::GetIndexOnObject),
        (56, ParsedOp::Mul),
        (57, ParsedOp::Add),
        (58, ParsedOp::Dup),
        (59, ParsedOp::StoreLocal(t_slot)),
        (62, ParsedOp::Pop),
        (63, ParsedOp::LoadLocal(j_slot)),
        (66, ParsedOp::PushI32(1)),
        (71, ParsedOp::Add),
        (72, ParsedOp::StoreLocal(j_slot)),
        (75, ParsedOp::Jump(31)),
        (80, ParsedOp::LoadLocal(v)),
        (83, ParsedOp::LoadLocal(i_slot)),
        (86, ParsedOp::LoadLocal(t_slot)),
        (89, ParsedOp::SetIndexOnObject),
        (90, ParsedOp::Pop),
    ];
    let candidate = nested_indexed_rmw_candidate(&parsed).expect("candidate");

    assert_eq!(
        indexed_overwrite_bound_evidence(&parsed, &constants, &candidate),
        Some(IndexedOverwriteBoundEvidence {
            receiver_slot: v,
            index_slot: i_slot,
            value_slot: t_slot,
            setindex_site_index: 31,
            bound_receiver_slot: u,
            bound_site_index: 3,
            bound_matches_write_receiver: false,
        })
    );
}

#[test]
fn spectral_pair_length_fact_requirement_marks_cross_receiver_bound() {
    let mut constants = ConstantsPool::new();
    let length_idx = constants.intern(Constant::String("length".to_string()));
    let u = 0;
    let v = 1;
    let i_slot = 4;
    let t_slot = 5;
    let j_slot = 6;
    let parsed = vec![
        (0, ParsedOp::LoadLocal(i_slot)),
        (3, ParsedOp::LoadLocal(u)),
        (6, ParsedOp::GetPropOnObject(length_idx)),
        (9, ParsedOp::Lt),
        (10, ParsedOp::JumpIfFalse(90)),
        (15, ParsedOp::PushI32(0)),
        (20, ParsedOp::InitLocal(t_slot)),
        (23, ParsedOp::PushI32(0)),
        (28, ParsedOp::InitLocal(j_slot)),
        (31, ParsedOp::LoadLocal(j_slot)),
        (34, ParsedOp::LoadLocal(u)),
        (37, ParsedOp::GetPropOnObject(length_idx)),
        (40, ParsedOp::Lt),
        (41, ParsedOp::JumpIfFalse(70)),
        (46, ParsedOp::LoadLocal(t_slot)),
        (49, ParsedOp::LoadLocal(u)),
        (52, ParsedOp::LoadLocal(j_slot)),
        (55, ParsedOp::GetIndexOnObject),
        (56, ParsedOp::Mul),
        (57, ParsedOp::Add),
        (58, ParsedOp::Dup),
        (59, ParsedOp::StoreLocal(t_slot)),
        (62, ParsedOp::Pop),
        (63, ParsedOp::LoadLocal(j_slot)),
        (66, ParsedOp::PushI32(1)),
        (71, ParsedOp::Add),
        (72, ParsedOp::StoreLocal(j_slot)),
        (75, ParsedOp::Jump(31)),
        (80, ParsedOp::LoadLocal(v)),
        (83, ParsedOp::LoadLocal(i_slot)),
        (86, ParsedOp::LoadLocal(t_slot)),
        (89, ParsedOp::SetIndexOnObject),
        (90, ParsedOp::Pop),
    ];
    let candidate = nested_indexed_rmw_candidate(&parsed).expect("candidate");
    let bound =
        indexed_overwrite_bound_evidence(&parsed, &constants, &candidate).expect("overwrite bound");

    assert_eq!(
        spectral_pair_length_fact_requirements(Some(&bound)),
        vec![SpectralPairLengthFactRequirement {
            bound_receiver_slot: u,
            write_receiver_slot: v,
            index_slot: i_slot,
            value_slot: t_slot,
            setindex_site_index: 31,
            bound_site_index: 3,
        }]
    );
}

#[test]
fn local_captured_upvalue_guard_forms_spectral_pair_bound_requirement() {
    let constants = ConstantsPool::new();
    let u = 0;
    let v = 1;
    let i_slot = 2;
    let t_slot = 3;
    let j_slot = 4;
    let parsed = vec![
        (
            0,
            ParsedOp::LocalCapturedUpvalueLt {
                lhs_local_slot: i_slot,
                rhs_upvalue_slot: 0,
                resume_pc: 7,
            },
        ),
        (7, ParsedOp::JumpIfFalse(90)),
        (
            12,
            ParsedOp::LocalCapturedUpvalueLt {
                lhs_local_slot: j_slot,
                rhs_upvalue_slot: 0,
                resume_pc: 19,
            },
        ),
        (19, ParsedOp::JumpIfFalse(70)),
        (24, ParsedOp::LoadLocal(t_slot)),
        (27, ParsedOp::LoadLocal(u)),
        (30, ParsedOp::LoadLocal(j_slot)),
        (33, ParsedOp::GetIndexOnObject),
        (34, ParsedOp::Add),
        (35, ParsedOp::StoreLocal(t_slot)),
        (38, ParsedOp::LoadLocal(j_slot)),
        (41, ParsedOp::Inc),
        (42, ParsedOp::StoreLocal(j_slot)),
        (45, ParsedOp::Jump(12)),
        (50, ParsedOp::LoadLocal(v)),
        (53, ParsedOp::LoadLocal(i_slot)),
        (56, ParsedOp::LoadLocal(t_slot)),
        (59, ParsedOp::SetIndexOnObject),
        (60, ParsedOp::Pop),
        (63, ParsedOp::Jump(0)),
        (90, ParsedOp::ReturnUndef),
    ];
    let candidate = nested_indexed_rmw_candidate(&parsed).expect("candidate");
    let bound = indexed_overwrite_bound_evidence(&parsed, &constants, &candidate)
        .expect("captured upvalue overwrite bound");

    assert_eq!(
        bound,
        IndexedOverwriteBoundEvidence {
            receiver_slot: v,
            index_slot: i_slot,
            value_slot: t_slot,
            setindex_site_index: 17,
            bound_receiver_slot: u,
            bound_site_index: 0,
            bound_matches_write_receiver: false,
        }
    );
    assert_eq!(
        spectral_pair_length_fact_requirements(Some(&bound)),
        vec![SpectralPairLengthFactRequirement {
            bound_receiver_slot: u,
            write_receiver_slot: v,
            index_slot: i_slot,
            value_slot: t_slot,
            setindex_site_index: 17,
            bound_site_index: 0,
        }]
    );
}

#[test]
fn fused_spectral_read_forms_pair_bound_and_read_site() {
    let constants = ConstantsPool::new();
    let u = 0;
    let v = 1;
    let i_slot = 2;
    let t_slot = 3;
    let j_slot = 4;
    let parsed = vec![
        (
            0,
            ParsedOp::LocalCapturedUpvalueLt {
                lhs_local_slot: i_slot,
                rhs_upvalue_slot: 0,
                resume_pc: 7,
            },
        ),
        (7, ParsedOp::JumpIfFalse(90)),
        (
            12,
            ParsedOp::LocalCapturedUpvalueLt {
                lhs_local_slot: j_slot,
                rhs_upvalue_slot: 0,
                resume_pc: 19,
            },
        ),
        (19, ParsedOp::JumpIfFalse(70)),
        (
            24,
            ParsedOp::SpectralCallReadMulAccumulate {
                leaf: DirectCallLeaf::Arg0Arg1SpectralNormA,
                read_resume_pc: 0,
                row_slot: i_slot,
                arg1_slot: j_slot,
                receiver_slot: u,
                read_index_slot: j_slot,
                accumulator_slot: t_slot,
            },
        ),
        (27, ParsedOp::LoadLocal(j_slot)),
        (30, ParsedOp::Inc),
        (31, ParsedOp::StoreLocal(j_slot)),
        (34, ParsedOp::Jump(12)),
        (39, ParsedOp::LoadLocal(v)),
        (42, ParsedOp::LoadLocal(i_slot)),
        (45, ParsedOp::LoadLocal(t_slot)),
        (48, ParsedOp::SetIndexOnObject),
        (49, ParsedOp::Pop),
        (52, ParsedOp::Jump(0)),
        (90, ParsedOp::ReturnUndef),
    ];
    let candidate = nested_indexed_rmw_candidate(&parsed).expect("candidate");
    let bound = indexed_overwrite_bound_evidence(&parsed, &constants, &candidate)
        .expect("captured upvalue overwrite bound");
    let requirements = spectral_pair_length_fact_requirements(Some(&bound));

    assert_eq!(
        requirements,
        vec![SpectralPairLengthFactRequirement {
            bound_receiver_slot: u,
            write_receiver_slot: v,
            index_slot: i_slot,
            value_slot: t_slot,
            setindex_site_index: 12,
            bound_site_index: 0,
        }]
    );
    assert_eq!(
        spectral_pair_packed_read_site_indices(&parsed, &requirements),
        vec![4]
    );
    assert!(
        spectral_pair_local_captured_upvalue_lt_no_deopt_guard(
            &parsed,
            2,
            j_slot,
            0,
            &requirements,
        ),
        "the fused spectral read consumes the same captured length guard as its bound proof"
    );
}

fn spectral_row_store_loop_fixture(transposed_call: bool) -> Vec<(usize, ParsedOp)> {
    let u = 0;
    let v = 1;
    let i_slot = 2;
    let t_slot = 3;
    let j_slot = 4;
    let (row_slot, arg1_slot) = if transposed_call {
        (j_slot, i_slot)
    } else {
        (i_slot, j_slot)
    };
    vec![
        (0, ParsedOp::LoadLocal(i_slot)),
        (3, ParsedOp::LoadLocal(u)),
        (6, ParsedOp::IcPropertyGet(0)),
        (9, ParsedOp::Lt),
        (10, ParsedOp::JumpIfFalse(176)),
        (15, ParsedOp::TdzSeedLocal(t_slot)),
        (19, ParsedOp::PushI32(0)),
        (24, ParsedOp::InitLocal(t_slot)),
        (27, ParsedOp::PushI32(0)),
        (32, ParsedOp::InitLocal(j_slot)),
        (35, ParsedOp::LoadLocal(j_slot)),
        (38, ParsedOp::ResetLocalCellNop),
        (41, ParsedOp::StoreLocal(j_slot)),
        (44, ParsedOp::LoadLocal(j_slot)),
        (47, ParsedOp::LoadLocal(u)),
        (50, ParsedOp::IcPropertyGet(0)),
        (53, ParsedOp::Lt),
        (54, ParsedOp::JumpIfFalse(129)),
        (
            77,
            ParsedOp::SpectralCallReadMulAccumulate {
                leaf: DirectCallLeaf::Arg0Arg1SpectralNormA,
                read_resume_pc: 0,
                row_slot,
                arg1_slot,
                receiver_slot: u,
                read_index_slot: j_slot,
                accumulator_slot: t_slot,
            },
        ),
        (93, ParsedOp::LoadLocal(j_slot)),
        (96, ParsedOp::ResetLocalCellNop),
        (99, ParsedOp::StoreLocal(j_slot)),
        (102, ParsedOp::LoadLocal(j_slot)),
        (105, ParsedOp::ToNumeric),
        (106, ParsedOp::Dup),
        (107, ParsedOp::StoreLocal(5)),
        (110, ParsedOp::Inc),
        (111, ParsedOp::StoreLocal(6)),
        (114, ParsedOp::LoadLocal(6)),
        (117, ParsedOp::StoreLocal(j_slot)),
        (120, ParsedOp::LoadLocal(5)),
        (123, ParsedOp::Pop),
        (124, ParsedOp::Jump(44)),
        (129, ParsedOp::LoadLocal(v)),
        (132, ParsedOp::LoadLocal(i_slot)),
        (135, ParsedOp::LoadLocal(t_slot)),
        (138, ParsedOp::SetIndexOnObject),
        (139, ParsedOp::Pop),
        (140, ParsedOp::LoadLocal(i_slot)),
        (143, ParsedOp::ResetLocalCellNop),
        (146, ParsedOp::StoreLocal(i_slot)),
        (149, ParsedOp::LoadLocal(i_slot)),
        (152, ParsedOp::ToNumeric),
        (153, ParsedOp::Dup),
        (154, ParsedOp::StoreLocal(7)),
        (157, ParsedOp::Inc),
        (158, ParsedOp::StoreLocal(8)),
        (161, ParsedOp::LoadLocal(8)),
        (164, ParsedOp::StoreLocal(i_slot)),
        (167, ParsedOp::LoadLocal(7)),
        (170, ParsedOp::Pop),
        (171, ParsedOp::Jump(0)),
        (176, ParsedOp::ReturnUndef),
    ]
}

#[test]
fn spectral_row_store_loop_shape_recognizes_both_orientations() {
    let normal =
        spectral_row_store_loop_shape(&spectral_row_store_loop_fixture(false)).expect("normal");
    assert_eq!(
        normal,
        SpectralRowStoreLoopShape {
            read_receiver_slot: 0,
            write_receiver_slot: 1,
            outer_slot: 2,
            accumulator_slot: 3,
            inner_slot: 4,
            transposed_call: false,
        }
    );

    let transposed =
        spectral_row_store_loop_shape(&spectral_row_store_loop_fixture(true)).expect("transposed");
    assert_eq!(
        transposed,
        SpectralRowStoreLoopShape {
            transposed_call: true,
            ..normal
        }
    );
}

#[test]
fn spectral_row_store_entry_request_requires_two_distinct_parameter_receivers() {
    let normal = spectral_row_store_loop_fixture(false);
    let request = spectral_row_store_entry_request(&normal, 2).expect("entry request");
    assert_eq!(request.read_object_param_slot, 0);
    assert_eq!(request.write_object_param_slot, 1);
    assert!(!request.shape.transposed_call);

    let transposed = spectral_row_store_loop_fixture(true);
    let request = spectral_row_store_entry_request(&transposed, 2).expect("entry request");
    assert_eq!(request.read_object_param_slot, 0);
    assert_eq!(request.write_object_param_slot, 1);
    assert!(request.shape.transposed_call);

    assert!(spectral_row_store_entry_request(&normal, 1).is_none());
}

#[test]
fn spectral_pair_requirement_forms_affine_loop_bound_proof() {
    let constants = ConstantsPool::new();
    let u = 0;
    let v = 1;
    let i_slot = 2;
    let t_slot = 3;
    let j_slot = 4;
    let parsed = vec![
        (
            0,
            ParsedOp::LocalCapturedUpvalueLt {
                lhs_local_slot: i_slot,
                rhs_upvalue_slot: 0,
                resume_pc: 7,
            },
        ),
        (7, ParsedOp::JumpIfFalse(90)),
        (
            12,
            ParsedOp::LocalCapturedUpvalueLt {
                lhs_local_slot: j_slot,
                rhs_upvalue_slot: 0,
                resume_pc: 19,
            },
        ),
        (19, ParsedOp::JumpIfFalse(70)),
        (24, ParsedOp::LoadLocal(t_slot)),
        (27, ParsedOp::LoadLocal(u)),
        (30, ParsedOp::LoadLocal(j_slot)),
        (33, ParsedOp::GetIndexOnObject),
        (34, ParsedOp::Add),
        (35, ParsedOp::StoreLocal(t_slot)),
        (38, ParsedOp::LoadLocal(j_slot)),
        (41, ParsedOp::Inc),
        (42, ParsedOp::StoreLocal(j_slot)),
        (45, ParsedOp::Jump(12)),
        (50, ParsedOp::LoadLocal(v)),
        (53, ParsedOp::LoadLocal(i_slot)),
        (56, ParsedOp::LoadLocal(t_slot)),
        (59, ParsedOp::SetIndexOnObject),
        (60, ParsedOp::Pop),
        (63, ParsedOp::Jump(0)),
        (90, ParsedOp::ReturnUndef),
    ];
    let candidate = nested_indexed_rmw_candidate(&parsed).expect("candidate");
    let bound = indexed_overwrite_bound_evidence(&parsed, &constants, &candidate)
        .expect("captured upvalue overwrite bound");
    let requirements = spectral_pair_length_fact_requirements(Some(&bound));
    let affine_sites =
        packed_read_affine_index_sites_with_spectral_pair(&parsed, None, &requirements);
    let groups = packed_read_affine_index_groups(&affine_sites);
    let proofs =
        packed_read_affine_loop_bound_proofs_with_spectral_pair(&parsed, &groups, &requirements);

    assert_eq!(affine_sites.len(), 1);
    assert_eq!(
        proofs,
        vec![PackedReadAffineLoopBoundProof {
            receiver_slot: u,
            index_slot: j_slot,
            max_non_negative_offset: 0,
            exclusive_upper_bound: PackedReadAffineUpperBound::SpectralPairLength {
                write_receiver_slot: v,
                bound_site_index: 0,
                setindex_site_index: 17,
            },
        }]
    );
}

#[test]
fn spectral_pair_length_fact_matches_final_setindex_site() {
    let requirements = vec![SpectralPairLengthFactRequirement {
        bound_receiver_slot: 0,
        write_receiver_slot: 1,
        index_slot: 4,
        value_slot: 5,
        setindex_site_index: 31,
        bound_site_index: 3,
    }];

    assert_eq!(
        spectral_pair_length_fact_for_setindex(&requirements, 31),
        Some(&requirements[0])
    );
    assert_eq!(
        spectral_pair_length_fact_for_setindex(&requirements, 30),
        None
    );
}

#[test]
fn indexed_post_write_pair_no_deopt_gate_diagnostic_names_subgates() {
    assert_eq!(
        indexed_post_write_pair_no_deopt_gate_diagnostic(false, true, 1, false, true),
        "Some(env_enabled=false, resume_probe=true, spectral_pair_requirement_count=1, bound_matches_write_receiver=false, empty_payload_empty_stack_candidate=true)"
    );
}

#[test]
fn indexed_post_write_pair_no_deopt_is_not_resume_probe_gated() {
    assert!(indexed_post_write_pair_no_deopt_admitted(
        true, 1, false, true
    ));
    assert!(indexed_post_write_pair_no_deopt_admitted(
        true, 0, true, true
    ));
    assert!(!indexed_post_write_pair_no_deopt_admitted(
        false, 1, false, true
    ));
    assert!(indexed_post_write_pair_no_deopt_admitted(
        true, 0, false, true
    ));
    assert!(!indexed_post_write_pair_no_deopt_admitted(
        true, 1, false, false
    ));
}

#[test]
fn indexed_overwrite_bound_evidence_accepts_ic_length_bound() {
    let constants = ConstantsPool::new();
    let length_ic = crate::ic_table::lookup_by_key("length").expect("length IC entry");
    let parsed = vec![
        (0, ParsedOp::LoadLocal(1)),
        (3, ParsedOp::LoadLocal(0)),
        (6, ParsedOp::IcPropertyGet(length_ic)),
        (9, ParsedOp::Lt),
        (10, ParsedOp::JumpIfFalse(40)),
        (15, ParsedOp::LoadLocal(2)),
        (18, ParsedOp::LoadLocal(0)),
        (21, ParsedOp::LoadLocal(1)),
        (24, ParsedOp::GetIndexOnObject),
        (25, ParsedOp::Add),
        (26, ParsedOp::StoreLocal(2)),
        (29, ParsedOp::Jump(15)),
        (32, ParsedOp::LoadLocal(0)),
        (35, ParsedOp::LoadLocal(1)),
        (38, ParsedOp::LoadLocal(2)),
        (41, ParsedOp::SetIndexOnObject),
    ];
    let candidate = nested_indexed_rmw_candidate(&parsed).expect("candidate");

    assert_eq!(
        indexed_overwrite_bound_evidence(&parsed, &constants, &candidate),
        Some(IndexedOverwriteBoundEvidence {
            receiver_slot: 0,
            index_slot: 1,
            value_slot: 2,
            setindex_site_index: 15,
            bound_receiver_slot: 0,
            bound_site_index: 3,
            bound_matches_write_receiver: true,
        })
    );
}

#[test]
fn paired_length_equality_evidence_accepts_bound_write_pair() {
    let mut constants = ConstantsPool::new();
    let length_idx = constants.intern(Constant::String("length".to_string()));
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::GetPropOnObject(length_idx)),
        (6, ParsedOp::LoadLocal(1)),
        (9, ParsedOp::GetPropOnObject(length_idx)),
        (12, ParsedOp::StrictEq),
        (13, ParsedOp::JumpIfFalse(80)),
        (16, ParsedOp::LoadLocal(4)),
        (19, ParsedOp::LoadLocal(0)),
        (22, ParsedOp::GetPropOnObject(length_idx)),
        (25, ParsedOp::Lt),
        (26, ParsedOp::JumpIfFalse(90)),
        (31, ParsedOp::LoadLocal(5)),
        (34, ParsedOp::LoadLocal(0)),
        (37, ParsedOp::LoadLocal(4)),
        (40, ParsedOp::GetIndexOnObject),
        (41, ParsedOp::Add),
        (42, ParsedOp::StoreLocal(5)),
        (45, ParsedOp::Jump(31)),
        (50, ParsedOp::LoadLocal(1)),
        (53, ParsedOp::LoadLocal(4)),
        (56, ParsedOp::LoadLocal(5)),
        (59, ParsedOp::SetIndexOnObject),
    ];
    let candidate = nested_indexed_rmw_candidate(&parsed).expect("candidate");
    let bound =
        indexed_overwrite_bound_evidence(&parsed, &constants, &candidate).expect("overwrite bound");

    assert_eq!(
        paired_length_equality_evidence(&parsed, &constants, &bound),
        Some(PairedLengthEqualityEvidence {
            lhs_slot: 0,
            rhs_slot: 1,
            equality_site_index: 4,
            proves_bound_to_write_pair: true,
        })
    );
}

#[test]
fn paired_length_equality_evidence_accepts_reversed_ic_pair() {
    let constants = ConstantsPool::new();
    let length_ic = crate::ic_table::lookup_by_key("length").expect("length IC entry");
    let parsed = vec![
        (0, ParsedOp::LoadLocal(1)),
        (3, ParsedOp::IcPropertyGet(length_ic)),
        (6, ParsedOp::LoadLocal(0)),
        (9, ParsedOp::IcPropertyGet(length_ic)),
        (12, ParsedOp::Eq),
        (13, ParsedOp::Pop),
        (16, ParsedOp::LoadLocal(4)),
        (19, ParsedOp::LoadLocal(0)),
        (22, ParsedOp::IcPropertyGet(length_ic)),
        (25, ParsedOp::Lt),
        (26, ParsedOp::JumpIfFalse(90)),
        (31, ParsedOp::LoadLocal(5)),
        (34, ParsedOp::LoadLocal(0)),
        (37, ParsedOp::LoadLocal(4)),
        (40, ParsedOp::GetIndexOnObject),
        (41, ParsedOp::Add),
        (42, ParsedOp::StoreLocal(5)),
        (45, ParsedOp::Jump(31)),
        (50, ParsedOp::LoadLocal(1)),
        (53, ParsedOp::LoadLocal(4)),
        (56, ParsedOp::LoadLocal(5)),
        (59, ParsedOp::SetIndexOnObject),
    ];
    let candidate = nested_indexed_rmw_candidate(&parsed).expect("candidate");
    let bound =
        indexed_overwrite_bound_evidence(&parsed, &constants, &candidate).expect("overwrite bound");

    assert_eq!(
        paired_length_equality_evidence(&parsed, &constants, &bound),
        Some(PairedLengthEqualityEvidence {
            lhs_slot: 1,
            rhs_slot: 0,
            equality_site_index: 4,
            proves_bound_to_write_pair: true,
        })
    );
}

#[test]
fn paired_length_equality_evidence_reports_none_for_spectral_shape() {
    let mut constants = ConstantsPool::new();
    let length_idx = constants.intern(Constant::String("length".to_string()));
    let u = 0;
    let v = 1;
    let i_slot = 4;
    let t_slot = 5;
    let j_slot = 6;
    let parsed = vec![
        (0, ParsedOp::LoadLocal(i_slot)),
        (3, ParsedOp::LoadLocal(u)),
        (6, ParsedOp::GetPropOnObject(length_idx)),
        (9, ParsedOp::Lt),
        (10, ParsedOp::JumpIfFalse(90)),
        (15, ParsedOp::PushI32(0)),
        (20, ParsedOp::InitLocal(t_slot)),
        (23, ParsedOp::PushI32(0)),
        (28, ParsedOp::InitLocal(j_slot)),
        (31, ParsedOp::LoadLocal(j_slot)),
        (34, ParsedOp::LoadLocal(u)),
        (37, ParsedOp::GetPropOnObject(length_idx)),
        (40, ParsedOp::Lt),
        (41, ParsedOp::JumpIfFalse(70)),
        (46, ParsedOp::LoadLocal(t_slot)),
        (49, ParsedOp::LoadLocal(u)),
        (52, ParsedOp::LoadLocal(j_slot)),
        (55, ParsedOp::GetIndexOnObject),
        (56, ParsedOp::Mul),
        (57, ParsedOp::Add),
        (58, ParsedOp::Dup),
        (59, ParsedOp::StoreLocal(t_slot)),
        (62, ParsedOp::Pop),
        (63, ParsedOp::LoadLocal(j_slot)),
        (66, ParsedOp::PushI32(1)),
        (71, ParsedOp::Add),
        (72, ParsedOp::StoreLocal(j_slot)),
        (75, ParsedOp::Jump(31)),
        (80, ParsedOp::LoadLocal(v)),
        (83, ParsedOp::LoadLocal(i_slot)),
        (86, ParsedOp::LoadLocal(t_slot)),
        (89, ParsedOp::SetIndexOnObject),
        (90, ParsedOp::Pop),
    ];
    let candidate = nested_indexed_rmw_candidate(&parsed).expect("candidate");
    let bound =
        indexed_overwrite_bound_evidence(&parsed, &constants, &candidate).expect("overwrite bound");

    assert_eq!(
        paired_length_equality_evidence(&parsed, &constants, &bound),
        None
    );
    assert_eq!(
        spectral_pair_length_fact_requirements(Some(&bound)),
        vec![SpectralPairLengthFactRequirement {
            bound_receiver_slot: u,
            write_receiver_slot: v,
            index_slot: i_slot,
            value_slot: t_slot,
            setindex_site_index: 31,
            bound_site_index: 3,
        }]
    );
}

#[test]
fn indexed_post_write_resume_evidence_accepts_discarded_assignment_value() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(4)),
        (3, ParsedOp::LoadLocal(0)),
        (6, ParsedOp::GetPropOnObject(0)),
        (9, ParsedOp::Lt),
        (10, ParsedOp::JumpIfFalse(90)),
        (15, ParsedOp::PushI32(0)),
        (20, ParsedOp::InitLocal(5)),
        (23, ParsedOp::PushI32(0)),
        (28, ParsedOp::InitLocal(6)),
        (31, ParsedOp::LoadLocal(6)),
        (34, ParsedOp::LoadLocal(0)),
        (37, ParsedOp::GetPropOnObject(0)),
        (40, ParsedOp::Lt),
        (41, ParsedOp::JumpIfFalse(70)),
        (46, ParsedOp::LoadLocal(5)),
        (49, ParsedOp::LoadLocal(0)),
        (52, ParsedOp::LoadLocal(6)),
        (55, ParsedOp::GetIndexOnObject),
        (56, ParsedOp::Mul),
        (57, ParsedOp::Add),
        (58, ParsedOp::Dup),
        (59, ParsedOp::StoreLocal(5)),
        (62, ParsedOp::Pop),
        (63, ParsedOp::LoadLocal(6)),
        (66, ParsedOp::PushI32(1)),
        (71, ParsedOp::Add),
        (72, ParsedOp::StoreLocal(6)),
        (75, ParsedOp::Jump(31)),
        (80, ParsedOp::LoadLocal(1)),
        (83, ParsedOp::LoadLocal(4)),
        (86, ParsedOp::LoadLocal(5)),
        (89, ParsedOp::SetIndexOnObject),
        (90, ParsedOp::Pop),
        (91, ParsedOp::LoadLocal(4)),
        (94, ParsedOp::PushI32(1)),
        (99, ParsedOp::Add),
        (100, ParsedOp::StoreLocal(4)),
        (103, ParsedOp::Jump(0)),
    ];
    let candidate = nested_indexed_rmw_candidate(&parsed).expect("candidate");

    assert_eq!(
        indexed_post_write_resume_evidence(&parsed, &candidate),
        Some(IndexedPostWriteResumeEvidence {
            setindex_site_index: 31,
            setindex_pc: 89,
            pop_site_index: 32,
            resume_pc_after_pop: 91,
            live_after_pop_slots: vec![4, 5],
            value_slot: 5,
            stack_value_discarded: true,
        })
    );
}

#[test]
fn indexed_post_write_readback_classifies_array_rw_accumulator_shape() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(11)),
        (3, ParsedOp::PushI32(500000)),
        (8, ParsedOp::Lt),
        (9, ParsedOp::JumpIfFalse(89)),
        (18, ParsedOp::LoadLocal(11)),
        (21, ParsedOp::PushI32(255)),
        (26, ParsedOp::BitAnd),
        (27, ParsedOp::InitLocal(12)),
        (30, ParsedOp::LoadLocal(6)),
        (33, ParsedOp::LoadLocal(12)),
        (36, ParsedOp::LoadLocal(6)),
        (39, ParsedOp::LoadLocal(12)),
        (42, ParsedOp::GetIndexOnObject),
        (43, ParsedOp::PushI32(1)),
        (48, ParsedOp::Add),
        (49, ParsedOp::SetIndexOnObject),
        (50, ParsedOp::Pop),
        (51, ParsedOp::LoadLocal(7)),
        (54, ParsedOp::LoadLocal(6)),
        (57, ParsedOp::LoadLocal(12)),
        (60, ParsedOp::GetIndexOnObject),
        (61, ParsedOp::Add),
        (62, ParsedOp::Dup),
        (63, ParsedOp::StoreLocal(7)),
        (66, ParsedOp::Pop),
        (67, ParsedOp::LoadLocal(11)),
        (73, ParsedOp::StoreLocal(11)),
        (76, ParsedOp::Jump(0)),
    ];

    assert_eq!(
        indexed_post_write_readback_candidate(&parsed),
        Some(IndexedPostWriteReadbackCandidate {
            receiver_slot: 6,
            index_slot: 12,
            value_local_slots: vec![6, 12],
            accumulator_slot: 7,
            setindex_site_index: 15,
            post_write_getindex_site_index: 20,
            accumulator_store_site_index: 23,
        })
    );
}

#[test]
fn loop_suffix_side_effect_rmw_classifies_ws_consume_suffix_shape() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(2)),
        (3, ParsedOp::LoadLocal(3)),
        (6, ParsedOp::SetPropOnObject(66)),
        (9, ParsedOp::Pop),
        (12, ParsedOp::LoadLocal(4)),
        (15, ParsedOp::LoadLocal(5)),
        (
            18,
            ParsedOp::HostNativeConstructor3ObjNumNumObjRet {
                ctor_slot: 0,
                object_kind: crate::ic_table::HostNativeObjectKind::Buffer,
            },
        ),
        (20, ParsedOp::SetIndexOnObject),
        (21, ParsedOp::Pop),
        (30, ParsedOp::TdzSeedLocal(5)),
        (34, ParsedOp::TdzSeedLocal(6)),
        (38, ParsedOp::LoadLocal(1)),
        (
            41,
            ParsedOp::HostNativeObjectProp {
                object_kind: crate::ic_table::HostNativeObjectKind::Buffer,
                prop_idx: 73,
            },
        ),
        (44, ParsedOp::LoadLocal(5)),
        (47, ParsedOp::LoadLocal(6)),
        (
            50,
            ParsedOp::HostNativeMethod2Void {
                receiver_slot: 1,
                prop_idx: 73,
                object_kind: crate::ic_table::HostNativeObjectKind::Buffer,
            },
        ),
        (52, ParsedOp::Pop),
        (55, ParsedOp::LoadLocal(7)),
        (58, ParsedOp::LoadLocal(8)),
        (
            61,
            ParsedOp::HostNativeConstructor3ObjNumNumObjRet {
                ctor_slot: 0,
                object_kind: crate::ic_table::HostNativeObjectKind::Buffer,
            },
        ),
        (63, ParsedOp::SetIndexOnObject),
        (64, ParsedOp::Pop),
        (67, ParsedOp::LoadLocal(0)),
        (70, ParsedOp::LoadLocal(5)),
        (73, ParsedOp::IcPropertyGet(0)),
        (76, ParsedOp::Sub),
        (77, ParsedOp::StoreLocal(0)),
        (80, ParsedOp::LoadLocal(0)),
        (83, ParsedOp::PushI32(0)),
        (88, ParsedOp::Gt),
        (89, ParsedOp::JumpIfTrue(30)),
        (94, ParsedOp::Return),
    ];

    assert_eq!(
        loop_suffix_side_effect_rmw_candidate(&parsed),
        Some(LoopSuffixSideEffectRmwCandidate {
            suffix_start_index: 9,
            suffix_entry_pc: 30,
            backedge_site_index: 30,
            pre_suffix_write_count: 2,
            suffix_setindex_site_indices: vec![20],
            suffix_host_void_site_indices: vec![15],
            loop_carried_store_slot: 0,
            loop_carried_store_site_index: 26,
        })
    );
}

#[test]
fn loop_suffix_side_effect_resume_contract_names_suffix_deopt_abi() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(2)),
        (3, ParsedOp::LoadLocal(3)),
        (6, ParsedOp::SetPropOnObject(66)),
        (9, ParsedOp::Pop),
        (12, ParsedOp::LoadLocal(4)),
        (15, ParsedOp::LoadLocal(5)),
        (
            18,
            ParsedOp::HostNativeConstructor3ObjNumNumObjRet {
                ctor_slot: 0,
                object_kind: crate::ic_table::HostNativeObjectKind::Buffer,
            },
        ),
        (20, ParsedOp::SetIndexOnObject),
        (21, ParsedOp::Pop),
        (30, ParsedOp::TdzSeedLocal(5)),
        (34, ParsedOp::TdzSeedLocal(6)),
        (38, ParsedOp::LoadLocal(1)),
        (
            41,
            ParsedOp::HostNativeObjectProp {
                object_kind: crate::ic_table::HostNativeObjectKind::Buffer,
                prop_idx: 73,
            },
        ),
        (44, ParsedOp::LoadLocal(5)),
        (47, ParsedOp::LoadLocal(6)),
        (
            50,
            ParsedOp::HostNativeMethod2Void {
                receiver_slot: 1,
                prop_idx: 73,
                object_kind: crate::ic_table::HostNativeObjectKind::Buffer,
            },
        ),
        (52, ParsedOp::Pop),
        (55, ParsedOp::LoadLocal(7)),
        (58, ParsedOp::LoadLocal(8)),
        (
            61,
            ParsedOp::HostNativeConstructor3ObjNumNumObjRet {
                ctor_slot: 0,
                object_kind: crate::ic_table::HostNativeObjectKind::Buffer,
            },
        ),
        (63, ParsedOp::SetIndexOnObject),
        (64, ParsedOp::Pop),
        (67, ParsedOp::LoadLocal(0)),
        (70, ParsedOp::LoadLocal(5)),
        (73, ParsedOp::IcPropertyGet(0)),
        (76, ParsedOp::Sub),
        (77, ParsedOp::StoreLocal(0)),
        (80, ParsedOp::LoadLocal(0)),
        (83, ParsedOp::PushI32(0)),
        (88, ParsedOp::Gt),
        (89, ParsedOp::JumpIfTrue(30)),
        (94, ParsedOp::Return),
    ];
    let candidate = loop_suffix_side_effect_rmw_candidate(&parsed).expect("suffix candidate");
    let contract = loop_suffix_side_effect_resume_contract(&parsed, candidate);

    assert_eq!(contract.live_ins, vec![0, 1, 5, 6, 7, 8]);
    assert_eq!(contract.storebacks, vec![0]);
    assert_eq!(contract.read_after_storebacks, vec![0]);
    assert_eq!(contract.dead_storebacks, Vec::<u16>::new());
    assert_eq!(contract.deopt_live_slots, vec![0, 1, 5, 6, 7, 8]);
    assert_eq!(contract.deopt_site_candidate.resume_pc, 30);
    assert_eq!(
        contract.deopt_site_candidate.argument_register_slots,
        vec![0, 1, 5, 6, 7, 8]
    );
    assert_eq!(
        contract.deopt_site_candidate.overflow_local_slots,
        vec![7, 8]
    );
    assert_eq!(contract.deopt_site_candidate.stack_depth, 0);
}

#[test]
fn loop_suffix_register_payload_deopt_plan_uses_frame_base_helper_without_memory_payload() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(2)),
        (3, ParsedOp::LoadLocal(3)),
        (6, ParsedOp::SetPropOnObject(66)),
        (9, ParsedOp::Pop),
        (12, ParsedOp::LoadLocal(4)),
        (15, ParsedOp::LoadLocal(5)),
        (
            18,
            ParsedOp::HostNativeConstructor3ObjNumNumObjRet {
                ctor_slot: 0,
                object_kind: crate::ic_table::HostNativeObjectKind::Buffer,
            },
        ),
        (20, ParsedOp::SetIndexOnObject),
        (21, ParsedOp::Pop),
        (30, ParsedOp::TdzSeedLocal(5)),
        (34, ParsedOp::TdzSeedLocal(6)),
        (38, ParsedOp::LoadLocal(1)),
        (
            41,
            ParsedOp::HostNativeObjectProp {
                object_kind: crate::ic_table::HostNativeObjectKind::Buffer,
                prop_idx: 73,
            },
        ),
        (44, ParsedOp::LoadLocal(5)),
        (47, ParsedOp::LoadLocal(6)),
        (
            50,
            ParsedOp::HostNativeMethod2Void {
                receiver_slot: 1,
                prop_idx: 73,
                object_kind: crate::ic_table::HostNativeObjectKind::Buffer,
            },
        ),
        (52, ParsedOp::Pop),
        (55, ParsedOp::LoadLocal(7)),
        (58, ParsedOp::LoadLocal(8)),
        (
            61,
            ParsedOp::HostNativeConstructor3ObjNumNumObjRet {
                ctor_slot: 0,
                object_kind: crate::ic_table::HostNativeObjectKind::Buffer,
            },
        ),
        (63, ParsedOp::SetIndexOnObject),
        (64, ParsedOp::Pop),
        (67, ParsedOp::LoadLocal(0)),
        (70, ParsedOp::LoadLocal(5)),
        (73, ParsedOp::IcPropertyGet(0)),
        (76, ParsedOp::Sub),
        (77, ParsedOp::StoreLocal(0)),
        (80, ParsedOp::LoadLocal(0)),
        (83, ParsedOp::PushI32(0)),
        (88, ParsedOp::Gt),
        (89, ParsedOp::JumpIfTrue(30)),
        (94, ParsedOp::Return),
    ];
    let candidate = loop_suffix_side_effect_rmw_candidate(&parsed).expect("suffix candidate");
    let contract = loop_suffix_side_effect_resume_contract(&parsed, candidate);
    let plan = loop_suffix_register_payload_deopt_plan(&contract)
        .expect("5-8 live locals use register payload helper without memory payload");

    assert_eq!(plan.helper_name, "deopt_trip_with_frame_base");
    assert_eq!(plan.helper_arg_count, 10);
    assert_eq!(
        plan.register_local_slots,
        vec![0, 1, 5, 6, 7, 8, u16::MAX, u16::MAX]
    );
    assert!(plan.memory_payload_local_slots.is_empty());
    assert_eq!(plan.frame_base_arg_index, Some(9));
}

#[test]
fn loop_suffix_register_payload_consumer_routes_after_padded_register_lane_lowering() {
    let plan = LoopSuffixRegisterPayloadDeoptPlan {
        helper_name: "deopt_trip_with_frame_base",
        helper_arg_count: 10,
        register_local_slots: vec![0, 1, 5, 6, 9, u16::MAX, u16::MAX, u16::MAX],
        memory_payload_local_slots: Vec::new(),
        frame_base_arg_index: Some(9),
    };

    let route = loop_suffix_register_payload_consumer_route(&plan);

    assert_eq!(route.first_missing, "compiled-metadata-publication");
    assert_eq!(
        route.next_pipeline,
        "P-LEJIT-WS-CONSUME-LOOP-SUFFIX-COMPILED-METADATA-PUBLICATION"
    );
    assert_eq!(route.padded_register_slots, vec![5, 6, 7]);
    assert!(route.requires_compiled_metadata);
    assert!(!route.requires_padded_lane_lowering);
    assert!(route.padded_lane_lowering_supported);
}

#[test]
fn loop_suffix_compiled_metadata_publication_routes_to_probe_admission() {
    let candidate = LoopSuffixSideEffectRmwCandidate {
        suffix_start_index: 73,
        suffix_entry_pc: 193,
        backedge_site_index: 143,
        pre_suffix_write_count: 2,
        suffix_setindex_site_indices: vec![131],
        suffix_host_void_site_indices: vec![99, 113],
        loop_carried_store_slot: 0,
        loop_carried_store_site_index: 138,
    };
    let contract = LoopSuffixSideEffectResumeContract {
        candidate,
        live_ins: vec![0, 1, 9],
        storebacks: vec![0, 5, 6],
        read_after_storebacks: vec![0, 5, 6],
        dead_storebacks: Vec::new(),
        deopt_live_slots: vec![0, 1, 5, 6, 9],
        deopt_site_candidate: cwc_suffix_deopt_site_candidate(193, &[0, 1, 5, 6, 9]),
    };
    let plan = loop_suffix_register_payload_deopt_plan(&contract).expect("register plan");

    let route = loop_suffix_compiled_metadata_publication_route(&contract, &plan);

    assert_eq!(route.first_missing, "probe-admission-before-compiledfn");
    assert_eq!(
        route.next_pipeline,
        "P-LEJIT-WS-CONSUME-LOOP-SUFFIX-PROBE-ADMISSION-BEFORE-COMPILEDFN"
    );
    assert!(route.compile_refuses_before_compiled_fn);
    assert!(route.requires_probe_admission);
    assert!(route.requires_compiled_fn_field);
    assert!(route.requires_deopt_site_publication);
}

#[test]
fn loop_suffix_probe_gate_is_explicit_and_default_off() {
    let saved = std::env::var("CRUFT_LEJIT_LOOP_SUFFIX_PROBE").ok();
    std::env::remove_var("CRUFT_LEJIT_LOOP_SUFFIX_PROBE");
    assert!(!loop_suffix_probe_enabled());

    std::env::set_var("CRUFT_LEJIT_LOOP_SUFFIX_PROBE", "1");
    assert!(loop_suffix_probe_enabled());

    match saved {
        Some(value) => std::env::set_var("CRUFT_LEJIT_LOOP_SUFFIX_PROBE", value),
        None => std::env::remove_var("CRUFT_LEJIT_LOOP_SUFFIX_PROBE"),
    }
}

#[test]
fn straight_line_publication_probe_gate_is_explicit_and_default_off() {
    let saved = std::env::var("CRUFT_LEJIT_STRAIGHT_LINE_PUBLICATION_PROBE").ok();
    std::env::remove_var("CRUFT_LEJIT_STRAIGHT_LINE_PUBLICATION_PROBE");
    assert!(!straight_line_publication_probe_enabled());

    std::env::set_var("CRUFT_LEJIT_STRAIGHT_LINE_PUBLICATION_PROBE", "1");
    assert!(straight_line_publication_probe_enabled());

    match saved {
        Some(value) => std::env::set_var("CRUFT_LEJIT_STRAIGHT_LINE_PUBLICATION_PROBE", value),
        None => std::env::remove_var("CRUFT_LEJIT_STRAIGHT_LINE_PUBLICATION_PROBE"),
    }
}

#[test]
fn frame_array_indexed_mutation_replay_prefix_requires_empty_stack_loop_entry() {
    let parsed = vec![
        (218, ParsedOp::LoadLocal(11)),
        (221, ParsedOp::LoadLocal(0)),
        (224, ParsedOp::Lt),
        (225, ParsedOp::JumpIfFalse(262)),
        (230, ParsedOp::LoadLocal(1)),
        (233, ParsedOp::LoadLocal(11)),
        (236, ParsedOp::LoadLocal(2)),
        (239, ParsedOp::LoadLocal(11)),
        (242, ParsedOp::GetIndexOnObject),
        (243, ParsedOp::SetIndexOnObject),
        (244, ParsedOp::Pop),
        (245, ParsedOp::LoadLocal(11)),
        (248, ParsedOp::ResetLocalCellNop),
        (251, ParsedOp::StoreLocal(11)),
        (254, ParsedOp::LoadLocal(11)),
        (257, ParsedOp::Inc),
        (257, ParsedOp::StoreLocal(11)),
        (257, ParsedOp::Jump(218)),
    ];

    assert_eq!(
        frame_array_indexed_mutation_replay_prefix_contract(&parsed),
        Some(FrameArrayIndexedMutationReplayPrefixContract {
            loop_entry_pc: 218,
            setindex_pc: 243,
            write_receiver_slot: 1,
            value_receiver_slot: 2,
            induction_slot: 11,
            post_write_increment_pc: 257,
            post_write_backedge_pc: 257,
        })
    );

    let mut mismatched_induction = parsed.clone();
    mismatched_induction[12].1 = ParsedOp::StoreLocal(12);
    assert_eq!(
        frame_array_indexed_mutation_replay_prefix_contract(&mismatched_induction),
        None
    );

    let mut aliased_receivers = parsed.clone();
    aliased_receivers[6].1 = ParsedOp::LoadLocal(1);
    assert_eq!(
        frame_array_indexed_mutation_replay_prefix_contract(&aliased_receivers),
        None
    );

    let mut mismatched_increment = parsed.clone();
    mismatched_increment[16].1 = ParsedOp::StoreLocal(12);
    assert_eq!(
        frame_array_indexed_mutation_replay_prefix_contract(&mismatched_increment),
        None
    );

    let mut malformed_increment = parsed;
    malformed_increment[15].1 = ParsedOp::Dec;
    assert_eq!(
        frame_array_indexed_mutation_replay_prefix_contract(&malformed_increment),
        None
    );
}

#[test]
fn indexed_write_safe_integer_overflow_stack_contract_maps_stable_receivers_and_carried_index() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(2)),
        (3, ParsedOp::LoadLocal(16)),
        (6, ParsedOp::LoadLocal(2)),
        (9, ParsedOp::LoadLocal(16)),
        (12, ParsedOp::PushI32(1)),
        (17, ParsedOp::AddI64),
        (18, ParsedOp::GetIndexOnObject),
        (19, ParsedOp::SetIndexOnObject),
        (20, ParsedOp::Pop),
        (21, ParsedOp::LoadLocal(16)),
        (24, ParsedOp::StoreLocal(16)),
        (27, ParsedOp::Jump(0)),
    ];
    let site = crate::deopt::DeoptSite {
        reason: crate::deopt::DeoptReason::IntegerOverflow { op_pc: 17 },
        resume_pc: 18,
        live_locals: vec![crate::deopt::DeoptLiveLocal {
            interp_slot: 16,
            jit_location: crate::deopt::JitLocation::Register(0),
        }],
        stack_depth: 1,
        stack_slots: vec![crate::deopt::DeoptLiveLocal {
            interp_slot: 0,
            jit_location: crate::deopt::JitLocation::Register(1),
        }],
    };

    assert_eq!(
        indexed_write_safe_integer_overflow_stack_contract(&parsed, &site),
        Some(IndexedWriteSafeIntegerOverflowStackContract {
            resume_pc: 18,
            write_receiver_slot: 2,
            induction_slot: 16,
            value_receiver_slot: 2,
            recovered_index_stack_slot: 0,
        })
    );

    let mut receiver_write = parsed.clone();
    receiver_write[10].1 = ParsedOp::StoreLocal(2);
    assert!(indexed_write_safe_integer_overflow_stack_contract(&receiver_write, &site).is_none());

    let mut stale_index = site.clone();
    stale_index.live_locals[0].jit_location = crate::deopt::JitLocation::Register(1);
    assert!(indexed_write_safe_integer_overflow_stack_contract(&parsed, &stale_index).is_none());
}

#[test]
fn indexed_write_safe_integer_overflow_domain_map_publishes_packet_lanes_only() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(2)),
        (3, ParsedOp::LoadLocal(16)),
        (6, ParsedOp::LoadLocal(2)),
        (9, ParsedOp::LoadLocal(16)),
        (12, ParsedOp::PushI32(1)),
        (17, ParsedOp::AddI64),
        (18, ParsedOp::GetIndexOnObject),
        (19, ParsedOp::SetIndexOnObject),
        (20, ParsedOp::Pop),
    ];
    let site = crate::deopt::DeoptSite {
        reason: crate::deopt::DeoptReason::IntegerOverflow { op_pc: 17 },
        resume_pc: 18,
        live_locals: vec![crate::deopt::DeoptLiveLocal {
            interp_slot: 16,
            jit_location: crate::deopt::JitLocation::Register(0),
        }],
        stack_depth: 1,
        stack_slots: vec![crate::deopt::DeoptLiveLocal {
            interp_slot: 0,
            jit_location: crate::deopt::JitLocation::Register(1),
        }],
    };
    let mut domains = vec![LocalDomain::RawF64; 17];
    domains[16] = LocalDomain::NumberF64;

    let maps =
        object_field_rmw_deopt_domain_maps(&parsed, &[], &[site.clone()], 17, Some(&domains));

    assert_eq!(
        maps,
        vec![ObjectFieldRmwDeoptDomainMap {
            resume_pc: 18,
            object_local_slots: Vec::new(),
            numeric_local_slots: vec![16],
            f64_bits_local_slots: vec![16],
            owned_string_local_slots: Vec::new(),
            materialized_local_slots: vec![16],
            object_stack_indices: Vec::new(),
            f64_bits_stack_indices: vec![0],
            owned_string_stack_indices: Vec::new(),
            ready_for_mixed_domain_frame_snapshot: true,
        }]
    );

    domains[16] = LocalDomain::SafeI64;
    assert!(
        object_field_rmw_deopt_domain_maps(&parsed, &[], &[site], 17, Some(&domains)).is_empty()
    );
}

#[test]
fn indexed_write_overflow_stack_recovery_plan_joins_source_and_packet_facts() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(2)),
        (3, ParsedOp::LoadLocal(16)),
        (6, ParsedOp::LoadLocal(2)),
        (9, ParsedOp::LoadLocal(16)),
        (12, ParsedOp::PushI32(1)),
        (17, ParsedOp::AddI64),
        (18, ParsedOp::GetIndexOnObject),
        (19, ParsedOp::SetIndexOnObject),
        (20, ParsedOp::Pop),
    ];
    let site = crate::deopt::DeoptSite {
        reason: crate::deopt::DeoptReason::IntegerOverflow { op_pc: 17 },
        resume_pc: 18,
        live_locals: vec![crate::deopt::DeoptLiveLocal {
            interp_slot: 16,
            jit_location: crate::deopt::JitLocation::Register(0),
        }],
        stack_depth: 1,
        stack_slots: vec![crate::deopt::DeoptLiveLocal {
            interp_slot: 0,
            jit_location: crate::deopt::JitLocation::Register(1),
        }],
    };
    let map = ObjectFieldRmwDeoptDomainMap {
        resume_pc: 18,
        object_local_slots: Vec::new(),
        numeric_local_slots: vec![16],
        f64_bits_local_slots: vec![16],
        owned_string_local_slots: Vec::new(),
        materialized_local_slots: vec![16],
        object_stack_indices: Vec::new(),
        f64_bits_stack_indices: vec![0],
        owned_string_stack_indices: Vec::new(),
        ready_for_mixed_domain_frame_snapshot: true,
    };

    assert_eq!(
        indexed_write_overflow_stack_recovery_plan(&parsed, &[site.clone()], &[map.clone()]),
        Some(IndexedWriteOverflowStackRecoveryPlan {
            resume_pc: 18,
            write_receiver_slot: 2,
            induction_slot: 16,
            value_receiver_slot: 2,
            recovered_index_stack_slot: 0,
            ready_for_execution: false,
            next_pipeline:
                "P-LEJIT-GENERIC-FRAMEARRAY-INDEXED-WRITE-STACK-DEOPT-RECONSTRUCTION-2026-10-20",
        })
    );

    let mut incomplete_map = map;
    incomplete_map.f64_bits_stack_indices.clear();
    assert!(
        indexed_write_overflow_stack_recovery_plan(&parsed, &[site], &[incomplete_map]).is_none()
    );
}

#[test]
fn indexed_post_write_deopt_site_candidate_fits_spectral_register_abi() {
    let evidence = IndexedPostWriteResumeEvidence {
        setindex_site_index: 49,
        setindex_pc: 138,
        pop_site_index: 50,
        resume_pc_after_pop: 140,
        live_after_pop_slots: vec![4, 5],
        value_slot: 5,
        stack_value_discarded: true,
    };

    assert_eq!(
        indexed_post_write_deopt_site_candidate(&evidence),
        IndexedPostWriteDeoptSiteCandidate {
            resume_pc: 140,
            live_local_slots: vec![4, 5],
            argument_register_slots: vec![4, 5],
            f64_bitcast_local_slots: vec![5],
            expression_stack_value_discarded: false,
            fixed_register_arg_capacity: crate::deopt::DEOPT_TRIP_FIXED_REGISTER_ARG_CAPACITY as u8,
            overflow_local_slots: vec![],
            requires_spill_payload: false,
            call_frame_register_capacity: crate::deopt::DEOPT_CALL_FRAME_REGISTER_CAPACITY as u8,
            memory_payload_local_slots: vec![],
            requires_memory_payload: false,
            deopt_live_local_table: vec![
                crate::deopt::DeoptLiveLocal {
                    interp_slot: 4,
                    jit_location: crate::deopt::JitLocation::Register(0),
                },
                crate::deopt::DeoptLiveLocal {
                    interp_slot: 5,
                    jit_location: crate::deopt::JitLocation::Register(1),
                }
            ],
            stack_depth: 0,
        }
    );
}

#[test]
fn byte_mask_expression_indexed_post_write_deopt_candidate_discards_stack_value() {
    let parsed = byte_mask_expression_indexed_rmw_parsed_fixture();
    let specs = [
        TypedArrayKindSpec {
            receiver_slot: 0,
            kind: 6,
        },
        TypedArrayKindSpec {
            receiver_slot: 1,
            kind: 6,
        },
    ];
    let evidence = byte_mask_expression_indexed_rmw_candidate(&parsed, &specs)
        .expect("byte-mask expression RMW evidence");
    let candidate =
        byte_mask_expression_indexed_post_write_deopt_site_candidate(&parsed, &evidence);

    assert_eq!(candidate.resume_pc, 61);
    assert_eq!(candidate.live_local_slots, vec![4, 5]);
    assert_eq!(candidate.argument_register_slots, vec![4, 5]);
    assert!(candidate.f64_bitcast_local_slots.is_empty());
    assert!(candidate.expression_stack_value_discarded);
    assert_eq!(candidate.stack_depth, 0);
    assert!(!candidate.requires_spill_payload);
    assert!(!candidate.requires_memory_payload);
    assert_eq!(
        indexed_post_write_deopt_site_from_candidate(&candidate).stack_slots,
        Vec::<crate::deopt::DeoptLiveLocal>::new()
    );
}

#[test]
fn indexed_post_write_deopt_site_materializes_resume_table_entry() {
    let evidence = IndexedPostWriteResumeEvidence {
        setindex_site_index: 49,
        setindex_pc: 138,
        pop_site_index: 50,
        resume_pc_after_pop: 140,
        live_after_pop_slots: vec![4, 5],
        value_slot: 5,
        stack_value_discarded: true,
    };
    let candidate = indexed_post_write_deopt_site_candidate(&evidence);
    let site = indexed_post_write_deopt_site_from_candidate(&candidate);

    assert_eq!(site.resume_pc, 140);
    assert_eq!(site.stack_depth, 0);
    assert!(site.stack_slots.is_empty());
    assert!(matches!(
        site.reason,
        crate::deopt::DeoptReason::RuntimeHelperBailout {
            helper_id: crate::deopt::RUNTIME_HELPER_BAILOUT_INDEXED_POST_WRITE
        }
    ));
    assert_eq!(
        site.live_locals,
        vec![
            crate::deopt::DeoptLiveLocal {
                interp_slot: 4,
                jit_location: crate::deopt::JitLocation::Register(0),
            },
            crate::deopt::DeoptLiveLocal {
                interp_slot: 5,
                jit_location: crate::deopt::JitLocation::Register(1),
            }
        ]
    );
}

#[test]
fn indexed_post_write_deopt_site_candidate_marks_overflow_payloads() {
    let evidence = IndexedPostWriteResumeEvidence {
        setindex_site_index: 9,
        setindex_pc: 30,
        pop_site_index: 10,
        resume_pc_after_pop: 33,
        live_after_pop_slots: vec![0, 1, 2, 3, 4, 5, 6, 7, 8],
        value_slot: 8,
        stack_value_discarded: true,
    };
    let candidate = indexed_post_write_deopt_site_candidate(&evidence);

    assert_eq!(candidate.resume_pc, 33);
    assert!(candidate.requires_spill_payload);
    assert_eq!(candidate.overflow_local_slots, vec![4, 5, 6, 7, 8]);
    assert!(candidate.requires_memory_payload);
    assert_eq!(candidate.memory_payload_local_slots, vec![8]);
    assert_eq!(
        candidate.deopt_live_local_table.last(),
        Some(&crate::deopt::DeoptLiveLocal {
            interp_slot: 8,
            jit_location: crate::deopt::JitLocation::StackSlot(0),
        })
    );
}

#[test]
fn indexed_post_write_resume_evidence_rejects_live_assignment_value() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(1)),
        (3, ParsedOp::LoadLocal(0)),
        (6, ParsedOp::GetPropOnObject(0)),
        (9, ParsedOp::Lt),
        (10, ParsedOp::JumpIfFalse(40)),
        (15, ParsedOp::LoadLocal(2)),
        (18, ParsedOp::LoadLocal(0)),
        (21, ParsedOp::LoadLocal(1)),
        (24, ParsedOp::GetIndexOnObject),
        (25, ParsedOp::Add),
        (26, ParsedOp::StoreLocal(2)),
        (29, ParsedOp::Jump(15)),
        (32, ParsedOp::LoadLocal(0)),
        (35, ParsedOp::LoadLocal(1)),
        (38, ParsedOp::LoadLocal(2)),
        (41, ParsedOp::SetIndexOnObject),
        (42, ParsedOp::LoadLocal(1)),
        (45, ParsedOp::PushI32(1)),
        (50, ParsedOp::Add),
    ];
    let candidate = nested_indexed_rmw_candidate(&parsed).expect("candidate");

    assert_eq!(
        indexed_post_write_resume_evidence(&parsed, &candidate),
        None
    );
}

#[test]
fn committed_write_continuation_suffix_candidate_translates_sites_to_full_body() {
    let row = 8;
    let e_idx = 12;
    let c_idx = 13;
    let parsed = vec![
        (0, ParsedOp::LoadLocal(1)),
        (3, ParsedOp::PushI32(1)),
        (6, ParsedOp::Add),
        (7, ParsedOp::StoreLocal(1)),
        (10, ParsedOp::LoadLocal(row)),
        (13, ParsedOp::PushI32(1)),
        (16, ParsedOp::SetPropOnObject(e_idx)),
        (19, ParsedOp::Pop),
        (20, ParsedOp::LoadLocal(row)),
        (23, ParsedOp::GetPropOnObject(e_idx)),
        (26, ParsedOp::LoadLocal(row)),
        (29, ParsedOp::GetPropOnObject(c_idx)),
        (32, ParsedOp::Add),
    ];

    let Some(contract) = committed_write_continuation_suffix_candidate(&parsed) else {
        panic!("expected suffix CWC candidate");
    };
    assert_eq!(contract.start, 4);
    assert_eq!(contract.suffix_entry_pc, 10);
    assert_eq!(contract.candidate.receiver_slot, row);
    assert_eq!(contract.candidate.prop_idx, e_idx);
    assert_eq!(contract.candidate.setprop_site_index, 6);
    assert_eq!(contract.live_ins, vec![row]);
    assert!(contract.storebacks.is_empty());
    assert_eq!(contract.deopt_live_slots, vec![row]);
    assert_eq!(contract.deopt_site_candidate.resume_pc, 0);
    assert_eq!(contract.deopt_site_candidate.live_local_slots, vec![row]);
    assert_eq!(
        contract.deopt_site_candidate.argument_register_slots,
        vec![row]
    );
    assert_eq!(
        contract.deopt_site_candidate.fixed_register_arg_capacity,
        crate::deopt::DEOPT_TRIP_FIXED_REGISTER_ARG_CAPACITY as u8
    );
    assert!(contract
        .deopt_site_candidate
        .overflow_local_slots
        .is_empty());
    assert!(!contract.deopt_site_candidate.requires_spill_payload);
    assert_eq!(contract.frame_base_deopt_plan, None);
    assert_eq!(contract.deopt_site_candidate.stack_depth, 0);
    assert_eq!(contract.candidate.post_write_getprop_site_indices, vec![9]);
    assert_eq!(
        contract.candidate.other_post_write_getprop_site_indices,
        vec![11]
    );
    assert_eq!(
        contract.candidate.other_post_write_prop_indices,
        vec![c_idx]
    );
}

#[test]
fn committed_write_continuation_suffix_candidate_prefers_narrow_contract() {
    let row = 8;
    let e_idx = 12;
    let parsed = vec![
        (0, ParsedOp::LoadLocal(1)),
        (3, ParsedOp::LoadLocal(2)),
        (6, ParsedOp::Add),
        (7, ParsedOp::Pop),
        (8, ParsedOp::LoadLocal(row)),
        (11, ParsedOp::PushI32(1)),
        (16, ParsedOp::SetPropOnObject(e_idx)),
        (19, ParsedOp::Pop),
        (20, ParsedOp::LoadLocal(1)),
        (23, ParsedOp::LoadLocal(row)),
        (26, ParsedOp::GetPropOnObject(e_idx)),
        (29, ParsedOp::Add),
    ];

    let Some(contract) = committed_write_continuation_suffix_candidate(&parsed) else {
        panic!("expected suffix CWC candidate");
    };
    assert_eq!(contract.start, 4);
    assert_eq!(contract.suffix_entry_pc, 8);
    assert_eq!(contract.live_ins, vec![1, row]);
    assert_eq!(contract.deopt_live_slots, vec![1, row]);
    assert_eq!(contract.deopt_site_candidate.resume_pc, 0);
    assert_eq!(contract.deopt_site_candidate.live_local_slots, vec![1, row]);
    assert!(contract
        .deopt_site_candidate
        .overflow_local_slots
        .is_empty());
    assert!(!contract.deopt_site_candidate.requires_spill_payload);
    assert_eq!(contract.frame_base_deopt_plan, None);
    assert_eq!(contract.candidate.setprop_site_index, 6);
}

#[test]
fn suffix_deopt_candidate_marks_payload_overflow() {
    let candidate = cwc_suffix_deopt_site_candidate(109, &[1, 2, 3, 4, 5, 8]);
    assert_eq!(candidate.resume_pc, 109);
    assert_eq!(candidate.live_local_slots, vec![1, 2, 3, 4, 5, 8]);
    assert_eq!(
        candidate.fixed_register_arg_capacity,
        crate::deopt::DEOPT_TRIP_FIXED_REGISTER_ARG_CAPACITY as u8
    );
    assert_eq!(candidate.argument_register_slots, vec![1, 2, 3, 4, 5, 8]);
    assert_eq!(candidate.overflow_local_slots, vec![5, 8]);
    assert!(candidate.requires_spill_payload);
    assert_eq!(
        candidate.call_frame_register_capacity,
        crate::deopt::DEOPT_CALL_FRAME_REGISTER_CAPACITY as u8
    );
    assert!(candidate.memory_payload_local_slots.is_empty());
    assert!(!candidate.requires_memory_payload);
    assert_eq!(candidate.stack_depth, 0);
}

#[test]
fn suffix_deopt_candidate_marks_memory_payload_overflow() {
    let candidate = cwc_suffix_deopt_site_candidate(109, &[1, 2, 3, 7, 8, 9, 10, 11, 12]);
    assert_eq!(candidate.resume_pc, 109);
    assert_eq!(
        candidate.fixed_register_arg_capacity,
        crate::deopt::DEOPT_TRIP_FIXED_REGISTER_ARG_CAPACITY as u8
    );
    assert_eq!(
        candidate.call_frame_register_capacity,
        crate::deopt::DEOPT_CALL_FRAME_REGISTER_CAPACITY as u8
    );
    assert_eq!(candidate.overflow_local_slots, vec![8, 9, 10, 11, 12]);
    assert!(candidate.requires_spill_payload);
    assert_eq!(candidate.memory_payload_local_slots, vec![12]);
    assert!(candidate.requires_memory_payload);
    assert_eq!(
        candidate.deopt_live_local_table,
        vec![
            crate::deopt::DeoptLiveLocal {
                interp_slot: 1,
                jit_location: crate::deopt::JitLocation::Register(0),
            },
            crate::deopt::DeoptLiveLocal {
                interp_slot: 2,
                jit_location: crate::deopt::JitLocation::Register(1),
            },
            crate::deopt::DeoptLiveLocal {
                interp_slot: 3,
                jit_location: crate::deopt::JitLocation::Register(2),
            },
            crate::deopt::DeoptLiveLocal {
                interp_slot: 7,
                jit_location: crate::deopt::JitLocation::Register(3),
            },
            crate::deopt::DeoptLiveLocal {
                interp_slot: 8,
                jit_location: crate::deopt::JitLocation::Register(4),
            },
            crate::deopt::DeoptLiveLocal {
                interp_slot: 9,
                jit_location: crate::deopt::JitLocation::Register(5),
            },
            crate::deopt::DeoptLiveLocal {
                interp_slot: 10,
                jit_location: crate::deopt::JitLocation::Register(6),
            },
            crate::deopt::DeoptLiveLocal {
                interp_slot: 11,
                jit_location: crate::deopt::JitLocation::Register(7),
            },
            crate::deopt::DeoptLiveLocal {
                interp_slot: 12,
                jit_location: crate::deopt::JitLocation::StackSlot(0),
            },
        ]
    );
}

#[test]
fn suffix_frame_base_deopt_plan_names_registers_and_payload() {
    let candidate = cwc_suffix_deopt_site_candidate(109, &[1, 2, 3, 7, 8, 9, 10, 11, 12]);
    let plan = cwc_suffix_frame_base_deopt_plan(&candidate)
        .expect("site 361 shape needs frame-base deopt plan");
    assert_eq!(plan.helper_name, "deopt_trip_with_frame_base");
    assert_eq!(plan.helper_arg_count, 10);
    assert_eq!(plan.register_local_slots, vec![1, 2, 3, 7, 8, 9, 10, 11]);
    assert_eq!(plan.memory_payload_local_slots, vec![12]);
    assert_eq!(plan.frame_base_arg_index, 9);
    assert_eq!(plan.frame_slot_size_bytes, 8);
}

#[test]
fn object_getprop_deopt_site_contract_resumes_before_push_this() {
    let parsed = vec![
        (0, ParsedOp::LoadArg(0)),
        (3, ParsedOp::InitLocal(0)),
        (7, ParsedOp::LoadArg(1)),
        (10, ParsedOp::InitLocal(1)),
        (37, ParsedOp::PushThis),
        (38, ParsedOp::GetPropOnObject(68)),
        (41, ParsedOp::Dup),
        (42, ParsedOp::CallObjectMethod0Void { prop_idx: 5 }),
        (45, ParsedOp::LoadLocal(1)),
        (48, ParsedOp::Pop),
    ];

    let contracts = object_getprop_deopt_site_contracts(&parsed, 2);

    assert_eq!(contracts.len(), 1);
    let contract = &contracts[0];
    assert_eq!(contract.push_this_site_index, 4);
    assert_eq!(contract.push_this_pc, 37);
    assert_eq!(contract.getprop_site_index, 5);
    assert_eq!(contract.getprop_pc, 38);
    assert_eq!(contract.prop_idx, 68);
    assert_eq!(contract.resume_pc, 37);
    assert_eq!(contract.live_local_slots, vec![1]);
    assert_eq!(
        contract.frame_base_deopt_plan.helper_name,
        "jit_getprop_object_on_object_with_deopt_site"
    );
    assert_eq!(contract.frame_base_deopt_plan.helper_arg_count, 4);
    assert!(contract
        .frame_base_deopt_plan
        .register_local_slots
        .is_empty());
    assert_eq!(
        contract.frame_base_deopt_plan.memory_payload_local_slots,
        vec![1]
    );
    assert_eq!(contract.frame_base_deopt_plan.frame_base_arg_index, 3);
    assert_eq!(contract.deopt_site.resume_pc, 37);
    assert_eq!(contract.deopt_site.stack_depth, 0);
    assert!(contract.deopt_site.stack_slots.is_empty());
    assert_eq!(
        contract.deopt_site.live_locals,
        vec![crate::deopt::DeoptLiveLocal {
            interp_slot: 1,
            jit_location: crate::deopt::JitLocation::StackSlot(0),
        }]
    );
    assert!(matches!(
        contract.deopt_site.reason,
        crate::deopt::DeoptReason::RuntimeHelperBailout { helper_id } if helper_id == 68
    ));
}

#[test]
fn object_getprop_stack_prefix_gap_keeps_operand_provenance_out_of_locals() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::LoadLocal(1)),
        (6, ParsedOp::PushI32(2)),
        (11, ParsedOp::BitAnd),
        (12, ParsedOp::LoadLocal(0)),
        (15, ParsedOp::LoadLocal(1)),
        (18, ParsedOp::GetIndexOnObject),
        (19, ParsedOp::LoadLocal(2)),
        (22, ParsedOp::GetPropOnObject(69)),
    ];

    let gaps = object_getprop_stack_prefix_abi_gaps(&parsed);

    assert_eq!(gaps.len(), 1);
    let gap = &gaps[0];
    assert_eq!(gap.receiver_site_index, 7);
    assert_eq!(gap.receiver_pc, 19);
    assert_eq!(gap.getprop_site_index, 8);
    assert_eq!(gap.getprop_pc, 22);
    assert_eq!(
        gap.prefix_lanes,
        vec![
            ObjectGetpropStackPrefixLane::Local(0),
            ObjectGetpropStackPrefixLane::IntegerRootedExpression {
                source_locals: vec![1],
            },
            ObjectGetpropStackPrefixLane::DynamicExpression {
                source_locals: vec![0, 1],
            },
        ]
    );
    assert_eq!(
        gap.first_missing,
        "object-getprop-stack-prefix-typed-payload-abi"
    );
    assert!(gap.executable_emission_withheld);
}

#[test]
fn object_getprop_stack_prefix_typed_payload_plan_requires_emitted_domains() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::LoadLocal(1)),
        (6, ParsedOp::PushI32(2)),
        (11, ParsedOp::BitAnd),
        (12, ParsedOp::LoadLocal(0)),
        (15, ParsedOp::LoadLocal(1)),
        (18, ParsedOp::GetIndexOnObject),
        (19, ParsedOp::LoadLocal(2)),
        (22, ParsedOp::GetPropOnObject(69)),
    ];
    let gap = object_getprop_stack_prefix_abi_gaps(&parsed).remove(0);

    let plan = object_getprop_stack_prefix_typed_payload_plan(
        &gap,
        &[
            LocalDomain::ObjectBits,
            LocalDomain::SafeI64,
            LocalDomain::NumberF64,
        ],
    )
    .expect("object/numeric generated stack domains must produce a payload plan");

    assert_eq!(plan.normalized_restart_pc, 19);
    assert_eq!(plan.frame_prefix_slots, 3);
    assert_eq!(plan.stack_slot_bytes, 8);
    assert_eq!(
        plan.lanes
            .iter()
            .map(|lane| (lane.stack_index, lane.representation))
            .collect::<Vec<_>>(),
        vec![
            (0, ObjectGetpropStackPrefixPayloadRepresentation::ObjectBits),
            (1, ObjectGetpropStackPrefixPayloadRepresentation::NumericI64),
            (
                2,
                ObjectGetpropStackPrefixPayloadRepresentation::NumberF64Bits
            ),
        ]
    );
    assert!(plan.executable_emission_withheld);
    assert!(object_getprop_stack_prefix_typed_payload_plan(
        &gap,
        &[
            LocalDomain::ObjectBits,
            LocalDomain::ObjectOrNullBits,
            LocalDomain::NumberF64,
        ],
    )
    .is_none());
}

#[test]
fn object_getprop_stack_prefix_typed_payload_plan_preserves_site201_f64_prefix() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(6)),
        (3, ParsedOp::LoadLocal(2)),
        (6, ParsedOp::PushI32(2)),
        (11, ParsedOp::BitAnd),
        (12, ParsedOp::LoadLocal(6)),
        (15, ParsedOp::LoadLocal(2)),
        (18, ParsedOp::GetIndexOnObject),
        (19, ParsedOp::LoadLocal(4)),
        (22, ParsedOp::GetPropOnObject(69)),
    ];
    let gap = object_getprop_stack_prefix_abi_gaps(&parsed).remove(0);

    let plan = object_getprop_stack_prefix_typed_payload_plan(
        &gap,
        &[
            LocalDomain::ObjectBits,
            LocalDomain::NumberF64,
            LocalDomain::NumberF64,
        ],
    )
    .expect("Site201's live object/f64/f64 prefix must remain representable");

    assert_eq!(plan.normalized_restart_pc, 19);
    assert_eq!(
        plan.lanes
            .iter()
            .map(|lane| lane.representation)
            .collect::<Vec<_>>(),
        vec![
            ObjectGetpropStackPrefixPayloadRepresentation::ObjectBits,
            ObjectGetpropStackPrefixPayloadRepresentation::NumberF64Bits,
            ObjectGetpropStackPrefixPayloadRepresentation::NumberF64Bits,
        ]
    );
}

#[test]
fn object_getprop_stack_prefix_layout_offsets_locals_after_stack() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(6)),
        (3, ParsedOp::LoadLocal(2)),
        (6, ParsedOp::PushI32(2)),
        (11, ParsedOp::BitAnd),
        (12, ParsedOp::LoadLocal(6)),
        (15, ParsedOp::LoadLocal(2)),
        (18, ParsedOp::GetIndexOnObject),
        (19, ParsedOp::LoadLocal(4)),
        (22, ParsedOp::GetPropOnObject(69)),
        (25, ParsedOp::GetIndexOnObject),
    ];
    let gaps = object_getprop_stack_prefix_abi_gaps(&parsed);
    let mut contracts = vec![ObjectGetpropDeoptSiteContract {
        push_this_site_index: 7,
        push_this_pc: 19,
        getprop_site_index: 8,
        getprop_pc: 22,
        prop_idx: 69,
        resume_pc: 19,
        live_local_slots: vec![3, 4],
        frame_base_deopt_plan: CwcSuffixFrameBaseDeoptPlan {
            helper_name: "jit_getprop_object_on_object_with_deopt_site",
            helper_arg_count: 4,
            register_local_slots: vec![],
            memory_payload_local_slots: vec![3, 4],
            expression_payload_slots: vec![],
            f64_bitcast_local_slots: vec![],
            frame_prefix_slots: 0,
            frame_base_arg_index: 3,
            frame_slot_size_bytes: 8,
        },
        deopt_site: crate::deopt::DeoptSite {
            reason: crate::deopt::DeoptReason::RuntimeHelperBailout { helper_id: 69 },
            resume_pc: 19,
            live_locals: vec![],
            stack_depth: 0,
            stack_slots: vec![],
        },
    }];
    apply_object_getprop_stack_prefix_layouts(&mut contracts, &gaps, 69, 19)
        .expect("exact property/resume selector must derive the stackful layout");

    let contract = &contracts[0];
    assert_eq!(contract.frame_base_deopt_plan.frame_prefix_slots, 3);
    assert_eq!(contract.deopt_site.resume_pc, 19);
    assert_eq!(contract.deopt_site.stack_depth, 3);
    assert_eq!(
        contract.deopt_site.stack_slots,
        vec![
            crate::deopt::DeoptLiveLocal {
                interp_slot: 0,
                jit_location: crate::deopt::JitLocation::StackSlot(0),
            },
            crate::deopt::DeoptLiveLocal {
                interp_slot: 1,
                jit_location: crate::deopt::JitLocation::StackSlot(8),
            },
            crate::deopt::DeoptLiveLocal {
                interp_slot: 2,
                jit_location: crate::deopt::JitLocation::StackSlot(16),
            },
        ]
    );
    assert!(contract
        .deopt_site
        .live_locals
        .iter()
        .all(|live| matches!(live.jit_location, crate::deopt::JitLocation::StackSlot(offset) if offset >= 24)));

    let mut maps = vec![ObjectFieldRmwDeoptDomainMap {
        resume_pc: 19,
        object_local_slots: vec![3, 4],
        numeric_local_slots: Vec::new(),
        f64_bits_local_slots: Vec::new(),
        owned_string_local_slots: Vec::new(),
        materialized_local_slots: vec![3, 4],
        object_stack_indices: Vec::new(),
        f64_bits_stack_indices: Vec::new(),
        owned_string_stack_indices: Vec::new(),
        ready_for_mixed_domain_frame_snapshot: true,
    }];
    apply_object_getprop_stack_prefix_domain_maps(
        &mut maps,
        &contracts,
        &[contract.deopt_site.clone()],
    )
    .expect("the selected stackful helper must publish its exact stack domains");
    assert_eq!(maps[0].object_stack_indices, vec![0]);
    assert_eq!(maps[0].f64_bits_stack_indices, vec![1, 2]);
}

#[test]
fn object_getprop_stack_prefix_structural_layout_selects_exact_mixed_packet() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(6)),
        (3, ParsedOp::LoadLocal(2)),
        (6, ParsedOp::PushI32(2)),
        (11, ParsedOp::BitAnd),
        (12, ParsedOp::LoadLocal(6)),
        (15, ParsedOp::LoadLocal(2)),
        (18, ParsedOp::GetIndexOnObject),
        (19, ParsedOp::LoadLocal(4)),
        (22, ParsedOp::GetPropOnObject(69)),
    ];
    let gaps = object_getprop_stack_prefix_abi_gaps(&parsed);
    let contracts = vec![ObjectGetpropDeoptSiteContract {
        push_this_site_index: 7,
        push_this_pc: 19,
        getprop_site_index: 8,
        getprop_pc: 22,
        prop_idx: 69,
        resume_pc: 19,
        live_local_slots: vec![3, 4],
        frame_base_deopt_plan: CwcSuffixFrameBaseDeoptPlan {
            helper_name: "jit_getprop_object_on_object_with_deopt_site",
            helper_arg_count: 4,
            register_local_slots: vec![],
            memory_payload_local_slots: vec![3, 4],
            expression_payload_slots: vec![],
            f64_bitcast_local_slots: vec![],
            frame_prefix_slots: 0,
            frame_base_arg_index: 3,
            frame_slot_size_bytes: 8,
        },
        deopt_site: crate::deopt::DeoptSite {
            reason: crate::deopt::DeoptReason::RuntimeHelperBailout { helper_id: 69 },
            resume_pc: 19,
            live_locals: vec![],
            stack_depth: 0,
            stack_slots: vec![],
        },
    }];
    let mut domains = vec![LocalDomain::Undefined; 7];
    domains[2] = LocalDomain::SafeI64;
    domains[3] = LocalDomain::SafeI64;
    domains[4] = LocalDomain::ObjectBits;
    domains[6] = LocalDomain::ObjectBits;

    assert_eq!(
        object_getprop_stack_prefix_structural_layout_selector(&contracts, &gaps, Some(&domains),)
            .expect("structural selector"),
        Some((69, 19))
    );
}

#[test]
fn object_getprop_stack_prefix_layout_refuses_unknown_selector() {
    let mut contracts = vec![];
    let error = apply_object_getprop_stack_prefix_layouts(&mut contracts, &[], 69, 153)
        .expect_err("an exact diagnostic selector must not silently do nothing");
    assert!(error.contains("matched no contract"));
}

#[test]
fn object_getprop_deopt_site_contract_accepts_object_receiver_chain() {
    let parsed = vec![
        (0, ParsedOp::LoadArg(0)),
        (3, ParsedOp::InitLocal(0)),
        (7, ParsedOp::LoadArg(1)),
        (10, ParsedOp::InitLocal(1)),
        (37, ParsedOp::PushThis),
        (38, ParsedOp::GetPropOnObject(68)),
        (41, ParsedOp::GetPropOnObject(69)),
        (44, ParsedOp::LoadLocal(1)),
        (47, ParsedOp::Pop),
        (48, ParsedOp::Return),
    ];

    let contracts = object_getprop_deopt_site_contracts(&parsed, 2);

    assert_eq!(contracts.len(), 1);
    let contract = &contracts[0];
    assert_eq!(contract.push_this_pc, 37);
    assert_eq!(contract.getprop_pc, 38);
    assert_eq!(contract.prop_idx, 68);
    assert_eq!(contract.resume_pc, 37);
    assert_eq!(contract.live_local_slots, vec![1]);
    assert!(matches!(
        contract.deopt_site.reason,
        crate::deopt::DeoptReason::RuntimeHelperBailout { helper_id } if helper_id == 68
    ));
}

#[test]
fn object_getprop_deopt_domain_map_preserves_mixed_live_local_representation() {
    let parsed = vec![
        (0, ParsedOp::LoadArg(0)),
        (3, ParsedOp::InitLocal(0)),
        (7, ParsedOp::LoadArg(1)),
        (10, ParsedOp::InitLocal(1)),
        (37, ParsedOp::PushThis),
        (38, ParsedOp::GetPropOnObject(68)),
        (41, ParsedOp::GetPropOnObject(69)),
        (44, ParsedOp::LoadLocal(1)),
        (47, ParsedOp::Pop),
        (48, ParsedOp::Return),
    ];
    let contract = object_getprop_deopt_site_contracts(&parsed, 2)
        .into_iter()
        .next()
        .expect("object GetProp contract");
    let maps = object_field_rmw_deopt_domain_maps(
        &parsed,
        &[],
        &[contract.deopt_site],
        2,
        Some(&[LocalDomain::ObjectBits, LocalDomain::SafeI64]),
    );

    let map = maps
        .iter()
        .find(|map| map.resume_pc == 37)
        .expect("object GetProp domain map");
    assert!(map.object_local_slots.is_empty());
    assert_eq!(map.numeric_local_slots, vec![1]);
    assert!(map.f64_bits_local_slots.is_empty());
    assert_eq!(map.materialized_local_slots, vec![1]);
}

#[test]
fn object_getprop_deopt_site_contract_accepts_ic_method_pair() {
    let parsed = vec![
        (0, ParsedOp::LoadArg(0)),
        (3, ParsedOp::InitLocal(0)),
        (7, ParsedOp::LoadArg(1)),
        (10, ParsedOp::InitLocal(1)),
        (33, ParsedOp::SetPropOnObject(67)),
        (36, ParsedOp::Pop),
        (37, ParsedOp::PushThis),
        (38, ParsedOp::GetPropOnObject(68)),
        (41, ParsedOp::Dup),
        (42, ParsedOp::IcMethodResolve(5)),
        (45, ParsedOp::LoadLocal(1)),
        (48, ParsedOp::IcMethodCall(5)),
        (50, ParsedOp::Pop),
        (51, ParsedOp::LoadLocal(1)),
        (54, ParsedOp::Return),
    ];

    let contracts = object_getprop_deopt_site_contracts(&parsed, 2);

    assert_eq!(contracts.len(), 1);
    let contract = &contracts[0];
    assert_eq!(contract.push_this_site_index, 6);
    assert_eq!(contract.push_this_pc, 37);
    assert_eq!(contract.getprop_site_index, 7);
    assert_eq!(contract.getprop_pc, 38);
    assert_eq!(contract.prop_idx, 68);
    assert_eq!(contract.resume_pc, 37);
    assert_eq!(contract.live_local_slots, vec![1]);
    assert!(matches!(
        contract.deopt_site.reason,
        crate::deopt::DeoptReason::RuntimeHelperBailout { helper_id } if helper_id == 68
    ));
}

#[test]
fn object_getprop_deopt_site_contract_accepts_terminal_function_call_method() {
    let parsed = vec![
        (0, ParsedOp::LoadArg(0)),
        (3, ParsedOp::InitLocal(0)),
        (41, ParsedOp::PushThis),
        (42, ParsedOp::GetPropOnObject(68)),
        (46, ParsedOp::FunctionCallMethod { receiver_slot: 2 }),
        (48, ParsedOp::Return),
    ];

    let contracts = object_getprop_deopt_site_contracts(&parsed, 3);

    assert_eq!(contracts.len(), 1);
    let contract = &contracts[0];
    assert_eq!(contract.push_this_site_index, 2);
    assert_eq!(contract.push_this_pc, 41);
    assert_eq!(contract.getprop_site_index, 3);
    assert_eq!(contract.getprop_pc, 42);
    assert_eq!(contract.prop_idx, 68);
    assert_eq!(contract.resume_pc, 41);
    assert!(matches!(
        contract.deopt_site.reason,
        crate::deopt::DeoptReason::RuntimeHelperBailout { helper_id } if helper_id == 68
    ));
}

#[test]
fn object_getprop_deopt_site_contract_accepts_receiver_dup_method_call() {
    let parsed = vec![
        (0, ParsedOp::LoadArg(0)),
        (3, ParsedOp::InitLocal(0)),
        (41, ParsedOp::LoadLocal(0)),
        (44, ParsedOp::Dup),
        (45, ParsedOp::GetPropOnObject(68)),
        (48, ParsedOp::CallObjectMethod0ObjRet { prop_idx: 68 }),
        (50, ParsedOp::Return),
    ];

    let contracts = object_getprop_deopt_site_contracts(&parsed, 1);

    assert_eq!(contracts.len(), 1);
    let contract = &contracts[0];
    assert_eq!(contract.push_this_site_index, 2);
    assert_eq!(contract.push_this_pc, 41);
    assert_eq!(contract.getprop_site_index, 4);
    assert_eq!(contract.getprop_pc, 45);
    assert_eq!(contract.prop_idx, 68);
    assert_eq!(contract.resume_pc, 41);
}

#[test]
fn object_getprop_deopt_site_contract_accepts_method_call_with_intervening_args() {
    let parsed = vec![
        (0, ParsedOp::LoadArg(0)),
        (3, ParsedOp::InitLocal(1)),
        (24, ParsedOp::LoadLocal(1)),
        (27, ParsedOp::Dup),
        (28, ParsedOp::GetPropOnObject(68)),
        (31, ParsedOp::LoadLocal(1)),
        (34, ParsedOp::GetPropOnObject(69)),
        (37, ParsedOp::PushStringConst { ptr: 0, len: 7 }),
        (40, ParsedOp::CallObjectMethod2MixedVoid { prop_idx: 68 }),
        (42, ParsedOp::Pop),
        (43, ParsedOp::ReturnUndef),
    ];

    assert!(
        getprop_result_flows_to_object_method_call(&parsed, 4),
        "method callee read should survive bounded intervening argument reads"
    );
    assert!(
        !getprop_result_flows_to_object_method_call(&parsed, 6),
        "argument property read must not inherit the method-callee contract"
    );

    let contracts = object_getprop_deopt_site_contracts(&parsed, 2);
    assert_eq!(contracts.len(), 1);
    let contract = &contracts[0];
    assert_eq!(contract.push_this_site_index, 2);
    assert_eq!(contract.push_this_pc, 24);
    assert_eq!(contract.getprop_site_index, 4);
    assert_eq!(contract.getprop_pc, 28);
    assert_eq!(contract.prop_idx, 68);
    assert_eq!(contract.resume_pc, 24);
}

#[test]
fn object_getprop_deopt_site_contract_accepts_equality_compare_consumer() {
    let parsed = vec![
        (0, ParsedOp::LoadArg(0)),
        (3, ParsedOp::InitLocal(0)),
        (31, ParsedOp::LoadLocal(0)),
        (34, ParsedOp::GetPropOnObject(67)),
        (49, ParsedOp::LoadLocal(1)),
        (52, ParsedOp::GetPropOnObject(68)),
        (55, ParsedOp::StrictEq),
        (69, ParsedOp::Return),
    ];

    let contracts = object_getprop_deopt_site_contracts(&parsed, 2);

    assert_eq!(contracts.len(), 2);
    let lhs = &contracts[0];
    assert_eq!(lhs.push_this_site_index, 2);
    assert_eq!(lhs.push_this_pc, 31);
    assert_eq!(lhs.getprop_site_index, 3);
    assert_eq!(lhs.getprop_pc, 34);
    assert_eq!(lhs.prop_idx, 67);
    assert_eq!(lhs.resume_pc, 31);
    let rhs = &contracts[1];
    assert_eq!(rhs.push_this_site_index, 4);
    assert_eq!(rhs.push_this_pc, 49);
    assert_eq!(rhs.getprop_site_index, 5);
    assert_eq!(rhs.getprop_pc, 52);
    assert_eq!(rhs.prop_idx, 68);
    assert_eq!(rhs.resume_pc, 49);
}

#[test]
fn object_getprop_deopt_site_contract_accepts_entry_this_constructor_field_store() {
    let parsed = vec![
        (0, ParsedOp::LoadArg(0)),
        (3, ParsedOp::InitLocal(0)),
        (7, ParsedOp::PushThis),
        (8, ParsedOp::LoadLocal(0)),
        (11, ParsedOp::GetPropOnObject(66)),
        (14, ParsedOp::SetPropOnObject(66)),
        (17, ParsedOp::Pop),
        (18, ParsedOp::ReturnUndef),
    ];

    assert!(getprop_result_flows_to_entry_this_constructor_field_store(
        &parsed, 4
    ));
    let contracts = object_getprop_deopt_site_contracts(&parsed, 1);

    assert_eq!(contracts.len(), 1);
    let contract = &contracts[0];
    assert_eq!(contract.push_this_site_index, 2);
    assert_eq!(contract.push_this_pc, 7);
    assert_eq!(contract.getprop_site_index, 4);
    assert_eq!(contract.getprop_pc, 11);
    assert_eq!(contract.prop_idx, 66);
    assert_eq!(contract.resume_pc, 7);
    assert_eq!(contract.deopt_site.resume_pc, 7);
    assert_eq!(contract.deopt_site.stack_depth, 0);
    assert!(contract.deopt_site.stack_slots.is_empty());
    assert!(matches!(
        contract.deopt_site.reason,
        crate::deopt::DeoptReason::RuntimeHelperBailout { helper_id } if helper_id == 66
    ));
}

#[test]
fn object_getprop_deopt_site_contract_rejects_generic_property_read() {
    let parsed = vec![
        (0, ParsedOp::PushThis),
        (1, ParsedOp::GetPropOnObject(68)),
        (4, ParsedOp::LoadLocal(0)),
        (7, ParsedOp::Add),
        (8, ParsedOp::Return),
    ];

    assert!(object_getprop_deopt_site_contracts(&parsed, 1).is_empty());
}

#[test]
fn object_getprop_payload_cell_consumer_publishes_generated_transport_witness() {
    let mut constants = ConstantsPool::new();
    let lhs_idx = constants.intern(Constant::String("lhs".to_string()));
    let rhs_idx = constants.intern(Constant::String("rhs".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, lhs_idx);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, rhs_idx);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::ReturnUndef);

    let mut proto = osr_proto_with_locals(bc, 1);
    proto.constants = constants;
    let parsed = with_entry_this_object_payload_policy(|| {
        parse_bytecode(&proto.bytecode, &proto.constants, &proto.locals)
    })
    .expect("payload-cell witness bytecode should parse");
    assert_eq!(
        parsed
            .iter()
            .filter(|(_, op)| matches!(op, ParsedOp::GetPropOnObject(_)))
            .count(),
        2,
        "expected nested reads to parse as object getprops, got {parsed:?}"
    );

    let old = std::env::var_os("CRUFT_LEJIT_GETPROP_OBJECT_PAYLOAD_CELL_CONSUMER");
    std::env::remove_var("CRUFT_LEJIT_GETPROP_OBJECT_PAYLOAD_CELL_CONSUMER");
    let fallback_only = compile_function_entry_this_object_payload_policy(&proto)
        .expect("nested object getprops should compile without payload-cell consumer");
    assert_eq!(fallback_only.getprop_object_payload_cell_emit_count, 0);
    assert_eq!(
        fallback_only.getprop_object_payload_cell_last_index_emit_count,
        0
    );

    std::env::set_var("CRUFT_LEJIT_GETPROP_OBJECT_PAYLOAD_CELL_CONSUMER", "1");
    let payload_cell = compile_function_entry_this_object_payload_policy(&proto)
        .expect("nested object getprops should compile with payload-cell fast arm");
    assert_eq!(payload_cell.getprop_object_payload_cell_emit_count, 1);
    assert_eq!(
        payload_cell.getprop_object_payload_cell_last_index_emit_count,
        1
    );
    assert_eq!(payload_cell.deopt_sites.len(), 1);
    assert!(matches!(
        payload_cell.deopt_sites[0].reason,
        crate::deopt::DeoptReason::RuntimeHelperBailout { helper_id } if helper_id == u32::from(lhs_idx)
    ));

    if let Some(old) = old {
        std::env::set_var("CRUFT_LEJIT_GETPROP_OBJECT_PAYLOAD_CELL_CONSUMER", old);
    } else {
        std::env::remove_var("CRUFT_LEJIT_GETPROP_OBJECT_PAYLOAD_CELL_CONSUMER");
    }
}

#[test]
fn call_direct0_value_store_dead_frame_base_deopt_detects_wide_liveset() {
    let parsed = vec![
        (
            100,
            ParsedOp::CallDirect0ValueStoreDead {
                callee_slot: 95,
                upvalue_slot: 14,
                resume_pc: 109,
            },
        ),
        (109, ParsedOp::LoadLocal(1)),
        (112, ParsedOp::LoadLocal(2)),
        (115, ParsedOp::LoadLocal(3)),
        (118, ParsedOp::LoadLocal(7)),
        (121, ParsedOp::LoadLocal(8)),
    ];

    assert!(call_direct0_value_store_dead_needs_frame_base_deopt(
        &parsed
    ));

    let value_store_keep = vec![
        (
            100,
            ParsedOp::ValueStoreKeep {
                upvalue_slot: 14,
                resume_pc: 109,
            },
        ),
        (109, ParsedOp::LoadLocal(1)),
        (112, ParsedOp::LoadLocal(2)),
        (115, ParsedOp::LoadLocal(3)),
        (118, ParsedOp::LoadLocal(7)),
        (121, ParsedOp::LoadLocal(8)),
    ];

    assert!(call_direct0_value_store_dead_needs_frame_base_deopt(
        &value_store_keep
    ));
}

#[test]
fn host_native_method2_void_frame_base_deopt_detects_wide_liveset() {
    let parsed = vec![
        (
            100,
            ParsedOp::HostNativeMethod2Void {
                receiver_slot: 1,
                prop_idx: 73,
                object_kind: crate::ic_table::HostNativeObjectKind::Buffer,
            },
        ),
        (109, ParsedOp::LoadLocal(1)),
        (112, ParsedOp::LoadLocal(2)),
        (115, ParsedOp::LoadLocal(3)),
        (118, ParsedOp::LoadLocal(7)),
        (121, ParsedOp::LoadLocal(8)),
    ];

    assert!(call_direct0_value_store_dead_needs_frame_base_deopt(
        &parsed
    ));
}

#[test]
fn call_direct0_value_store_dead_frame_base_deopt_plan_names_side_effect_payload() {
    let candidate = cwc_suffix_deopt_site_candidate(109, &[1, 2, 3, 7, 8, 9, 10, 11, 12]);
    let plan = call_direct0_value_store_dead_frame_base_deopt_plan(&candidate);
    assert_eq!(plan.helper_name, "deopt_trip_with_frame_base");
    assert_eq!(plan.helper_arg_count, 10);
    assert_eq!(plan.register_local_slots, vec![1, 2, 3, 7, 8, 9, 10, 11]);
    assert_eq!(plan.memory_payload_local_slots, vec![12]);
    assert_eq!(plan.frame_base_arg_index, 9);
    assert_eq!(plan.frame_slot_size_bytes, 8);

    let site = call_direct0_value_store_dead_deopt_site_from_candidate(100, &candidate);
    assert_eq!(site.resume_pc, 109);
    assert_eq!(site.stack_depth, 0);
    assert!(site.stack_slots.is_empty());
    assert!(matches!(
        site.reason,
        crate::deopt::DeoptReason::SideEffectCallError { call_pc: 100 }
    ));
    assert_eq!(
        site.live_locals.last(),
        Some(&crate::deopt::DeoptLiveLocal {
            interp_slot: 12,
            jit_location: crate::deopt::JitLocation::StackSlot(0),
        })
    );
}

#[test]
fn call_direct0_value_store_dead_frame_base_deopt_plan_pads_register_lanes() {
    let candidate = cwc_suffix_deopt_site_candidate(109, &[1, 2, 3, 7, 8]);
    let plan = call_direct0_value_store_dead_frame_base_deopt_plan(&candidate);
    assert_eq!(
        plan.register_local_slots,
        vec![1, 2, 3, 7, 8, u16::MAX, u16::MAX, u16::MAX]
    );
    assert!(plan.memory_payload_local_slots.is_empty());
}

#[test]
fn suffix_frame_base_candidate_materializes_deopt_site() {
    let candidate = cwc_suffix_deopt_site_candidate(109, &[1, 2, 3, 7, 8, 9, 10, 11, 12]);
    let site = cwc_suffix_deopt_site_from_candidate(&candidate);

    assert_eq!(site.resume_pc, 109);
    assert_eq!(site.stack_depth, 0);
    assert!(site.stack_slots.is_empty());
    assert!(matches!(
        site.reason,
        crate::deopt::DeoptReason::RuntimeHelperBailout {
            helper_id: crate::deopt::RUNTIME_HELPER_BAILOUT_CWC_SUFFIX_FRAME_STATE
        }
    ));
    assert_eq!(
        site.live_locals,
        vec![
            crate::deopt::DeoptLiveLocal {
                interp_slot: 1,
                jit_location: crate::deopt::JitLocation::Register(0),
            },
            crate::deopt::DeoptLiveLocal {
                interp_slot: 2,
                jit_location: crate::deopt::JitLocation::Register(1),
            },
            crate::deopt::DeoptLiveLocal {
                interp_slot: 3,
                jit_location: crate::deopt::JitLocation::Register(2),
            },
            crate::deopt::DeoptLiveLocal {
                interp_slot: 7,
                jit_location: crate::deopt::JitLocation::Register(3),
            },
            crate::deopt::DeoptLiveLocal {
                interp_slot: 8,
                jit_location: crate::deopt::JitLocation::Register(4),
            },
            crate::deopt::DeoptLiveLocal {
                interp_slot: 9,
                jit_location: crate::deopt::JitLocation::Register(5),
            },
            crate::deopt::DeoptLiveLocal {
                interp_slot: 10,
                jit_location: crate::deopt::JitLocation::Register(6),
            },
            crate::deopt::DeoptLiveLocal {
                interp_slot: 11,
                jit_location: crate::deopt::JitLocation::Register(7),
            },
            crate::deopt::DeoptLiveLocal {
                interp_slot: 12,
                jit_location: crate::deopt::JitLocation::StackSlot(0),
            },
        ]
    );
}

#[test]
fn suffix_local_contract_separates_live_ins_from_suffix_temps() {
    let row = 8;
    let parsed = vec![
        (0, ParsedOp::LoadLocal(1)),
        (3, ParsedOp::LoadLocal(row)),
        (6, ParsedOp::PushI32(1)),
        (11, ParsedOp::StoreLocal(9)),
        (14, ParsedOp::LoadLocal(9)),
        (17, ParsedOp::StoreLocal(1)),
        (20, ParsedOp::LoadLocal(7)),
        (23, ParsedOp::StoreLocal(7)),
    ];

    assert_eq!(first_read_local_slots(&parsed), vec![1, 7, row]);
    assert_eq!(store_local_slots(&parsed), vec![1, 7, 9]);
    assert_eq!(storebacks_read_after_store(&parsed), vec![9]);
    assert_eq!(dead_storeback_slots(&parsed), vec![1, 7]);
}

#[test]
fn status_deopt_resume_live_slots_include_forof_iterator_operand() {
    let parsed = vec![
        (100, ParsedOp::StoreLocal(6)),
        (103, ParsedOp::LoadLocal(6)),
        (106, ParsedOp::GetPropOnObject(0)),
        (109, ParsedOp::StoreLocal(7)),
        (
            112,
            ParsedOp::ForOfFastNext {
                iter_slot: 6,
                bind_slot: 8,
                done_target: 185,
                next_iter_target: 123,
            },
        ),
        (123, ParsedOp::LoadLocal(4)),
        (126, ParsedOp::StoreLocal(4)),
        (129, ParsedOp::LoadLocal(6)),
    ];

    assert_eq!(status_deopt_resume_live_slots(&parsed, 4), vec![4, 6]);
}

#[test]
fn status_deopt_resume_live_slots_include_destructuring_open_source_operand() {
    let parsed = vec![
        (
            86,
            ParsedOp::DestructuringIterOpenObj {
                source_slot: 6,
                iter_slot: 7,
            },
        ),
        (97, ParsedOp::LoadLocal(1)),
        (100, ParsedOp::LoadLocal(9)),
        (103, ParsedOp::StoreLocal(9)),
    ];

    assert_eq!(status_deopt_resume_live_slots(&parsed, 0), vec![1, 6, 9]);
}

#[test]
fn status_deopt_resume_live_slots_include_destructuring_close_iterator_operand() {
    let parsed = vec![
        (35, ParsedOp::GetPropOnObject(3)),
        (38, ParsedOp::StoreLocal(3)),
        (
            41,
            ParsedOp::ForOfFastNext {
                iter_slot: 2,
                bind_slot: 6,
                done_target: 473,
                next_iter_target: 81,
            },
        ),
        (263, ParsedOp::DestructuringIterClose { iter_slot: 7 }),
        (272, ParsedOp::TdzSeedLocal(11)),
        (276, ParsedOp::PushI32(0)),
        (281, ParsedOp::InitLocal(11)),
        (284, ParsedOp::PushI32(0)),
        (289, ParsedOp::InitLocal(12)),
        (292, ParsedOp::LoadLocal(12)),
        (295, ParsedOp::StoreLocal(12)),
        (298, ParsedOp::LoadLocal(1)),
        (301, ParsedOp::LoadLocal(4)),
        (304, ParsedOp::LoadLocal(5)),
    ];

    assert_eq!(
        status_deopt_resume_live_slots(&parsed, 3),
        vec![1, 2, 3, 4, 5, 7]
    );
}

#[test]
fn forof_collection_pair_destructuring_safepoint_contract_names_slots() {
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

    let contract = forof_collection_pair_destructuring_safepoint_contract(&parsed)
        .expect("outer collection pair should contract with destructuring-open scalar sites");

    assert_eq!(contract.outer_pc, 41);
    assert_eq!(contract.collection_iter_slot, 2);
    assert_eq!(contract.pair_bind_slot, 6);
    assert_eq!(contract.done_target, 473);
    assert_eq!(contract.suffix_entry_pc, 81);
    assert_eq!(contract.destructuring_open_pc, 86);
    assert_eq!(contract.destructuring_iter_slot, 7);
    assert_eq!(contract.key_fastnext_pc, 115);
    assert_eq!(contract.key_slot, 9);
    assert_eq!(contract.value_fastnext_pc, 192);
    assert_eq!(contract.value_slot, 10);
    assert_eq!(
        contract.first_missing,
        "tier-d-post-writeback-cursor-commit-resume-suffix-handoff"
    );
    assert_eq!(
        contract.next_receiver,
        "P-LEJIT-FOROF-FASTNEXT-COLLECTION-PAIR-DESTRUCTURING-SAFEPOINT-2026-10-02"
    );
}

#[test]
fn forof_collection_pair_destructuring_publication_contract_requires_key_string_value_number_slots()
{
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

    let contract = forof_collection_pair_destructuring_publication_contract(&parsed)
        .expect("pair destructuring safepoint should publish a payload contract");

    assert_eq!(contract.outer_pc, 41);
    assert_eq!(contract.collection_iter_slot, 2);
    assert_eq!(contract.pair_bind_slot, 6);
    assert_eq!(contract.key_slot, 9);
    assert_eq!(contract.value_slot, 10);
    assert_eq!(contract.owned_string_payload_slots, vec![9]);
    assert_eq!(contract.numeric_payload_slots, vec![10]);
    assert_eq!(contract.preserved_local_slots, vec![1, 2]);
    assert_eq!(contract.rejected_existing_numeric_slots, vec![9, 10]);
    assert_eq!(
        contract.first_missing,
        "tier-c-key-owned-string-value-number-payload-publication"
    );
    assert_eq!(
        contract.next_receiver,
        "P-LEJIT-FOROF-FASTNEXT-COLLECTION-PAIR-DESTRUCTURING-SAFEPOINT-2026-10-02"
    );
}

#[test]
fn forof_collection_pair_destructuring_publication_contract_carries_semantic_slots() {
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
        (172, ParsedOp::LoadLocal(9)),
        (175, ParsedOp::InitLocal(4)),
        (
            192,
            ParsedOp::ForOfFastNext {
                iter_slot: 7,
                bind_slot: 10,
                done_target: 239,
                next_iter_target: 249,
            },
        ),
        (249, ParsedOp::LoadLocal(10)),
        (252, ParsedOp::InitLocal(5)),
    ];

    let contract = forof_collection_pair_destructuring_publication_contract(&parsed)
        .expect("pair destructuring semantic handoff should publish domains");

    assert_eq!(contract.owned_string_payload_slots, vec![4, 9]);
    assert_eq!(contract.numeric_payload_slots, vec![5, 10]);
}

#[test]
fn forof_fastnext_scalar_owned_string_payload_bind_slots_names_key_handle_boundary() {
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

    assert_eq!(
        forof_fastnext_scalar_payload_bind_slots(&parsed),
        vec![9, 10]
    );
    assert_eq!(
        forof_fastnext_scalar_owned_string_payload_bind_slots(&parsed),
        vec![9]
    );
}

#[test]
fn forof_collection_pair_destructuring_consumer_contract_names_writeback_helpers_and_domains() {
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

    let contract = forof_collection_pair_destructuring_consumer_contract(&parsed)
        .expect("pair payload publication should name generated consumer requirements");

    assert_eq!(contract.outer_pc, 41);
    assert_eq!(contract.collection_iter_slot, 2);
    assert_eq!(contract.pair_bind_slot, 6);
    assert_eq!(contract.key_slot, 9);
    assert_eq!(contract.value_slot, 10);
    assert_eq!(
        contract.required_status_helper,
        "jit_forof_fastnext_pair_payload_status"
    );
    assert_eq!(
        contract.required_key_helper,
        "jit_forof_fastnext_pair_key_handle"
    );
    assert_eq!(
        contract.required_value_helper,
        "jit_forof_fastnext_pair_value"
    );
    assert_eq!(contract.key_local_domain, "OwnedStringResult");
    assert_eq!(contract.value_local_domain, "NumberF64");
    assert!(!contract.commit_allowed);
    assert!(!contract.suffix_skip_allowed);
    assert_eq!(
        contract.first_missing,
        "tier-d-post-writeback-cursor-commit-resume-suffix-handoff"
    );
}

#[test]
fn forof_collection_pair_postwriteback_handoff_contract_names_suffix_proof_boundary() {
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

    let contract = forof_collection_pair_postwriteback_handoff_contract(&parsed)
        .expect("post-writeback handoff should classify the destructuring suffix");

    assert_eq!(contract.outer_pc, 41);
    assert_eq!(contract.suffix_entry_pc, 81);
    assert_eq!(contract.done_target, 473);
    assert!(contract.suffix_contains_destructuring_open);
    assert!(contract.suffix_contains_key_fastnext);
    assert!(contract.suffix_contains_value_fastnext);
    assert!(!contract.commit_allowed);
    assert!(!contract.suffix_skip_allowed);
    assert_eq!(
        contract.first_missing,
        "tier-d-generated-suffix-continuation-or-skip-proof"
    );
}

#[test]
fn forof_collection_pair_generated_suffix_continuation_candidate_names_postsuffix_target() {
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

    let candidate = forof_collection_pair_generated_suffix_continuation_candidate(&parsed)
        .expect("post-writeback suffix continuation candidate should classify");

    assert_eq!(candidate.outer_pc, 41);
    assert_eq!(candidate.key_slot, 9);
    assert_eq!(candidate.value_slot, 10);
    assert_eq!(candidate.key_semantic_slot, 9);
    assert_eq!(candidate.value_semantic_slot, 10);
    assert_eq!(candidate.key_done_target, 162);
    assert_eq!(candidate.key_continuation_pc, 172);
    assert_eq!(candidate.value_done_target, 239);
    assert_eq!(candidate.post_suffix_continuation_pc, 249);
    assert!(candidate.post_suffix_inside_outer_loop);
    assert!(candidate.key_value_locals_ready);
    assert!(candidate.cursor_commit_required);
    assert!(!candidate.commit_allowed);
    assert!(!candidate.suffix_skip_allowed);
    assert_eq!(
        candidate.first_missing,
        "tier-d-cursor-commit-before-generated-postsuffix-branch"
    );
}

#[test]
fn forof_collection_pair_generated_suffix_continuation_names_semantic_slots() {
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
        (172, ParsedOp::LoadLocal(9)),
        (175, ParsedOp::InitLocal(4)),
        (
            192,
            ParsedOp::ForOfFastNext {
                iter_slot: 7,
                bind_slot: 10,
                done_target: 239,
                next_iter_target: 249,
            },
        ),
        (249, ParsedOp::LoadLocal(10)),
        (252, ParsedOp::InitLocal(5)),
    ];

    let candidate = forof_collection_pair_generated_suffix_continuation_candidate(&parsed)
        .expect("post-writeback suffix continuation candidate should classify");

    assert_eq!(candidate.key_slot, 9);
    assert_eq!(candidate.value_slot, 10);
    assert_eq!(candidate.key_semantic_slot, 4);
    assert_eq!(candidate.value_semantic_slot, 5);
}

#[test]
fn final_suffix_payloads_seed_forof_pair_owned_string_edge_payloads() {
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
        (81, ParsedOp::Nop),
        (
            86,
            ParsedOp::DestructuringIterOpenObj {
                source_slot: 6,
                iter_slot: 7,
            },
        ),
        (97, ParsedOp::PushBooleanLiteral(false)),
        (98, ParsedOp::StoreLocal(8)),
        (101, ParsedOp::LoadLocal(8)),
        (104, ParsedOp::JumpIfFalse(115)),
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

    let payloads =
        direct_object_field_rmw_expression_iterator_final_suffix_local_payloads(&parsed, &[]);

    assert_eq!(payloads.get(&172), Some(&vec![9]));
    assert_eq!(payloads.get(&249), Some(&vec![7, 9, 10]));
}

#[test]
fn final_suffix_payloads_use_forof_pair_semantic_slots_after_handoff() {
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
        (81, ParsedOp::Nop),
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
        (172, ParsedOp::LoadLocal(9)),
        (175, ParsedOp::InitLocal(4)),
        (
            192,
            ParsedOp::ForOfFastNext {
                iter_slot: 7,
                bind_slot: 10,
                done_target: 239,
                next_iter_target: 249,
            },
        ),
        (249, ParsedOp::LoadLocal(10)),
        (252, ParsedOp::InitLocal(5)),
    ];

    let payloads =
        direct_object_field_rmw_expression_iterator_final_suffix_local_payloads(&parsed, &[]);

    assert_eq!(
        payloads.get(&172),
        Some(&vec![9]),
        "key carrier is still required before the key semantic handoff"
    );
    assert_eq!(
        payloads.get(&249),
        Some(&vec![4, 5, 7]),
        "post-suffix resume must carry the semantic key/value locals and destructuring iterator"
    );
}

#[test]
fn forof_collection_pair_precommit_publication_contract_names_helper_order() {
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

    let contract = forof_collection_pair_precommit_publication_contract(&parsed)
        .expect("precommit publication contract should classify");

    assert_eq!(contract.outer_pc, 41);
    assert_eq!(contract.post_suffix_continuation_pc, 249);
    assert_eq!(
        contract.required_publication_helper,
        "jit_forof_fastnext_collection_pair_destructure"
    );
    assert_eq!(
        contract.required_commit_helper,
        "jit_forof_fastnext_collection_commit"
    );
    assert!(contract.publication_before_commit_required);
    assert!(contract.branch_after_commit_required);
    assert!(contract.existing_object_helper_commits_before_publication);
    assert!(contract.reordered_helper_path_required);
    assert!(!contract.commit_allowed);
    assert!(!contract.suffix_skip_allowed);
    assert_eq!(
        contract.first_missing,
        "tier-d-reordered-publication-commit-helper-path"
    );
}

#[test]
fn forof_collection_pair_postpublication_commit_witness_names_status_requirements() {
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

    let witness = forof_collection_pair_postpublication_commit_witness(&parsed)
        .expect("post-publication commit witness should classify");

    assert_eq!(witness.outer_pc, 41);
    assert_eq!(witness.post_suffix_continuation_pc, 249);
    assert_eq!(witness.required_object_status, 1);
    assert_eq!(witness.required_payload_status, 1);
    assert!(witness.publication_before_commit_observed);
    assert!(witness.cursor_commit_observed_by_object_status);
    assert!(witness.locals_writeback_required);
    assert!(!witness.branch_allowed);
    assert_eq!(
        witness.first_missing,
        "tier-d-postpublication-commit-status-then-branch"
    );
}

#[test]
fn forof_collection_pair_postpublication_branch_contract_names_guarded_target() {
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

    let contract = forof_collection_pair_postpublication_branch_contract(&parsed)
        .expect("post-publication branch contract should classify");

    assert_eq!(contract.outer_pc, 41);
    assert_eq!(contract.collection_iter_slot, 2);
    assert_eq!(contract.pair_bind_slot, 6);
    assert_eq!(contract.key_slot, 9);
    assert_eq!(contract.value_slot, 10);
    assert_eq!(contract.post_suffix_continuation_pc, 249);
    assert_eq!(contract.required_object_status, 1);
    assert_eq!(contract.required_payload_status, 1);
    assert!(contract.locals_writeback_required);
    assert!(contract.branch_after_writeback_required);
    assert!(contract.branch_allowed);
    assert!(contract.suffix_skip_allowed);
    assert_eq!(
        contract.first_missing,
        "tier-d-postsuffix-branch-parity-witness"
    );
}

#[test]
fn forof_collection_pair_postpublication_close_skip_contract_names_inner_close() {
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
        (249, ParsedOp::LoadLocal(10)),
        (252, ParsedOp::InitLocal(5)),
        (255, ParsedOp::LoadLocal(8)),
        (258, ParsedOp::JumpIfTrue(272)),
        (263, ParsedOp::DestructuringIterClose { iter_slot: 7 }),
        (272, ParsedOp::TdzSeedLocal(11)),
        (452, ParsedOp::DestructuringIterClose { iter_slot: 2 }),
    ];

    let contract = forof_collection_pair_postpublication_close_skip_contract(&parsed)
        .expect("post-publication close skip contract should classify");

    assert_eq!(contract.outer_pc, 41);
    assert_eq!(contract.collection_iter_slot, 2);
    assert_eq!(contract.pair_bind_slot, 6);
    assert_eq!(contract.destructuring_iter_slot, 7);
    assert_eq!(contract.close_pc, 263);
    assert_eq!(contract.continuation_after_close_pc, 272);
    assert_eq!(contract.post_suffix_continuation_pc, 249);
    assert_eq!(
        contract.next_receiver,
        "P-LEJIT-KNUCLEOTIDE-CHECKSUM-FIRST-PAIR-TO-INNER-CHARCODE-CONTINUATION-2026-10-04"
    );
}

#[test]
fn forof_collection_pair_publish_commit_generated_lowering_contract_names_missing_cells() {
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

    let contract = forof_collection_pair_publish_commit_generated_lowering_contract(&parsed)
        .expect("publish/commit generated lowering contract should classify");

    assert_eq!(contract.outer_pc, 41);
    assert_eq!(contract.collection_iter_slot, 2);
    assert_eq!(contract.pair_bind_slot, 6);
    assert_eq!(contract.key_slot, 9);
    assert_eq!(contract.value_slot, 10);
    assert_eq!(contract.post_suffix_continuation_pc, 249);
    assert_eq!(contract.required_iterator_target_cell, "__coll_target");
    assert_eq!(contract.required_iterator_storage_cell, "__coll_storage");
    assert_eq!(contract.required_iterator_index_cell, "__coll_index");
    assert_eq!(contract.required_iterator_kind_cell, "__coll_kind");
    assert_eq!(
        contract.required_owned_string_result_scope,
        "current-osr-owned-string-results"
    );
    assert_eq!(
        contract.required_pair_payload_cells,
        [
            "FOROF_FASTNEXT_MAP_STORAGE_PAYLOAD_SOURCE_STATUS",
            "FOROF_FASTNEXT_MAP_STORAGE_PAYLOAD_SOURCE_KEY_HANDLE",
            "FOROF_FASTNEXT_MAP_STORAGE_PAYLOAD_SOURCE_VALUE_BITS",
        ]
    );
    assert_eq!(
        contract.required_generated_payload_source,
        "map-storage-entry-keyed-payload-source-cell"
    );
    assert_eq!(
        contract.required_stable_producer_carrier,
        "target/storage/index/key-handle/value/status-carrier-through-clean-row-helper-return"
    );
    assert_eq!(
        contract.required_generated_producer_body_carrier,
        "target/storage/index/key-handle/value/cursor-ptr-clean-row-direct-carrier-body"
    );
    assert_eq!(
        contract.required_generated_cursor_commit,
        "canonical-map-entry-parts-index-successor-commit"
    );
    assert_eq!(
        contract.drains_helper,
        "jit_forof_fastnext_collection_map_storage_entry_publish"
    );
    assert!(!contract.generated_lowering_allowed);
    assert_eq!(
        contract.first_missing,
        "generated-side-clean-row-admission-positive-but-clean-row-producer-body-still-runtime-owned"
    );
    assert_eq!(
        contract.next_receiver,
        "P-LEJIT-KNUCLEOTIDE-CHECKSUM-MAP-STORAGE-CLEAN-ROW-GENERATED-PRODUCER-BODY-LOWERING-2026-10-04"
    );
}

#[test]
fn forof_collection_pair_destructuring_safepoint_contract_requires_pair_source() {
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
                source_slot: 8,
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

    assert!(forof_collection_pair_destructuring_safepoint_contract(&parsed).is_none());
}

#[test]
fn forof_fastnext_status_deopt_resume_mode_requires_iterator_publication() {
    let parsed = vec![(
        112,
        ParsedOp::ForOfFastNext {
            iter_slot: 6,
            bind_slot: 8,
            done_target: 185,
            next_iter_target: 123,
        },
    )];
    let mut site = crate::deopt::DeoptSite {
        reason: crate::deopt::DeoptReason::SideEffectCallError { call_pc: 112 },
        resume_pc: 112,
        live_locals: vec![
            crate::deopt::DeoptLiveLocal {
                interp_slot: 4,
                jit_location: crate::deopt::JitLocation::Register(0),
            },
            crate::deopt::DeoptLiveLocal {
                interp_slot: 6,
                jit_location: crate::deopt::JitLocation::Register(1),
            },
        ],
        stack_depth: 0,
        stack_slots: Vec::new(),
    };
    let map = ObjectFieldRmwDeoptDomainMap {
        resume_pc: 112,
        object_local_slots: vec![6],
        numeric_local_slots: vec![4],
        f64_bits_local_slots: vec![4],
        owned_string_local_slots: Vec::new(),
        materialized_local_slots: vec![4, 6],
        object_stack_indices: Vec::new(),
        f64_bits_stack_indices: Vec::new(),
        owned_string_stack_indices: Vec::new(),
        ready_for_mixed_domain_frame_snapshot: true,
    };

    assert!(forof_fastnext_status_deopt_resume_mode_ready(
        &parsed,
        &[site.clone()],
        &[map.clone()]
    ));

    site.live_locals.retain(|local| local.interp_slot != 6);
    assert!(!forof_fastnext_status_deopt_resume_mode_ready(
        &parsed,
        &[site],
        &[map]
    ));
}

#[test]
fn suffix_candidate_scoring_ignores_dead_storebacks() {
    let row = 8;
    let e_idx = 12;
    let parsed = vec![
        (0, ParsedOp::LoadLocal(row)),
        (3, ParsedOp::PushI32(1)),
        (8, ParsedOp::SetPropOnObject(e_idx)),
        (11, ParsedOp::Pop),
        (12, ParsedOp::StoreLocal(9)),
        (15, ParsedOp::StoreLocal(10)),
        (18, ParsedOp::StoreLocal(11)),
        (21, ParsedOp::LoadLocal(row)),
        (24, ParsedOp::GetPropOnObject(e_idx)),
        (27, ParsedOp::StoreLocal(12)),
        (30, ParsedOp::LoadLocal(12)),
        (33, ParsedOp::StoreLocal(13)),
        (36, ParsedOp::LoadLocal(row)),
        (39, ParsedOp::PushI32(2)),
        (44, ParsedOp::SetPropOnObject(e_idx)),
        (47, ParsedOp::Pop),
        (48, ParsedOp::LoadLocal(row)),
        (51, ParsedOp::GetPropOnObject(e_idx)),
    ];

    let Some(contract) = committed_write_continuation_suffix_candidate(&parsed) else {
        panic!("expected suffix CWC candidate");
    };
    assert_eq!(contract.start, 12);
    assert_eq!(contract.suffix_entry_pc, 36);
    assert_eq!(contract.live_ins, vec![row]);
    assert!(contract.storebacks.is_empty());
    assert!(contract.read_after_storebacks.is_empty());
    assert!(contract.dead_storebacks.is_empty());
    assert_eq!(contract.deopt_live_slots, vec![row]);
    assert_eq!(contract.deopt_site_candidate.resume_pc, 0);
    assert_eq!(contract.deopt_site_candidate.live_local_slots, vec![row]);
    assert!(contract
        .deopt_site_candidate
        .overflow_local_slots
        .is_empty());
    assert!(!contract.deopt_site_candidate.requires_spill_payload);
    assert_eq!(storebacks_read_after_store(&parsed[0..12]), vec![12]);
    assert_eq!(dead_storeback_slots(&parsed[0..12]), vec![9, 10, 11, 13]);
}

#[test]
fn cwc_value_domain_fold_removes_string_length_and_boolean_other_reads() {
    let row = 8;
    let mut constants = ConstantsPool::new();
    let e_idx = constants.intern(Constant::String("e".to_string()));
    let c_idx = constants.intern(Constant::String("c".to_string()));
    let d_idx = constants.intern(Constant::String("d".to_string()));
    let length_ic = crate::ic_table::lookup_by_key("length").expect("length IC entry");
    let mut parsed = vec![
        (0, ParsedOp::LoadLocal(row)),
        (3, ParsedOp::PushI32(1)),
        (6, ParsedOp::SetPropOnObject(e_idx)),
        (9, ParsedOp::Pop),
        (10, ParsedOp::LoadLocal(row)),
        (13, ParsedOp::GetPropOnObject(e_idx)),
        (16, ParsedOp::LoadLocal(row)),
        (19, ParsedOp::GetPropOnObject(c_idx)),
        (22, ParsedOp::IcPropertyGet(length_ic)),
        (25, ParsedOp::LoadLocal(row)),
        (28, ParsedOp::GetPropOnObject(d_idx)),
        (31, ParsedOp::Add),
    ];
    let candidate = CommittedWriteContinuationCandidate {
        receiver_slot: row,
        prop_idx: e_idx,
        setprop_site_index: 2,
        post_write_getprop_site_indices: vec![5],
        other_post_write_getprop_site_indices: vec![7, 9],
        other_post_write_prop_indices: vec![c_idx, d_idx],
        string_length_prop_indices: vec![],
        boolean_prop_indices: vec![],
    };
    let folded = fold_cwc_value_domain_reads(&mut parsed, &constants, &candidate);

    assert_eq!(folded.string_length_prop_indices, vec![c_idx]);
    assert_eq!(folded.boolean_prop_indices, vec![d_idx]);
    assert!(matches!(parsed[6].1, ParsedOp::LoadLocal(slot) if slot == row));
    assert!(matches!(parsed[7].1, ParsedOp::CwcStringPropLength(idx) if idx == c_idx));
    assert!(matches!(parsed[8].1, ParsedOp::LoadLocal(slot) if slot == row));
    assert!(matches!(parsed[9].1, ParsedOp::CwcBooleanPropAsNumber(idx) if idx == d_idx));
}

#[test]
fn committed_write_continuation_rejects_without_same_prop_post_write_read() {
    let row = 8;
    let e_idx = 12;
    let c_idx = 13;
    let parsed = vec![
        (0, ParsedOp::LoadLocal(row)),
        (3, ParsedOp::PushI32(1)),
        (6, ParsedOp::SetPropOnObject(e_idx)),
        (9, ParsedOp::Pop),
        (10, ParsedOp::LoadLocal(row)),
        (13, ParsedOp::GetPropOnObject(c_idx)),
        (16, ParsedOp::Pop),
    ];

    assert_eq!(committed_write_continuation_candidate(&parsed), None);
}

#[test]
fn typed_array_multi_receiver_continuation_storeback_contract_compiles_metadata() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::Jump);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::ReturnUndef);
    let proto = osr_proto_with_locals(bc, 11);
    let specs = [
        TypedArrayKindSpec {
            receiver_slot: 0,
            kind: 1,
        },
        TypedArrayKindSpec {
            receiver_slot: 1,
            kind: 2,
        },
        TypedArrayKindSpec {
            receiver_slot: 2,
            kind: 4,
        },
    ];
    let contract = OsrScalarStorebackContract {
        payload_slots: vec![0, 1, 2, 4, 5, 6],
        i64_payload_slots: Vec::new(),
        object_payload_slots: vec![0, 1, 2],
        string_payload_slots: Vec::new(),
        storeback_slots: Some(vec![4, 5, 6]),
        storeback_suffix_literals: Vec::new(),
    };

    let compiled = compile_function_osr_typed_array_scalar_storeback(&proto, &specs, &contract)
        .expect("multi-receiver continuation contract should compile metadata-only");

    assert_eq!(compiled.osr_storeback_slots, vec![4, 5, 6]);
    assert_eq!(compiled.func.osr_scalar_arity(), Some(6));
    assert_eq!(compiled.func.osr_scalar_i64_arity(), None);
    assert!(compiled.deopt_sites.is_empty());
}

#[test]
fn typed_array_nested_reduction_storeback_shape_selects_42_op_mouth() {
    let parsed = typed_array_nested_reduction_storeback_parsed_fixture();
    let specs = [TypedArrayKindSpec {
        receiver_slot: 0,
        kind: 4,
    }];

    assert_eq!(
        typed_array_nested_reduction_storeback_shape(&parsed, &[0, 4, 5, 6], &[4, 5, 6], &specs),
        Some(TypedArrayNestedReductionStorebackShape {
            receiver_slot: 0,
            bound_slot: 1,
            accumulator_slot: 4,
            outer_induction_slot: 5,
            inner_induction_slot: 6,
            inner_tmp_pre_inc_slot: 7,
            inner_tmp_post_inc_slot: 8,
            outer_tmp_pre_inc_slot: 9,
            outer_tmp_post_inc_slot: 10,
            accumulator_only_storeback: false,
        })
    );
    assert_eq!(
        typed_array_nested_reduction_storeback_shape(&parsed, &[0, 4, 5, 6], &[4], &specs),
        Some(TypedArrayNestedReductionStorebackShape {
            receiver_slot: 0,
            bound_slot: 1,
            accumulator_slot: 4,
            outer_induction_slot: 5,
            inner_induction_slot: 6,
            inner_tmp_pre_inc_slot: 7,
            inner_tmp_post_inc_slot: 8,
            outer_tmp_pre_inc_slot: 9,
            outer_tmp_post_inc_slot: 10,
            accumulator_only_storeback: true,
        })
    );
    assert_eq!(
        typed_array_nested_reduction_storeback_shape(&parsed, &[0, 4], &[4], &specs),
        None
    );
    assert_eq!(
        typed_array_nested_reduction_storeback_shape(&parsed, &[0, 4, 5, 6], &[4, 6], &specs),
        None
    );
}

#[test]
fn typed_array_nested_reduction_storeback_shape_requires_receiver_fact() {
    let parsed = typed_array_nested_reduction_storeback_parsed_fixture();

    assert_eq!(
        typed_array_nested_reduction_storeback_shape(
            &parsed,
            &[0, 4, 5, 6],
            &[4, 5, 6],
            &[TypedArrayKindSpec {
                receiver_slot: 2,
                kind: 4,
            }]
        ),
        None
    );
}

#[test]
fn typed_array_write_only_setindex_osr_ready_is_narrow_uint16_accumulator_policy() {
    let parsed = typed_array_nested_reduction_storeback_parsed_fixture();
    let uint16_specs = [TypedArrayKindSpec {
        receiver_slot: 0,
        kind: 4,
    }];
    let int32_specs = [TypedArrayKindSpec {
        receiver_slot: 0,
        kind: 3,
    }];

    assert!(typed_array_write_only_setindex_osr_ready(
        &parsed,
        &[0, 4, 5, 6],
        &[4],
        &uint16_specs
    ));
    assert!(!typed_array_write_only_setindex_osr_ready(
        &parsed,
        &[0, 4, 5, 6],
        &[4, 5, 6],
        &uint16_specs
    ));
    assert!(!typed_array_write_only_setindex_osr_ready(
        &parsed,
        &[0, 4, 5, 6],
        &[4],
        &int32_specs
    ));
}

#[test]
fn typed_array_void_completion_setindex_policy_requires_uint8_receiver_and_empty_storeback() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::LoadLocal(1)),
        (6, ParsedOp::LoadLocal(1)),
        (9, ParsedOp::PushI32(256)),
        (14, ParsedOp::Mod),
        (15, ParsedOp::SetIndexOnObject),
        (16, ParsedOp::Pop),
    ];
    let uint8 = [TypedArrayKindSpec {
        receiver_slot: 0,
        kind: 6,
    }];
    assert!(typed_array_void_completion_setindex_osr_ready(
        &parsed,
        &[0, 1],
        &[],
        &uint8,
    ));
    assert!(!typed_array_void_completion_setindex_osr_ready(
        &parsed,
        &[0, 1],
        &[1],
        &uint8,
    ));
    assert!(!typed_array_void_completion_setindex_osr_ready(
        &parsed,
        &[0, 1],
        &[],
        &[TypedArrayKindSpec {
            receiver_slot: 0,
            kind: 3,
        }],
    ));
}

fn typed_array_byte_xor_setindex_parsed_fixture() -> Vec<(usize, ParsedOp)> {
    vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::LoadLocal(2)),
        (6, ParsedOp::LoadLocal(0)),
        (9, ParsedOp::LoadLocal(2)),
        (12, ParsedOp::GetIndexOnObject),
        (13, ParsedOp::LoadLocal(1)),
        (16, ParsedOp::LoadLocal(2)),
        (19, ParsedOp::PushI32(3)),
        (24, ParsedOp::BitAnd),
        (25, ParsedOp::GetIndexOnObject),
        (26, ParsedOp::BitXor),
        (27, ParsedOp::SetIndexOnObject),
        (28, ParsedOp::Pop),
        (29, ParsedOp::ReturnUndef),
    ]
}

#[test]
fn typed_array_byte_xor_setindex_storeback_shape_probe_accepts_uint8_xor_store() {
    let parsed = typed_array_byte_xor_setindex_parsed_fixture();
    let specs = [
        TypedArrayKindSpec {
            receiver_slot: 0,
            kind: 6,
        },
        TypedArrayKindSpec {
            receiver_slot: 1,
            kind: 6,
        },
    ];

    assert!(typed_array_byte_xor_setindex_storeback_shape_probe(
        &parsed, &specs
    ));
}

#[test]
fn typed_array_byte_xor_setindex_storeback_shape_probe_rejects_unproved_receiver() {
    let parsed = typed_array_byte_xor_setindex_parsed_fixture();
    let specs = [TypedArrayKindSpec {
        receiver_slot: 1,
        kind: 6,
    }];

    assert!(!typed_array_byte_xor_setindex_storeback_shape_probe(
        &parsed, &specs
    ));
}

#[test]
fn typed_array_byte_xor_setindex_storeback_shape_probe_rejects_non_uint8() {
    let parsed = typed_array_byte_xor_setindex_parsed_fixture();
    let specs = [
        TypedArrayKindSpec {
            receiver_slot: 0,
            kind: 4,
        },
        TypedArrayKindSpec {
            receiver_slot: 1,
            kind: 4,
        },
    ];

    assert!(!typed_array_byte_xor_setindex_storeback_shape_probe(
        &parsed, &specs
    ));
}

fn byte_mask_expression_indexed_rmw_parsed_fixture() -> Vec<(usize, ParsedOp)> {
    vec![
        (0, ParsedOp::LoadLocal(4)),
        (3, ParsedOp::LoadLocal(2)),
        (6, ParsedOp::Lt),
        (7, ParsedOp::JumpIfFalse(115)),
        (12, ParsedOp::PushI32(0)),
        (17, ParsedOp::InitLocal(5)),
        (20, ParsedOp::LoadLocal(5)),
        (23, ParsedOp::LoadLocal(3)),
        (26, ParsedOp::Lt),
        (27, ParsedOp::JumpIfFalse(88)),
        (32, ParsedOp::LoadLocal(0)),
        (35, ParsedOp::LoadLocal(5)),
        (38, ParsedOp::LoadLocal(0)),
        (41, ParsedOp::LoadLocal(5)),
        (44, ParsedOp::GetIndexOnObject),
        (45, ParsedOp::LoadLocal(1)),
        (48, ParsedOp::LoadLocal(5)),
        (51, ParsedOp::PushI32(3)),
        (56, ParsedOp::BitAnd),
        (57, ParsedOp::GetIndexOnObject),
        (58, ParsedOp::BitXor),
        (59, ParsedOp::SetIndexOnObject),
        (60, ParsedOp::Pop),
        (61, ParsedOp::LoadLocal(5)),
        (64, ParsedOp::ToNumeric),
        (65, ParsedOp::Dup),
        (66, ParsedOp::StoreLocal(6)),
        (69, ParsedOp::Inc),
        (70, ParsedOp::StoreLocal(7)),
        (73, ParsedOp::LoadLocal(7)),
        (76, ParsedOp::StoreLocal(5)),
        (79, ParsedOp::LoadLocal(6)),
        (82, ParsedOp::Pop),
        (83, ParsedOp::Jump(20)),
        (88, ParsedOp::LoadLocal(4)),
        (91, ParsedOp::ToNumeric),
        (92, ParsedOp::Dup),
        (93, ParsedOp::StoreLocal(8)),
        (96, ParsedOp::Inc),
        (97, ParsedOp::StoreLocal(9)),
        (100, ParsedOp::LoadLocal(9)),
        (103, ParsedOp::StoreLocal(4)),
        (106, ParsedOp::LoadLocal(8)),
        (109, ParsedOp::Pop),
        (110, ParsedOp::Jump(0)),
        (115, ParsedOp::ReturnUndef),
    ]
}

#[test]
fn byte_mask_expression_indexed_rmw_candidate_accepts_stack_xor_value() {
    let parsed = byte_mask_expression_indexed_rmw_parsed_fixture();
    let specs = [
        TypedArrayKindSpec {
            receiver_slot: 0,
            kind: 6,
        },
        TypedArrayKindSpec {
            receiver_slot: 1,
            kind: 6,
        },
    ];

    assert_eq!(nested_indexed_rmw_candidate(&parsed), None);
    let candidate = byte_mask_expression_indexed_rmw_candidate(&parsed, &specs)
        .expect("byte-mask value-expression RMW candidate");
    assert_eq!(candidate.receiver_slot, 0);
    assert_eq!(candidate.index_slot, 5);
    assert_eq!(candidate.setindex_site_index, 21);
    assert_eq!(candidate.setindex_pc, 59);
    assert_eq!(candidate.pop_site_index, Some(22));
    assert_eq!(candidate.resume_pc_after_pop, Some(61));
    assert_eq!(candidate.nested_backedge_site_index, 33);
    assert_eq!(candidate.masked_xor_site_indices, vec![20]);
    assert_eq!(candidate.value_local_slots, vec![0, 1, 5]);
}

fn typed_array_multi_receiver_continuation_parsed_fixture() -> Vec<(usize, ParsedOp)> {
    vec![
        (0, ParsedOp::LoadLocal(6)),
        (3, ParsedOp::PushI32(50000)),
        (8, ParsedOp::Lt),
        (9, ParsedOp::JumpIfFalse(158)),
        (14, ParsedOp::LoadLocal(6)),
        (17, ParsedOp::PushI32(9)),
        (22, ParsedOp::Mul),
        (23, ParsedOp::PushI32(5)),
        (28, ParsedOp::Add),
        (29, ParsedOp::PushI32(63)),
        (34, ParsedOp::BitAnd),
        (35, ParsedOp::InitLocal(7)),
        (38, ParsedOp::LoadLocal(0)),
        (41, ParsedOp::LoadLocal(7)),
        (44, ParsedOp::LoadLocal(0)),
        (47, ParsedOp::LoadLocal(7)),
        (50, ParsedOp::GetIndexOnObject),
        (51, ParsedOp::PushI32(1)),
        (56, ParsedOp::Add),
        (57, ParsedOp::SetIndexOnObject),
        (58, ParsedOp::Pop),
        (59, ParsedOp::LoadLocal(4)),
        (62, ParsedOp::LoadLocal(0)),
        (65, ParsedOp::LoadLocal(7)),
        (68, ParsedOp::GetIndexOnObject),
        (69, ParsedOp::Add),
        (70, ParsedOp::LoadLocal(1)),
        (73, ParsedOp::LoadLocal(7)),
        (76, ParsedOp::GetIndexOnObject),
        (77, ParsedOp::PushI32(1023)),
        (82, ParsedOp::BitAnd),
        (83, ParsedOp::Add),
        (84, ParsedOp::PushI32(0)),
        (89, ParsedOp::BitOr),
        (90, ParsedOp::Dup),
        (91, ParsedOp::StoreLocal(4)),
        (94, ParsedOp::Pop),
        (95, ParsedOp::LoadLocal(5)),
        (98, ParsedOp::LoadLocal(2)),
        (101, ParsedOp::LoadLocal(7)),
        (104, ParsedOp::GetIndexOnObject),
        (105, ParsedOp::Add),
        (106, ParsedOp::Dup),
        (107, ParsedOp::StoreLocal(5)),
        (110, ParsedOp::Pop),
        (111, ParsedOp::LoadLocal(5)),
        (114, ParsedOp::PushI32(4096)),
        (119, ParsedOp::Gt),
        (120, ParsedOp::JumpIfFalse(139)),
        (125, ParsedOp::LoadLocal(5)),
        (128, ParsedOp::PushI32(4096)),
        (133, ParsedOp::Sub),
        (134, ParsedOp::Dup),
        (135, ParsedOp::StoreLocal(5)),
        (138, ParsedOp::Pop),
        (139, ParsedOp::LoadLocal(6)),
        (142, ParsedOp::PushI32(1)),
        (147, ParsedOp::Add),
        (148, ParsedOp::Dup),
        (149, ParsedOp::StoreLocal(6)),
        (152, ParsedOp::Pop),
        (153, ParsedOp::Jump(0)),
        (158, ParsedOp::ReturnUndef),
    ]
}

#[test]
fn typed_array_multi_receiver_continuation_rmw_candidate_accepts_site320_topology() {
    let parsed = typed_array_multi_receiver_continuation_parsed_fixture();
    let specs = [
        TypedArrayKindSpec {
            receiver_slot: 0,
            kind: 1,
        },
        TypedArrayKindSpec {
            receiver_slot: 1,
            kind: 2,
        },
        TypedArrayKindSpec {
            receiver_slot: 2,
            kind: 4,
        },
    ];

    let candidate = typed_array_multi_receiver_continuation_rmw_candidate(&parsed, &specs)
        .expect("site320 multi-receiver continuation RMW candidate");

    assert_eq!(candidate.write_receiver_slot, 0);
    assert_eq!(candidate.uint_receiver_slot, 1);
    assert_eq!(candidate.float_receiver_slot, 2);
    assert_eq!(candidate.index_slot, 7);
    assert_eq!(candidate.integer_accumulator_slot, 4);
    assert_eq!(candidate.float_accumulator_slot, 5);
    assert_eq!(candidate.induction_slot, 6);
    assert_eq!(candidate.setindex_site_index, 19);
    assert_eq!(candidate.post_write_i32_read_site_index, 24);
    assert_eq!(candidate.uint_read_site_index, 28);
    assert_eq!(candidate.float_read_site_index, 40);
    assert_eq!(candidate.integer_accumulator_store_site_index, 35);
    assert_eq!(candidate.float_accumulator_store_site_index, 43);
    assert_eq!(candidate.induction_store_site_index, 59);
    assert_eq!(candidate.backedge_site_index, 61);
}

#[test]
fn typed_array_multi_receiver_continuation_rmw_candidate_rejects_wrong_kind_map() {
    let parsed = typed_array_multi_receiver_continuation_parsed_fixture();
    let specs = [
        TypedArrayKindSpec {
            receiver_slot: 0,
            kind: 4,
        },
        TypedArrayKindSpec {
            receiver_slot: 1,
            kind: 2,
        },
        TypedArrayKindSpec {
            receiver_slot: 2,
            kind: 4,
        },
    ];

    assert_eq!(
        typed_array_multi_receiver_continuation_rmw_candidate(&parsed, &specs),
        None
    );
}

#[test]
fn typed_array_multi_receiver_continuation_resume_contract_names_site320_tier_d_surface() {
    let parsed = typed_array_multi_receiver_continuation_parsed_fixture();
    let specs = [
        TypedArrayKindSpec {
            receiver_slot: 0,
            kind: 1,
        },
        TypedArrayKindSpec {
            receiver_slot: 1,
            kind: 2,
        },
        TypedArrayKindSpec {
            receiver_slot: 2,
            kind: 4,
        },
    ];
    let candidate = typed_array_multi_receiver_continuation_rmw_candidate(&parsed, &specs)
        .expect("site320 classifier");

    let contract = typed_array_multi_receiver_continuation_resume_contract(&parsed, &candidate)
        .expect("site320 resume contract");

    assert_eq!(contract.setindex_site_index, 19);
    assert_eq!(contract.setindex_pc, 57);
    assert_eq!(contract.pop_site_index, 20);
    assert_eq!(contract.resume_pc_after_pop, 59);
    assert_eq!(contract.forwarded_i32_read_site_index, 24);
    assert_eq!(contract.post_write_read_site_indices, vec![24, 28, 40]);
    assert_eq!(contract.accumulator_store_site_indices, vec![35, 43, 59]);
    assert_eq!(contract.final_storeback_slots, vec![4, 5, 6]);
    assert_eq!(contract.live_after_pop_slots, vec![0, 1, 2, 4, 5, 6, 7]);
    assert!(contract.expression_stack_value_discarded);
    assert_eq!(contract.deopt_site_candidate.resume_pc, 59);
    assert_eq!(
        contract.deopt_site_candidate.live_local_slots,
        vec![0, 1, 2, 4, 5, 6, 7]
    );
    assert_eq!(
        contract.deopt_site_candidate.f64_bitcast_local_slots,
        vec![5, 7]
    );
    assert!(
        contract
            .deopt_site_candidate
            .expression_stack_value_discarded
    );
    assert_eq!(contract.deopt_site_candidate.stack_depth, 0);
}

#[test]
fn typed_array_multi_receiver_continuation_resume_contract_rejects_missing_pop_boundary() {
    let mut parsed = typed_array_multi_receiver_continuation_parsed_fixture();
    let specs = [
        TypedArrayKindSpec {
            receiver_slot: 0,
            kind: 1,
        },
        TypedArrayKindSpec {
            receiver_slot: 1,
            kind: 2,
        },
        TypedArrayKindSpec {
            receiver_slot: 2,
            kind: 4,
        },
    ];
    let candidate = typed_array_multi_receiver_continuation_rmw_candidate(&parsed, &specs)
        .expect("classifier sees the exact typed-array topology");
    parsed[20] = (58, ParsedOp::LoadLocal(4));

    assert_eq!(
        typed_array_multi_receiver_continuation_resume_contract(&parsed, &candidate),
        None
    );
}

#[test]
fn typed_array_multi_receiver_continuation_generated_consumer_route_names_forward_token_gap() {
    let parsed = typed_array_multi_receiver_continuation_parsed_fixture();
    let specs = [
        TypedArrayKindSpec {
            receiver_slot: 0,
            kind: 1,
        },
        TypedArrayKindSpec {
            receiver_slot: 1,
            kind: 2,
        },
        TypedArrayKindSpec {
            receiver_slot: 2,
            kind: 4,
        },
    ];
    let candidate = typed_array_multi_receiver_continuation_rmw_candidate(&parsed, &specs)
        .expect("site320 classifier");
    let contract = typed_array_multi_receiver_continuation_resume_contract(&parsed, &candidate)
        .expect("site320 resume contract");

    let route =
        typed_array_multi_receiver_continuation_generated_consumer_route(&candidate, &contract);

    assert_eq!(
        route.first_missing,
        "spill-backed-deopt-resume-runtime-publication"
    );
    assert_eq!(
        route.next_pipeline,
        "P-LEJIT-TYPEDARRAY-MULTI-RECEIVER-CONTINUATION-RUNTIME-PUBLICATION-ADMISSION"
    );
    assert_eq!(route.setindex_site_index, 19);
    assert_eq!(route.write_receiver_slot, 0);
    assert_eq!(route.write_receiver_kind, 1);
    assert_eq!(route.index_slot, 7);
    assert_eq!(route.forwarded_read_site_index, 24);
    assert_eq!(route.ordinary_typed_array_read_site_indices, vec![28, 40]);
    assert_eq!(route.storeback_slots, vec![4, 5, 6]);
    assert!(route.requires_direct_int32_setindex_store);
    assert!(route.requires_direct_typed_array_setindex_forward_token);
    assert!(route.requires_spill_backed_deopt_consumption);
    assert!(!route.existing_inline_array_forwarding_covers_shape);
}

#[test]
fn typed_array_multi_receiver_continuation_direct_setindex_store_route_names_int32_store() {
    let parsed = typed_array_multi_receiver_continuation_parsed_fixture();
    let specs = [
        TypedArrayKindSpec {
            receiver_slot: 0,
            kind: 1,
        },
        TypedArrayKindSpec {
            receiver_slot: 1,
            kind: 2,
        },
        TypedArrayKindSpec {
            receiver_slot: 2,
            kind: 4,
        },
    ];

    let route =
        typed_array_multi_receiver_continuation_direct_setindex_store_route(&parsed, &specs)
            .expect("site320 direct int32 setindex route");

    assert_eq!(route.setindex_site_index, 19);
    assert_eq!(route.setindex_pc, 57);
    assert_eq!(route.write_receiver_slot, 0);
    assert_eq!(route.write_receiver_kind, 1);
    assert_eq!(route.index_slot, 7);
    assert_eq!(route.forwarded_read_site_index, 24);
    assert_eq!(route.storeback_slots, vec![4, 5, 6]);
}

#[test]
fn typed_array_multi_receiver_normal_return_storeback_status_names_full_consumer_gap() {
    let parsed = typed_array_multi_receiver_continuation_parsed_fixture();
    let specs = [
        TypedArrayKindSpec {
            receiver_slot: 0,
            kind: 1,
        },
        TypedArrayKindSpec {
            receiver_slot: 1,
            kind: 2,
        },
        TypedArrayKindSpec {
            receiver_slot: 2,
            kind: 4,
        },
    ];
    let candidate = typed_array_multi_receiver_continuation_rmw_candidate(&parsed, &specs)
        .expect("site320 classifier");
    let contract = typed_array_multi_receiver_continuation_resume_contract(&parsed, &candidate)
        .expect("site320 resume contract");
    let route =
        typed_array_multi_receiver_continuation_generated_consumer_route(&candidate, &contract);
    let direct_store =
        typed_array_multi_receiver_continuation_direct_setindex_store_route(&parsed, &specs)
            .expect("site320 direct int32 store route");

    let status = typed_array_multi_receiver_normal_return_storeback_consumer_status(
        &route,
        Some(&direct_store),
        true,
        false,
    );

    assert!(!status.ready);
    assert_eq!(status.first_missing, "generated-full-continuation-consumer");
    assert_eq!(
        status.next_pipeline,
        "P-LEJIT-SITE320-GENERATED-FULL-CONTINUATION-CONSUMER"
    );
    assert_eq!(status.storeback_slots, vec![4, 5, 6]);
    assert!(status.generic_dense_epilogue_available);
    assert!(status.direct_setindex_store_route_available);
    assert!(status.forward_token_available);
    assert!(!status.generated_full_continuation_consumer_proven);
}

#[test]
fn typed_array_multi_receiver_generated_full_continuation_kernel_contract_names_emitter_gap() {
    let parsed = typed_array_multi_receiver_continuation_parsed_fixture();
    let specs = [
        TypedArrayKindSpec {
            receiver_slot: 0,
            kind: 1,
        },
        TypedArrayKindSpec {
            receiver_slot: 1,
            kind: 2,
        },
        TypedArrayKindSpec {
            receiver_slot: 2,
            kind: 4,
        },
    ];
    let candidate = typed_array_multi_receiver_continuation_rmw_candidate(&parsed, &specs)
        .expect("site320 classifier");
    let contract = typed_array_multi_receiver_continuation_resume_contract(&parsed, &candidate)
        .expect("site320 resume contract");
    let route =
        typed_array_multi_receiver_continuation_generated_consumer_route(&candidate, &contract);
    let direct_store =
        typed_array_multi_receiver_continuation_direct_setindex_store_route(&parsed, &specs)
            .expect("site320 direct int32 store route");
    let status = typed_array_multi_receiver_normal_return_storeback_consumer_status(
        &route,
        Some(&direct_store),
        true,
        false,
    );

    let kernel = typed_array_multi_receiver_generated_full_continuation_kernel_contract(
        &candidate, &route, &status,
    )
    .expect("site320 generated full-continuation kernel contract");

    assert!(!kernel.ready);
    assert_eq!(
        kernel.first_missing,
        "generated-full-continuation-kernel-emitter"
    );
    assert_eq!(
        kernel.next_pipeline,
        "P-LEJIT-SITE320-GENERATED-FULL-CONTINUATION-KERNEL-EMITTER"
    );
    assert_eq!(kernel.final_iteration_bound, 50000);
    assert_eq!(kernel.index_multiplier, 9);
    assert_eq!(kernel.index_addend, 5);
    assert_eq!(kernel.index_mask, 63);
    assert_eq!(kernel.uint_mask, 1023);
    assert_eq!(kernel.float_wrap_limit, 4096);
    assert_eq!(kernel.write_receiver_slot, 0);
    assert_eq!(kernel.uint_receiver_slot, 1);
    assert_eq!(kernel.float_receiver_slot, 2);
    assert_eq!(kernel.index_slot, 7);
    assert_eq!(kernel.storeback_slots, vec![4, 5, 6]);
    assert!(kernel.requires_entry_induction_payload);
    assert!(kernel.requires_mutable_int32_receiver_post_state);
    assert!(kernel.requires_uint32_masked_read);
    assert!(kernel.requires_float64_read_and_wrap);
    assert!(!kernel.kernel_emitter_ready);
}

#[test]
fn typed_array_multi_receiver_generated_full_continuation_kernel_abi_names_result_publication() {
    let parsed = typed_array_multi_receiver_continuation_parsed_fixture();
    let specs = [
        TypedArrayKindSpec {
            receiver_slot: 0,
            kind: 1,
        },
        TypedArrayKindSpec {
            receiver_slot: 1,
            kind: 2,
        },
        TypedArrayKindSpec {
            receiver_slot: 2,
            kind: 4,
        },
    ];
    let candidate = typed_array_multi_receiver_continuation_rmw_candidate(&parsed, &specs)
        .expect("site320 classifier");
    let contract = typed_array_multi_receiver_continuation_resume_contract(&parsed, &candidate)
        .expect("site320 resume contract");
    let route =
        typed_array_multi_receiver_continuation_generated_consumer_route(&candidate, &contract);
    let direct_store =
        typed_array_multi_receiver_continuation_direct_setindex_store_route(&parsed, &specs)
            .expect("site320 direct int32 store route");
    let status = typed_array_multi_receiver_normal_return_storeback_consumer_status(
        &route,
        Some(&direct_store),
        true,
        false,
    );
    let kernel = typed_array_multi_receiver_generated_full_continuation_kernel_contract(
        &candidate, &route, &status,
    )
    .expect("site320 generated full-continuation kernel contract");

    let abi = typed_array_multi_receiver_generated_full_continuation_kernel_abi_contract(&kernel)
        .expect("site320 generated full-continuation kernel ABI");

    assert!(!abi.ready);
    assert_eq!(
        abi.first_missing,
        "generated-full-continuation-kernel-abi-consumer"
    );
    assert_eq!(
        abi.next_pipeline,
        "P-LEJIT-SITE320-GENERATED-FULL-CONTINUATION-KERNEL-ABI-CONSUMER"
    );
    assert_eq!(
        abi.helper_symbol,
        "cruft_lejit_site320_typed_array_full_continuation_kernel"
    );
    assert_eq!(abi.arg_count, 11);
    assert_eq!(abi.receiver_payload_slots, vec![0, 1, 2]);
    assert_eq!(abi.scalar_entry_slots, vec![4, 5, 6, 7]);
    assert_eq!(abi.result_storeback_slots, vec![4, 5, 6]);
    assert_eq!(abi.int32_data_ptr_arg, 0);
    assert_eq!(abi.int32_len_arg, 1);
    assert_eq!(abi.uint32_data_ptr_arg, 2);
    assert_eq!(abi.uint32_len_arg, 3);
    assert_eq!(abi.float64_data_ptr_arg, 4);
    assert_eq!(abi.float64_len_arg, 5);
    assert_eq!(abi.entry_s_arg, 6);
    assert_eq!(abi.entry_f_arg, 7);
    assert_eq!(abi.entry_j_arg, 8);
    assert_eq!(abi.entry_k_arg, 9);
    assert_eq!(abi.result_out_buffer_arg, 10);
    assert!(abi.requires_three_lane_result_publication);
    assert!(abi.requires_bounds_guard_for_all_receivers);
    assert!(abi.requires_codegen_multi_result_or_out_buffer);
}

#[test]
fn typed_array_multi_receiver_helper_invocation_consumer_names_emitter_gap() {
    let parsed = typed_array_multi_receiver_continuation_parsed_fixture();
    let specs = [
        TypedArrayKindSpec {
            receiver_slot: 0,
            kind: 1,
        },
        TypedArrayKindSpec {
            receiver_slot: 1,
            kind: 2,
        },
        TypedArrayKindSpec {
            receiver_slot: 2,
            kind: 4,
        },
    ];
    let candidate = typed_array_multi_receiver_continuation_rmw_candidate(&parsed, &specs)
        .expect("site320 classifier");
    let contract = typed_array_multi_receiver_continuation_resume_contract(&parsed, &candidate)
        .expect("site320 resume contract");
    let route =
        typed_array_multi_receiver_continuation_generated_consumer_route(&candidate, &contract);
    let direct_store =
        typed_array_multi_receiver_continuation_direct_setindex_store_route(&parsed, &specs)
            .expect("site320 direct int32 store route");
    let status = typed_array_multi_receiver_normal_return_storeback_consumer_status(
        &route,
        Some(&direct_store),
        true,
        false,
    );
    let kernel = typed_array_multi_receiver_generated_full_continuation_kernel_contract(
        &candidate, &route, &status,
    )
    .expect("site320 generated full-continuation kernel contract");
    let abi = typed_array_multi_receiver_generated_full_continuation_kernel_abi_contract(&kernel)
        .expect("site320 generated full-continuation kernel ABI");

    let consumer = typed_array_multi_receiver_helper_invocation_consumer(&abi, true, true)
        .expect("site320 helper invocation consumer");

    assert!(!consumer.ready);
    assert_eq!(
        consumer.first_missing,
        "site320-helper-call-and-storeback-emitter"
    );
    assert_eq!(
        consumer.next_pipeline,
        "P-LEJIT-SITE320-HELPER-CALL-STOREBACK-EMITTER"
    );
    assert_eq!(
        consumer.helper_symbol,
        "cruft_lejit_site320_typed_array_full_continuation_kernel"
    );
    assert!(consumer.helper_ref_available);
    assert!(consumer.typed_array_metadata_refs_available);
    assert_eq!(consumer.result_out_buffer_slots, vec![4, 5, 6]);
    assert!(consumer.requires_generated_call_emitter);
    assert!(consumer.requires_result_storeback_emitter);
    assert!(!consumer.execute);
}

#[test]
fn typed_array_multi_receiver_helper_invocation_consumer_accepts_storeback_emitter() {
    let parsed = typed_array_multi_receiver_continuation_parsed_fixture();
    let specs = [
        TypedArrayKindSpec {
            receiver_slot: 0,
            kind: 1,
        },
        TypedArrayKindSpec {
            receiver_slot: 1,
            kind: 2,
        },
        TypedArrayKindSpec {
            receiver_slot: 2,
            kind: 4,
        },
    ];
    let candidate = typed_array_multi_receiver_continuation_rmw_candidate(&parsed, &specs)
        .expect("site320 classifier");
    let contract = typed_array_multi_receiver_continuation_resume_contract(&parsed, &candidate)
        .expect("site320 resume contract");
    let route =
        typed_array_multi_receiver_continuation_generated_consumer_route(&candidate, &contract);
    let direct_store =
        typed_array_multi_receiver_continuation_direct_setindex_store_route(&parsed, &specs)
            .expect("site320 direct int32 store route");
    let status = typed_array_multi_receiver_normal_return_storeback_consumer_status(
        &route,
        Some(&direct_store),
        true,
        true,
    );
    let kernel = typed_array_multi_receiver_generated_full_continuation_kernel_contract(
        &candidate, &route, &status,
    )
    .expect("site320 generated full-continuation kernel contract");
    let abi = typed_array_multi_receiver_generated_full_continuation_kernel_abi_contract(&kernel)
        .expect("site320 generated full-continuation kernel ABI");

    let consumer = typed_array_multi_receiver_helper_invocation_consumer(&abi, true, true)
        .expect("site320 helper invocation consumer");

    assert!(status.ready);
    assert_eq!(status.first_missing, "none");
    assert!(status.helper_call_storeback_emitter_present);
    assert!(status.generated_full_continuation_consumer_proven);
    assert!(kernel.ready);
    assert!(kernel.kernel_emitter_ready);
    assert!(abi.ready);
    assert!(consumer.ready);
    assert_eq!(consumer.first_missing, "none");
    assert_eq!(
        consumer.next_pipeline,
        "P-LEJIT-SITE320-RUNTIME-INVOCATION-ADMISSION-RECHECK"
    );
    assert!(!consumer.execute);
}

#[test]
fn typed_array_multi_receiver_normal_return_storeback_status_rejects_missing_epilogue() {
    let route = TypedArrayMultiReceiverContinuationGeneratedConsumerRoute {
        storeback_slots: vec![4, 5, 6],
        setindex_site_index: 19,
        write_receiver_slot: 0,
        index_slot: 7,
        forwarded_read_site_index: 24,
        requires_direct_typed_array_setindex_forward_token: true,
        ..Default::default()
    };

    let status = typed_array_multi_receiver_normal_return_storeback_consumer_status(
        &route, None, false, false,
    );

    assert!(!status.ready);
    assert_eq!(
        status.first_missing,
        "typed-array-multi-receiver-normal-return-shape"
    );
    assert_eq!(
        status.next_pipeline,
        "P-LEJIT-SITE320-NORMAL-RETURN-STOREBACK-SHAPE-REPAIR"
    );
    assert!(!status.generic_dense_epilogue_available);
}

#[test]
fn typed_array_multi_receiver_post_write_float_materialization_names_site320_suffix() {
    let parsed = typed_array_multi_receiver_continuation_parsed_fixture();
    let specs = [
        TypedArrayKindSpec {
            receiver_slot: 0,
            kind: 1,
        },
        TypedArrayKindSpec {
            receiver_slot: 1,
            kind: 2,
        },
        TypedArrayKindSpec {
            receiver_slot: 2,
            kind: 4,
        },
    ];
    let candidate = typed_array_multi_receiver_continuation_rmw_candidate(&parsed, &specs)
        .expect("site320 classifier");
    let contract = typed_array_multi_receiver_continuation_resume_contract(&parsed, &candidate)
        .expect("site320 resume contract");

    let materialization = typed_array_multi_receiver_post_write_float_accumulator_materialization(
        &parsed, &candidate, &contract,
    )
    .expect("site320 post-write float materialization");

    assert_eq!(materialization.float_receiver_slot, 2);
    assert_eq!(materialization.index_slot, 7);
    assert_eq!(materialization.float_accumulator_slot, 5);
    assert_eq!(materialization.float_read_site_index, 40);
    assert_eq!(materialization.float_accumulator_store_site_index, 43);
    assert_eq!(materialization.resume_pc_after_committed_write, 59);
    assert!(materialization.requires_post_write_float_read_materialization);
}

#[test]
fn typed_array_multi_receiver_post_write_float_materialization_rejects_changed_store() {
    let mut parsed = typed_array_multi_receiver_continuation_parsed_fixture();
    let specs = [
        TypedArrayKindSpec {
            receiver_slot: 0,
            kind: 1,
        },
        TypedArrayKindSpec {
            receiver_slot: 1,
            kind: 2,
        },
        TypedArrayKindSpec {
            receiver_slot: 2,
            kind: 4,
        },
    ];
    let candidate = typed_array_multi_receiver_continuation_rmw_candidate(&parsed, &specs)
        .expect("site320 classifier");
    let contract = typed_array_multi_receiver_continuation_resume_contract(&parsed, &candidate)
        .expect("site320 resume contract");
    parsed[43] = (274, ParsedOp::StoreLocal(4));

    assert_eq!(
        typed_array_multi_receiver_post_write_float_accumulator_materialization(
            &parsed, &candidate, &contract,
        ),
        None
    );
}

#[test]
fn typed_array_multi_receiver_committed_write_index_materialization_names_site320_index() {
    let parsed = typed_array_multi_receiver_continuation_parsed_fixture();
    let specs = [
        TypedArrayKindSpec {
            receiver_slot: 0,
            kind: 1,
        },
        TypedArrayKindSpec {
            receiver_slot: 1,
            kind: 2,
        },
        TypedArrayKindSpec {
            receiver_slot: 2,
            kind: 4,
        },
    ];
    let candidate = typed_array_multi_receiver_continuation_rmw_candidate(&parsed, &specs)
        .expect("site320 classifier");

    let index_fact =
        typed_array_multi_receiver_committed_write_index_materialization(&parsed, &candidate)
            .expect("site320 committed index fact");

    assert_eq!(index_fact.induction_slot, 6);
    assert_eq!(index_fact.index_slot, 7);
    assert_eq!(index_fact.setindex_site_index, 19);
    assert_eq!(index_fact.index_init_site_index, 11);
    assert_eq!(index_fact.multiplier, 9);
    assert_eq!(index_fact.addend, 5);
    assert_eq!(index_fact.mask, 63);
    assert!(index_fact.must_capture_before_setindex);
}

#[test]
fn typed_array_multi_receiver_committed_write_index_materialization_rejects_mutated_formula() {
    let mut parsed = typed_array_multi_receiver_continuation_parsed_fixture();
    let specs = [
        TypedArrayKindSpec {
            receiver_slot: 0,
            kind: 1,
        },
        TypedArrayKindSpec {
            receiver_slot: 1,
            kind: 2,
        },
        TypedArrayKindSpec {
            receiver_slot: 2,
            kind: 4,
        },
    ];
    let candidate = typed_array_multi_receiver_continuation_rmw_candidate(&parsed, &specs)
        .expect("site320 classifier");
    parsed[5] = (17, ParsedOp::PushI32(11));

    assert_eq!(
        typed_array_multi_receiver_committed_write_index_materialization(&parsed, &candidate,),
        None
    );
}

#[test]
fn typed_array_multi_receiver_committed_index_float_replay_payload_names_boundary_obligation() {
    let parsed = typed_array_multi_receiver_continuation_parsed_fixture();
    let specs = [
        TypedArrayKindSpec {
            receiver_slot: 0,
            kind: 1,
        },
        TypedArrayKindSpec {
            receiver_slot: 1,
            kind: 2,
        },
        TypedArrayKindSpec {
            receiver_slot: 2,
            kind: 4,
        },
    ];
    let candidate = typed_array_multi_receiver_continuation_rmw_candidate(&parsed, &specs)
        .expect("site320 classifier");
    let contract = typed_array_multi_receiver_continuation_resume_contract(&parsed, &candidate)
        .expect("site320 resume contract");
    let index_fact =
        typed_array_multi_receiver_committed_write_index_materialization(&parsed, &candidate)
            .expect("site320 committed index");
    let float_fact = typed_array_multi_receiver_post_write_float_accumulator_materialization(
        &parsed, &candidate, &contract,
    )
    .expect("site320 float materialization");

    let payload =
        typed_array_multi_receiver_committed_index_float_replay_payload(&index_fact, &float_fact)
            .expect("site320 replay payload obligation");

    assert_eq!(payload.index_slot, 7);
    assert_eq!(payload.float_receiver_slot, 2);
    assert_eq!(payload.float_accumulator_slot, 5);
    assert_eq!(payload.deopt_resume_pc, 59);
    assert!(payload.requires_committed_index_payload);
    assert!(payload.live_index_local_is_not_replay_source);
}

#[test]
fn typed_array_multi_receiver_committed_index_float_replay_payload_rejects_mismatched_index_slot() {
    let index_fact = TypedArrayMultiReceiverCommittedWriteIndexMaterialization {
        induction_slot: 6,
        index_slot: 7,
        setindex_site_index: 19,
        index_init_site_index: 11,
        multiplier: 9,
        addend: 5,
        mask: 63,
        must_capture_before_setindex: true,
    };
    let float_fact = TypedArrayMultiReceiverPostWriteFloatAccumulatorMaterialization {
        float_receiver_slot: 2,
        index_slot: 8,
        float_accumulator_slot: 5,
        float_read_site_index: 40,
        float_accumulator_store_site_index: 43,
        resume_pc_after_committed_write: 59,
        requires_post_write_float_read_materialization: true,
    };

    assert_eq!(
        typed_array_multi_receiver_committed_index_float_replay_payload(&index_fact, &float_fact,),
        None
    );
}

#[test]
fn typed_array_multi_receiver_committed_index_payload_publication_names_expression_lane() {
    let parsed = typed_array_multi_receiver_continuation_parsed_fixture();
    let specs = [
        TypedArrayKindSpec {
            receiver_slot: 0,
            kind: 1,
        },
        TypedArrayKindSpec {
            receiver_slot: 1,
            kind: 2,
        },
        TypedArrayKindSpec {
            receiver_slot: 2,
            kind: 4,
        },
    ];
    let candidate = typed_array_multi_receiver_continuation_rmw_candidate(&parsed, &specs)
        .expect("site320 classifier");
    let contract = typed_array_multi_receiver_continuation_resume_contract(&parsed, &candidate)
        .expect("site320 resume contract");
    let index_fact =
        typed_array_multi_receiver_committed_write_index_materialization(&parsed, &candidate)
            .expect("site320 committed index");
    let float_fact = typed_array_multi_receiver_post_write_float_accumulator_materialization(
        &parsed, &candidate, &contract,
    )
    .expect("site320 float materialization");
    let obligation =
        typed_array_multi_receiver_committed_index_float_replay_payload(&index_fact, &float_fact)
            .expect("site320 replay payload obligation");
    let frame_plan = typed_array_multi_receiver_indexed_post_write_frame_base_deopt_plan(
        &contract.deopt_site_candidate,
    )
    .expect("site320 frame-base plan");

    let publication = typed_array_multi_receiver_committed_index_payload_publication_plan(
        &obligation,
        &index_fact,
        &frame_plan,
    )
    .expect("site320 committed-index publication plan");

    assert_eq!(publication.helper_name, "deopt_trip_with_frame_base");
    assert_eq!(publication.helper_arg_count, 10);
    assert_eq!(publication.setindex_site_index, 19);
    assert_eq!(publication.committed_index_slot, 7);
    assert_eq!(publication.committed_index_payload_lane, 0);
    assert_eq!(publication.frame_base_arg_index, 9);
    assert!(publication.existing_memory_payload_local_slots.is_empty());
    assert!(publication.requires_expression_payload_lane);
    assert!(publication.local_memory_payload_is_insufficient);
    assert!(publication.live_index_local_is_rejected);
}

#[test]
fn typed_array_multi_receiver_committed_index_payload_publication_rejects_live_local_lane() {
    let obligation = TypedArrayMultiReceiverCommittedIndexFloatReplayPayload {
        index_slot: 7,
        float_receiver_slot: 2,
        float_accumulator_slot: 5,
        deopt_resume_pc: 59,
        requires_committed_index_payload: true,
        live_index_local_is_not_replay_source: true,
    };
    let index_fact = TypedArrayMultiReceiverCommittedWriteIndexMaterialization {
        induction_slot: 6,
        index_slot: 7,
        setindex_site_index: 19,
        index_init_site_index: 11,
        multiplier: 9,
        addend: 5,
        mask: 63,
        must_capture_before_setindex: true,
    };
    let frame_plan = CwcSuffixFrameBaseDeoptPlan {
        helper_name: "deopt_trip_with_frame_base",
        helper_arg_count: 10,
        register_local_slots: vec![0, 1, 2, 4, 5, 6, 7, u16::MAX],
        memory_payload_local_slots: vec![7],
        expression_payload_slots: Vec::new(),
        f64_bitcast_local_slots: vec![4],
        frame_prefix_slots: 0,
        frame_base_arg_index: 9,
        frame_slot_size_bytes: 8,
    };

    assert_eq!(
        typed_array_multi_receiver_committed_index_payload_publication_plan(
            &obligation,
            &index_fact,
            &frame_plan,
        ),
        None
    );
}

#[test]
fn typed_array_multi_receiver_expression_snapshot_deopt_plan_names_stack_slot_lane() {
    let parsed = typed_array_multi_receiver_continuation_parsed_fixture();
    let specs = [
        TypedArrayKindSpec {
            receiver_slot: 0,
            kind: 1,
        },
        TypedArrayKindSpec {
            receiver_slot: 1,
            kind: 2,
        },
        TypedArrayKindSpec {
            receiver_slot: 2,
            kind: 4,
        },
    ];
    let candidate = typed_array_multi_receiver_continuation_rmw_candidate(&parsed, &specs)
        .expect("site320 classifier");
    let contract = typed_array_multi_receiver_continuation_resume_contract(&parsed, &candidate)
        .expect("site320 resume contract");
    let index_fact =
        typed_array_multi_receiver_committed_write_index_materialization(&parsed, &candidate)
            .expect("site320 committed index");
    let float_fact = typed_array_multi_receiver_post_write_float_accumulator_materialization(
        &parsed, &candidate, &contract,
    )
    .expect("site320 float materialization");
    let obligation =
        typed_array_multi_receiver_committed_index_float_replay_payload(&index_fact, &float_fact)
            .expect("site320 replay payload obligation");
    let frame_plan = typed_array_multi_receiver_indexed_post_write_frame_base_deopt_plan(
        &contract.deopt_site_candidate,
    )
    .expect("site320 frame-base plan");
    let publication = typed_array_multi_receiver_committed_index_payload_publication_plan(
        &obligation,
        &index_fact,
        &frame_plan,
    )
    .expect("site320 committed-index publication plan");

    let expression_plan =
        typed_array_multi_receiver_expression_snapshot_deopt_plan(&publication, &frame_plan)
            .expect("site320 expression snapshot plan");

    assert_eq!(expression_plan.helper_name, "deopt_trip_with_frame_base");
    assert_eq!(
        expression_plan.register_local_slots,
        frame_plan.register_local_slots
    );
    assert!(expression_plan.memory_payload_local_slots.is_empty());
    assert_eq!(
        expression_plan.expression_payload_slots,
        vec![CwcSuffixExpressionPayloadSlot {
            interp_slot: 7,
            source_local_slot: 7,
            stack_slot_offset: 0,
            source_site_index: 19,
            capture_before_site_index: 19,
            f64_bitcast: false,
        }]
    );
    assert!(matches!(
        crate::deopt::JitLocation::StackSlot(
            expression_plan.expression_payload_slots[0].stack_slot_offset
        ),
        crate::deopt::JitLocation::StackSlot(0)
    ));
}

#[test]
fn typed_array_multi_receiver_expression_snapshot_deopt_plan_rejects_local_payload_alias() {
    let publication = TypedArrayMultiReceiverCommittedIndexPayloadPublicationPlan {
        helper_name: "deopt_trip_with_frame_base",
        helper_arg_count: 10,
        setindex_site_index: 19,
        committed_index_slot: 7,
        committed_index_payload_lane: 0,
        frame_base_arg_index: 9,
        existing_memory_payload_local_slots: Vec::new(),
        requires_expression_payload_lane: true,
        local_memory_payload_is_insufficient: true,
        live_index_local_is_rejected: true,
    };
    let frame_plan = CwcSuffixFrameBaseDeoptPlan {
        helper_name: "deopt_trip_with_frame_base",
        helper_arg_count: 10,
        register_local_slots: vec![0, 1, 2, 4, 5, 6, 7, u16::MAX],
        memory_payload_local_slots: vec![7],
        expression_payload_slots: Vec::new(),
        f64_bitcast_local_slots: vec![4],
        frame_prefix_slots: 0,
        frame_base_arg_index: 9,
        frame_slot_size_bytes: 8,
    };

    assert_eq!(
        typed_array_multi_receiver_expression_snapshot_deopt_plan(&publication, &frame_plan,),
        None
    );
}

#[test]
fn typed_array_multi_receiver_expression_snapshot_deopt_site_rewrites_index_to_stack_slot() {
    let parsed = typed_array_multi_receiver_continuation_parsed_fixture();
    let specs = [
        TypedArrayKindSpec {
            receiver_slot: 0,
            kind: 1,
        },
        TypedArrayKindSpec {
            receiver_slot: 1,
            kind: 2,
        },
        TypedArrayKindSpec {
            receiver_slot: 2,
            kind: 4,
        },
    ];
    let candidate = typed_array_multi_receiver_continuation_rmw_candidate(&parsed, &specs)
        .expect("site320 classifier");
    let contract = typed_array_multi_receiver_continuation_resume_contract(&parsed, &candidate)
        .expect("site320 resume contract");
    let index_fact =
        typed_array_multi_receiver_committed_write_index_materialization(&parsed, &candidate)
            .expect("site320 committed index");
    let float_fact = typed_array_multi_receiver_post_write_float_accumulator_materialization(
        &parsed, &candidate, &contract,
    )
    .expect("site320 float materialization");
    let obligation =
        typed_array_multi_receiver_committed_index_float_replay_payload(&index_fact, &float_fact)
            .expect("site320 replay payload obligation");
    let frame_plan = typed_array_multi_receiver_indexed_post_write_frame_base_deopt_plan(
        &contract.deopt_site_candidate,
    )
    .expect("site320 frame-base plan");
    let publication = typed_array_multi_receiver_committed_index_payload_publication_plan(
        &obligation,
        &index_fact,
        &frame_plan,
    )
    .expect("site320 committed-index publication plan");
    let expression_plan =
        typed_array_multi_receiver_expression_snapshot_deopt_plan(&publication, &frame_plan)
            .expect("site320 expression snapshot plan");
    let base_site = indexed_post_write_deopt_site_from_candidate(&contract.deopt_site_candidate);

    assert!(base_site.live_locals.iter().any(|live| {
        live.interp_slot == 7 && matches!(live.jit_location, crate::deopt::JitLocation::Register(6))
    }));
    let site =
        typed_array_multi_receiver_expression_snapshot_deopt_site(&base_site, &expression_plan)
            .expect("site320 expression snapshot deopt site");

    assert!(site.live_locals.iter().any(|live| {
        live.interp_slot == 7
            && matches!(live.jit_location, crate::deopt::JitLocation::StackSlot(0))
    }));
    assert!(site.live_locals.iter().any(|live| {
        live.interp_slot == 6 && matches!(live.jit_location, crate::deopt::JitLocation::Register(5))
    }));
    assert_eq!(site.resume_pc, 59);
    assert_eq!(site.stack_depth, 0);
}

#[test]
fn typed_array_multi_receiver_expression_snapshot_deopt_site_rejects_missing_local() {
    let expression_plan = CwcSuffixFrameBaseDeoptPlan {
        helper_name: "deopt_trip_with_frame_base",
        helper_arg_count: 10,
        register_local_slots: vec![0, 1, 2, 4, 5, 6, 7, u16::MAX],
        memory_payload_local_slots: Vec::new(),
        expression_payload_slots: vec![CwcSuffixExpressionPayloadSlot {
            interp_slot: 7,
            source_local_slot: 7,
            stack_slot_offset: 0,
            source_site_index: 19,
            capture_before_site_index: 19,
            f64_bitcast: false,
        }],
        f64_bitcast_local_slots: vec![4],
        frame_prefix_slots: 0,
        frame_base_arg_index: 9,
        frame_slot_size_bytes: 8,
    };
    let base_site = crate::deopt::DeoptSite {
        reason: crate::deopt::DeoptReason::RuntimeHelperBailout {
            helper_id: crate::deopt::RUNTIME_HELPER_BAILOUT_INDEXED_POST_WRITE,
        },
        resume_pc: 59,
        live_locals: vec![crate::deopt::DeoptLiveLocal {
            interp_slot: 6,
            jit_location: crate::deopt::JitLocation::Register(5),
        }],
        stack_depth: 0,
        stack_slots: Vec::new(),
    };

    assert!(typed_array_multi_receiver_expression_snapshot_deopt_site(
        &base_site,
        &expression_plan,
    )
    .is_none());
}

#[test]
fn typed_array_multi_receiver_expression_snapshot_deopt_candidate_rewrites_index_to_stack_slot() {
    let parsed = typed_array_multi_receiver_continuation_parsed_fixture();
    let specs = [
        TypedArrayKindSpec {
            receiver_slot: 0,
            kind: 1,
        },
        TypedArrayKindSpec {
            receiver_slot: 1,
            kind: 2,
        },
        TypedArrayKindSpec {
            receiver_slot: 2,
            kind: 4,
        },
    ];
    let candidate = typed_array_multi_receiver_continuation_rmw_candidate(&parsed, &specs)
        .expect("site320 classifier");
    let contract = typed_array_multi_receiver_continuation_resume_contract(&parsed, &candidate)
        .expect("site320 resume contract");
    let index_fact =
        typed_array_multi_receiver_committed_write_index_materialization(&parsed, &candidate)
            .expect("site320 committed index");
    let float_fact = typed_array_multi_receiver_post_write_float_accumulator_materialization(
        &parsed, &candidate, &contract,
    )
    .expect("site320 float materialization");
    let obligation =
        typed_array_multi_receiver_committed_index_float_replay_payload(&index_fact, &float_fact)
            .expect("site320 replay payload obligation");
    let frame_plan = typed_array_multi_receiver_indexed_post_write_frame_base_deopt_plan(
        &contract.deopt_site_candidate,
    )
    .expect("site320 frame-base plan");
    let publication = typed_array_multi_receiver_committed_index_payload_publication_plan(
        &obligation,
        &index_fact,
        &frame_plan,
    )
    .expect("site320 committed-index publication plan");
    let expression_plan =
        typed_array_multi_receiver_expression_snapshot_deopt_plan(&publication, &frame_plan)
            .expect("site320 expression snapshot plan");

    assert!(contract
        .deopt_site_candidate
        .deopt_live_local_table
        .iter()
        .any(|live| live.interp_slot == 7
            && matches!(live.jit_location, crate::deopt::JitLocation::Register(6))));
    let published = typed_array_multi_receiver_expression_snapshot_deopt_candidate(
        &contract.deopt_site_candidate,
        &expression_plan,
    )
    .expect("site320 expression snapshot candidate");

    assert!(published
        .deopt_live_local_table
        .iter()
        .any(|live| live.interp_slot == 7
            && matches!(live.jit_location, crate::deopt::JitLocation::StackSlot(0))));
    assert_eq!(published.live_local_slots, vec![0, 1, 2, 4, 5, 6, 7]);
    assert_eq!(published.argument_register_slots, vec![0, 1, 2, 4, 5, 6, 7]);
    assert_eq!(published.f64_bitcast_local_slots, vec![5]);
    assert!(published.expression_stack_value_discarded);
}

#[test]
fn typed_array_multi_receiver_expression_snapshot_deopt_candidate_rejects_missing_local() {
    let mut candidate = IndexedPostWriteDeoptSiteCandidate {
        resume_pc: 59,
        live_local_slots: vec![0, 1, 2, 4, 5, 6],
        argument_register_slots: vec![0, 1, 2, 4, 5, 6, 7],
        f64_bitcast_local_slots: vec![4],
        expression_stack_value_discarded: true,
        fixed_register_arg_capacity: 4,
        overflow_local_slots: vec![5, 6, 7],
        requires_spill_payload: true,
        call_frame_register_capacity: 8,
        memory_payload_local_slots: Vec::new(),
        requires_memory_payload: false,
        deopt_live_local_table: Vec::new(),
        stack_depth: 0,
    };
    candidate.deopt_live_local_table = candidate
        .live_local_slots
        .iter()
        .enumerate()
        .map(|(idx, slot)| crate::deopt::DeoptLiveLocal {
            interp_slot: *slot,
            jit_location: crate::deopt::JitLocation::Register(idx as u8),
        })
        .collect();
    let expression_plan = CwcSuffixFrameBaseDeoptPlan {
        helper_name: "deopt_trip_with_frame_base",
        helper_arg_count: 10,
        register_local_slots: vec![0, 1, 2, 4, 5, 6, 7, u16::MAX],
        memory_payload_local_slots: Vec::new(),
        expression_payload_slots: vec![CwcSuffixExpressionPayloadSlot {
            interp_slot: 7,
            source_local_slot: 7,
            stack_slot_offset: 0,
            source_site_index: 19,
            capture_before_site_index: 19,
            f64_bitcast: false,
        }],
        f64_bitcast_local_slots: vec![4],
        frame_prefix_slots: 0,
        frame_base_arg_index: 9,
        frame_slot_size_bytes: 8,
    };

    assert!(
        typed_array_multi_receiver_expression_snapshot_deopt_candidate(
            &candidate,
            &expression_plan,
        )
        .is_none()
    );
}

#[test]
fn typed_array_multi_receiver_expression_snapshot_emission_consumer_names_store_call_shape() {
    let parsed = typed_array_multi_receiver_continuation_parsed_fixture();
    let specs = [
        TypedArrayKindSpec {
            receiver_slot: 0,
            kind: 1,
        },
        TypedArrayKindSpec {
            receiver_slot: 1,
            kind: 2,
        },
        TypedArrayKindSpec {
            receiver_slot: 2,
            kind: 4,
        },
    ];
    let candidate = typed_array_multi_receiver_continuation_rmw_candidate(&parsed, &specs)
        .expect("site320 classifier");
    let contract = typed_array_multi_receiver_continuation_resume_contract(&parsed, &candidate)
        .expect("site320 resume contract");
    let index_fact =
        typed_array_multi_receiver_committed_write_index_materialization(&parsed, &candidate)
            .expect("site320 committed index");
    let float_fact = typed_array_multi_receiver_post_write_float_accumulator_materialization(
        &parsed, &candidate, &contract,
    )
    .expect("site320 float materialization");
    let obligation =
        typed_array_multi_receiver_committed_index_float_replay_payload(&index_fact, &float_fact)
            .expect("site320 replay payload obligation");
    let frame_plan = typed_array_multi_receiver_indexed_post_write_frame_base_deopt_plan(
        &contract.deopt_site_candidate,
    )
    .expect("site320 frame-base plan");
    let publication = typed_array_multi_receiver_committed_index_payload_publication_plan(
        &obligation,
        &index_fact,
        &frame_plan,
    )
    .expect("site320 committed-index publication plan");
    let expression_plan =
        typed_array_multi_receiver_expression_snapshot_deopt_plan(&publication, &frame_plan)
            .expect("site320 expression snapshot plan");
    let base_site = indexed_post_write_deopt_site_from_candidate(&contract.deopt_site_candidate);
    let deopt_site =
        typed_array_multi_receiver_expression_snapshot_deopt_site(&base_site, &expression_plan)
            .expect("site320 expression snapshot deopt site");

    let consumer = typed_array_multi_receiver_expression_snapshot_emission_consumer(
        &expression_plan,
        &deopt_site,
    )
    .expect("site320 expression snapshot emission consumer");

    assert_eq!(consumer.helper_name, "deopt_trip_with_frame_base");
    assert_eq!(consumer.helper_arg_count, 10);
    assert_eq!(consumer.expression_payload_count, 1);
    assert_eq!(consumer.committed_index_stack_slot_offset, 0);
    assert_eq!(consumer.committed_index_source_site_index, 19);
    assert_eq!(consumer.committed_index_capture_before_site_index, 19);
    assert!(consumer.deopt_site_local7_reads_stack_slot);
    assert!(consumer.old_frame_base_emitter_refuses_expression_lanes);
}

#[test]
fn typed_array_multi_receiver_expression_snapshot_emission_consumer_exposes_bad_site() {
    let expression_plan = CwcSuffixFrameBaseDeoptPlan {
        helper_name: "deopt_trip_with_frame_base",
        helper_arg_count: 10,
        register_local_slots: vec![0, 1, 2, 4, 5, 6, 7, u16::MAX],
        memory_payload_local_slots: Vec::new(),
        expression_payload_slots: vec![CwcSuffixExpressionPayloadSlot {
            interp_slot: 7,
            source_local_slot: 7,
            stack_slot_offset: 0,
            source_site_index: 19,
            capture_before_site_index: 19,
            f64_bitcast: false,
        }],
        f64_bitcast_local_slots: vec![4],
        frame_prefix_slots: 0,
        frame_base_arg_index: 9,
        frame_slot_size_bytes: 8,
    };
    let bad_site = crate::deopt::DeoptSite {
        reason: crate::deopt::DeoptReason::RuntimeHelperBailout {
            helper_id: crate::deopt::RUNTIME_HELPER_BAILOUT_INDEXED_POST_WRITE,
        },
        resume_pc: 59,
        live_locals: vec![crate::deopt::DeoptLiveLocal {
            interp_slot: 7,
            jit_location: crate::deopt::JitLocation::Register(6),
        }],
        stack_depth: 0,
        stack_slots: Vec::new(),
    };

    let consumer = typed_array_multi_receiver_expression_snapshot_emission_consumer(
        &expression_plan,
        &bad_site,
    )
    .expect("consumer still reports bad site");

    assert!(!consumer.deopt_site_local7_reads_stack_slot);
}

#[test]
fn typed_array_multi_receiver_continuation_deopt_site_materializes_runtime_resume_record() {
    let parsed = typed_array_multi_receiver_continuation_parsed_fixture();
    let specs = [
        TypedArrayKindSpec {
            receiver_slot: 0,
            kind: 1,
        },
        TypedArrayKindSpec {
            receiver_slot: 1,
            kind: 2,
        },
        TypedArrayKindSpec {
            receiver_slot: 2,
            kind: 4,
        },
    ];
    let candidate = typed_array_multi_receiver_continuation_rmw_candidate(&parsed, &specs)
        .expect("site320 classifier");
    let contract = typed_array_multi_receiver_continuation_resume_contract(&parsed, &candidate)
        .expect("site320 resume contract");

    let site = indexed_post_write_deopt_site_from_candidate(&contract.deopt_site_candidate);

    assert_eq!(site.resume_pc, 59);
    assert_eq!(site.stack_depth, 0);
    assert!(site.stack_slots.is_empty());
    assert_eq!(
        site.live_locals
            .iter()
            .map(|local| local.interp_slot)
            .collect::<Vec<_>>(),
        vec![0, 1, 2, 4, 5, 6, 7]
    );
    assert!(matches!(
        site.reason,
        crate::deopt::DeoptReason::RuntimeHelperBailout { helper_id }
            if helper_id == crate::deopt::RUNTIME_HELPER_BAILOUT_INDEXED_POST_WRITE
    ));
}

#[test]
fn typed_array_multi_receiver_continuation_frame_base_plan_carries_spill_registers() {
    let parsed = typed_array_multi_receiver_continuation_parsed_fixture();
    let specs = [
        TypedArrayKindSpec {
            receiver_slot: 0,
            kind: 1,
        },
        TypedArrayKindSpec {
            receiver_slot: 1,
            kind: 2,
        },
        TypedArrayKindSpec {
            receiver_slot: 2,
            kind: 4,
        },
    ];
    let candidate = typed_array_multi_receiver_continuation_rmw_candidate(&parsed, &specs)
        .expect("site320 classifier");
    let contract = typed_array_multi_receiver_continuation_resume_contract(&parsed, &candidate)
        .expect("site320 resume contract");
    assert!(contract.deopt_site_candidate.requires_spill_payload);
    assert!(!contract.deopt_site_candidate.requires_memory_payload);
    assert_eq!(
        contract.deopt_site_candidate.live_local_slots,
        vec![0, 1, 2, 4, 5, 6, 7]
    );
    assert_eq!(
        contract.deopt_site_candidate.overflow_local_slots,
        vec![5, 6, 7]
    );
    assert!(contract
        .deopt_site_candidate
        .memory_payload_local_slots
        .is_empty());

    let plan = typed_array_multi_receiver_indexed_post_write_frame_base_deopt_plan(
        &contract.deopt_site_candidate,
    )
    .expect("site320 fits frame-base register payload");

    assert_eq!(plan.helper_name, "deopt_trip_with_frame_base");
    assert_eq!(plan.helper_arg_count, 10);
    assert_eq!(
        plan.register_local_slots,
        vec![0, 1, 2, 4, 5, 6, 7, u16::MAX]
    );
    assert!(plan.memory_payload_local_slots.is_empty());
    assert_eq!(plan.f64_bitcast_local_slots, vec![5, 7]);
    assert_eq!(plan.frame_base_arg_index, 9);
    assert_eq!(plan.frame_slot_size_bytes, 8);
}

#[test]
fn byte_mask_expression_indexed_rmw_candidate_accepts_inner_slice_target_zero_backedge() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(5)),
        (3, ParsedOp::LoadLocal(3)),
        (6, ParsedOp::Lt),
        (7, ParsedOp::JumpIfFalse(68)),
        (12, ParsedOp::LoadLocal(0)),
        (15, ParsedOp::LoadLocal(5)),
        (18, ParsedOp::LoadLocal(0)),
        (21, ParsedOp::LoadLocal(5)),
        (24, ParsedOp::GetIndexOnObject),
        (25, ParsedOp::LoadLocal(1)),
        (28, ParsedOp::LoadLocal(5)),
        (31, ParsedOp::PushI32(3)),
        (36, ParsedOp::BitAnd),
        (37, ParsedOp::GetIndexOnObject),
        (38, ParsedOp::BitXor),
        (39, ParsedOp::SetIndexOnObject),
        (40, ParsedOp::Pop),
        (41, ParsedOp::LoadLocal(5)),
        (44, ParsedOp::ToNumeric),
        (45, ParsedOp::Dup),
        (46, ParsedOp::StoreLocal(6)),
        (49, ParsedOp::Inc),
        (50, ParsedOp::StoreLocal(7)),
        (53, ParsedOp::LoadLocal(7)),
        (56, ParsedOp::StoreLocal(5)),
        (59, ParsedOp::LoadLocal(6)),
        (62, ParsedOp::Pop),
        (63, ParsedOp::Jump(0)),
    ];
    let specs = [
        TypedArrayKindSpec {
            receiver_slot: 0,
            kind: 6,
        },
        TypedArrayKindSpec {
            receiver_slot: 1,
            kind: 6,
        },
    ];

    assert_eq!(
        byte_mask_expression_indexed_rmw_refusal_detail(&parsed, &specs),
        "would-form"
    );
    let candidate = byte_mask_expression_indexed_rmw_candidate(&parsed, &specs)
        .expect("inner byte-mask slice target-zero backedge");
    assert_eq!(candidate.receiver_slot, 0);
    assert_eq!(candidate.index_slot, 5);
    assert_eq!(candidate.setindex_site_index, 15);
    assert_eq!(candidate.setindex_pc, 39);
    assert_eq!(candidate.pop_site_index, Some(16));
    assert_eq!(candidate.resume_pc_after_pop, Some(41));
    assert_eq!(candidate.nested_backedge_site_index, 27);
    assert_eq!(candidate.masked_xor_site_indices, vec![14]);
    assert_eq!(candidate.value_local_slots, vec![0, 1, 5]);
}

#[test]
fn byte_mask_expression_indexed_rmw_candidate_accepts_compound_value_local() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::InitLocal(3)),
        (6, ParsedOp::LoadLocal(2)),
        (9, ParsedOp::InitLocal(4)),
        (12, ParsedOp::LoadLocal(0)),
        (15, ParsedOp::LoadLocal(2)),
        (18, ParsedOp::GetIndexOnObject),
        (19, ParsedOp::LoadLocal(1)),
        (22, ParsedOp::LoadLocal(2)),
        (25, ParsedOp::PushI32(3)),
        (30, ParsedOp::BitAnd),
        (31, ParsedOp::GetIndexOnObject),
        (32, ParsedOp::BitXor),
        (33, ParsedOp::InitLocal(5)),
        (36, ParsedOp::LoadLocal(3)),
        (39, ParsedOp::LoadLocal(4)),
        (42, ParsedOp::LoadLocal(5)),
        (45, ParsedOp::SetIndexOnObject),
        (46, ParsedOp::Pop),
        (47, ParsedOp::LoadLocal(2)),
        (50, ParsedOp::ToNumeric),
        (51, ParsedOp::Dup),
        (52, ParsedOp::StoreLocal(6)),
        (55, ParsedOp::Inc),
        (56, ParsedOp::StoreLocal(7)),
        (59, ParsedOp::LoadLocal(7)),
        (62, ParsedOp::StoreLocal(2)),
        (65, ParsedOp::LoadLocal(6)),
        (68, ParsedOp::Pop),
        (69, ParsedOp::Jump(0)),
    ];
    let specs = [
        TypedArrayKindSpec {
            receiver_slot: 0,
            kind: 6,
        },
        TypedArrayKindSpec {
            receiver_slot: 1,
            kind: 6,
        },
    ];

    let candidate = byte_mask_expression_indexed_rmw_candidate(&parsed, &specs)
        .expect("compound byte-mask value local should preserve provenance");
    assert_eq!(candidate.receiver_slot, 0);
    assert_eq!(candidate.index_slot, 2);
    assert_eq!(candidate.setindex_site_index, 17);
    assert_eq!(candidate.setindex_pc, 45);
    assert_eq!(candidate.masked_xor_site_indices, vec![12]);
    assert_eq!(candidate.value_local_slots, vec![0, 1, 2, 5]);
}

#[test]
fn byte_mask_source_output_candidate_accepts_ws_mask_shape() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(5)),
        (3, ParsedOp::LoadLocal(4)),
        (6, ParsedOp::Lt),
        (7, ParsedOp::JumpIfFalse(98)),
        (11, ParsedOp::ResetLocalCellNop),
        (14, ParsedOp::StoreLocal(5)),
        (17, ParsedOp::LoadLocal(5)),
        (20, ParsedOp::LoadLocal(4)),
        (23, ParsedOp::Lt),
        (24, ParsedOp::JumpIfFalse(98)),
        (29, ParsedOp::LoadLocal(2)),
        (32, ParsedOp::LoadLocal(3)),
        (35, ParsedOp::LoadLocal(5)),
        (38, ParsedOp::Add),
        (39, ParsedOp::LoadLocal(0)),
        (42, ParsedOp::LoadLocal(5)),
        (45, ParsedOp::GetIndexOnObject),
        (46, ParsedOp::LoadLocal(1)),
        (49, ParsedOp::LoadLocal(5)),
        (52, ParsedOp::PushI32(3)),
        (57, ParsedOp::BitAnd),
        (58, ParsedOp::GetIndexOnObject),
        (59, ParsedOp::BitXor),
        (60, ParsedOp::SetIndexOnObject),
        (61, ParsedOp::Pop),
        (62, ParsedOp::LoadLocal(5)),
        (65, ParsedOp::ResetLocalCellNop),
        (68, ParsedOp::StoreLocal(5)),
        (71, ParsedOp::LoadLocal(5)),
        (74, ParsedOp::ToNumeric),
        (75, ParsedOp::Dup),
        (76, ParsedOp::StoreLocal(6)),
        (79, ParsedOp::Inc),
        (80, ParsedOp::StoreLocal(7)),
        (83, ParsedOp::LoadLocal(7)),
        (86, ParsedOp::StoreLocal(5)),
        (89, ParsedOp::LoadLocal(6)),
        (92, ParsedOp::Pop),
        (93, ParsedOp::Jump(17)),
        (98, ParsedOp::ReturnUndef),
    ];
    let specs = [
        TypedArrayKindSpec {
            receiver_slot: 0,
            kind: 6,
        },
        TypedArrayKindSpec {
            receiver_slot: 1,
            kind: 6,
        },
        TypedArrayKindSpec {
            receiver_slot: 2,
            kind: 6,
        },
    ];

    assert_eq!(
        byte_mask_source_output_candidate(&parsed, &specs),
        Some(ByteMaskSourceOutputCandidate {
            source_slot: 0,
            mask_slot: 1,
            output_slot: 2,
            offset_slot: 3,
            index_slot: 5,
            setindex_site_index: 23,
            setindex_pc: 60,
            source_read_site_index: 16,
            mask_read_site_index: 21,
            offset_add_site_index: 13,
            masked_index_site_index: 20,
            xor_site_index: 22,
        })
    );
    let source_output = byte_mask_source_output_candidate(&parsed, &specs);
    assert_eq!(
        byte_mask_source_output_span_bound_candidate(&parsed, source_output.as_ref()),
        Some(ByteMaskSourceOutputSpanBoundCandidate {
            source_slot: 0,
            mask_slot: 1,
            output_slot: 2,
            offset_slot: 3,
            index_slot: 5,
            length_slot: 4,
            loop_bound_site_index: 6,
            loop_bound_pc: 17,
            setindex_site_index: 23,
            source_span_bound: true,
            output_offset_span_bound: true,
            mask_four_bound: true,
            committed_store_deopt_safe: true,
        })
    );
    assert!(
        byte_mask_source_output_span_bound_candidate(&parsed, source_output.as_ref())
            .expect("source/output span-bound candidate should form")
            .generated_execution_ready(),
        "ws::mask source/output shape is recognized and compiler-ready only with the runtime preinvoke boundary that refuses edge spans before generated entry",
    );
}

fn typed_array_nested_reduction_storeback_parsed_fixture() -> Vec<(usize, ParsedOp)> {
    vec![
        (0, ParsedOp::LoadLocal(5)),
        (3, ParsedOp::LoadLocal(1)),
        (6, ParsedOp::Lt),
        (7, ParsedOp::JumpIfFalse(105)),
        (12, ParsedOp::PushI32(0)),
        (17, ParsedOp::InitLocal(6)),
        (20, ParsedOp::LoadLocal(6)),
        (23, ParsedOp::LoadLocal(0)),
        (26, ParsedOp::IcPropertyGet(0)),
        (29, ParsedOp::Lt),
        (30, ParsedOp::JumpIfFalse(78)),
        (35, ParsedOp::LoadLocal(4)),
        (38, ParsedOp::LoadLocal(0)),
        (41, ParsedOp::LoadLocal(6)),
        (44, ParsedOp::GetIndexOnObject),
        (45, ParsedOp::Add),
        (46, ParsedOp::Dup),
        (47, ParsedOp::StoreLocal(4)),
        (50, ParsedOp::Pop),
        (51, ParsedOp::LoadLocal(6)),
        (54, ParsedOp::ToNumeric),
        (55, ParsedOp::Dup),
        (56, ParsedOp::StoreLocal(7)),
        (59, ParsedOp::Inc),
        (60, ParsedOp::StoreLocal(8)),
        (63, ParsedOp::LoadLocal(8)),
        (66, ParsedOp::StoreLocal(6)),
        (69, ParsedOp::LoadLocal(7)),
        (72, ParsedOp::Pop),
        (73, ParsedOp::Jump(20)),
        (78, ParsedOp::LoadLocal(5)),
        (81, ParsedOp::ToNumeric),
        (82, ParsedOp::Dup),
        (83, ParsedOp::StoreLocal(9)),
        (86, ParsedOp::Inc),
        (87, ParsedOp::StoreLocal(10)),
        (90, ParsedOp::LoadLocal(10)),
        (93, ParsedOp::StoreLocal(5)),
        (96, ParsedOp::LoadLocal(9)),
        (99, ParsedOp::Pop),
        (100, ParsedOp::Jump(0)),
        (105, ParsedOp::ReturnUndef),
    ]
}

#[test]
fn direct_object_field_rmw_nonreturn_fresh_object_materialization_lifetime_contract_publishes() {
    let parsed = vec![
        (0, ParsedOp::NewObjectLiteral { capacity: 2 }),
        (1, ParsedOp::Dup),
        (2, ParsedOp::StoreLocal(5)),
        (5, ParsedOp::InitLocal(1)),
        (8, ParsedOp::NewObjectLiteral { capacity: 3 }),
        (9, ParsedOp::Dup),
        (10, ParsedOp::StoreLocal(6)),
        (13, ParsedOp::InitLocal(3)),
        (56, ParsedOp::LoadLocal(1)),
        (59, ParsedOp::GetPropOnObject(66)),
        (62, ParsedOp::Pop),
        (63, ParsedOp::LoadLocal(1)),
        (66, ParsedOp::LoadLocal(2)),
        (69, ParsedOp::PushI32(3)),
        (74, ParsedOp::BitAnd),
        (75, ParsedOp::SetPropOnObject(66)),
        (78, ParsedOp::Pop),
        (79, ParsedOp::LoadLocal(1)),
        (82, ParsedOp::GetPropOnObject(67)),
        (85, ParsedOp::Pop),
        (86, ParsedOp::LoadLocal(1)),
        (89, ParsedOp::PushI32(7)),
        (94, ParsedOp::SetPropOnObject(67)),
        (97, ParsedOp::Pop),
        (200, ParsedOp::LoadLocal(3)),
        (203, ParsedOp::GetPropOnObject(66)),
        (206, ParsedOp::Pop),
        (207, ParsedOp::LoadLocal(3)),
        (210, ParsedOp::LoadLocal(4)),
        (213, ParsedOp::PushI32(1)),
        (218, ParsedOp::BitAnd),
        (219, ParsedOp::SetPropOnObject(66)),
        (222, ParsedOp::Pop),
        (223, ParsedOp::LoadLocal(3)),
        (226, ParsedOp::GetPropOnObject(67)),
        (229, ParsedOp::Pop),
        (230, ParsedOp::LoadLocal(3)),
        (233, ParsedOp::PushI32(3)),
        (238, ParsedOp::SetPropOnObject(67)),
        (241, ParsedOp::Pop),
        (249, ParsedOp::Jump(56)),
    ];
    let segments = vec![DirectObjectFieldRmwSegment {
        first_site: 10,
        last_site: 40,
        first_pc: 56,
        last_pc: 241,
        get_count: 4,
        set_count: 4,
        read_props: vec![66, 67],
        write_props: vec![66, 67],
        write_receiver_slots: vec![1, 3],
        write_value_expression_count: 4,
        has_backward_jump: true,
        ..DirectObjectFieldRmwSegment::default()
    }];
    let slots = mixed_domain_slots(&parsed, &[]);
    let contract =
        direct_object_field_rmw_nonreturn_fresh_object_materialization_local_lifetime_contract(
            &parsed, &segments, &slots, true, false,
        )
        .expect("non-return fresh object RMW should publish local lifetime contract");
    assert_eq!(
        contract.fresh_object_publication_slots,
        vec![(2, 5), (5, 1), (10, 6), (13, 3)]
    );
    assert_eq!(contract.rmw_receiver_slots, vec![1, 3]);
    assert!(contract.object_domain_slots.contains(&1));
    assert!(contract.object_domain_slots.contains(&3));
    assert!(contract.object_domain_slots.contains(&5));
    assert!(contract.object_domain_slots.contains(&6));
    assert!(contract.direct_object_field_rmw_mixed_domain_admission);
    assert!(!contract.entry_object_or_undefined_return);
    assert!(contract.all_rmw_receivers_have_object_domain);
    assert!(contract.fresh_object_locals_available);
    assert!(contract.nonreturn_object_materialization);
    assert!(contract.local_lifetime_contract_publishable);
    assert!(contract.runtime_execution_still_withheld);
}

#[test]
fn getprop_local_update_continuation_contract_classifies_add_and_inc_shapes() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(5)),
        (3, ParsedOp::GetPropOnObject(66)),
        (6, ParsedOp::LoadLocal(0)),
        (9, ParsedOp::Add),
        (10, ParsedOp::StoreLocal(6)),
        (13, ParsedOp::LoadLocal(7)),
        (16, ParsedOp::GetPropOnObject(66)),
        (19, ParsedOp::ToNumeric),
        (20, ParsedOp::Inc),
        (21, ParsedOp::StoreLocal(9)),
    ];
    let deopt_sites = vec![
        crate::deopt::DeoptSite {
            reason: crate::deopt::DeoptReason::RuntimeHelperBailout {
                helper_id: crate::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
            },
            resume_pc: 3,
            live_locals: vec![],
            stack_depth: 0,
            stack_slots: vec![],
        },
        crate::deopt::DeoptSite {
            reason: crate::deopt::DeoptReason::RuntimeHelperBailout {
                helper_id: crate::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
            },
            resume_pc: 16,
            live_locals: vec![],
            stack_depth: 0,
            stack_slots: vec![],
        },
    ];

    let contract =
        direct_object_field_rmw_getprop_local_update_continuation_contract(&parsed, &deopt_sites)
            .expect("expected getprop local-update continuation contract");

    assert_eq!(contract.continuation_count, 2);
    assert_eq!(
        contract.getprop_site_to_receiver_prop,
        vec![(1, 5, 66), (6, 7, 66)]
    );
    assert_eq!(
        contract.getprop_site_to_update_kind,
        vec![(1, "add-local"), (6, "tonumeric-inc")]
    );
    assert_eq!(contract.getprop_site_to_addend_local, vec![(1, 0)]);
    assert_eq!(contract.getprop_site_to_store_local, vec![(1, 6), (6, 9)]);
    assert_eq!(contract.getprop_site_to_deopt_site, vec![(1, 0), (6, 1)]);
    assert_eq!(contract.getprop_site_to_resume_pc, vec![(1, 3), (6, 16)]);
    assert!(contract.requires_getprop_number_site_payload);
    assert!(contract.requires_local_writeback);
}

#[test]
fn getprop_local_update_site_payload_contract_publishes_helper_lanes() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(5)),
        (3, ParsedOp::GetPropOnObject(66)),
        (6, ParsedOp::LoadLocal(0)),
        (9, ParsedOp::Add),
        (10, ParsedOp::StoreLocal(6)),
        (13, ParsedOp::LoadLocal(7)),
        (16, ParsedOp::GetPropOnObject(66)),
        (19, ParsedOp::ToNumeric),
        (20, ParsedOp::Inc),
        (21, ParsedOp::StoreLocal(9)),
    ];
    let deopt_sites = vec![
        crate::deopt::DeoptSite {
            reason: crate::deopt::DeoptReason::RuntimeHelperBailout {
                helper_id: crate::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
            },
            resume_pc: 3,
            live_locals: vec![],
            stack_depth: 0,
            stack_slots: vec![],
        },
        crate::deopt::DeoptSite {
            reason: crate::deopt::DeoptReason::RuntimeHelperBailout {
                helper_id: crate::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
            },
            resume_pc: 16,
            live_locals: vec![],
            stack_depth: 0,
            stack_slots: vec![],
        },
    ];

    let contract =
        direct_object_field_rmw_getprop_local_update_site_payload_contract(&parsed, &deopt_sites)
            .expect("expected getprop local-update site-payload contract");

    assert_eq!(
        contract.helper_name,
        "jit_getprop_number_f64_on_object_with_deopt_site"
    );
    assert_eq!(contract.helper_arg_count, 4);
    assert_eq!(contract.deopt_helper_name, "deopt_trip_with_frame_base");
    assert_eq!(contract.deopt_helper_arg_count, 10);
    assert_eq!(contract.receiver_arg_index, 0);
    assert_eq!(contract.prop_arg_index, 1);
    assert_eq!(contract.site_id_arg_index, 2);
    assert_eq!(contract.frame_base_arg_index, 3);
    assert_eq!(contract.continuation_count, 2);
    assert_eq!(
        contract.getprop_site_to_payload,
        vec![
            (1, 0, 5, 66, 6, "add-local"),
            (6, 1, 7, 66, 9, "tonumeric-inc")
        ]
    );
    assert_eq!(contract.addend_local_payloads, vec![(1, 0)]);
    assert!(contract.requires_numeric_value_writeback);
    assert!(contract.requires_update_arithmetic_lowering);
}

#[test]
fn local_array_indexed_helper_frame_base_payload_contract_names_exact_resume_row() {
    let proofs = vec![
        StableObjectUpvalueIndexedPropertyShapeProof {
            upvalue_slot: u16::MAX,
            object_local_slot: 1,
            getindex_op_index: 10,
            getprop_op_index: 65,
            prop_idx: 69,
            getprop_site_index: 8,
        },
        StableObjectUpvalueIndexedPropertyShapeProof {
            upvalue_slot: 7,
            object_local_slot: 1,
            getindex_op_index: 10,
            getprop_op_index: 14,
            prop_idx: 67,
            getprop_site_index: 0,
        },
    ];
    let deopt_sites = vec![crate::deopt::DeoptSite {
        reason: crate::deopt::DeoptReason::RuntimeHelperBailout {
            helper_id: crate::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
        },
        resume_pc: 65,
        live_locals: vec![
            crate::deopt::DeoptLiveLocal {
                interp_slot: 1,
                jit_location: crate::deopt::JitLocation::StackSlot(0),
            },
            crate::deopt::DeoptLiveLocal {
                interp_slot: 5,
                jit_location: crate::deopt::JitLocation::StackSlot(8),
            },
        ],
        stack_depth: 2,
        stack_slots: vec![],
    }];

    let contracts =
        local_array_indexed_helper_deopt_frame_base_payload_contracts(&proofs, &deopt_sites, &[1]);

    assert_eq!(contracts.len(), 1);
    let contract = &contracts[0];
    assert_eq!(
        contract.next_pipeline,
        "P-LEJIT-GENERIC-MIXED-OBJECT-READ-LOCAL-ARRAY-INDEXED-HELPER-DEOPT-FRAMEBASE-PAYLOAD-2026-09-18"
    );
    assert_eq!(contract.getindex_op_index, 10);
    assert_eq!(contract.getprop_op_index, 65);
    assert_eq!(contract.getprop_site_index, 8);
    assert_eq!(contract.prop_idx, 69);
    assert_eq!(contract.deopt_site_id, 0);
    assert_eq!(contract.resume_pc, 65);
    assert_eq!(contract.live_local_slots, vec![1, 5]);
    assert_eq!(
        contract.frame_base_deopt_plan.helper_name,
        "jit_getindex_obj_on_object_with_deopt_site"
    );
    assert_eq!(contract.frame_base_deopt_plan.helper_arg_count, 4);
    assert_eq!(
        contract.frame_base_deopt_plan.memory_payload_local_slots,
        vec![1, 5]
    );
    assert_eq!(
        contract.frame_base_deopt_plan.f64_bitcast_local_slots,
        vec![1]
    );
    assert_eq!(contract.frame_base_deopt_plan.frame_base_arg_index, 3);
    assert_eq!(contract.site_id_arg_index, 2);
    assert_eq!(contract.frame_base_arg_index, 3);
    assert!(contract.executable_emission_withheld);

    let summary = local_array_indexed_helper_deopt_frame_base_payload_contract_summary(
        &proofs,
        &deopt_sites,
        &[1],
    );
    assert!(
        summary.contains("site_id=0, resume_pc=65, live_locals=[1, 5], f64_bitcast_locals=[1]"),
        "{summary}"
    );
    assert!(
        summary.contains("executable_emission_withheld=true"),
        "{summary}"
    );

    let canary_deopt_sites = vec![crate::deopt::DeoptSite {
        reason: crate::deopt::DeoptReason::RuntimeHelperBailout {
            helper_id: crate::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
        },
        resume_pc: 65,
        live_locals: vec![
            crate::deopt::DeoptLiveLocal {
                interp_slot: 3,
                jit_location: crate::deopt::JitLocation::Register(0),
            },
            crate::deopt::DeoptLiveLocal {
                interp_slot: 4,
                jit_location: crate::deopt::JitLocation::Register(1),
            },
            crate::deopt::DeoptLiveLocal {
                interp_slot: 5,
                jit_location: crate::deopt::JitLocation::Register(2),
            },
            crate::deopt::DeoptLiveLocal {
                interp_slot: 7,
                jit_location: crate::deopt::JitLocation::Register(3),
            },
        ],
        stack_depth: 2,
        stack_slots: vec![],
    }];
    let canary_contracts = local_array_indexed_helper_deopt_frame_base_payload_contracts(
        &proofs,
        &canary_deopt_sites,
        &[3],
    );
    assert_eq!(canary_contracts.len(), 1);
    let canary_contract = &canary_contracts[0];
    assert_eq!(
        canary_contract
            .frame_base_deopt_plan
            .memory_payload_local_slots,
        vec![1, 4, 5, 7]
    );
    assert_eq!(
        canary_contract
            .frame_base_deopt_plan
            .f64_bitcast_local_slots,
        vec![3]
    );
    assert_eq!(canary_contract.frame_base_deopt_plan.frame_prefix_slots, 2);
    assert_eq!(
        local_array_indexed_helper_frame_base_live_local_table(
            &canary_contract.live_local_slots,
            &canary_contract.frame_base_deopt_plan,
            canary_contract.frame_base_deopt_plan.frame_prefix_slots,
        ),
        vec![
            crate::deopt::DeoptLiveLocal {
                interp_slot: 4,
                jit_location: crate::deopt::JitLocation::StackSlot(24),
            },
            crate::deopt::DeoptLiveLocal {
                interp_slot: 5,
                jit_location: crate::deopt::JitLocation::StackSlot(32),
            },
            crate::deopt::DeoptLiveLocal {
                interp_slot: 7,
                jit_location: crate::deopt::JitLocation::StackSlot(40),
            },
        ]
    );
}

#[test]
fn helper67_truthy_chain_payload_contract_classifies_branch_chains() {
    let parsed = vec![
        (4, ParsedOp::PushThis),
        (5, ParsedOp::GetPropOnObject(67)),
        (8, ParsedOp::GetPropTruthyOnObject(68)),
        (18, ParsedOp::JumpIfFalse(163)),
        (154, ParsedOp::StoreLocal(4)),
        (157, ParsedOp::Pop),
        (158, ParsedOp::Jump(73)),
        (163, ParsedOp::PushThis),
        (164, ParsedOp::GetPropOnObject(67)),
        (167, ParsedOp::GetPropTruthyOnObject(68)),
        (170, ParsedOp::JumpIfFalse(225)),
    ];
    let deopt_sites = vec![
        crate::deopt::DeoptSite {
            reason: crate::deopt::DeoptReason::RuntimeHelperBailout { helper_id: 67 },
            resume_pc: 4,
            live_locals: vec![],
            stack_depth: 0,
            stack_slots: vec![],
        },
        crate::deopt::DeoptSite {
            reason: crate::deopt::DeoptReason::RuntimeHelperBailout { helper_id: 67 },
            resume_pc: 163,
            live_locals: vec![],
            stack_depth: 0,
            stack_slots: vec![],
        },
    ];

    let contract = helper67_truthy_chain_payload_contract(&parsed, &deopt_sites)
        .expect("expected helper67 truthy-chain payload contract");

    assert_eq!(contract.chain_count, 2);
    assert_eq!(
        contract.chain_site_to_props,
        vec![(1, 67, 2, 68), (8, 67, 9, 68)]
    );
    assert_eq!(
        contract.chain_site_to_branch,
        vec![(2, 3, 163), (9, 10, 225)]
    );
    assert_eq!(contract.chain_site_to_deopt_site, vec![(1, 0), (8, 1)]);
    assert_eq!(contract.chain_site_to_resume_pc, vec![(1, 4), (8, 163)]);
    assert!(contract.requires_object_payload_transport);
    assert!(contract.requires_truthy_payload_transport);
    assert!(contract.execution_still_withheld);
}

#[test]
fn helper67_truthy_chain_generated_consumer_coverage_maps_existing_lanes() {
    let parsed = vec![
        (4, ParsedOp::PushThis),
        (5, ParsedOp::GetPropOnObject(67)),
        (8, ParsedOp::GetPropTruthyOnObject(68)),
        (18, ParsedOp::JumpIfFalse(163)),
        (154, ParsedOp::StoreLocal(4)),
        (157, ParsedOp::Pop),
        (158, ParsedOp::Jump(73)),
        (163, ParsedOp::PushThis),
        (164, ParsedOp::GetPropOnObject(67)),
        (167, ParsedOp::GetPropTruthyOnObject(68)),
        (170, ParsedOp::JumpIfFalse(225)),
    ];
    let deopt_sites = vec![
        crate::deopt::DeoptSite {
            reason: crate::deopt::DeoptReason::RuntimeHelperBailout { helper_id: 67 },
            resume_pc: 4,
            live_locals: vec![],
            stack_depth: 0,
            stack_slots: vec![],
        },
        crate::deopt::DeoptSite {
            reason: crate::deopt::DeoptReason::RuntimeHelperBailout { helper_id: 67 },
            resume_pc: 163,
            live_locals: vec![],
            stack_depth: 0,
            stack_slots: vec![],
        },
    ];

    let coverage =
        helper67_truthy_chain_generated_consumer_coverage(&parsed, &deopt_sites, 2, &[2, 3], true)
            .expect("expected helper67 generated-consumer coverage");

    assert_eq!(coverage.chain_count, 2);
    assert_eq!(
        coverage.object_getprop_contract_sites,
        vec![(1, 0, 2), (8, 1, 3)]
    );
    assert_eq!(coverage.truthy_consumer_sites, vec![2, 9]);
    assert_eq!(
        coverage.object_helper_name,
        "jit_getprop_object_on_object_with_deopt_site"
    );
    assert_eq!(
        coverage.truthy_helper_name,
        "jit_getprop_truthy_boolean_cell_lookup"
    );
    assert_eq!(
        coverage.object_deopt_helper_name,
        "deopt_trip_with_frame_base"
    );
    assert!(coverage.requires_truthy_cell_publication_evidence);
    assert!(coverage.requires_runtime_hit_miss_census);
}
