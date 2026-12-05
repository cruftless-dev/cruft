use super::*;

#[test]
fn entry_mdoa_consumes_masked_direct_leaf_loop_as_i64() {
    std::env::set_var("CRUFT_LEJIT_ENTRY_MDOA", "1");

    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 4);
    let loop_top = bc.len();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 4);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 5);
    encode_op(&mut bc, Op::Lt);
    encode_op(&mut bc, Op::JumpIfFalse);
    let jif_disp_at = bc.len();
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 4);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 31);
    encode_op(&mut bc, Op::BitAnd);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 4);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 4);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::Jump);
    let jump_next_pc = bc.len() + 4;
    encode_i32(&mut bc, loop_top as i32 - jump_next_pc as i32);
    let exit_pc = bc.len();
    let jif_disp = exit_pc as i32 - (jif_disp_at + 4) as i32;
    bc[jif_disp_at..jif_disp_at + 4].copy_from_slice(&jif_disp.to_le_bytes());
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::Return);

    let mut proto = osr_proto_with_locals(bc, 5);
    proto.display_name = "run".to_string();
    proto.upvalues.push(UpvalueDescriptor {
        source: rusty_js_bytecode::UpvalueSource::Local(0),
        name: "inc3".to_string(),
        is_fn_self_name: false,
    });

    let jit = compile_function_with_direct_call_leafs(
        &proto,
        &[DirectCallLeafSpec {
            callee_slot: 2,
            leaf: DirectCallLeaf::Arg0AddConst(3.0),
        }],
    )
    .expect("entry MDOA masked direct-leaf loop should compile");

    std::env::remove_var("CRUFT_LEJIT_ENTRY_MDOA");

    assert_eq!(
        jit.osr_entry_range_guards,
        vec![OsrEntryRangeGuard {
            accumulator_slot: 3,
            induction_slot: 4,
            bound_slot: 0,
            bound_const: Some(5),
            induction_step_const: 1,
            add_site_index: 15,
            positive_unit_delta: 0,
            positive_delta_max_const: Some(34),
            positive_delta_slot: None,
            positive_delta_pre_increment: false,
            requires_i32_no_wrap: false,
        }],
        "entry MDOA should derive bounded direct-leaf range facts after the prelude"
    );
    assert!(
        jit.mixed_domain_slots.i64_slots.contains(&3),
        "entry MDOA should consume the masked accumulator as SafeI64"
    );
    assert!(
        jit.mixed_domain_slots.i64_slots.contains(&4),
        "entry MDOA should consume the induction slot as SafeI64"
    );
    assert_eq!(jit.func.call0(), 25.0);
}

#[test]
fn siper_range_guard_derives_literal_bound_unit_direct_leaf_storeback() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(2)),
        (3, ParsedOp::PushI32(5_000_000)),
        (8, ParsedOp::Lt),
        (9, ParsedOp::JumpIfFalse(67)),
        (14, ParsedOp::LoadLocal(0)),
        (17, ParsedOp::LoadLocal(1)),
        (
            20,
            ParsedOp::CallDirectLeaf {
                callee_slot: 0,
                leaf: DirectCallLeaf::Arg0AddConst(1.0),
            },
        ),
        (22, ParsedOp::Dup),
        (23, ParsedOp::StoreLocal(1)),
        (26, ParsedOp::Pop),
        (27, ParsedOp::LoadLocal(2)),
        (30, ParsedOp::ToNumeric),
        (31, ParsedOp::Dup),
        (32, ParsedOp::StoreLocal(3)),
        (35, ParsedOp::Inc),
        (36, ParsedOp::StoreLocal(4)),
        (39, ParsedOp::LoadLocal(4)),
        (42, ParsedOp::StoreLocal(2)),
        (62, ParsedOp::Jump(0)),
        (67, ParsedOp::ReturnUndef),
    ];

    let guards = osr_entry_range_guards(&parsed);
    assert_eq!(
        guards,
        vec![OsrEntryRangeGuard {
            accumulator_slot: 1,
            induction_slot: 2,
            bound_slot: 0,
            bound_const: Some(5_000_000),
            induction_step_const: 1,
            add_site_index: 6,
            positive_unit_delta: 1,
            positive_delta_max_const: None,
            positive_delta_slot: None,
            positive_delta_pre_increment: false,
            requires_i32_no_wrap: false,
        }]
    );
}

#[test]
fn siper_range_guard_derives_literal_bound_plain_add_storeback() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(1)),
        (3, ParsedOp::PushI32(100_000)),
        (8, ParsedOp::Lt),
        (9, ParsedOp::JumpIfFalse(68)),
        (14, ParsedOp::LoadLocal(0)),
        (17, ParsedOp::PushI32(1)),
        (22, ParsedOp::Add),
        (23, ParsedOp::Dup),
        (24, ParsedOp::StoreLocal(0)),
        (27, ParsedOp::Pop),
        (28, ParsedOp::LoadLocal(1)),
        (31, ParsedOp::ToNumeric),
        (32, ParsedOp::Dup),
        (33, ParsedOp::StoreLocal(2)),
        (36, ParsedOp::Inc),
        (37, ParsedOp::StoreLocal(3)),
        (40, ParsedOp::LoadLocal(3)),
        (43, ParsedOp::StoreLocal(1)),
        (46, ParsedOp::ResetLocalCellNop),
        (59, ParsedOp::LoadLocal(2)),
        (62, ParsedOp::Pop),
        (63, ParsedOp::Jump(0)),
        (68, ParsedOp::ReturnUndef),
    ];

    assert_eq!(
        osr_entry_range_guards(&parsed),
        vec![OsrEntryRangeGuard {
            accumulator_slot: 0,
            induction_slot: 1,
            bound_slot: 0,
            bound_const: Some(100_000),
            induction_step_const: 1,
            add_site_index: 6,
            positive_unit_delta: 1,
            positive_delta_max_const: None,
            positive_delta_slot: None,
            positive_delta_pre_increment: false,
            requires_i32_no_wrap: false,
        }]
    );
}

#[test]
fn siper_range_guard_derives_positive_literal_plain_add_storeback() {
    let mut parsed = vec![
        (0, ParsedOp::LoadLocal(1)),
        (3, ParsedOp::PushI32(100_000)),
        (8, ParsedOp::Lt),
        (9, ParsedOp::JumpIfFalse(68)),
        (14, ParsedOp::LoadLocal(0)),
        (17, ParsedOp::PushI32(3)),
        (22, ParsedOp::Add),
        (23, ParsedOp::Dup),
        (24, ParsedOp::StoreLocal(0)),
        (27, ParsedOp::Pop),
        (28, ParsedOp::LoadLocal(1)),
        (31, ParsedOp::ToNumeric),
        (32, ParsedOp::Dup),
        (33, ParsedOp::StoreLocal(2)),
        (36, ParsedOp::Inc),
        (37, ParsedOp::StoreLocal(3)),
        (40, ParsedOp::LoadLocal(3)),
        (43, ParsedOp::StoreLocal(1)),
        (63, ParsedOp::Jump(0)),
        (68, ParsedOp::ReturnUndef),
    ];

    let expected = vec![OsrEntryRangeGuard {
        accumulator_slot: 0,
        induction_slot: 1,
        bound_slot: 0,
        bound_const: Some(100_000),
        induction_step_const: 1,
        add_site_index: 6,
        positive_unit_delta: 0,
        positive_delta_max_const: Some(3),
        positive_delta_slot: None,
        positive_delta_pre_increment: false,
        requires_i32_no_wrap: false,
    }];
    assert_eq!(osr_entry_range_guards(&parsed), expected);

    parsed[4].1 = ParsedOp::PushI32(3);
    parsed[5].1 = ParsedOp::LoadLocal(0);
    assert_eq!(osr_entry_range_guards(&parsed), expected);
}

#[test]
fn mdoa_f64_fallback_strips_osr_entry_range_guards() {
    let mut bc = Vec::new();
    let loop_top = bc.len();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 100_000);
    encode_op(&mut bc, Op::Lt);
    encode_op(&mut bc, Op::JumpIfFalse);
    let jif_disp_at = bc.len();
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 3);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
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
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::Jump);
    let jump_next_pc = bc.len() + 4;
    encode_i32(&mut bc, loop_top as i32 - jump_next_pc as i32);
    let exit_pc = bc.len();
    let jif_disp = exit_pc as i32 - (jif_disp_at + 4) as i32;
    bc[jif_disp_at..jif_disp_at + 4].copy_from_slice(&jif_disp.to_le_bytes());
    encode_op(&mut bc, Op::ReturnUndef);

    let proto = osr_proto_with_locals(bc, 4);
    let default_jit =
        compile_function_osr(&proto).expect("default MDOA numeric loop should compile");
    assert!(
        !default_jit.osr_entry_range_guards.is_empty(),
        "default MDOA keeps SafeI64 entry range guards"
    );

    let fallback_jit = compile_function_osr_mdoa_f64(&proto)
        .expect("MDOA f64 fallback should compile without range guards");
    assert!(
        fallback_jit.osr_entry_range_guards.is_empty(),
        "f64 fallback must not retain the SafeI64 entry range guard it is escaping"
    );
}

#[test]
fn mdoa_f64_fallback_strips_packed_read_accumulator_range_guards() {
    std::env::set_var("CRUFT_LEJIT_PACKED_READ_ACC_RANGE", "1");

    let mut bc = Vec::new();
    let loop_top = bc.len();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 11);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 500_000);
    encode_op(&mut bc, Op::Lt);
    encode_op(&mut bc, Op::JumpIfFalse);
    let jif_disp_at = bc.len();
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 11);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 255);
    encode_op(&mut bc, Op::BitAnd);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 12);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 6);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 12);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 6);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 12);
    encode_op(&mut bc, Op::GetIndex);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::SetIndex);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 7);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 6);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 12);
    encode_op(&mut bc, Op::GetIndex);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 7);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 11);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 11);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::Jump);
    let jump_next_pc = bc.len() + 4;
    encode_i32(&mut bc, loop_top as i32 - jump_next_pc as i32);
    let exit_pc = bc.len();
    let jif_disp = exit_pc as i32 - (jif_disp_at + 4) as i32;
    bc[jif_disp_at..jif_disp_at + 4].copy_from_slice(&jif_disp.to_le_bytes());
    encode_op(&mut bc, Op::ReturnUndef);

    let proto = osr_proto_with_locals(bc, 15);
    let default_jit =
        compile_function_inner(&proto, true, false, true).expect("array_rw default compile");
    let fallback_jit =
        compile_function_osr_mdoa_f64(&proto).expect("array_rw f64 fallback compile");

    std::env::remove_var("CRUFT_LEJIT_PACKED_READ_ACC_RANGE");

    assert_eq!(default_jit.packed_read_accumulator_range_guards.len(), 1);
    assert!(
        fallback_jit.packed_read_accumulator_range_guards.is_empty(),
        "f64 fallback must not retain the i64 packed-read accumulator range guard"
    );
}

#[test]
fn recurrence_body_descriptor_consumes_constant_delta_range_guards() {
    let guards = vec![
        OsrEntryRangeGuard {
            accumulator_slot: 0,
            induction_slot: 1,
            bound_slot: 0,
            bound_const: Some(100_000),
            induction_step_const: 1,
            add_site_index: 6,
            positive_unit_delta: 1,
            positive_delta_max_const: None,
            positive_delta_slot: None,
            positive_delta_pre_increment: false,
            requires_i32_no_wrap: false,
        },
        OsrEntryRangeGuard {
            accumulator_slot: 2,
            induction_slot: 3,
            bound_slot: 0,
            bound_const: Some(5),
            induction_step_const: 1,
            add_site_index: 9,
            positive_unit_delta: 0,
            positive_delta_max_const: Some(3),
            positive_delta_slot: None,
            positive_delta_pre_increment: false,
            requires_i32_no_wrap: false,
        },
    ];

    let parsed = vec![
        (0, ParsedOp::LoadLocal(1)),
        (3, ParsedOp::PushI32(100_000)),
        (8, ParsedOp::Lt),
        (9, ParsedOp::JumpIfFalse(55)),
        (14, ParsedOp::LoadLocal(0)),
        (17, ParsedOp::PushI32(1)),
        (22, ParsedOp::Add),
        (23, ParsedOp::Dup),
        (24, ParsedOp::StoreLocal(0)),
        (27, ParsedOp::Pop),
        (28, ParsedOp::LoadLocal(1)),
        (31, ParsedOp::PushI32(1)),
        (36, ParsedOp::Add),
        (37, ParsedOp::Dup),
        (38, ParsedOp::StoreLocal(1)),
        (41, ParsedOp::Pop),
        (42, ParsedOp::Jump(0)),
        (55, ParsedOp::ReturnUndef),
    ];
    assert_eq!(
        recurrence_body_descriptors(&parsed, &guards),
        vec![RecurrenceBodyDescriptor {
            accumulator_slot: 0,
            induction_slot: 1,
            bound_slot: 0,
            bound_const: Some(100_000),
            induction_step_const: 1,
            add_site_index: 6,
            positive_delta_max_const: 1,
            requires_i32_no_wrap: false,
            body_exact: true,
        }]
    );
    let unproven = recurrence_body_descriptors(&[], &guards);
    assert_eq!(
        unproven.len(),
        1,
        "the range fact is published without a body"
    );
    assert!(
        !unproven[0].body_exact,
        "no body, no proof: an unseen region never licenses the closed form"
    );
}

#[test]
fn recurrence_body_descriptor_rejects_conditional_string_store_after_delta() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(1)),
        (3, ParsedOp::PushI32(180_000)),
        (8, ParsedOp::Lt),
        (9, ParsedOp::JumpIfFalse(69)),
        (14, ParsedOp::LoadLocal(0)),
        (17, ParsedOp::PushI32(1)),
        (22, ParsedOp::Add),
        (23, ParsedOp::Dup),
        (24, ParsedOp::StoreLocal(0)),
        (27, ParsedOp::Pop),
        (28, ParsedOp::LoadLocal(1)),
        (31, ParsedOp::PushI32(4000)),
        (36, ParsedOp::StrictEq),
        (37, ParsedOp::JumpIfFalse(50)),
        (42, ParsedOp::PushStringConst { ptr: 0, len: 1 }),
        (45, ParsedOp::Dup),
        (46, ParsedOp::StoreLocal(0)),
        (49, ParsedOp::Pop),
        (50, ParsedOp::LoadLocal(1)),
        (53, ParsedOp::PushI32(1)),
        (58, ParsedOp::Add),
        (59, ParsedOp::Dup),
        (60, ParsedOp::StoreLocal(1)),
        (63, ParsedOp::Pop),
        (64, ParsedOp::Jump(0)),
        (69, ParsedOp::ReturnUndef),
    ];
    let guards = vec![OsrEntryRangeGuard {
        accumulator_slot: 0,
        induction_slot: 1,
        bound_slot: 0,
        bound_const: Some(180_000),
        induction_step_const: 1,
        add_site_index: 6,
        positive_unit_delta: 1,
        positive_delta_max_const: None,
        positive_delta_slot: None,
        positive_delta_pre_increment: false,
        requires_i32_no_wrap: false,
    }];
    let descriptors = recurrence_body_descriptors(&parsed, &guards);
    assert_eq!(
        descriptors.len(),
        1,
        "the range fact itself is still published"
    );
    assert!(
        !descriptors[0].body_exact,
        "but the body is not exact, so no closed form"
    );
}

#[test]
fn recurrence_body_descriptor_rejects_conditional_numeric_reassignment() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(1)),
        (3, ParsedOp::PushI32(180_000)),
        (8, ParsedOp::Lt),
        (9, ParsedOp::JumpIfFalse(69)),
        (14, ParsedOp::LoadLocal(0)),
        (17, ParsedOp::PushI32(1)),
        (22, ParsedOp::Add),
        (23, ParsedOp::Dup),
        (24, ParsedOp::StoreLocal(0)),
        (27, ParsedOp::Pop),
        (28, ParsedOp::LoadLocal(1)),
        (31, ParsedOp::PushI32(4000)),
        (36, ParsedOp::StrictEq),
        (37, ParsedOp::JumpIfFalse(50)),
        (42, ParsedOp::PushI32(7)),
        (45, ParsedOp::Dup),
        (46, ParsedOp::StoreLocal(0)),
        (49, ParsedOp::Pop),
        (50, ParsedOp::LoadLocal(1)),
        (53, ParsedOp::PushI32(1)),
        (58, ParsedOp::Add),
        (59, ParsedOp::Dup),
        (60, ParsedOp::StoreLocal(1)),
        (63, ParsedOp::Pop),
        (64, ParsedOp::Jump(0)),
        (69, ParsedOp::ReturnUndef),
    ];
    let guards = vec![OsrEntryRangeGuard {
        accumulator_slot: 0,
        induction_slot: 1,
        bound_slot: 0,
        bound_const: Some(180_000),
        induction_step_const: 1,
        add_site_index: 6,
        positive_unit_delta: 1,
        positive_delta_max_const: None,
        positive_delta_slot: None,
        positive_delta_pre_increment: false,
        requires_i32_no_wrap: false,
    }];
    let descriptors = recurrence_body_descriptors(&parsed, &guards);
    assert_eq!(
        descriptors.len(),
        1,
        "the range fact itself is still published"
    );
    assert!(
        !descriptors[0].body_exact,
        "but the body is not exact, so no closed form"
    );
}

#[test]
fn recurrence_body_descriptor_rejects_conditional_delta_site() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(1)),
        (3, ParsedOp::PushI32(300_000)),
        (8, ParsedOp::Lt),
        (9, ParsedOp::JumpIfFalse(53)),
        (14, ParsedOp::LoadLocal(1)),
        (17, ParsedOp::PushI32(1)),
        (22, ParsedOp::BitAnd),
        (23, ParsedOp::PushI32(0)),
        (28, ParsedOp::StrictEq),
        (29, ParsedOp::JumpIfFalse(14)),
        (34, ParsedOp::LoadLocal(0)),
        (37, ParsedOp::PushI32(1)),
        (42, ParsedOp::Add),
        (43, ParsedOp::Dup),
        (44, ParsedOp::StoreLocal(0)),
        (47, ParsedOp::Pop),
        (48, ParsedOp::LoadLocal(1)),
        (51, ParsedOp::PushI32(1)),
        (56, ParsedOp::Add),
        (57, ParsedOp::Dup),
        (58, ParsedOp::StoreLocal(1)),
        (61, ParsedOp::Pop),
        (62, ParsedOp::Jump(0)),
    ];
    let guards = vec![OsrEntryRangeGuard {
        accumulator_slot: 0,
        induction_slot: 1,
        bound_slot: 0,
        bound_const: Some(300_000),
        induction_step_const: 1,
        add_site_index: 12,
        positive_unit_delta: 1,
        positive_delta_max_const: None,
        positive_delta_slot: None,
        positive_delta_pre_increment: false,
        requires_i32_no_wrap: false,
    }];

    assert!(
        recurrence_body_descriptors(&parsed, &guards).is_empty(),
        "conditional accumulator deltas cannot be closed-formed as per-trip recurrence"
    );
}

#[test]
fn siper_range_guard_derives_transient_base_plus_induction_add() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(10)),
        (3, ParsedOp::PushI32(100)),
        (8, ParsedOp::Lt),
        (9, ParsedOp::JumpIfFalse(45)),
        (14, ParsedOp::LoadLocal(4)),
        (17, ParsedOp::LoadLocal(10)),
        (20, ParsedOp::Add),
        (21, ParsedOp::Pop),
        (22, ParsedOp::LoadLocal(10)),
        (25, ParsedOp::ToNumeric),
        (26, ParsedOp::Dup),
        (27, ParsedOp::StoreLocal(11)),
        (30, ParsedOp::Inc),
        (31, ParsedOp::StoreLocal(12)),
        (34, ParsedOp::LoadLocal(12)),
        (37, ParsedOp::StoreLocal(10)),
        (40, ParsedOp::Jump(0)),
        (45, ParsedOp::ReturnUndef),
    ];

    assert_eq!(
        osr_entry_range_guards(&parsed),
        vec![OsrEntryRangeGuard {
            accumulator_slot: 4,
            induction_slot: 10,
            bound_slot: 0,
            bound_const: Some(100),
            induction_step_const: 1,
            add_site_index: 6,
            positive_unit_delta: 0,
            positive_delta_max_const: None,
            positive_delta_slot: Some(10),
            positive_delta_pre_increment: false,
            requires_i32_no_wrap: false,
        }]
    );
}

#[test]
fn recurrence_body_descriptor_rejects_dynamic_delta_guards() {
    let guards = vec![OsrEntryRangeGuard {
        accumulator_slot: 0,
        induction_slot: 1,
        bound_slot: 0,
        bound_const: Some(100_000),
        induction_step_const: 1,
        add_site_index: 6,
        positive_unit_delta: 0,
        positive_delta_max_const: None,
        positive_delta_slot: Some(2),
        positive_delta_pre_increment: false,
        requires_i32_no_wrap: false,
    }];

    assert!(recurrence_body_descriptors(&[], &guards).is_empty());
}

#[test]
fn recurrence_body_descriptor_derives_non_unit_induction_step() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(1)),
        (3, ParsedOp::PushI32(100_001)),
        (8, ParsedOp::Lt),
        (9, ParsedOp::JumpIfFalse(68)),
        (14, ParsedOp::LoadLocal(0)),
        (17, ParsedOp::PushI32(1)),
        (22, ParsedOp::Add),
        (23, ParsedOp::Dup),
        (24, ParsedOp::StoreLocal(0)),
        (27, ParsedOp::Pop),
        (28, ParsedOp::LoadLocal(1)),
        (31, ParsedOp::PushI32(2)),
        (36, ParsedOp::Add),
        (37, ParsedOp::Dup),
        (38, ParsedOp::StoreLocal(1)),
        (41, ParsedOp::Pop),
        (63, ParsedOp::Jump(0)),
        (68, ParsedOp::ReturnUndef),
    ];

    let guards = osr_entry_range_guards(&parsed);
    assert_eq!(
        guards,
        vec![OsrEntryRangeGuard {
            accumulator_slot: 0,
            induction_slot: 1,
            bound_slot: 0,
            bound_const: Some(100_001),
            induction_step_const: 2,
            add_site_index: 6,
            positive_unit_delta: 1,
            positive_delta_max_const: None,
            positive_delta_slot: None,
            positive_delta_pre_increment: false,
            requires_i32_no_wrap: false,
        }]
    );
    assert_eq!(
        recurrence_body_descriptors(&parsed, &guards),
        vec![RecurrenceBodyDescriptor {
            accumulator_slot: 0,
            induction_slot: 1,
            bound_slot: 0,
            bound_const: Some(100_001),
            induction_step_const: 2,
            add_site_index: 6,
            positive_delta_max_const: 1,
            requires_i32_no_wrap: false,
            body_exact: true,
        }]
    );
}

#[test]
fn recurrence_body_descriptor_derives_local_bound_slot() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(1)),
        (3, ParsedOp::LoadLocal(2)),
        (6, ParsedOp::Lt),
        (7, ParsedOp::JumpIfFalse(66)),
        (12, ParsedOp::LoadLocal(0)),
        (15, ParsedOp::PushI32(1)),
        (20, ParsedOp::Add),
        (21, ParsedOp::Dup),
        (22, ParsedOp::StoreLocal(0)),
        (25, ParsedOp::Pop),
        (26, ParsedOp::LoadLocal(1)),
        (29, ParsedOp::PushI32(1)),
        (34, ParsedOp::Add),
        (35, ParsedOp::Dup),
        (36, ParsedOp::StoreLocal(1)),
        (39, ParsedOp::Pop),
        (61, ParsedOp::Jump(0)),
        (66, ParsedOp::ReturnUndef),
    ];

    let guards = osr_entry_range_guards(&parsed);
    assert_eq!(
        guards,
        vec![OsrEntryRangeGuard {
            accumulator_slot: 0,
            induction_slot: 1,
            bound_slot: 2,
            bound_const: None,
            induction_step_const: 1,
            add_site_index: 6,
            positive_unit_delta: 1,
            positive_delta_max_const: None,
            positive_delta_slot: None,
            positive_delta_pre_increment: false,
            requires_i32_no_wrap: false,
        }]
    );
    assert_eq!(
        recurrence_body_descriptors(&parsed, &guards),
        vec![RecurrenceBodyDescriptor {
            accumulator_slot: 0,
            induction_slot: 1,
            bound_slot: 2,
            bound_const: None,
            induction_step_const: 1,
            add_site_index: 6,
            positive_delta_max_const: 1,
            requires_i32_no_wrap: false,
            body_exact: true,
        }]
    );
}

#[test]
fn recurrence_body_descriptor_consumes_const_direct_leaf_with_i32_guard() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(2)),
        (3, ParsedOp::PushI32(25_000)),
        (8, ParsedOp::Lt),
        (9, ParsedOp::JumpIfFalse(75)),
        (14, ParsedOp::LoadLocal(1)),
        (17, ParsedOp::LoadLocal(0)),
        (20, ParsedOp::PushI32(800)),
        (
            25,
            ParsedOp::CallDirectLeafConstI32 {
                callee_slot: 0,
                leaf: DirectCallLeaf::Arg0LoopSumMulMod {
                    mul: 17,
                    modulus: 97,
                    step: 1,
                },
                arg0: 800,
            },
        ),
        (27, ParsedOp::Add),
        (28, ParsedOp::PushI32(0)),
        (33, ParsedOp::BitOr),
        (34, ParsedOp::Dup),
        (35, ParsedOp::StoreLocal(1)),
        (38, ParsedOp::Pop),
        (39, ParsedOp::LoadLocal(2)),
        (42, ParsedOp::ToNumeric),
        (43, ParsedOp::Dup),
        (44, ParsedOp::StoreLocal(3)),
        (47, ParsedOp::Inc),
        (48, ParsedOp::StoreLocal(4)),
        (51, ParsedOp::LoadLocal(4)),
        (54, ParsedOp::StoreLocal(2)),
        (57, ParsedOp::Jump(0)),
        (75, ParsedOp::ReturnUndef),
    ];

    let guards = osr_entry_range_guards(&parsed);
    assert_eq!(
        guards,
        vec![OsrEntryRangeGuard {
            accumulator_slot: 1,
            induction_slot: 2,
            bound_slot: 0,
            bound_const: Some(25_000),
            induction_step_const: 1,
            add_site_index: 8,
            positive_unit_delta: 0,
            positive_delta_max_const: Some(38_351),
            positive_delta_slot: None,
            positive_delta_pre_increment: false,
            requires_i32_no_wrap: true,
        }]
    );
    assert!(recurrence_body_descriptors(&[], &guards).is_empty());
}

#[test]
fn siper_range_guard_consumes_unit_direct_leaf_as_i64_accumulator() {
    let mut bc = Vec::new();
    let loop_top = bc.len();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 5);
    encode_op(&mut bc, Op::Lt);
    encode_op(&mut bc, Op::JumpIfFalse);
    let jif_disp_at = bc.len();
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::ToNumeric);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::Inc);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 4);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 4);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::Jump);
    let jump_next_pc = bc.len() + 4;
    encode_i32(&mut bc, loop_top as i32 - jump_next_pc as i32);
    let exit_pc = bc.len();
    let jif_disp = exit_pc as i32 - (jif_disp_at + 4) as i32;
    bc[jif_disp_at..jif_disp_at + 4].copy_from_slice(&jif_disp.to_le_bytes());
    encode_op(&mut bc, Op::ReturnUndef);

    let proto = osr_proto_with_locals(bc.clone(), 5);
    std::env::remove_var("CRUFT_LEJIT_RECURRENCE_BODY_DESCRIPTOR");
    let jit = compile_function_osr_with_facts(
        &proto,
        &[DirectCallLeafSpec {
            callee_slot: 0,
            leaf: DirectCallLeaf::Arg0AddConst(1.0),
        }],
        &[],
    )
    .expect("literal-bound unit direct-leaf loop should compile");

    assert_eq!(
        jit.osr_entry_range_guards,
        vec![OsrEntryRangeGuard {
            accumulator_slot: 1,
            induction_slot: 2,
            bound_slot: 0,
            bound_const: Some(5),
            induction_step_const: 1,
            add_site_index: 6,
            positive_unit_delta: 1,
            positive_delta_max_const: None,
            positive_delta_slot: None,
            positive_delta_pre_increment: false,
            requires_i32_no_wrap: false,
        }]
    );
    assert_eq!(
        jit.recurrence_body_descriptors,
        vec![RecurrenceBodyDescriptor {
            accumulator_slot: 1,
            induction_slot: 2,
            bound_slot: 0,
            bound_const: Some(5),
            induction_step_const: 1,
            add_site_index: 6,
            positive_delta_max_const: 1,
            requires_i32_no_wrap: false,
            body_exact: true,
        }]
    );
    assert!(
        jit.mixed_domain_slots.i64_slots.contains(&1),
        "range-proved accumulator slot should be consumed as SafeI64"
    );

    let mut locals = [f64::from_bits(17), 0.0, 0.0, 0.0, 0.0];
    let _ = jit.func.call_osr(locals.as_mut_ptr());
    assert_eq!(locals[1], 5.0);
    assert_eq!(locals[2], 5.0);

    std::env::set_var("CRUFT_LEJIT_RECURRENCE_BODY_DESCRIPTOR", "0");
    let opt_out_proto = osr_proto_with_locals(bc, 5);
    let opt_out_jit = compile_function_osr_with_facts(
        &opt_out_proto,
        &[DirectCallLeafSpec {
            callee_slot: 0,
            leaf: DirectCallLeaf::Arg0AddConst(1.0),
        }],
        &[],
    )
    .expect("descriptor opt-out should not block compilation");
    std::env::remove_var("CRUFT_LEJIT_RECURRENCE_BODY_DESCRIPTOR");
    assert!(
        opt_out_jit.recurrence_body_descriptors.is_empty(),
        "descriptor metadata should remain opt-out via CRUFT_LEJIT_RECURRENCE_BODY_DESCRIPTOR=0"
    );
}

#[test]
fn siper_range_guard_derives_masked_direct_leaf_bounded_delta() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(4)),
        (3, ParsedOp::PushI32(4_000_000)),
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
        (32, ParsedOp::Dup),
        (33, ParsedOp::StoreLocal(3)),
        (37, ParsedOp::LoadLocal(4)),
        (40, ParsedOp::PushI32(1)),
        (45, ParsedOp::Add),
        (46, ParsedOp::Dup),
        (47, ParsedOp::StoreLocal(4)),
        (51, ParsedOp::Jump(0)),
        (56, ParsedOp::ReturnUndef),
    ];

    assert_eq!(
        osr_entry_range_guards(&parsed),
        vec![OsrEntryRangeGuard {
            accumulator_slot: 3,
            induction_slot: 4,
            bound_slot: 0,
            bound_const: Some(4_000_000),
            induction_step_const: 1,
            add_site_index: 10,
            positive_unit_delta: 0,
            positive_delta_max_const: Some(34),
            positive_delta_slot: None,
            positive_delta_pre_increment: false,
            requires_i32_no_wrap: false,
        }],
        "masked direct-leaf accumulator deltas should use conservative max-delta guards"
    );
}

#[test]
fn siper_range_guard_derives_pure_ti64_masked_accumulator_delta() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(3)),
        (3, ParsedOp::PushI32(12_000_000)),
        (8, ParsedOp::Lt),
        (9, ParsedOp::JumpIfFalse(51)),
        (14, ParsedOp::LoadLocal(2)),
        (17, ParsedOp::LoadLocal(3)),
        (20, ParsedOp::PushI32(255)),
        (25, ParsedOp::BitAnd),
        (26, ParsedOp::AddI64),
        (27, ParsedOp::Dup),
        (28, ParsedOp::StoreLocal(2)),
        (31, ParsedOp::Pop),
        (32, ParsedOp::LoadLocal(3)),
        (35, ParsedOp::PushI32(1)),
        (40, ParsedOp::AddI64),
        (41, ParsedOp::Dup),
        (42, ParsedOp::StoreLocal(3)),
        (45, ParsedOp::Pop),
        (46, ParsedOp::Jump(0)),
        (51, ParsedOp::ReturnUndef),
    ];

    assert_eq!(
        osr_entry_range_guards(&parsed),
        vec![OsrEntryRangeGuard {
            accumulator_slot: 2,
            induction_slot: 3,
            bound_slot: 0,
            bound_const: Some(12_000_000),
            induction_step_const: 1,
            add_site_index: 8,
            positive_unit_delta: 0,
            positive_delta_max_const: Some(255),
            positive_delta_slot: None,
            positive_delta_pre_increment: false,
            requires_i32_no_wrap: false,
        }]
    );
}

#[test]
fn siper_ti64_range_guard_elides_masked_accumulator_guard() {
    let mut bc = Vec::new();
    let loop_top = bc.len();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 32);
    encode_op(&mut bc, Op::Lt);
    encode_op(&mut bc, Op::JumpIfFalse);
    let jif_disp_at = bc.len();
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::GetIndex);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 255);
    encode_op(&mut bc, Op::BitAnd);
    encode_op(&mut bc, Op::AddI64);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::AddI64);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::Jump);
    let jump_next_pc = bc.len() + 4;
    encode_i32(&mut bc, loop_top as i32 - jump_next_pc as i32);
    let exit_pc = bc.len();
    let jif_disp = exit_pc as i32 - (jif_disp_at + 4) as i32;
    bc[jif_disp_at..jif_disp_at + 4].copy_from_slice(&jif_disp.to_le_bytes());
    encode_op(&mut bc, Op::ReturnUndef);

    let proto = osr_proto_with_locals(bc, 4);
    let err = compile_function_inner(&proto, true, true, false)
        .expect_err("pure ti64 masked accumulator route remains gated by verifier legality");
    assert!(
        err.contains("Verifier errors"),
        "unexpected compile error: {err}"
    );
}

#[test]
fn siper_range_guard_consumes_masked_direct_leaf_bounded_delta_as_i64() {
    let mut bc = Vec::new();
    let loop_top = bc.len();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 4);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 5);
    encode_op(&mut bc, Op::Lt);
    encode_op(&mut bc, Op::JumpIfFalse);
    let jif_disp_at = bc.len();
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 4);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 31);
    encode_op(&mut bc, Op::BitAnd);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 4);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 4);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::Jump);
    let jump_next_pc = bc.len() + 4;
    encode_i32(&mut bc, loop_top as i32 - jump_next_pc as i32);
    let exit_pc = bc.len();
    let jif_disp = exit_pc as i32 - (jif_disp_at + 4) as i32;
    bc[jif_disp_at..jif_disp_at + 4].copy_from_slice(&jif_disp.to_le_bytes());
    encode_op(&mut bc, Op::ReturnUndef);

    let proto = osr_proto_with_locals(bc, 5);
    let jit = compile_function_osr_with_facts(
        &proto,
        &[DirectCallLeafSpec {
            callee_slot: 2,
            leaf: DirectCallLeaf::Arg0AddConst(3.0),
        }],
        &[],
    )
    .expect("masked bounded direct-leaf loop should compile");

    assert!(
        jit.mixed_domain_slots.i64_slots.contains(&3),
        "range-proved accumulator slot should be consumed as SafeI64"
    );
    assert!(
        jit.mixed_domain_slots.i64_slots.contains(&4),
        "induction slot should remain SafeI64"
    );

    let mut locals = [0.0_f64, 0.0, f64::from_bits(17), 0.0, 0.0];
    let _ = jit.func.call_osr(locals.as_mut_ptr());
    assert_eq!(locals[3], 25.0);
    assert_eq!(locals[4], 5.0);
}

#[test]
fn scalar_i64_direct_leaf_consumes_range_guard_without_hot_deopt() {
    let mut bc = Vec::new();
    let loop_top = bc.len();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 4);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 5);
    encode_op(&mut bc, Op::Lt);
    encode_op(&mut bc, Op::JumpIfFalse);
    let jif_disp_at = bc.len();
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 4);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 31);
    encode_op(&mut bc, Op::BitAnd);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 4);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 4);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::Jump);
    let jump_next_pc = bc.len() + 4;
    encode_i32(&mut bc, loop_top as i32 - jump_next_pc as i32);
    let exit_pc = bc.len();
    let jif_disp = exit_pc as i32 - (jif_disp_at + 4) as i32;
    bc[jif_disp_at..jif_disp_at + 4].copy_from_slice(&jif_disp.to_le_bytes());
    encode_op(&mut bc, Op::ReturnUndef);

    let proto = osr_proto_with_locals(bc, 5);
    let contract = OsrScalarReturnContract {
        payload_slots: vec![3, 4],
        return_slot: 3,
        i64_payload_slots: vec![3, 4],
    };
    let jit = compile_function_osr_direct_leaf_scalar_return(
        &proto,
        &[DirectCallLeafSpec {
            callee_slot: 2,
            leaf: DirectCallLeaf::Arg0AddConst(3.0),
        }],
        &contract,
    )
    .expect("scalar-i64 masked bounded direct-leaf loop should compile");

    assert_eq!(
        jit.osr_entry_range_guards,
        vec![OsrEntryRangeGuard {
            accumulator_slot: 3,
            induction_slot: 4,
            bound_slot: 0,
            bound_const: Some(5),
            induction_step_const: 1,
            add_site_index: 10,
            positive_unit_delta: 0,
            positive_delta_max_const: Some(34),
            positive_delta_slot: None,
            positive_delta_pre_increment: false,
            requires_i32_no_wrap: false,
        }]
    );
    assert!(
        jit.deopt_sites.is_empty(),
        "range-proved scalar-i64 direct leaf should not emit a hot safe-int deopt site"
    );
    assert_eq!(jit.func.call_osr_scalar_i64_return(&[0, 0]), Some(25.0));
}
