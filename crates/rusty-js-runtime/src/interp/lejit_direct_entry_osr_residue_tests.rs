
use super::lejit_object_field_rmw::{
    direct_object_field_rmw_compact_boundary_contract,
    direct_object_field_rmw_compact_generated_consumer_admission,
    DirectObjectFieldRmwCompactBoundaryContract, DirectObjectFieldRmwForcedTripProbeAdmission,
};
use super::lejit_osr_types::structural_published_resume_matches;
use super::*;

#[test]
fn direct_leaf_scalar_return_memo_key_does_not_alias_frame_array() {
    let specs = [rusty_js_jit::DirectCallLeafSpec {
        callee_slot: 2,
        leaf: rusty_js_jit::DirectCallLeaf::Arg0LoopSumF64 { step: 1 },
    }];
    let bytecode = [1, 2, 3, 4];
    let bytecode_hash = runtime_ic_bytecode_hash(&bytecode);
    let frame_array = osr_memo_key(
        0x1000,
        bytecode.len(),
        bytecode_hash,
        62,
        &specs,
        &[],
        &[],
        &[],
        &[],
        OsrMemoVariant::Default,
    );
    let direct_entry = osr_memo_key(
        0x1000,
        bytecode.len(),
        bytecode_hash,
        62,
        &specs,
        &[],
        &[],
        &[],
        &[],
        OsrMemoVariant::DirectLeafScalarReturn,
    );

    assert_ne!(frame_array, direct_entry);
}

#[test]
fn entry_validated_captured_add_memo_does_not_alias_guarded_add() {
    let guarded = [rusty_js_jit::DirectCallLeafSpec {
        callee_slot: 2,
        leaf: rusty_js_jit::DirectCallLeaf::GuardedCapturedArg0AddConst {
            add: 7.0,
            cell_ptr: 0x1000,
            value_bits: 7.0_f64.to_bits(),
        },
    }];
    let entry_validated = [rusty_js_jit::DirectCallLeafSpec {
        callee_slot: 2,
        leaf: rusty_js_jit::DirectCallLeaf::EntryValidatedCapturedArg0AddConst {
            add: 7.0,
            cell_ptr: 0x1000,
            value_bits: 7.0_f64.to_bits(),
        },
    }];

    assert_ne!(
        direct_call_leaf_memo_specs(&guarded),
        direct_call_leaf_memo_specs(&entry_validated),
    );
}

#[test]
fn cross_frame_heat_key_partitions_pre_admission_facts() {
    let bytecode = [1, 2, 3, 4];
    let hash = runtime_ic_bytecode_hash(&bytecode);
    let base = osr_cross_frame_heat_key(0x1000, 4, hash, 62, &[], &[], &[(0, 17)]);
    assert_ne!(
        base,
        osr_cross_frame_heat_key(0x1000, 4, hash, 63, &[], &[], &[(0, 17)])
    );
    assert_ne!(
        base,
        osr_cross_frame_heat_key(
            0x1000,
            4,
            hash,
            62,
            &[],
            &[rusty_js_jit::TypedArrayKindSpec {
                receiver_slot: 0,
                kind: 1
            }],
            &[(0, 17)]
        )
    );
    assert_ne!(
        base,
        osr_cross_frame_heat_key(0x1000, 4, hash, 62, &[], &[], &[(0, 18)])
    );
}

#[test]
fn stable_callee_memo_key_preserves_livein_facts() {
    let bytecode = [1, 2, 3, 4];
    let numeric_one = [rusty_js_jit::OsrLiveInNumericConst {
        slot: 1,
        value: 1.0,
    }];
    let numeric_two = [rusty_js_jit::OsrLiveInNumericConst {
        slot: 1,
        value: 2.0,
    }];
    let object_a = [(0, 17)];
    let object_b = [(0, 18)];
    let key = osr_memo_key_for_bytecode_with_stable_callee_effects_and_local_object_identities(
        &bytecode,
        62,
        &[],
        &[],
        &[],
        &numeric_one,
        &object_a,
        OsrMemoVariant::Default,
    );
    assert_ne!(
        key,
        osr_memo_key_for_bytecode_with_stable_callee_effects_and_local_object_identities(
            &bytecode,
            62,
            &[],
            &[],
            &[],
            &numeric_two,
            &object_a,
            OsrMemoVariant::Default,
        )
    );
    assert_ne!(
        key,
        osr_memo_key_for_bytecode_with_stable_callee_effects_and_local_object_identities(
            &bytecode,
            62,
            &[],
            &[],
            &[],
            &numeric_one,
            &object_b,
            OsrMemoVariant::Default,
        )
    );
}

#[test]
fn default_osr_memo_match_requires_direct_leaf_facts() {
    let sum_specs = [rusty_js_jit::DirectCallLeafSpec {
        callee_slot: 2,
        leaf: rusty_js_jit::DirectCallLeaf::Arg0LoopSumF64 { step: 1 },
    }];
    let mul_mod_specs = [rusty_js_jit::DirectCallLeafSpec {
        callee_slot: 2,
        leaf: rusty_js_jit::DirectCallLeaf::Arg0LoopSumMulMod {
            mul: 17,
            modulus: 97,
            step: 1,
        },
    }];
    let bytecode = [1, 2, 3, 4];
    let bytecode_hash = runtime_ic_bytecode_hash(&bytecode);
    let key = osr_memo_key(
        0x1000,
        bytecode.len(),
        bytecode_hash,
        62,
        &sum_specs,
        &[],
        &[],
        &[],
        &[],
        OsrMemoVariant::Default,
    );
    let sum_memo_specs = direct_call_leaf_memo_specs(&sum_specs);
    let mul_mod_memo_specs = direct_call_leaf_memo_specs(&mul_mod_specs);

    assert!(osr_memo_key_matches_default_facts(
        &key,
        0x1000,
        bytecode.len(),
        bytecode_hash,
        62,
        &sum_memo_specs,
        &[],
    ));
    assert!(!osr_memo_key_matches_default_facts(
        &key,
        0x1000,
        bytecode.len(),
        bytecode_hash,
        62,
        &mul_mod_memo_specs,
        &[],
    ));
}

#[test]
fn default_osr_memo_match_requires_bytecode_fingerprint() {
    let specs = [rusty_js_jit::DirectCallLeafSpec {
        callee_slot: 2,
        leaf: rusty_js_jit::DirectCallLeaf::Arg0LoopSumF64 { step: 1 },
    }];
    let first = [1, 2, 3, 4];
    let second = [1, 2, 3, 5];
    let key = osr_memo_key(
        0x1000,
        first.len(),
        runtime_ic_bytecode_hash(&first),
        62,
        &specs,
        &[],
        &[],
        &[],
        &[],
        OsrMemoVariant::Default,
    );
    let memo_specs = direct_call_leaf_memo_specs(&specs);

    assert!(!osr_memo_key_matches_default_facts(
        &key,
        0x1000,
        second.len(),
        runtime_ic_bytecode_hash(&second),
        62,
        &memo_specs,
        &[],
    ));
}

#[test]
fn default_osr_memo_key_splits_local_object_identity_facts() {
    let bytecode = [1, 2, 3, 4];
    let bytecode_hash = runtime_ic_bytecode_hash(&bytecode);
    let object_3183 = osr_memo_key(
        0x1000,
        bytecode.len(),
        bytecode_hash,
        474,
        &[],
        &[],
        &[],
        &[],
        &[(5, 3183)],
        OsrMemoVariant::Default,
    );
    let object_3184 = osr_memo_key(
        0x1000,
        bytecode.len(),
        bytecode_hash,
        474,
        &[],
        &[],
        &[],
        &[],
        &[(5, 3184)],
        OsrMemoVariant::Default,
    );

    assert_ne!(object_3183, object_3184);
    assert!(!osr_memo_key_matches_default_facts(
        &object_3183,
        0x1000,
        bytecode.len(),
        bytecode_hash,
        474,
        &[],
        &[],
    ));
}

#[test]
fn default_osr_memo_key_splits_livein_numeric_consts() {
    let bytecode = [1, 2, 3, 4];
    let bytecode_hash = runtime_ic_bytecode_hash(&bytecode);
    let zero = [rusty_js_jit::OsrLiveInNumericConst {
        slot: 14,
        value: 0.0,
    }];
    let one = [rusty_js_jit::OsrLiveInNumericConst {
        slot: 14,
        value: 1.0,
    }];
    let key_zero = osr_memo_key(
        0x1000,
        bytecode.len(),
        bytecode_hash,
        474,
        &[],
        &[],
        &[],
        &zero,
        &[(5, 3183)],
        OsrMemoVariant::Default,
    );
    let key_one = osr_memo_key(
        0x1000,
        bytecode.len(),
        bytecode_hash,
        474,
        &[],
        &[],
        &[],
        &one,
        &[(5, 3183)],
        OsrMemoVariant::Default,
    );

    assert_ne!(key_zero, key_one);
    assert!(!osr_memo_key_matches_default_facts(
        &key_zero,
        0x1000,
        bytecode.len(),
        bytecode_hash,
        474,
        &[],
        &[],
    ));
}

#[test]
fn scalar_single_return_invoke_kind_carries_contract_slots() {
    let kind = OsrInvokeKind::ScalarSingleReturn {
        payload_slots: vec![0, 3, 4],
        return_slot: 3,
    };

    assert_eq!(
        kind,
        OsrInvokeKind::ScalarSingleReturn {
            payload_slots: vec![0, 3, 4],
            return_slot: 3,
        }
    );
    assert_ne!(kind, OsrInvokeKind::FrameArray);
}

#[test]
fn scalar_specialized_invoke_kinds_require_scalar_abi() {
    assert!(!OsrInvokeKind::FrameArray.requires_scalar_invoke());
    assert!(OsrInvokeKind::ScalarSingleReturn {
        payload_slots: vec![3, 4],
        return_slot: 3,
    }
    .requires_scalar_invoke());
    assert!(OsrInvokeKind::TypedArrayScalarReturn {
        payload_slots: vec![0, 3, 4],
        i64_payload_slots: vec![],
        object_payload_slots: vec![0],
        index_state_slots: vec![4],
        accumulator_slot: 3,
        final_writeback_slots: vec![3, 4],
        return_slot: 3,
    }
    .requires_scalar_invoke());
    assert!(OsrInvokeKind::PackedArrayScalarReturn {
        payload_slots: vec![0, 3, 4],
        i64_payload_slots: vec![3, 4],
        object_payload_slots: vec![0],
        return_slot: 3,
    }
    .requires_scalar_invoke());
}

#[test]
fn typed_array_scalar_return_invoke_kind_carries_object_slots() {
    let kind = OsrInvokeKind::TypedArrayScalarReturn {
        payload_slots: vec![0, 1, 4, 5, 6, 7, 8, 9, 10],
        i64_payload_slots: vec![],
        object_payload_slots: vec![0],
        index_state_slots: vec![5, 6],
        accumulator_slot: 4,
        final_writeback_slots: vec![4, 5, 6],
        return_slot: 4,
    };

    assert_eq!(
        kind,
        OsrInvokeKind::TypedArrayScalarReturn {
            payload_slots: vec![0, 1, 4, 5, 6, 7, 8, 9, 10],
            i64_payload_slots: vec![],
            object_payload_slots: vec![0],
            index_state_slots: vec![5, 6],
            accumulator_slot: 4,
            final_writeback_slots: vec![4, 5, 6],
            return_slot: 4,
        }
    );
    assert_ne!(kind, OsrInvokeKind::FrameArray);
}

#[test]
fn packed_array_scalar_return_invoke_kind_carries_object_slots() {
    let kind = OsrInvokeKind::PackedArrayScalarReturn {
        payload_slots: vec![2, 3, 4],
        i64_payload_slots: vec![2, 3, 4],
        object_payload_slots: vec![2],
        return_slot: 3,
    };

    assert_eq!(
        kind,
        OsrInvokeKind::PackedArrayScalarReturn {
            payload_slots: vec![2, 3, 4],
            i64_payload_slots: vec![2, 3, 4],
            object_payload_slots: vec![2],
            return_slot: 3,
        }
    );
    assert_ne!(kind, OsrInvokeKind::FrameArray);
}

#[test]
fn direct_leaf_scalar_return_specs_admits_single_loop_reduction_leaf() {
    let specs = [
        rusty_js_jit::DirectCallLeafSpec {
            callee_slot: 2,
            leaf: rusty_js_jit::DirectCallLeaf::Arg0AddConst(1.0),
        },
        rusty_js_jit::DirectCallLeafSpec {
            callee_slot: 3,
            leaf: rusty_js_jit::DirectCallLeaf::Arg0LoopSumF64 { step: 1 },
        },
        rusty_js_jit::DirectCallLeafSpec {
            callee_slot: 4,
            leaf: rusty_js_jit::DirectCallLeaf::Arg0LoopSumMulMod {
                mul: 17,
                modulus: 97,
                step: 1,
            },
        },
    ];

    assert_eq!(direct_leaf_scalar_return_specs(&specs), None);
    assert_eq!(
        direct_leaf_scalar_return_specs(&[rusty_js_jit::DirectCallLeafSpec {
            callee_slot: 2,
            leaf: rusty_js_jit::DirectCallLeaf::Arg0LoopSumMulMod {
                mul: 17,
                modulus: 97,
                step: 1,
            },
        }]),
        Some(vec![rusty_js_jit::DirectCallLeafSpec {
            callee_slot: 2,
            leaf: rusty_js_jit::DirectCallLeaf::Arg0LoopSumMulMod {
                mul: 17,
                modulus: 97,
                step: 1,
            },
        }])
    );
    assert_eq!(
        direct_leaf_scalar_return_specs(&[rusty_js_jit::DirectCallLeafSpec {
            callee_slot: 2,
            leaf: rusty_js_jit::DirectCallLeaf::Arg0AddConst(1.0),
        }]),
        None
    );
    assert_eq!(
        direct_leaf_scalar_return_specs(&[rusty_js_jit::DirectCallLeafSpec {
            callee_slot: 4,
            leaf: rusty_js_jit::DirectCallLeaf::Arg0LoopSumMulMod {
                mul: 17,
                modulus: 97,
                step: 2,
            },
        }]),
        None
    );
}

#[test]
fn direct_leaf_scalar_return_rejects_partial_loop_reduction_sets() {
    let specs = [
        rusty_js_jit::DirectCallLeafSpec {
            callee_slot: 1,
            leaf: rusty_js_jit::DirectCallLeaf::Arg0LoopSumMulMod {
                mul: 17,
                modulus: 97,
                step: 1,
            },
        },
        rusty_js_jit::DirectCallLeafSpec {
            callee_slot: 2,
            leaf: rusty_js_jit::DirectCallLeaf::Arg0LoopSumMulModF64 {
                mul: 17,
                modulus: 97,
                step: 1,
            },
        },
        rusty_js_jit::DirectCallLeafSpec {
            callee_slot: 3,
            leaf: rusty_js_jit::DirectCallLeaf::Arg0LoopReturnArg0AfterSumMulMod {
                mul: 17,
                modulus: 97,
                step: 1,
            },
        },
        rusty_js_jit::DirectCallLeafSpec {
            callee_slot: 4,
            leaf: rusty_js_jit::DirectCallLeaf::Arg0LoopSumMulMod {
                mul: 17,
                modulus: 97,
                step: 2,
            },
        },
    ];

    assert_eq!(direct_leaf_scalar_return_specs(&specs), None);
}

#[test]
fn generic_osr_direct_call_leaf_specs_strip_loop_reduction_facts() {
    let specs = [
        rusty_js_jit::DirectCallLeafSpec {
            callee_slot: 1,
            leaf: rusty_js_jit::DirectCallLeaf::Arg0AddConst(1.0),
        },
        rusty_js_jit::DirectCallLeafSpec {
            callee_slot: 2,
            leaf: rusty_js_jit::DirectCallLeaf::Arg0LoopSumMulMod {
                mul: 17,
                modulus: 97,
                step: 1,
            },
        },
    ];

    assert_eq!(
        generic_osr_direct_call_leaf_specs(&specs),
        vec![rusty_js_jit::DirectCallLeafSpec {
            callee_slot: 1,
            leaf: rusty_js_jit::DirectCallLeaf::Arg0AddConst(1.0),
        }]
    );
}

#[test]
fn typed_array_direct_entry_abi_drops_dead_non_numeric_slots() {
    let specs = [rusty_js_jit::TypedArrayKindSpec {
        receiver_slot: 0,
        kind: 4,
    }];

    assert_eq!(
        typed_array_direct_entry_abi_candidate(
            &specs,
            &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10],
            &[2, 3],
            &[4, 5, 6],
            &[4],
            0,
            false,
        ),
        Some(TypedArrayDirectEntryAbiCandidate {
            object_payload_slots: vec![0],
            numeric_payload_slots: vec![1, 4, 5, 6, 7, 8, 9, 10],
            receiver_slots: vec![0],
            bound_slot: 1,
            index_state_slots: vec![5, 6],
            accumulator_slot: 4,
            final_writeback_slots: vec![4, 5, 6],
            return_slot: 4,
            dropped_dead_non_numeric_slots: vec![2, 3],
        })
    );
}

#[test]
fn typed_array_direct_entry_abi_requires_index_writeback_state() {
    let specs = [rusty_js_jit::TypedArrayKindSpec {
        receiver_slot: 0,
        kind: 4,
    }];

    assert_eq!(
        typed_array_direct_entry_abi_candidate(&specs, &[1, 4, 5, 6], &[], &[4], &[4], 0, false,),
        None
    );
}

#[test]
fn typed_array_direct_entry_abi_names_strict_narrow_payload() {
    let candidate = TypedArrayDirectEntryAbiCandidate {
        object_payload_slots: vec![0],
        numeric_payload_slots: vec![1, 4, 5, 6, 7, 8, 9, 10],
        receiver_slots: vec![0],
        bound_slot: 1,
        index_state_slots: vec![5, 6],
        accumulator_slot: 4,
        final_writeback_slots: vec![4, 5, 6],
        return_slot: 4,
        dropped_dead_non_numeric_slots: vec![2, 3],
    };

    assert_eq!(candidate.narrow_payload_slots(), vec![0, 4, 5, 6]);
    assert_eq!(
        candidate.nested_reduction_payload_slots(),
        vec![0, 1, 4, 5, 6]
    );
}

#[test]
fn typed_array_direct_entry_abi_rejects_live_non_numeric_slots() {
    let specs = [rusty_js_jit::TypedArrayKindSpec {
        receiver_slot: 0,
        kind: 4,
    }];

    assert_eq!(
        typed_array_direct_entry_abi_candidate(
            &specs,
            &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10],
            &[2, 3, 9, 10],
            &[4, 6],
            &[5, 10, 9, 4],
            0,
            false,
        ),
        None
    );
}

#[test]
fn typed_array_direct_entry_abi_rejects_ws_byte_mask_continuation_shape() {
    let specs = [
        rusty_js_jit::TypedArrayKindSpec {
            receiver_slot: 9,
            kind: 6,
        },
        rusty_js_jit::TypedArrayKindSpec {
            receiver_slot: 10,
            kind: 6,
        },
        rusty_js_jit::TypedArrayKindSpec {
            receiver_slot: 16,
            kind: 6,
        },
    ];

    assert_eq!(
        typed_array_direct_entry_abi_candidate(
            &specs,
            &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10],
            &[1, 2, 3, 4, 5, 6],
            &[4, 5, 6],
            &[14, 22, 21, 7, 8, 11],
            0,
            false,
        ),
        None
    );
    assert_eq!(
        typed_array_direct_entry_abi_candidate_or_refusal(
            &specs,
            &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10],
            &[1, 2, 3, 4, 5, 6],
            &[4, 5, 6],
            &[14, 22, 21, 7, 8, 11],
            0,
            false,
        ),
        Err(TypedArrayDirectEntryAbiRefusal::MultiReceiverMultiLiveContinuation)
    );
    assert_eq!(
        TypedArrayDirectEntryAbiRefusal::MultiReceiverMultiLiveContinuation.next_owner(),
        "typed-array-multi-receiver-multi-accumulator-continuation-contract"
    );
}

#[test]
fn typed_array_direct_entry_abi_routes_site320_multi_receiver_continuation() {
    let specs = [
        rusty_js_jit::TypedArrayKindSpec {
            receiver_slot: 0,
            kind: 1,
        },
        rusty_js_jit::TypedArrayKindSpec {
            receiver_slot: 1,
            kind: 2,
        },
        rusty_js_jit::TypedArrayKindSpec {
            receiver_slot: 2,
            kind: 4,
        },
    ];

    assert_eq!(
        typed_array_direct_entry_abi_candidate_or_refusal(
            &specs,
            &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10],
            &[8, 9, 10],
            &[4, 5, 6],
            &[4, 5, 0],
            0,
            false,
        ),
        Err(TypedArrayDirectEntryAbiRefusal::MultiReceiverMultiLiveContinuation)
    );
    assert_eq!(
        TypedArrayDirectEntryAbiRefusal::MultiReceiverMultiLiveContinuation.as_str(),
        "multi-receiver-multi-live-continuation"
    );
    assert_eq!(
        TypedArrayDirectEntryAbiRefusal::MultiReceiverMultiLiveContinuation.next_owner(),
        "typed-array-multi-receiver-multi-accumulator-continuation-contract"
    );
}

#[test]
fn typed_array_multi_receiver_continuation_classifies_site320_roles() {
    let specs = [
        rusty_js_jit::TypedArrayKindSpec {
            receiver_slot: 0,
            kind: 1,
        },
        rusty_js_jit::TypedArrayKindSpec {
            receiver_slot: 1,
            kind: 2,
        },
        rusty_js_jit::TypedArrayKindSpec {
            receiver_slot: 2,
            kind: 4,
        },
    ];

    assert_eq!(
        typed_array_multi_receiver_continuation_candidate(
            &specs,
            &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10],
            &[8, 9, 10],
            &[4, 5, 6],
            &[4, 5, 0],
            0,
            false,
        ),
        Some(TypedArrayMultiReceiverContinuationCandidate {
            structural_entry_payload_slots: None,
            structural_post_write_resumes: None,
            receiver_slots: vec![0, 1, 2],
            accumulator_slots: vec![4, 5],
            post_loop_receiver_slots: vec![0],
            index_state_slots: vec![6],
            final_writeback_slots: vec![4, 5, 6],
            post_loop_live_slots: vec![4, 5, 0],
            dropped_dead_non_numeric_slots: vec![8, 9, 10],
        })
    );
}

#[test]
fn typed_array_multi_receiver_continuation_payload_covers_roles_only() {
    let candidate = TypedArrayMultiReceiverContinuationCandidate {
        structural_entry_payload_slots: None,
        structural_post_write_resumes: None,
        receiver_slots: vec![0, 1, 2],
        accumulator_slots: vec![4, 5],
        post_loop_receiver_slots: vec![0],
        index_state_slots: vec![6],
        final_writeback_slots: vec![4, 5, 6],
        post_loop_live_slots: vec![4, 5, 0],
        dropped_dead_non_numeric_slots: vec![8, 9, 10],
    };

    assert_eq!(candidate.payload_slots(), vec![0, 1, 2, 4, 5, 6]);
}

#[test]
fn typed_array_multi_receiver_continuation_rejects_unclassified_ws_shape() {
    let specs = [
        rusty_js_jit::TypedArrayKindSpec {
            receiver_slot: 9,
            kind: 6,
        },
        rusty_js_jit::TypedArrayKindSpec {
            receiver_slot: 10,
            kind: 6,
        },
        rusty_js_jit::TypedArrayKindSpec {
            receiver_slot: 16,
            kind: 6,
        },
    ];

    assert_eq!(
        typed_array_multi_receiver_continuation_candidate(
            &specs,
            &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10],
            &[1, 2, 3, 4, 5, 6],
            &[4, 5, 6],
            &[14, 22, 21, 7, 8, 11],
            0,
            false,
        ),
        None
    );
}

fn site320_multi_receiver_continuation_candidate() -> TypedArrayMultiReceiverContinuationCandidate {
    TypedArrayMultiReceiverContinuationCandidate {
        structural_entry_payload_slots: None,
        structural_post_write_resumes: None,
        receiver_slots: vec![0, 1, 2],
        accumulator_slots: vec![4, 5],
        post_loop_receiver_slots: vec![0],
        index_state_slots: vec![6],
        final_writeback_slots: vec![4, 5, 6],
        post_loop_live_slots: vec![4, 5, 0],
        dropped_dead_non_numeric_slots: vec![8, 9, 10],
    }
}

fn site320_indexed_post_write_deopt_site() -> rusty_js_jit::deopt::DeoptSite {
    rusty_js_jit::deopt::DeoptSite {
        reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout {
            helper_id: rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_INDEXED_POST_WRITE,
        },
        resume_pc: 59,
        live_locals: [0u16, 1, 2, 4, 5, 6, 7]
            .iter()
            .copied()
            .map(|slot| rusty_js_jit::deopt::DeoptLiveLocal {
                interp_slot: slot,
                jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
            })
            .collect(),
        stack_depth: 0,
        stack_slots: Vec::new(),
    }
}

fn site320_indexed_post_write_deopt_candidate(
) -> rusty_js_jit::translator::IndexedPostWriteDeoptSiteCandidate {
    rusty_js_jit::translator::IndexedPostWriteDeoptSiteCandidate {
        resume_pc: 59,
        live_local_slots: vec![0, 1, 2, 4, 5, 6, 7],
        argument_register_slots: vec![0, 1, 2, 4, 5, 6, 7],
        f64_bitcast_local_slots: vec![5],
        expression_stack_value_discarded: true,
        fixed_register_arg_capacity: 4,
        overflow_local_slots: vec![5, 6, 7],
        requires_spill_payload: true,
        call_frame_register_capacity: 8,
        memory_payload_local_slots: Vec::new(),
        requires_memory_payload: false,
        deopt_live_local_table: vec![
            rusty_js_jit::deopt::DeoptLiveLocal {
                interp_slot: 0,
                jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
            },
            rusty_js_jit::deopt::DeoptLiveLocal {
                interp_slot: 1,
                jit_location: rusty_js_jit::deopt::JitLocation::Register(1),
            },
            rusty_js_jit::deopt::DeoptLiveLocal {
                interp_slot: 2,
                jit_location: rusty_js_jit::deopt::JitLocation::Register(2),
            },
            rusty_js_jit::deopt::DeoptLiveLocal {
                interp_slot: 4,
                jit_location: rusty_js_jit::deopt::JitLocation::Register(3),
            },
            rusty_js_jit::deopt::DeoptLiveLocal {
                interp_slot: 5,
                jit_location: rusty_js_jit::deopt::JitLocation::Register(4),
            },
            rusty_js_jit::deopt::DeoptLiveLocal {
                interp_slot: 6,
                jit_location: rusty_js_jit::deopt::JitLocation::Register(5),
            },
            rusty_js_jit::deopt::DeoptLiveLocal {
                interp_slot: 7,
                jit_location: rusty_js_jit::deopt::JitLocation::StackSlot(0),
            },
        ],
        stack_depth: 0,
    }
}

#[test]
fn typed_array_multi_receiver_runtime_publication_admits_site320_metadata() {
    let candidate = site320_multi_receiver_continuation_candidate();
    let deopt_sites = vec![site320_indexed_post_write_deopt_site()];

    let admission = typed_array_multi_receiver_runtime_publication_admission(
        &candidate,
        &[0usize, 1, 2, 4, 5, 6],
        &[0usize, 1, 2],
        &[4usize, 5, 6],
        Some(6),
        None,
        &deopt_sites,
    )
    .expect("site320 metadata should be publication-admissible");

    assert_eq!(admission.payload_slots, vec![0, 1, 2, 4, 5, 6]);
    assert_eq!(admission.object_payload_slots, vec![0, 1, 2]);
    assert_eq!(admission.storeback_slots, vec![4, 5, 6]);
    assert_eq!(admission.deopt_resume_pc, 59);
    assert_eq!(admission.deopt_live_slots, vec![0, 1, 2, 4, 5, 6, 7]);
    assert!(admission.normal_storeback_consumer_ready);
    assert!(admission.deopt_table_publication_ready);
    assert!(!admission.runtime_invocation_enabled);
    assert_eq!(
        admission.next_owner,
        "derive-osr-scalar-storeback-runtime-invoke-deopt-consumer"
    );
}

#[test]
fn typed_array_multi_receiver_runtime_publication_rejects_missing_deopt_resume() {
    let candidate = site320_multi_receiver_continuation_candidate();
    let mut deopt_site = site320_indexed_post_write_deopt_site();
    deopt_site.resume_pc = 57;

    assert_eq!(
        typed_array_multi_receiver_runtime_publication_admission(
            &candidate,
            &[0usize, 1, 2, 4, 5, 6],
            &[0usize, 1, 2],
            &[4usize, 5, 6],
            Some(6),
            None,
            &[deopt_site],
        ),
        None
    );
}

#[test]
fn typed_array_multi_receiver_forced_edge_preflight_accepts_expression_snapshot_candidate() {
    let candidate = site320_indexed_post_write_deopt_candidate();
    let invoke_kind = OsrInvokeKind::GenericMixedScalarReturn {
        payload_slots: vec![0, 1, 2, 4, 5, 6],
        i64_payload_slots: Vec::new(),
        object_payload_slots: vec![0, 1, 2],
    };

    assert!(typed_array_multi_receiver_forced_edge_preflight_admitted(
        320,
        &invoke_kind,
        &candidate,
        true,
    ));
}

#[test]
fn structural_published_resume_matches_site320_expression_stack_payload() {
    let mut completed = site320_indexed_post_write_deopt_candidate();
    completed.f64_bitcast_local_slots = vec![5, 7];
    completed.deopt_live_local_table[6].jit_location =
        rusty_js_jit::deopt::JitLocation::Register(6);
    let published = site320_indexed_post_write_deopt_candidate();

    assert!(structural_published_resume_matches(&completed, &published));
}

#[test]
fn typed_array_multi_receiver_forced_edge_preflight_rejects_stale_register_candidate() {
    let mut candidate = site320_indexed_post_write_deopt_candidate();
    let live7 = candidate
        .deopt_live_local_table
        .iter_mut()
        .find(|live| live.interp_slot == 7)
        .expect("local 7");
    live7.jit_location = rusty_js_jit::deopt::JitLocation::Register(6);
    let invoke_kind = OsrInvokeKind::GenericMixedScalarReturn {
        payload_slots: vec![0, 1, 2, 4, 5, 6],
        i64_payload_slots: Vec::new(),
        object_payload_slots: vec![0, 1, 2],
    };

    assert!(!typed_array_multi_receiver_forced_edge_preflight_admitted(
        320,
        &invoke_kind,
        &candidate,
        true,
    ));
}

fn site320_runtime_publication_admission() -> TypedArrayMultiReceiverRuntimePublicationAdmission {
    let candidate = site320_multi_receiver_continuation_candidate();
    let deopt_sites = vec![site320_indexed_post_write_deopt_site()];
    typed_array_multi_receiver_runtime_publication_admission(
        &candidate,
        &[0usize, 1, 2, 4, 5, 6],
        &[0usize, 1, 2],
        &[4usize, 5, 6],
        Some(6),
        None,
        &deopt_sites,
    )
    .expect("site320 publication admission")
}

#[test]
fn typed_array_multi_receiver_runtime_invoke_consumer_admits_normal_return_shape() {
    let admission = site320_runtime_publication_admission();
    let locals = vec![
        Value::Object(rusty_js_gc::ObjectId(10)),
        Value::Object(rusty_js_gc::ObjectId(11)),
        Value::Object(rusty_js_gc::ObjectId(12)),
        Value::Undefined,
        Value::Number(1.0),
        Value::Number(2.0),
        Value::Number(3.0),
        Value::Number(4.0),
    ];

    let invoke = typed_array_multi_receiver_runtime_invoke_consumer_admission(&admission, &locals);

    assert!(invoke.payload_ready);
    assert!(invoke.storeback_ready);
    assert!(invoke.normal_return_storeback_ready);
    assert!(!invoke.helper_bailout_consumer_ready);
    assert_eq!(invoke.first_bad_payload_slot, None);
    assert_eq!(invoke.first_bad_storeback_slot, None);
    assert_eq!(
        invoke.next_owner,
        "derive-indexed-post-write-helper-bailout-continuation-consumer"
    );
}

#[test]
fn typed_array_multi_receiver_runtime_invoke_consumer_rejects_bad_receiver_payload() {
    let admission = site320_runtime_publication_admission();
    let locals = vec![
        Value::Number(10.0),
        Value::Object(rusty_js_gc::ObjectId(11)),
        Value::Object(rusty_js_gc::ObjectId(12)),
        Value::Undefined,
        Value::Number(1.0),
        Value::Number(2.0),
        Value::Number(3.0),
        Value::Number(4.0),
    ];

    let invoke = typed_array_multi_receiver_runtime_invoke_consumer_admission(&admission, &locals);

    assert!(!invoke.payload_ready);
    assert!(invoke.storeback_ready);
    assert!(!invoke.normal_return_storeback_ready);
    assert_eq!(invoke.first_bad_payload_slot, Some(0));
    assert_eq!(
        invoke.next_owner,
        "repair-site320-runtime-payload-or-storeback-admission"
    );
}

#[test]
fn typed_array_multi_receiver_helper_bailout_continuation_consumer_accepts_site320_state() {
    let admission = site320_runtime_publication_admission();
    let state = rusty_js_jit::DeoptRecoveredState {
        reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout {
            helper_id: rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_INDEXED_POST_WRITE,
        },
        resume_pc: 59,
        local_values: vec![(0, 10), (1, 11), (2, 12), (4, 1), (5, 2), (6, 3), (7, 4)],
        stack_values: Vec::new(),
    };

    let consumer =
        typed_array_multi_receiver_helper_bailout_continuation_consumer(&admission, &state)
            .expect("site320 indexed-post-write bailout state should be consumable");

    assert_eq!(consumer.resume_pc, 59);
    assert_eq!(consumer.object_local_slots, vec![0, 1, 2]);
    assert_eq!(consumer.numeric_local_slots, vec![4, 5, 6, 7]);
    assert_eq!(consumer.storeback_slots, vec![4, 5, 6]);
    assert_eq!(consumer.materialized_local_slots, vec![0, 1, 2, 4, 5, 6, 7]);
    assert!(consumer.stack_empty);
    assert!(!consumer.committed_write_replay_required);
    assert!(consumer.ready_for_runtime_probe);
    assert_eq!(
        consumer.next_owner,
        "run-site320-forced-trip-probe-under-optin"
    );
}

#[test]
fn typed_array_multi_receiver_restore_plan_preserves_site320_slot7_expression_payload() {
    let admission = site320_runtime_publication_admission();
    let slot5_value = 3652.0_f64;
    let state = rusty_js_jit::DeoptRecoveredState {
        reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout {
            helper_id: rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_INDEXED_POST_WRITE,
        },
        resume_pc: 59,
        local_values: vec![
            (0, 10),
            (1, 11),
            (2, 12),
            (4, 543688),
            (5, slot5_value.to_bits() as i64),
            (6, 1000),
            (7, 45),
        ],
        stack_values: Vec::new(),
    };
    let consumer =
        typed_array_multi_receiver_helper_bailout_continuation_consumer(&admission, &state)
            .expect("site320 indexed-post-write bailout state should be consumable");
    let snapshot = vec![
        Value::Object(rusty_js_gc::ObjectId(10)),
        Value::Object(rusty_js_gc::ObjectId(11)),
        Value::Object(rusty_js_gc::ObjectId(12)),
        Value::Undefined,
        Value::Number(1.0),
        Value::Number(2.0),
        Value::Number(3.0),
        Value::Number(4.0),
    ];

    let restore_plan =
        typed_array_multi_receiver_restore_plan(&consumer, &snapshot, &state.local_values, &[5], 8);

    assert_eq!(
        restore_plan.restored_object_slots,
        vec![0usize, 1, 2],
        "site320 restores the three typed-array receivers from the frame snapshot"
    );
    assert_eq!(
        restore_plan.restored_numeric_slots,
        vec![4usize, 5, 6, 7],
        "site320 must materialize the live numeric continuation locals"
    );
    assert_eq!(
        restore_plan.restored_numeric_values,
        vec![
            (4usize, Value::Number(543688.0)),
            (5usize, Value::Number(slot5_value)),
            (6usize, Value::Number(1000.0)),
            (7usize, Value::Number(45.0)),
        ],
        "slot5 is the f64-bitcast payload while slot7 remains the committed integer index expression payload"
    );

    let witness = typed_array_multi_receiver_forced_trip_parity_witness(
        &restore_plan.restored_numeric_slots,
        &restore_plan.restored_numeric_values,
        &[5],
    );
    assert!(witness.restored_numeric_shape_clean);
    assert!(witness.slot5_f64_bitcast_clean);
    assert!(witness.slot7_expression_payload_clean);
    assert!(witness.opt_in_parity_clean);
    assert!(witness.substrate_internal_fire_proof);
    assert_eq!(
        witness.next_owner,
        "collect-site320-cost-and-adjacent-row-policy-evidence"
    );
}

#[test]
fn typed_array_multi_receiver_helper_bailout_continuation_consumer_rejects_bad_state() {
    let admission = site320_runtime_publication_admission();
    let mut state = rusty_js_jit::DeoptRecoveredState {
        reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout {
            helper_id: rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_INDEXED_POST_WRITE,
        },
        resume_pc: 59,
        local_values: vec![(0, 10), (1, 11), (2, 12), (4, 1), (5, 2), (6, 3)],
        stack_values: Vec::new(),
    };
    assert_eq!(
        typed_array_multi_receiver_helper_bailout_continuation_consumer(&admission, &state),
        None
    );

    state.local_values.push((7, 4));
    state.stack_values.push((0, 99));
    assert_eq!(
        typed_array_multi_receiver_helper_bailout_continuation_consumer(&admission, &state),
        None
    );

    state.stack_values.clear();
    state.reason = rusty_js_jit::DeoptReason::IntegerOverflow { op_pc: 57 };
    assert_eq!(
        typed_array_multi_receiver_helper_bailout_continuation_consumer(&admission, &state),
        None
    );
}

#[test]
fn direct_object_field_rmw_pre_write_runtime_resume_policy_rejects_default_execution() {
    let state = rusty_js_jit::DeoptRecoveredState {
        reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout {
            helper_id: rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
        },
        resume_pc: 249,
        local_values: vec![
            (0, 0),
            (1, 20),
            (2, 0),
            (3, 17),
            (4, 1),
            (5, 18),
            (6, 2),
            (7, 3),
            (8, 4),
            (10, 5),
        ],
        stack_values: vec![(0, 17), (1, 0)],
    };

    let policy = direct_object_field_rmw_pre_write_runtime_resume_consumer_policy(
        &state,
        &[0, 3, 5],
        &[1, 2, 4, 6, 7, 8, 10],
    )
    .expect("direct object-field RMW pre-write state should classify");

    assert_eq!(policy.resume_pc, 249);
    assert_eq!(policy.object_local_slots, vec![0, 3, 5]);
    assert_eq!(policy.numeric_local_slots, vec![1, 2, 4, 6, 7, 8, 10]);
    assert_eq!(
        policy.materialized_local_slots,
        vec![0, 1, 2, 3, 4, 5, 6, 7, 8, 10]
    );
    assert_eq!(policy.stack_value_count, 2);
    assert!(policy.stack_contains_receiver_value_operands);
    assert!(policy.side_effecting_prefix_commits_before_deopt);
    assert!(policy.whole_call_fallback_duplicates_prefix_writes);
    assert!(!policy.current_default_runframe_allowed);
    assert!(policy.requires_deopt_state_resume);
    assert!(policy.requires_mixed_domain_value_recovery);
    assert!(!policy.ready_for_execution);
    assert_eq!(
        policy.next_owner,
        "derive-standard-entry-mixed-domain-deopt-state-resume-consumer"
    );
}

#[test]
fn direct_object_field_rmw_mixed_domain_deopt_values_restore_snapshot_objects() {
    let state = rusty_js_jit::DeoptRecoveredState {
        reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout {
            helper_id: rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
        },
        resume_pc: 249,
        local_values: vec![(0, 0), (1, 20), (3, 17), (5, 18), (8, 4), (10, 5)],
        stack_values: vec![(0, 17), (1, 3.25f64.to_bits() as i64)],
    };
    let snapshot = vec![
        Value::Object(rusty_js_gc::ObjectId(10)),
        Value::Number(1.0),
        Value::Undefined,
        Value::Object(rusty_js_gc::ObjectId(17)),
        Value::Undefined,
        Value::Object(rusty_js_gc::ObjectId(18)),
        Value::Undefined,
        Value::Undefined,
        Value::Number(8.0),
        Value::Undefined,
        Value::Number(10.0),
    ];

    let values = direct_object_field_rmw_mixed_domain_deopt_values(
        &state,
        &snapshot,
        &[0, 3, 5],
        &[1, 8, 10],
        &[],
        &[0],
        &[1],
        &[],
    )
    .expect("mixed-domain object-field RMW deopt payload should materialize");

    assert_eq!(values.resume_pc, 249);
    assert_eq!(values.restored_object_local_slots, vec![0, 3, 5]);
    assert_eq!(values.restored_numeric_local_slots, vec![1, 8, 10]);
    assert_eq!(values.object_stack_indices, vec![0]);
    assert_eq!(values.f64_bits_stack_indices, vec![1]);
    assert!(values.owned_string_stack_indices.is_empty());
    assert_eq!(
        values.local_values,
        vec![
            (0, Value::Object(rusty_js_gc::ObjectId(10))),
            (1, Value::Number(20.0)),
            (3, Value::Object(rusty_js_gc::ObjectId(17))),
            (5, Value::Object(rusty_js_gc::ObjectId(18))),
            (8, Value::Number(4.0)),
            (10, Value::Number(5.0)),
        ]
    );
    assert_eq!(
        values.stack_values,
        vec![
            Value::Object(rusty_js_gc::ObjectId(17)),
            Value::Number(3.25),
        ]
    );
    assert!(values.preserves_side_effecting_prefix);
    assert!(values.ready_for_frame_resume);
    assert!(!values.ready_for_default_execution);
    assert_eq!(
        values.next_owner,
        "derive-standard-entry-frame-resume-callsite"
    );
}

#[test]
fn direct_object_field_rmw_mixed_domain_deopt_values_restore_owned_string_stack_lane() {
    let mut owned_strings = OsrOwnedStringResults::default();
    let handle = owned_strings
        .push(std::rc::Rc::new(crate::value::JsString::from(
            String::from("token"),
        )))
        .to_bits() as i64;
    set_current_osr_owned_string_results(&mut owned_strings);

    let state = rusty_js_jit::DeoptRecoveredState {
        reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout {
            helper_id: rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
        },
        resume_pc: 222,
        local_values: vec![(0, 1), (1, 2)],
        stack_values: vec![
            (0, 1.25f64.to_bits() as i64),
            (1, 2.5f64.to_bits() as i64),
            (2, 7),
            (3, handle),
        ],
    };
    let snapshot = vec![Value::Number(1.0), Value::Number(2.0)];

    let values = direct_object_field_rmw_mixed_domain_deopt_values(
        &state,
        &snapshot,
        &[],
        &[0, 1],
        &[],
        &[],
        &[0, 1],
        &[3],
    )
    .expect("owned-string stack lane should materialize");

    clear_current_osr_owned_string_results();

    assert_eq!(values.resume_pc, 222);
    assert_eq!(values.f64_bits_stack_indices, vec![0, 1]);
    assert_eq!(values.owned_string_stack_indices, vec![3]);
    assert_eq!(
        values.stack_values,
        vec![
            Value::Number(1.25),
            Value::Number(2.5),
            Value::Number(7.0),
            Value::String(std::rc::Rc::new(crate::value::JsString::from(
                String::from("token",)
            ))),
        ]
    );
    assert!(values.ready_for_frame_resume);
    assert!(!values.ready_for_default_execution);
}

#[test]
fn direct_object_field_rmw_mixed_domain_deopt_values_restore_stackless_postwrite_locals() {
    let state = rusty_js_jit::DeoptRecoveredState {
        reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout {
            helper_id: rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
        },
        resume_pc: 199,
        local_values: vec![(0, 10), (6, 42)],
        stack_values: Vec::new(),
    };
    let snapshot = vec![
        Value::Number(0.0),
        Value::Undefined,
        Value::Undefined,
        Value::Undefined,
        Value::Undefined,
        Value::Undefined,
        Value::Number(0.0),
    ];

    let values = direct_object_field_rmw_mixed_domain_deopt_values(
        &state,
        &snapshot,
        &[],
        &[0, 6],
        &[],
        &[],
        &[],
        &[],
    )
    .expect("stackless postwrite RMW locals should materialize");

    assert_eq!(values.resume_pc, 199);
    assert!(values.restored_object_local_slots.is_empty());
    assert_eq!(values.restored_numeric_local_slots, vec![0, 6]);
    assert_eq!(
        values.local_values,
        vec![(0, Value::Number(10.0)), (6, Value::Number(42.0))]
    );
    assert!(values.stack_values.is_empty());
    assert!(values.ready_for_frame_resume);
}

#[test]
fn direct_object_field_rmw_mixed_domain_deopt_values_refuses_raw_object_local_carrier() {
    let state = rusty_js_jit::DeoptRecoveredState {
        reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout {
            helper_id: rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
        },
        resume_pc: 249,
        local_values: vec![(3, 17)],
        stack_values: Vec::new(),
    };
    let snapshot = vec![
        Value::Undefined,
        Value::Undefined,
        Value::Undefined,
        Value::Number(17.0),
    ];

    let values = direct_object_field_rmw_mixed_domain_deopt_values(
        &state,
        &snapshot,
        &[3],
        &[],
        &[],
        &[],
        &[],
        &[],
    );

    assert_eq!(values, None);
}

#[test]
fn direct_object_field_rmw_standard_entry_frame_resume_callsite_admits_default_consumer() {
    let state = rusty_js_jit::DeoptRecoveredState {
        reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout {
            helper_id: rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
        },
        resume_pc: 249,
        local_values: vec![(0, 0), (1, 20), (3, 17)],
        stack_values: vec![(0, 17), (1, 3.25f64.to_bits() as i64)],
    };
    let snapshot = vec![
        Value::Object(rusty_js_gc::ObjectId(10)),
        Value::Number(1.0),
        Value::Undefined,
        Value::Object(rusty_js_gc::ObjectId(17)),
    ];
    let values = direct_object_field_rmw_mixed_domain_deopt_values(
        &state,
        &snapshot,
        &[0, 3],
        &[1],
        &[],
        &[0],
        &[1],
        &[],
    )
    .expect("mixed-domain values");

    let unarmed =
        direct_object_field_rmw_standard_entry_frame_resume_callsite(&values, true, false, false);
    assert!(!unarmed.ready_for_opt_in_probe);
    assert!(!unarmed.ready_for_default_execution);
    assert_eq!(
        unarmed.next_owner,
        "derive-standard-entry-frame-resume-callsite-inputs"
    );

    let armed =
        direct_object_field_rmw_standard_entry_frame_resume_callsite(&values, true, true, false);
    assert_eq!(armed.resume_pc, 249);
    assert!(armed.snapshot_available);
    assert!(armed.opt_in_resume_enabled);
    assert!(!armed.default_execution_enabled);
    assert!(armed.mixed_domain_values_ready);
    assert_eq!(armed.restored_local_count, 3);
    assert_eq!(armed.restored_stack_count, 2);
    assert!(armed.no_whole_call_replay);
    assert!(armed.ready_for_opt_in_probe);
    assert!(!armed.ready_for_default_execution);
    assert_eq!(
        armed.next_owner,
        "wire-standard-entry-object-field-rmw-forced-trip-resume-probe"
    );

    let default_attempt =
        direct_object_field_rmw_standard_entry_frame_resume_callsite(&values, true, true, true);
    assert!(!default_attempt.ready_for_opt_in_probe);
    assert!(default_attempt.ready_for_default_execution);
    assert_eq!(
        default_attempt.next_owner,
        "standard-entry-object-field-rmw-runtime-resume-consumer"
    );
}

fn direct_object_field_rmw_prewrite_deopt_site(resume_pc: u32) -> rusty_js_jit::deopt::DeoptSite {
    rusty_js_jit::deopt::DeoptSite {
        reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout {
            helper_id: rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
        },
        resume_pc,
        live_locals: [0u16, 1, 3]
            .iter()
            .copied()
            .map(|slot| rusty_js_jit::deopt::DeoptLiveLocal {
                interp_slot: slot,
                jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
            })
            .collect(),
        stack_depth: 2,
        stack_slots: vec![
            rusty_js_jit::deopt::DeoptLiveLocal {
                interp_slot: 0,
                jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
            },
            rusty_js_jit::deopt::DeoptLiveLocal {
                interp_slot: 1,
                jit_location: rusty_js_jit::deopt::JitLocation::Register(1),
            },
        ],
    }
}

#[test]
fn direct_object_field_rmw_forced_trip_probe_admission_accepts_published_domain_map() {
    let state = rusty_js_jit::DeoptRecoveredState {
        reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout {
            helper_id: rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
        },
        resume_pc: 249,
        local_values: vec![(0, 10), (1, 20), (3, 17)],
        stack_values: vec![(0, 17), (1, 3.25f64.to_bits() as i64)],
    };
    let snapshot = vec![
        Value::Object(rusty_js_gc::ObjectId(10)),
        Value::Number(1.0),
        Value::Undefined,
        Value::Object(rusty_js_gc::ObjectId(17)),
    ];
    let values = direct_object_field_rmw_mixed_domain_deopt_values(
        &state,
        &snapshot,
        &[0, 3],
        &[1],
        &[],
        &[0],
        &[1],
        &[],
    )
    .expect("mixed-domain values");
    let callsite =
        direct_object_field_rmw_standard_entry_frame_resume_callsite(&values, true, true, false);
    let domain_map = rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
        resume_pc: 249,
        object_local_slots: vec![0, 3],
        numeric_local_slots: vec![1],
        f64_bits_local_slots: vec![],
        owned_string_local_slots: vec![],
        materialized_local_slots: vec![0, 1, 3],
        object_stack_indices: vec![0],
        f64_bits_stack_indices: vec![1],
        owned_string_stack_indices: Vec::new(),
        ready_for_mixed_domain_frame_snapshot: true,
    };
    let deopt_sites = vec![direct_object_field_rmw_prewrite_deopt_site(249)];

    let admission = direct_object_field_rmw_forced_trip_probe_admission(
        &callsite,
        &values,
        &domain_map,
        &deopt_sites,
        true,
        false,
    )
    .expect("forced-trip probe admission");

    assert_eq!(admission.resume_pc, 249);
    assert_eq!(admission.object_local_slots, vec![0, 3]);
    assert_eq!(admission.numeric_local_slots, vec![1]);
    assert_eq!(admission.materialized_local_slots, vec![0, 1, 3]);
    assert_eq!(admission.object_stack_indices, vec![0]);
    assert_eq!(admission.f64_bits_stack_indices, vec![1]);
    assert!(admission.force_edge_requested);
    assert!(admission.probe_opt_in_required);
    assert!(!admission.default_execution_enabled);
    assert!(admission.ready_for_forced_trip_probe);
    assert!(!admission.ready_for_default_execution);
    assert_eq!(
        admission.next_owner,
        "run-object-field-rmw-forced-trip-resume-probe-under-optin"
    );
}

#[test]
fn direct_object_field_rmw_forced_trip_probe_admission_accepts_default_consumer() {
    let state = rusty_js_jit::DeoptRecoveredState {
        reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout {
            helper_id: rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
        },
        resume_pc: 249,
        local_values: vec![(0, 10), (1, 20), (3, 17)],
        stack_values: vec![(0, 17), (1, 3.25f64.to_bits() as i64)],
    };
    let snapshot = vec![
        Value::Object(rusty_js_gc::ObjectId(10)),
        Value::Number(1.0),
        Value::Undefined,
        Value::Object(rusty_js_gc::ObjectId(17)),
    ];
    let values = direct_object_field_rmw_mixed_domain_deopt_values(
        &state,
        &snapshot,
        &[0, 3],
        &[1],
        &[],
        &[0],
        &[1],
        &[],
    )
    .expect("mixed-domain values");
    let callsite =
        direct_object_field_rmw_standard_entry_frame_resume_callsite(&values, true, true, true);
    let domain_map = rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
        resume_pc: 249,
        object_local_slots: vec![0, 3],
        numeric_local_slots: vec![1],
        f64_bits_local_slots: vec![],
        owned_string_local_slots: vec![],
        materialized_local_slots: vec![0, 1, 3],
        object_stack_indices: vec![0],
        f64_bits_stack_indices: vec![1],
        owned_string_stack_indices: Vec::new(),
        ready_for_mixed_domain_frame_snapshot: true,
    };
    let deopt_sites = vec![direct_object_field_rmw_prewrite_deopt_site(249)];

    let admission = direct_object_field_rmw_forced_trip_probe_admission(
        &callsite,
        &values,
        &domain_map,
        &deopt_sites,
        true,
        true,
    )
    .expect("default consumer admission");
    assert!(admission.default_execution_enabled);
    assert!(admission.ready_for_default_execution);
    assert!(!admission.probe_opt_in_required);
    assert_eq!(
        admission.next_owner,
        "standard-entry-object-field-rmw-runtime-resume-consumer"
    );
}

#[test]
fn direct_object_field_rmw_snapshot_rooted_local_consumer_admits_local3_under_optin_only() {
    let state = rusty_js_jit::DeoptRecoveredState {
        reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout {
            helper_id: rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
        },
        resume_pc: 102,
        local_values: vec![(1, 320), (2, 17), (3, 99), (4, 100)],
        stack_values: Vec::new(),
    };
    let snapshot = vec![
        Value::Undefined,
        Value::Number(0.0),
        Value::Number(0.0),
        Value::Object(rusty_js_gc::ObjectId(99)),
        Value::Object(rusty_js_gc::ObjectId(100)),
    ];
    let values = direct_object_field_rmw_mixed_domain_deopt_values(
        &state,
        &snapshot,
        &[3, 4],
        &[1, 2],
        &[],
        &[],
        &[],
        &[],
    )
    .expect("site150 rooted object locals should materialize from snapshot");
    let callsite =
        direct_object_field_rmw_standard_entry_frame_resume_callsite(&values, true, true, false);
    let domain_map = rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
        resume_pc: 102,
        object_local_slots: vec![3, 4],
        numeric_local_slots: vec![1, 2],
        f64_bits_local_slots: vec![],
        owned_string_local_slots: vec![],
        materialized_local_slots: vec![1, 2, 3, 4],
        object_stack_indices: vec![],
        f64_bits_stack_indices: vec![],
        owned_string_stack_indices: Vec::new(),
        ready_for_mixed_domain_frame_snapshot: true,
    };
    let deopt_sites = vec![rusty_js_jit::deopt::DeoptSite {
        reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout {
            helper_id: rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
        },
        resume_pc: 102,
        live_locals: vec![
            rusty_js_jit::deopt::DeoptLiveLocal {
                interp_slot: 2,
                jit_location: rusty_js_jit::deopt::JitLocation::StackSlot(0),
            },
            rusty_js_jit::deopt::DeoptLiveLocal {
                interp_slot: 3,
                jit_location: rusty_js_jit::deopt::JitLocation::StackSlot(8),
            },
        ],
        stack_depth: 0,
        stack_slots: Vec::new(),
    }];
    let admission = direct_object_field_rmw_forced_trip_probe_admission(
        &callsite,
        &values,
        &domain_map,
        &deopt_sites,
        true,
        false,
    )
    .expect("opt-in forced-trip admission should hold");

    let consumer = direct_object_field_rmw_snapshot_rooted_local_resume_consumer(
        &values, &callsite, &admission, 3,
    )
    .expect("rooted local3 resume consumer should classify");

    assert_eq!(consumer.resume_pc, 102);
    assert_eq!(consumer.required_object_local_slot, 3);
    assert_eq!(consumer.rooted_object_id, rusty_js_gc::ObjectId(99));
    assert_eq!(consumer.restored_object_local_slots, vec![3, 4]);
    assert_eq!(consumer.restored_numeric_local_slots, vec![1, 2]);
    assert_eq!(consumer.restored_stack_count, 0);
    assert!(consumer.opt_in_resume_consumer_ready);
    assert!(!consumer.default_execution_allowed);
    assert_eq!(
        consumer.next_owner,
        "run-rooted-local-object-field-rmw-forced-trip-resume-probe"
    );
}

#[test]
fn direct_object_field_rmw_snapshot_rooted_local_consumer_refuses_default_execution() {
    let state = rusty_js_jit::DeoptRecoveredState {
        reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout {
            helper_id: rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
        },
        resume_pc: 102,
        local_values: vec![(1, 320), (2, 17), (3, 99)],
        stack_values: Vec::new(),
    };
    let snapshot = vec![
        Value::Undefined,
        Value::Number(0.0),
        Value::Number(0.0),
        Value::Object(rusty_js_gc::ObjectId(99)),
    ];
    let values = direct_object_field_rmw_mixed_domain_deopt_values(
        &state,
        &snapshot,
        &[3],
        &[1, 2],
        &[],
        &[],
        &[],
        &[],
    )
    .expect("rooted local3 should materialize");
    let callsite =
        direct_object_field_rmw_standard_entry_frame_resume_callsite(&values, true, true, true);
    let domain_map = rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
        resume_pc: 102,
        object_local_slots: vec![3],
        numeric_local_slots: vec![1, 2],
        f64_bits_local_slots: vec![],
        owned_string_local_slots: vec![],
        materialized_local_slots: vec![1, 2, 3],
        object_stack_indices: vec![],
        f64_bits_stack_indices: vec![],
        owned_string_stack_indices: Vec::new(),
        ready_for_mixed_domain_frame_snapshot: true,
    };
    let deopt_sites = vec![rusty_js_jit::deopt::DeoptSite {
        reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout {
            helper_id: rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
        },
        resume_pc: 102,
        live_locals: Vec::new(),
        stack_depth: 0,
        stack_slots: Vec::new(),
    }];
    let admission = direct_object_field_rmw_forced_trip_probe_admission(
        &callsite,
        &values,
        &domain_map,
        &deopt_sites,
        true,
        true,
    )
    .expect("default admission remains separately classified");

    let consumer = direct_object_field_rmw_snapshot_rooted_local_resume_consumer(
        &values, &callsite, &admission, 3,
    );

    assert_eq!(consumer, None);
}

#[test]
fn direct_object_field_rmw_compact_boundary_contract_accepts_stackless_postwrite_shape() {
    let state = rusty_js_jit::DeoptRecoveredState {
        reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout {
            helper_id: rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
        },
        resume_pc: 169,
        local_values: vec![(1, 320), (2, 17), (3, 99), (4, 100)],
        stack_values: Vec::new(),
    };
    let snapshot = vec![
        Value::Undefined,
        Value::Number(0.0),
        Value::Number(0.0),
        Value::Object(rusty_js_gc::ObjectId(99)),
        Value::Object(rusty_js_gc::ObjectId(100)),
    ];
    let values = direct_object_field_rmw_mixed_domain_deopt_values(
        &state,
        &snapshot,
        &[3, 4],
        &[1, 2],
        &[],
        &[],
        &[],
        &[],
    )
    .expect("stackless postwrite object RMW values should materialize");
    let callsite =
        direct_object_field_rmw_standard_entry_frame_resume_callsite(&values, true, true, false);
    let admission = DirectObjectFieldRmwForcedTripProbeAdmission {
        resume_pc: 169,
        object_local_slots: vec![3, 4],
        numeric_local_slots: vec![1, 2],
        materialized_local_slots: vec![1, 2, 3, 4],
        object_stack_indices: Vec::new(),
        f64_bits_stack_indices: Vec::new(),
        owned_string_stack_indices: Vec::new(),
        force_edge_requested: true,
        probe_opt_in_required: true,
        default_execution_enabled: false,
        ready_for_forced_trip_probe: true,
        ready_for_default_execution: false,
        next_owner: "test",
    };
    let mut request = direct_object_field_rmw_resume_request(&values, &callsite, &admission, None);
    request.replay_required = false;
    request.writeback_disposition = "object-field-rmw-postwrite-compact-boundary";

    let contract = direct_object_field_rmw_compact_boundary_contract(&values, &request)
        .expect("stackless postwrite RMW should have a compact boundary contract");

    assert_eq!(contract.resume_pc, 169);
    assert_eq!(contract.object_local_slots, vec![3, 4]);
    assert_eq!(contract.numeric_local_slots, vec![1, 2]);
    assert_eq!(contract.compact_slots, vec![1, 2, 3, 4]);
    assert!(contract.stackless_postwrite_boundary);
    assert!(contract.snapshot_objects_rooted);
    assert!(contract.replay_free_candidate);
    assert!(!contract.ready_for_generated_consumer);
    assert_eq!(
        contract.next_owner,
        "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-CONSUMER"
    );
}

#[test]
fn direct_object_field_rmw_compact_boundary_contract_refuses_stackful_prewrite_shape() {
    let state = rusty_js_jit::DeoptRecoveredState {
        reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout {
            helper_id: rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
        },
        resume_pc: 169,
        local_values: vec![(1, 320), (3, 99)],
        stack_values: vec![(0, 99), (1, 3.25f64.to_bits() as i64)],
    };
    let snapshot = vec![
        Value::Undefined,
        Value::Number(0.0),
        Value::Undefined,
        Value::Object(rusty_js_gc::ObjectId(99)),
    ];
    let values = direct_object_field_rmw_mixed_domain_deopt_values(
        &state,
        &snapshot,
        &[3],
        &[1],
        &[],
        &[0],
        &[1],
        &[],
    )
    .expect("stackful prewrite values should still materialize");
    let callsite =
        direct_object_field_rmw_standard_entry_frame_resume_callsite(&values, true, true, false);
    let admission = DirectObjectFieldRmwForcedTripProbeAdmission {
        resume_pc: 169,
        object_local_slots: vec![3],
        numeric_local_slots: vec![1],
        materialized_local_slots: vec![1, 3],
        object_stack_indices: vec![0],
        f64_bits_stack_indices: vec![1],
        owned_string_stack_indices: Vec::new(),
        force_edge_requested: true,
        probe_opt_in_required: true,
        default_execution_enabled: false,
        ready_for_forced_trip_probe: true,
        ready_for_default_execution: false,
        next_owner: "test",
    };
    let mut request = direct_object_field_rmw_resume_request(&values, &callsite, &admission, None);
    request.replay_required = false;

    assert_eq!(
        direct_object_field_rmw_compact_boundary_contract(&values, &request),
        None
    );
}

#[test]
fn direct_object_field_rmw_compact_generated_consumer_admission_requires_emitter_and_parity() {
    let boundary = DirectObjectFieldRmwCompactBoundaryContract {
        resume_pc: 169,
        object_local_slots: vec![3, 4],
        numeric_local_slots: vec![1, 2],
        compact_slots: vec![1, 2, 3, 4],
        stackless_postwrite_boundary: true,
        snapshot_objects_rooted: true,
        replay_free_candidate: true,
        default_execution_enabled: false,
        ready_for_generated_consumer: false,
        next_owner: "test",
    };

    let missing_emitter =
        direct_object_field_rmw_compact_generated_consumer_admission(&boundary, false, false);
    assert!(missing_emitter.compact_boundary_ready);
    assert!(!missing_emitter.ready_for_generated_execution);
    assert!(!missing_emitter.execute_default);
    assert_eq!(
        missing_emitter.first_missing,
        "direct-object-field-rmw-compact-generated-emitter"
    );
    assert_eq!(
        missing_emitter.next_owner,
        "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-CONSUMER"
    );

    let missing_parity =
        direct_object_field_rmw_compact_generated_consumer_admission(&boundary, true, false);
    assert!(!missing_parity.ready_for_generated_execution);
    assert_eq!(
        missing_parity.first_missing,
        "direct-object-field-rmw-compact-write-sequence-parity"
    );

    let admitted =
        direct_object_field_rmw_compact_generated_consumer_admission(&boundary, true, true);
    assert!(admitted.ready_for_generated_execution);
    assert!(!admitted.execute_default);
    assert_eq!(admitted.compact_slot_count, 4);
    assert_eq!(admitted.object_local_slots, vec![3, 4]);
    assert_eq!(admitted.numeric_local_slots, vec![1, 2]);
    assert_eq!(admitted.first_missing, "tier-f-default-policy-proof");
    assert_eq!(
        admitted.next_owner,
        "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-EXECUTION-PROBE"
    );
}

#[test]
fn product_continuation_entry_certificate_accepts_surface_stress_sites() {
    let helper = rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT;
    let deopt_sites = vec![
        rusty_js_jit::deopt::DeoptSite {
            reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id: helper },
            resume_pc: 71,
            live_locals: vec![rusty_js_jit::deopt::DeoptLiveLocal {
                interp_slot: 3,
                jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
            }],
            stack_depth: 0,
            stack_slots: Vec::new(),
        },
        rusty_js_jit::deopt::DeoptSite {
            reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id: helper },
            resume_pc: 87,
            live_locals: vec![rusty_js_jit::deopt::DeoptLiveLocal {
                interp_slot: 3,
                jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
            }],
            stack_depth: 0,
            stack_slots: Vec::new(),
        },
        rusty_js_jit::deopt::DeoptSite {
            reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id: helper },
            resume_pc: 102,
            live_locals: vec![rusty_js_jit::deopt::DeoptLiveLocal {
                interp_slot: 3,
                jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
            }],
            stack_depth: 2,
            stack_slots: vec![
                rusty_js_jit::deopt::DeoptLiveLocal {
                    interp_slot: 3,
                    jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
                },
                rusty_js_jit::deopt::DeoptLiveLocal {
                    interp_slot: 4,
                    jit_location: rusty_js_jit::deopt::JitLocation::Register(1),
                },
            ],
        },
        rusty_js_jit::deopt::DeoptSite {
            reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id: helper },
            resume_pc: 113,
            live_locals: vec![rusty_js_jit::deopt::DeoptLiveLocal {
                interp_slot: 3,
                jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
            }],
            stack_depth: 2,
            stack_slots: vec![
                rusty_js_jit::deopt::DeoptLiveLocal {
                    interp_slot: 3,
                    jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
                },
                rusty_js_jit::deopt::DeoptLiveLocal {
                    interp_slot: 4,
                    jit_location: rusty_js_jit::deopt::JitLocation::Register(1),
                },
            ],
        },
    ];
    let domain_maps = deopt_sites
        .iter()
        .map(
            |site| rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
                resume_pc: site.resume_pc,
                object_local_slots: vec![3],
                numeric_local_slots: vec![4],
                f64_bits_local_slots: Vec::new(),
                owned_string_local_slots: Vec::new(),
                materialized_local_slots: vec![3, 4],
                object_stack_indices: if site.stack_depth == 0 {
                    Vec::new()
                } else {
                    vec![0]
                },
                f64_bits_stack_indices: if site.stack_depth == 0 {
                    Vec::new()
                } else {
                    vec![1]
                },
                owned_string_stack_indices: Vec::new(),
                ready_for_mixed_domain_frame_snapshot: true,
            },
        )
        .collect::<Vec<_>>();

    let certificate = direct_object_field_rmw_product_continuation_entry_certificate(
        251,
        174,
        256,
        &[3, 4],
        &[3],
        &[4],
        &[4],
        &deopt_sites,
        &domain_maps,
        Some(2),
        true,
        true,
    )
    .expect("surface-stress product continuation should receive an entry certificate");

    assert!(certificate.ready_for_resume_consumer_derivation);
    assert!(!certificate.default_execution_allowed);
    assert_eq!(certificate.object_payload_slot, 3);
    assert_eq!(certificate.numeric_storeback_slot, 4);
    assert_eq!(
        certificate.next_owner,
        "derive-product-continuation-rooted-object-writeback-resume-consumer"
    );
}

#[test]
fn product_continuation_entry_certificate_refuses_non_product_shape() {
    let certificate = direct_object_field_rmw_product_continuation_entry_certificate(
        119,
        36,
        124,
        &[3, 4],
        &[],
        &[3, 4],
        &[4],
        &[],
        &[],
        Some(2),
        true,
        true,
    );

    assert_eq!(certificate, None);
}

#[test]
fn direct_object_field_rmw_tier_f_policy_requires_general_evidence() {
    let state = rusty_js_jit::DeoptRecoveredState {
        reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout {
            helper_id: rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
        },
        resume_pc: 249,
        local_values: vec![(0, 10), (1, 20), (3, 17)],
        stack_values: vec![(0, 17), (1, 3.25f64.to_bits() as i64)],
    };
    let snapshot = vec![
        Value::Object(rusty_js_gc::ObjectId(10)),
        Value::Number(1.0),
        Value::Undefined,
        Value::Object(rusty_js_gc::ObjectId(17)),
    ];
    let values = direct_object_field_rmw_mixed_domain_deopt_values(
        &state,
        &snapshot,
        &[0, 3],
        &[1],
        &[],
        &[0],
        &[1],
        &[],
    )
    .expect("mixed-domain values");
    let callsite =
        direct_object_field_rmw_standard_entry_frame_resume_callsite(&values, true, true, false);
    let domain_map = rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
        resume_pc: 249,
        object_local_slots: vec![0, 3],
        numeric_local_slots: vec![1],
        f64_bits_local_slots: vec![],
        owned_string_local_slots: vec![],
        materialized_local_slots: vec![0, 1, 3],
        object_stack_indices: vec![0],
        f64_bits_stack_indices: vec![1],
        owned_string_stack_indices: Vec::new(),
        ready_for_mixed_domain_frame_snapshot: true,
    };
    let deopt_sites = vec![direct_object_field_rmw_prewrite_deopt_site(249)];
    let admission = direct_object_field_rmw_forced_trip_probe_admission(
        &callsite,
        &values,
        &domain_map,
        &deopt_sites,
        true,
        false,
    )
    .expect("forced-trip admission");

    let refused = direct_object_field_rmw_tier_f_policy_disposition(
        &admission, true, true, false, false, true,
    );
    assert!(refused.structural_prewrite_resume_shape);
    assert!(!refused.default_promotion_allowed);
    assert_eq!(
        refused.policy_result,
        "default-promotion-refused-missing-perturbation-or-neutral-speed-proof"
    );

    let admitted =
        direct_object_field_rmw_tier_f_policy_disposition(&admission, true, true, true, true, true);
    assert!(admitted.default_promotion_allowed);
    assert_eq!(admitted.policy_result, "default-promotion-admissible");
}

#[test]
fn direct_object_field_rmw_iterator_suffix_runtime_resume_consumer_accepts_post_write_state() {
    let state = rusty_js_jit::DeoptRecoveredState {
        reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout {
            helper_id: rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
        },
        resume_pc: 251,
        local_values: vec![(0, 10), (1, 20), (3, 17), (4, 4), (5, 18)],
        stack_values: Vec::new(),
    };
    let deopt_sites = vec![rusty_js_jit::deopt::DeoptSite {
        reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout {
            helper_id: rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
        },
        resume_pc: 251,
        live_locals: [0u16, 1, 3, 4, 5]
            .iter()
            .copied()
            .map(|slot| rusty_js_jit::deopt::DeoptLiveLocal {
                interp_slot: slot,
                jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
            })
            .collect(),
        stack_depth: 0,
        stack_slots: Vec::new(),
    }];

    let consumer = direct_object_field_rmw_iterator_suffix_runtime_resume_consumer(
        &state,
        &deopt_sites,
        &[0, 3, 5],
        &[1, 4],
        251,
        false,
    )
    .expect("post-write iterator suffix state should classify");

    assert_eq!(consumer.resume_pc, 251);
    assert_eq!(consumer.object_local_slots, vec![0, 3, 5]);
    assert_eq!(consumer.numeric_local_slots, vec![1, 4]);
    assert_eq!(consumer.materialized_local_slots, vec![0, 1, 3, 4, 5]);
    assert_eq!(consumer.deopt_live_slots, vec![0, 1, 3, 4, 5]);
    assert!(consumer.stack_empty);
    assert!(consumer.committed_prefix_writes_preserved);
    assert!(consumer.post_write_resume_required);
    assert!(!consumer.default_execution_enabled);
    assert!(consumer.ready_for_opt_in_frame_resume);
    assert!(!consumer.ready_for_default_execution);
    assert_eq!(
        consumer.next_owner,
        "wire-iterator-suffix-object-field-rmw-frame-resume-probe"
    );
}

#[test]
fn direct_object_field_rmw_iterator_suffix_runtime_resume_consumer_refuses_default_and_bad_stack() {
    let mut state = rusty_js_jit::DeoptRecoveredState {
        reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout {
            helper_id: rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
        },
        resume_pc: 251,
        local_values: vec![(0, 10), (1, 20), (3, 17), (4, 4), (5, 18)],
        stack_values: Vec::new(),
    };
    let deopt_sites = vec![rusty_js_jit::deopt::DeoptSite {
        reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout {
            helper_id: rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
        },
        resume_pc: 251,
        live_locals: [0u16, 1, 3, 4, 5]
            .iter()
            .copied()
            .map(|slot| rusty_js_jit::deopt::DeoptLiveLocal {
                interp_slot: slot,
                jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
            })
            .collect(),
        stack_depth: 0,
        stack_slots: Vec::new(),
    }];

    let default_attempt = direct_object_field_rmw_iterator_suffix_runtime_resume_consumer(
        &state,
        &deopt_sites,
        &[0, 3, 5],
        &[1, 4],
        251,
        true,
    )
    .expect("default attempt still classifies but refuses promotion");
    assert!(default_attempt.default_execution_enabled);
    assert!(!default_attempt.ready_for_opt_in_frame_resume);
    assert!(!default_attempt.ready_for_default_execution);
    assert_eq!(
        default_attempt.next_owner,
        "turn-off-default-iterator-suffix-rmw-until-policy-proof"
    );

    state.stack_values.push((0, 17));
    assert!(
        direct_object_field_rmw_iterator_suffix_runtime_resume_consumer(
            &state,
            &deopt_sites,
            &[0, 3, 5],
            &[1, 4],
            251,
            false,
        )
        .is_none()
    );
}

#[test]
fn typed_array_multi_receiver_execution_probe_admission_accepts_site320_opt_in_shape() {
    let admission = site320_runtime_publication_admission();
    let locals = vec![
        Value::Object(rusty_js_gc::ObjectId(10)),
        Value::Object(rusty_js_gc::ObjectId(11)),
        Value::Object(rusty_js_gc::ObjectId(12)),
        Value::Undefined,
        Value::Number(1.0),
        Value::Number(2.0),
        Value::Number(3.0),
        Value::Number(4.0),
    ];
    let invoke = typed_array_multi_receiver_runtime_invoke_consumer_admission(&admission, &locals);
    let state = rusty_js_jit::DeoptRecoveredState {
        reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout {
            helper_id: rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_INDEXED_POST_WRITE,
        },
        resume_pc: 59,
        local_values: vec![(0, 10), (1, 11), (2, 12), (4, 1), (5, 2), (6, 3), (7, 4)],
        stack_values: Vec::new(),
    };
    let helper =
        typed_array_multi_receiver_helper_bailout_continuation_consumer(&admission, &state)
            .expect("helper consumer");
    let deopt_sites = vec![site320_indexed_post_write_deopt_site()];

    let probe = typed_array_multi_receiver_execution_probe_admission(
        &admission,
        &invoke,
        &helper,
        Some(6),
        None,
        &[4usize, 5, 6],
        &deopt_sites,
        true,
        false,
    )
    .expect("site320 opt-in shape should now be execution-probe admissible");
    assert!(probe.force_edge_requested);
    assert!(probe.probe_opt_in_required);
    assert!(probe.ready_for_forced_trip_probe);
    assert_eq!(
        probe.next_owner,
        "derive-site320-runtime-invoke-call-site-for-forced-trip"
    );
}

#[test]
fn typed_array_multi_receiver_execution_probe_admission_stays_default_off() {
    let admission = site320_runtime_publication_admission();
    let locals = vec![
        Value::Object(rusty_js_gc::ObjectId(10)),
        Value::Object(rusty_js_gc::ObjectId(11)),
        Value::Object(rusty_js_gc::ObjectId(12)),
        Value::Undefined,
        Value::Number(1.0),
        Value::Number(2.0),
        Value::Number(3.0),
        Value::Number(4.0),
    ];
    let invoke = typed_array_multi_receiver_runtime_invoke_consumer_admission(&admission, &locals);
    let state = rusty_js_jit::DeoptRecoveredState {
        reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout {
            helper_id: rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_INDEXED_POST_WRITE,
        },
        resume_pc: 59,
        local_values: vec![(0, 10), (1, 11), (2, 12), (4, 1), (5, 2), (6, 3), (7, 4)],
        stack_values: Vec::new(),
    };
    let helper =
        typed_array_multi_receiver_helper_bailout_continuation_consumer(&admission, &state)
            .expect("helper consumer");
    let deopt_sites = vec![site320_indexed_post_write_deopt_site()];

    let probe = typed_array_multi_receiver_execution_probe_admission(
        &admission,
        &invoke,
        &helper,
        Some(6),
        None,
        &[4usize, 5, 6],
        &deopt_sites,
        false,
        false,
    )
    .expect("site320 default-off shape should classify as opt-in-only");
    assert!(!probe.force_edge_requested);
    assert!(probe.probe_opt_in_required);
    assert!(!probe.ready_for_forced_trip_probe);
    assert_eq!(
        probe.next_owner,
        "run-site320-forced-trip-probe-under-optin"
    );
}

fn site320_execution_probe_admission(
    force_edge_requested: bool,
) -> TypedArrayMultiReceiverExecutionProbeAdmission {
    TypedArrayMultiReceiverExecutionProbeAdmission {
        payload_slots: vec![0, 1, 2, 4, 5, 6],
        object_payload_slots: vec![0, 1, 2],
        storeback_slots: vec![4, 5, 6],
        deopt_resume_pc: 59,
        deopt_live_slots: vec![0, 1, 2, 4, 5, 6, 7],
        scalar_arity: 6,
        force_edge_requested,
        probe_opt_in_required: true,
        default_execution_enabled: false,
        ready_for_forced_trip_probe: force_edge_requested,
        next_owner: if force_edge_requested {
            "derive-site320-runtime-invoke-call-site-for-forced-trip"
        } else {
            "run-site320-forced-trip-probe-under-optin"
        },
    }
}

#[test]
fn typed_array_multi_receiver_tier_f_policy_refuses_default_without_cost_metric() {
    let probe = site320_execution_probe_admission(true);

    let disposition =
        typed_array_multi_receiver_tier_f_policy_disposition(&probe, true, true, false, false);

    assert!(disposition.opt_in_parity_clean);
    assert!(disposition.substrate_internal_fire_proof);
    assert!(!disposition.cost_metric_available);
    assert!(!disposition.adjacent_regression_proof_available);
    assert!(!disposition.default_promotion_allowed);
    assert_eq!(
        disposition.policy_result,
        "default-promotion-refused-missing-policy-metric"
    );
    assert_eq!(
        disposition.next_owner,
        "collect-site320-cost-and-adjacent-row-policy-evidence"
    );
}

#[test]
fn typed_array_multi_receiver_tier_f_policy_names_default_switch_when_evidence_complete() {
    let probe = site320_execution_probe_admission(true);

    let disposition =
        typed_array_multi_receiver_tier_f_policy_disposition(&probe, true, true, true, true);

    assert!(disposition.default_promotion_allowed);
    assert_eq!(disposition.policy_result, "default-promotion-admissible");
    assert_eq!(
        disposition.next_owner,
        "derive-site320-default-execution-switch"
    );
}

#[test]
fn typed_array_multi_receiver_tier_f_policy_metric_refuses_without_adjacent_rows() {
    let metric = typed_array_multi_receiver_tier_f_policy_metric(
        [1_000, 1_020, 980],
        [1_000, 1_010, 990],
        true,
        false,
        500,
    );

    assert!(metric.three_run_timing_available);
    assert_eq!(metric.opt_in_median_ns, 1_000);
    assert_eq!(metric.default_off_median_ns, 1_000);
    assert_eq!(metric.observed_slowdown_bps, 0);
    assert!(metric.cost_metric_available);
    assert!(!metric.adjacent_regression_proof_available);
    assert_eq!(
        metric.next_owner,
        "collect-site320-cost-and-adjacent-row-policy-evidence"
    );
}

#[test]
fn typed_array_multi_receiver_tier_f_policy_metric_admits_default_switch_owner() {
    let metric = typed_array_multi_receiver_tier_f_policy_metric(
        [1_010, 1_000, 1_020],
        [1_000, 1_005, 995],
        true,
        true,
        500,
    );
    let probe = site320_execution_probe_admission(true);
    let disposition = typed_array_multi_receiver_tier_f_policy_disposition(
        &probe,
        true,
        true,
        metric.cost_metric_available,
        metric.adjacent_regression_proof_available,
    );

    assert_eq!(metric.opt_in_median_ns, 1_010);
    assert_eq!(metric.default_off_median_ns, 1_000);
    assert_eq!(metric.observed_slowdown_bps, 100);
    assert!(metric.cost_metric_available);
    assert!(metric.adjacent_regression_proof_available);
    assert_eq!(metric.next_owner, "derive-site320-default-execution-switch");
    assert!(disposition.default_promotion_allowed);
    assert_eq!(disposition.policy_result, "default-promotion-admissible");
}

#[test]
fn typed_array_multi_receiver_execution_probe_admission_rejects_bad_deopt_table() {
    let admission = site320_runtime_publication_admission();
    let locals = vec![
        Value::Object(rusty_js_gc::ObjectId(10)),
        Value::Object(rusty_js_gc::ObjectId(11)),
        Value::Object(rusty_js_gc::ObjectId(12)),
        Value::Undefined,
        Value::Number(1.0),
        Value::Number(2.0),
        Value::Number(3.0),
        Value::Number(4.0),
    ];
    let invoke = typed_array_multi_receiver_runtime_invoke_consumer_admission(&admission, &locals);
    let state = rusty_js_jit::DeoptRecoveredState {
        reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout {
            helper_id: rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_INDEXED_POST_WRITE,
        },
        resume_pc: 59,
        local_values: vec![(0, 10), (1, 11), (2, 12), (4, 1), (5, 2), (6, 3), (7, 4)],
        stack_values: Vec::new(),
    };
    let helper =
        typed_array_multi_receiver_helper_bailout_continuation_consumer(&admission, &state)
            .expect("helper consumer");
    let mut deopt_site = site320_indexed_post_write_deopt_site();
    deopt_site.resume_pc = 57;

    assert_eq!(
        typed_array_multi_receiver_execution_probe_admission(
            &admission,
            &invoke,
            &helper,
            Some(6),
            None,
            &[4usize, 5, 6],
            &[deopt_site],
            true,
            false,
        ),
        None
    );
}
