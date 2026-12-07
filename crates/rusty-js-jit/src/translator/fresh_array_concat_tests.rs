use super::*;

#[test]
fn siper_fuses_literal_concat_push_candidate() {
    let push_idx = crate::ic_table::lookup_by_key("push").expect("push IC entry");
    let mut parsed = vec![
        (0, ParsedOp::NewArrayEmpty),
        (1, ParsedOp::PushStringConst { ptr: 0, len: 1 }),
        (2, ParsedOp::PushI32(7)),
        (3, ParsedOp::Add),
        (4, ParsedOp::IcMethodCall(push_idx)),
    ];

    assert_eq!(
        following_array_push1_method_call(&parsed, 3),
        Some(push_idx)
    );
    assert_eq!(
        classify_concat_push_candidate(&parsed, 3, simulate_block_stack(&parsed[..3]).as_deref()),
        Some(ConcatPushCandidate::OwnedStringValue {
            push_ihi_entry_idx: push_idx
        })
    );

    rewrite_string_concat_adds(&mut parsed).expect("owned string add should rewrite");

    assert!(
        matches!(parsed[3].1, ParsedOp::ArrayPush1LiteralConcatValue { .. }),
        "literal concat feeding push should shed the per-iteration concat boundary"
    );
    assert!(
        matches!(parsed[4].1, ParsedOp::ResetLocalCellNop),
        "fused concat-push must consume the following push call"
    );
}

#[test]
fn siper_classifies_fresh_array_literal_concat_push_length_only() {
    let push_idx = crate::ic_table::lookup_by_key("push").expect("push IC entry");
    let length_idx = crate::ic_table::lookup_by_key("length").expect("length IC entry");
    let parsed = vec![
        (0, ParsedOp::NewArrayEmpty),
        (1, ParsedOp::StoreLocal(2)),
        (2, ParsedOp::LoadLocal(2)),
        (3, ParsedOp::Dup),
        (4, ParsedOp::IcMethodResolve(push_idx)),
        (5, ParsedOp::ResetLocalCellNop),
        (6, ParsedOp::PushI32(7)),
        (
            7,
            ParsedOp::ArrayPush1LiteralConcatValue {
                push_ihi_entry_idx: push_idx,
                ptr: 0,
                len: 1,
            },
        ),
        (8, ParsedOp::Pop),
        (9, ParsedOp::LoadLocal(2)),
        (10, ParsedOp::IcPropertyGet(length_idx)),
    ];

    let slots = fresh_array_length_only_push_locals(&parsed);
    assert!(
        slots.contains(&2),
        "fresh array should be classified when only push and length observe it"
    );
}

#[test]
fn siper_rewrites_fresh_array_literal_concat_push_length_only_to_nostore() {
    let push_idx = crate::ic_table::lookup_by_key("push").expect("push IC entry");
    let length_idx = crate::ic_table::lookup_by_key("length").expect("length IC entry");
    let mut parsed = vec![
        (0, ParsedOp::NewArrayEmpty),
        (1, ParsedOp::StoreLocal(2)),
        (2, ParsedOp::LoadLocal(2)),
        (3, ParsedOp::Dup),
        (4, ParsedOp::IcMethodResolve(push_idx)),
        (5, ParsedOp::ResetLocalCellNop),
        (6, ParsedOp::PushI32(7)),
        (
            7,
            ParsedOp::ArrayPush1LiteralConcatValue {
                push_ihi_entry_idx: push_idx,
                ptr: 0,
                len: 1,
            },
        ),
        (8, ParsedOp::Pop),
        (9, ParsedOp::LoadLocal(2)),
        (10, ParsedOp::IcPropertyGet(length_idx)),
    ];

    rewrite_fresh_array_length_only_literal_concat_push_nostore(&mut parsed);
    assert!(
        matches!(
            parsed[7].1,
            ParsedOp::ArrayPush1LiteralConcatValueNoStore { .. }
        ),
        "length-only fresh-array push should shed element materialization"
    );
}

#[test]
fn siper_rewrites_preheader_fresh_array_literal_concat_push_length_only_to_nostore() {
    let push_idx = crate::ic_table::lookup_by_key("push").expect("push IC entry");
    let length_idx = crate::ic_table::lookup_by_key("length").expect("length IC entry");
    let mut parsed = vec![
        (0, ParsedOp::LoadLocal(2)),
        (1, ParsedOp::Dup),
        (2, ParsedOp::IcMethodResolve(push_idx)),
        (3, ParsedOp::ResetLocalCellNop),
        (4, ParsedOp::PushI32(7)),
        (
            5,
            ParsedOp::ArrayPush1LiteralConcatValue {
                push_ihi_entry_idx: push_idx,
                ptr: 0,
                len: 1,
            },
        ),
        (6, ParsedOp::Pop),
        (7, ParsedOp::LoadLocal(2)),
        (8, ParsedOp::IcPropertyGet(length_idx)),
    ];

    set_preheader_fresh_array_slot_hint(&[2]);
    rewrite_fresh_array_length_only_literal_concat_push_nostore(&mut parsed);
    clear_preheader_fresh_array_slot_hint();
    assert!(
        matches!(
            parsed[5].1,
            ParsedOp::ArrayPush1LiteralConcatValueNoStore { .. }
        ),
        "preheader-fresh length-only array should consume the no-store arm"
    );
}

#[test]
fn siper_surfaces_preheader_nostore_writeback_candidate() {
    let push_idx = crate::ic_table::lookup_by_key("push").expect("push IC entry");
    let length_idx = crate::ic_table::lookup_by_key("length").expect("length IC entry");
    let mut parsed = vec![
        (0, ParsedOp::LoadLocal(2)),
        (1, ParsedOp::Dup),
        (2, ParsedOp::IcMethodResolve(push_idx)),
        (3, ParsedOp::ResetLocalCellNop),
        (4, ParsedOp::PushI32(7)),
        (
            5,
            ParsedOp::ArrayPush1LiteralConcatValue {
                push_ihi_entry_idx: push_idx,
                ptr: 0,
                len: 1,
            },
        ),
        (6, ParsedOp::Pop),
        (7, ParsedOp::LoadLocal(2)),
        (8, ParsedOp::IcPropertyGet(length_idx)),
    ];

    set_preheader_fresh_array_slot_hint(&[2]);
    rewrite_fresh_array_length_only_literal_concat_push_nostore(&mut parsed);
    let candidates = fresh_array_nostore_writeback_candidates(&parsed);
    clear_preheader_fresh_array_slot_hint();

    assert_eq!(
        candidates,
        vec![FreshArrayNoStoreWritebackCandidate {
            receiver_slot: 2,
            push_count: 1,
        }],
        "writeback classifier should surface the proven fresh-array no-store receiver"
    );
}

#[test]
fn siper_classifies_fresh_nostore_final_length_descriptor() {
    let push_idx = crate::ic_table::lookup_by_key("push").expect("push IC entry");
    let length_idx = crate::ic_table::lookup_by_key("length").expect("length IC entry");
    let mut parsed = vec![
        (0, ParsedOp::LoadLocal(9)),
        (3, ParsedOp::PushI32(8000)),
        (8, ParsedOp::LoadLocal(0)),
        (11, ParsedOp::Mul),
        (12, ParsedOp::Lt),
        (13, ParsedOp::JumpIfFalse(75)),
        (18, ParsedOp::LoadLocal(8)),
        (21, ParsedOp::Dup),
        (22, ParsedOp::IcMethodResolve(push_idx)),
        (25, ParsedOp::ResetLocalCellNop),
        (28, ParsedOp::LoadLocal(5)),
        (31, ParsedOp::LoadLocal(9)),
        (34, ParsedOp::GetIndexOnObject),
        (
            35,
            ParsedOp::ArrayPush1LiteralConcatValue {
                push_ihi_entry_idx: push_idx,
                ptr: 0,
                len: 1,
            },
        ),
        (36, ParsedOp::ResetLocalCellNop),
        (38, ParsedOp::Pop),
        (39, ParsedOp::LoadLocal(9)),
        (42, ParsedOp::ResetLocalCellNop),
        (45, ParsedOp::StoreLocal(9)),
        (48, ParsedOp::LoadLocal(9)),
        (51, ParsedOp::ToNumeric),
        (52, ParsedOp::Dup),
        (53, ParsedOp::StoreLocal(10)),
        (56, ParsedOp::Inc),
        (57, ParsedOp::StoreLocal(11)),
        (60, ParsedOp::LoadLocal(11)),
        (63, ParsedOp::StoreLocal(9)),
        (66, ParsedOp::LoadLocal(10)),
        (69, ParsedOp::Pop),
        (70, ParsedOp::Jump(0)),
        (75, ParsedOp::LoadLocal(8)),
        (78, ParsedOp::IcPropertyGet(length_idx)),
    ];

    set_preheader_fresh_array_slot_hint(&[8]);
    rewrite_fresh_array_length_only_literal_concat_push_nostore(&mut parsed);
    let descriptor = fresh_array_nostore_final_length_descriptor_at(&parsed, 5);
    clear_preheader_fresh_array_slot_hint();

    assert_eq!(
        descriptor,
        Some(FreshArrayNoStoreFinalLengthDescriptor {
            receiver_slot: 8,
            induction_slot: 9,
            bound_slot: 0,
            bound_scale: 8000,
        }),
        "final-length descriptor should classify the source-independent no-store append loop"
    );
}

#[test]
fn siper_rejects_fresh_nostore_final_length_descriptor_when_elements_are_read() {
    let push_idx = crate::ic_table::lookup_by_key("push").expect("push IC entry");
    let mut parsed = vec![
        (0, ParsedOp::LoadLocal(9)),
        (3, ParsedOp::PushI32(8000)),
        (8, ParsedOp::LoadLocal(0)),
        (11, ParsedOp::Mul),
        (12, ParsedOp::Lt),
        (13, ParsedOp::JumpIfFalse(78)),
        (18, ParsedOp::LoadLocal(8)),
        (21, ParsedOp::Dup),
        (22, ParsedOp::IcMethodResolve(push_idx)),
        (25, ParsedOp::ResetLocalCellNop),
        (28, ParsedOp::LoadLocal(5)),
        (31, ParsedOp::LoadLocal(9)),
        (34, ParsedOp::GetIndexOnObject),
        (
            35,
            ParsedOp::ArrayPush1LiteralConcatValue {
                push_ihi_entry_idx: push_idx,
                ptr: 0,
                len: 1,
            },
        ),
        (36, ParsedOp::ResetLocalCellNop),
        (38, ParsedOp::Pop),
        (39, ParsedOp::LoadLocal(8)),
        (42, ParsedOp::PushI32(0)),
        (47, ParsedOp::GetIndexOnObject),
        (48, ParsedOp::Pop),
        (49, ParsedOp::LoadLocal(9)),
        (52, ParsedOp::ResetLocalCellNop),
        (55, ParsedOp::StoreLocal(9)),
        (58, ParsedOp::LoadLocal(9)),
        (61, ParsedOp::ToNumeric),
        (62, ParsedOp::Dup),
        (63, ParsedOp::StoreLocal(10)),
        (66, ParsedOp::Inc),
        (67, ParsedOp::StoreLocal(11)),
        (70, ParsedOp::LoadLocal(11)),
        (73, ParsedOp::StoreLocal(9)),
        (76, ParsedOp::LoadLocal(10)),
        (79, ParsedOp::Pop),
        (80, ParsedOp::Jump(0)),
    ];

    set_preheader_fresh_array_slot_hint(&[8]);
    rewrite_fresh_array_length_only_literal_concat_push_nostore(&mut parsed);
    let descriptor = fresh_array_nostore_final_length_descriptor_at(&parsed, 5);
    clear_preheader_fresh_array_slot_hint();

    assert!(
        descriptor.is_none(),
        "reading a skipped element must block final-length materialization"
    );
}

#[test]
fn siper_compiles_preheader_nostore_virtual_length_carry_probe() {
    let mut constants = ConstantsPool::new();
    let push_idx = constants.intern(Constant::String("push".to_string()));
    let length_idx = constants.intern(Constant::String("length".to_string()));
    let prefix_idx = constants.intern(Constant::String("x".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, push_idx);
    encode_op(&mut bc, Op::PushConst);
    encode_u16(&mut bc, prefix_idx);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 7);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, length_idx);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::ReturnUndef);

    set_preheader_fresh_array_slot_hint(&[2]);
    let parsed = parse_bytecode(&bc, &constants, &[])
        .expect("preheader fresh-array push-length witness should parse");
    assert!(
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::ArrayPush1LiteralConcatValueNoStore { .. })),
        "encoded push witness should enter the fused no-store concat-push alphabet: {parsed:?}"
    );

    let candidates = fresh_array_nostore_writeback_candidates(&parsed);
    clear_preheader_fresh_array_slot_hint();
    assert_eq!(
        candidates,
        vec![FreshArrayNoStoreWritebackCandidate {
            receiver_slot: 2,
            push_count: 1,
        }],
        "encoded witness should surface the no-store virtual-length carry receiver"
    );

    let mut proto = osr_proto_with_locals(bc, 3);
    proto.constants = constants;
    crate::deopt::set_inline_ic_layout(crate::deopt::InlineIcLayout {
        slot_stride: 64,
        slot_payload_off: 8,
        object_shape_off: 0,
        object_shape_values_off: 0,
        vec_ptr_off: 0,
        value_size: 16,
        value_number_payload_off: 8,
        value_payload_off: 8,
        value_tag_number: 1,
        value_tag_boolean: 2,
        value_tag_string: 4,
        value_tag_object: 7,
        verified: true,
        object_array_dense_off: 16,
        object_dense_elements_off: 24,
        vec_len_off: 8,
        vec_cap_off: 16,
        array_verified: true,
        object_array_packed_all_safe_i64_off: 31,
        object_array_packed_off: 32,
        object_dense_doubles_off: 40,
        object_dense_i64_sidecar_valid_off: 33,
    });
    set_preheader_fresh_array_slot_hint(&[2]);
    let compiled = compile_function_osr(&proto);
    clear_preheader_fresh_array_slot_hint();
    crate::deopt::set_inline_ic_layout(crate::deopt::InlineIcLayout::default());
    compiled.expect(
        "probe-gated no-store virtual-length carry seed/increment/writeback should compile",
    );
}

#[test]
fn siper_rejects_nostore_writeback_candidate_when_array_escapes() {
    let push_idx = crate::ic_table::lookup_by_key("push").expect("push IC entry");
    let mut parsed = vec![
        (0, ParsedOp::LoadLocal(2)),
        (1, ParsedOp::Dup),
        (2, ParsedOp::IcMethodResolve(push_idx)),
        (3, ParsedOp::ResetLocalCellNop),
        (4, ParsedOp::PushI32(7)),
        (
            5,
            ParsedOp::ArrayPush1LiteralConcatValue {
                push_ihi_entry_idx: push_idx,
                ptr: 0,
                len: 1,
            },
        ),
        (6, ParsedOp::Pop),
        (7, ParsedOp::LoadLocal(2)),
        (
            8,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 4,
            },
        ),
    ];

    set_preheader_fresh_array_slot_hint(&[2]);
    rewrite_fresh_array_length_only_literal_concat_push_nostore(&mut parsed);
    let candidates = fresh_array_nostore_writeback_candidates(&parsed);
    clear_preheader_fresh_array_slot_hint();

    assert!(
        candidates.is_empty(),
        "escaping fresh array must not surface a final virtual-length writeback candidate"
    );
}

#[test]
fn siper_does_not_rewrite_preheader_fresh_array_without_hint() {
    let push_idx = crate::ic_table::lookup_by_key("push").expect("push IC entry");
    let length_idx = crate::ic_table::lookup_by_key("length").expect("length IC entry");
    let mut parsed = vec![
        (0, ParsedOp::LoadLocal(2)),
        (1, ParsedOp::Dup),
        (2, ParsedOp::IcMethodResolve(push_idx)),
        (3, ParsedOp::ResetLocalCellNop),
        (4, ParsedOp::PushI32(7)),
        (
            5,
            ParsedOp::ArrayPush1LiteralConcatValue {
                push_ihi_entry_idx: push_idx,
                ptr: 0,
                len: 1,
            },
        ),
        (6, ParsedOp::Pop),
        (7, ParsedOp::LoadLocal(2)),
        (8, ParsedOp::IcPropertyGet(length_idx)),
    ];

    clear_preheader_fresh_array_slot_hint();
    rewrite_fresh_array_length_only_literal_concat_push_nostore(&mut parsed);
    assert!(
        matches!(parsed[5].1, ParsedOp::ArrayPush1LiteralConcatValue { .. }),
        "OSR-body local loads must not be treated as fresh arrays without a preheader fact"
    );
}

#[test]
fn siper_rejects_fresh_array_length_only_when_elements_are_read() {
    let push_idx = crate::ic_table::lookup_by_key("push").expect("push IC entry");
    let length_idx = crate::ic_table::lookup_by_key("length").expect("length IC entry");
    let parsed = vec![
        (0, ParsedOp::NewArrayEmpty),
        (1, ParsedOp::StoreLocal(2)),
        (2, ParsedOp::LoadLocal(2)),
        (3, ParsedOp::Dup),
        (4, ParsedOp::IcMethodResolve(push_idx)),
        (5, ParsedOp::ResetLocalCellNop),
        (6, ParsedOp::PushI32(7)),
        (
            7,
            ParsedOp::ArrayPush1LiteralConcatValue {
                push_ihi_entry_idx: push_idx,
                ptr: 0,
                len: 1,
            },
        ),
        (8, ParsedOp::Pop),
        (9, ParsedOp::LoadLocal(2)),
        (10, ParsedOp::PushI32(0)),
        (11, ParsedOp::GetIndexOnObject),
        (12, ParsedOp::Pop),
        (13, ParsedOp::LoadLocal(2)),
        (14, ParsedOp::IcPropertyGet(length_idx)),
    ];

    assert!(
        !fresh_array_length_only_push_locals(&parsed).contains(&2),
        "reading an element makes storage elision illegal"
    );
}

#[test]
fn siper_rejects_fresh_array_length_only_when_array_escapes_call() {
    let push_idx = crate::ic_table::lookup_by_key("push").expect("push IC entry");
    let parsed = vec![
        (0, ParsedOp::NewArrayEmpty),
        (1, ParsedOp::StoreLocal(2)),
        (2, ParsedOp::LoadLocal(2)),
        (3, ParsedOp::Dup),
        (4, ParsedOp::IcMethodResolve(push_idx)),
        (5, ParsedOp::ResetLocalCellNop),
        (6, ParsedOp::PushI32(7)),
        (
            7,
            ParsedOp::ArrayPush1LiteralConcatValue {
                push_ihi_entry_idx: push_idx,
                ptr: 0,
                len: 1,
            },
        ),
        (8, ParsedOp::Pop),
        (9, ParsedOp::LoadLocal(2)),
        (
            10,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 4,
            },
        ),
    ];

    assert!(
        !fresh_array_length_only_push_locals(&parsed).contains(&2),
        "passing the array to a call makes storage elision illegal"
    );
}

#[test]
fn siper_rejects_fresh_array_length_only_after_overwrite() {
    let length_idx = crate::ic_table::lookup_by_key("length").expect("length IC entry");
    let parsed = vec![
        (0, ParsedOp::NewArrayEmpty),
        (1, ParsedOp::StoreLocal(2)),
        (2, ParsedOp::PushI32(0)),
        (3, ParsedOp::StoreLocal(2)),
        (4, ParsedOp::LoadLocal(2)),
        (5, ParsedOp::IcPropertyGet(length_idx)),
    ];

    assert!(
        !fresh_array_length_only_push_locals(&parsed).contains(&2),
        "overwriting the fresh-array local must kill the escape proof"
    );
}
