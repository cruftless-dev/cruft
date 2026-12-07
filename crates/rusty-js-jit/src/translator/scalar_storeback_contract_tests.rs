use super::test_fixtures::osr_proto_with_locals;
use super::*;
use rusty_js_bytecode::op::{encode_i32, encode_op, encode_u16};

#[test]
fn osr_storeback_direct_body_minimal_shape_verifies() {
    verify_minimal_osr_storeback_direct_body().unwrap();
}

#[test]
fn osr_storeback_suffix_literal_writer_emits_edge_specific_dense_tail() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::Jump);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 6);
    encode_op(&mut bc, Op::Return);
    let proto = osr_proto_with_locals(bc, 5);
    let contract = OsrScalarStorebackContract {
        payload_slots: vec![0, 1, 2, 3, 4],
        i64_payload_slots: Vec::new(),
        object_payload_slots: Vec::new(),
        string_payload_slots: Vec::new(),
        storeback_slots: Some(vec![0, 1, 2, 3, 4]),
        storeback_suffix_literals: vec![OsrStorebackSuffixLiteral {
            source_pc: 0,
            values: vec![7.0, 99.0],
        }],
    };

    let func = compile_function_inner_with_contract(
        &proto,
        true,
        false,
        false,
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
        true,
        None,
        Some(&contract),
    )
    .expect("suffix literal writer contract should compile");
    let mut out = [0.0; 7];

    assert_eq!(
        func.func
            .call_osr_scalar(&[42.0, 43.0, 44.0, 45.0, 46.0], out.as_mut_ptr()),
        Some(0.0)
    );
    assert_eq!(out, [42.0, 43.0, 44.0, 45.0, 46.0, 7.0, 99.0]);
}

#[test]
fn scalar_mixed_i64_storeback_arity13_seeds_x_slot_from_payload() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::ReturnUndef);
    let mut proto = osr_proto_with_locals(bc, 14);
    proto.locals[1].name = "N".to_string();
    proto.locals[2].name = "sum".to_string();
    proto.locals[3].name = "y".to_string();
    proto.locals[4].name = "ci".to_string();
    proto.locals[5].name = "byteAcc".to_string();
    proto.locals[6].name = "bitNum".to_string();
    proto.locals[7].name = "x".to_string();
    proto.locals[8].name = "cr".to_string();
    proto.locals[9].name = "zr".to_string();
    proto.locals[10].name = "zi".to_string();
    proto.locals[11].name = "tr".to_string();
    proto.locals[12].name = "ti".to_string();
    proto.locals[13].name = "i".to_string();
    let contract = OsrScalarStorebackContract {
        payload_slots: vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13],
        i64_payload_slots: vec![2, 5, 6, 7, 13],
        object_payload_slots: Vec::new(),
        string_payload_slots: Vec::new(),
        storeback_slots: Some(vec![2, 5, 6, 7]),
        storeback_suffix_literals: Vec::new(),
    };

    let func = compile_function_inner_with_contract(
        &proto,
        true,
        false,
        false,
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
        true,
        None,
        Some(&contract),
    )
    .expect("mandelbrot arity-13 mixed-i64 seed contract should compile");
    let mut out = [0.0; 4];

    assert_eq!(func.func.osr_scalar_mixed_i64_arity(), Some(13));
    assert_eq!(
        func.osr_scalar_i64_payload_slots,
        vec![2, 5, 6, 7, 13],
        "the published ABI must retain the exact compiler-selected i64 lanes"
    );
    assert_eq!(
        func.func.call_osr_scalar_mixed_i64_storeback(
            &[400.0, 0.0, 0.0, -1.0, 0.0, 1.0, 37.0, -1.5, -0.25, 2.0, 0.0625, 4.0, 2.0,],
            &[0, 0, 0, 0, 0, 1, 37, 0, 0, 0, 0, 0, 2],
            out.as_mut_ptr(),
        ),
        Some(0.0)
    );
    assert_eq!(out, [0.0, 0.0, 1.0, 37.0]);
}

#[test]
fn mandelbrot_pixel_kernel_do_while_scalar_storeback_matches_js_oracle() {
    let mut bc = Vec::new();
    for slot in 2..=6 {
        encode_op(&mut bc, Op::PushI32);
        encode_i32(&mut bc, 0);
        encode_op(&mut bc, Op::InitLocal);
        encode_u16(&mut bc, slot);
    }

    let loop_top = bc.len();

    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 2);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::Mul);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::Mul);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::Pop);

    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 4);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 5);
    encode_op(&mut bc, Op::Sub);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::Pop);

    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::Mul);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 4);
    encode_op(&mut bc, Op::Pop);

    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::Mul);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 5);
    encode_op(&mut bc, Op::Pop);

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

    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 6);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 50);
    encode_op(&mut bc, Op::Lt);
    encode_op(&mut bc, Op::JumpIfFalse);
    let max_iter_exit_disp_at = bc.len();
    encode_i32(&mut bc, 0);

    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 4);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 5);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 4);
    encode_op(&mut bc, Op::Le);
    encode_op(&mut bc, Op::JumpIfTrue);
    let backedge_next_pc = bc.len() + 4;
    encode_i32(&mut bc, loop_top as i32 - backedge_next_pc as i32);

    let exit_pc = bc.len();
    let max_iter_disp = exit_pc as i32 - (max_iter_exit_disp_at + 4) as i32;
    bc[max_iter_exit_disp_at..max_iter_exit_disp_at + 4]
        .copy_from_slice(&max_iter_disp.to_le_bytes());
    let kernel_prefix = bc;

    let contract = OsrScalarReturnContract {
        payload_slots: vec![0, 1],
        i64_payload_slots: Vec::new(),
        return_slot: 6,
    };
    let mut i_count_bc = kernel_prefix.clone();
    encode_op(&mut i_count_bc, Op::LoadLocal);
    encode_u16(&mut i_count_bc, 6);
    encode_op(&mut i_count_bc, Op::Return);
    let proto = osr_proto_with_locals(i_count_bc, 9);
    let jit = compile_function_osr_direct_leaf_scalar_return(&proto, &[], &contract)
        .expect("Mandelbrot per-pixel kernel should compile as scalar return");
    assert_eq!(jit.func.osr_scalar_single_return_arity(), Some(2));
    assert_eq!(
        jit.func.call_osr_scalar_return(&[-1.0, -1.5]),
        Some(2.0),
        "escape pixel should return the final i count"
    );
    assert_eq!(
        jit.func.call_osr_scalar_return(&[0.0, 0.0]),
        Some(50.0),
        "max-iteration pixel should return the final i count"
    );

    let bit_contract = OsrScalarReturnContract {
        payload_slots: vec![0, 1],
        i64_payload_slots: Vec::new(),
        return_slot: 9,
    };
    let mut bit_bc = kernel_prefix;
    encode_op(&mut bit_bc, Op::LoadLocal);
    encode_u16(&mut bit_bc, 4);
    encode_op(&mut bit_bc, Op::LoadLocal);
    encode_u16(&mut bit_bc, 5);
    encode_op(&mut bit_bc, Op::Add);
    encode_op(&mut bit_bc, Op::PushI32);
    encode_i32(&mut bit_bc, 4);
    encode_op(&mut bit_bc, Op::Le);
    encode_op(&mut bit_bc, Op::StoreLocal);
    encode_u16(&mut bit_bc, 9);
    encode_op(&mut bit_bc, Op::LoadLocal);
    encode_u16(&mut bit_bc, 9);
    encode_op(&mut bit_bc, Op::Return);
    let bit_proto = osr_proto_with_locals(bit_bc, 10);
    let bit_jit = compile_function_osr_direct_leaf_scalar_return(&bit_proto, &[], &bit_contract)
        .expect("Mandelbrot per-pixel bit predicate should compile as scalar return");
    assert_eq!(
        bit_jit.func.call_osr_scalar_return(&[-1.0, -1.5]),
        Some(0.0),
        "escape pixel should return false for tr + ti <= 4"
    );
    assert_eq!(
        bit_jit.func.call_osr_scalar_return(&[0.0, 0.0]),
        Some(1.0),
        "max-iteration pixel should return true for tr + ti <= 4"
    );
}

#[test]
fn mandelbrot_byte_packing_flush_scalar_i64_return_matches_js_oracle() {
    let mut bc = Vec::new();

    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::Shl);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::BitOr);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Pop);

    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::ToNumeric);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 4);
    encode_op(&mut bc, Op::Inc);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 5);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 5);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 4);
    encode_op(&mut bc, Op::Pop);

    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 8);
    encode_op(&mut bc, Op::StrictEq);
    encode_op(&mut bc, Op::JumpIfFalse);
    let no_flush_disp_at = bc.len();
    encode_i32(&mut bc, 0);

    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 255);
    encode_op(&mut bc, Op::BitAnd);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::UShr);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::Pop);
    for slot in [0_u16, 1_u16] {
        encode_op(&mut bc, Op::PushI32);
        encode_i32(&mut bc, 0);
        encode_op(&mut bc, Op::Dup);
        encode_op(&mut bc, Op::StoreLocal);
        encode_u16(&mut bc, slot);
        encode_op(&mut bc, Op::Pop);
    }

    let exit_pc = bc.len();
    let no_flush_disp = exit_pc as i32 - (no_flush_disp_at + 4) as i32;
    bc[no_flush_disp_at..no_flush_disp_at + 4].copy_from_slice(&no_flush_disp.to_le_bytes());

    let compile_return_slot = |return_slot: usize| {
        let mut body = bc.clone();
        encode_op(&mut body, Op::LoadLocal);
        encode_u16(&mut body, return_slot as u16);
        encode_op(&mut body, Op::Return);
        let contract = OsrScalarReturnContract {
            payload_slots: vec![0, 1, 2, 3],
            i64_payload_slots: vec![0, 1, 2, 3],
            return_slot,
        };
        let proto = osr_proto_with_locals(body, 6);
        compile_function_osr_direct_leaf_scalar_return(&proto, &[], &contract)
            .expect("Mandelbrot byte-pack step should compile as i64 scalar return")
    };

    let byte_acc = compile_return_slot(0);
    let bit_num = compile_return_slot(1);
    let sum = compile_return_slot(3);

    assert_eq!(
        byte_acc.func.call_osr_scalar_i64_return(&[2, 3, 1, 10]),
        Some(5.0)
    );
    assert_eq!(
        bit_num.func.call_osr_scalar_i64_return(&[2, 3, 1, 10]),
        Some(4.0)
    );
    assert_eq!(
        sum.func.call_osr_scalar_i64_return(&[2, 3, 1, 10]),
        Some(10.0)
    );

    assert_eq!(
        byte_acc.func.call_osr_scalar_i64_return(&[85, 7, 1, 10]),
        Some(0.0)
    );
    assert_eq!(
        bit_num.func.call_osr_scalar_i64_return(&[85, 7, 1, 10]),
        Some(0.0)
    );
    assert_eq!(
        sum.func.call_osr_scalar_i64_return(&[85, 7, 1, 10]),
        Some(181.0)
    );
}

#[test]
fn scalar_storeback_contract_can_explicitly_narrow_writeback_slots() {
    let default_contract = OsrScalarStorebackContract {
        payload_slots: vec![0, 4, 5, 6],
        i64_payload_slots: Vec::new(),
        object_payload_slots: vec![0],
        string_payload_slots: Vec::new(),
        storeback_slots: None,
        storeback_suffix_literals: Vec::new(),
    };
    assert_eq!(
        scalar_storeback_contract_storeback_slots(&default_contract),
        vec![4, 5, 6]
    );

    let explicit_contract = OsrScalarStorebackContract {
        payload_slots: vec![0, 4, 5, 6],
        i64_payload_slots: Vec::new(),
        object_payload_slots: vec![0],
        string_payload_slots: Vec::new(),
        storeback_slots: Some(vec![4, 4]),
        storeback_suffix_literals: Vec::new(),
    };
    assert_eq!(
        scalar_storeback_contract_storeback_slots(&explicit_contract),
        vec![4]
    );
}

#[test]
fn scalar_storeback_contract_refuses_slots_outside_local_table() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::Jump);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::ReturnUndef);
    let proto = osr_proto_with_locals(bc, 3);
    let contract = OsrScalarStorebackContract {
        payload_slots: vec![0, 1],
        i64_payload_slots: Vec::new(),
        object_payload_slots: vec![0],
        string_payload_slots: Vec::new(),
        storeback_slots: Some(vec![1, 4]),
        storeback_suffix_literals: Vec::new(),
    };

    let err = compile_function_osr_mixed_scalar_storeback(
        &proto,
        &[],
        &contract,
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
    )
    .expect_err("out-of-range storeback slot should refuse before codegen");

    assert!(
        err.contains("OSR storeback slot 4 exceeds local count 3"),
        "unexpected compile error: {err}"
    );
}

#[test]
fn scalar_storeback_mixed_capture_callback_body_publishes_two_writebacks() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 4);
    encode_op(&mut bc, Op::ToNumeric);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::Inc);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 4);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 5);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 6);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 7);
    encode_op(&mut bc, Op::BitAnd);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Mul);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 4);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 3);
    encode_op(&mut bc, Op::BitAnd);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 5);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::ReturnUndef);

    let proto = osr_proto_with_locals(bc, 7);
    let contract = OsrScalarStorebackContract {
        payload_slots: vec![0, 4, 5, 6],
        i64_payload_slots: Vec::new(),
        object_payload_slots: Vec::new(),
        string_payload_slots: Vec::new(),
        storeback_slots: Some(vec![4, 5]),
        storeback_suffix_literals: Vec::new(),
    };

    let compiled = compile_function_osr_mixed_scalar_storeback(
        &proto,
        &[],
        &contract,
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
    )
    .expect("mixed-capture scalar storeback callback body should compile");
    let mut out = [0.0; 2];

    assert_eq!(compiled.func.osr_scalar_arity(), Some(4));
    assert!(compiled
        .func
        .call_osr_scalar(&[1.0, 0.0, 0.0, 3.0], out.as_mut_ptr())
        .is_some());
    assert_eq!(out, [1.0, 4.0]);

    assert!(compiled
        .func
        .call_osr_scalar(&[12.0, 4682.0, 113251.0, 3999.0], out.as_mut_ptr())
        .is_some());
    assert_eq!(out, [4683.0, 113338.0]);
}

#[test]
fn compact_string_f64_storeback_contract_uses_mixed_i64_abi_by_default() {
    std::env::remove_var("CRUFT_LEJIT_DYNAMIC_CALL_MIXED_PAYLOAD_ABI_COMPILE_WITNESS");
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::Jump);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::ReturnUndef);
    let proto = osr_proto_with_locals(bc, 8);
    let contract = OsrScalarStorebackContract {
        payload_slots: vec![0, 1, 2, 5],
        i64_payload_slots: Vec::new(),
        object_payload_slots: Vec::new(),
        string_payload_slots: vec![0],
        storeback_slots: Some(vec![1, 2, 5]),
        storeback_suffix_literals: Vec::new(),
    };

    let compiled = compile_function_osr_mixed_scalar_storeback(
        &proto,
        &[],
        &contract,
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
    )
    .expect("compact string/f64 storeback contract should compile as mixed ABI");

    assert_eq!(compiled.func.osr_scalar_arity(), Some(4));
    assert_eq!(compiled.func.osr_scalar_mixed_i64_arity(), Some(4));
    std::env::remove_var("CRUFT_LEJIT_DYNAMIC_CALL_MIXED_PAYLOAD_ABI_COMPILE_WITNESS");
}

#[test]
fn compact_string_head_f64_tail_storeback_contract_uses_mixed_i64_abi_by_default() {
    std::env::remove_var("CRUFT_LEJIT_DYNAMIC_CALL_MIXED_PAYLOAD_ABI_COMPILE_WITNESS");
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::Jump);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::ReturnUndef);
    let proto = osr_proto_with_locals(bc, 10);
    let contract = OsrScalarStorebackContract {
        payload_slots: vec![0, 1, 4, 8, 9],
        i64_payload_slots: Vec::new(),
        object_payload_slots: vec![4, 8],
        string_payload_slots: vec![0],
        storeback_slots: Some(vec![9]),
        storeback_suffix_literals: Vec::new(),
    };

    let compiled = compile_function_osr_mixed_scalar_storeback(
        &proto,
        &[],
        &contract,
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
    )
    .expect("compact string-head/f64-tail storeback contract should compile as mixed ABI");

    assert_eq!(compiled.func.osr_scalar_arity(), Some(5));
    assert_eq!(compiled.func.osr_scalar_mixed_i64_arity(), Some(5));
    assert!(matches!(
        compiled.func,
        JitFn::ArityOsrScalarMixedI64Storeback5StringHead(_)
    ));
    std::env::remove_var("CRUFT_LEJIT_DYNAMIC_CALL_MIXED_PAYLOAD_ABI_COMPILE_WITNESS");
}

#[test]
fn compact_arity2_string_head_numeric_storeback_contract_uses_mixed_i64_abi_by_default() {
    std::env::remove_var("CRUFT_LEJIT_DYNAMIC_CALL_MIXED_PAYLOAD_ABI_COMPILE_WITNESS");
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::Jump);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::ReturnUndef);
    let proto = osr_proto_with_locals(bc, 13);
    let contract = OsrScalarStorebackContract {
        payload_slots: vec![4, 12],
        i64_payload_slots: Vec::new(),
        object_payload_slots: Vec::new(),
        string_payload_slots: vec![4],
        storeback_slots: Some(vec![12]),
        storeback_suffix_literals: Vec::new(),
    };

    let compiled = compile_function_osr_mixed_scalar_storeback(
        &proto,
        &[],
        &contract,
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
    )
    .expect("arity2 string-head/numeric-storeback contract should compile as mixed ABI");

    assert_eq!(compiled.func.osr_scalar_arity(), Some(2));
    assert_eq!(compiled.func.osr_scalar_mixed_i64_arity(), Some(2));
    assert!(matches!(
        compiled.func,
        JitFn::ArityOsrScalarMixedI64Storeback2StringHead(_)
    ));
    std::env::remove_var("CRUFT_LEJIT_DYNAMIC_CALL_MIXED_PAYLOAD_ABI_COMPILE_WITNESS");
}

#[test]
fn mixed_string_head_generated_entry_requires_numeric_storeback_contract() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::ReturnUndef);
    let proto = osr_proto_with_locals(bc, 2);
    let contract = OsrScalarStorebackContract {
        payload_slots: vec![0, 1],
        i64_payload_slots: Vec::new(),
        object_payload_slots: Vec::new(),
        string_payload_slots: vec![0],
        storeback_slots: Some(vec![0, 1]),
        storeback_suffix_literals: Vec::new(),
    };
    let compiled = compile_function_osr_mixed_scalar_storeback(
        &proto,
        &[],
        &contract,
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
    )
    .expect("mixed string storeback must compile");
    let bits = 0xfff8_0000_0000_0042_u64;
    let mut output = [0.0; 2];
    assert!(compiled
        .func
        .call_osr_scalar_mixed_i64_storeback(
            &[f64::from_bits(bits), 7.0],
            &[bits as i64, 0],
            output.as_mut_ptr(),
        )
        .is_none());
    let admitted = OsrScalarStorebackContract {
        storeback_slots: Some(vec![1]),
        ..contract
    };
    let compiled = compile_function_osr_mixed_scalar_storeback(
        &proto,
        &[],
        &admitted,
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
    )
    .expect("numeric storeback contract must compile");
    assert!(compiled
        .func
        .call_osr_scalar_mixed_i64_storeback(
            &[f64::from_bits(bits), 7.0],
            &[bits as i64, 0],
            output.as_mut_ptr(),
        )
        .is_some());
    assert_eq!(output[0], 7.0);
}

#[test]
fn mixed_string_head_generated_length_passes_handle_to_bridge() {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEEN: AtomicU64 = AtomicU64::new(0);
    extern "C" fn length(handle: f64) -> i64 {
        SEEN.store(handle.to_bits(), Ordering::SeqCst);
        if handle.to_bits() & 0xffff == 0x43 {
            -1
        } else {
            13
        }
    }
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::ReturnUndef);
    let mut proto = osr_proto_with_locals(bc, 2);
    proto
        .constants
        .intern(Constant::String("length".to_string()));
    let contract = OsrScalarStorebackContract {
        payload_slots: vec![0, 1],
        i64_payload_slots: Vec::new(),
        object_payload_slots: Vec::new(),
        string_payload_slots: vec![0],
        storeback_slots: Some(vec![1]),
        storeback_suffix_literals: Vec::new(),
    };
    let compiled = compile_function_osr_mixed_scalar_storeback(
        &proto,
        &[],
        &contract,
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
    )
    .expect("string length must compile");
    crate::deopt::set_active_owned_string_result_len_i64_fn(length);
    let bits = 0xfff8_0000_0000_0042_u64;
    let mut output = [0.0];
    SEEN.store(0, Ordering::SeqCst);
    assert!(compiled
        .func
        .call_osr_scalar_mixed_i64_storeback(
            &[f64::from_bits(bits), 0.0],
            &[bits as i64, 0],
            output.as_mut_ptr(),
        )
        .is_some());
    assert_eq!(SEEN.load(Ordering::SeqCst), bits, "output={output:?}");
    assert_eq!(output[0], 13.0);
    let invalid = bits + 1;
    crate::deopt::set_current_deopt_sites(&compiled.deopt_sites);
    let _ = crate::deopt::take_last_deopt();
    output[0] = 0.0;
    assert!(compiled
        .func
        .call_osr_scalar_mixed_i64_storeback(
            &[f64::from_bits(invalid), 0.0],
            &[invalid as i64, 0],
            output.as_mut_ptr(),
        )
        .is_some());
    assert_eq!(SEEN.load(Ordering::SeqCst), invalid);
    assert_eq!(output[0], -1.0);
    assert!(crate::deopt::take_last_deopt().is_none());
    crate::deopt::clear_current_deopt_sites();
}

#[test]
fn compact_arity3_string_head_numeric_storebacks_contract_uses_mixed_i64_abi_by_default() {
    std::env::remove_var("CRUFT_LEJIT_DYNAMIC_CALL_MIXED_PAYLOAD_ABI_COMPILE_WITNESS");
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::Jump);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::ReturnUndef);
    let proto = osr_proto_with_locals(bc, 13);
    let contract = OsrScalarStorebackContract {
        payload_slots: vec![4, 11, 12],
        i64_payload_slots: Vec::new(),
        object_payload_slots: Vec::new(),
        string_payload_slots: vec![4],
        storeback_slots: Some(vec![11, 12]),
        storeback_suffix_literals: Vec::new(),
    };

    let compiled = compile_function_osr_mixed_scalar_storeback(
        &proto,
        &[],
        &contract,
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
    )
    .expect("arity3 string-head/numeric-storebacks contract should compile as mixed ABI");

    assert_eq!(compiled.func.osr_scalar_arity(), Some(3));
    assert_eq!(compiled.func.osr_scalar_mixed_i64_arity(), Some(3));
    assert!(matches!(
        compiled.func,
        JitFn::ArityOsrScalarMixedI64Storeback3StringHead(_)
    ));
    std::env::remove_var("CRUFT_LEJIT_DYNAMIC_CALL_MIXED_PAYLOAD_ABI_COMPILE_WITNESS");
}

#[test]
fn compact_arity3_string_object_head_numeric_tail_storeback_contract_uses_mixed_i64_abi() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::Jump);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::ReturnUndef);
    let proto = osr_proto_with_locals(bc, 13);
    let mut contract = OsrScalarStorebackContract {
        payload_slots: vec![4, 11, 12],
        i64_payload_slots: Vec::new(),
        object_payload_slots: vec![11],
        string_payload_slots: vec![4],
        storeback_slots: Some(vec![12]),
        storeback_suffix_literals: Vec::new(),
    };

    let compiled = compile_function_osr_mixed_scalar_storeback(
        &proto,
        &[],
        &contract,
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
    )
    .expect("string/object-head/numeric-tail contract should compile as mixed ABI");

    assert_eq!(compiled.func.osr_scalar_arity(), Some(3));
    assert_eq!(compiled.func.osr_scalar_mixed_i64_arity(), Some(3));
    assert!(matches!(
        compiled.func,
        JitFn::ArityOsrScalarMixedI64Storeback3StringObjectHead(_)
    ));
    assert!(
        mixed_width_storeback_abi_facts(Some(&contract)).dynamic_call_mixed_width_storeback_abi
    );
    contract.storeback_slots = Some(vec![11]);
    assert!(
        !mixed_width_storeback_abi_facts(Some(&contract)).dynamic_call_mixed_width_storeback_abi
    );
}

#[test]
fn compact_arity3_string_middle_numeric_storeback_contract_uses_mixed_i64_abi() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::Jump);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::ReturnUndef);
    let proto = osr_proto_with_locals(bc, 14);
    let mut contract = OsrScalarStorebackContract {
        payload_slots: vec![9, 12, 13],
        i64_payload_slots: Vec::new(),
        object_payload_slots: Vec::new(),
        string_payload_slots: vec![12],
        storeback_slots: Some(vec![9]),
        storeback_suffix_literals: Vec::new(),
    };
    let compiled = compile_function_osr_mixed_scalar_storeback(
        &proto,
        &[],
        &contract,
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
    )
    .expect("string-middle contract should use a mixed ABI");
    assert_eq!(compiled.func.osr_scalar_mixed_i64_arity(), Some(3));
    assert!(matches!(
        compiled.func,
        JitFn::ArityOsrScalarMixedI64Storeback3ObjectMiddle(_)
    ));
    assert!(
        mixed_width_storeback_abi_facts(Some(&contract)).dynamic_call_mixed_width_storeback_abi
    );
    contract.storeback_slots = Some(vec![12]);
    assert!(
        !mixed_width_storeback_abi_facts(Some(&contract)).dynamic_call_mixed_width_storeback_abi
    );
    contract.storeback_slots = Some(vec![9]);
    contract.object_payload_slots.push(13);
    assert!(
        !mixed_width_storeback_abi_facts(Some(&contract)).dynamic_call_mixed_width_storeback_abi
    );
}

#[test]
fn compact_arity3_object_middle_numeric_tail_storeback_contract_uses_mixed_i64_abi_by_default() {
    std::env::remove_var("CRUFT_LEJIT_DYNAMIC_CALL_MIXED_PAYLOAD_ABI_COMPILE_WITNESS");
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::Jump);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::ReturnUndef);
    let proto = osr_proto_with_locals(bc, 8);
    let contract = OsrScalarStorebackContract {
        payload_slots: vec![1, 2, 3],
        i64_payload_slots: Vec::new(),
        object_payload_slots: vec![2],
        string_payload_slots: Vec::new(),
        storeback_slots: Some(vec![3]),
        storeback_suffix_literals: Vec::new(),
    };

    let compiled = compile_function_osr_mixed_scalar_storeback_entry_this_object_payload_policy(
        &proto,
        &[],
        &contract,
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
    )
    .expect("arity3 object-middle/numeric-tail-storeback contract should compile as mixed ABI");

    assert_eq!(compiled.func.osr_scalar_arity(), Some(3));
    assert_eq!(compiled.func.osr_scalar_mixed_i64_arity(), Some(3));
    assert!(matches!(
        compiled.func,
        JitFn::ArityOsrScalarMixedI64Storeback3ObjectMiddle(_)
    ));
    std::env::remove_var("CRUFT_LEJIT_DYNAMIC_CALL_MIXED_PAYLOAD_ABI_COMPILE_WITNESS");
}

#[test]
fn object_second_no_storeback_contract_uses_mixed_i64_abi_by_default() {
    std::env::remove_var("CRUFT_LEJIT_DYNAMIC_CALL_MIXED_PAYLOAD_ABI_COMPILE_WITNESS");
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::Jump);
    encode_i32(&mut bc, 0);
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

    let compiled = compile_function_osr_mixed_scalar_storeback(
        &proto,
        &[],
        &contract,
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
    )
    .expect("object-second/no-storeback contract should compile as mixed ABI");

    assert_eq!(compiled.func.osr_scalar_arity(), Some(5));
    assert_eq!(compiled.func.osr_scalar_mixed_i64_arity(), Some(5));
    assert!(matches!(
        compiled.func,
        JitFn::ArityOsrScalarMixedI64Storeback5ObjectSecondNoStoreback(_)
    ));
    std::env::remove_var("CRUFT_LEJIT_DYNAMIC_CALL_MIXED_PAYLOAD_ABI_COMPILE_WITNESS");
}

#[test]
fn string_pair_object_pair_numeric_tail_contract_uses_mixed_i64_abi_by_default() {
    std::env::remove_var("CRUFT_LEJIT_DYNAMIC_CALL_MIXED_PAYLOAD_ABI_COMPILE_WITNESS");
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::Jump);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::ReturnUndef);
    let proto = osr_proto_with_locals(bc, 24);
    let contract = OsrScalarStorebackContract {
        payload_slots: vec![3, 4, 15, 17, 20],
        i64_payload_slots: Vec::new(),
        object_payload_slots: vec![15, 17],
        string_payload_slots: vec![3, 4],
        storeback_slots: Some(Vec::new()),
        storeback_suffix_literals: Vec::new(),
    };

    let compiled = compile_function_osr_mixed_scalar_storeback(
        &proto,
        &[],
        &contract,
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
    )
    .expect("string/object pair contract should compile as a mixed ABI");

    assert_eq!(compiled.func.osr_scalar_arity(), Some(5));
    assert_eq!(compiled.func.osr_scalar_mixed_i64_arity(), Some(5));
    assert!(matches!(
        compiled.func,
        JitFn::ArityOsrScalarMixedI64Storeback5StringPairObjectPair(_)
    ));
}

#[test]
fn map_update_string_key_storeback_contract_uses_map_string_key_mixed_i64_abi_by_default() {
    std::env::remove_var("CRUFT_LEJIT_DYNAMIC_CALL_MIXED_PAYLOAD_ABI_COMPILE_WITNESS");
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::Jump);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::ReturnUndef);
    let proto = osr_proto_with_locals(bc, 10);
    for storeback_slots in [vec![3, 4], vec![3]] {
        let contract = OsrScalarStorebackContract {
            payload_slots: vec![0, 1, 2, 3, 4],
            i64_payload_slots: Vec::new(),
            object_payload_slots: vec![1],
            string_payload_slots: vec![4],
            storeback_slots: Some(storeback_slots),
            storeback_suffix_literals: Vec::new(),
        };

        let compiled = compile_function_osr_mixed_scalar_storeback(
            &proto,
            &[],
            &contract,
            &[],
            &[],
            &[],
            &[],
            &[],
            &[],
        )
        .expect("map-update string-key storeback contract should compile as mixed ABI");

        assert_eq!(compiled.func.osr_scalar_arity(), Some(5));
        assert_eq!(compiled.func.osr_scalar_mixed_i64_arity(), Some(5));
        assert!(compiled
            .func
            .is_osr_scalar_mixed_i64_storeback5_map_string_key());
    }
    std::env::remove_var("CRUFT_LEJIT_DYNAMIC_CALL_MIXED_PAYLOAD_ABI_COMPILE_WITNESS");
}

#[test]
fn map_update_string_key_stable_receiver_contract_uses_mixed_i64_abi_by_default() {
    std::env::remove_var("CRUFT_LEJIT_DYNAMIC_CALL_MIXED_PAYLOAD_ABI_COMPILE_WITNESS");
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::Jump);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::ReturnUndef);
    let proto = osr_proto_with_locals(bc, 10);
    let contract = OsrScalarStorebackContract {
        payload_slots: vec![0, 1, 2, 3, 4, 7],
        i64_payload_slots: Vec::new(),
        object_payload_slots: vec![1],
        string_payload_slots: vec![4, 7],
        storeback_slots: Some(vec![3]),
        storeback_suffix_literals: Vec::new(),
    };

    let compiled = compile_function_osr_mixed_scalar_storeback(
        &proto,
        &[],
        &contract,
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
    )
    .expect("map-update stable receiver contract should compile as mixed ABI");

    assert_eq!(compiled.func.osr_scalar_arity(), Some(6));
    assert_eq!(compiled.func.osr_scalar_mixed_i64_arity(), Some(6));
    assert!(matches!(
        compiled.func,
        JitFn::ArityOsrScalarMixedI64Storeback6(_)
    ));
    std::env::remove_var("CRUFT_LEJIT_DYNAMIC_CALL_MIXED_PAYLOAD_ABI_COMPILE_WITNESS");
}

#[test]
fn object_head_stable_string_tail_contract_uses_mixed_i64_abi_by_default() {
    std::env::remove_var("CRUFT_LEJIT_DYNAMIC_CALL_MIXED_PAYLOAD_ABI_COMPILE_WITNESS");
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::Jump);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::ReturnUndef);
    let proto = osr_proto_with_locals(bc, 10);
    let contract = OsrScalarStorebackContract {
        payload_slots: vec![1, 2, 3, 7],
        i64_payload_slots: Vec::new(),
        object_payload_slots: vec![1],
        string_payload_slots: vec![7],
        storeback_slots: Some(vec![3]),
        storeback_suffix_literals: Vec::new(),
    };

    let compiled = compile_function_osr_mixed_scalar_storeback(
        &proto,
        &[],
        &contract,
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
    )
    .expect("object-head/stable-string-tail contract should compile as mixed ABI");

    assert_eq!(compiled.func.osr_scalar_arity(), Some(4));
    assert_eq!(compiled.func.osr_scalar_mixed_i64_arity(), Some(4));
    assert!(matches!(
        compiled.func,
        JitFn::ArityOsrScalarMixedI64Storeback4ObjectHeadStringTail(_)
    ));
    std::env::remove_var("CRUFT_LEJIT_DYNAMIC_CALL_MIXED_PAYLOAD_ABI_COMPILE_WITNESS");
}

#[test]
fn object_pair_head_arity4_contract_uses_mixed_i64_abi_by_default() {
    std::env::remove_var("CRUFT_LEJIT_DYNAMIC_CALL_MIXED_PAYLOAD_ABI_COMPILE_WITNESS");
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::Jump);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::ReturnUndef);
    let proto = osr_proto_with_locals(bc, 10);
    let contract = OsrScalarStorebackContract {
        payload_slots: vec![1, 2, 3, 4],
        i64_payload_slots: Vec::new(),
        object_payload_slots: vec![1, 2],
        string_payload_slots: Vec::new(),
        storeback_slots: Some(vec![3, 4]),
        storeback_suffix_literals: Vec::new(),
    };

    let compiled = compile_function_osr_mixed_scalar_storeback(
        &proto,
        &[],
        &contract,
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
    )
    .expect("object-pair-head/numeric-tail-storeback contract should compile as mixed ABI");

    assert_eq!(compiled.func.osr_scalar_arity(), Some(4));
    assert_eq!(compiled.func.osr_scalar_mixed_i64_arity(), Some(4));
    assert!(matches!(
        compiled.func,
        JitFn::ArityOsrScalarMixedI64Storeback4ObjectPairHead(_)
    ));
    std::env::remove_var("CRUFT_LEJIT_DYNAMIC_CALL_MIXED_PAYLOAD_ABI_COMPILE_WITNESS");
}

#[test]
fn object_pair_head_arity4_no_storeback_contract_uses_mixed_i64_abi() {
    std::env::remove_var("CRUFT_LEJIT_DYNAMIC_CALL_MIXED_PAYLOAD_ABI_COMPILE_WITNESS");
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::Jump);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::ReturnUndef);
    let proto = osr_proto_with_locals(bc, 10);
    let contract = OsrScalarStorebackContract {
        payload_slots: vec![1, 2, 3, 4],
        i64_payload_slots: Vec::new(),
        object_payload_slots: vec![1, 2],
        string_payload_slots: Vec::new(),
        storeback_slots: Some(Vec::new()),
        storeback_suffix_literals: Vec::new(),
    };

    let compiled = compile_function_osr_mixed_scalar_storeback(
        &proto,
        &[],
        &contract,
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
    )
    .expect("object-pair-head/numeric-tail no-storeback contract should compile as mixed ABI");

    assert_eq!(compiled.func.osr_scalar_arity(), Some(4));
    assert_eq!(compiled.func.osr_scalar_mixed_i64_arity(), Some(4));
    assert!(matches!(
        compiled.func,
        JitFn::ArityOsrScalarMixedI64Storeback4ObjectPairHead(_)
    ));
    std::env::remove_var("CRUFT_LEJIT_DYNAMIC_CALL_MIXED_PAYLOAD_ABI_COMPILE_WITNESS");
}

#[test]
fn object_second_arity4_contract_uses_mixed_i64_abi_by_default() {
    std::env::remove_var("CRUFT_LEJIT_DYNAMIC_CALL_MIXED_PAYLOAD_ABI_COMPILE_WITNESS");
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::Jump);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::ReturnUndef);
    let proto = osr_proto_with_locals(bc, 10);
    let contract = OsrScalarStorebackContract {
        payload_slots: vec![0, 1, 2, 3],
        i64_payload_slots: Vec::new(),
        object_payload_slots: vec![1],
        string_payload_slots: Vec::new(),
        storeback_slots: Some(vec![2]),
        storeback_suffix_literals: Vec::new(),
    };

    let compiled = compile_function_osr_mixed_scalar_storeback(
        &proto,
        &[],
        &contract,
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
    )
    .expect("object-second/numeric storeback contract should compile as mixed ABI");

    assert_eq!(compiled.func.osr_scalar_arity(), Some(4));
    assert_eq!(compiled.func.osr_scalar_mixed_i64_arity(), Some(4));
    assert!(matches!(
        compiled.func,
        JitFn::ArityOsrScalarMixedI64Storeback4ObjectSecond(_)
    ));
    std::env::remove_var("CRUFT_LEJIT_DYNAMIC_CALL_MIXED_PAYLOAD_ABI_COMPILE_WITNESS");
}

#[test]
fn string_object_head_arity12_contract_requires_numeric_only_storeback() {
    std::env::remove_var("CRUFT_LEJIT_DYNAMIC_CALL_MIXED_PAYLOAD_ABI_COMPILE_WITNESS");
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::Jump);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::ReturnUndef);
    let proto = osr_proto_with_locals(bc, 20);
    let base_payload = vec![3, 4, 5, 7, 11, 12, 13, 14, 15, 16, 17, 18];

    let object_storeback_contract = OsrScalarStorebackContract {
        payload_slots: base_payload.clone(),
        i64_payload_slots: Vec::new(),
        object_payload_slots: vec![5, 7, 11],
        string_payload_slots: vec![3, 4],
        storeback_slots: Some(vec![7, 12, 13, 14, 16, 17, 18]),
        storeback_suffix_literals: Vec::new(),
    };
    let object_storeback_compiled = compile_function_osr_mixed_scalar_storeback(
        &proto,
        &[],
        &object_storeback_contract,
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
    )
    .expect("site472 object-storeback contract should compile fail-closed");
    assert_eq!(object_storeback_compiled.func.osr_scalar_arity(), Some(12));
    assert_eq!(
        object_storeback_compiled.func.osr_scalar_mixed_i64_arity(),
        None,
        "object carrier slot 7 cannot be returned through the mixed f64 storeback ABI"
    );

    let numeric_storeback_contract = OsrScalarStorebackContract {
        payload_slots: base_payload,
        i64_payload_slots: Vec::new(),
        object_payload_slots: vec![5, 7, 11],
        string_payload_slots: vec![3, 4],
        storeback_slots: Some(vec![12, 13, 14, 16, 17, 18]),
        storeback_suffix_literals: Vec::new(),
    };
    let numeric_storeback_compiled = compile_function_osr_mixed_scalar_storeback(
        &proto,
        &[],
        &numeric_storeback_contract,
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
    )
    .expect("site472 numeric-only storeback contract should compile as mixed ABI");
    assert_eq!(numeric_storeback_compiled.func.osr_scalar_arity(), Some(12));
    assert_eq!(
        numeric_storeback_compiled.func.osr_scalar_mixed_i64_arity(),
        Some(12)
    );
    assert!(matches!(
        numeric_storeback_compiled.func,
        JitFn::ArityOsrScalarMixedI64Storeback12StringObjectHead(_)
    ));
    std::env::remove_var("CRUFT_LEJIT_DYNAMIC_CALL_MIXED_PAYLOAD_ABI_COMPILE_WITNESS");
}

fn counted_loop_with_guarded_arm(then_arm: impl Fn(&mut Vec<u8>)) -> Vec<u8> {
    let mut bc = Vec::new();
    let loop_top = bc.len();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 180_000);
    encode_op(&mut bc, Op::Lt);
    encode_op(&mut bc, Op::JumpIfFalse);
    let exit_disp_at = bc.len();
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 4000);
    encode_op(&mut bc, Op::StrictEq);
    encode_op(&mut bc, Op::JumpIfFalse);
    let skip_disp_at = bc.len();
    encode_i32(&mut bc, 0);
    then_arm(&mut bc);
    let step_pc = bc.len();
    let skip_disp = step_pc as i32 - (skip_disp_at + 4) as i32;
    bc[skip_disp_at..skip_disp_at + 4].copy_from_slice(&skip_disp.to_le_bytes());
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::Jump);
    let jump_next_pc = bc.len() + 4;
    encode_i32(&mut bc, loop_top as i32 - jump_next_pc as i32);
    let exit_pc = bc.len();
    let exit_disp = exit_pc as i32 - (exit_disp_at + 4) as i32;
    bc[exit_disp_at..exit_disp_at + 4].copy_from_slice(&exit_disp.to_le_bytes());
    encode_op(&mut bc, Op::ReturnUndef);

    bc
}

fn mixed_scalar_storeback_contract_acc_other_i() -> OsrScalarStorebackContract {
    OsrScalarStorebackContract {
        payload_slots: vec![0, 1, 2],
        i64_payload_slots: Vec::new(),
        object_payload_slots: Vec::new(),
        string_payload_slots: Vec::new(),
        storeback_slots: Some(vec![0, 1]),
        storeback_suffix_literals: Vec::new(),
    }
}

#[test]
fn mixed_equality_of_f64_induction_slot_against_i32_constant_compares_values() {
    let bc = counted_loop_with_guarded_arm(|bc| {
        encode_op(bc, Op::PushI32);
        encode_i32(bc, 1);
        encode_op(bc, Op::Dup);
        encode_op(bc, Op::StoreLocal);
        encode_u16(bc, 1);
        encode_op(bc, Op::Pop);
    });
    let mut proto = osr_proto_with_locals(bc, 3);
    proto.locals[0].name = "acc".to_string();
    proto.locals[1].name = "other".to_string();
    proto.locals[2].name = "i".to_string();
    let contract = mixed_scalar_storeback_contract_acc_other_i();

    let func = compile_function_osr_mdoa_f64_mixed_scalar_storeback(
        &proto,
        &[],
        &contract,
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
    )
    .expect("numeric loop with an equality-guarded constant store should compile");

    let mut out = [0.0; 3];
    func.func
        .call_osr_scalar(&[1005.0, 0.0, 1000.0], out.as_mut_ptr());
    assert_eq!(
        out[0], 180005.0,
        "accumulator after the remaining iterations"
    );
    assert_eq!(
        out[1], 1.0,
        "`if (i === 4000) other = 1` must fire exactly as the interpreter does"
    );
}

#[test]
fn store_into_numeric_slot_refuses_unrepresentable_value_domains() {
    let string_store = counted_loop_with_guarded_arm(|bc| {
        encode_op(bc, Op::PushConst);
        encode_u16(bc, 0);
        encode_op(bc, Op::Dup);
        encode_op(bc, Op::StoreLocal);
        encode_u16(bc, 0);
        encode_op(bc, Op::Pop);
    });
    let undefined_store = counted_loop_with_guarded_arm(|bc| {
        encode_op(bc, Op::PushUndef);
        encode_op(bc, Op::Dup);
        encode_op(bc, Op::StoreLocal);
        encode_u16(bc, 0);
        encode_op(bc, Op::Pop);
    });
    for (label, bc) in [
        ("acc = \"q\"", string_store),
        ("acc = undefined", undefined_store),
    ] {
        let mut proto = osr_proto_with_locals(bc, 3);
        proto.locals[0].name = "acc".to_string();
        proto.locals[1].name = "other".to_string();
        proto.locals[2].name = "i".to_string();
        proto.constants = rusty_js_bytecode::ConstantsPool::new();
        let q = proto
            .constants
            .intern(rusty_js_bytecode::Constant::String("q".to_string()));
        assert_eq!(q, 0, "the string arm pushes constant index 0");
        let contract = mixed_scalar_storeback_contract_acc_other_i();
        let result = compile_function_osr_mdoa_f64_mixed_scalar_storeback(
            &proto,
            &[],
            &contract,
            &[],
            &[],
            &[],
            &[],
            &[],
            &[],
        );
        match result {
            Ok(_) => panic!("{label}: a lossy store into the numeric accumulator must not compile"),
            Err(err) => assert!(
                err.contains("store domain unrepresentable")
                    || err.contains("ILS-5")
                    || err.contains("unsupported"),
                "{label}: refusal must come from the store-domain mouth or an earlier admission gate, got: {err}"
            ),
        }
    }
}

#[test]
fn fractional_store_demotes_range_proved_accumulator_to_f64_and_stays_exact() {
    let bc = counted_loop_with_guarded_arm(|bc| {
        encode_op(bc, Op::LoadLocal);
        encode_u16(bc, 0);
        encode_op(bc, Op::PushConst);
        encode_u16(bc, 0);
        encode_op(bc, Op::Add);
        encode_op(bc, Op::Dup);
        encode_op(bc, Op::StoreLocal);
        encode_u16(bc, 0);
        encode_op(bc, Op::Pop);
    });
    let mut proto = osr_proto_with_locals(bc, 3);
    proto.locals[0].name = "acc".to_string();
    proto.locals[1].name = "other".to_string();
    proto.locals[2].name = "i".to_string();
    proto.constants = rusty_js_bytecode::ConstantsPool::new();
    let half = proto
        .constants
        .intern(rusty_js_bytecode::Constant::Number(0.5));
    assert_eq!(half, 0);
    let contract = mixed_scalar_storeback_contract_acc_other_i();
    let func = compile_function_osr_mdoa_f64_mixed_scalar_storeback(
        &proto,
        &[],
        &contract,
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
    )
    .expect("a second numeric store demotes the accumulator; the body still compiles");
    assert!(
        !func.mixed_domain_slots.i64_slots.contains(&0),
        "the accumulator must not be consumed as SafeI64 when a second store exists"
    );
    let mut out = [0.0; 3];
    func.func
        .call_osr_scalar(&[1005.0, 0.0, 1000.0], out.as_mut_ptr());
    assert_eq!(
        out[0], 180005.5,
        "`acc = acc + 0.5` at i === 4000 must not be truncated"
    );
}
