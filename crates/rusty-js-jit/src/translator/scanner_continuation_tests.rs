use super::*;

#[test]
fn identifier_boolean_continuation_classifies_exact_loop_and_rejects_missing_return() {
    let charcode = crate::ic_table::lookup_by_key("charCodeAt").unwrap();
    let mut parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::Dup),
        (4, ParsedOp::IcMethodResolve(charcode)),
        (7, ParsedOp::LoadLocal(1)),
        (10, ParsedOp::IcMethodCall(charcode)),
        (13, ParsedOp::InitLocal(2)),
        (
            16,
            ParsedOp::ScannerAsciiIdentifierStartPredicate {
                tested_slot: 2,
                materialized_slot: 3,
            },
        ),
        (
            20,
            ParsedOp::ScannerAsciiIdentPredicate {
                tested_slot: 2,
                materialized_slot: 4,
            },
        ),
        (24, ParsedOp::LoadLocal(1)),
        (27, ParsedOp::PushI32(0)),
        (32, ParsedOp::StrictEq),
        (33, ParsedOp::JumpIfFalse(42)),
        (36, ParsedOp::PushBooleanLiteral(false)),
        (37, ParsedOp::Return),
        (42, ParsedOp::Jump(0)),
    ];
    assert_eq!(
        identifier_boolean_continuation_contract(&parsed),
        Some(IdentifierBooleanContinuationContract {
            word_slot: 0,
            cursor_slot: 1,
            code_slot: 2,
            first_slot: 3,
            rest_slot: 4,
            charcode_pc: 7,
        })
    );
    parsed.retain(|(_, op)| !matches!(op, ParsedOp::Return));
    assert!(identifier_boolean_continuation_contract(&parsed).is_none());
}

#[test]
fn identifier_boolean_continuation_requires_a_local_raw_rest_normal_form() {
    let charcode = crate::ic_table::lookup_by_key("charCodeAt").unwrap();
    let mut parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::Dup),
        (4, ParsedOp::IcMethodResolve(charcode)),
        (7, ParsedOp::LoadLocal(1)),
        (10, ParsedOp::IcMethodCall(charcode)),
        (13, ParsedOp::InitLocal(2)),
        (
            16,
            ParsedOp::ScannerAsciiIdentifierStartPredicate {
                tested_slot: 2,
                materialized_slot: 3,
            },
        ),
        (20, ParsedOp::LoadLocal(3)),
        (23, ParsedOp::JumpIfTrueKeep(53)),
        (26, ParsedOp::Pop),
        (27, ParsedOp::LoadLocal(2)),
        (30, ParsedOp::PushI32(48)),
        (35, ParsedOp::Ge),
        (36, ParsedOp::JumpIfFalseKeep(53)),
        (39, ParsedOp::Pop),
        (40, ParsedOp::LoadLocal(2)),
        (43, ParsedOp::PushI32(57)),
        (48, ParsedOp::Le),
        (49, ParsedOp::InitLocal(4)),
        (53, ParsedOp::LoadLocal(1)),
        (56, ParsedOp::PushI32(0)),
        (61, ParsedOp::StrictEq),
        (62, ParsedOp::JumpIfFalse(71)),
        (65, ParsedOp::PushI32(0)),
        (66, ParsedOp::Return),
        (71, ParsedOp::Jump(0)),
    ];
    assert_eq!(
        identifier_boolean_continuation_contract(&parsed),
        Some(IdentifierBooleanContinuationContract {
            word_slot: 0,
            cursor_slot: 1,
            code_slot: 2,
            first_slot: 3,
            rest_slot: 4,
            charcode_pc: 7,
        })
    );

    parsed.remove(18);
    assert!(identifier_boolean_continuation_contract(&parsed).is_none());
}

#[test]
fn scanner_marker_count_continuation_classifies_structural_contract() {
    let charcode = crate::ic_table::lookup_by_key("charCodeAt").expect("charCodeAt IC entry");
    let length = crate::ic_table::lookup_by_key("length").expect("length IC entry");
    let parsed = vec![
        (15, ParsedOp::LoadLocal(0)),
        (18, ParsedOp::Dup),
        (19, ParsedOp::IcMethodResolve(charcode)),
        (22, ParsedOp::LoadLocal(8)),
        (25, ParsedOp::IcMethodCall(charcode)),
        (27, ParsedOp::InitLocal(9)),
        (
            30,
            ParsedOp::ScannerAsciiWordPredicate {
                tested_slot: 9,
                materialized_slot: 10,
            },
        ),
        (132, ParsedOp::LoadLocal(10)),
        (135, ParsedOp::JumpIfFalse(153)),
        (140, ParsedOp::PushStringConst { ptr: 1, len: 1 }),
        (143, ParsedOp::Dup),
        (144, ParsedOp::StoreLocal(5)),
        (147, ParsedOp::Pop),
        (148, ParsedOp::Jump(218)),
        (153, ParsedOp::LoadLocal(5)),
        (156, ParsedOp::IcPropertyGet(length)),
        (159, ParsedOp::JumpIfFalse(218)),
        (164, ParsedOp::LoadLocal(5)),
        (167, ParsedOp::IcPropertyGet(length)),
        (170, ParsedOp::JumpIfFalse(210)),
        (175, ParsedOp::LoadLocal(3)),
        (178, ParsedOp::Inc),
        (179, ParsedOp::StoreLocal(3)),
        (218, ParsedOp::LoadLocal(8)),
        (221, ParsedOp::Inc),
        (222, ParsedOp::StoreLocal(8)),
        (225, ParsedOp::Jump(0)),
    ];

    assert_eq!(
        scanner_marker_count_continuation_contract(&parsed),
        Some(ScannerMarkerCountContinuationContract {
            source_slot: 0,
            cursor_slot: 8,
            code_slot: 9,
            word_slot: 10,
            token_slot: 5,
            count_slot: 3,
            charcode_pc: 22,
            predicate_pc: 30,
            word_branch_pc: 135,
            marker_store_pc: 144,
            delimiter_length_pcs: vec![156, 167],
            count_store_pc: 179,
            cursor_store_pc: 222,
        })
    );
}

#[test]
fn scanner_word_charcode_count_hash_generic_safe_admits_count_hash_kernel_only() {
    let charcode = crate::ic_table::lookup_by_key("charCodeAt").expect("charCodeAt IC entry");
    let mut parsed = vec![
        (15, ParsedOp::LoadLocal(5)),
        (18, ParsedOp::Dup),
        (19, ParsedOp::IcMethodResolve(charcode)),
        (22, ParsedOp::LoadLocal(10)),
        (25, ParsedOp::IcMethodCall(charcode)),
        (27, ParsedOp::InitLocal(11)),
        (
            30,
            ParsedOp::ScannerAsciiWordPredicate {
                tested_slot: 11,
                materialized_slot: 12,
            },
        ),
        (31, ParsedOp::LoadLocal(12)),
        (129, ParsedOp::JumpIfFalse(188)),
        (134, ParsedOp::LoadLocal(7)),
        (137, ParsedOp::ToNumeric),
        (138, ParsedOp::Dup),
        (139, ParsedOp::StoreLocal(14)),
        (142, ParsedOp::Inc),
        (143, ParsedOp::StoreLocal(15)),
        (146, ParsedOp::LoadLocal(15)),
        (149, ParsedOp::StoreLocal(7)),
        (152, ParsedOp::ResetLocalCellNop),
        (155, ParsedOp::LoadLocal(14)),
        (156, ParsedOp::Pop),
        (163, ParsedOp::LoadLocal(8)),
        (166, ParsedOp::LoadLocal(11)),
        (169, ParsedOp::BitXor),
        (170, ParsedOp::PushI32(16_777_619)),
        (175, ParsedOp::StaticMathImul),
        (177, ParsedOp::PushI32(0)),
        (182, ParsedOp::UShr),
        (183, ParsedOp::Dup),
        (184, ParsedOp::StoreLocal(8)),
        (188, ParsedOp::LoadLocal(10)),
        (191, ParsedOp::Inc),
        (192, ParsedOp::StoreLocal(10)),
        (195, ParsedOp::Jump(9)),
    ];

    assert!(scanner_word_charcode_count_hash_generic_safe(&parsed));

    parsed.insert(
        10,
        (
            140,
            ParsedOp::StringAppendPrimitiveAsciiIdentRun {
                left_slot: 6,
                receiver_slot: 5,
                index_slot: 10,
            },
        ),
    );
    assert!(!scanner_word_charcode_count_hash_generic_safe(&parsed));
}

#[test]
fn identifier_keyword_continuation_production_uses_charcode_arg_pc() {
    let charcode = crate::ic_table::lookup_by_key("charCodeAt").expect("charCodeAt IC entry");
    let length = crate::ic_table::lookup_by_key("length").expect("length IC entry");
    let parsed_prefix = vec![
        (15, ParsedOp::LoadLocal(0)),
        (18, ParsedOp::Dup),
        (19, ParsedOp::IcMethodResolve(charcode)),
        (22, ParsedOp::LoadLocal(8)),
        (25, ParsedOp::IcMethodCall(charcode)),
        (27, ParsedOp::InitLocal(9)),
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
    ];
    let mut parsed_suffix = vec![
        (153, ParsedOp::StoreLocal(5)),
        (171, ParsedOp::Jump(525)),
        (176, ParsedOp::LoadLocal(5)),
        (179, ParsedOp::IcPropertyGet(length)),
        (182, ParsedOp::JumpIfFalse(525)),
    ];
    for len in [8, 6, 5, 3, 2, 4, 5, 3, 5, 7, 5, 5] {
        parsed_suffix.push((
            190 + parsed_suffix.len(),
            ParsedOp::PushStringConst { ptr: 1, len },
        ));
    }
    parsed_suffix.extend([
        (330, ParsedOp::LoadLocal(2)),
        (333, ParsedOp::Inc),
        (346, ParsedOp::StoreLocal(2)),
        (370, ParsedOp::LoadLocal(3)),
        (373, ParsedOp::Inc),
        (386, ParsedOp::StoreLocal(3)),
        (450, ParsedOp::LoadLocal(5)),
        (453, ParsedOp::Dup),
        (456, ParsedOp::IcMethodResolve(charcode)),
        (459, ParsedOp::LoadLocal(11)),
        (463, ParsedOp::IcMethodCall(charcode)),
        (466, ParsedOp::Add),
        (469, ParsedOp::UShr),
        (470, ParsedOp::Dup),
        (473, ParsedOp::StoreLocal(4)),
        (500, ParsedOp::PushStringConst { ptr: 1, len: 0 }),
        (503, ParsedOp::Dup),
        (521, ParsedOp::StoreLocal(5)),
        (525, ParsedOp::LoadLocal(8)),
        (528, ParsedOp::Inc),
        (529, ParsedOp::StoreLocal(8)),
    ]);
    let append_variants = [
        vec![
            (
                149,
                ParsedOp::PrimitiveStringIndexRead {
                    predicate_pc: 149,
                    accumulator_slot: 0,
                    receiver_slot: 0,
                    index_slot: 0,
                },
            ),
            (150, ParsedOp::Add),
        ],
        vec![(
            149,
            ParsedOp::StringAppendPrimitiveAsciiIdentRun {
                left_slot: 5,
                receiver_slot: 0,
                index_slot: 8,
            },
        )],
    ];

    for append_variant in append_variants {
        let mut parsed = parsed_prefix.clone();
        parsed.extend(append_variant);
        parsed.extend(parsed_suffix.clone());

        assert!(
            identifier_keyword_continuation_contract(&parsed).is_some(),
            "test shape should prove the identifier-keyword continuation"
        );

        rewrite_identifier_keyword_continuation_production(&mut parsed);

        assert!(matches!(
            parsed.as_slice(),
            [(
                15,
                ParsedOp::IdentifierKeywordContinuationProduce {
                    source_slot: 0,
                    token_slot: 5,
                    p_slot: 8,
                    keyword_count_slot: 2,
                    ident_count_slot: 3,
                    hash_slot: 4
                }
            )]
        ));
    }
}

#[test]
fn identifier_keyword_continuation_accepts_postinc_counter_storebacks() {
    let charcode = crate::ic_table::lookup_by_key("charCodeAt").expect("charCodeAt IC entry");
    let length = crate::ic_table::lookup_by_key("length").expect("length IC entry");
    let mut parsed = vec![
        (15, ParsedOp::LoadLocal(0)),
        (18, ParsedOp::Dup),
        (19, ParsedOp::IcMethodResolve(charcode)),
        (22, ParsedOp::LoadLocal(8)),
        (25, ParsedOp::IcMethodCall(charcode)),
        (27, ParsedOp::InitLocal(9)),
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
            ParsedOp::StringAppendPrimitiveAsciiIdentRun {
                left_slot: 5,
                receiver_slot: 0,
                index_slot: 8,
            },
        ),
        (153, ParsedOp::StoreLocal(5)),
        (171, ParsedOp::Jump(525)),
        (176, ParsedOp::LoadLocal(5)),
        (179, ParsedOp::IcPropertyGet(length)),
        (182, ParsedOp::JumpIfFalse(525)),
    ];
    for len in [8, 6, 5, 3, 2, 4, 5, 3, 5, 7, 5, 5] {
        parsed.push((
            190 + parsed.len(),
            ParsedOp::PushStringConst { ptr: 1, len },
        ));
    }
    parsed.extend([
        (330, ParsedOp::LoadLocal(2)),
        (333, ParsedOp::ToNumeric),
        (336, ParsedOp::Dup),
        (339, ParsedOp::StoreLocal(20)),
        (342, ParsedOp::Inc),
        (345, ParsedOp::StoreLocal(21)),
        (348, ParsedOp::LoadLocal(21)),
        (351, ParsedOp::StoreLocal(2)),
        (354, ParsedOp::ResetLocalCellNop),
        (357, ParsedOp::LoadLocal(20)),
        (360, ParsedOp::Pop),
        (370, ParsedOp::LoadLocal(3)),
        (373, ParsedOp::ToNumeric),
        (376, ParsedOp::Dup),
        (379, ParsedOp::StoreLocal(22)),
        (382, ParsedOp::IncI64),
        (385, ParsedOp::StoreLocal(23)),
        (388, ParsedOp::LoadLocal(23)),
        (391, ParsedOp::StoreLocal(3)),
        (394, ParsedOp::LoadLocal(22)),
        (397, ParsedOp::Pop),
        (450, ParsedOp::LoadLocal(5)),
        (453, ParsedOp::Dup),
        (456, ParsedOp::IcMethodResolve(charcode)),
        (459, ParsedOp::LoadLocal(11)),
        (463, ParsedOp::IcMethodCall(charcode)),
        (466, ParsedOp::Add),
        (469, ParsedOp::UShr),
        (470, ParsedOp::Dup),
        (473, ParsedOp::StoreLocal(4)),
        (500, ParsedOp::PushStringConst { ptr: 1, len: 0 }),
        (503, ParsedOp::Dup),
        (521, ParsedOp::StoreLocal(5)),
        (525, ParsedOp::LoadLocal(8)),
        (528, ParsedOp::Inc),
        (529, ParsedOp::StoreLocal(8)),
    ]);

    let contract = identifier_keyword_continuation_contract(&parsed)
        .expect("postinc storeback counters should prove the continuation");
    assert_eq!(contract.keyword_count_slot, 2);
    assert_eq!(contract.ident_count_slot, 3);
}
