use super::*;

#[test]
fn numeric_add_remains_unmodified_by_string_concat_rewrite() {
    let mut parsed = vec![
        (0, ParsedOp::PushI32(1)),
        (1, ParsedOp::PushI32(2)),
        (2, ParsedOp::Add),
        (3, ParsedOp::Return),
    ];
    rewrite_string_concat_adds(&mut parsed).expect("numeric add should remain admissible");
    assert!(matches!(parsed[2].1, ParsedOp::Add));
}

#[test]
fn siper_admits_string_global_with_exact_concat_writeback_shape() {
    let mut constants = ConstantsPool::new();
    let string_idx = constants.intern(Constant::String("String".to_string()));
    let from_char_code_idx = constants.intern(Constant::String("fromCharCode".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadGlobal);
    encode_u16(&mut bc, string_idx);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, from_char_code_idx);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 65);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::ReturnUndef);

    let parsed =
        parse_bytecode(&bc, &constants, &[]).expect("exact String.fromCharCode concat shape");
    assert!(
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::CallStringFromCharCodeMethod)),
        "expected CallStringFromCharCodeMethod in {parsed:?}"
    );
    assert!(
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::StringConcatOwnedResult { left_slot: 0 })),
        "expected StringConcatOwnedResult in {parsed:?}"
    );

    let mut proto = osr_proto_with_locals(bc, 1);
    proto.constants = constants;
    compile_function_osr(&proto).expect("exact string concat/writeback shape should compile");
}

#[test]
fn siper_admits_string_ctor_in_owned_concat_writeback_shape() {
    let mut constants = ConstantsPool::new();
    let string_idx = constants.intern(Constant::String("String".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadGlobal);
    encode_u16(&mut bc, string_idx);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::ReturnUndef);

    let parsed =
        parse_bytecode(&bc, &constants, &[]).expect("exact String(value) concat/writeback shape");
    assert!(
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::CallStringCtor)),
        "expected CallStringCtor in {parsed:?}"
    );
    assert!(
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::StringConcatOwnedResult { left_slot: 0 })),
        "expected StringConcatOwnedResult in {parsed:?}"
    );
}

#[test]
fn siper_rewrites_string_comma_ternary_to_helper_op() {
    let comma = ",";
    let mut parsed = vec![
        (149, ParsedOp::LoadLocal(6)),
        (152, ParsedOp::LoadLocal(6)),
        (155, ParsedOp::JumpIfFalse(168)),
        (
            160,
            ParsedOp::PushStringConst {
                ptr: comma.as_ptr() as i64,
                len: 1,
            },
        ),
        (163, ParsedOp::Jump(171)),
        (168, ParsedOp::PushStringConst { ptr: 1, len: 0 }),
        (171, ParsedOp::NewArrayLiteral { len: 4 }),
    ];

    rewrite_string_comma_ternary(&mut parsed);

    assert!(matches!(parsed[0].1, ParsedOp::LoadLocal(6)));
    assert!(matches!(
        parsed[1].1,
        ParsedOp::StringCommaIfTruthy { slot: 6 }
    ));
    assert_eq!(parsed[2].0, 171);
}

#[test]
fn siper_normalizes_owned_pair_then_local_string_concat() {
    let suffix = "joined";
    let mut parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::StringCommaIfTruthy { slot: 0 }),
        (
            6,
            ParsedOp::PushStringConst {
                ptr: suffix.as_ptr() as i64,
                len: suffix.len() as i64,
            },
        ),
        (9, ParsedOp::Add),
        (10, ParsedOp::Add),
        (11, ParsedOp::StoreLocal(0)),
    ];

    rewrite_string_concat_adds(&mut parsed).expect("exact owned string concat chain");
    validate_string_concat_writebacks(&parsed).expect("writeback destination should match");

    assert!(matches!(parsed[3].1, ParsedOp::StringConcatOwnedPair));
    assert!(matches!(
        parsed[4].1,
        ParsedOp::StringConcatOwnedResult { left_slot: 0 }
    ));

    parsed[5].1 = ParsedOp::StoreLocal(1);
    let err = validate_string_concat_writebacks(&parsed)
        .expect_err("destination mismatch should stay rejected");
    assert!(
        err.contains("does not match left string local"),
        "unexpected error: {err}"
    );
}

#[test]
fn siper_treats_array_join_as_owned_string_concat_source() {
    let sep = ":";
    let join_idx = crate::ic_table::lookup_by_key("join").expect("join IC entry");
    let mut parsed = vec![
        (0, ParsedOp::LoadLocal(6)),
        (3, ParsedOp::StringCommaIfTruthy { slot: 6 }),
        (6, ParsedOp::NewArrayLiteral { len: 1 }),
        (9, ParsedOp::PushI32(7)),
        (12, ParsedOp::InitIndex { idx: 0 }),
        (15, ParsedOp::Dup),
        (16, ParsedOp::IcMethodResolve(join_idx)),
        (
            18,
            ParsedOp::PushStringConst {
                ptr: sep.as_ptr() as i64,
                len: sep.len() as i64,
            },
        ),
        (21, ParsedOp::IcMethodCall(join_idx)),
        (24, ParsedOp::Add),
        (25, ParsedOp::Add),
        (26, ParsedOp::StoreLocal(6)),
        (27, ParsedOp::PushI32(0)),
        (30, ParsedOp::StoreLocal(7)),
        (
            33,
            ParsedOp::CallDirectLeaf {
                callee_slot: 0,
                leaf: DirectCallLeaf::Arg0AddConst(1.0),
            },
        ),
    ];

    rewrite_string_concat_adds(&mut parsed).expect("array.join should be owned-string source");
    validate_string_concat_writebacks(&parsed).expect("writeback destination should match");

    assert!(matches!(parsed[9].1, ParsedOp::StringConcatOwnedPair));
    assert!(matches!(
        parsed[10].1,
        ParsedOp::StringConcatOwnedResult { left_slot: 6 }
    ));

    let slots = mixed_domain_slots(&parsed, &[]);
    assert_eq!(
        slots.string_slots,
        vec![6],
        "array.join concat writeback should classify the persisted detail local as string"
    );
    assert!(
        !slots.f64_slots.contains(&6),
        "string local must not stay in the f64 guard set"
    );
}

#[test]
fn acorn_entry_this_slice_append_rewrites_and_marks_word_string() {
    let slice_idx = 72;
    let mut parsed = vec![
        (133, ParsedOp::LoadLocal(1)),
        (136, ParsedOp::LoadLocal(0)),
        (139, ParsedOp::GetPropStringOnObject(70)),
        (142, ParsedOp::Dup),
        (
            143,
            ParsedOp::OwnedStringMethod {
                prop_idx: slice_idx,
            },
        ),
        (146, ParsedOp::LoadLocal(3)),
        (149, ParsedOp::LoadLocal(0)),
        (152, ParsedOp::GetPropOnObject(67)),
        (
            155,
            ParsedOp::HostNativeMethod2String {
                prop_idx: slice_idx,
            },
        ),
        (157, ParsedOp::Add),
        (158, ParsedOp::Dup),
        (159, ParsedOp::StoreLocal(1)),
    ];

    rewrite_string_concat_adds(&mut parsed).expect("owned string rhs should rewrite");

    assert!(
        matches!(
            parsed[9].1,
            ParsedOp::StringConcatOwnedResult { left_slot: 1 }
        ),
        "Acorn word += input.slice(...) should lower through owned string concat, got {parsed:?}"
    );
    let slots = mixed_domain_slots(&parsed, &[]);
    assert_eq!(
        slots.string_slots,
        vec![1],
        "Acorn word accumulator must be admitted as a string local"
    );
    assert!(
        !slots.f64_slots.contains(&1),
        "string accumulator must not stay in the f64 guard set"
    );
}

#[test]
fn string_concat_rewrite_uses_current_block_suffix_after_branch_prefix() {
    let slice_idx = 72;
    let mut parsed = vec![
        (111, ParsedOp::LoadLocal(5)),
        (114, ParsedOp::PushI32(92)),
        (119, ParsedOp::StrictEq),
        (120, ParsedOp::JumpIfFalse(256)),
        (125, ParsedOp::LoadLocal(0)),
        (128, ParsedOp::PushBooleanLiteral(true)),
        (
            129,
            ParsedOp::SetThisPropBoolAndPop {
                prop_idx: 66,
                value: true,
            },
        ),
        (133, ParsedOp::LoadLocal(1)),
        (136, ParsedOp::LoadLocal(0)),
        (139, ParsedOp::GetPropStringOnObject(70)),
        (142, ParsedOp::Dup),
        (
            143,
            ParsedOp::OwnedStringMethod {
                prop_idx: slice_idx,
            },
        ),
        (146, ParsedOp::LoadLocal(3)),
        (149, ParsedOp::LoadLocal(0)),
        (152, ParsedOp::GetPropOnObject(67)),
        (
            155,
            ParsedOp::HostNativeMethod2String {
                prop_idx: slice_idx,
            },
        ),
        (157, ParsedOp::Add),
        (158, ParsedOp::Dup),
        (159, ParsedOp::StoreLocal(1)),
    ];

    rewrite_string_concat_adds(&mut parsed)
        .expect("current-block suffix should classify concat after branch prefix");

    assert!(
        matches!(
            parsed[16].1,
            ParsedOp::StringConcatOwnedResult { left_slot: 1 }
        ),
        "Acorn-shaped block suffix should rewrite despite earlier branch prefix, got {parsed:?}"
    );
    let slots = mixed_domain_slots(&parsed, &[]);
    assert_eq!(slots.string_slots, vec![1]);
    assert!(!slots.f64_slots.contains(&1));
}

#[test]
fn siper_classifies_numeric_add_push_candidate_as_other() {
    let push_idx = crate::ic_table::lookup_by_key("push").expect("push IC entry");
    let parsed = vec![
        (0, ParsedOp::NewArrayEmpty),
        (1, ParsedOp::PushI32(1)),
        (2, ParsedOp::LoadLocal(18)),
        (3, ParsedOp::LoadLocal(25)),
        (4, ParsedOp::GetIndexOnObject),
        (5, ParsedOp::Add),
        (6, ParsedOp::IcMethodCall(push_idx)),
    ];

    assert_eq!(
        classify_concat_push_candidate(&parsed, 5, simulate_block_stack(&parsed[..5]).as_deref()),
        Some(ConcatPushCandidate::Other {
            push_ihi_entry_idx: push_idx
        }),
        "numeric copy-push shape from rung 67 must not be admitted as string concat push"
    );
}

#[test]
fn siper_marks_string_concat_owned_value_store_as_string_domain() {
    std::env::remove_var("CRUFT_LEJIT_STRING_BUILDER_ADDS");
    let mut parsed = vec![
        (0, ParsedOp::PushStringConst { ptr: 0, len: 1 }),
        (1, ParsedOp::LoadLocal(3)),
        (2, ParsedOp::Add),
        (3, ParsedOp::StoreLocal(7)),
    ];

    rewrite_string_concat_adds(&mut parsed).expect("owned string add should rewrite");

    assert!(matches!(
        parsed[2].1,
        ParsedOp::StringLiteralConcatValue { .. }
    ));
    let slots = mixed_domain_slots(&parsed, &[]);
    assert!(
        slots.string_slots.contains(&7),
        "a local stored from StringConcatOwnedValue must enter the generated string domain"
    );
}

#[test]
fn siper_marks_direct_string_const_store_as_string_domain() {
    let parsed = vec![
        (0, ParsedOp::PushStringConst { ptr: 0, len: 5 }),
        (1, ParsedOp::StoreLocal(4)),
    ];

    let slots = mixed_domain_slots(&parsed, &[]);
    assert!(
        slots.string_slots.contains(&4),
        "direct string literal stores should enter the generated string domain"
    );
    assert_eq!(
        string_const_stored_to_non_string_local(&parsed, &slots.string_slots),
        None,
        "ILS-5 should not reject a direct string store admitted into string-domain"
    );
}

#[test]
fn siper_keeps_string_const_store_guard_for_non_string_destination() {
    let parsed = vec![
        (0, ParsedOp::PushStringConst { ptr: 0, len: 5 }),
        (1, ParsedOp::StoreLocal(4)),
    ];

    assert_eq!(
        string_const_stored_to_non_string_local(&parsed, &[]),
        Some(StringConstLocalStoreFailure { idx: 0, slot: 4 }),
        "ILS-5 guard should still reject literal stores with no string-domain admission"
    );
}

#[test]
fn siper_preserves_string_domain_for_string_length_receiver() {
    let length_idx = crate::ic_table::lookup_by_key("length").expect("length IC entry");
    let parsed = vec![
        (0, ParsedOp::PushStringConst { ptr: 0, len: 1 }),
        (1, ParsedOp::StoreLocal(7)),
        (2, ParsedOp::LoadLocal(7)),
        (3, ParsedOp::IcPropertyGet(length_idx)),
    ];

    let slots = mixed_domain_slots(&parsed, &[]);
    assert!(
        slots.string_slots.contains(&7),
        "string literal local used as .length receiver must remain string-domain"
    );
    assert!(
        !slots.object_slots.contains(&7),
        "string .length receiver must not be promoted to object-domain"
    );
}

#[test]
fn css_mapped_concat_preserves_rhs_local_when_reused_before_write() {
    let mut parsed = vec![
        (242, ParsedOp::LoadLocal(1)),
        (245, ParsedOp::LoadLocal(7)),
        (248, ParsedOp::Add),
        (249, ParsedOp::Dup),
        (250, ParsedOp::Dup),
        (251, ParsedOp::StoreLocal(1)),
        (254, ParsedOp::ResetLocalCellNop),
        (267, ParsedOp::Pop),
        (268, ParsedOp::Pop),
        (277, ParsedOp::LoadLocal(8)),
        (280, ParsedOp::LoadLocal(7)),
        (283, ParsedOp::IcPropertyGet(0)),
    ];

    set_string_slot_hint(&[1]);
    rewrite_string_concat_adds(&mut parsed).expect("mapped RHS should preserve local handle");
    clear_string_slot_hint();

    assert!(
        matches!(
            parsed[2].1,
            ParsedOp::StringConcatLocalValuePreserveRight { left_slot: 1 }
        ),
        "expected preserve-right concat for reused mapped local: {:?}",
        parsed[2].1
    );
}

#[test]
fn concat_rhs_liveness_follows_jump_to_read() {
    let parsed = vec![
        (0, ParsedOp::Jump(10)),
        (5, ParsedOp::StoreLocal(7)),
        (10, ParsedOp::LoadLocal(7)),
        (13, ParsedOp::Return),
    ];
    assert!(local_read_before_next_write(&parsed, 0, 7));
}

#[test]
fn concat_rhs_liveness_preserves_at_conditional_and_stops_at_linear_write() {
    let conditional = vec![
        (0, ParsedOp::JumpIfTrue(10)),
        (5, ParsedOp::StoreLocal(7)),
        (10, ParsedOp::LoadLocal(7)),
    ];
    assert!(local_read_before_next_write(&conditional, 0, 7));
    let linear = vec![(0, ParsedOp::StoreLocal(7)), (3, ParsedOp::LoadLocal(7))];
    assert!(!local_read_before_next_write(&linear, 0, 7));
}

#[test]
fn concat_rewrite_preserves_rhs_across_control_flow() {
    let mut parsed = vec![
        (0, ParsedOp::LoadLocal(1)),
        (3, ParsedOp::LoadLocal(7)),
        (6, ParsedOp::Add),
        (7, ParsedOp::Jump(15)),
        (10, ParsedOp::StoreLocal(7)),
        (15, ParsedOp::LoadLocal(7)),
        (18, ParsedOp::Return),
    ];
    set_string_slot_hint(&[1]);
    rewrite_string_concat_adds(&mut parsed).expect("concat should rewrite");
    clear_string_slot_hint();
    assert!(matches!(
        parsed[2].1,
        ParsedOp::StringConcatLocalValuePreserveRight { left_slot: 1 }
    ));
}

#[test]
fn acorn_source_builder_concat_chain_rewrites_from_string_accumulator_hint() {
    let literal = "function f";
    let infix = "(x){return x+";
    let suffix = "}// comment ";
    let newline = "\n";
    let mut parsed = vec![
        (100, ParsedOp::LoadLocal(0)),
        (
            103,
            ParsedOp::PushStringConst {
                ptr: literal.as_ptr() as i64,
                len: literal.len() as i64,
            },
        ),
        (106, ParsedOp::Add),
        (107, ParsedOp::LoadLocal(1)),
        (110, ParsedOp::Add),
        (
            111,
            ParsedOp::PushStringConst {
                ptr: infix.as_ptr() as i64,
                len: infix.len() as i64,
            },
        ),
        (114, ParsedOp::Add),
        (115, ParsedOp::LoadLocal(1)),
        (118, ParsedOp::PushI32(97)),
        (123, ParsedOp::Mod),
        (124, ParsedOp::Add),
        (
            125,
            ParsedOp::PushStringConst {
                ptr: suffix.as_ptr() as i64,
                len: suffix.len() as i64,
            },
        ),
        (128, ParsedOp::Add),
        (129, ParsedOp::LoadLocal(1)),
        (132, ParsedOp::Add),
        (
            133,
            ParsedOp::PushStringConst {
                ptr: newline.as_ptr() as i64,
                len: newline.len() as i64,
            },
        ),
        (136, ParsedOp::Add),
        (137, ParsedOp::StoreLocal(0)),
    ];

    set_string_slot_hint(&[0]);
    rewrite_string_concat_adds(&mut parsed).expect("Acorn source builder concat should rewrite");
    clear_string_slot_hint();
    validate_string_concat_writebacks(&parsed)
        .expect("Acorn source builder must write back to the source accumulator");

    let concat_ops = parsed
        .iter()
        .filter(|(_, op)| {
            matches!(
                op,
                ParsedOp::StringConcatLocalValue { left_slot: 0 }
                    | ParsedOp::StringConcatLocalValuePreserveRight { left_slot: 0 }
                    | ParsedOp::StringConcatOwnedValue
                    | ParsedOp::StringConcatValueOwned
                    | ParsedOp::StringLiteralConcatValue { .. }
                    | ParsedOp::StringConcatOwnedPair
            )
        })
        .count();
    assert!(
        concat_ops >= 4,
        "expected Acorn source builder chain to enter string-builder alphabet, got {parsed:?}"
    );
}

#[test]
fn acorn_identifier_source_builder_indexed_word_enters_string_concat() {
    let sep = " id_";
    let mut parsed = vec![
        (14, ParsedOp::LoadLocal(0)),
        (17, ParsedOp::LoadLocal(1)),
        (20, ParsedOp::LoadLocal(6)),
        (30, ParsedOp::GetIndexOnObject),
        (
            31,
            ParsedOp::PushStringConst {
                ptr: sep.as_ptr() as i64,
                len: sep.len() as i64,
            },
        ),
        (34, ParsedOp::Add),
    ];

    rewrite_getindex_string_feeding_concat(&mut parsed);
    set_string_slot_hint(&[0]);
    rewrite_string_concat_adds(&mut parsed)
        .expect("indexed word plus literal should enter string-builder alphabet");
    clear_string_slot_hint();

    assert!(
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::GetIndexStringOnObject)),
        "indexed read should be admitted as string-domain: {parsed:?}"
    );
    assert!(
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::StringConcatOwnedPair)),
        "indexed string read and literal suffix should fuse as owned string pair: {parsed:?}"
    );
}

#[test]
fn getindex_string_resume_boundary_admits_wide_source_builder_row() {
    let id = " id_";
    let value = " value_";
    let space = " ";
    let mut parsed = vec![
        (14, ParsedOp::LoadLocal(0)),
        (17, ParsedOp::LoadLocal(1)),
        (20, ParsedOp::LoadLocal(6)),
        (30, ParsedOp::GetIndexOnObject),
        (
            31,
            ParsedOp::PushStringConst {
                ptr: id.as_ptr() as i64,
                len: id.len() as i64,
            },
        ),
        (34, ParsedOp::Add),
        (35, ParsedOp::LoadLocal(6)),
        (38, ParsedOp::Add),
        (
            39,
            ParsedOp::PushStringConst {
                ptr: value.as_ptr() as i64,
                len: value.len() as i64,
            },
        ),
        (42, ParsedOp::Add),
        (43, ParsedOp::LoadLocal(6)),
        (46, ParsedOp::PushI32(113)),
        (51, ParsedOp::Mod),
        (52, ParsedOp::Add),
        (
            53,
            ParsedOp::PushStringConst {
                ptr: space.as_ptr() as i64,
                len: space.len() as i64,
            },
        ),
        (56, ParsedOp::Add),
        (57, ParsedOp::Add),
        (58, ParsedOp::Dup),
        (59, ParsedOp::Dup),
        (60, ParsedOp::StoreLocal(0)),
    ];

    rewrite_getindex_string_feeding_concat(&mut parsed);
    set_string_slot_hint(&[0]);
    rewrite_string_concat_adds(&mut parsed)
        .expect("wide source-builder row should enter string concat alphabet");
    clear_string_slot_hint();

    assert!(
        getindex_string_on_object_resume_boundary_admitted(&parsed, false),
        "wide source-builder row should admit GetIndexStringOnObject helper boundary: {parsed:?}"
    );
}

#[test]
fn getindex_string_resume_boundary_rejects_isolated_indexed_read() {
    let sep = " id_";
    let mut parsed = vec![
        (17, ParsedOp::LoadLocal(1)),
        (20, ParsedOp::LoadLocal(6)),
        (30, ParsedOp::GetIndexOnObject),
        (
            31,
            ParsedOp::PushStringConst {
                ptr: sep.as_ptr() as i64,
                len: sep.len() as i64,
            },
        ),
        (34, ParsedOp::Add),
        (35, ParsedOp::StoreLocal(2)),
    ];

    rewrite_getindex_string_feeding_concat(&mut parsed);
    rewrite_string_concat_adds(&mut parsed)
        .expect("isolated indexed word concat can lower but must not admit helper boundary");

    assert!(
        !getindex_string_on_object_resume_boundary_admitted(&parsed, false),
        "isolated indexed string read must stay fail-closed without a carrier row"
    );
}

#[test]
fn acorn_source_builder_row_width_candidate_names_wide_concat_mouth() {
    let literal = "function f";
    let infix = "(x){return x+";
    let suffix = "}// comment ";
    let newline = "\n";
    let mut parsed = vec![
        (100, ParsedOp::LoadLocal(0)),
        (
            103,
            ParsedOp::PushStringConst {
                ptr: literal.as_ptr() as i64,
                len: literal.len() as i64,
            },
        ),
        (106, ParsedOp::Add),
        (107, ParsedOp::LoadLocal(1)),
        (110, ParsedOp::Add),
        (
            111,
            ParsedOp::PushStringConst {
                ptr: infix.as_ptr() as i64,
                len: infix.len() as i64,
            },
        ),
        (114, ParsedOp::Add),
        (115, ParsedOp::LoadLocal(1)),
        (118, ParsedOp::PushI32(97)),
        (123, ParsedOp::Mod),
        (124, ParsedOp::Add),
        (
            125,
            ParsedOp::PushStringConst {
                ptr: suffix.as_ptr() as i64,
                len: suffix.len() as i64,
            },
        ),
        (128, ParsedOp::Add),
        (129, ParsedOp::LoadLocal(1)),
        (132, ParsedOp::Add),
        (
            133,
            ParsedOp::PushStringConst {
                ptr: newline.as_ptr() as i64,
                len: newline.len() as i64,
            },
        ),
        (136, ParsedOp::Add),
        (137, ParsedOp::StoreLocal(0)),
    ];

    set_string_slot_hint(&[0]);
    rewrite_string_concat_adds(&mut parsed).expect("Acorn source builder concat should rewrite");
    clear_string_slot_hint();

    let candidates = string_builder_row_width_candidates(&parsed);
    assert_eq!(
        candidates,
        vec![StringBuilderRowWidthCandidate {
            accumulator_slot: 0,
            start_idx: 0,
            store_idx: 17,
            concat_ops: 7,
            literal_terms: 4,
            value_terms: 3,
            local_value_terms: 3,
            mod_terms: 1,
        }],
        "wide source-builder row should surface as one conservative fusion mouth: {parsed:?}"
    );
}

#[test]
fn string_builder_row_width_candidate_rejects_narrow_concat_writeback() {
    let suffix = "x";
    let mut parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (
            3,
            ParsedOp::PushStringConst {
                ptr: suffix.as_ptr() as i64,
                len: suffix.len() as i64,
            },
        ),
        (6, ParsedOp::Add),
        (7, ParsedOp::StoreLocal(0)),
    ];

    set_string_slot_hint(&[0]);
    rewrite_string_concat_adds(&mut parsed).expect("narrow concat should rewrite");
    clear_string_slot_hint();

    assert!(
        string_builder_row_width_candidates(&parsed).is_empty(),
        "single concat writeback should not be routed to the row-width fusion mouth"
    );
}

#[test]
fn acorn_source_builder_row_width_lowering_consumes_wide_concat_mouth() {
    std::env::set_var("CRUFT_LEJIT_STRING_BUILDER_ROW_WIDTH_LOWERING", "1");
    let literal = "function f";
    let infix = "(x){return x+";
    let suffix = "}// comment ";
    let newline = "\n";
    let mut parsed = vec![
        (14, ParsedOp::LoadLocal(0)),
        (17, ParsedOp::ResetLocalCellNop),
        (20, ParsedOp::LoadLocal(4)),
        (
            23,
            ParsedOp::StringLiteralConcatValue {
                ptr: literal.as_ptr() as i64,
                len: literal.len() as i64,
            },
        ),
        (
            24,
            ParsedOp::PushStringConst {
                ptr: infix.as_ptr() as i64,
                len: infix.len() as i64,
            },
        ),
        (27, ParsedOp::StringConcatOwnedPair),
        (28, ParsedOp::LoadLocal(4)),
        (31, ParsedOp::PushI32(97)),
        (36, ParsedOp::Mod),
        (37, ParsedOp::StringConcatOwnedValue),
        (
            38,
            ParsedOp::PushStringConst {
                ptr: suffix.as_ptr() as i64,
                len: suffix.len() as i64,
            },
        ),
        (41, ParsedOp::StringConcatOwnedPair),
        (42, ParsedOp::LoadLocal(4)),
        (45, ParsedOp::StringConcatOwnedValue),
        (
            46,
            ParsedOp::PushStringConst {
                ptr: newline.as_ptr() as i64,
                len: newline.len() as i64,
            },
        ),
        (49, ParsedOp::StringConcatOwnedPair),
        (50, ParsedOp::StringConcatOwnedResult { left_slot: 0 }),
        (51, ParsedOp::Dup),
        (52, ParsedOp::Dup),
        (53, ParsedOp::StoreLocal(0)),
    ];

    rewrite_string_builder_row_literal_local_mod_literal_local(&mut parsed);

    assert!(matches!(parsed[0].1, ParsedOp::LoadLocal(0)));
    assert!(matches!(parsed[1].1, ParsedOp::ResetLocalCellNop));
    assert!(matches!(
        parsed[2].1,
        ParsedOp::StringBuilderRowLiteralLocalModLiteralLocal {
            accumulator_slot: 0,
            value_slot: 4,
            modulus: 97,
            ..
        }
    ));
    assert!(
        parsed[3..17]
            .iter()
            .all(|(_, op)| matches!(op, ParsedOp::ResetLocalCellNop)),
        "constituent helper ops should be erased after row lowering: {parsed:?}"
    );
    assert!(matches!(parsed[17].1, ParsedOp::Dup));
    assert!(matches!(parsed[18].1, ParsedOp::Dup));
    assert!(matches!(parsed[19].1, ParsedOp::StoreLocal(0)));
}

#[test]
fn siper_rejects_string_concat_writeback_destination_mismatch() {
    let mut constants = ConstantsPool::new();
    let string_idx = constants.intern(Constant::String("String".to_string()));
    let from_char_code_idx = constants.intern(Constant::String("fromCharCode".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadGlobal);
    encode_u16(&mut bc, string_idx);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, from_char_code_idx);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 65);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::ReturnUndef);

    let err = parse_bytecode(&bc, &constants, &[])
        .expect_err("string concat must write back to the same local");
    assert!(
        err.contains("does not match left string local"),
        "unexpected error: {err}"
    );
}

#[test]
fn siper_admits_owned_string_result_value_concat_by_default() {
    let mut constants = ConstantsPool::new();
    let string_idx = constants.intern(Constant::String("String".to_string()));
    let from_char_code_idx = constants.intern(Constant::String("fromCharCode".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadGlobal);
    encode_u16(&mut bc, string_idx);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, from_char_code_idx);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 65);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::ReturnUndef);

    std::env::remove_var("CRUFT_LEJIT_STRING_BUILDER_ADDS");
    let parsed = parse_bytecode(&bc, &constants, &[])
        .expect("owned string result + plain value should lower by default");
    assert!(
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::StringConcatOwnedValue)),
        "owned string value concat should be present: {parsed:?}"
    );

    std::env::set_var("CRUFT_LEJIT_STRING_BUILDER_ADDS", "0");
    let err = parse_bytecode(&bc, &constants, &[])
        .expect_err("owned string result must not enter numeric Add");
    assert!(
        err.contains("owned string result requires exact local-string concat/writeback shape"),
        "unexpected error: {err}"
    );
    std::env::remove_var("CRUFT_LEJIT_STRING_BUILDER_ADDS");
}

#[test]
fn siper_admits_value_owned_string_result_concat_by_default() {
    let mut constants = ConstantsPool::new();
    let string_idx = constants.intern(Constant::String("String".to_string()));
    let from_char_code_idx = constants.intern(Constant::String("fromCharCode".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 7);
    encode_op(&mut bc, Op::LoadGlobal);
    encode_u16(&mut bc, string_idx);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, from_char_code_idx);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 65);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::ReturnUndef);

    let parsed = parse_bytecode(&bc, &constants, &[])
        .expect("plain value + owned string result should lower by default");
    assert!(
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::StringConcatValueOwned)),
        "expected mirrored owned string value concat, got {parsed:?}"
    );

    let mut proto = osr_proto_with_locals(bc, 0);
    proto.constants = constants;
    compile_function(&proto).expect("plain value + owned string result should compile");
}

#[test]
fn ordinary_entry_refuses_observable_string_return_without_transport() {
    let mut constants = ConstantsPool::new();
    let string_idx = constants.intern(Constant::String("cruft".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::PushConst);
    encode_u16(&mut bc, string_idx);
    encode_op(&mut bc, Op::Return);

    let mut proto = osr_proto_with_locals(bc, 0);
    proto.constants = constants;
    let err = compile_function(&proto)
        .expect_err("ordinary entry must not publish an owned string as an f64 result");
    assert!(err.contains("entry string result requires owned-value return transport"));
}

#[test]
fn ordinary_entry_publishes_owned_string_return_for_literal_append() {
    let mut constants = ConstantsPool::new();
    let prefix_idx = constants.intern(Constant::String("a".to_string()));
    let suffix_idx = constants.intern(Constant::String("b".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::PushConst);
    encode_u16(&mut bc, prefix_idx);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::PushConst);
    encode_u16(&mut bc, suffix_idx);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::Return);

    let mut proto = osr_proto_with_locals(bc, 1);
    proto.constants = constants;
    let compiled = compile_function(&proto)
        .expect("literal append must compile through owned-string return transport");
    assert!(compiled.entry_owned_string_result_return);
}

#[test]
fn ordinary_entry_accepts_hinted_string_parameter_as_owned_handle() {
    let mut constants = ConstantsPool::new();
    let suffix_idx = constants.intern(Constant::String("b".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::PushConst);
    encode_u16(&mut bc, suffix_idx);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::Return);

    let mut proto = osr_proto_with_locals(bc, 1);
    proto.params = 1;
    proto.constants = constants;
    set_string_slot_hint(&[0]);
    let compiled = compile_function(&proto)
        .expect("entry f64 ABI should bit-preserve the owned-string handle into its I64 local");
    clear_string_slot_hint();

    assert_eq!(compiled.mixed_domain_slots.string_slots, vec![0]);
    assert!(compiled.entry_owned_string_result_return);
}
