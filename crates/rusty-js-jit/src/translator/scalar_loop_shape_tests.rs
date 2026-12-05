use super::*;

#[test]
fn mul_mod_period_constants_match_coprime_fixture() {
    assert_eq!(mul_mod_period_constants(17, 97, 1), Some((97, 4656)));
    assert_eq!(mul_mod_period_constants(4, 10, 1), Some((5, 20)));
    assert_eq!(mul_mod_period_constants(17, 97, 0), None);
    assert_eq!(mul_mod_period_constants(17, 4097, 1), None);
}

#[test]
fn direct_call_leaf_const_i32_result_folds_mulmod_fixture() {
    assert_eq!(
        direct_call_leaf_const_i32_result(
            DirectCallLeaf::Arg0LoopSumMulMod {
                mul: 17,
                modulus: 97,
                step: 1,
            },
            800,
        ),
        Some(38351.0)
    );
    assert_eq!(
        direct_call_leaf_const_i32_result(
            DirectCallLeaf::Arg0LoopSumMulMod {
                mul: 17,
                modulus: 97,
                step: 2,
            },
            800,
        ),
        None
    );
    assert_eq!(
        direct_call_leaf_const_i32_result(DirectCallLeaf::Arg0AddConst(1.0), 800),
        None
    );
    assert_eq!(
        direct_call_leaf_const_i32_result(DirectCallLeaf::Arg0ArrayPushPop64, -1),
        Some(0.0)
    );
    assert_eq!(
        direct_call_leaf_const_i32_result(DirectCallLeaf::Arg0ArrayPushPop64, 64),
        Some(64.0)
    );
    assert_eq!(
        direct_call_leaf_const_i32_result(DirectCallLeaf::Arg0ArrayPushPop64, 65),
        Some(128.0)
    );
    assert_eq!(
        direct_call_leaf_const_i32_result(DirectCallLeaf::Arg0ArrayPushPop64, 20_000),
        Some(199_988_048.0)
    );
}

#[test]
fn scalar_return_arg0_sum_loop_shape_selects_bytecode_mouth() {
    let parsed = scalar_return_arg0_sum_loop_parsed_fixture();

    assert_eq!(
        scalar_return_arg0_sum_loop_shape(&parsed, Some(3), &[0, 3, 4]),
        Some(ScalarReturnArg0SumLoopShape {
            bound_slot: 0,
            accumulator_slot: 3,
            induction_slot: 4,
            tmp_pre_inc_slot: 5,
            tmp_post_inc_slot: 6,
        })
    );
    assert_eq!(
        scalar_return_arg0_sum_loop_shape(&parsed, Some(2), &[0, 3, 4]),
        None
    );
}

#[test]
fn scalar_storeback_arg0_sum_loop_shape_selects_dense_storeback_mouth() {
    let parsed = scalar_storeback_arg0_sum_loop_parsed_fixture();

    assert_eq!(
        scalar_storeback_arg0_sum_loop_shape(&parsed, &[0, 3, 4, 5, 6], &[3, 4, 5, 6]),
        Some(ScalarReturnArg0SumLoopShape {
            bound_slot: 0,
            accumulator_slot: 3,
            induction_slot: 4,
            tmp_pre_inc_slot: 5,
            tmp_post_inc_slot: 6,
        })
    );
    assert_eq!(
        scalar_storeback_arg0_sum_loop_shape(&parsed, &[0, 3, 4], &[3, 4, 5, 6]),
        None
    );
    assert_eq!(
        scalar_storeback_arg0_sum_loop_shape(&parsed, &[0, 3, 4, 5, 6], &[3, 5, 4, 6]),
        None
    );
}

#[test]
fn scalar_return_arg0_sum_loop_shape_rejects_near_misses() {
    let parsed = scalar_return_arg0_sum_loop_parsed_fixture();

    let mut missing_bound_payload = parsed.clone();
    assert_eq!(
        scalar_return_arg0_sum_loop_shape(&missing_bound_payload, Some(3), &[3, 4]),
        None
    );

    let mut wrong_accumulator = parsed.clone();
    wrong_accumulator[4] = (12, ParsedOp::LoadLocal(2));
    assert_eq!(
        scalar_return_arg0_sum_loop_shape(&wrong_accumulator, Some(3), &[0, 2, 3, 4]),
        None
    );

    let mut wrong_backedge = parsed.clone();
    wrong_backedge[20] = (46, ParsedOp::Jump(12));
    assert_eq!(
        scalar_return_arg0_sum_loop_shape(&wrong_backedge, Some(3), &[0, 3, 4]),
        None
    );

    let mut wrong_induction_tmp = parsed.clone();
    wrong_induction_tmp[16] = (36, ParsedOp::LoadLocal(5));
    assert_eq!(
        scalar_return_arg0_sum_loop_shape(&wrong_induction_tmp, Some(3), &[0, 3, 4]),
        None
    );

    missing_bound_payload.pop();
    assert_eq!(
        scalar_return_arg0_sum_loop_shape(&missing_bound_payload, Some(3), &[0, 3, 4]),
        None
    );
}

#[test]
fn scalar_return_arg0_mod_div_loop_shape_selects_bytecode_mouth() {
    let parsed = scalar_return_arg0_mod_div_loop_parsed_fixture();

    assert_eq!(
        scalar_return_arg0_mod_div_loop_shape(&parsed, Some(3), &[0, 3, 4]),
        Some(ScalarReturnArg0ModDivLoopShape {
            bound_slot: 0,
            accumulator_slot: 3,
            induction_slot: 4,
            modulus: 7,
            divisor: 3,
            tmp_pre_inc_slot: 5,
            tmp_post_inc_slot: 6,
        })
    );
    assert_eq!(
        scalar_return_arg0_mod_div_loop_shape(&parsed, Some(3), &[3, 4]),
        None
    );
}

#[test]
fn scalar_return_arg0_mod_div_loop_shape_rejects_near_misses() {
    let parsed = scalar_return_arg0_mod_div_loop_parsed_fixture();

    let mut wrong_bit_or = parsed.clone();
    wrong_bit_or[12] = (34, ParsedOp::PushI32(1));
    assert_eq!(
        scalar_return_arg0_mod_div_loop_shape(&wrong_bit_or, Some(3), &[0, 3, 4]),
        None
    );

    let mut wrong_backedge = parsed.clone();
    wrong_backedge[31] = (77, ParsedOp::Jump(12));
    assert_eq!(
        scalar_return_arg0_mod_div_loop_shape(&wrong_backedge, Some(3), &[0, 3, 4]),
        None
    );
}

#[test]
fn scalar_return_arg0_affine_loop_shape_selects_bytecode_mouth() {
    let parsed = scalar_return_arg0_affine_loop_parsed_fixture();

    assert_eq!(
        scalar_return_arg0_affine_loop_shape(&parsed, Some(3), &[0, 3, 4]),
        Some(ScalarReturnArg0AffineLoopShape {
            bound_slot: 0,
            accumulator_slot: 3,
            induction_slot: 4,
            mul: 2,
            add: -1,
            tmp_pre_inc_slot: 5,
            tmp_post_inc_slot: 6,
        })
    );
    assert_eq!(
        scalar_return_arg0_affine_loop_shape(&parsed, Some(3), &[3, 4]),
        None
    );
}

#[test]
fn scalar_return_arg0_affine_loop_shape_rejects_near_misses() {
    let parsed = scalar_return_arg0_affine_loop_parsed_fixture();

    let mut wrong_mul = parsed.clone();
    wrong_mul[6] = (18, ParsedOp::PushI32(0));
    assert_eq!(
        scalar_return_arg0_affine_loop_shape(&wrong_mul, Some(3), &[0, 3, 4]),
        None
    );

    let mut wrong_accumulator = parsed.clone();
    wrong_accumulator[12] = (32, ParsedOp::StoreLocal(2));
    assert_eq!(
        scalar_return_arg0_affine_loop_shape(&wrong_accumulator, Some(3), &[0, 2, 3, 4]),
        None
    );

    let mut wrong_backedge = parsed.clone();
    wrong_backedge[27] = (67, ParsedOp::Jump(12));
    assert_eq!(
        scalar_return_arg0_affine_loop_shape(&wrong_backedge, Some(3), &[0, 3, 4]),
        None
    );
}

#[test]
fn scalar_return_arg0_bitwise_loop_shape_selects_bytecode_mouth() {
    let parsed = scalar_return_arg0_bitwise_loop_parsed_fixture();

    assert_eq!(
        scalar_return_arg0_bitwise_loop_shape(&parsed, Some(3), &[0, 3, 4]),
        Some(ScalarReturnArg0BitwiseLoopShape {
            bound_slot: 0,
            accumulator_slot: 3,
            induction_slot: 4,
            tmp_pre_inc_slot: 5,
            tmp_post_inc_slot: 6,
        })
    );
    assert_eq!(
        scalar_return_arg0_bitwise_loop_shape(&parsed, Some(3), &[3, 4]),
        None
    );
}

#[test]
fn scalar_return_arg0_bitwise_loop_shape_rejects_near_misses() {
    let parsed = scalar_return_arg0_bitwise_loop_parsed_fixture();

    let mut wrong_shift = parsed.clone();
    wrong_shift[6] = (18, ParsedOp::PushI32(2));
    assert_eq!(
        scalar_return_arg0_bitwise_loop_shape(&wrong_shift, Some(3), &[0, 3, 4]),
        None
    );

    let mut wrong_backedge = parsed.clone();
    wrong_backedge[36] = (86, ParsedOp::Jump(12));
    assert_eq!(
        scalar_return_arg0_bitwise_loop_shape(&wrong_backedge, Some(3), &[0, 3, 4]),
        None
    );
}

fn scalar_return_arg0_sum_loop_parsed_fixture() -> Vec<(usize, ParsedOp)> {
    vec![
        (0, ParsedOp::LoadLocal(4)),
        (3, ParsedOp::LoadLocal(0)),
        (6, ParsedOp::Lt),
        (7, ParsedOp::JumpIfFalse(51)),
        (12, ParsedOp::LoadLocal(3)),
        (15, ParsedOp::LoadLocal(4)),
        (18, ParsedOp::Add),
        (19, ParsedOp::Dup),
        (20, ParsedOp::StoreLocal(3)),
        (23, ParsedOp::Pop),
        (24, ParsedOp::LoadLocal(4)),
        (27, ParsedOp::ToNumeric),
        (28, ParsedOp::Dup),
        (29, ParsedOp::StoreLocal(5)),
        (32, ParsedOp::Inc),
        (33, ParsedOp::StoreLocal(6)),
        (36, ParsedOp::LoadLocal(6)),
        (39, ParsedOp::StoreLocal(4)),
        (42, ParsedOp::LoadLocal(5)),
        (45, ParsedOp::Pop),
        (46, ParsedOp::Jump(0)),
        (51, ParsedOp::ReturnUndef),
    ]
}

fn scalar_storeback_arg0_sum_loop_parsed_fixture() -> Vec<(usize, ParsedOp)> {
    vec![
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
    ]
}

fn scalar_return_arg0_bitwise_loop_parsed_fixture() -> Vec<(usize, ParsedOp)> {
    vec![
        (0, ParsedOp::LoadLocal(4)),
        (3, ParsedOp::LoadLocal(0)),
        (6, ParsedOp::Lt),
        (7, ParsedOp::JumpIfFalse(91)),
        (12, ParsedOp::LoadLocal(3)),
        (15, ParsedOp::LoadLocal(4)),
        (18, ParsedOp::PushI32(1)),
        (23, ParsedOp::Shl),
        (24, ParsedOp::LoadLocal(4)),
        (27, ParsedOp::PushI32(1)),
        (32, ParsedOp::Shr),
        (33, ParsedOp::BitXor),
        (34, ParsedOp::LoadLocal(4)),
        (37, ParsedOp::PushI32(2)),
        (42, ParsedOp::UShr),
        (43, ParsedOp::LoadLocal(4)),
        (46, ParsedOp::BitNot),
        (47, ParsedOp::BitAnd),
        (48, ParsedOp::BitOr),
        (49, ParsedOp::Add),
        (50, ParsedOp::Dup),
        (51, ParsedOp::StoreLocal(3)),
        (54, ParsedOp::Pop),
        (55, ParsedOp::LoadLocal(4)),
        (58, ParsedOp::ResetLocalCellNop),
        (61, ParsedOp::StoreLocal(4)),
        (64, ParsedOp::LoadLocal(4)),
        (67, ParsedOp::ToNumeric),
        (68, ParsedOp::Dup),
        (69, ParsedOp::StoreLocal(5)),
        (72, ParsedOp::Inc),
        (73, ParsedOp::StoreLocal(6)),
        (76, ParsedOp::LoadLocal(6)),
        (79, ParsedOp::StoreLocal(4)),
        (82, ParsedOp::LoadLocal(5)),
        (85, ParsedOp::Pop),
        (86, ParsedOp::Jump(0)),
        (91, ParsedOp::ReturnUndef),
    ]
}

fn scalar_return_arg0_affine_loop_parsed_fixture() -> Vec<(usize, ParsedOp)> {
    vec![
        (0, ParsedOp::LoadLocal(4)),
        (3, ParsedOp::LoadLocal(0)),
        (6, ParsedOp::Lt),
        (7, ParsedOp::JumpIfFalse(72)),
        (12, ParsedOp::LoadLocal(3)),
        (15, ParsedOp::LoadLocal(4)),
        (18, ParsedOp::PushI32(2)),
        (23, ParsedOp::Mul),
        (24, ParsedOp::Add),
        (25, ParsedOp::PushI32(1)),
        (30, ParsedOp::Sub),
        (31, ParsedOp::Dup),
        (32, ParsedOp::StoreLocal(3)),
        (35, ParsedOp::Pop),
        (36, ParsedOp::LoadLocal(4)),
        (39, ParsedOp::ResetLocalCellNop),
        (42, ParsedOp::StoreLocal(4)),
        (45, ParsedOp::LoadLocal(4)),
        (48, ParsedOp::ToNumeric),
        (49, ParsedOp::Dup),
        (50, ParsedOp::StoreLocal(5)),
        (53, ParsedOp::Inc),
        (54, ParsedOp::StoreLocal(6)),
        (57, ParsedOp::LoadLocal(6)),
        (60, ParsedOp::StoreLocal(4)),
        (63, ParsedOp::LoadLocal(5)),
        (66, ParsedOp::Pop),
        (67, ParsedOp::Jump(0)),
        (72, ParsedOp::ReturnUndef),
    ]
}

fn scalar_return_arg0_mod_div_loop_parsed_fixture() -> Vec<(usize, ParsedOp)> {
    vec![
        (0, ParsedOp::LoadLocal(4)),
        (3, ParsedOp::LoadLocal(0)),
        (6, ParsedOp::Lt),
        (7, ParsedOp::JumpIfFalse(82)),
        (12, ParsedOp::LoadLocal(3)),
        (15, ParsedOp::LoadLocal(4)),
        (18, ParsedOp::PushI32(7)),
        (23, ParsedOp::Mod),
        (24, ParsedOp::Add),
        (25, ParsedOp::LoadLocal(4)),
        (28, ParsedOp::PushI32(3)),
        (33, ParsedOp::Div),
        (34, ParsedOp::PushI32(0)),
        (39, ParsedOp::BitOr),
        (40, ParsedOp::Add),
        (41, ParsedOp::Dup),
        (42, ParsedOp::StoreLocal(3)),
        (45, ParsedOp::Pop),
        (46, ParsedOp::LoadLocal(4)),
        (49, ParsedOp::ResetLocalCellNop),
        (52, ParsedOp::StoreLocal(4)),
        (55, ParsedOp::LoadLocal(4)),
        (58, ParsedOp::ToNumeric),
        (59, ParsedOp::Dup),
        (60, ParsedOp::StoreLocal(5)),
        (63, ParsedOp::Inc),
        (64, ParsedOp::StoreLocal(6)),
        (67, ParsedOp::LoadLocal(6)),
        (70, ParsedOp::StoreLocal(4)),
        (73, ParsedOp::LoadLocal(5)),
        (76, ParsedOp::Pop),
        (77, ParsedOp::Jump(0)),
        (82, ParsedOp::ReturnUndef),
    ]
}
