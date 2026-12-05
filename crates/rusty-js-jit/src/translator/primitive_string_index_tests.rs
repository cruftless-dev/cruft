use super::*;

#[test]
fn primitive_string_index_cross_block_candidate_classifies_scanner_shape() {
    let parsed = vec![
        (123, ParsedOp::PushI32(122)),
        (128, ParsedOp::Le),
        (129, ParsedOp::InitLocal(9)),
        (132, ParsedOp::LoadLocal(9)),
        (135, ParsedOp::JumpIfFalse(176)),
        (140, ParsedOp::LoadLocal(5)),
        (143, ParsedOp::LoadLocal(0)),
        (146, ParsedOp::LoadLocal(7)),
    ];

    assert_eq!(
        primitive_string_index_cross_block_candidate(&parsed),
        Some(PrimitiveStringIndexCrossBlockCandidate {
            predicate_pc: 135,
            accumulator_slot: 5,
            receiver_slot: 0,
            index_slot: 7,
        })
    );
}

#[test]
fn primitive_string_index_cross_block_candidate_rejects_non_branch_shape() {
    let parsed = vec![
        (135, ParsedOp::LoadLocal(9)),
        (140, ParsedOp::LoadLocal(5)),
        (143, ParsedOp::LoadLocal(0)),
        (146, ParsedOp::LoadLocal(7)),
    ];

    assert_eq!(primitive_string_index_cross_block_candidate(&parsed), None);
}

#[test]
fn primitive_string_index_admission_gap_requires_receiver_string_domain() {
    let parsed = vec![
        (123, ParsedOp::PushI32(122)),
        (128, ParsedOp::Le),
        (129, ParsedOp::InitLocal(9)),
        (132, ParsedOp::LoadLocal(9)),
        (135, ParsedOp::JumpIfFalse(176)),
        (140, ParsedOp::LoadLocal(5)),
        (143, ParsedOp::LoadLocal(0)),
        (146, ParsedOp::LoadLocal(7)),
    ];

    assert_eq!(
        primitive_string_index_admission_gap(&parsed),
        Some(
            PrimitiveStringIndexAdmissionGap::MissingReceiverPrimitiveStringDomain {
                receiver_slot: 0,
                index_slot: 7,
            }
        )
    );
}

#[test]
fn primitive_string_index_object_guard_domain_gap_names_direct_local_scanner_receiver() {
    let parsed = vec![
        (123, ParsedOp::PushI32(122)),
        (128, ParsedOp::Le),
        (129, ParsedOp::InitLocal(9)),
        (132, ParsedOp::LoadLocal(9)),
        (135, ParsedOp::JumpIfFalse(176)),
        (140, ParsedOp::LoadLocal(5)),
        (143, ParsedOp::LoadLocal(0)),
        (146, ParsedOp::LoadLocal(7)),
        (149, ParsedOp::GetIndexOnObject),
    ];

    assert_eq!(
        primitive_string_index_object_guard_domain_gaps(&parsed),
        vec![(
            8,
            PrimitiveStringIndexCrossBlockCandidate {
                predicate_pc: 135,
                accumulator_slot: 5,
                receiver_slot: 0,
                index_slot: 7,
            }
        )]
    );
}

#[test]
fn primitive_string_index_rewrite_moves_direct_local_scanner_receiver_to_string_guard() {
    let cross_block_rewrite = "CRUFT_LEJIT_PRIMITIVE_STRING_INDEX_CROSS_BLOCK_REWRITE";
    let prior_cross_block_rewrite = std::env::var_os(cross_block_rewrite);
    std::env::set_var(cross_block_rewrite, "1");
    let mut parsed = vec![
        (123, ParsedOp::PushI32(122)),
        (128, ParsedOp::Le),
        (129, ParsedOp::InitLocal(9)),
        (132, ParsedOp::LoadLocal(9)),
        (135, ParsedOp::JumpIfFalse(176)),
        (140, ParsedOp::LoadLocal(5)),
        (143, ParsedOp::LoadLocal(0)),
        (146, ParsedOp::LoadLocal(7)),
        (149, ParsedOp::GetIndexOnObject),
    ];

    clear_string_slot_hint();
    let mut array_parsed = parsed.clone();
    rewrite_primitive_string_index_object_guards(&mut array_parsed);
    assert!(
        matches!(array_parsed[8].1, ParsedOp::GetIndexOnObject),
        "no string-slot hint ⇒ scanner receiver stays an array GetIndexOnObject"
    );

    set_string_slot_hint(&[0]);
    rewrite_primitive_string_index_object_guards(&mut parsed);
    clear_string_slot_hint();

    match parsed[8].1 {
        ParsedOp::PrimitiveStringIndexRead {
            predicate_pc: 135,
            accumulator_slot: 5,
            receiver_slot: 0,
            index_slot: 7,
        } => {}
        ref other => panic!("unexpected op after rewrite: {other:?}"),
    }
    assert_eq!(primitive_string_index_receiver_slots(&parsed), vec![0]);
    assert!(primitive_string_index_object_guard_domain_gaps(&parsed).is_empty());
    match prior_cross_block_rewrite {
        Some(value) => std::env::set_var(cross_block_rewrite, value),
        None => std::env::remove_var(cross_block_rewrite),
    }
}

#[test]
fn this_string_property_length_minus_const_rewrites_receiver_to_string_lane() {
    let input_idx = 66;
    let length_ic_idx = 0u8;
    assert_eq!(
        crate::ic_table::IC_TABLE
            .get(length_ic_idx as usize)
            .map(|entry| entry.key),
        Some("length"),
        "test expects IC slot 0 to be the length property"
    );
    let mut parsed = vec![
        (0, ParsedOp::PushThis),
        (1, ParsedOp::GetPropOnObject(input_idx)),
        (4, ParsedOp::PushThis),
        (5, ParsedOp::GetPropStringOnObject(input_idx)),
        (8, ParsedOp::IcPropertyGet(length_ic_idx)),
        (11, ParsedOp::PushI32(1)),
        (16, ParsedOp::Sub),
    ];

    assert!(
        rewrite_this_string_property_length_minus_const_index_receiver(
            &mut parsed,
            Some(Origin::ThisObjectProperty {
                prop_idx: input_idx
            })
        ),
        "same-property this string receiver should be admitted"
    );

    assert!(matches!(
        parsed.as_slice(),
        [
            (_, ParsedOp::PushThis),
            (_, ParsedOp::GetPropStringOnObject(prop_a)),
            (_, ParsedOp::PushThis),
            (_, ParsedOp::GetPropStringOnObject(prop_b)),
            (_, ParsedOp::IcPropertyGet(ic)),
            (_, ParsedOp::PushI32(1)),
            (_, ParsedOp::Sub)
        ] if *prop_a == input_idx && *prop_b == input_idx && *ic == length_ic_idx
    ));
}

#[test]
fn primitive_string_append_without_pair_keeps_input_allocation() {
    let mut parsed = vec![
        (0, ParsedOp::PushI32(1)),
        (1, ParsedOp::PushI32(2)),
        (2, ParsedOp::Add),
        (3, ParsedOp::Return),
    ];
    let original = parsed.as_ptr();
    rewrite_string_append_primitive_code_unit(&mut parsed);
    assert_eq!(parsed.as_ptr(), original);
    assert!(matches!(parsed[2].1, ParsedOp::Add));
}

#[test]
fn existing_primitive_append_still_reaches_ascii_run_rewrite() {
    let mut parsed = vec![
        (
            30,
            ParsedOp::ScannerAsciiWordPredicate {
                tested_slot: 9,
                materialized_slot: 10,
            },
        ),
        (132, ParsedOp::LoadLocal(10)),
        (135, ParsedOp::JumpIfFalse(176)),
        (140, ParsedOp::LoadLocal(5)),
        (143, ParsedOp::LoadLocal(0)),
        (146, ParsedOp::LoadLocal(8)),
        (
            149,
            ParsedOp::StringAppendPrimitiveCodeUnit {
                left_slot: 5,
                receiver_slot: 0,
                index_slot: 8,
            },
        ),
        (151, ParsedOp::Dup),
        (152, ParsedOp::Dup),
        (153, ParsedOp::StoreLocal(5)),
        (156, ParsedOp::ResetLocalCellNop),
        (169, ParsedOp::Pop),
        (170, ParsedOp::Pop),
        (171, ParsedOp::Jump(525)),
        (525, ParsedOp::LoadLocal(8)),
        (528, ParsedOp::Inc),
        (529, ParsedOp::StoreLocal(8)),
    ];
    rewrite_string_append_primitive_code_unit(&mut parsed);
    assert!(matches!(
        parsed[6].1,
        ParsedOp::StringAppendPrimitiveAsciiIdentRun { .. }
    ));
}

#[test]
fn primitive_string_append_ascii_run_accepts_word_predicate() {
    let mut parsed = vec![
        (
            30,
            ParsedOp::ScannerAsciiWordPredicate {
                tested_slot: 9,
                materialized_slot: 10,
            },
        ),
        (132, ParsedOp::LoadLocal(10)),
        (135, ParsedOp::JumpIfFalse(176)),
        (140, ParsedOp::LoadLocal(5)),
        (143, ParsedOp::LoadLocal(0)),
        (146, ParsedOp::LoadLocal(8)),
        (
            149,
            ParsedOp::PrimitiveStringIndexRead {
                predicate_pc: 149,
                accumulator_slot: 0,
                receiver_slot: 0,
                index_slot: 8,
            },
        ),
        (150, ParsedOp::StringConcatOwnedResult { left_slot: 5 }),
        (151, ParsedOp::Dup),
        (152, ParsedOp::Dup),
        (153, ParsedOp::StoreLocal(5)),
        (156, ParsedOp::ResetLocalCellNop),
        (169, ParsedOp::Pop),
        (170, ParsedOp::Pop),
        (171, ParsedOp::Jump(525)),
        (525, ParsedOp::LoadLocal(8)),
        (528, ParsedOp::Inc),
        (529, ParsedOp::StoreLocal(8)),
    ];

    rewrite_string_append_primitive_code_unit(&mut parsed);

    assert!(matches!(
        parsed[6].1,
        ParsedOp::StringAppendPrimitiveAsciiIdentRun {
            left_slot: 5,
            receiver_slot: 0,
            index_slot: 8
        }
    ));
}

#[test]
fn primitive_string_index_receiver_enters_string_domain() {
    let parsed = vec![
        (123, ParsedOp::PushI32(122)),
        (128, ParsedOp::Le),
        (129, ParsedOp::InitLocal(9)),
        (132, ParsedOp::LoadLocal(9)),
        (135, ParsedOp::JumpIfFalse(176)),
        (140, ParsedOp::LoadLocal(5)),
        (143, ParsedOp::LoadLocal(0)),
        (146, ParsedOp::LoadLocal(7)),
        (
            149,
            ParsedOp::PrimitiveStringIndexRead {
                predicate_pc: 135,
                accumulator_slot: 5,
                receiver_slot: 0,
                index_slot: 7,
            },
        ),
        (150, ParsedOp::StoreLocal(5)),
    ];

    let slots = mixed_domain_slots(&parsed, &[]);

    assert!(
            slots.string_slots.contains(&0),
            "primitive string index receiver must carry the admitted string payload into generated code: {slots:?}"
        );
    assert!(
        slots.string_slots.contains(&5),
        "primitive string index result remains an owned-string writeback"
    );
    assert!(
        !slots.f64_slots.contains(&0),
        "receiver payload must not fall back to numeric f64 marshalling"
    );
}

#[test]
fn primitive_string_index_admission_gap_keeps_utf16_materialization_closed() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(0)),
        (11, ParsedOp::Dup),
        (
            12,
            ParsedOp::IcMethodResolve(crate::ic_table::lookup_by_key("charCodeAt").unwrap()),
        ),
        (13, ParsedOp::PushI32(0)),
        (
            16,
            ParsedOp::IcMethodCall(crate::ic_table::lookup_by_key("charCodeAt").unwrap()),
        ),
        (123, ParsedOp::PushI32(122)),
        (128, ParsedOp::Le),
        (129, ParsedOp::InitLocal(9)),
        (132, ParsedOp::LoadLocal(9)),
        (135, ParsedOp::JumpIfFalse(176)),
        (140, ParsedOp::LoadLocal(5)),
        (143, ParsedOp::LoadLocal(0)),
        (146, ParsedOp::LoadLocal(7)),
    ];

    assert_eq!(
        primitive_string_index_admission_gap(&parsed),
        Some(
            PrimitiveStringIndexAdmissionGap::MissingUtf16Materialization {
                receiver_slot: 0,
                index_slot: 7,
            }
        )
    );
}
