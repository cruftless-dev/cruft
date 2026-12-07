use super::*;

#[test]
fn whitespace_comment_scanner_contract_recognizes_outer_body() {
    let char_idx = crate::ic_table::lookup_by_key("charCodeAt").expect("charCodeAt IC entry");
    let length_idx = crate::ic_table::lookup_by_key("length").expect("length IC entry");
    let local = |name: &str| rusty_js_bytecode::compiler::LocalDescriptor {
        name: name.to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: false,
    };
    let locals = vec![
        local("source"),
        local("spaces"),
        local("comments"),
        local("lines"),
        local("hash"),
        local("i"),
        local("pass"),
        local("p"),
        local("c"),
    ];
    let parsed = vec![
        (0, ParsedOp::LoadLocal(7)),
        (3, ParsedOp::LoadLocal(0)),
        (6, ParsedOp::IcPropertyGet(length_idx)),
        (9, ParsedOp::Lt),
        (10, ParsedOp::JumpIfFalse(691)),
        (37, ParsedOp::LoadLocal(0)),
        (40, ParsedOp::Dup),
        (41, ParsedOp::IcMethodResolve(char_idx)),
        (44, ParsedOp::LoadLocal(7)),
        (47, ParsedOp::IcMethodCall(char_idx)),
        (49, ParsedOp::InitLocal(8)),
        (52, ParsedOp::LoadLocal(8)),
        (55, ParsedOp::PushI32(32)),
        (60, ParsedOp::StrictEq),
        (61, ParsedOp::JumpIfTrueKeep(76)),
        (67, ParsedOp::LoadLocal(8)),
        (70, ParsedOp::PushI32(9)),
        (75, ParsedOp::StrictEq),
        (76, ParsedOp::JumpIfFalse(121)),
        (81, ParsedOp::LoadLocal(1)),
        (84, ParsedOp::Inc),
        (85, ParsedOp::StoreLocal(1)),
        (121, ParsedOp::LoadLocal(8)),
        (124, ParsedOp::PushI32(10)),
        (129, ParsedOp::StrictEq),
        (130, ParsedOp::JumpIfTrueKeep(145)),
        (136, ParsedOp::LoadLocal(8)),
        (139, ParsedOp::PushI32(13)),
        (144, ParsedOp::StrictEq),
        (145, ParsedOp::JumpIfFalse(190)),
        (150, ParsedOp::LoadLocal(3)),
        (153, ParsedOp::Inc),
        (154, ParsedOp::StoreLocal(3)),
        (190, ParsedOp::LoadLocal(8)),
        (193, ParsedOp::PushI32(47)),
        (198, ParsedOp::StrictEq),
        (199, ParsedOp::JumpIfFalseKeep(272)),
        (205, ParsedOp::LoadLocal(0)),
        (208, ParsedOp::Dup),
        (209, ParsedOp::IcMethodResolve(char_idx)),
        (212, ParsedOp::LoadLocal(7)),
        (215, ParsedOp::PushI32(1)),
        (220, ParsedOp::Add),
        (221, ParsedOp::IcMethodCall(char_idx)),
        (223, ParsedOp::PushI32(47)),
        (228, ParsedOp::StrictEq),
        (229, ParsedOp::JumpIfFalse(272)),
        (234, ParsedOp::LoadLocal(2)),
        (237, ParsedOp::Inc),
        (238, ParsedOp::StoreLocal(2)),
        (272, ParsedOp::LoadLocal(8)),
        (275, ParsedOp::PushI32(47)),
        (280, ParsedOp::StrictEq),
        (281, ParsedOp::JumpIfFalseKeep(383)),
        (287, ParsedOp::LoadLocal(0)),
        (290, ParsedOp::Dup),
        (291, ParsedOp::IcMethodResolve(char_idx)),
        (294, ParsedOp::LoadLocal(7)),
        (295, ParsedOp::PushI32(1)),
        (300, ParsedOp::Add),
        (301, ParsedOp::IcMethodCall(char_idx)),
        (303, ParsedOp::PushI32(42)),
        (308, ParsedOp::StrictEq),
        (309, ParsedOp::JumpIfFalse(383)),
        (314, ParsedOp::LoadLocal(2)),
        (317, ParsedOp::Inc),
        (318, ParsedOp::StoreLocal(2)),
        (383, ParsedOp::LoadLocal(4)),
        (386, ParsedOp::LoadLocal(8)),
        (389, ParsedOp::LoadLocal(7)),
        (392, ParsedOp::PushI32(31)),
        (397, ParsedOp::BitAnd),
        (398, ParsedOp::PushI32(1)),
        (403, ParsedOp::Add),
        (404, ParsedOp::Mul),
        (405, ParsedOp::Add),
        (406, ParsedOp::PushI32(0)),
        (411, ParsedOp::UShr),
        (412, ParsedOp::Dup),
        (413, ParsedOp::StoreLocal(4)),
        (493, ParsedOp::LoadLocal(0)),
        (496, ParsedOp::Dup),
        (497, ParsedOp::IcMethodResolve(char_idx)),
        (500, ParsedOp::LoadLocal(7)),
        (523, ParsedOp::IcMethodCall(char_idx)),
    ];

    let contract =
        whitespace_comment_scanner_contract(&parsed, &locals).expect("outer scanner contract");
    assert_eq!(contract.source_slot, 0);
    assert_eq!(contract.cursor_slot, 7);
    assert_eq!(contract.code_slot, 8);
    assert_eq!(contract.spaces_slot, 1);
    assert_eq!(contract.comments_slot, 2);
    assert_eq!(contract.lines_slot, 3);
    assert_eq!(contract.hash_slot, 4);
    assert_eq!(contract.charcode_sites.len(), 4);
    assert_eq!(contract.whitespace_branch_pc, 61);
    assert_eq!(contract.newline_branch_pc, 130);
    assert_eq!(contract.line_comment_branch_pc, 223);
    assert_eq!(contract.block_comment_branch_pc, 303);
    assert_eq!(contract.hash_store_pc, 413);

    let mut no_block_marker = parsed.clone();
    no_block_marker[61] = (303, ParsedOp::PushI32(47));
    assert!(whitespace_comment_scanner_contract(&no_block_marker, &locals).is_none());

    let mut bookkeeping_normalized = parsed.clone();
    for slot in [1, 2, 3] {
        let store_index = bookkeeping_normalized
            .iter()
            .position(|(_, op)| matches!(op, ParsedOp::StoreLocal(candidate) if *candidate == slot))
            .expect("counter store");
        let pc = bookkeeping_normalized[store_index].0;
        bookkeeping_normalized.insert(store_index - 1, (pc - 1, ParsedOp::ToNumeric));
    }
    assert!(whitespace_comment_scanner_contract(&bookkeeping_normalized, &locals).is_some());

    let mut missing_numeric_conversion = bookkeeping_normalized.clone();
    let conversion_index = missing_numeric_conversion
        .iter()
        .position(|(_, op)| matches!(op, ParsedOp::ToNumeric))
        .expect("numeric conversion");
    missing_numeric_conversion[conversion_index] = (0, ParsedOp::Dup);
    assert!(whitespace_comment_scanner_contract(&missing_numeric_conversion, &locals).is_none());

    let domains = domain::mixed_domain_slots(
        &[
            (0, ParsedOp::PushStringConst { ptr: 0, len: 0 }),
            (1, ParsedOp::InitLocal(0)),
            (2, ParsedOp::PushI32(0)),
            (3, ParsedOp::InitLocal(1)),
            (4, ParsedOp::PushI32(0)),
            (5, ParsedOp::InitLocal(2)),
            (6, ParsedOp::PushI32(0)),
            (7, ParsedOp::InitLocal(3)),
            (8, ParsedOp::PushI32(0)),
            (9, ParsedOp::InitLocal(4)),
            (
                10,
                ParsedOp::WhitespaceCommentScannerBodyProduce {
                    source_slot: 0,
                    p_slot: 7,
                    spaces_slot: 1,
                    comments_slot: 2,
                    lines_slot: 3,
                    hash_slot: 4,
                },
            ),
        ],
        &[],
    );
    assert_eq!(domains.string_slots, vec![0]);
    assert!(domains.i64_slots.contains(&7));
    for slot in [1, 2, 3, 4] {
        assert!(domains.f64_slots.contains(&slot));
    }
}
