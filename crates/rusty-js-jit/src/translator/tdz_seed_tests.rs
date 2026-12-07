use super::*;

#[test]
fn r166_tdz_seed_strip_admits_proved_initlocal() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::PushTDZ);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 7);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Return);

    let mut proto = empty_proto(bc, 0);
    proto.locals.push(LocalDescriptor {
        name: "x".to_string(),
        kind: rusty_js_ast::VariableKind::Let,
        depth: 0,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: false,
    });
    let jit = compile_function(&proto).expect("proved TDZ seed strip should compile");
    assert_eq!(jit.func.call0(), 7.0);
}

#[test]
fn r226_tdz_seed_strip_admits_direct_initlocal_seed() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::PushTDZ);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 7);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Return);

    let mut proto = empty_proto(bc, 0);
    proto.locals.push(LocalDescriptor {
        name: "x".to_string(),
        kind: rusty_js_ast::VariableKind::Let,
        depth: 0,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: false,
    });
    let jit = compile_function(&proto).expect("direct InitLocal TDZ seed should compile");
    assert_eq!(jit.func.call0(), 7.0);
}

#[test]
fn dead_tdz_undefined_numeric_prologue_rewrite_requires_the_full_same_slot_shape() {
    let mut parsed = vec![
        (0, ParsedOp::TdzSeedLocal(1)),
        (4, ParsedOp::PushUndefined),
        (5, ParsedOp::InitLocal(1)),
        (8, ParsedOp::PushI32(0)),
        (13, ParsedOp::Dup),
        (14, ParsedOp::StoreLocal(1)),
        (17, ParsedOp::Pop),
    ];

    rewrite_dead_tdz_undefined_numeric_prologue(&mut parsed);

    assert!(matches!(parsed[1].1, ParsedOp::PushI32(0)));
    assert!(matches!(parsed[2].1, ParsedOp::InitLocal(1)));
    assert!(matches!(parsed[3].1, ParsedOp::PushI32(0)));
    assert!(matches!(parsed[5].1, ParsedOp::StoreLocal(1)));
}

#[test]
fn scanner_tdz_seed_strip_admits_terminal_arm_before_fallthrough_init() {
    let parsed = vec![
        (30, ParsedOp::TdzSeedLocal(0)),
        (34, ParsedOp::LoadLocal(203)),
        (55, ParsedOp::JumpIfFalse(70)),
        (60, ParsedOp::PushI32(1)),
        (69, ParsedOp::Return),
        (70, ParsedOp::LoadLocal(209)),
        (90, ParsedOp::InitLocal(0)),
        (107, ParsedOp::LoadLocal(0)),
        (116, ParsedOp::JumpIfFalse(125)),
        (125, ParsedOp::ReturnUndef),
    ];
    validate_tdz_seed_strips(&parsed).expect(
        "terminal pre-init arm exits; fallthrough arm initializes before first TDZ-slot read",
    );
}

#[test]
fn scanner_tdz_seed_strip_admits_stable_numeric_preload_init() {
    let parsed = vec![
        (3021, ParsedOp::TdzSeedLocal(39)),
        (
            3098,
            ParsedOp::StableNumericUpvaluePreload {
                upvalue_slot: 3,
                local_slot: 39,
            },
        ),
        (3104, ParsedOp::LoadLocal(203)),
        (3110, ParsedOp::Lt),
        (3253, ParsedOp::StoreLocal(39)),
    ];
    validate_tdz_seed_strips(&parsed)
        .expect("stable numeric upvalue preload is the generated local's concrete initialization");
}

#[test]
fn sliced_prefix_tdz_seed_strip_admits_dead_seed_before_exit() {
    let parsed = vec![
        (34, ParsedOp::TdzSeedLocal(14)),
        (65, ParsedOp::LoadLocal(16)),
        (75, ParsedOp::JumpIfFalse(133)),
        (128, ParsedOp::Jump(65)),
        (133, ParsedOp::ReturnUndef),
    ];
    validate_tdz_seed_strips(&parsed)
        .expect("dead TDZ seed is unobservable in a generated prefix slice");
}

#[test]
fn r166_tdz_seed_strip_rejects_read_before_initlocal() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::PushTDZ);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Return);

    let mut proto = empty_proto(bc, 0);
    proto.locals.push(LocalDescriptor {
        name: "x".to_string(),
        kind: rusty_js_ast::VariableKind::Let,
        depth: 0,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: false,
    });
    let err = compile_function(&proto).expect_err("TDZ read before init must reject");
    assert!(
        err.contains("read before InitLocal"),
        "unexpected error: {err}"
    );
}
