use super::direct_call_facts::{
    OsrRuntimePayloadContinuationContract, OsrRuntimePayloadKind, OsrRuntimePayloadSlot,
    OsrTaggedRuntimePayloadDeoptContract, OsrTaggedRuntimePayloadDeoptSlot,
    OsrTaggedRuntimePayloadVectorAbi,
};
use super::jit_fn_abi::populate_tagged_runtime_payload_entry_signature;
use super::jit_fn_abi::{JitFn, JitFnOsrTaggedRuntimePayload};
use super::test_fixtures::{osr_proto_with_locals, ENV_TEST_LOCK};
use super::{
    compile_function_osr_mixed_scalar_storeback_runtime_payload_shape_trip_frame_base_carrier,
    compile_function_osr_mixed_scalar_storeback_with_runtime_payload_contract,
    tagged_runtime_payload_map_from_mixed_domain_maps, OsrScalarStorebackContract,
};
use cranelift_codegen::ir::Signature;
use cranelift_codegen::isa::CallConv;
use rusty_js_bytecode::op::{encode_op, encode_u16, Op};

fn mixed_domain_snapshot_map() -> super::direct_call_facts::ObjectFieldRmwDeoptDomainMap {
    super::direct_call_facts::ObjectFieldRmwDeoptDomainMap {
        resume_pc: 17,
        object_local_slots: vec![1],
        numeric_local_slots: vec![2],
        f64_bits_local_slots: vec![3],
        owned_string_local_slots: vec![4],
        materialized_local_slots: vec![1, 2, 3, 4],
        object_stack_indices: vec![0],
        f64_bits_stack_indices: vec![1],
        owned_string_stack_indices: vec![2],
        ready_for_mixed_domain_frame_snapshot: true,
    }
}

fn mixed_domain_snapshot_site() -> crate::deopt::DeoptSite {
    use crate::deopt::{DeoptLiveLocal, DeoptReason, JitLocation};

    crate::deopt::DeoptSite {
        reason: DeoptReason::IntegerOverflow { op_pc: 16 },
        resume_pc: 17,
        live_locals: (1..=4)
            .map(|interp_slot| DeoptLiveLocal {
                interp_slot,
                jit_location: JitLocation::Register(interp_slot as u8),
            })
            .collect(),
        stack_depth: 3,
        stack_slots: (0..3)
            .map(|interp_slot| DeoptLiveLocal {
                interp_slot,
                jit_location: JitLocation::Register(interp_slot as u8),
            })
            .collect(),
    }
}

#[test]
fn mixed_domain_snapshot_map_admits_exact_compiled_layout() {
    assert!(mixed_domain_snapshot_map()
        .matches_mixed_domain_snapshot_site(&mixed_domain_snapshot_site()));
}

#[test]
fn mixed_domain_snapshot_map_refuses_non_exact_layouts() {
    let map = mixed_domain_snapshot_map();
    let mut wrong_resume = mixed_domain_snapshot_site();
    wrong_resume.resume_pc += 1;
    assert!(!map.matches_mixed_domain_snapshot_site(&wrong_resume));

    let mut duplicate_lane = mixed_domain_snapshot_map();
    duplicate_lane.numeric_local_slots.push(1);
    assert!(!duplicate_lane.matches_mixed_domain_snapshot_site(&mixed_domain_snapshot_site()));

    let mut unmaterialized_live_local = mixed_domain_snapshot_map();
    unmaterialized_live_local.materialized_local_slots.pop();
    assert!(!unmaterialized_live_local
        .matches_mixed_domain_snapshot_site(&mixed_domain_snapshot_site()));

    let mut invalid_stack_index = mixed_domain_snapshot_map();
    invalid_stack_index.f64_bits_stack_indices.push(3);
    assert!(!invalid_stack_index.matches_mixed_domain_snapshot_site(&mixed_domain_snapshot_site()));
}

#[test]
fn tagged_payload_map_bridges_only_complete_contract_compatible_mixed_layout() {
    let contract = OsrRuntimePayloadContinuationContract {
        payload_slots: vec![1, 2, 3, 4],
        object_payload_slots: vec![1],
        string_payload_slots: vec![4],
        runtime_numeric_payload_slots: vec![2, 3],
        storeback_slots: Vec::new(),
    };
    let map = tagged_runtime_payload_map_from_mixed_domain_maps(
        &mixed_domain_snapshot_site(),
        &contract,
        &[mixed_domain_snapshot_map()],
    )
    .expect("a complete compiler map with matching tagged lanes projects");
    assert_eq!(map.object_local_slots, vec![1]);
    assert_eq!(map.numeric_local_slots, vec![2]);
    assert_eq!(map.f64_bits_local_slots, vec![3]);
    assert_eq!(map.owned_string_local_slots, vec![4]);
    assert_eq!(map.object_stack_indices, vec![0]);
    assert_eq!(map.f64_bits_stack_indices, vec![1]);
    assert_eq!(map.owned_string_stack_indices, vec![2]);
}

#[test]
fn tagged_payload_map_refuses_partial_stack_or_incompatible_mixed_layout() {
    let contract = OsrRuntimePayloadContinuationContract {
        payload_slots: vec![1, 2, 3, 4],
        object_payload_slots: vec![1],
        string_payload_slots: vec![4],
        runtime_numeric_payload_slots: vec![2, 3],
        storeback_slots: Vec::new(),
    };
    let mut partial = mixed_domain_snapshot_map();
    partial.owned_string_stack_indices.clear();
    assert!(tagged_runtime_payload_map_from_mixed_domain_maps(
        &mixed_domain_snapshot_site(),
        &contract,
        &[partial],
    )
    .is_none());

    let mut incompatible = mixed_domain_snapshot_map();
    incompatible.object_local_slots = vec![2];
    incompatible.numeric_local_slots = vec![1, 3];
    incompatible.materialized_local_slots = vec![1, 2, 3, 4];
    assert!(tagged_runtime_payload_map_from_mixed_domain_maps(
        &mixed_domain_snapshot_site(),
        &contract,
        &[incompatible],
    )
    .is_none());
}

#[test]
fn tagged_payload_map_normalizes_the_mixed_f64_numeric_producer_convention() {
    let contract = OsrRuntimePayloadContinuationContract {
        payload_slots: vec![1, 2, 3, 4],
        object_payload_slots: vec![1],
        string_payload_slots: vec![4],
        runtime_numeric_payload_slots: vec![2, 3],
        storeback_slots: Vec::new(),
    };
    let mut map = mixed_domain_snapshot_map();
    map.numeric_local_slots.push(3);
    let projected = tagged_runtime_payload_map_from_mixed_domain_maps(
        &mixed_domain_snapshot_site(),
        &contract,
        &[map],
    )
    .expect("the compiler's numeric-plus-f64 convention normalizes to one f64 lane");
    assert_eq!(projected.numeric_local_slots, vec![2]);
    assert_eq!(projected.f64_bits_local_slots, vec![3]);
    assert!(projected.matches_tagged_runtime_payload_site(&mixed_domain_snapshot_site()));
}

fn mixed_contract() -> OsrRuntimePayloadContinuationContract {
    OsrRuntimePayloadContinuationContract {
        payload_slots: vec![3, 4, 5, 7],
        object_payload_slots: vec![5],
        string_payload_slots: vec![3, 4],
        runtime_numeric_payload_slots: vec![7],
        storeback_slots: Vec::new(),
    }
}

#[test]
fn runtime_payload_contract_projects_ordered_total_typed_slots() {
    assert_eq!(
        mixed_contract().typed_slots(),
        Some(vec![
            OsrRuntimePayloadSlot {
                slot: 3,
                kind: OsrRuntimePayloadKind::String,
            },
            OsrRuntimePayloadSlot {
                slot: 4,
                kind: OsrRuntimePayloadKind::String,
            },
            OsrRuntimePayloadSlot {
                slot: 5,
                kind: OsrRuntimePayloadKind::ObjectIdentity,
            },
            OsrRuntimePayloadSlot {
                slot: 7,
                kind: OsrRuntimePayloadKind::NumericF64,
            },
        ])
    );
}

#[test]
fn runtime_payload_contract_rejects_ambiguous_or_incomplete_slot_maps() {
    let mut contract = mixed_contract();
    contract.runtime_numeric_payload_slots.push(5);
    assert_eq!(contract.typed_slots(), None);

    let mut contract = mixed_contract();
    contract.runtime_numeric_payload_slots.clear();
    assert_eq!(contract.typed_slots(), None);

    let mut contract = mixed_contract();
    contract.string_payload_slots.push(9);
    assert_eq!(contract.typed_slots(), None);

    let mut contract = mixed_contract();
    contract.storeback_slots.push(9);
    assert_eq!(contract.typed_slots(), None);
}

#[test]
fn runtime_payload_contract_requires_the_admitted_scalar_abi() {
    let scalar = super::direct_call_facts::OsrScalarStorebackContract {
        payload_slots: vec![3, 4, 5, 7],
        i64_payload_slots: vec![5],
        object_payload_slots: vec![5],
        string_payload_slots: vec![3, 4],
        storeback_slots: Some(vec![3, 5]),
        storeback_suffix_literals: Vec::new(),
    };
    let mut contract = mixed_contract();
    contract.storeback_slots = vec![3, 5];
    assert!(contract.matches_scalar_storeback_contract(&scalar));

    contract.runtime_numeric_payload_slots.clear();
    assert!(!contract.matches_scalar_storeback_contract(&scalar));
}

#[test]
fn runtime_payload_contract_projects_one_tagged_vector_abi_for_mixed_packets() {
    assert_eq!(
        mixed_contract().tagged_vector_abi(),
        Some(OsrTaggedRuntimePayloadVectorAbi {
            lane_count: 4,
            kinds: vec![
                OsrRuntimePayloadKind::String,
                OsrRuntimePayloadKind::String,
                OsrRuntimePayloadKind::ObjectIdentity,
                OsrRuntimePayloadKind::NumericF64,
            ],
        })
    );

    let numeric_only = OsrRuntimePayloadContinuationContract {
        payload_slots: vec![2],
        object_payload_slots: Vec::new(),
        string_payload_slots: Vec::new(),
        runtime_numeric_payload_slots: vec![2],
        storeback_slots: Vec::new(),
    };
    assert_eq!(numeric_only.tagged_vector_abi(), None);
}

#[test]
fn runtime_payload_contract_projects_a_total_generic_entry_abi() {
    let mut contract = mixed_contract();
    contract.storeback_slots = vec![4, 7];
    assert_eq!(
        contract.tagged_entry_abi(),
        Some(super::direct_call_facts::OsrTaggedRuntimePayloadEntryAbi {
            vector: OsrTaggedRuntimePayloadVectorAbi {
                lane_count: 4,
                kinds: vec![
                    OsrRuntimePayloadKind::String,
                    OsrRuntimePayloadKind::String,
                    OsrRuntimePayloadKind::ObjectIdentity,
                    OsrRuntimePayloadKind::NumericF64,
                ],
            },
            storeback_lane_count: 2,
        })
    );
}

#[test]
fn tagged_runtime_payload_entry_signature_is_not_a_scalar_tuple() {
    let mut contract = mixed_contract();
    contract.storeback_slots = vec![4, 7];
    let abi = contract.tagged_entry_abi().expect("mixed entry ABI");
    let mut signature = Signature::new(CallConv::SystemV);
    populate_tagged_runtime_payload_entry_signature(&mut signature, &abi);
    assert_eq!(signature.params.len(), 4);
    assert!(signature
        .params
        .iter()
        .all(|param| param.value_type == cranelift_codegen::ir::types::I64));
    assert_eq!(
        signature.returns.as_slice()[0].value_type,
        cranelift_codegen::ir::types::F64
    );
}

extern "C" fn tagged_payload_entry_probe(
    f64_lanes: *const f64,
    i64_lanes: *const i64,
    lane_count: i64,
    out: *mut f64,
) -> f64 {
    assert_eq!(lane_count, 2);
    unsafe {
        assert_eq!(*f64_lanes.add(1), 7.0);
        assert_eq!(*i64_lanes, 41);
        *out = 48.0;
    }
    89.0
}

#[test]
fn tagged_runtime_payload_dispatch_preserves_parallel_lane_identity() {
    let entry = JitFn::ArityOsrTaggedRuntimePayload(
        tagged_payload_entry_probe as JitFnOsrTaggedRuntimePayload,
    );
    let f64_lanes = [2.5, 7.0];
    let i64_lanes = [41, 0];
    let mut out = [0.0];
    assert_eq!(
        entry.call_osr_tagged_runtime_payload(&f64_lanes, &i64_lanes, out.as_mut_ptr()),
        Some(89.0)
    );
    assert_eq!(out, [48.0]);
    assert_eq!(
        entry.call_osr_tagged_runtime_payload(&f64_lanes, &i64_lanes[..1], out.as_mut_ptr()),
        None
    );
}

#[test]
fn tagged_runtime_payload_generated_entry_loads_mixed_lane_buffers() {
    let _guard = ENV_TEST_LOCK.lock().unwrap();
    let mut bytecode = Vec::new();
    encode_op(&mut bytecode, Op::LoadLocal);
    encode_u16(&mut bytecode, 2);
    encode_op(&mut bytecode, Op::Return);
    let proto = osr_proto_with_locals(bytecode, 3);
    let scalar = OsrScalarStorebackContract {
        payload_slots: vec![0, 1, 2],
        i64_payload_slots: vec![1],
        object_payload_slots: vec![1],
        string_payload_slots: vec![0],
        storeback_slots: Some(Vec::new()),
        storeback_suffix_literals: Vec::new(),
    };
    let runtime = OsrRuntimePayloadContinuationContract {
        payload_slots: scalar.payload_slots.clone(),
        object_payload_slots: scalar.object_payload_slots.clone(),
        string_payload_slots: scalar.string_payload_slots.clone(),
        runtime_numeric_payload_slots: vec![2],
        storeback_slots: Vec::new(),
    };
    assert!(runtime.zero_storeback_tagged_entry_abi(&scalar).is_some());
    let compiled = compile_function_osr_mixed_scalar_storeback_with_runtime_payload_contract(
        &proto,
        &[],
        &scalar,
        &runtime,
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
    )
    .expect("mixed tagged runtime payload should compile");
    assert!(matches!(
        compiled.func,
        JitFn::ArityOsrTaggedRuntimePayload(_)
    ));
    assert_eq!(
        compiled.runtime_payload_continuation_contract.as_ref(),
        Some(&runtime),
        "the emitted tagged ABI and its source contract stay coupled on the compiled artifact"
    );
    let mut out = [];
    assert_eq!(
        compiled.func.call_osr_tagged_runtime_payload(
            &[0.0, 0.0, 7.5],
            &[0x1234, 41, 0],
            out.as_mut_ptr(),
        ),
        Some(7.5)
    );
}

#[test]
fn tagged_runtime_payload_generated_entry_writes_nonzero_mixed_storeback() {
    let _guard = ENV_TEST_LOCK.lock().unwrap();
    let mut bytecode = Vec::new();
    encode_op(&mut bytecode, Op::LoadLocal);
    encode_u16(&mut bytecode, 1);
    encode_op(&mut bytecode, Op::Return);
    let proto = osr_proto_with_locals(bytecode, 2);
    let scalar = OsrScalarStorebackContract {
        payload_slots: vec![0, 1],
        i64_payload_slots: Vec::new(),
        object_payload_slots: Vec::new(),
        string_payload_slots: vec![0],
        storeback_slots: Some(vec![1]),
        storeback_suffix_literals: Vec::new(),
    };
    let runtime = OsrRuntimePayloadContinuationContract {
        payload_slots: scalar.payload_slots.clone(),
        object_payload_slots: scalar.object_payload_slots.clone(),
        string_payload_slots: scalar.string_payload_slots.clone(),
        runtime_numeric_payload_slots: vec![1],
        storeback_slots: vec![1],
    };
    assert!(runtime.tagged_entry_abi().is_some());
    let compiled = compile_function_osr_mixed_scalar_storeback_with_runtime_payload_contract(
        &proto,
        &[],
        &scalar,
        &runtime,
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
    )
    .expect("mixed tagged runtime payload with storeback should compile");
    assert!(matches!(
        compiled.func,
        JitFn::ArityOsrTaggedRuntimePayload(_)
    ));
    let fact = compiled
        .tagged_normal_return_fact
        .as_ref()
        .expect("compiler should publish the immutable tagged normal-return fact");
    assert_eq!(fact.abi, runtime.tagged_entry_abi().unwrap());
    assert_eq!(fact.typed_slots, runtime.typed_slots().unwrap());
    assert_eq!(fact.storeback_slots, runtime.storeback_slots);
    let mut out = [0.0];
    let result =
        compiled
            .func
            .call_osr_tagged_runtime_payload(&[0.0, 41.5], &[0x1234, 0], out.as_mut_ptr());
    assert_eq!(out, [41.5]);
    assert_eq!(result, Some(41.5));
}

#[test]
fn tagged_zero_storeback_entry_publishes_synthetic_terminal_return_control() {
    let _guard = ENV_TEST_LOCK.lock().unwrap();
    let mut bytecode = Vec::new();
    encode_op(&mut bytecode, Op::ReturnUndef);
    let proto = osr_proto_with_locals(bytecode, 3);
    let scalar = OsrScalarStorebackContract {
        payload_slots: vec![0, 1, 2],
        i64_payload_slots: vec![1],
        object_payload_slots: vec![1],
        string_payload_slots: vec![0],
        storeback_slots: Some(Vec::new()),
        storeback_suffix_literals: Vec::new(),
    };
    let runtime = OsrRuntimePayloadContinuationContract {
        payload_slots: scalar.payload_slots.clone(),
        object_payload_slots: scalar.object_payload_slots.clone(),
        string_payload_slots: scalar.string_payload_slots.clone(),
        runtime_numeric_payload_slots: vec![2],
        storeback_slots: Vec::new(),
    };
    let compiled = compile_function_osr_mixed_scalar_storeback_with_runtime_payload_contract(
        &proto,
        &[],
        &scalar,
        &runtime,
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
    )
    .expect("zero-storeback tagged terminal body should compile");
    assert!(matches!(
        compiled.func,
        JitFn::ArityOsrTaggedRuntimePayload(_)
    ));
    assert!(compiled.deopt_sites.is_empty());
    assert!(compiled.osr_storeback_slots.is_empty());
    assert!(compiled.normalized_osr_normal_return_control);
}

#[test]
fn zero_storeback_tagged_entry_abi_refuses_storeback_or_scalar_mismatch() {
    let scalar = OsrScalarStorebackContract {
        payload_slots: vec![0, 1],
        i64_payload_slots: vec![1],
        object_payload_slots: vec![1],
        string_payload_slots: Vec::new(),
        storeback_slots: Some(vec![0]),
        storeback_suffix_literals: Vec::new(),
    };
    let runtime = OsrRuntimePayloadContinuationContract {
        payload_slots: scalar.payload_slots.clone(),
        object_payload_slots: scalar.object_payload_slots.clone(),
        string_payload_slots: scalar.string_payload_slots.clone(),
        runtime_numeric_payload_slots: vec![0],
        storeback_slots: vec![0],
    };
    assert!(runtime.zero_storeback_tagged_entry_abi(&scalar).is_none());

    let mismatched_scalar = OsrScalarStorebackContract {
        payload_slots: vec![0, 1, 2],
        i64_payload_slots: vec![1],
        object_payload_slots: vec![1],
        string_payload_slots: Vec::new(),
        storeback_slots: Some(Vec::new()),
        storeback_suffix_literals: Vec::new(),
    };
    assert!(runtime
        .zero_storeback_tagged_entry_abi(&mismatched_scalar)
        .is_none());
}

#[test]
fn tagged_runtime_payload_generated_entry_emits_shape_trip_side_exit() {
    let _guard = ENV_TEST_LOCK.lock().unwrap();
    use crate::deopt::{
        clear_current_deopt_sites, set_current_deopt_sites, set_force_shape_trip, take_last_deopt,
        DeoptReason, ShapeTripFrameBaseCarrierRequest,
    };

    let mut bytecode = Vec::new();
    encode_op(&mut bytecode, Op::ReturnUndef);
    let proto = osr_proto_with_locals(bytecode, 10);
    let scalar = OsrScalarStorebackContract {
        payload_slots: vec![4, 5, 6, 7, 8],
        i64_payload_slots: Vec::new(),
        object_payload_slots: vec![5],
        string_payload_slots: Vec::new(),
        storeback_slots: Some(Vec::new()),
        storeback_suffix_literals: Vec::new(),
    };
    let runtime = OsrRuntimePayloadContinuationContract {
        payload_slots: scalar.payload_slots.clone(),
        object_payload_slots: scalar.object_payload_slots.clone(),
        string_payload_slots: scalar.string_payload_slots.clone(),
        runtime_numeric_payload_slots: vec![4, 6, 7, 8],
        storeback_slots: Vec::new(),
    };
    let request = ShapeTripFrameBaseCarrierRequest::new(5, 0, 5, 1, 5)
        .expect("slot five is a rooted, aligned tagged payload carrier");

    std::env::set_var("CRUFT_JIT_FORCE_SHAPE_TRIP", "1");
    let compiled =
        compile_function_osr_mixed_scalar_storeback_runtime_payload_shape_trip_frame_base_carrier(
            &proto,
            &[],
            &scalar,
            &runtime,
            &[],
            &[],
            &[],
            &[],
            &[],
            &[],
            &request,
        )
        .expect("tagged payload shape-trip body should compile");
    std::env::remove_var("CRUFT_JIT_FORCE_SHAPE_TRIP");
    assert!(matches!(
        compiled.func,
        JitFn::ArityOsrTaggedRuntimePayload(_)
    ));
    assert_eq!(compiled.deopt_sites.len(), 1);
    assert!(compiled.object_field_rmw_deopt_domain_maps.is_empty());
    assert_eq!(compiled.tagged_runtime_payload_deopt_domain_maps.len(), 1);
    assert_eq!(
        compiled.tagged_runtime_payload_deopt_domain_maps[0].object_local_slots,
        vec![5]
    );
    assert!(compiled.tagged_runtime_payload_deopt_domain_maps[0]
        .matches_tagged_runtime_payload_site(&compiled.deopt_sites[0]));

    set_current_deopt_sites(&compiled.deopt_sites);
    set_force_shape_trip(true);
    let mut out = [];
    assert_eq!(
        compiled.func.call_osr_tagged_runtime_payload(
            &[0.0, 0.0, 0.0, 0.0, 0.0],
            &[0, 0x5eed, 0, 0, 0],
            out.as_mut_ptr(),
        ),
        Some(0.0)
    );
    set_force_shape_trip(false);

    let recovered = take_last_deopt().expect("generated tagged shape trip should deopt");
    assert!(matches!(
        recovered.reason,
        DeoptReason::ICShapeMismatch { ic_id: 0 }
    ));
    assert_eq!(recovered.resume_pc, 1);
    assert_eq!(recovered.local_values, vec![(5, 0x5eed)]);
    clear_current_deopt_sites();
}

#[test]
fn tagged_runtime_payload_string_shape_trip_publishes_exact_domain_map() {
    let _guard = ENV_TEST_LOCK.lock().unwrap();
    let mut bytecode = Vec::new();
    encode_op(&mut bytecode, Op::ReturnUndef);
    let proto = osr_proto_with_locals(bytecode, 2);
    let scalar = OsrScalarStorebackContract {
        payload_slots: vec![1],
        i64_payload_slots: Vec::new(),
        object_payload_slots: Vec::new(),
        string_payload_slots: vec![1],
        storeback_slots: Some(Vec::new()),
        storeback_suffix_literals: Vec::new(),
    };
    let runtime = OsrRuntimePayloadContinuationContract {
        payload_slots: vec![1],
        object_payload_slots: Vec::new(),
        string_payload_slots: vec![1],
        runtime_numeric_payload_slots: Vec::new(),
        storeback_slots: Vec::new(),
    };
    let request = crate::deopt::ShapeTripFrameBaseCarrierRequest::new(1, 0, 1, 1, 1)
        .expect("string carrier slot is aligned");
    std::env::set_var("CRUFT_JIT_FORCE_SHAPE_TRIP", "1");
    let compiled =
        compile_function_osr_mixed_scalar_storeback_runtime_payload_shape_trip_frame_base_carrier(
            &proto,
            &[],
            &scalar,
            &runtime,
            &[],
            &[],
            &[],
            &[],
            &[],
            &[],
            &request,
        )
        .expect("string tagged side-exit body should compile");
    std::env::remove_var("CRUFT_JIT_FORCE_SHAPE_TRIP");
    assert_eq!(compiled.deopt_sites.len(), 1);
    assert!(matches!(
        compiled.deopt_sites[0].reason,
        crate::deopt::DeoptReason::ICShapeMismatch { ic_id: 0 }
    ));
    assert_eq!(
        compiled.deopt_sites[0].resume_pc,
        request.synthetic_resume_pc
    );
    assert_eq!(
        compiled.deopt_sites[0].live_locals[0].interp_slot,
        request.interp_slot
    );
    assert!(compiled.object_field_rmw_deopt_domain_maps.is_empty());
    assert_eq!(compiled.tagged_runtime_payload_deopt_domain_maps.len(), 1);
    let map = &compiled.tagged_runtime_payload_deopt_domain_maps[0];
    assert_eq!(map.owned_string_local_slots, vec![1]);
    assert_eq!(map.materialized_local_slots, vec![1]);
    assert!(map.matches_tagged_runtime_payload_site(&compiled.deopt_sites[0]));
}

#[test]
fn tagged_runtime_payload_deopt_contract_preserves_typed_lane_identity() {
    let abi = mixed_contract().tagged_vector_abi().expect("mixed ABI");
    let contract = OsrTaggedRuntimePayloadDeoptContract::new(
        91,
        abi.clone(),
        1,
        vec![
            OsrTaggedRuntimePayloadDeoptSlot::Local {
                interp_slot: 3,
                payload_lane: 0,
            },
            OsrTaggedRuntimePayloadDeoptSlot::Local {
                interp_slot: 5,
                payload_lane: 2,
            },
            OsrTaggedRuntimePayloadDeoptSlot::Stack {
                stack_slot: 0,
                payload_lane: 3,
            },
        ],
    )
    .expect("typed destinations should be accepted");

    assert_eq!(contract.resume_pc, 91);
    assert_eq!(contract.abi, abi);
}

#[test]
fn tagged_runtime_payload_deopt_contract_preserves_rooted_object_overflow_resume_shape() {

    let contract = OsrRuntimePayloadContinuationContract {
        payload_slots: vec![0, 1, 3, 4],
        object_payload_slots: vec![0, 3],
        string_payload_slots: Vec::new(),
        runtime_numeric_payload_slots: vec![1, 4],
        storeback_slots: vec![1],
    };
    let abi = contract.tagged_vector_abi().expect("mixed ABI");
    let deopt = OsrTaggedRuntimePayloadDeoptContract::new(
        99,
        abi.clone(),
        1,
        vec![
            OsrTaggedRuntimePayloadDeoptSlot::Local {
                interp_slot: 1,
                payload_lane: 1,
            },
            OsrTaggedRuntimePayloadDeoptSlot::Local {
                interp_slot: 3,
                payload_lane: 2,
            },
            OsrTaggedRuntimePayloadDeoptSlot::Stack {
                stack_slot: 0,
                payload_lane: 1,
            },
        ],
    )
    .expect("rooted object and numeric overflow lanes should reconstruct");

    assert_eq!(deopt.resume_pc, 99);
    assert_eq!(deopt.abi, abi);
    assert_eq!(deopt.stack_depth, 1);
    assert!(matches!(
        deopt.abi.kinds.as_slice(),
        [
            OsrRuntimePayloadKind::ObjectIdentity,
            OsrRuntimePayloadKind::NumericF64,
            OsrRuntimePayloadKind::ObjectIdentity,
            OsrRuntimePayloadKind::NumericF64,
        ]
    ));
}

#[test]
fn tagged_runtime_payload_deopt_contract_projects_site_locals_and_stack() {
    use crate::deopt::{DeoptLiveLocal, DeoptReason, JitLocation};

    let continuation = OsrRuntimePayloadContinuationContract {
        payload_slots: vec![0, 1, 3, 4],
        object_payload_slots: vec![0, 3],
        string_payload_slots: Vec::new(),
        runtime_numeric_payload_slots: vec![1, 4],
        storeback_slots: vec![1],
    };
    let site = crate::deopt::DeoptSite {
        reason: DeoptReason::IntegerOverflow { op_pc: 98 },
        resume_pc: 99,
        live_locals: vec![
            DeoptLiveLocal {
                interp_slot: 1,
                jit_location: JitLocation::Register(0),
            },
            DeoptLiveLocal {
                interp_slot: 3,
                jit_location: JitLocation::Register(1),
            },
        ],
        stack_depth: 1,
        stack_slots: vec![DeoptLiveLocal {
            interp_slot: 0,
            jit_location: JitLocation::Register(2),
        }],
    };

    let deopt = OsrTaggedRuntimePayloadDeoptContract::from_deopt_site(&continuation, &site, &[1])
        .expect("all deopt values are carried by the tagged packet");

    assert_eq!(deopt.resume_pc, 99);
    assert_eq!(deopt.stack_depth, 1);
    assert_eq!(
        deopt.slots,
        vec![
            OsrTaggedRuntimePayloadDeoptSlot::Local {
                interp_slot: 1,
                payload_lane: 1,
            },
            OsrTaggedRuntimePayloadDeoptSlot::Local {
                interp_slot: 3,
                payload_lane: 2,
            },
            OsrTaggedRuntimePayloadDeoptSlot::Stack {
                stack_slot: 0,
                payload_lane: 1,
            },
        ]
    );
}

#[test]
fn tagged_runtime_payload_deopt_contract_rejects_invalid_lane_or_destination() {
    let abi = mixed_contract().tagged_vector_abi().expect("mixed ABI");
    assert!(OsrTaggedRuntimePayloadDeoptContract::new(
        91,
        abi.clone(),
        0,
        vec![OsrTaggedRuntimePayloadDeoptSlot::Local {
            interp_slot: 3,
            payload_lane: 4,
        }],
    )
    .is_none());
    assert!(OsrTaggedRuntimePayloadDeoptContract::new(
        91,
        abi,
        0,
        vec![
            OsrTaggedRuntimePayloadDeoptSlot::Local {
                interp_slot: 3,
                payload_lane: 0,
            },
            OsrTaggedRuntimePayloadDeoptSlot::Local {
                interp_slot: 3,
                payload_lane: 1,
            },
        ],
    )
    .is_none());
    let abi = mixed_contract().tagged_vector_abi().expect("mixed ABI");
    assert!(OsrTaggedRuntimePayloadDeoptContract::new(
        91,
        abi,
        2,
        vec![OsrTaggedRuntimePayloadDeoptSlot::Stack {
            stack_slot: 1,
            payload_lane: 0,
        }],
    )
    .is_none());
}
