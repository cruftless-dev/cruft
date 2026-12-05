use super::*;

#[test]
fn siper2_tonumeric_preserves_direct_call_leaf_osr_stack() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::ToNumeric);
    encode_op(&mut bc, Op::Return);

    let proto = osr_proto_with_locals(bc, 4);
    let jit = compile_function_osr_with_direct_call_leafs(
        &proto,
        &[DirectCallLeafSpec {
            callee_slot: 2,
            leaf: DirectCallLeaf::Arg0AddConst(1.0),
        }],
    )
    .expect("ToNumeric after numeric direct-call leaf should stay OSR-eligible");

    let mut locals = [0.0_f64, 0.0, f64::from_bits(17), 41.0];
    let result = jit.func.call_osr(locals.as_mut_ptr());
    assert_eq!(result, 42.0);
}

#[test]
fn dcosr_rejects_object_arg_f64_bridge_smuggle() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::GetIndex);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Return);

    let proto = osr_proto_with_locals(bc, 4);

    let err = compile_function_inner(&proto, true, false, false)
        .expect_err("object argument must not flow through f64 direct-call bridge");
    assert!(
        err.contains("only supports numeric f64/i64 arg0"),
        "unexpected error: {err}"
    );
}

#[test]
fn dcosr_routes_object_arg_direct_call_void_bridge_in_mdoa() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::GetIndex);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Return);

    let proto = osr_proto_with_locals(bc, 4);
    let parsed = parse_bytecode(&proto.bytecode, &proto.constants, &proto.locals)
        .expect("object-arg direct-call bytecode should parse");
    assert_eq!(direct_call_object_arg_sites(&parsed), vec![(16, 2, 3)]);
    let err = compile_function_inner(&proto, true, false, true)
        .expect_err("MDOA object-arg direct void call has no object ABI bridge yet");
    assert!(
        err.contains("CallDirect1Void lowering requires numeric arg0"),
        "unexpected error: {err}"
    );
}

#[test]
fn dcosr_does_not_poison_arity2_arg0_without_object_evidence() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 6);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 5000);
    encode_op(&mut bc, Op::Lt);
    encode_op(&mut bc, Op::JumpIfFalse);
    let jif_disp_at = bc.len();
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1024);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 2);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 6);
    encode_op(&mut bc, Op::ResetLocalCell);
    encode_u16(&mut bc, 6);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 6);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 6);
    encode_op(&mut bc, Op::ToNumeric);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 7);
    encode_op(&mut bc, Op::Inc);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 8);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 8);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 6);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 7);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::Jump);
    let jump_next_pc = bc.len() + 4;
    encode_i32(&mut bc, 0_i32.wrapping_sub(jump_next_pc as i32));
    let exit_pc = bc.len();
    let jif_disp = exit_pc as i32 - (jif_disp_at + 4) as i32;
    bc[jif_disp_at..jif_disp_at + 4].copy_from_slice(&jif_disp.to_le_bytes());

    let proto = osr_proto_with_locals(bc, 9);
    let parsed = parse_bytecode(&proto.bytecode, &proto.constants, &proto.locals)
        .expect("arity2 direct-call bytecode should parse");
    assert!(
        parsed.iter().any(|(_, op)| {
            matches!(
                op,
                ParsedOp::CallDirect {
                    arity: 2,
                    callee_slot: 1
                }
            )
        }),
        "expected arity2 call to parse as CallDirect, got {parsed:?}"
    );
    assert_eq!(direct_call2_object_numeric_arg_sites(&parsed), Vec::new());

    let jit = compile_function_inner(&proto, true, false, true)
        .expect("MDOA arity2 call without object evidence should avoid object-domain poisoning");
    assert!(jit.mixed_domain_osr);

    std::env::set_var("CRUFT_LEJIT_CALL_DIRECT2_NUM_NUM_BRIDGE", "0");
    let err = compile_function_inner(&proto, true, false, true)
        .expect_err("opt-out should restore the arity2 numeric direct-call mouth gate");
    std::env::remove_var("CRUFT_LEJIT_CALL_DIRECT2_NUM_NUM_BRIDGE");
    assert!(
        err.contains("only supports object arg0 + numeric arg1"),
        "unexpected opt-out error: {err}"
    );
}

#[test]
fn scanner_leaf2_arg0_ignores_unrelated_object_receiver_evidence() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::PushI32(0)),
        (8, ParsedOp::GetIndexOnObject),
        (9, ParsedOp::Pop),
        (
            10,
            ParsedOp::StableCalleePreload {
                upvalue_slot: 0,
                local_slot: 1,
            },
        ),
        (16, ParsedOp::LoadLocal(1)),
        (19, ParsedOp::LoadLocal(0)),
        (22, ParsedOp::PushI32(1)),
        (
            27,
            ParsedOp::CallDirectLeaf2 {
                callee_slot: 1,
                leaf: DirectCallLeaf::ScannerAsciiIdentifierStartPredicate,
            },
        ),
        (29, ParsedOp::Return),
    ];

    assert!(
        object_receiver_slots_in_block(&parsed).contains(&0),
        "fixture should contain stale object evidence for local0"
    );
    assert_eq!(
        direct_call2_object_numeric_arg_sites(&parsed),
        Vec::new(),
        "scanner predicate leaves own their numeric/ascii admission and must not inherit generic object-arg poisoning"
    );
}

#[test]
fn dcosr_admits_arity2_numeric_numeric_direct_call_bridge_in_mdoa() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 6);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 5000);
    encode_op(&mut bc, Op::Lt);
    encode_op(&mut bc, Op::JumpIfFalse);
    let jif_disp_at = bc.len();
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 5);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 7);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 4);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 2);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 5);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 6);
    encode_op(&mut bc, Op::ResetLocalCell);
    encode_u16(&mut bc, 6);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 6);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 6);
    encode_op(&mut bc, Op::ToNumeric);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 7);
    encode_op(&mut bc, Op::Inc);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 8);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 8);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 6);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 7);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::Jump);
    let jump_next_pc = bc.len() + 4;
    encode_i32(&mut bc, 0_i32.wrapping_sub(jump_next_pc as i32));
    let exit_pc = bc.len();
    let jif_disp = exit_pc as i32 - (jif_disp_at + 4) as i32;
    bc[jif_disp_at..jif_disp_at + 4].copy_from_slice(&jif_disp.to_le_bytes());

    let proto = osr_proto_with_locals(bc, 9);
    let parsed = parse_bytecode(&proto.bytecode, &proto.constants, &proto.locals)
        .expect("arity2 numeric direct-call bytecode should parse");
    assert!(
        parsed.iter().any(|(_, op)| {
            matches!(
                op,
                ParsedOp::CallDirect {
                    arity: 2,
                    callee_slot: 2
                }
            )
        }),
        "expected arity2 call to parse as CallDirect, got {parsed:?}"
    );

    let jit = compile_function_inner(&proto, true, false, true)
        .expect("MDOA arity2 numeric+numeric direct call should lower through numeric bridge");
    assert!(jit.mixed_domain_osr);

    std::env::set_var("CRUFT_LEJIT_CALL_DIRECT2_NUM_NUM_BRIDGE", "0");
    let err = compile_function_inner(&proto, true, false, true)
        .expect_err("opt-out should restore the numeric+numeric arity2 mouth gate");
    std::env::remove_var("CRUFT_LEJIT_CALL_DIRECT2_NUM_NUM_BRIDGE");
    assert!(
        err.contains("only supports object arg0 + numeric arg1"),
        "unexpected opt-out error: {err}"
    );
}

#[test]
fn dcosr_routes_direct0_object_return_feeding_object_arg_void_bridge_in_mdoa() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 0);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Return);

    let proto = osr_proto_with_locals(bc, 4);
    let parsed = parse_bytecode(&proto.bytecode, &proto.constants, &proto.locals)
        .expect("direct0 object-return bytecode should parse");
    assert!(
        parsed.iter().any(|(_, op)| {
            matches!(
                op,
                ParsedOp::CallDirect {
                    arity: 0,
                    callee_slot: 1
                }
            )
        }),
        "expected direct0 call to parse as CallDirect, got {parsed:?}"
    );
    assert_eq!(
        direct_call0_object_return_store_sites(&parsed),
        vec![(3, 1, 3)]
    );
    assert!(
        direct_call_object_arg_sites(&parsed)
            .iter()
            .any(|(_, callee_slot, arg_slot)| *callee_slot == 2 && *arg_slot == 3),
        "expected stored direct0 object result to feed arity1 object arg, got {parsed:?}"
    );

    let err = compile_function_inner(&proto, true, false, true)
        .expect_err("MDOA direct0 object return cannot feed object-arg direct void bridge yet");
    assert!(
        err.contains("CallDirect1Void lowering requires numeric arg0"),
        "unexpected error: {err}"
    );
}

#[test]
fn direct_call0_object_return_classifies_immediate_method_consumer() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(1)),
        (
            3,
            ParsedOp::CallDirect {
                arity: 0,
                callee_slot: 1,
            },
        ),
        (5, ParsedOp::IcMethodResolve(7)),
        (6, ParsedOp::IcMethodCall(7)),
    ];

    assert_eq!(
        direct_call0_object_return_store_sites(&parsed),
        vec![(3, 1, u16::MAX)]
    );
    assert!(
        !object_receiver_slots_in_block(&parsed).contains(&u16::MAX),
        "stack-only object return marker must not publish a synthetic local slot"
    );
}

#[test]
fn dcosr_lowers_direct0_numeric_return_in_mixed_domain() {
    extern "C" fn direct0_number(_callee_payload: i64) -> f64 {
        42.0
    }

    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::Lt);
    encode_op(&mut bc, Op::Return);

    let proto = osr_proto_with_locals(bc, 3);
    let parsed = parse_bytecode(&proto.bytecode, &proto.constants, &proto.locals)
        .expect("direct0 numeric bytecode should parse");
    assert!(
        parsed.iter().any(|(_, op)| {
            matches!(
                op,
                ParsedOp::CallDirect {
                    arity: 0,
                    callee_slot: 1
                }
            )
        }),
        "expected direct0 call to parse as CallDirect, got {parsed:?}"
    );
    assert!(
        direct_call0_object_return_store_sites(&parsed).is_empty(),
        "numeric direct0 call must not be classified as object-return"
    );

    crate::deopt::set_active_call_direct0_fn(direct0_number);
    let jit = compile_function_inner(&proto, true, false, true)
        .expect("mixed-domain direct0 numeric call should lower through f64 bridge");
    let mut locals = [0.0, 7.0, 100.0];
    let result = jit.func.call_osr(locals.as_mut_ptr());
    crate::deopt::clear_active_call_direct0_fn();
    assert_eq!(result, 1.0);
    assert!(jit.mixed_domain_osr);
}

#[test]
fn node_api_sink_call_pop_returnundef_uses_void_direct_bridge() {
    let parsed = vec![
        (
            10,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 2,
            },
        ),
        (12, ParsedOp::Pop),
        (13, ParsedOp::ReturnUndef),
    ];

    assert_eq!(direct_call1_void_return_sites(&parsed), vec![(10, 2)]);
}

#[test]
fn node_api_loop_sink_call_pop_uses_void_direct_bridge() {
    let parsed = vec![
        (
            20,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 1,
            },
        ),
        (22, ParsedOp::Pop),
        (23, ParsedOp::LoadLocal(7)),
        (26, ParsedOp::ResetLocalCellNop),
    ];

    assert_eq!(direct_call1_void_return_sites(&parsed), vec![(20, 1)]);
}
