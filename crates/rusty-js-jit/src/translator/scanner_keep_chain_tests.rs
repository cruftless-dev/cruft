use super::*;

#[test]
fn scanner_shebang_helper_predicate_keep_rewrites_to_plain_false_branch() {
    let mut parsed = vec![
        (107, ParsedOp::LoadLocal(0)),
        (110, ParsedOp::PushI32(35)),
        (115, ParsedOp::StrictEq),
        (116, ParsedOp::JumpIfFalseKeep(133)),
        (121, ParsedOp::Pop),
        (
            122,
            ParsedOp::StableObjectUpvaluePreload {
                upvalue_slot: 7,
                local_slot: 210,
            },
        ),
        (128, ParsedOp::LoadLocal(210)),
        (131, ParsedOp::InitLocal(88)),
        (134, ParsedOp::LoadLocal(88)),
        (
            137,
            ParsedOp::StableObjectUpvaluePreload {
                upvalue_slot: 8,
                local_slot: 211,
            },
        ),
        (143, ParsedOp::LoadLocal(211)),
        (146, ParsedOp::LoadLocal(203)),
        (
            149,
            ParsedOp::CallDirectLeaf2 {
                callee_slot: 88,
                leaf: DirectCallLeaf::PredicateObjObj,
            },
        ),
        (151, ParsedOp::JumpIfFalse(204)),
        (156, ParsedOp::Return),
        (204, ParsedOp::PushI32(6)),
        (209, ParsedOp::Return),
    ];

    rewrite_scanner_shebang_helper_predicate_keep(&mut parsed);

    assert!(
        !parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::JumpIfFalseKeep(_))),
        "shebang helper predicate keep should be consumed: {parsed:?}"
    );
    assert!(
        !parsed
            .iter()
            .any(|(pc, op)| *pc == 121 && matches!(op, ParsedOp::Pop)),
        "kept-stack pop should be removed: {parsed:?}"
    );
    assert!(matches!(parsed[3], (116, ParsedOp::JumpIfFalse(204))));
    assert!(matches!(parsed[12], (151, ParsedOp::JumpIfFalse(204))));
}

#[test]
fn scanner_shebang_helper_call_alignment_restores_callee_after_string_preload() {
    let mut parsed = vec![
        (107, ParsedOp::LoadLocal(0)),
        (110, ParsedOp::PushI32(35)),
        (115, ParsedOp::StrictEq),
        (116, ParsedOp::JumpIfFalse(204)),
        (
            122,
            ParsedOp::StableObjectUpvaluePreload {
                upvalue_slot: 7,
                local_slot: 210,
            },
        ),
        (128, ParsedOp::LoadLocal(210)),
        (131, ParsedOp::InitLocal(88)),
        (134, ParsedOp::LoadLocal(88)),
        (137, ParsedOp::LoadLocal(211)),
        (143, ParsedOp::LoadLocal(211)),
        (146, ParsedOp::LoadLocal(203)),
        (
            149,
            ParsedOp::CallDirect {
                arity: 2,
                callee_slot: 211,
            },
        ),
        (151, ParsedOp::JumpIfFalse(204)),
        (156, ParsedOp::Return),
    ];

    rewrite_scanner_shebang_helper_call_alignment(&mut parsed);

    assert!(
        !matches!(parsed[8], (137, ParsedOp::LoadLocal(211))),
        "duplicate stable string preload load should be removed: {parsed:?}"
    );
    assert!(matches!(
        parsed[10],
        (
            149,
            ParsedOp::CallDirect {
                arity: 2,
                callee_slot: 88
            }
        )
    ));
}

#[test]
fn scanner_crlf_predicate_keep_chain_rewrites_to_plain_false_branches() {
    let mut parsed = vec![
        (1211, ParsedOp::LoadLocal(0)),
        (1214, ParsedOp::PushI32(13)),
        (1219, ParsedOp::StrictEq),
        (1220, ParsedOp::JumpIfFalseKeep(1239)),
        (1225, ParsedOp::Pop),
        (1226, ParsedOp::LoadLocal(203)),
        (1229, ParsedOp::PushI32(1)),
        (1234, ParsedOp::Add),
        (1235, ParsedOp::LoadLocal(207)),
        (1238, ParsedOp::Lt),
        (1239, ParsedOp::JumpIfFalseKeep(1239)),
        (1244, ParsedOp::Pop),
        (
            1245,
            ParsedOp::StableCalleePreload {
                upvalue_slot: 11,
                local_slot: 213,
            },
        ),
        (1251, ParsedOp::LoadLocal(213)),
        (1257, ParsedOp::LoadLocal(90)),
        (1260, ParsedOp::LoadLocal(203)),
        (1263, ParsedOp::PushI32(1)),
        (1268, ParsedOp::Add),
        (
            1269,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 213,
            },
        ),
        (1271, ParsedOp::PushI32(10)),
        (1276, ParsedOp::StrictEq),
        (1277, ParsedOp::JumpIfFalse(1301)),
        (1282, ParsedOp::Return),
        (1301, ParsedOp::ReturnUndef),
    ];

    rewrite_scanner_crlf_predicate_keep_chain(&mut parsed);

    assert!(
        !parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::JumpIfFalseKeep(_))),
        "CRLF predicate keeps should be consumed: {parsed:?}"
    );
    assert!(
        !parsed
            .iter()
            .any(|(pc, op)| { matches!((*pc, op), (1225, ParsedOp::Pop) | (1244, ParsedOp::Pop)) }),
        "kept-stack pops should be removed: {parsed:?}"
    );
    assert!(matches!(parsed[3], (1220, ParsedOp::JumpIfFalse(1301))));
    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (1239, ParsedOp::JumpIfFalse(1301)))));
}

#[test]
fn scanner_whitespace_predicate_keep_rewrites_to_plain_false_branch() {
    let mut parsed = vec![
        (1375, ParsedOp::LoadLocal(203)),
        (1378, ParsedOp::LoadLocal(207)),
        (1381, ParsedOp::Lt),
        (1382, ParsedOp::JumpIfFalseKeep(1401)),
        (1387, ParsedOp::Pop),
        (
            1388,
            ParsedOp::StableObjectUpvaluePreload {
                upvalue_slot: 12,
                local_slot: 214,
            },
        ),
        (1394, ParsedOp::LoadLocal(214)),
        (1397, ParsedOp::InitLocal(91)),
        (1400, ParsedOp::LoadLocal(91)),
        (
            1403,
            ParsedOp::StableCalleePreload {
                upvalue_slot: 11,
                local_slot: 213,
            },
        ),
        (1409, ParsedOp::LoadLocal(213)),
        (1412, ParsedOp::LoadLocal(203)),
        (
            1415,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 213,
            },
        ),
        (
            1417,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 91,
            },
        ),
        (1419, ParsedOp::JumpIfFalse(1451)),
        (1424, ParsedOp::Return),
        (1451, ParsedOp::ReturnUndef),
    ];

    rewrite_scanner_whitespace_predicate_keep(&mut parsed);

    assert!(
        !parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::JumpIfFalseKeep(_))),
        "whitespace predicate keep should be consumed: {parsed:?}"
    );
    assert!(
        !parsed
            .iter()
            .any(|(pc, op)| *pc == 1387 && matches!(op, ParsedOp::Pop)),
        "kept-stack pop should be removed: {parsed:?}"
    );
    assert!(matches!(parsed[3], (1382, ParsedOp::JumpIfFalse(1451))));
}

#[test]
fn scanner_boolean_tokenflags_keep_chain_rewrites_to_plain_false_branches() {
    let mut parsed = vec![
        (2199, ParsedOp::LoadLocal(217)),
        (2202, ParsedOp::JumpIfFalseKeep(2223)),
        (2207, ParsedOp::Pop),
        (2208, ParsedOp::LoadLocal(205)),
        (2211, ParsedOp::PushI32(32768)),
        (2216, ParsedOp::BitAnd),
        (2217, ParsedOp::PushI32(0)),
        (2222, ParsedOp::StrictEq),
        (2223, ParsedOp::JumpIfFalseKeep(2223)),
        (2228, ParsedOp::Pop),
        (2229, ParsedOp::LoadLocal(205)),
        (2232, ParsedOp::PushI32(1)),
        (2237, ParsedOp::BitAnd),
        (2238, ParsedOp::JumpIfFalse(2262)),
        (2243, ParsedOp::Return),
        (2262, ParsedOp::ReturnUndef),
    ];

    rewrite_scanner_boolean_tokenflags_keep_chain(&mut parsed);

    assert!(
        !parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::JumpIfFalseKeep(_))),
        "boolean tokenFlags keeps should be consumed: {parsed:?}"
    );
    assert!(
        !parsed
            .iter()
            .any(|(pc, op)| { matches!((*pc, op), (2207, ParsedOp::Pop) | (2228, ParsedOp::Pop)) }),
        "kept-stack pops should be removed: {parsed:?}"
    );
    assert!(matches!(parsed[1], (2202, ParsedOp::JumpIfFalse(2262))));
    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (2223, ParsedOp::JumpIfFalse(2262)))));
}

#[test]
fn scanner_affine_helper_const_keep_chain_rewrites_to_plain_false_branch() {
    let mut parsed = vec![
        (2658, ParsedOp::LoadLocal(213)),
        (2661, ParsedOp::InitLocal(111)),
        (2664, ParsedOp::LoadLocal(111)),
        (2667, ParsedOp::LoadLocal(203)),
        (2670, ParsedOp::PushI32(1)),
        (2675, ParsedOp::Add),
        (
            2676,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 111,
            },
        ),
        (2678, ParsedOp::PushI32(46)),
        (2683, ParsedOp::StrictEq),
        (2684, ParsedOp::JumpIfFalseKeep(2710)),
        (2689, ParsedOp::Pop),
        (2690, ParsedOp::LoadLocal(213)),
        (2693, ParsedOp::InitLocal(112)),
        (2696, ParsedOp::LoadLocal(112)),
        (2699, ParsedOp::LoadLocal(203)),
        (2702, ParsedOp::PushI32(2)),
        (2707, ParsedOp::Add),
        (
            2708,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 112,
            },
        ),
        (2710, ParsedOp::PushI32(46)),
        (2715, ParsedOp::StrictEq),
        (2716, ParsedOp::JumpIfFalse(2745)),
        (2721, ParsedOp::Return),
        (2745, ParsedOp::ReturnUndef),
    ];

    rewrite_scanner_affine_helper_const_keep_chain(&mut parsed);

    assert!(
        !parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::JumpIfFalseKeep(_))),
        "affine helper const keep should be consumed: {parsed:?}"
    );
    assert!(
        !parsed
            .iter()
            .any(|(pc, op)| *pc == 2689 && matches!(op, ParsedOp::Pop)),
        "kept-stack pop should be removed: {parsed:?}"
    );
    assert!(matches!(parsed[9], (2684, ParsedOp::JumpIfFalse(2745))));
    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (2716, ParsedOp::JumpIfFalse(2745)))));
}
