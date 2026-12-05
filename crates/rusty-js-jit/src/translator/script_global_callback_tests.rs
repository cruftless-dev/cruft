use super::*;

#[test]
fn siper3_parses_script_global_var_aliases_as_local_osr_ops() {
    let mut constants = ConstantsPool::new();
    let x_idx = constants.intern(Constant::String("x".to_string()));
    let locals = vec![LocalDescriptor {
        name: "x".to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: true,
        pure_local_no_mirror: false,
    }];
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadGlobal);
    encode_u16(&mut bc, x_idx);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::StoreGlobal);
    encode_u16(&mut bc, x_idx);
    encode_op(&mut bc, Op::ReturnUndef);

    let parsed = parse_bytecode(&bc, &constants, &locals)
        .expect("script-global var alias should parse as local OSR ops");
    assert!(matches!(parsed[0].1, ParsedOp::LoadLocal(0)));
    assert!(matches!(
        parsed[3].1,
        ParsedOp::StoreScriptGlobalVar {
            slot: 0,
            name_idx
        } if name_idx == x_idx
    ));
}

#[test]
fn destructuring_iter_open_global_refusal_routes_to_iterator_step_boundary() {
    let mut constants = ConstantsPool::new();
    let helper_idx = constants.intern(Constant::String("__destr_iter_open".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadGlobal);
    encode_u16(&mut bc, helper_idx);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Return);

    let err = parse_bytecode(&bc, &constants, &[]).expect_err(
        "destructuring helper globals must stay refused until the iterator-step boundary is derived",
    );
    assert!(
        err.contains("P-LEJIT-NEUTRAL-KNUCLEOTIDE-DESTRUCTURING-ITERATOR-STEP-BOUNDARY-2026-10-01"),
        "unexpected destructuring helper refusal: {err}"
    );
}

#[test]
fn script_global_bind_pure_local_decl_parses_as_nop() {
    let mut constants = ConstantsPool::new();
    let helper_idx = constants.intern(Constant::String("__script_var_global_bind".to_string()));
    let x_idx = constants.intern(Constant::String("x".to_string()));
    let locals = vec![LocalDescriptor {
        name: "x".to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: true,
        pure_local_no_mirror: true,
    }];
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadGlobal);
    encode_u16(&mut bc, helper_idx);
    encode_op(&mut bc, Op::PushConst);
    encode_u16(&mut bc, x_idx);
    encode_op(&mut bc, Op::PushUndef);
    encode_op(&mut bc, Op::PushFalse);
    encode_op(&mut bc, Op::PushFalse);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 4);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::Return);

    let parsed = parse_bytecode(&bc, &constants, &locals)
        .expect("pure-local script var declaration bind should parse as nop");
    assert!(matches!(parsed[0].1, ParsedOp::ResetLocalCellNop));
    assert!(matches!(parsed[1].1, ParsedOp::PushI32(1)));
}

#[test]
fn script_global_bind_pure_local_value_mirror_parses_as_nop() {
    let mut constants = ConstantsPool::new();
    let helper_idx = constants.intern(Constant::String("__script_var_global_bind".to_string()));
    let x_idx = constants.intern(Constant::String("x".to_string()));
    let locals = vec![LocalDescriptor {
        name: "x".to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: true,
        pure_local_no_mirror: true,
    }];
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadGlobal);
    encode_u16(&mut bc, helper_idx);
    encode_op(&mut bc, Op::PushConst);
    encode_u16(&mut bc, x_idx);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::PushFalse);
    encode_op(&mut bc, Op::PushTrue);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 4);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Return);

    let parsed = parse_bytecode(&bc, &constants, &locals)
        .expect("pure-local script var value mirror should parse as nop");
    assert!(matches!(parsed[0].1, ParsedOp::ResetLocalCellNop));
    assert!(matches!(parsed[1].1, ParsedOp::LoadLocal(0)));
}

#[test]
fn siper3_storeglobal_var_alias_updates_local_osr_slot() {
    let mut constants = ConstantsPool::new();
    let x_idx = constants.intern(Constant::String("x".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadGlobal);
    encode_u16(&mut bc, x_idx);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::StoreGlobal);
    encode_u16(&mut bc, x_idx);
    encode_op(&mut bc, Op::ReturnUndef);

    let mut proto = osr_proto_with_locals(bc, 1);
    proto.constants = constants;
    proto.locals[0] = LocalDescriptor {
        name: "x".to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: true,
        pure_local_no_mirror: false,
    };
    let jit = compile_function_osr(&proto)
        .expect("script-global var alias StoreGlobal should be OSR-eligible");

    let mut locals = [41.0_f64];
    let result = jit.func.call_osr(locals.as_mut_ptr());
    assert_eq!(result, 0.0);
    assert_eq!(locals[0], 42.0);
}

#[test]
fn setimmediate_inline_arrow_routes_to_closure_cell_abi() {
    let mut constants = ConstantsPool::new();
    let set_immediate_idx = constants.intern(Constant::String("setImmediate".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadGlobal);
    encode_u16(&mut bc, set_immediate_idx);
    encode_op(&mut bc, Op::MakeArrow);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::CaptureLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::CaptureUpvalue);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::CaptureLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::ReturnUndef);

    let err = parse_bytecode(&bc, &constants, &[])
        .expect_err("deferred callback suffix must route before generic global alias error");
    assert!(
        err.contains(
            "setImmediate deferred callback suffix requires entry closure/cell materialization ABI"
        ),
        "unexpected error: {err}"
    );
    assert!(
        err.contains("handoff=pre-suffix resume_pc=0 operand_stack=empty"),
        "missing pre-suffix handoff contract in error: {err}"
    );
    assert!(
        err.contains("prior_side_effects=committed_state_write"),
        "missing committed side-effect contract in error: {err}"
    );
    assert!(
        err.contains("next_receiver=P-LEJIT-ENTRY-CLOSURE-CELL-FRAME-SNAPSHOT-CONTRACT"),
        "missing routed frame snapshot receiver in error: {err}"
    );
}

#[test]
fn synchronous_array_callback_arrow_routes_to_materialization_boundary() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::MakeArrow);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Return);

    let constants = ConstantsPool::new();
    let err = parse_bytecode(&bc, &constants, &[])
        .expect_err("synchronous callback arrow must not fall into generic unsupported op");
    assert!(
            err.contains("MakeArrow at pc=0: OSR region crosses synchronous arrow closure materialization constant=0"),
            "unexpected error: {err}"
        );
    assert!(
            err.contains(
                "next_receiver=P-LEJIT-ARROW-CLOSURE-MATERIALIZATION-BOUNDARY-NEUTRAL-ARRAY-TRANSFORM-2026-08-29"
            ),
            "missing routed neutral array-transform arrow receiver in error: {err}"
        );
}

#[test]
fn siper3_erases_script_global_bind_helper_for_matching_alias() {
    let mut constants = ConstantsPool::new();
    let helper_idx = constants.intern(Constant::String("__script_var_global_bind".to_string()));
    let x_idx = constants.intern(Constant::String("x".to_string()));
    let locals = vec![LocalDescriptor {
        name: "x".to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: true,
        pure_local_no_mirror: false,
    }];
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadGlobal);
    encode_u16(&mut bc, helper_idx);
    encode_op(&mut bc, Op::PushConst);
    encode_u16(&mut bc, x_idx);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::PushFalse);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 3);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::ReturnUndef);

    let parsed = parse_bytecode(&bc, &constants, &locals)
        .expect("compiler-generated script-var mirror helper should erase");
    assert!(matches!(parsed[0].1, ParsedOp::ResetLocalCellNop));
    assert!(matches!(parsed[1].1, ParsedOp::ReturnUndef));
}
