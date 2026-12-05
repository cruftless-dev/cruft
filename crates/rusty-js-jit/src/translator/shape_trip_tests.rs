use super::test_fixtures::osr_proto_with_locals;
use super::*;
use rusty_js_bytecode::op::{encode_op, Op};

#[test]
fn shape_trip_frame_base_carrier_reconstructs_requested_object_slot() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::ReturnUndef);
    let proto = osr_proto_with_locals(bc, 10);
    let contract = OsrScalarStorebackContract {
        payload_slots: vec![4, 5, 6, 7, 8],
        i64_payload_slots: Vec::new(),
        object_payload_slots: vec![5],
        string_payload_slots: Vec::new(),
        storeback_slots: Some(Vec::new()),
        storeback_suffix_literals: Vec::new(),
    };
    let request = crate::deopt::ShapeTripFrameBaseCarrierRequest::new(5, 0, 5, 1, 5)
        .expect("slot five is a rooted, aligned storeback carrier");

    std::env::set_var("CRUFT_JIT_FORCE_SHAPE_TRIP", "1");
    let compiled = compile_function_osr_mixed_scalar_storeback_shape_trip_frame_base_carrier(
        &proto,
        &[],
        &contract,
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
        &request,
    )
    .expect("carrier-requested shape-trip body should compile");
    std::env::remove_var("CRUFT_JIT_FORCE_SHAPE_TRIP");

    crate::deopt::set_current_deopt_sites(&compiled.deopt_sites);
    crate::deopt::set_force_shape_trip(true);
    let mut out = [0.0; 1];
    assert_eq!(
        compiled.func.call_osr_scalar_mixed_i64_storeback(
            &[0.0, 0.0, 0.0, 0.0, 0.0],
            &[0, 0x5eed, 0, 0, 0],
            out.as_mut_ptr(),
        ),
        Some(0.0)
    );
    crate::deopt::set_force_shape_trip(false);
    let recovered = crate::deopt::take_last_deopt().expect("generated shape trip should deopt");
    assert!(matches!(
        recovered.reason,
        crate::deopt::DeoptReason::ICShapeMismatch { ic_id: 0 }
    ));
    assert_eq!(recovered.resume_pc, 1);
    assert_eq!(recovered.local_values, vec![(5, 0x5eed)]);
    crate::deopt::clear_current_deopt_sites();
}
