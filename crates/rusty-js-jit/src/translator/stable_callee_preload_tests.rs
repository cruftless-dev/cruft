use super::*;

#[test]
fn captured_upvalue_callee_jump_retargets_to_sibling_preload_load() {
    let constants = ConstantsPool::new();
    let locals = vec![
        LocalDescriptor {
            name: "arg0".to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        },
        LocalDescriptor {
            name: "arg1".to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        },
        LocalDescriptor {
            name: "<osr.upvalue.0.alt.callee>".to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        },
    ];
    let mut stable_callee_slots = std::collections::HashSet::new();
    stable_callee_slots.insert(2);
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::Jump);
    encode_i32(&mut bc, 9);
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::Call);
    bc.push(2);
    encode_op(&mut bc, Op::Return);

    let parsed = parse_bytecode_with_stable_callee_preloads(
        &bc,
        &constants,
        &locals,
        &stable_callee_slots,
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
    .expect("captured callee jump should retarget to sibling callee preload load");

    assert!(matches!(
        parsed[0],
        (
            0,
            ParsedOp::StableCalleePreload {
                upvalue_slot: 1,
                local_slot: 2,
            }
        )
    ));
    assert!(
        matches!(parsed[1], (3, ParsedOp::Jump(14))),
        "unexpected parsed vector: {parsed:?}"
    );
    assert!(matches!(
        parsed[2],
        (
            8,
            ParsedOp::StableCalleePreload {
                upvalue_slot: 0,
                local_slot: 2,
            }
        )
    ));
    assert!(matches!(parsed[3], (14, ParsedOp::LoadLocal(2))));
    assert!(matches!(
        parsed[6],
        (
            23,
            ParsedOp::CallDirect {
                arity: 2,
                callee_slot: 2,
            }
        )
    ));
}

#[test]
fn stable_callee_tail_call_survives_poisoned_alternate_suffix() {
    let constants = ConstantsPool::new();
    let locals = (0..13)
        .map(|i| LocalDescriptor {
            name: if i == 11 {
                "<osr.upvalue.1.has.callee>".to_string()
            } else if i == 12 {
                "<osr.upvalue.1.has.object>".to_string()
            } else {
                format!("l{i}")
            },
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        })
        .collect::<Vec<_>>();
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::Jump);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 12);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 12);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 11);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 11);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 2);

    let mut stable_callees = std::collections::HashSet::new();
    stable_callees.insert(11);
    let mut stable_objects = std::collections::HashSet::new();
    stable_objects.insert(12);
    let parsed = parse_bytecode_with_stable_callee_preloads(
        &bc,
        &constants,
        &locals,
        &stable_callees,
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &stable_objects,
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
    .expect("stable callee tail should admit even when alternate suffix stack is poisoned");

    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::CallDirect {
                arity: 2,
                callee_slot: 11
            }
        )),
        "expected stable callee slot 11 to feed CallDirect, got {parsed:?}"
    );
}

#[test]
fn stable_object_upvalue_materialized_callee_feeds_call2_direct() {
    let constants = ConstantsPool::new();
    let locals = (0..13)
        .map(|i| LocalDescriptor {
            name: if i == 11 {
                "<osr.upvalue.1.has.callee>".to_string()
            } else if i == 12 {
                "<osr.upvalue.1.has.object>".to_string()
            } else {
                format!("l{i}")
            },
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        })
        .collect::<Vec<_>>();
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::Jump);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 12);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 12);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 11);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 11);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 2);

    let mut stable_objects = std::collections::HashSet::new();
    stable_objects.insert(12);
    let parsed = parse_bytecode_with_stable_callee_preloads(
        &bc,
        &constants,
        &locals,
        &std::collections::HashSet::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &stable_objects,
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
    .expect("stable object upvalue materialized callee should admit call2");

    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::CallDirect {
                arity: 2,
                callee_slot: 11
            }
        )),
        "expected materialized callee slot 11 to feed CallDirect, got {parsed:?}"
    );
}
