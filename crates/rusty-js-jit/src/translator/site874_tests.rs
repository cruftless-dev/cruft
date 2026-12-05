use super::*;

#[test]
fn site874_generated_aggregate_producer_classifies_token_slot_as_string() {
    let parsed = vec![
        (0, ParsedOp::PushI32(0)),
        (1, ParsedOp::StoreLocal(5)),
        (
            2,
            ParsedOp::Site874TokenFinalizationAggregateProduce {
                token_slot: 5,
                exports_slot: 1,
                functions_slot: 2,
                constants_slot: 3,
                checksum_slot: 4,
            },
        ),
        (3, ParsedOp::ReturnUndef),
    ];

    let slots = mixed_domain_slots(&parsed, &[]);
    assert_eq!(slots.string_slots, vec![5]);
    assert!(!slots.f64_slots.contains(&5));
}

#[test]
fn site874_generated_aggregate_mouth_gates_without_full_loop_trip_proof() {
    std::env::set_var("CRUFT_LEJIT_SITE874_FULL_LOOP_ADMISSION", "0");
    std::env::remove_var("CRUFT_LEJIT_SITE874_AGGREGATE_FULL_LOOP_TRIP_PROOF");
    let parsed = vec![
        (
            0,
            ParsedOp::PrimitiveStringIndexRead {
                predicate_pc: 135,
                accumulator_slot: 5,
                receiver_slot: 0,
                index_slot: 7,
            },
        ),
        (
            2,
            ParsedOp::Site874TokenFinalizationAggregateProduce {
                token_slot: 5,
                exports_slot: 1,
                functions_slot: 2,
                constants_slot: 3,
                checksum_slot: 4,
            },
        ),
        (3, ParsedOp::ReturnUndef),
    ];

    let err = validate_site874_generated_aggregate_full_loop_gate(&parsed)
        .expect_err("site874 aggregate + primitive index must mouth-gate when opted out");
    assert!(err.contains("full-loop admission"));
    std::env::remove_var("CRUFT_LEJIT_SITE874_FULL_LOOP_ADMISSION");

    validate_site874_generated_aggregate_full_loop_gate(&parsed)
        .expect_err("default admission stays closed until the site874 full-loop path is proven");

    std::env::set_var("CRUFT_LEJIT_SITE874_FULL_LOOP_ADMISSION", "1");
    validate_site874_generated_aggregate_full_loop_gate(&parsed)
        .expect("explicit admission flag may open the proven site874 full-loop path");
    std::env::remove_var("CRUFT_LEJIT_SITE874_FULL_LOOP_ADMISSION");

    std::env::set_var("CRUFT_LEJIT_SITE874_AGGREGATE_FULL_LOOP_TRIP_PROOF", "1");
    validate_site874_generated_aggregate_full_loop_gate(&parsed)
        .expect("legacy diagnostic proof flag remains an alias");
    std::env::remove_var("CRUFT_LEJIT_SITE874_AGGREGATE_FULL_LOOP_TRIP_PROOF");
}

#[test]
fn site874_aggregate_producer_counts_as_written_slots() {
    let parsed = vec![
        (0, ParsedOp::StoreLocal(7)),
        (
            176,
            ParsedOp::Site874TokenFinalizationAggregateProduce {
                token_slot: 5,
                exports_slot: 1,
                functions_slot: 2,
                constants_slot: 3,
                checksum_slot: 4,
            },
        ),
        (446, ParsedOp::StoreLocal(7)),
    ];
    let mut slots = parsed_written_slots(&parsed)
        .into_iter()
        .collect::<Vec<_>>();
    slots.sort_unstable();
    assert_eq!(slots, vec![1, 2, 3, 4, 5, 7]);
}

#[test]
fn site874_token_literal_eq_candidates_classify_aggregate_branch_sites() {
    let parsed = vec![
        (583, ParsedOp::LoadLocal(1)),
        (586, ParsedOp::LoadLocal(5)),
        (589, ParsedOp::PushStringConst { ptr: 1, len: 6 }),
        (592, ParsedOp::StrictEq),
        (593, ParsedOp::JumpIfFalse(612)),
        (598, ParsedOp::LoadLocal(1)),
        (601, ParsedOp::PushI32(1)),
        (604, ParsedOp::Add),
        (607, ParsedOp::StoreLocal(1)),
        (638, ParsedOp::LoadLocal(5)),
        (641, ParsedOp::PushStringConst { ptr: 8, len: 8 }),
        (644, ParsedOp::StrictEq),
        (645, ParsedOp::JumpIfFalse(664)),
        (650, ParsedOp::LoadLocal(2)),
        (653, ParsedOp::PushI32(1)),
        (656, ParsedOp::Add),
        (659, ParsedOp::StoreLocal(2)),
    ];
    let locals = (0..6)
        .map(|slot| LocalDescriptor {
            name: if slot == 5 {
                "token".to_string()
            } else {
                format!("slot{slot}")
            },
            kind: rusty_js_ast::VariableKind::Let,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        })
        .collect::<Vec<_>>();

    assert_eq!(
        site874_token_literal_eq_candidates(&parsed, &locals),
        vec![
            Site874TokenLiteralEqCandidate {
                load_pc: 586,
                eq_pc: 592,
                token_slot: 5,
                literal_len: 6,
                branch_pc: Some(593),
                aggregate_store_pc: Some(607),
                aggregate_slot: Some(1),
            },
            Site874TokenLiteralEqCandidate {
                load_pc: 638,
                eq_pc: 644,
                token_slot: 5,
                literal_len: 8,
                branch_pc: Some(645),
                aggregate_store_pc: Some(659),
                aggregate_slot: Some(2),
            },
        ]
    );
}

#[test]
fn site874_token_finalization_body_classifies_branch_and_checksum_producers() {
    let parsed = vec![
        (176, ParsedOp::LoadLocal(5)),
        (179, ParsedOp::IcPropertyGet(0)),
        (182, ParsedOp::JumpIfFalse(446)),
        (187, ParsedOp::LoadLocal(5)),
        (190, ParsedOp::PushStringConst { ptr: 1, len: 6 }),
        (193, ParsedOp::StrictEq),
        (194, ParsedOp::JumpIfFalse(239)),
        (199, ParsedOp::LoadLocal(1)),
        (202, ParsedOp::ToNumeric),
        (203, ParsedOp::Dup),
        (204, ParsedOp::StoreLocal(13)),
        (207, ParsedOp::Inc),
        (208, ParsedOp::StoreLocal(14)),
        (211, ParsedOp::LoadLocal(14)),
        (214, ParsedOp::StoreLocal(1)),
        (239, ParsedOp::LoadLocal(5)),
        (242, ParsedOp::PushStringConst { ptr: 8, len: 8 }),
        (245, ParsedOp::StrictEq),
        (246, ParsedOp::JumpIfFalse(291)),
        (251, ParsedOp::LoadLocal(2)),
        (254, ParsedOp::ToNumeric),
        (255, ParsedOp::Dup),
        (256, ParsedOp::StoreLocal(15)),
        (259, ParsedOp::Inc),
        (260, ParsedOp::StoreLocal(16)),
        (263, ParsedOp::LoadLocal(16)),
        (266, ParsedOp::StoreLocal(2)),
        (291, ParsedOp::LoadLocal(5)),
        (294, ParsedOp::PushStringConst { ptr: 16, len: 5 }),
        (297, ParsedOp::StrictEq),
        (298, ParsedOp::JumpIfFalse(338)),
        (303, ParsedOp::LoadLocal(3)),
        (306, ParsedOp::ToNumeric),
        (307, ParsedOp::Dup),
        (308, ParsedOp::StoreLocal(17)),
        (311, ParsedOp::Inc),
        (312, ParsedOp::StoreLocal(18)),
        (315, ParsedOp::LoadLocal(18)),
        (318, ParsedOp::StoreLocal(3)),
        (338, ParsedOp::PushI32(0)),
        (343, ParsedOp::InitLocal(10)),
        (346, ParsedOp::LoadLocal(10)),
        (349, ParsedOp::LoadLocal(5)),
        (352, ParsedOp::IcPropertyGet(0)),
        (355, ParsedOp::Lt),
        (356, ParsedOp::JumpIfFalse(438)),
        (361, ParsedOp::LoadLocal(4)),
        (364, ParsedOp::LoadLocal(5)),
        (367, ParsedOp::Dup),
        (368, ParsedOp::IcMethodResolve(1)),
        (371, ParsedOp::LoadLocal(10)),
        (374, ParsedOp::IcMethodCall(1)),
        (376, ParsedOp::LoadLocal(10)),
        (379, ParsedOp::PushI32(17)),
        (384, ParsedOp::Add),
        (385, ParsedOp::Mul),
        (386, ParsedOp::Add),
        (387, ParsedOp::PushI32(0)),
        (392, ParsedOp::UShr),
        (393, ParsedOp::Dup),
        (394, ParsedOp::StoreLocal(4)),
        (398, ParsedOp::LoadLocal(10)),
        (401, ParsedOp::ToNumeric),
        (402, ParsedOp::Dup),
        (403, ParsedOp::StoreLocal(19)),
        (406, ParsedOp::Inc),
        (407, ParsedOp::StoreLocal(20)),
        (410, ParsedOp::LoadLocal(20)),
        (413, ParsedOp::StoreLocal(10)),
        (433, ParsedOp::Jump(346)),
        (438, ParsedOp::PushStringConst { ptr: 24, len: 0 }),
        (441, ParsedOp::Dup),
        (442, ParsedOp::StoreLocal(5)),
        (446, ParsedOp::LoadLocal(7)),
        (449, ParsedOp::ToNumeric),
        (450, ParsedOp::Dup),
        (451, ParsedOp::StoreLocal(21)),
        (454, ParsedOp::Inc),
        (455, ParsedOp::StoreLocal(22)),
        (458, ParsedOp::LoadLocal(22)),
        (461, ParsedOp::StoreLocal(7)),
    ];
    let names = [
        "source",
        "exports",
        "functions",
        "constants",
        "checksum",
        "token",
        "i",
        "p",
    ];
    let locals = (0..23)
        .map(|slot| LocalDescriptor {
            name: names
                .get(slot)
                .map(|name| (*name).to_string())
                .unwrap_or_else(|| format!("slot{slot}")),
            kind: rusty_js_ast::VariableKind::Let,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        })
        .collect::<Vec<_>>();

    assert_eq!(
        site874_token_finalization_body(&parsed, &locals),
        Some(Site874TokenFinalizationBody {
            length_gate_pc: Some(182),
            length_exit_pc: Some(446),
            literal_branch_count: 3,
            literal_aggregate_slots: vec![1, 2, 3],
            checksum_loop_pc: Some(346),
            checksum_store_pc: Some(394),
            checksum_slot: Some(4),
            token_reset_pc: Some(442),
            p_increment_store_pc: Some(461),
            p_slot: Some(7),
        })
    );
    assert_eq!(
        site874_token_finalization_lowering_prereqs(&parsed, &locals),
        Some(Site874TokenFinalizationLoweringPrereqs {
            body_ready: true,
            token_slot: 5,
            needs_quieted_token_length: true,
            length_consumers: vec![176, 349],
            needs_token_literal_eq_lowering: true,
            literal_eq_pcs: vec![193, 245, 297],
            needs_token_charcode_lowering: true,
            charcode_call_pc: Some(374),
            aggregate_numeric_increment_slots: vec![1, 2, 3],
            checksum_numeric_store_slot: Some(4),
            token_reset_slot: Some(5),
            p_increment_slot: Some(7),
            unit_lowering_ready: true,
        })
    );
    assert_eq!(
        site874_generated_aggregate_production_contract(&parsed, &locals),
        Some(Site874GeneratedAggregateProductionContract {
            helper_symbol: "jit_site874_token_finalization_string_consumers",
            token_slot: 5,
            packed_result_domain:
                "i64(valid_bit | nonempty_bit | kind<<32 | checksum_delta_low32) or -1 deopt",
            deopt_sentinel: -1,
            valid_bit: 1u64 << 34,
            nonempty_bit: 1u64 << 35,
            kind_shift: 32,
            kind_mask: 0x3,
            kind_to_increment_slot: vec![(1, 1, "export"), (2, 2, "function"), (3, 3, "const"),],
            checksum_delta_low_bits: 32,
            checksum_slot: 4,
            token_reset_slot: 5,
            p_increment_slot: 7,
            required_publication_slots: vec![1, 2, 3, 4, 5, 7],
            required_store_pcs: vec![214, 266, 318, 394, 442, 461],
        })
    );
}

#[test]
fn site874_token_finalization_mouth_gate_refuses_partial_string_consumers() {
    std::env::remove_var("CRUFT_LEJIT_SITE874_TOKEN_FINALIZATION_MOUTH_GATE");
    std::env::set_var(
        "CRUFT_LEJIT_SITE874_TOKEN_FINALIZATION_STRING_CONSUMERS_UNIT_LOWERING",
        "0",
    );
    let parsed = vec![
        (176, ParsedOp::LoadLocal(5)),
        (179, ParsedOp::IcPropertyGet(0)),
        (182, ParsedOp::JumpIfFalse(446)),
        (187, ParsedOp::LoadLocal(5)),
        (190, ParsedOp::PushStringConst { ptr: 1, len: 6 }),
        (193, ParsedOp::StrictEq),
        (194, ParsedOp::JumpIfFalse(239)),
        (199, ParsedOp::LoadLocal(1)),
        (202, ParsedOp::ToNumeric),
        (203, ParsedOp::Dup),
        (204, ParsedOp::StoreLocal(13)),
        (207, ParsedOp::Inc),
        (208, ParsedOp::StoreLocal(14)),
        (211, ParsedOp::LoadLocal(14)),
        (214, ParsedOp::StoreLocal(1)),
        (239, ParsedOp::LoadLocal(5)),
        (242, ParsedOp::PushStringConst { ptr: 8, len: 8 }),
        (245, ParsedOp::StrictEq),
        (246, ParsedOp::JumpIfFalse(291)),
        (251, ParsedOp::LoadLocal(2)),
        (254, ParsedOp::ToNumeric),
        (255, ParsedOp::Dup),
        (256, ParsedOp::StoreLocal(15)),
        (259, ParsedOp::Inc),
        (260, ParsedOp::StoreLocal(16)),
        (263, ParsedOp::LoadLocal(16)),
        (266, ParsedOp::StoreLocal(2)),
        (291, ParsedOp::LoadLocal(5)),
        (294, ParsedOp::PushStringConst { ptr: 16, len: 5 }),
        (297, ParsedOp::StrictEq),
        (298, ParsedOp::JumpIfFalse(338)),
        (303, ParsedOp::LoadLocal(3)),
        (306, ParsedOp::ToNumeric),
        (307, ParsedOp::Dup),
        (308, ParsedOp::StoreLocal(17)),
        (311, ParsedOp::Inc),
        (312, ParsedOp::StoreLocal(18)),
        (315, ParsedOp::LoadLocal(18)),
        (318, ParsedOp::StoreLocal(3)),
        (338, ParsedOp::PushI32(0)),
        (343, ParsedOp::InitLocal(10)),
        (346, ParsedOp::LoadLocal(10)),
        (349, ParsedOp::LoadLocal(5)),
        (352, ParsedOp::IcPropertyGet(0)),
        (355, ParsedOp::Lt),
        (356, ParsedOp::JumpIfFalse(438)),
        (361, ParsedOp::LoadLocal(4)),
        (364, ParsedOp::LoadLocal(5)),
        (367, ParsedOp::Dup),
        (368, ParsedOp::IcMethodResolve(1)),
        (371, ParsedOp::LoadLocal(10)),
        (374, ParsedOp::IcMethodCall(1)),
        (376, ParsedOp::LoadLocal(10)),
        (379, ParsedOp::PushI32(17)),
        (384, ParsedOp::Add),
        (385, ParsedOp::Mul),
        (386, ParsedOp::Add),
        (387, ParsedOp::PushI32(0)),
        (392, ParsedOp::UShr),
        (393, ParsedOp::Dup),
        (394, ParsedOp::StoreLocal(4)),
        (398, ParsedOp::LoadLocal(10)),
        (401, ParsedOp::ToNumeric),
        (402, ParsedOp::Dup),
        (403, ParsedOp::StoreLocal(19)),
        (406, ParsedOp::Inc),
        (407, ParsedOp::StoreLocal(20)),
        (410, ParsedOp::LoadLocal(20)),
        (413, ParsedOp::StoreLocal(10)),
        (433, ParsedOp::Jump(346)),
        (438, ParsedOp::PushStringConst { ptr: 24, len: 0 }),
        (441, ParsedOp::Dup),
        (442, ParsedOp::StoreLocal(5)),
        (446, ParsedOp::LoadLocal(7)),
        (449, ParsedOp::ToNumeric),
        (450, ParsedOp::Dup),
        (451, ParsedOp::StoreLocal(21)),
        (454, ParsedOp::Inc),
        (455, ParsedOp::StoreLocal(22)),
        (458, ParsedOp::LoadLocal(22)),
        (461, ParsedOp::StoreLocal(7)),
    ];
    let names = [
        "source",
        "exports",
        "functions",
        "constants",
        "checksum",
        "token",
        "i",
        "p",
    ];
    let locals = (0..23)
        .map(|slot| LocalDescriptor {
            name: names
                .get(slot)
                .map(|name| (*name).to_string())
                .unwrap_or_else(|| format!("slot{slot}")),
            kind: rusty_js_ast::VariableKind::Let,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        })
        .collect::<Vec<_>>();

    let err = validate_site874_token_finalization_mouth_gate(&parsed, &locals)
        .expect_err("site874 token finalization body must mouth-gate partial lowering");
    assert!(
        err.contains("site874 token finalization body mouth-gated")
            && err.contains("literal_eq_pcs=[193, 245, 297]")
            && err.contains("charcode_call_pc=Some(374)")
    );
    std::env::remove_var("CRUFT_LEJIT_SITE874_TOKEN_FINALIZATION_STRING_CONSUMERS_UNIT_LOWERING");
}
