use super::*;

#[test]
fn css_cjs_wrapper_scanner_hash_shape_classifies_shifted_slots() {
    let parsed = vec![
        (160, ParsedOp::LoadLocal(10)),
        (163, ParsedOp::LoadLocal(5)),
        (170, ParsedOp::JumpIfFalse(380)),
        (175, ParsedOp::LoadLocal(5)),
        (185, ParsedOp::IcMethodCall(68)),
        (187, ParsedOp::InitLocal(11)),
        (309, ParsedOp::LoadLocal(8)),
        (312, ParsedOp::LoadLocal(5)),
        (315, ParsedOp::LoadLocal(10)),
        (321, ParsedOp::StoreLocal(8)),
        (384, ParsedOp::InitLocal(12)),
        (387, ParsedOp::LoadLocal(7)),
        (390, ParsedOp::LoadLocal(12)),
        (395, ParsedOp::StoreLocal(7)),
        (407, ParsedOp::LoadLocal(13)),
        (410, ParsedOp::LoadLocal(12)),
        (417, ParsedOp::JumpIfFalse(68)),
        (429, ParsedOp::LoadLocal(9)),
        (432, ParsedOp::LoadLocal(12)),
        (439, ParsedOp::LoadLocal(13)),
        (442, ParsedOp::IcMethodCall(68)),
        (444, ParsedOp::BitXor),
        (450, ParsedOp::IcMethodCall(69)),
        (457, ParsedOp::UShr),
        (459, ParsedOp::StoreLocal(9)),
        (478, ParsedOp::StoreLocal(13)),
        (485, ParsedOp::Jump(83)),
        (494, ParsedOp::StoreLocal(8)),
        (512, ParsedOp::LoadLocal(7)),
        (515, ParsedOp::LoadLocal(5)),
        (518, ParsedOp::LoadLocal(10)),
        (524, ParsedOp::StoreLocal(7)),
        (543, ParsedOp::StoreLocal(10)),
        (550, ParsedOp::Jump(395)),
    ];

    assert_eq!(
        css_cjs_wrapper_scanner_hash_shape(&parsed),
        Some(CssCjsWrapperScannerHashShape {
            css_slot: 5,
            out_slot: 7,
            ident_slot: 8,
            hash_slot: 9,
            p_slot: 10,
            ch_slot: 11,
            mapped_slot: 12,
            j_slot: 13,
            outer_entry_pc: 160,
            outer_backedge_pc: 550,
            outer_end_pc: 555,
            inner_entry_pc: 407,
            inner_backedge_pc: 485,
            inner_end_pc: 490,
            ident_append_pc: 319,
            mapped_append_pc: 393,
            delimiter_append_pc: 522,
            hash_store_pc: 459,
        })
    );
    assert!(css_cjs_wrapper_scanner_hash_missing_anchors(&parsed).is_empty());
}
