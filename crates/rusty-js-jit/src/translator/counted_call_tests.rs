use super::*;

#[test]
fn counted_call_parser_preserves_fused_relational_liveins() {
    use rusty_js_bytecode::{constants::ConstantsPool, op::Op};

    let mut bytecode = vec![Op::LocalRelationalJump as u8];
    bytecode.extend_from_slice(&15_u16.to_le_bytes());
    bytecode.extend_from_slice(&14_u16.to_le_bytes());
    bytecode.push(Op::Lt as u8);
    bytecode.push(Op::JumpIfFalse as u8);
    bytecode.extend_from_slice(&0_i32.to_le_bytes());
    bytecode.push(Op::ReturnUndef as u8);

    let parsed = parse_bytecode(&bytecode, &ConstantsPool::new(), &[])
        .expect("fused relational loop header should parse");
    assert_eq!(
        &parsed[..4],
        [
            (0, ParsedOp::LoadLocal(15)),
            (3, ParsedOp::LoadLocal(14)),
            (6, ParsedOp::Lt),
            (7, ParsedOp::JumpIfFalse(12)),
        ]
    );
}

#[test]
fn counted_call_guarded_float_bound_retains_payload_fact() {
    use super::admission_rewrite::{osr_livein_numeric_consts_for, NbodyAdvanceManyLoopCandidate};
    let candidate = NbodyAdvanceManyLoopCandidate {
        induction_slot: 0,
        bound_slot: 1,
    };
    let domains = [LocalDomain::SafeI64, LocalDomain::NumberF64];
    let parsed = [(0, ParsedOp::LoadLocal(1))];
    clear_osr_livein_numeric_const_hint();
    for (value, admitted) in [
        (1000.0, true),
        (0.0, true),
        (-1.0, true),
        (2.5, false),
        (-0.0, false),
        (f64::NAN, false),
        (f64::INFINITY, false),
        (9_007_199_254_740_992.0, false),
    ] {
        let fact = OsrLiveInNumericConst { slot: 1, value };
        with_osr_livein_numeric_const_hint(&[fact], || {
            assert_eq!(
                nbody_advance_many_admitted_candidate(Some(candidate), Some(&domains)).is_some(),
                admitted
            );
            let facts = osr_livein_numeric_consts_for(&parsed, &[1]);
            assert_eq!(facts.len(), 1, "scalar payload must retain consumed fact");
            assert_eq!(facts[0].value.to_bits(), value.to_bits());
            assert!(osr_livein_numeric_consts_for(
                &[(0, ParsedOp::LoadLocal(1)), (3, ParsedOp::StoreLocal(1))],
                &[1]
            )
            .is_empty());
        });
        assert!(nbody_advance_many_admitted_candidate(Some(candidate), Some(&domains)).is_none());
    }
}

#[test]
fn nbody_fused_bound_fact_admits_only_integral_entry_values() {
    use super::admission_rewrite::NbodyAdvanceManyLoopCandidate;

    let candidate = NbodyAdvanceManyLoopCandidate {
        induction_slot: 15,
        bound_slot: 14,
    };
    let mut domains = vec![LocalDomain::ObjectBits; 16];
    domains[15] = LocalDomain::SafeI64;
    domains[14] = LocalDomain::RawF64;

    for (value, admitted) in [(1500.0, true), (1500.5, false), (-0.0, false)] {
        with_osr_livein_numeric_const_hint(&[OsrLiveInNumericConst { slot: 14, value }], || {
            assert_eq!(
                nbody_advance_many_admitted_candidate(Some(candidate), Some(&domains)).is_some(),
                admitted,
                "slot14={value:?} must preserve the Nbody bound-domain gate"
            );
        });
    }
}

#[test]
fn counted_call_numeric_fact_scope_restores_after_unwind() {
    use super::compile_context::osr_livein_numeric_const_hint;
    clear_osr_livein_numeric_const_hint();
    with_osr_livein_numeric_const_hint(
        &[OsrLiveInNumericConst {
            slot: 1,
            value: 7.0,
        }],
        || {
            let result = std::panic::catch_unwind(|| {
                with_osr_livein_numeric_const_hint(
                    &[OsrLiveInNumericConst {
                        slot: 1,
                        value: 9.0,
                    }],
                    || {
                        assert_eq!(osr_livein_numeric_const_hint(1), Some(9.0));
                        panic!("scope restoration witness");
                    },
                );
            });
            assert!(result.is_err());
            assert_eq!(osr_livein_numeric_const_hint(1), Some(7.0));
        },
    );
    assert_eq!(osr_livein_numeric_const_hint(1), None);
}

#[test]
fn counted_call_batch_requires_integral_bound_domain() {
    use super::admission_rewrite::NbodyAdvanceManyLoopCandidate;
    let candidate = NbodyAdvanceManyLoopCandidate {
        induction_slot: 1,
        bound_slot: 3,
    };
    let mut domains = vec![LocalDomain::ObjectBits; 4];
    domains[1] = LocalDomain::SafeI64;
    domains[3] = LocalDomain::SafeI64;
    assert!(nbody_advance_many_admitted_candidate(Some(candidate), Some(&domains)).is_some());
    for domain in [
        LocalDomain::NumberF64,
        LocalDomain::RawF64,
        LocalDomain::BooleanI64,
        LocalDomain::ObjectBits,
    ] {
        domains[3] = domain;
        assert!(
            nbody_advance_many_admitted_candidate(Some(candidate), Some(&domains)).is_none(),
            "bound domain {domain:?} does not prove exact integer trip count"
        );
    }
    domains[3] = LocalDomain::SafeI64;
    domains[1] = LocalDomain::NumberF64;
    assert!(nbody_advance_many_admitted_candidate(Some(candidate), Some(&domains)).is_none());
    assert!(nbody_advance_many_admitted_candidate(Some(candidate), Some(&domains[..2])).is_none());
    assert!(nbody_advance_many_admitted_candidate(Some(candidate), None).is_none());
}

#[test]
fn call_direct2_value_store_dead_suffix_fuses_at_call_site() {
    let mut parsed = vec![
        (3652, ParsedOp::LoadLocal(129)),
        (3655, ParsedOp::PushI32(1)),
        (3660, ParsedOp::PushI32(1)),
        (
            3661,
            ParsedOp::CallDirect {
                arity: 2,
                callee_slot: 227,
            },
        ),
        (3663, ParsedOp::Dup),
        (
            3664,
            ParsedOp::CallDirect2ValueStoreDead {
                callee_slot: 227,
                upvalue_slot: 14,
                resume_pc: 3668,
            },
        ),
        (
            3668,
            ParsedOp::CapturedUpvalueNot {
                upvalue_slot: 14,
                resume_pc: 3672,
            },
        ),
    ];

    rewrite_call_direct2_value_store_dead_publication_suffix(&mut parsed);

    assert!(parsed.iter().any(|entry| matches!(
        entry,
        (
            3661,
            ParsedOp::CallDirect2ValueStoreDead {
                callee_slot: 227,
                upvalue_slot: 14,
                resume_pc: 3668
            }
        )
    )));
    assert!(
        !parsed.iter().any(|entry| matches!(
            entry,
            (3663, ParsedOp::Dup)
                | (3664, ParsedOp::CallDirect2ValueStoreDead { .. })
                | (3661, ParsedOp::CallDirect { .. })
        )),
        "arity-2 value-store suffix should be fused at the call site: {parsed:?}"
    );
}

#[test]
fn call_direct1_value_store_dead_suffix_fuses_at_call_site() {
    let mut parsed = vec![
        (3864, ParsedOp::LoadLocal(134)),
        (3867, ParsedOp::PushI32(2)),
        (
            3872,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 229,
            },
        ),
        (3874, ParsedOp::Dup),
        (
            3875,
            ParsedOp::CallDirect1ValueStoreDead {
                callee_slot: 229,
                upvalue_slot: 14,
                resume_pc: 3879,
            },
        ),
        (3879, ParsedOp::ReturnUndef),
    ];

    rewrite_call_direct1_value_store_dead_publication_suffix(&mut parsed);

    assert!(parsed.iter().any(|entry| matches!(
        entry,
        (
            3872,
            ParsedOp::CallDirect1ValueStoreDead {
                callee_slot: 229,
                upvalue_slot: 14,
                resume_pc: 3879
            }
        )
    )));
    assert!(
        !parsed.iter().any(|entry| matches!(
            entry,
            (3874, ParsedOp::Dup)
                | (3875, ParsedOp::CallDirect1ValueStoreDead { .. })
                | (3872, ParsedOp::CallDirect { .. })
        )),
        "arity-1 value-store suffix should be fused at the call site: {parsed:?}"
    );
}

#[test]
fn call_direct3_value_store_dead_suffix_fuses_at_call_site() {
    let mut parsed = vec![
        (4275, ParsedOp::LoadLocal(144)),
        (4278, ParsedOp::LoadLocal(211)),
        (4281, ParsedOp::LoadLocal(203)),
        (4284, ParsedOp::LoadLocal(225)),
        (
            4293,
            ParsedOp::CallDirect {
                arity: 3,
                callee_slot: 231,
            },
        ),
        (4295, ParsedOp::Dup),
        (
            4296,
            ParsedOp::ValueStoreDead {
                upvalue_slot: 203,
                resume_pc: 4300,
            },
        ),
        (4300, ParsedOp::PushI32(1)),
    ];

    rewrite_call_direct3_value_store_dead_publication_suffix(&mut parsed);

    assert!(parsed.iter().any(|entry| matches!(
        entry,
        (
            4293,
            ParsedOp::CallDirect3ValueStoreDead {
                callee_slot: 231,
                upvalue_slot: 203,
                resume_pc: 4300
            }
        )
    )));
    assert!(
        !parsed.iter().any(|entry| matches!(
            entry,
            (4295, ParsedOp::Dup)
                | (4296, ParsedOp::ValueStoreDead { .. })
                | (4293, ParsedOp::CallDirect { .. })
        )),
        "arity-3 value-store suffix should be fused at the call site: {parsed:?}"
    );
}

#[test]
fn call_direct3_numret_store_local_dead_suffix_fuses_at_call_site() {
    let mut parsed = vec![
        (4275, ParsedOp::LoadLocal(144)),
        (4278, ParsedOp::LoadLocal(211)),
        (4281, ParsedOp::LoadLocal(203)),
        (4284, ParsedOp::LoadLocal(225)),
        (
            4293,
            ParsedOp::CallDirect {
                arity: 3,
                callee_slot: 231,
            },
        ),
        (4295, ParsedOp::Dup),
        (4296, ParsedOp::StoreLocal(203)),
        (4299, ParsedOp::Pop),
        (4300, ParsedOp::PushI32(1)),
    ];

    rewrite_call_direct3_numret_store_local_dead_publication_suffix(&mut parsed);

    assert!(parsed.iter().any(|entry| matches!(
        entry,
        (
            4293,
            ParsedOp::CallDirect3NumRetStoreLocalDead {
                callee_slot: 231,
                local_slot: 203,
                resume_pc: 4300
            }
        )
    )));
    assert!(
        !parsed.iter().any(|entry| matches!(
            entry,
            (4295, ParsedOp::Dup)
                | (4296, ParsedOp::StoreLocal(203))
                | (4299, ParsedOp::Pop)
                | (4293, ParsedOp::CallDirect { .. })
        )),
        "arity-3 numeric-return local-store suffix should be fused at the call site: {parsed:?}"
    );
}

#[test]
fn call_direct_pop_side_effect_admits_object_prop_arg_void_call() {
    let site = CallDirectPopSideEffectSite {
        pc: 3401,
        arity: 1,
        callee_slot: 225,
        callee_origin: Origin::Local(225),
        arg_origins: vec![Origin::ObjectProperty {
            receiver_slot: Some(226),
            prop_idx: 67,
        }],
        arg_local_slots: vec![None],
    };
    let mut domains = vec![LocalDomain::RawF64; 227];
    domains[225] = LocalDomain::ObjectBits;
    domains[226] = LocalDomain::ObjectBits;

    assert!(call_direct_pop_side_effect_void_contract_ready(
        &site,
        Some(&domains),
        0,
        0,
        None,
        &std::collections::HashSet::new()
    ));
}

#[test]
fn counted_call_direct_pop_loop_candidate_is_structural_not_pc21() {
    let parsed = vec![
        (100, ParsedOp::LoadLocal(7)),
        (103, ParsedOp::LoadLocal(9)),
        (106, ParsedOp::Lt),
        (107, ParsedOp::JumpIfFalse(180)),
        (112, ParsedOp::LoadLocal(4)),
        (115, ParsedOp::LoadLocal(5)),
        (118, ParsedOp::PushConst(0.02)),
        (
            121,
            ParsedOp::CallDirect {
                arity: 2,
                callee_slot: 4,
            },
        ),
        (123, ParsedOp::Pop),
        (124, ParsedOp::LoadLocal(7)),
        (127, ParsedOp::ResetLocalCellNop),
        (128, ParsedOp::StoreLocal(7)),
        (131, ParsedOp::LoadLocal(7)),
        (136, ParsedOp::ToNumeric),
        (137, ParsedOp::Dup),
        (138, ParsedOp::StoreLocal(10)),
        (141, ParsedOp::Inc),
        (142, ParsedOp::StoreLocal(11)),
        (145, ParsedOp::LoadLocal(11)),
        (148, ParsedOp::StoreLocal(7)),
        (151, ParsedOp::LoadLocal(10)),
        (154, ParsedOp::Pop),
        (155, ParsedOp::Jump(100)),
        (180, ParsedOp::ReturnUndef),
    ];

    let candidate = counted_call_direct_pop_loop_candidate(&parsed, 121)
        .expect("renumbered counted CallDirect;Pop loop should be detected");

    assert_eq!(
        candidate,
        CountedCallDirectPopLoopCandidate {
            loop_head_pc: 100,
            induction_slot: 7,
            bound_slot: 9,
            call_pc: 121,
            call_arity: 2,
        }
    );
    assert_eq!(
        nbody_advance_many_loop_candidate(&parsed, 121),
        Some(NbodyAdvanceManyLoopCandidate {
            induction_slot: 7,
            bound_slot: 9
        }),
        "structural witness now admits the pc-independent counted-call helper by default"
    );

    for target in [103, 121, 180, 999] {
        let mut altered = parsed.clone();
        altered[22].1 = ParsedOp::Jump(target);
        assert!(
            counted_call_direct_pop_loop_candidate(&altered, 121).is_none(),
            "backedge to {target} does not repeat the admitted loop header"
        );
    }
    for target in [100, 121, 155, 999] {
        let mut altered = parsed.clone();
        altered[3].1 = ParsedOp::JumpIfFalse(target);
        assert!(
            counted_call_direct_pop_loop_candidate(&altered, 121).is_none(),
            "exit to {target} does not reach the admitted continuation"
        );
    }
    let mut extra_effect = parsed.clone();
    extra_effect.splice(
        4..4,
        [(110, ParsedOp::PushI32(2)), (111, ParsedOp::StoreLocal(9))],
    );
    assert!(
        counted_call_direct_pop_loop_candidate(&extra_effect, 121).is_none(),
        "batching must not erase a bound write before the call"
    );
    for slot in [7, 9, 10, 11] {
        let mut aliased = parsed.clone();
        aliased[5].1 = ParsedOp::LoadLocal(slot);
        assert_eq!(
            counted_call_direct_pop_loop_candidate(&aliased, 121).is_some(),
            slot == 9,
            "only the readonly bound can be reused as an argument: slot {slot}"
        );
    }
    for slot in [7, 10, 11] {
        let mut aliased = parsed.clone();
        aliased[4].1 = ParsedOp::LoadLocal(slot);
        aliased[7].1 = ParsedOp::CallDirect {
            arity: 2,
            callee_slot: slot,
        };
        assert!(
            counted_call_direct_pop_loop_candidate(&aliased, 121).is_none(),
            "callee slot {slot} is overwritten by the increment suffix"
        );
    }
    let mut bound_alias = parsed.clone();
    bound_alias[1].1 = ParsedOp::LoadLocal(10);
    assert!(
        counted_call_direct_pop_loop_candidate(&bound_alias, 121).is_none(),
        "bound must not alias an increment temporary"
    );
}

#[test]
fn counted_call_direct_pop_loop_candidate_admits_no_resetlocal_suffix() {
    let parsed = vec![
        (0, ParsedOp::PushI32(0)),
        (5, ParsedOp::InitLocal(3)),
        (8, ParsedOp::LoadLocal(3)),
        (11, ParsedOp::LoadLocal(2)),
        (14, ParsedOp::Lt),
        (15, ParsedOp::JumpIfFalse(59)),
        (20, ParsedOp::LoadLocal(0)),
        (23, ParsedOp::LoadLocal(1)),
        (26, ParsedOp::PushConst(0.02)),
        (
            29,
            ParsedOp::CallDirect {
                arity: 2,
                callee_slot: 0,
            },
        ),
        (31, ParsedOp::Pop),
        (32, ParsedOp::LoadLocal(3)),
        (35, ParsedOp::ToNumeric),
        (36, ParsedOp::Dup),
        (37, ParsedOp::StoreLocal(4)),
        (40, ParsedOp::Inc),
        (41, ParsedOp::StoreLocal(5)),
        (44, ParsedOp::LoadLocal(5)),
        (47, ParsedOp::StoreLocal(3)),
        (50, ParsedOp::LoadLocal(4)),
        (53, ParsedOp::Pop),
        (54, ParsedOp::Jump(8)),
        (59, ParsedOp::ReturnUndef),
    ];

    let candidate = counted_call_direct_pop_loop_candidate(&parsed, 29)
        .expect("simulate-shaped counted CallDirect;Pop loop should be detected");

    assert_eq!(
        candidate,
        CountedCallDirectPopLoopCandidate {
            loop_head_pc: 8,
            induction_slot: 3,
            bound_slot: 2,
            call_pc: 29,
            call_arity: 2,
        }
    );
    assert_eq!(
        nbody_advance_many_pc_independent_loop_candidate(&parsed, 29),
        Some(NbodyAdvanceManyLoopCandidate {
            induction_slot: 3,
            bound_slot: 2
        })
    );
    assert_eq!(
        nbody_advance_many_loop_candidate(&parsed, 29),
        Some(NbodyAdvanceManyLoopCandidate {
            induction_slot: 3,
            bound_slot: 2
        }),
        "release-default execution admits the pc-independent counted-call helper"
    );
    assert_eq!(
        nbody_advance_many_loop_candidate_with_pc_independent_gate(&parsed, 29, false),
        None,
        "the explicit default-disable gate still refuses execution"
    );
}

#[test]
fn counted_call_direct_pop_loop_candidate_admits_fused_induction_suffix() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(15)),
        (3, ParsedOp::LoadLocal(14)),
        (6, ParsedOp::Lt),
        (7, ParsedOp::JumpIfFalse(41)),
        (12, ParsedOp::LoadLocal(10)),
        (15, ParsedOp::LoadLocal(12)),
        (18, ParsedOp::PushConst(0.01)),
        (
            21,
            ParsedOp::CallDirect {
                arity: 2,
                callee_slot: 10,
            },
        ),
        (23, ParsedOp::Pop),
        (24, ParsedOp::LoadLocal(15)),
        (27, ParsedOp::ResetLocalCellNop),
        (30, ParsedOp::StoreLocal(15)),
        (33, ParsedOp::LoadLocal(15)),
        (36, ParsedOp::Inc),
        (36, ParsedOp::StoreLocal(15)),
        (36, ParsedOp::Jump(0)),
        (41, ParsedOp::ReturnUndef),
    ];

    assert_eq!(
        counted_call_direct_pop_loop_candidate(&parsed, 21),
        Some(CountedCallDirectPopLoopCandidate {
            loop_head_pc: 0,
            induction_slot: 15,
            bound_slot: 14,
            call_pc: 21,
            call_arity: 2,
        })
    );

    let mut wrong_store = parsed.clone();
    wrong_store[14].1 = ParsedOp::StoreLocal(14);
    assert!(
        counted_call_direct_pop_loop_candidate(&wrong_store, 21).is_none(),
        "the fused suffix must update the induction slot"
    );
}

#[test]
fn nbody_fused_induction_suffix_reaches_prefix_deopt_contract() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(15)),
        (3, ParsedOp::LoadLocal(14)),
        (6, ParsedOp::Lt),
        (7, ParsedOp::JumpIfFalse(41)),
        (12, ParsedOp::LoadLocal(10)),
        (15, ParsedOp::LoadLocal(12)),
        (18, ParsedOp::PushConst(0.01)),
        (
            21,
            ParsedOp::CallDirect {
                arity: 2,
                callee_slot: 10,
            },
        ),
        (23, ParsedOp::Pop),
        (24, ParsedOp::LoadLocal(15)),
        (27, ParsedOp::ResetLocalCellNop),
        (30, ParsedOp::StoreLocal(15)),
        (33, ParsedOp::LoadLocal(15)),
        (36, ParsedOp::Inc),
        (36, ParsedOp::StoreLocal(15)),
        (36, ParsedOp::Jump(0)),
        (41, ParsedOp::ReturnUndef),
    ];
    let site = direct_call_pop_side_effect_sites(&parsed)
        .into_iter()
        .find(|site| site.pc == 21)
        .expect("current Nbody call should be a CallDirect;Pop side-effect site");
    let mut domains = vec![LocalDomain::RawF64; 16];
    domains[10] = LocalDomain::ObjectBits;
    domains[12] = LocalDomain::ObjectBits;
    domains[14] = LocalDomain::NumberF64;
    domains[15] = LocalDomain::SafeI64;
    let status = CountedCallRegionHelperStatusCarrier::encode_failure(
        CountedCallRegionFailurePhase::PrefixCommittedBeforeNextIteration,
        1,
    )
    .expect("one committed iteration should fit the carrier");

    with_osr_livein_numeric_const_hint(
        &[OsrLiveInNumericConst {
            slot: 14,
            value: 1500.0,
        }],
        || {
            let contract = counted_call_region_typed_deopt_reason_emitter_contract(
                &parsed,
                21,
                &site,
                Some(&domains),
                status.raw,
            )
            .expect("current Nbody shape should name a typed prefix deopt contract");
            assert_eq!(contract.resume_pc, 0);
            assert_eq!(contract.stack_depth, 0);
            assert_eq!(contract.live_induction_slot, 15);
            assert_eq!(
                contract.reason,
                crate::deopt::DeoptReason::CountedCallRegionSideEffectPrefixBailout {
                    call_pc: 21,
                    loop_head_pc: 0,
                    induction_slot: 15,
                    committed_prefix_count: 1,
                }
            );
        },
    );
}

#[test]
fn nbody_fused_induction_suffix_emitter_trips_exact_payload() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(15)),
        (3, ParsedOp::LoadLocal(14)),
        (6, ParsedOp::Lt),
        (7, ParsedOp::JumpIfFalse(41)),
        (12, ParsedOp::LoadLocal(10)),
        (15, ParsedOp::LoadLocal(12)),
        (18, ParsedOp::PushConst(0.01)),
        (
            21,
            ParsedOp::CallDirect {
                arity: 2,
                callee_slot: 10,
            },
        ),
        (23, ParsedOp::Pop),
        (24, ParsedOp::LoadLocal(15)),
        (27, ParsedOp::ResetLocalCellNop),
        (30, ParsedOp::StoreLocal(15)),
        (33, ParsedOp::LoadLocal(15)),
        (36, ParsedOp::Inc),
        (36, ParsedOp::StoreLocal(15)),
        (36, ParsedOp::Jump(0)),
        (41, ParsedOp::ReturnUndef),
    ];
    let site = direct_call_pop_side_effect_sites(&parsed)
        .into_iter()
        .find(|site| site.pc == 21)
        .expect("current Nbody call should be a CallDirect;Pop side-effect site");
    let mut domains = vec![LocalDomain::RawF64; 16];
    domains[10] = LocalDomain::ObjectBits;
    domains[12] = LocalDomain::ObjectBits;
    domains[14] = LocalDomain::NumberF64;
    domains[15] = LocalDomain::SafeI64;
    let status = CountedCallRegionHelperStatusCarrier::encode_failure(
        CountedCallRegionFailurePhase::PrefixCommittedBeforeNextIteration,
        1,
    )
    .expect("one committed iteration should fit the carrier");

    with_osr_livein_numeric_const_hint(
        &[OsrLiveInNumericConst {
            slot: 14,
            value: 1500.0,
        }],
        || {
            let payload = counted_call_region_static_reason_dynamic_payload_sidecar_contract(
                &parsed,
                21,
                &site,
                Some(&domains),
                status.raw,
            )
            .expect("current Nbody shape should produce an emitter payload");
            let fixture = compile_counted_call_region_emitter_fixture_with_payload(payload)
                .expect("current Nbody payload should compile in the generated status consumer");
            crate::deopt::set_current_deopt_sites(&fixture.deopt_sites);
            crate::deopt::take_last_deopt();

            assert_eq!((fixture.func)(1000, 0), 7.0);
            assert!(
                crate::deopt::take_last_deopt().is_none(),
                "an ok status must not trip the generated Nbody branch"
            );
            assert_eq!((fixture.func)(1000, status.raw), 0.0);
            let trip = crate::deopt::take_last_deopt()
                .expect("the Nbody tagged failure should trip the generated branch");
            assert_eq!(
                trip.reason,
                crate::deopt::DeoptReason::CountedCallRegionSideEffectPrefixBailout {
                    call_pc: 21,
                    loop_head_pc: 0,
                    induction_slot: 15,
                    committed_prefix_count: 1,
                }
            );
            assert_eq!(trip.resume_pc, 0);
            assert_eq!(trip.local_values, vec![(15, 1001)]);
            assert!(trip.stack_values.is_empty());
            crate::deopt::set_current_deopt_sites(&crate::deopt::DeoptSiteTable::new());
        },
    );
}

#[test]
fn counted_call_region_side_effect_boundary_contract_requires_prefix_resume() {
    let parsed = vec![
        (100, ParsedOp::LoadLocal(7)),
        (103, ParsedOp::LoadLocal(9)),
        (106, ParsedOp::Lt),
        (107, ParsedOp::JumpIfFalse(180)),
        (112, ParsedOp::LoadLocal(4)),
        (115, ParsedOp::LoadLocal(5)),
        (118, ParsedOp::PushConst(0.02)),
        (
            121,
            ParsedOp::CallDirect {
                arity: 2,
                callee_slot: 4,
            },
        ),
        (123, ParsedOp::Pop),
        (124, ParsedOp::LoadLocal(7)),
        (127, ParsedOp::ResetLocalCellNop),
        (128, ParsedOp::StoreLocal(7)),
        (131, ParsedOp::LoadLocal(7)),
        (136, ParsedOp::ToNumeric),
        (137, ParsedOp::Dup),
        (138, ParsedOp::StoreLocal(10)),
        (141, ParsedOp::Inc),
        (142, ParsedOp::StoreLocal(11)),
        (145, ParsedOp::LoadLocal(11)),
        (148, ParsedOp::StoreLocal(7)),
        (151, ParsedOp::LoadLocal(10)),
        (154, ParsedOp::Pop),
        (155, ParsedOp::Jump(100)),
        (180, ParsedOp::ReturnUndef),
    ];
    let site = direct_call_pop_side_effect_sites(&parsed)
        .into_iter()
        .find(|site| site.pc == 121)
        .expect("counted region call should be classified as side-effect CallDirect;Pop");
    let mut domains = vec![LocalDomain::RawF64; 12];
    domains[4] = LocalDomain::ObjectBits;
    domains[5] = LocalDomain::ObjectBits;
    domains[7] = LocalDomain::SafeI64;
    domains[9] = LocalDomain::SafeI64;

    let contract =
        counted_call_region_side_effect_boundary_contract(&parsed, 121, &site, Some(&domains))
            .expect("structural counted side-effect region should name its boundary contract");

    assert_eq!(contract.callee_slot, 4);
    assert_eq!(contract.arg_local_slots, vec![Some(5), None]);
    assert_eq!(contract.repeat_count_source, "bound-minus-induction");
    assert_eq!(
        contract.helper_abi,
        "future-status-plus-prefix-count-or-prevalidated-all-or-none"
    );
    assert_eq!(
        contract.deopt_requirement,
        "resume-after-committed-prefix-without-replaying-side-effects"
    );
    assert_eq!(
        contract.first_missing,
        "counted-call-region-prefix-commit-resume-payload"
    );
    assert_eq!(
        contract.action,
        "refuse-execution-until-prefix-count-or-all-prevalidation-contract"
    );
}

#[test]
fn counted_call_region_prefix_resume_payload_names_loop_head_state() {
    let parsed = vec![
        (100, ParsedOp::LoadLocal(7)),
        (103, ParsedOp::LoadLocal(9)),
        (106, ParsedOp::Lt),
        (107, ParsedOp::JumpIfFalse(180)),
        (112, ParsedOp::LoadLocal(4)),
        (115, ParsedOp::LoadLocal(5)),
        (118, ParsedOp::PushConst(0.02)),
        (
            121,
            ParsedOp::CallDirect {
                arity: 2,
                callee_slot: 4,
            },
        ),
        (123, ParsedOp::Pop),
        (124, ParsedOp::LoadLocal(7)),
        (127, ParsedOp::ResetLocalCellNop),
        (128, ParsedOp::StoreLocal(7)),
        (131, ParsedOp::LoadLocal(7)),
        (136, ParsedOp::ToNumeric),
        (137, ParsedOp::Dup),
        (138, ParsedOp::StoreLocal(10)),
        (141, ParsedOp::Inc),
        (142, ParsedOp::StoreLocal(11)),
        (145, ParsedOp::LoadLocal(11)),
        (148, ParsedOp::StoreLocal(7)),
        (151, ParsedOp::LoadLocal(10)),
        (154, ParsedOp::Pop),
        (155, ParsedOp::Jump(100)),
        (180, ParsedOp::ReturnUndef),
    ];
    let site = direct_call_pop_side_effect_sites(&parsed)
        .into_iter()
        .find(|site| site.pc == 121)
        .expect("counted region call should be classified as side-effect CallDirect;Pop");
    let mut domains = vec![LocalDomain::RawF64; 12];
    domains[4] = LocalDomain::ObjectBits;
    domains[5] = LocalDomain::ObjectBits;
    domains[7] = LocalDomain::SafeI64;
    domains[9] = LocalDomain::SafeI64;

    let payload =
        counted_call_region_prefix_resume_payload_contract(&parsed, 121, &site, Some(&domains))
            .expect("prefix resume payload contract should be expressible");

    assert_eq!(payload.loop_head_pc, 100);
    assert_eq!(payload.resume_pc, 100);
    assert_eq!(payload.helper_status_carrier, "tagged-i64-status-carrier");
    assert_eq!(
        payload.accepted_failure_phases,
        vec![
            CountedCallRegionFailurePhase::FailBeforeAnyCommit,
            CountedCallRegionFailurePhase::PrefixCommittedBeforeNextIteration,
        ]
    );
    assert_eq!(payload.resume_induction_slot, 7);
    assert_eq!(
        payload.resume_induction_value,
        "initial-induction-plus-committed-prefix-count"
    );
    assert_eq!(payload.operand_stack_at_resume, "empty-loop-head-stack");
    assert_eq!(
        payload.side_effect_idempotence,
        "resume-at-loop-head-after-prefix-with-updated-induction-never-replays-committed-calls"
    );
    assert_eq!(
        payload.first_missing,
        "counted-call-region-prefix-resume-payload-carrier"
    );
}

#[test]
fn counted_call_region_prefix_resume_payload_uses_structural_loop_head_after_prelude() {
    let parsed = vec![
        (0, ParsedOp::PushI32(0)),
        (5, ParsedOp::InitLocal(3)),
        (8, ParsedOp::LoadLocal(3)),
        (11, ParsedOp::LoadLocal(2)),
        (14, ParsedOp::Lt),
        (15, ParsedOp::JumpIfFalse(59)),
        (20, ParsedOp::LoadLocal(0)),
        (23, ParsedOp::LoadLocal(1)),
        (26, ParsedOp::PushConst(0.02)),
        (
            29,
            ParsedOp::CallDirect {
                arity: 2,
                callee_slot: 0,
            },
        ),
        (31, ParsedOp::Pop),
        (32, ParsedOp::LoadLocal(3)),
        (35, ParsedOp::ToNumeric),
        (36, ParsedOp::Dup),
        (37, ParsedOp::StoreLocal(4)),
        (40, ParsedOp::Inc),
        (41, ParsedOp::StoreLocal(5)),
        (44, ParsedOp::LoadLocal(5)),
        (47, ParsedOp::StoreLocal(3)),
        (50, ParsedOp::LoadLocal(4)),
        (53, ParsedOp::Pop),
        (54, ParsedOp::Jump(8)),
        (59, ParsedOp::ReturnUndef),
    ];
    let site = direct_call_pop_side_effect_sites(&parsed)
        .into_iter()
        .find(|site| site.pc == 29)
        .expect("simulate-shaped counted region call should be classified");
    let mut domains = vec![LocalDomain::RawF64; 6];
    domains[0] = LocalDomain::ObjectBits;
    domains[1] = LocalDomain::ObjectBits;
    domains[2] = LocalDomain::RawF64;
    domains[3] = LocalDomain::SafeI64;

    let payload =
        counted_call_region_prefix_resume_payload_contract(&parsed, 29, &site, Some(&domains))
            .expect("simulate-shaped counted region should name prefix resume payload");

    assert_eq!(payload.loop_head_pc, 8);
    assert_eq!(payload.resume_pc, 8);
    assert_eq!(payload.resume_induction_slot, 3);
    assert_eq!(
        payload.resume_induction_value,
        "initial-induction-plus-committed-prefix-count"
    );
}

#[test]
fn counted_call_region_helper_status_carrier_decodes_prefix_failures() {
    let ok = CountedCallRegionHelperStatusCarrier::decode(0).expect("zero is ok status");
    assert!(ok.ok);
    assert_eq!(ok.committed_prefix_count, 0);
    assert_eq!(ok.failure_phase, None);

    let failed = CountedCallRegionHelperStatusCarrier::encode_failure(
        CountedCallRegionFailurePhase::PrefixCommittedBeforeNextIteration,
        17,
    )
    .expect("small committed prefix should fit carrier");
    assert!(!failed.ok);
    assert_eq!(failed.committed_prefix_count, 17);
    assert_eq!(
        failed.failure_phase,
        Some(CountedCallRegionFailurePhase::PrefixCommittedBeforeNextIteration)
    );
    assert_eq!(
        CountedCallRegionHelperStatusCarrier::decode(failed.raw),
        Some(failed)
    );
    assert_eq!(
        crate::deopt::encode_counted_call_region_failure(
            crate::deopt::COUNTED_CALL_REGION_PREFIX_COMMITTED_BEFORE_NEXT_ITERATION,
            17,
        ),
        Some(failed.raw),
        "shared deopt carrier encoder and translator carrier must agree"
    );

    assert_eq!(CountedCallRegionHelperStatusCarrier::decode(-1), None);
    assert_eq!(
        CountedCallRegionHelperStatusCarrier::encode_failure(
            CountedCallRegionFailurePhase::FailBeforeAnyCommit,
            -1,
        ),
        None
    );
}

#[test]
fn counted_call_region_generated_deopt_consumer_refuses_legacy_negative_status() {
    let parsed = vec![
        (100, ParsedOp::LoadLocal(7)),
        (103, ParsedOp::LoadLocal(9)),
        (106, ParsedOp::Lt),
        (107, ParsedOp::JumpIfFalse(180)),
        (112, ParsedOp::LoadLocal(4)),
        (115, ParsedOp::LoadLocal(5)),
        (118, ParsedOp::PushConst(0.02)),
        (
            121,
            ParsedOp::CallDirect {
                arity: 2,
                callee_slot: 4,
            },
        ),
        (123, ParsedOp::Pop),
        (124, ParsedOp::LoadLocal(7)),
        (127, ParsedOp::ResetLocalCellNop),
        (128, ParsedOp::StoreLocal(7)),
        (131, ParsedOp::LoadLocal(7)),
        (136, ParsedOp::ToNumeric),
        (137, ParsedOp::Dup),
        (138, ParsedOp::StoreLocal(10)),
        (141, ParsedOp::Inc),
        (142, ParsedOp::StoreLocal(11)),
        (145, ParsedOp::LoadLocal(11)),
        (148, ParsedOp::StoreLocal(7)),
        (151, ParsedOp::LoadLocal(10)),
        (154, ParsedOp::Pop),
        (155, ParsedOp::Jump(100)),
        (180, ParsedOp::ReturnUndef),
    ];
    let site = direct_call_pop_side_effect_sites(&parsed)
        .into_iter()
        .find(|site| site.pc == 121)
        .expect("counted region call should be classified as side-effect CallDirect;Pop");
    let mut domains = vec![LocalDomain::RawF64; 12];
    domains[4] = LocalDomain::ObjectBits;
    domains[5] = LocalDomain::ObjectBits;
    domains[7] = LocalDomain::SafeI64;
    domains[9] = LocalDomain::SafeI64;
    let tagged_failure = CountedCallRegionHelperStatusCarrier::encode_failure(
        CountedCallRegionFailurePhase::PrefixCommittedBeforeNextIteration,
        3,
    )
    .expect("prefix failure should encode");

    let consumer = counted_call_region_generated_deopt_carrier_consumer_contract(
        &parsed,
        121,
        &site,
        Some(&domains),
        tagged_failure.raw,
    )
    .expect("tagged failure carrier should admit a deopt consumer contract");

    assert_eq!(consumer.decoded_status.committed_prefix_count, 3);
    assert_eq!(consumer.deopt_trigger, "tagged-carrier-failure");
    assert_eq!(
        consumer.deopt_reason,
        "CountedCallRegionSideEffectPrefixBailout"
    );
    assert_eq!(
        consumer.local_reconstruction,
        "resume-induction-slot-from-committed-prefix"
    );
    assert_eq!(
        consumer.legacy_status_action,
        "refuse-ambiguous-negative-status"
    );
    assert_eq!(
        consumer.first_missing,
        "counted-call-region-typed-deopt-reason-and-emitter"
    );
    assert!(
        counted_call_region_generated_deopt_carrier_consumer_contract(
            &parsed,
            121,
            &site,
            Some(&domains),
            -1
        )
        .is_none(),
        "legacy negative status must not be consumed as prefix-safe deopt"
    );
}

#[test]
fn counted_call_region_typed_deopt_reason_emitter_names_prefix_bailout_payload() {
    let parsed = vec![
        (100, ParsedOp::LoadLocal(7)),
        (103, ParsedOp::LoadLocal(9)),
        (106, ParsedOp::Lt),
        (107, ParsedOp::JumpIfFalse(180)),
        (112, ParsedOp::LoadLocal(4)),
        (115, ParsedOp::LoadLocal(5)),
        (118, ParsedOp::PushConst(0.02)),
        (
            121,
            ParsedOp::CallDirect {
                arity: 2,
                callee_slot: 4,
            },
        ),
        (123, ParsedOp::Pop),
        (124, ParsedOp::LoadLocal(7)),
        (127, ParsedOp::ResetLocalCellNop),
        (128, ParsedOp::StoreLocal(7)),
        (131, ParsedOp::LoadLocal(7)),
        (136, ParsedOp::ToNumeric),
        (137, ParsedOp::Dup),
        (138, ParsedOp::StoreLocal(10)),
        (141, ParsedOp::Inc),
        (142, ParsedOp::StoreLocal(11)),
        (145, ParsedOp::LoadLocal(11)),
        (148, ParsedOp::StoreLocal(7)),
        (151, ParsedOp::LoadLocal(10)),
        (154, ParsedOp::Pop),
        (155, ParsedOp::Jump(100)),
        (180, ParsedOp::ReturnUndef),
    ];
    let site = direct_call_pop_side_effect_sites(&parsed)
        .into_iter()
        .find(|site| site.pc == 121)
        .expect("counted region call should be classified as side-effect CallDirect;Pop");
    let mut domains = vec![LocalDomain::RawF64; 12];
    domains[4] = LocalDomain::ObjectBits;
    domains[5] = LocalDomain::ObjectBits;
    domains[7] = LocalDomain::SafeI64;
    domains[9] = LocalDomain::SafeI64;
    let tagged_failure = CountedCallRegionHelperStatusCarrier::encode_failure(
        CountedCallRegionFailurePhase::PrefixCommittedBeforeNextIteration,
        3,
    )
    .expect("prefix failure should encode");

    let emitter = counted_call_region_typed_deopt_reason_emitter_contract(
        &parsed,
        121,
        &site,
        Some(&domains),
        tagged_failure.raw,
    )
    .expect("tagged prefix failure should produce typed emitter contract");

    assert_eq!(
        emitter.reason,
        crate::deopt::DeoptReason::CountedCallRegionSideEffectPrefixBailout {
            call_pc: 121,
            loop_head_pc: 100,
            induction_slot: 7,
            committed_prefix_count: 3,
        }
    );
    assert_eq!(emitter.resume_pc, 100);
    assert_eq!(emitter.stack_depth, 0);
    assert_eq!(emitter.live_induction_slot, 7);
    assert_eq!(
        emitter.live_induction_value,
        "initial-induction-plus-committed-prefix-count"
    );
    assert_eq!(
        emitter.first_missing,
        "counted-call-region-deopt-site-lowering-emission"
    );
    assert!(
        counted_call_region_typed_deopt_reason_emitter_contract(
            &parsed,
            121,
            &site,
            Some(&domains),
            0
        )
        .is_none(),
        "success carrier must not emit a deopt reason"
    );
}

#[test]
fn counted_call_region_deopt_site_lowering_refuses_static_prefix_count_payload() {
    let parsed = vec![
        (100, ParsedOp::LoadLocal(7)),
        (103, ParsedOp::LoadLocal(9)),
        (106, ParsedOp::Lt),
        (107, ParsedOp::JumpIfFalse(180)),
        (112, ParsedOp::LoadLocal(4)),
        (115, ParsedOp::LoadLocal(5)),
        (118, ParsedOp::PushConst(0.02)),
        (
            121,
            ParsedOp::CallDirect {
                arity: 2,
                callee_slot: 4,
            },
        ),
        (123, ParsedOp::Pop),
        (124, ParsedOp::LoadLocal(7)),
        (127, ParsedOp::ResetLocalCellNop),
        (128, ParsedOp::StoreLocal(7)),
        (131, ParsedOp::LoadLocal(7)),
        (136, ParsedOp::ToNumeric),
        (137, ParsedOp::Dup),
        (138, ParsedOp::StoreLocal(10)),
        (141, ParsedOp::Inc),
        (142, ParsedOp::StoreLocal(11)),
        (145, ParsedOp::LoadLocal(11)),
        (148, ParsedOp::StoreLocal(7)),
        (151, ParsedOp::LoadLocal(10)),
        (154, ParsedOp::Pop),
        (155, ParsedOp::Jump(100)),
        (180, ParsedOp::ReturnUndef),
    ];
    let site = direct_call_pop_side_effect_sites(&parsed)
        .into_iter()
        .find(|site| site.pc == 121)
        .expect("counted region call should be classified as side-effect CallDirect;Pop");
    let mut domains = vec![LocalDomain::RawF64; 12];
    domains[4] = LocalDomain::ObjectBits;
    domains[5] = LocalDomain::ObjectBits;
    domains[7] = LocalDomain::SafeI64;
    domains[9] = LocalDomain::SafeI64;
    let prefix_one = CountedCallRegionHelperStatusCarrier::encode_failure(
        CountedCallRegionFailurePhase::PrefixCommittedBeforeNextIteration,
        1,
    )
    .expect("prefix failure should encode");
    let prefix_three = CountedCallRegionHelperStatusCarrier::encode_failure(
        CountedCallRegionFailurePhase::PrefixCommittedBeforeNextIteration,
        3,
    )
    .expect("prefix failure should encode");

    let one = counted_call_region_deopt_site_lowering_emission_contract(
        &parsed,
        121,
        &site,
        Some(&domains),
        prefix_one.raw,
    )
    .expect("tagged prefix failure should produce lowering contract");
    let three = counted_call_region_deopt_site_lowering_emission_contract(
        &parsed,
        121,
        &site,
        Some(&domains),
        prefix_three.raw,
    )
    .expect("tagged prefix failure should produce lowering contract");

    assert_eq!(one.branch_condition, "tagged-carrier-failure");
    assert!(one.static_deopt_site_can_encode_reason);
    assert!(!one.static_deopt_site_can_encode_committed_prefix_count);
    assert_eq!(
        one.required_dynamic_payload_lane,
        "deopt-trip-runtime-committed-prefix-count"
    );
    assert_eq!(one.deopt_trip_arg_count, 5);
    assert_eq!(one.live_local_payload_slots, vec![7]);
    assert_eq!(one.stack_depth, 0);
    assert_eq!(
        one.first_missing,
        "counted-call-region-dynamic-deopt-payload-lane"
    );
    assert_ne!(
        one.emitter.reason, three.emitter.reason,
        "the committed prefix count is runtime-varying and cannot be baked into one static DeoptSite"
    );
    assert_eq!(
        counted_call_region_deopt_site_lowering_emission_contract(
            &parsed,
            121,
            &site,
            Some(&domains),
            0
        ),
        None,
        "success status must not emit a deopt-site lowering contract"
    );
}

#[test]
fn counted_call_region_dynamic_deopt_payload_lane_reconstructs_induction() {
    let parsed = vec![
        (100, ParsedOp::LoadLocal(7)),
        (103, ParsedOp::LoadLocal(9)),
        (106, ParsedOp::Lt),
        (107, ParsedOp::JumpIfFalse(180)),
        (112, ParsedOp::LoadLocal(4)),
        (115, ParsedOp::LoadLocal(5)),
        (118, ParsedOp::PushConst(0.02)),
        (
            121,
            ParsedOp::CallDirect {
                arity: 2,
                callee_slot: 4,
            },
        ),
        (123, ParsedOp::Pop),
        (124, ParsedOp::LoadLocal(7)),
        (127, ParsedOp::ResetLocalCellNop),
        (128, ParsedOp::StoreLocal(7)),
        (131, ParsedOp::LoadLocal(7)),
        (136, ParsedOp::ToNumeric),
        (137, ParsedOp::Dup),
        (138, ParsedOp::StoreLocal(10)),
        (141, ParsedOp::Inc),
        (142, ParsedOp::StoreLocal(11)),
        (145, ParsedOp::LoadLocal(11)),
        (148, ParsedOp::StoreLocal(7)),
        (151, ParsedOp::LoadLocal(10)),
        (154, ParsedOp::Pop),
        (155, ParsedOp::Jump(100)),
        (180, ParsedOp::ReturnUndef),
    ];
    let site = direct_call_pop_side_effect_sites(&parsed)
        .into_iter()
        .find(|site| site.pc == 121)
        .expect("counted region call should be classified as side-effect CallDirect;Pop");
    let mut domains = vec![LocalDomain::RawF64; 12];
    domains[4] = LocalDomain::ObjectBits;
    domains[5] = LocalDomain::ObjectBits;
    domains[7] = LocalDomain::SafeI64;
    domains[9] = LocalDomain::SafeI64;
    let tagged_failure = CountedCallRegionHelperStatusCarrier::encode_failure(
        CountedCallRegionFailurePhase::PrefixCommittedBeforeNextIteration,
        3,
    )
    .expect("prefix failure should encode");

    let payload = counted_call_region_dynamic_deopt_payload_lane_contract(
        &parsed,
        121,
        &site,
        Some(&domains),
        tagged_failure.raw,
    )
    .expect("tagged prefix failure should produce a dynamic payload lane");

    assert_eq!(payload.helper_name, "deopt_trip");
    assert_eq!(payload.current_induction_register, 0);
    assert_eq!(payload.committed_prefix_register, 1);
    assert_eq!(
        payload.reconstructed_location,
        crate::deopt::JitLocation::RegisterAdd { lhs: 0, rhs: 1 }
    );
    assert_eq!(payload.reconstructed_interp_slot, 7);
    assert_eq!(
        payload.reconstructed_value,
        "current-induction-plus-runtime-committed-prefix-count"
    );
    assert_eq!(
        payload.reason_committed_prefix_field,
        "diagnostic-only-static-zero-until-dynamic-reason-sidecar"
    );
    assert_eq!(
        payload.first_missing,
        "counted-call-region-static-reason-dynamic-payload-sidecar"
    );
}

#[test]
fn counted_call_region_static_reason_dynamic_payload_sidecar_names_recovery_source() {
    let parsed = vec![
        (100, ParsedOp::LoadLocal(7)),
        (103, ParsedOp::LoadLocal(9)),
        (106, ParsedOp::Lt),
        (107, ParsedOp::JumpIfFalse(180)),
        (112, ParsedOp::LoadLocal(4)),
        (115, ParsedOp::LoadLocal(5)),
        (118, ParsedOp::PushConst(0.02)),
        (
            121,
            ParsedOp::CallDirect {
                arity: 2,
                callee_slot: 4,
            },
        ),
        (123, ParsedOp::Pop),
        (124, ParsedOp::LoadLocal(7)),
        (127, ParsedOp::ResetLocalCellNop),
        (128, ParsedOp::StoreLocal(7)),
        (131, ParsedOp::LoadLocal(7)),
        (136, ParsedOp::ToNumeric),
        (137, ParsedOp::Dup),
        (138, ParsedOp::StoreLocal(10)),
        (141, ParsedOp::Inc),
        (142, ParsedOp::StoreLocal(11)),
        (145, ParsedOp::LoadLocal(11)),
        (148, ParsedOp::StoreLocal(7)),
        (151, ParsedOp::LoadLocal(10)),
        (154, ParsedOp::Pop),
        (155, ParsedOp::Jump(100)),
        (180, ParsedOp::ReturnUndef),
    ];
    let site = direct_call_pop_side_effect_sites(&parsed)
        .into_iter()
        .find(|site| site.pc == 121)
        .expect("counted region call should be classified as side-effect CallDirect;Pop");
    let mut domains = vec![LocalDomain::RawF64; 12];
    domains[4] = LocalDomain::ObjectBits;
    domains[5] = LocalDomain::ObjectBits;
    domains[7] = LocalDomain::SafeI64;
    domains[9] = LocalDomain::SafeI64;
    let tagged_failure = CountedCallRegionHelperStatusCarrier::encode_failure(
        CountedCallRegionFailurePhase::PrefixCommittedBeforeNextIteration,
        3,
    )
    .expect("prefix failure should encode");

    let sidecar = counted_call_region_static_reason_dynamic_payload_sidecar_contract(
        &parsed,
        121,
        &site,
        Some(&domains),
        tagged_failure.raw,
    )
    .expect("tagged prefix failure should produce sidecar contract");

    assert_eq!(sidecar.static_reason_committed_prefix_count, 0);
    assert_eq!(
        sidecar.dynamic_reason_payload_source,
        crate::deopt::JitLocation::Register(1)
    );
    assert_eq!(
        sidecar.recovered_reason_committed_prefix_count,
        "runtime-committed-prefix-count"
    );
    assert!(sidecar.recovered_local_matches_reason_payload);
    assert_eq!(
        sidecar.first_missing,
        "counted-call-region-generated-branch-trip-call-emission"
    );
}

#[test]
fn counted_call_region_helper_abi_consumption_names_tagged_status_contract() {
    let parsed = vec![
        (100, ParsedOp::LoadLocal(7)),
        (103, ParsedOp::LoadLocal(9)),
        (106, ParsedOp::Lt),
        (107, ParsedOp::JumpIfFalse(180)),
        (112, ParsedOp::LoadLocal(4)),
        (115, ParsedOp::LoadLocal(5)),
        (118, ParsedOp::PushConst(0.02)),
        (
            121,
            ParsedOp::CallDirect {
                arity: 2,
                callee_slot: 4,
            },
        ),
        (123, ParsedOp::Pop),
        (124, ParsedOp::LoadLocal(7)),
        (127, ParsedOp::ResetLocalCellNop),
        (128, ParsedOp::StoreLocal(7)),
        (131, ParsedOp::LoadLocal(7)),
        (136, ParsedOp::ToNumeric),
        (137, ParsedOp::Dup),
        (138, ParsedOp::StoreLocal(10)),
        (141, ParsedOp::Inc),
        (142, ParsedOp::StoreLocal(11)),
        (145, ParsedOp::LoadLocal(11)),
        (148, ParsedOp::StoreLocal(7)),
        (151, ParsedOp::LoadLocal(10)),
        (154, ParsedOp::Pop),
        (155, ParsedOp::Jump(100)),
        (180, ParsedOp::ReturnUndef),
    ];
    let site = direct_call_pop_side_effect_sites(&parsed)
        .into_iter()
        .find(|site| site.pc == 121)
        .expect("counted region call should be classified as side-effect CallDirect;Pop");
    let mut domains = vec![LocalDomain::RawF64; 12];
    domains[4] = LocalDomain::ObjectBits;
    domains[5] = LocalDomain::ObjectBits;
    domains[7] = LocalDomain::SafeI64;
    domains[9] = LocalDomain::SafeI64;
    let tagged_failure = CountedCallRegionHelperStatusCarrier::encode_failure(
        CountedCallRegionFailurePhase::PrefixCommittedBeforeNextIteration,
        3,
    )
    .expect("prefix failure should encode");

    let abi = counted_call_region_helper_abi_execution_consumption_contract(
        &parsed,
        121,
        &site,
        Some(&domains),
        tagged_failure.raw,
    )
    .expect("tagged prefix failure should produce helper ABI contract");

    assert_eq!(abi.helper_symbol, "jit_nbody_advance_many_obj_num_void");
    assert_eq!(
        abi.helper_params,
        vec![
            "callee_object_payload:i64",
            "arg0_object_payload:i64",
            "arg1_number:f64",
            "repeat_count:i64",
        ]
    );
    assert_eq!(
        abi.helper_result,
        "CountedCallRegionHelperStatusCarrier:i64"
    );
    assert_eq!(abi.ok_status, 0);
    assert_eq!(
        abi.failure_status_carrier,
        "shared-deopt-counted-call-region-failure-carrier"
    );
    assert_eq!(
        abi.precommit_failure_phase,
        crate::deopt::COUNTED_CALL_REGION_FAIL_BEFORE_ANY_COMMIT
    );
    assert_eq!(
        abi.postcommit_failure_phase,
        crate::deopt::COUNTED_CALL_REGION_PREFIX_COMMITTED_BEFORE_NEXT_ITERATION
    );
    assert!(!abi.legacy_negative_status_accepted);
    assert!(abi.execution_candidate_enabled);
    assert_eq!(
        abi.first_missing,
        "counted-call-region-structural-candidate-reactivation-gate"
    );
}

#[test]
fn counted_call_region_reactivation_gate_names_default_policy_receiver() {
    let parsed = vec![
        (100, ParsedOp::LoadLocal(7)),
        (103, ParsedOp::LoadLocal(9)),
        (106, ParsedOp::Lt),
        (107, ParsedOp::JumpIfFalse(180)),
        (112, ParsedOp::LoadLocal(4)),
        (115, ParsedOp::LoadLocal(5)),
        (118, ParsedOp::PushConst(0.02)),
        (
            121,
            ParsedOp::CallDirect {
                arity: 2,
                callee_slot: 4,
            },
        ),
        (123, ParsedOp::Pop),
        (124, ParsedOp::LoadLocal(7)),
        (127, ParsedOp::ResetLocalCellNop),
        (128, ParsedOp::StoreLocal(7)),
        (131, ParsedOp::LoadLocal(7)),
        (136, ParsedOp::ToNumeric),
        (137, ParsedOp::Dup),
        (138, ParsedOp::StoreLocal(10)),
        (141, ParsedOp::Inc),
        (142, ParsedOp::StoreLocal(11)),
        (145, ParsedOp::LoadLocal(11)),
        (148, ParsedOp::StoreLocal(7)),
        (151, ParsedOp::LoadLocal(10)),
        (154, ParsedOp::Pop),
        (155, ParsedOp::Jump(100)),
        (180, ParsedOp::ReturnUndef),
    ];
    let site = direct_call_pop_side_effect_sites(&parsed)
        .into_iter()
        .find(|site| site.pc == 121)
        .expect("counted region call should be classified as side-effect CallDirect;Pop");
    let mut domains = vec![LocalDomain::RawF64; 12];
    domains[4] = LocalDomain::ObjectBits;
    domains[5] = LocalDomain::ObjectBits;
    domains[7] = LocalDomain::SafeI64;
    domains[9] = LocalDomain::SafeI64;
    let tagged_failure = CountedCallRegionHelperStatusCarrier::encode_failure(
        CountedCallRegionFailurePhase::PrefixCommittedBeforeNextIteration,
        3,
    )
    .expect("prefix failure should encode");

    let gate = counted_call_region_structural_candidate_reactivation_gate_contract(
        &parsed,
        121,
        &site,
        Some(&domains),
        tagged_failure.raw,
    )
    .expect("renumbered structural counted loop should reach the reactivation gate");

    assert_eq!(gate.structural_candidate.call_pc, 121);
    assert_eq!(gate.structural_candidate.induction_slot, 7);
    assert_eq!(gate.structural_candidate.bound_slot, 9);
    assert_eq!(
        gate.pc_independent_execution_candidate,
        Some(NbodyAdvanceManyLoopCandidate {
            induction_slot: 7,
            bound_slot: 9
        })
    );
    assert!(!gate.dormant_execution_candidate_matches_shape);
    assert!(gate.public_execution_candidate_enabled);
    assert!(gate.structural_detector_pc_independent);
    assert!(gate.dormant_execution_detector_pc_bound);
    assert!(gate.generated_branch_trip_emitter_exists);
    assert!(gate.generated_branch_trip_emitter_wired_at_callsite);
    assert_eq!(
        gate.first_missing,
        "counted-call-region-default-policy-perturbation-and-timing"
    );
    assert_eq!(
        gate.action,
        "prove-anti-recognition-perturbation-timing-and-osr-off-parity-before-tier-f-policy-claim"
    );
    assert_eq!(
        gate.abi.helper_result,
        "CountedCallRegionHelperStatusCarrier:i64"
    );
}

#[test]
fn counted_call_region_pc_independent_execution_candidate_is_env_gated() {
    let parsed = vec![
        (100, ParsedOp::LoadLocal(7)),
        (103, ParsedOp::LoadLocal(9)),
        (106, ParsedOp::Lt),
        (107, ParsedOp::JumpIfFalse(180)),
        (112, ParsedOp::LoadLocal(4)),
        (115, ParsedOp::LoadLocal(5)),
        (118, ParsedOp::PushConst(0.02)),
        (
            121,
            ParsedOp::CallDirect {
                arity: 2,
                callee_slot: 4,
            },
        ),
        (123, ParsedOp::Pop),
        (124, ParsedOp::LoadLocal(7)),
        (127, ParsedOp::ResetLocalCellNop),
        (128, ParsedOp::StoreLocal(7)),
        (131, ParsedOp::LoadLocal(7)),
        (136, ParsedOp::ToNumeric),
        (137, ParsedOp::Dup),
        (138, ParsedOp::StoreLocal(10)),
        (141, ParsedOp::Inc),
        (142, ParsedOp::StoreLocal(11)),
        (145, ParsedOp::LoadLocal(11)),
        (148, ParsedOp::StoreLocal(7)),
        (151, ParsedOp::LoadLocal(10)),
        (154, ParsedOp::Pop),
        (155, ParsedOp::Jump(100)),
        (180, ParsedOp::ReturnUndef),
    ];

    assert_eq!(
        nbody_advance_many_pc_independent_loop_candidate(&parsed, 121),
        Some(NbodyAdvanceManyLoopCandidate {
            induction_slot: 7,
            bound_slot: 9
        })
    );
    assert_eq!(
        nbody_advance_many_loop_candidate(&parsed, 121),
        Some(NbodyAdvanceManyLoopCandidate {
            induction_slot: 7,
            bound_slot: 9
        }),
        "public execution candidate is default-on unless the guardrail disable is set"
    );

    assert_eq!(
        nbody_advance_many_loop_candidate_with_pc_independent_gate(&parsed, 121, false),
        None,
        "explicit guardrail disable keeps the public execution candidate fail-closed"
    );

    assert_eq!(
        nbody_advance_many_loop_candidate_with_pc_independent_gate(&parsed, 121, true),
        Some(NbodyAdvanceManyLoopCandidate {
            induction_slot: 7,
            bound_slot: 9
        }),
        "opt-in gate uses the pc-independent structural receiver"
    );
}

#[test]
fn counted_call_region_opt_in_execution_witness_contract_names_engine_fixture_gap() {
    let parsed = vec![
        (100, ParsedOp::LoadLocal(7)),
        (103, ParsedOp::LoadLocal(9)),
        (106, ParsedOp::Lt),
        (107, ParsedOp::JumpIfFalse(180)),
        (112, ParsedOp::LoadLocal(4)),
        (115, ParsedOp::LoadLocal(5)),
        (118, ParsedOp::PushConst(0.02)),
        (
            121,
            ParsedOp::CallDirect {
                arity: 2,
                callee_slot: 4,
            },
        ),
        (123, ParsedOp::Pop),
        (124, ParsedOp::LoadLocal(7)),
        (127, ParsedOp::ResetLocalCellNop),
        (128, ParsedOp::StoreLocal(7)),
        (131, ParsedOp::LoadLocal(7)),
        (136, ParsedOp::ToNumeric),
        (137, ParsedOp::Dup),
        (138, ParsedOp::StoreLocal(10)),
        (141, ParsedOp::Inc),
        (142, ParsedOp::StoreLocal(11)),
        (145, ParsedOp::LoadLocal(11)),
        (148, ParsedOp::StoreLocal(7)),
        (151, ParsedOp::LoadLocal(10)),
        (154, ParsedOp::Pop),
        (155, ParsedOp::Jump(100)),
        (180, ParsedOp::ReturnUndef),
    ];
    let site = direct_call_pop_side_effect_sites(&parsed)
        .into_iter()
        .find(|site| site.pc == 121)
        .expect("counted region call should be classified as side-effect CallDirect;Pop");
    let mut domains = vec![LocalDomain::RawF64; 12];
    domains[4] = LocalDomain::ObjectBits;
    domains[5] = LocalDomain::ObjectBits;
    domains[7] = LocalDomain::SafeI64;
    domains[9] = LocalDomain::SafeI64;
    let tagged_failure = CountedCallRegionHelperStatusCarrier::encode_failure(
        CountedCallRegionFailurePhase::PrefixCommittedBeforeNextIteration,
        5,
    )
    .expect("prefix failure should encode");

    let contract = counted_call_region_opt_in_execution_witness_contract(
        &parsed,
        121,
        &site,
        Some(&domains),
        tagged_failure.raw,
    )
    .expect("renumbered counted region should name the execution witness contract");

    assert_eq!(
        contract.opt_in_env_gate,
        "CRUFT_LEJIT_COUNTED_CALL_REGION_DEFAULT_DISABLE"
    );
    assert_eq!(
        contract.faljit5_generated_status_consumer,
        "emit_counted_call_region_generated_branch_trip_call"
    );
    assert_eq!(
        contract.faljit5_deopt_reason,
        "CountedCallRegionSideEffectPrefixBailout"
    );
    assert_eq!(
        contract.faljit5_dynamic_payload_lane,
        crate::deopt::JitLocation::RegisterAdd { lhs: 0, rhs: 1 }
    );
    assert_eq!(
        contract.faljit6_default_control,
        "public-candidate-default-on-with-disable-guardrail"
    );
    assert_eq!(
        contract.faljit6_opt_in_execution_fixture,
        "engine-local-counted-call-region-helper-execution-parity-fixture"
    );
    assert!(!contract.whole_product_rebuild_required);
    assert_eq!(
        contract.first_missing,
        "counted-call-region-default-policy-perturbation-and-timing"
    );
}

fn counted_call_region_test_payload() -> CountedCallRegionStaticReasonDynamicPayloadSidecarContract
{
    let parsed = vec![
        (100, ParsedOp::LoadLocal(7)),
        (103, ParsedOp::LoadLocal(9)),
        (106, ParsedOp::Lt),
        (107, ParsedOp::JumpIfFalse(180)),
        (112, ParsedOp::LoadLocal(4)),
        (115, ParsedOp::LoadLocal(5)),
        (118, ParsedOp::PushConst(0.02)),
        (
            121,
            ParsedOp::CallDirect {
                arity: 2,
                callee_slot: 4,
            },
        ),
        (123, ParsedOp::Pop),
        (124, ParsedOp::LoadLocal(7)),
        (127, ParsedOp::ResetLocalCellNop),
        (128, ParsedOp::StoreLocal(7)),
        (131, ParsedOp::LoadLocal(7)),
        (136, ParsedOp::ToNumeric),
        (137, ParsedOp::Dup),
        (138, ParsedOp::StoreLocal(10)),
        (141, ParsedOp::Inc),
        (142, ParsedOp::StoreLocal(11)),
        (145, ParsedOp::LoadLocal(11)),
        (148, ParsedOp::StoreLocal(7)),
        (151, ParsedOp::LoadLocal(10)),
        (154, ParsedOp::Pop),
        (155, ParsedOp::Jump(100)),
        (180, ParsedOp::ReturnUndef),
    ];
    let site = direct_call_pop_side_effect_sites(&parsed)
        .into_iter()
        .find(|site| site.pc == 121)
        .expect("counted region call should be classified as side-effect CallDirect;Pop");
    let mut domains = vec![LocalDomain::RawF64; 12];
    domains[4] = LocalDomain::ObjectBits;
    domains[5] = LocalDomain::ObjectBits;
    domains[7] = LocalDomain::SafeI64;
    domains[9] = LocalDomain::SafeI64;
    let tagged_failure = CountedCallRegionHelperStatusCarrier::encode_failure(
        CountedCallRegionFailurePhase::PrefixCommittedBeforeNextIteration,
        5,
    )
    .expect("prefix failure should encode");

    counted_call_region_static_reason_dynamic_payload_sidecar_contract(
        &parsed,
        121,
        &site,
        Some(&domains),
        tagged_failure.raw,
    )
    .expect("tagged counted-region fixture should produce a payload sidecar")
}

fn counted_call_region_simulate_shape_test_payload(
) -> CountedCallRegionStaticReasonDynamicPayloadSidecarContract {
    let parsed = vec![
        (0, ParsedOp::PushI32(0)),
        (5, ParsedOp::InitLocal(3)),
        (8, ParsedOp::LoadLocal(3)),
        (11, ParsedOp::LoadLocal(2)),
        (14, ParsedOp::Lt),
        (15, ParsedOp::JumpIfFalse(59)),
        (20, ParsedOp::LoadLocal(0)),
        (23, ParsedOp::LoadLocal(1)),
        (26, ParsedOp::PushConst(0.02)),
        (
            29,
            ParsedOp::CallDirect {
                arity: 2,
                callee_slot: 0,
            },
        ),
        (31, ParsedOp::Pop),
        (32, ParsedOp::LoadLocal(3)),
        (35, ParsedOp::ToNumeric),
        (36, ParsedOp::Dup),
        (37, ParsedOp::StoreLocal(4)),
        (40, ParsedOp::Inc),
        (41, ParsedOp::StoreLocal(5)),
        (44, ParsedOp::LoadLocal(5)),
        (47, ParsedOp::StoreLocal(3)),
        (50, ParsedOp::LoadLocal(4)),
        (53, ParsedOp::Pop),
        (54, ParsedOp::Jump(8)),
        (59, ParsedOp::ReturnUndef),
    ];
    let site = direct_call_pop_side_effect_sites(&parsed)
        .into_iter()
        .find(|site| site.pc == 29)
        .expect("simulate-shaped counted region call should be classified");
    let mut domains = vec![LocalDomain::RawF64; 6];
    domains[0] = LocalDomain::ObjectBits;
    domains[1] = LocalDomain::ObjectBits;
    domains[2] = LocalDomain::SafeI64;
    domains[3] = LocalDomain::SafeI64;
    let tagged_failure = CountedCallRegionHelperStatusCarrier::encode_failure(
        CountedCallRegionFailurePhase::PrefixCommittedBeforeNextIteration,
        5,
    )
    .expect("prefix failure should encode");

    counted_call_region_static_reason_dynamic_payload_sidecar_contract(
        &parsed,
        29,
        &site,
        Some(&domains),
        tagged_failure.raw,
    )
    .expect("simulate-shaped counted-region fixture should produce a payload sidecar")
}

type CountedCallRegionEmitterFixtureFn = extern "C" fn(i64, i64) -> f64;

struct CountedCallRegionEmitterFixture {
    _module: &'static mut JITModule,
    func: CountedCallRegionEmitterFixtureFn,
    deopt_sites: crate::deopt::DeoptSiteTable,
}

fn compile_counted_call_region_emitter_fixture() -> Result<CountedCallRegionEmitterFixture, String>
{
    let payload = counted_call_region_test_payload();
    compile_counted_call_region_emitter_fixture_with_payload(payload)
}

fn compile_counted_call_region_emitter_fixture_with_payload(
    payload: CountedCallRegionStaticReasonDynamicPayloadSidecarContract,
) -> Result<CountedCallRegionEmitterFixture, String> {
    let mut flag_builder = settings::builder();
    flag_builder
        .set("use_colocated_libcalls", "false")
        .map_err(|e| e.to_string())?;
    flag_builder
        .set("is_pic", "false")
        .map_err(|e| e.to_string())?;
    flag_builder
        .set("opt_level", "speed")
        .map_err(|e| e.to_string())?;
    let isa_builder = cranelift_native::builder().map_err(|e| e.to_string())?;
    let isa = isa_builder
        .finish(settings::Flags::new(flag_builder))
        .map_err(|e| e.to_string())?;
    let mut jit_builder = JITBuilder::with_isa(isa, cranelift_module::default_libcall_names());
    jit_builder.symbol("deopt_trip", crate::deopt::deopt_trip as *const u8);
    let mut module = JITModule::new(jit_builder);

    let mut ctx = module.make_context();
    ctx.func.signature.params.push(AbiParam::new(I64));
    ctx.func.signature.params.push(AbiParam::new(I64));
    ctx.func.signature.returns.push(AbiParam::new(F64));
    let function_id = module
        .declare_function(
            "counted_call_region_emitter_fixture",
            Linkage::Export,
            &ctx.func.signature,
        )
        .map_err(|e| e.to_string())?;

    let mut trip_sig = module.make_signature();
    for _ in 0..5 {
        trip_sig.params.push(AbiParam::new(I64));
    }
    trip_sig.returns.push(AbiParam::new(I64));
    let trip_id = module
        .declare_function("deopt_trip", Linkage::Import, &trip_sig)
        .map_err(|e| e.to_string())?;
    let trip_ref = module.declare_func_in_func(trip_id, &mut ctx.func);

    let mut fb_ctx = FunctionBuilderContext::new();
    let mut builder = FunctionBuilder::new(&mut ctx.func, &mut fb_ctx);
    let entry_block = builder.create_block();
    builder.append_block_params_for_function_params(entry_block);
    builder.switch_to_block(entry_block);
    builder.seal_block(entry_block);
    let current_induction = builder.block_params(entry_block)[0];
    let status = builder.block_params(entry_block)[1];
    let mut deopt_sites = crate::deopt::DeoptSiteTable::new();
    emit_counted_call_region_generated_branch_trip_call(
        &mut builder,
        status,
        current_induction,
        trip_ref,
        &payload,
        &mut deopt_sites,
    )?;
    let ok_result = builder.ins().f64const(7.0);
    builder.ins().return_(&[ok_result]);
    builder.finalize();

    module
        .define_function(function_id, &mut ctx)
        .map_err(|e| e.to_string())?;
    module.clear_context(&mut ctx);
    module.finalize_definitions().map_err(|e| e.to_string())?;
    let code = module.get_finalized_function(function_id);
    let func = unsafe { std::mem::transmute::<*const u8, CountedCallRegionEmitterFixtureFn>(code) };
    let module = Box::leak(Box::new(module));
    Ok(CountedCallRegionEmitterFixture {
        _module: module,
        func,
        deopt_sites,
    })
}

#[test]
fn counted_call_region_engine_local_emitter_fixture_trips_tagged_status() {
    let fixture = compile_counted_call_region_emitter_fixture()
        .expect("engine-local counted-region emitter fixture should compile");
    crate::deopt::set_current_deopt_sites(&fixture.deopt_sites);
    crate::deopt::take_last_deopt();

    assert_eq!((fixture.func)(40, 0), 7.0);
    assert!(
        crate::deopt::take_last_deopt().is_none(),
        "ok carrier must continue without recording a deopt"
    );

    let tagged_failure = CountedCallRegionHelperStatusCarrier::encode_failure(
        CountedCallRegionFailurePhase::PrefixCommittedBeforeNextIteration,
        5,
    )
    .expect("prefix failure should encode");

    assert_eq!((fixture.func)(40, tagged_failure.raw), 0.0);
    let trip = crate::deopt::take_last_deopt()
        .expect("tagged prefix failure should trip the generated deopt branch");
    assert_eq!(
        trip.reason,
        crate::deopt::DeoptReason::CountedCallRegionSideEffectPrefixBailout {
            call_pc: 121,
            loop_head_pc: 100,
            induction_slot: 7,
            committed_prefix_count: 5,
        }
    );
    assert_eq!(trip.resume_pc, 100);
    assert_eq!(trip.local_values, vec![(7, 45)]);
    assert!(trip.stack_values.is_empty());

    crate::deopt::set_current_deopt_sites(&crate::deopt::DeoptSiteTable::new());
}

#[test]
fn counted_call_region_engine_local_emitter_fixture_resumes_simulate_loop_head() {
    let payload = counted_call_region_simulate_shape_test_payload();
    assert_eq!(payload.payload.lowering.emitter.resume_pc, 8);
    assert_eq!(
        payload.payload.lowering.emitter.reason,
        crate::deopt::DeoptReason::CountedCallRegionSideEffectPrefixBailout {
            call_pc: 29,
            loop_head_pc: 8,
            induction_slot: 3,
            committed_prefix_count: 5,
        }
    );
    assert_eq!(payload.payload.reconstructed_interp_slot, 3);
    assert_eq!(
        payload.payload.reconstructed_location,
        crate::deopt::JitLocation::RegisterAdd { lhs: 0, rhs: 1 }
    );

    let fixture = compile_counted_call_region_emitter_fixture_with_payload(payload)
        .expect("engine-local simulate-shaped counted-region fixture should compile");
    crate::deopt::set_current_deopt_sites(&fixture.deopt_sites);
    crate::deopt::take_last_deopt();

    assert_eq!((fixture.func)(11, 0), 7.0);
    assert!(
        crate::deopt::take_last_deopt().is_none(),
        "ok carrier must continue without recording a deopt"
    );

    let tagged_failure = CountedCallRegionHelperStatusCarrier::encode_failure(
        CountedCallRegionFailurePhase::PrefixCommittedBeforeNextIteration,
        5,
    )
    .expect("prefix failure should encode");

    assert_eq!((fixture.func)(11, tagged_failure.raw), 0.0);
    let trip = crate::deopt::take_last_deopt()
        .expect("simulate-shaped tagged prefix failure should trip generated deopt");
    assert_eq!(
        trip.reason,
        crate::deopt::DeoptReason::CountedCallRegionSideEffectPrefixBailout {
            call_pc: 29,
            loop_head_pc: 8,
            induction_slot: 3,
            committed_prefix_count: 5,
        }
    );
    assert_eq!(trip.resume_pc, 8);
    assert_eq!(trip.local_values, vec![(3, 16)]);
    assert!(trip.stack_values.is_empty());

    crate::deopt::set_current_deopt_sites(&crate::deopt::DeoptSiteTable::new());
}

#[test]
fn call_direct_pop_side_effect_classifies_arity3_diagnostic_lanes() {
    let mut domains = vec![LocalDomain::RawF64; 242];
    domains[225] = LocalDomain::ObjectBits;
    domains[226] = LocalDomain::ObjectBits;
    domains[74] = LocalDomain::NumberF64;
    domains[84] = LocalDomain::NumberF64;
    domains[203] = LocalDomain::NumberF64;
    domains[6] = LocalDomain::ObjectBits;

    let numeric_literal_context = CallDirectPopSideEffectSite {
        pc: 6196,
        arity: 3,
        callee_slot: 225,
        callee_origin: Origin::Local(225),
        arg_origins: vec![
            Origin::ObjectProperty {
                receiver_slot: Some(226),
                prop_idx: 72,
            },
            Origin::Local(74),
            Origin::Other,
        ],
        arg_local_slots: vec![None, Some(74), None],
    };
    assert!(call_direct_pop_arity3_diagnostic_lane_ready(
        &numeric_literal_context,
        Some(&domains)
    ));

    let direct_call_context = CallDirectPopSideEffectSite {
        pc: 6673,
        arity: 3,
        callee_slot: 225,
        callee_origin: Origin::Local(225),
        arg_origins: vec![
            Origin::ObjectProperty {
                receiver_slot: Some(226),
                prop_idx: 71,
            },
            Origin::Local(84),
            Origin::DirectCallResult {
                arity: 1,
                callee_slot: 241,
            },
        ],
        arg_local_slots: vec![None, Some(84), None],
    };
    assert!(call_direct_pop_arity3_diagnostic_lane_ready(
        &direct_call_context,
        Some(&domains)
    ));

    let object_context = CallDirectPopSideEffectSite {
        pc: 6924,
        arity: 3,
        callee_slot: 225,
        callee_origin: Origin::Local(225),
        arg_origins: vec![
            Origin::ObjectProperty {
                receiver_slot: Some(226),
                prop_idx: 71,
            },
            Origin::Local(203),
            Origin::Local(6),
        ],
        arg_local_slots: vec![None, Some(203), Some(6)],
    };
    assert!(call_direct_pop_arity3_diagnostic_lane_ready(
        &object_context,
        Some(&domains)
    ));

    assert!(call_direct_pop_side_effect_void_contract_ready(
        &object_context,
        Some(&domains),
        0,
        0,
        None,
        &std::collections::HashSet::new()
    ));

    let generic_arity3 = CallDirectPopSideEffectSite {
        pc: 7000,
        arity: 3,
        callee_slot: 225,
        callee_origin: Origin::Local(225),
        arg_origins: vec![Origin::Local(6), Origin::Local(203), Origin::Local(6)],
        arg_local_slots: vec![Some(6), Some(203), Some(6)],
    };
    assert!(
        !call_direct_pop_side_effect_void_contract_ready(
            &generic_arity3,
            Some(&domains),
            0,
            0,
            None,
            &std::collections::HashSet::new()
        ),
        "arity-3 side-effect readiness is diagnostic-object-property scoped"
    );
}

#[test]
fn call_direct_pop_side_effect_routes_arity3_property_arg_shape() {
    let parsed = vec![
        (85, ParsedOp::LoadLocal(7)),
        (88, ParsedOp::LoadLocal(1)),
        (91, ParsedOp::GetPropOnObject(70)),
        (94, ParsedOp::LoadLocal(0)),
        (97, ParsedOp::GetPropOnObject(68)),
        (100, ParsedOp::LoadLocal(0)),
        (103, ParsedOp::GetPropOnObject(70)),
        (
            106,
            ParsedOp::CallDirect {
                arity: 3,
                callee_slot: 7,
            },
        ),
        (108, ParsedOp::Pop),
    ];
    let site = CallDirectPopSideEffectSite {
        pc: 112,
        arity: 3,
        callee_slot: 7,
        callee_origin: Origin::Local(7),
        arg_origins: vec![
            Origin::ObjectProperty {
                receiver_slot: None,
                prop_idx: 70,
            },
            Origin::ObjectProperty {
                receiver_slot: Some(0),
                prop_idx: 68,
            },
            Origin::ObjectProperty {
                receiver_slot: Some(0),
                prop_idx: 70,
            },
        ],
        arg_local_slots: vec![None, None, None],
    };

    assert!(call_direct_pop_arity3_diagnostic_property_arg_shape(&site));
    assert!(call_direct_pop_arity3_diagnostic_lane_ready(
        &site,
        Some(&[LocalDomain::ObjectBits; 8])
    ));

    let mut domains = vec![LocalDomain::ObjectBits; 8];
    domains[7] = LocalDomain::ObjectBits;
    assert_eq!(
        direct_call3_diag_object_arg_getprop_sites(&parsed, Some(&domains)),
        vec![2],
        "all-property diagnostic calls must materialize arg0's producer, not the nearest arg2 property read"
    );
}

#[test]
fn loadupvalue_call3_property_arg_shape_is_routed() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    bc.extend_from_slice(&1u16.to_le_bytes());
    encode_op(&mut bc, Op::GetProp);
    bc.extend_from_slice(&70u16.to_le_bytes());
    encode_op(&mut bc, Op::LoadLocal);
    bc.extend_from_slice(&0u16.to_le_bytes());
    encode_op(&mut bc, Op::GetProp);
    bc.extend_from_slice(&68u16.to_le_bytes());
    encode_op(&mut bc, Op::LoadLocal);
    bc.extend_from_slice(&0u16.to_le_bytes());
    encode_op(&mut bc, Op::GetProp);
    bc.extend_from_slice(&70u16.to_le_bytes());
    encode_op(&mut bc, Op::Call);
    bc.push(3);
    encode_op(&mut bc, Op::Pop);

    assert!(loadupvalue_call3_property_arg_materialization_shape(&bc, 0));
    assert!(!loadupvalue_call3_property_arg_materialization_shape(
        &bc[..bc.len() - 1],
        0
    ));
}

#[test]
fn spectral_atau_wrapper_pair_candidate_names_swapped_obj3_region() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(3)),
        (3, ParsedOp::LoadLocal(6)),
        (6, ParsedOp::LoadLocal(7)),
        (9, ParsedOp::LoadLocal(8)),
        (
            12,
            ParsedOp::CallDirect {
                arity: 3,
                callee_slot: 3,
            },
        ),
        (14, ParsedOp::Pop),
        (15, ParsedOp::LoadLocal(3)),
        (18, ParsedOp::LoadLocal(7)),
        (21, ParsedOp::LoadLocal(6)),
        (24, ParsedOp::LoadLocal(8)),
        (
            27,
            ParsedOp::CallDirect {
                arity: 3,
                callee_slot: 3,
            },
        ),
        (29, ParsedOp::Pop),
        (30, ParsedOp::LoadLocal(11)),
    ];
    let mut domains = vec![LocalDomain::RawF64; 12];
    domains[3] = LocalDomain::ObjectBits;
    domains[6] = LocalDomain::ObjectBits;
    domains[7] = LocalDomain::ObjectBits;
    domains[8] = LocalDomain::ObjectBits;

    let candidate = spectral_atau_wrapper_pair_candidate(&parsed, Some(&domains))
        .expect("expected swapped object/object/object wrapper-pair candidate");

    assert_eq!(candidate.callee_slot, 3);
    assert_eq!(candidate.first_arg0_slot, 6);
    assert_eq!(candidate.first_arg1_slot, 7);
    assert_eq!(candidate.shared_arg2_slot, 8);
    assert_eq!(candidate.first_call_pc, 12);
    assert_eq!(candidate.second_call_pc, 27);
    assert_eq!(candidate.resume_pc, 30);
}

#[test]
fn diagnostic_object_arg_getprop_sites_include_charsize_context_lane() {
    let mut domains = vec![LocalDomain::RawF64; 242];
    domains[225] = LocalDomain::ObjectBits;
    domains[226] = LocalDomain::ObjectBits;
    domains[203] = LocalDomain::NumberF64;
    domains[241] = LocalDomain::ObjectBits;

    let parsed = vec![
        (6617, ParsedOp::LoadLocal(225)),
        (6620, ParsedOp::InitLocal(193)),
        (6623, ParsedOp::LoadLocal(193)),
        (6626, ParsedOp::LoadLocal(226)),
        (6629, ParsedOp::GetPropOnObject(71)),
        (6632, ParsedOp::LoadLocal(203)),
        (6635, ParsedOp::ToNumeric),
        (6636, ParsedOp::Dup),
        (6637, ParsedOp::StoreLocal(85)),
        (6640, ParsedOp::Inc),
        (6641, ParsedOp::StoreLocal(86)),
        (6644, ParsedOp::LoadLocal(86)),
        (6647, ParsedOp::StoreLocal(203)),
        (6650, ParsedOp::LoadLocal(85)),
        (6653, ParsedOp::LoadLocal(241)),
        (6656, ParsedOp::InitLocal(194)),
        (6665, ParsedOp::LoadLocal(194)),
        (6668, ParsedOp::LoadLocal(0)),
        (
            6671,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 241,
            },
        ),
        (
            6673,
            ParsedOp::CallDirect {
                arity: 3,
                callee_slot: 225,
            },
        ),
        (6675, ParsedOp::Pop),
    ];

    assert!(
        call_direct_pop_arity3_diagnostic_lane_ready(
            &direct_call_pop_side_effect_sites(&parsed)
                .into_iter()
                .find(|site| site.pc == 6673)
                .expect("expected diagnostic side-effect site"),
            Some(&domains)
        ),
        "fixture must model a ready diagnostic lane"
    );
    assert_eq!(
        direct_call3_diag_object_arg_getprop_sites(&parsed, Some(&domains)),
        vec![4],
        "arg0 diagnostic GetProp producer should be found across position update and charSize context call"
    );
}

#[test]
fn call_direct_pop_side_effect_admits_scan_identifier_num_num_void_call() {
    let site = CallDirectPopSideEffectSite {
        pc: 6601,
        arity: 2,
        callee_slot: 240,
        callee_origin: Origin::Local(240),
        arg_origins: vec![Origin::Local(4), Origin::Local(235)],
        arg_local_slots: vec![Some(4), Some(235)],
    };
    let mut domains = vec![LocalDomain::RawF64; 241];
    domains[240] = LocalDomain::ObjectBits;
    domains[4] = LocalDomain::NumberF64;
    domains[235] = LocalDomain::RawF64;
    let scanner_slots = [240u16].into_iter().collect();

    assert!(call_direct_pop_scanner_identifier_num_num_lane_ready(
        &site,
        Some(&domains),
        &scanner_slots
    ));
    assert!(call_direct_pop_side_effect_void_contract_ready(
        &site,
        Some(&domains),
        0,
        0,
        None,
        &scanner_slots
    ));
    assert!(!call_direct_pop_side_effect_void_contract_ready(
        &site,
        Some(&domains),
        0,
        0,
        None,
        &std::collections::HashSet::new()
    ));
}

#[test]
fn direct_call_pop_side_effect_classifier_records_argument_origin() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(3)),
        (3, ParsedOp::LoadLocal(1)),
        (
            6,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 3,
            },
        ),
        (9, ParsedOp::Pop),
    ];
    let sites = direct_call_pop_side_effect_sites(&parsed);
    assert_eq!(sites.len(), 1);
    assert_eq!(sites[0].pc, 6);
    assert_eq!(sites[0].arity, 1);
    assert_eq!(sites[0].callee_slot, 3);
    assert_eq!(sites[0].callee_origin, Origin::Local(3));
    assert_eq!(sites[0].arg_origins, vec![Origin::Local(1)]);
    assert_eq!(sites[0].arg_local_slots, vec![Some(1)]);
    let mut domains = vec![LocalDomain::NumberF64; 4];
    domains[1] = LocalDomain::ObjectBits;
    assert_eq!(
        call_direct_pop_arg_local_domains(&sites[0].arg_local_slots, Some(&domains)),
        vec![Some(LocalDomain::ObjectBits)]
    );
    assert_eq!(
        call_direct_pop_arg_local_domains(&[Some(1), None], Some(&domains)),
        vec![Some(LocalDomain::ObjectBits), None]
    );
    assert_eq!(
        call_direct_pop_arg_local_domains(&sites[0].arg_local_slots, None),
        vec![None]
    );
    let mut object_slots = std::collections::HashSet::new();
    assert_eq!(
        call_direct_pop_arg_object_proofs(
            &[Some(1), None],
            &[Some(LocalDomain::ObjectBits), None],
            &object_slots,
            0,
        ),
        vec!["domain-object", "nonlocal"]
    );
    object_slots.insert(1);
    assert_eq!(
        call_direct_pop_arg_object_proofs(
            &[Some(1), None],
            &[Some(LocalDomain::RawF64), None],
            &object_slots,
            0,
        ),
        vec!["in-block-object-use", "nonlocal"]
    );
    object_slots.clear();
    assert_eq!(
        call_direct_pop_arg_object_proofs(
            &[Some(1), None],
            &[Some(LocalDomain::RawF64), None],
            &object_slots,
            1,
        ),
        vec!["stable-callee-param-object-use", "nonlocal"]
    );
    assert_eq!(
        call_direct_pop_arg_object_proofs(
            &[Some(1), None],
            &[Some(LocalDomain::RawF64), None],
            &object_slots,
            0,
        ),
        vec!["unproven-local", "nonlocal"]
    );

    let value_returning = vec![
        (0, ParsedOp::LoadLocal(3)),
        (3, ParsedOp::LoadLocal(1)),
        (
            6,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 3,
            },
        ),
        (9, ParsedOp::Return),
    ];
    assert!(direct_call_pop_side_effect_sites(&value_returning).is_empty());

    let zero_arity_statement = vec![
        (0, ParsedOp::LoadLocal(3)),
        (
            3,
            ParsedOp::CallDirect {
                arity: 0,
                callee_slot: 3,
            },
        ),
        (6, ParsedOp::Pop),
    ];
    assert!(direct_call_pop_side_effect_sites(&zero_arity_statement).is_empty());
}
