use super::*;

#[test]
fn paired_return_domains_match_independent_numeric_and_string_facts() {
    let mut numeric_bytecode = Vec::new();
    encode_op(&mut numeric_bytecode, Op::PushI32);
    encode_i32(&mut numeric_bytecode, 7);
    encode_op(&mut numeric_bytecode, Op::Return);
    let numeric = empty_proto(numeric_bytecode, 0);

    let mut unknown_bytecode = Vec::new();
    encode_op(&mut unknown_bytecode, Op::PushUndef);
    encode_op(&mut unknown_bytecode, Op::Return);
    let unknown = empty_proto(unknown_bytecode, 0);

    for proto in [&numeric, &unknown] {
        let domains = function_proto_return_domains(proto);
        assert_eq!(
            domains.numeric_like,
            function_proto_returns_numeric_like(proto)
        );
        assert_eq!(
            domains.string_like,
            function_proto_returns_string_like(proto)
        );
    }
}

#[test]
fn static_math_imul_receiver_sentinel_sheds_host_global_lookup() {
    let mut parsed = vec![
        (
            10,
            ParsedOp::HostGlobalObject {
                name_idx: 16,
                object_kind: crate::ic_table::HostGlobalObjectKind::Math,
                consumes_receiver: false,
            },
        ),
        (13, ParsedOp::Dup),
        (
            14,
            ParsedOp::HostGlobalObjectProp {
                global_kind: crate::ic_table::HostGlobalObjectKind::Math,
                prop_idx: 74,
            },
        ),
        (17, ParsedOp::LoadLocal(1)),
        (20, ParsedOp::LoadLocal(2)),
        (23, ParsedOp::BitXor),
        (24, ParsedOp::PushI32(16_777_619)),
        (29, ParsedOp::MathImul),
        (
            40,
            ParsedOp::HostGlobalObject {
                name_idx: 16,
                object_kind: crate::ic_table::HostGlobalObjectKind::Math,
                consumes_receiver: false,
            },
        ),
        (43, ParsedOp::Dup),
        (
            44,
            ParsedOp::HostGlobalObjectProp {
                global_kind: crate::ic_table::HostGlobalObjectKind::Math,
                prop_idx: 75,
            },
        ),
        (47, ParsedOp::Return),
    ];

    rewrite_static_math_imul_receiver_sentinel(&mut parsed);

    assert!(matches!(parsed[0], (10, ParsedOp::ResetLocalCellNop)));
    assert!(matches!(parsed[1], (13, ParsedOp::ResetLocalCellNop)));
    assert!(matches!(parsed[2], (14, ParsedOp::ResetLocalCellNop)));
    assert!(matches!(parsed[7], (29, ParsedOp::StaticMathImul)));
    assert!(matches!(
        parsed[8],
        (
            40,
            ParsedOp::HostGlobalObject {
                object_kind: crate::ic_table::HostGlobalObjectKind::Math,
                ..
            }
        )
    ));
}

#[test]
fn dead_postinc_publication_rewrite_consumes_temp_envelope() {
    let mut parsed = vec![
        (134, ParsedOp::LoadLocal(1)),
        (137, ParsedOp::ToNumeric),
        (138, ParsedOp::Dup),
        (139, ParsedOp::StoreLocal(9)),
        (142, ParsedOp::Inc),
        (143, ParsedOp::StoreLocal(10)),
        (146, ParsedOp::LoadLocal(10)),
        (149, ParsedOp::StoreLocal(1)),
        (152, ParsedOp::ResetLocalCellNop),
        (165, ParsedOp::LoadLocal(9)),
        (168, ParsedOp::Pop),
        (201, ParsedOp::LoadLocal(5)),
        (204, ParsedOp::ToNumeric),
        (205, ParsedOp::Dup),
        (206, ParsedOp::StoreLocal(11)),
        (209, ParsedOp::Inc),
        (210, ParsedOp::StoreLocal(12)),
        (213, ParsedOp::LoadLocal(12)),
        (216, ParsedOp::StoreLocal(5)),
        (219, ParsedOp::ResetLocalCellNop),
        (220, ParsedOp::LoadLocal(11)),
        (223, ParsedOp::Pop),
    ];

    assert_eq!(
        postinc_temp_storeback_exclusions(&parsed),
        vec![9, 10, 11, 12]
    );

    rewrite_dead_postinc_publication(&mut parsed);

    assert!(matches!(parsed[0], (134, ParsedOp::LoadLocal(1))));
    assert!(matches!(parsed[1], (137, ParsedOp::Inc)));
    assert!(matches!(parsed[2], (138, ParsedOp::StoreLocal(1))));
    assert!(parsed[3..11]
        .iter()
        .all(|(_, op)| matches!(op, ParsedOp::ResetLocalCellNop)));
    assert!(matches!(parsed[11], (201, ParsedOp::LoadLocal(5))));
    assert!(matches!(parsed[12], (204, ParsedOp::Inc)));
    assert!(matches!(parsed[13], (205, ParsedOp::StoreLocal(5))));
    assert!(parsed[14..22]
        .iter()
        .all(|(_, op)| matches!(op, ParsedOp::ResetLocalCellNop)));
}

#[test]
fn css_identifier_mapped_ternary_sinks_store_into_arms() {
    static COLOR: &[u8] = b"color";
    static C: &[u8] = b"c";
    static MARGIN: &[u8] = b"margin";
    static M: &[u8] = b"m";
    let mut parsed = vec![
        (196, ParsedOp::LoadLocal(2)),
        (
            199,
            ParsedOp::PushStringConst {
                ptr: COLOR.as_ptr() as i64,
                len: COLOR.len() as i64,
            },
        ),
        (202, ParsedOp::StrictEq),
        (203, ParsedOp::JumpIfFalse(216)),
        (
            208,
            ParsedOp::PushStringConst {
                ptr: C.as_ptr() as i64,
                len: C.len() as i64,
            },
        ),
        (211, ParsedOp::Jump(239)),
        (216, ParsedOp::LoadLocal(2)),
        (
            219,
            ParsedOp::PushStringConst {
                ptr: MARGIN.as_ptr() as i64,
                len: MARGIN.len() as i64,
            },
        ),
        (222, ParsedOp::StrictEq),
        (223, ParsedOp::JumpIfFalse(236)),
        (
            228,
            ParsedOp::PushStringConst {
                ptr: M.as_ptr() as i64,
                len: M.len() as i64,
            },
        ),
        (231, ParsedOp::Jump(239)),
        (236, ParsedOp::LoadLocal(2)),
        (239, ParsedOp::InitLocal(7)),
        (242, ParsedOp::LoadLocal(1)),
    ];

    rewrite_css_identifier_mapped_ternary_store(&mut parsed);

    assert!(matches!(
        parsed.as_slice(),
        [
            (196, ParsedOp::LoadLocal(2)),
            (197, ParsedOp::PushStringConst { .. }),
            (198, ParsedOp::StringLocalConstStrictEq { .. }),
            (199, ParsedOp::JumpIfFalse(216)),
            (200, ParsedOp::PushStringConst { .. }),
            (201, ParsedOp::InitLocal(7)),
            (202, ParsedOp::Jump(242)),
            (216, ParsedOp::LoadLocal(2)),
            (217, ParsedOp::PushStringConst { .. }),
            (218, ParsedOp::StringLocalConstStrictEq { .. }),
            (219, ParsedOp::JumpIfFalse(236)),
            (220, ParsedOp::PushStringConst { .. }),
            (221, ParsedOp::InitLocal(7)),
            (222, ParsedOp::Jump(242)),
            (236, ParsedOp::LoadLocal(2)),
            (237, ParsedOp::InitLocal(7)),
            (242, ParsedOp::LoadLocal(1)),
        ]
    ));
}

#[test]
fn local_ternary_sinks_store_into_arms() {
    let mut parsed = vec![
        (19, ParsedOp::JumpIfFalse(42)),
        (34, ParsedOp::LoadLocal(1)),
        (37, ParsedOp::Jump(45)),
        (42, ParsedOp::LoadLocal(2)),
        (45, ParsedOp::InitLocal(5)),
        (48, ParsedOp::LoadLocal(3)),
    ];

    rewrite_local_ternary_store(&mut parsed);

    assert!(matches!(
        parsed.as_slice(),
        [
            (19, ParsedOp::JumpIfFalse(42)),
            (21, ParsedOp::LoadLocal(1)),
            (22, ParsedOp::InitLocal(5)),
            (23, ParsedOp::Jump(48)),
            (42, ParsedOp::LoadLocal(2)),
            (43, ParsedOp::InitLocal(5)),
            (48, ParsedOp::LoadLocal(3)),
        ]
    ));
}
