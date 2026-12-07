use super::*;
use rusty_js_bytecode::compile_module;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

static PARAMETERIZED_STRING_ENTRY_SEEN_BITS: AtomicU64 = AtomicU64::new(0);
static PARAMETERIZED_STRING_ENTRY_HELPER_CALLS: AtomicUsize = AtomicUsize::new(0);

extern "C" fn parameterized_string_entry_strict_eq_probe(value: f64, _ptr: i64, _len: i64) -> f64 {
    PARAMETERIZED_STRING_ENTRY_SEEN_BITS.store(value.to_bits(), Ordering::SeqCst);
    PARAMETERIZED_STRING_ENTRY_HELPER_CALLS.fetch_add(1, Ordering::SeqCst);
    (value.to_bits() == 0xfff2_0000_0000_0042) as u8 as f64
}

#[test]
fn dcosr_ext2_parses_direct_local_call_with_expression_arg() {
    let constants = ConstantsPool::new();
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 31);
    encode_op(&mut bc, Op::BitAnd);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 6);
    encode_op(&mut bc, Op::Return);

    let parsed = parse_bytecode(&bc, &constants, &[]).expect("direct-local Call should parse");
    assert!(
        parsed.iter().any(|(_, op)| {
            matches!(
                op,
                ParsedOp::CallDirect {
                    arity: 1,
                    callee_slot: 2
                }
            )
        }),
        "expected direct-local Call to become CallDirect, got {parsed:?}"
    );
}

#[test]
fn direct_callee_origin_survives_short_circuit_keep_fallthrough() {
    let constants = ConstantsPool::new();
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 65);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::StrictEq);
    encode_op(&mut bc, Op::JumpIfFalseKeep);
    encode_i32(&mut bc, 18);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 65);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 2);
    encode_op(&mut bc, Op::Return);
    encode_op(&mut bc, Op::ReturnUndef);

    let parsed = parse_bytecode(&bc, &constants, &[]).expect("short-circuit call should parse");
    assert!(
        parsed.iter().any(|(_, op)| {
            matches!(
                op,
                ParsedOp::CallDirect {
                    arity: 2,
                    callee_slot: 2
                }
            )
        }),
        "expected short-circuit helper call to become CallDirect, got {parsed:?}"
    );
}

#[test]
fn entry_return_projection_classifies_boolean_literal_return() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::PushFalse);
    encode_op(&mut bc, Op::Return);

    let proto = empty_proto(bc, 0);
    assert_eq!(
        entry_return_projection_kind(&proto),
        EntryReturnProjectionKind::BooleanLiteral
    );
    assert!(
        predicate_leaf_result_abi_candidate(&proto),
        "zero-arg boolean helpers use the same internal predicate carrier"
    );
    let err = compile_function(&proto)
        .expect_err("observable boolean return must not enter f64 entry ABI");
    assert!(
        err.contains("predicate-result ABI"),
        "unexpected error: {err}"
    );
}

#[test]
fn predicate_leaf_result_abi_candidate_admits_arity1_and_arity2_boolean_return() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::StrictEq);
    encode_op(&mut bc, Op::JumpIfFalse);
    encode_i32(&mut bc, 2);
    encode_op(&mut bc, Op::PushFalse);
    encode_op(&mut bc, Op::Return);
    encode_op(&mut bc, Op::PushTrue);
    encode_op(&mut bc, Op::Return);

    let proto = empty_proto(bc, 2);
    assert_eq!(
        entry_return_projection_kind(&proto),
        EntryReturnProjectionKind::BooleanLiteral
    );
    assert!(predicate_leaf_result_abi_candidate(&proto));

    let mut arity1 = proto.clone();
    arity1.params = 1;
    assert!(
        predicate_leaf_result_abi_candidate(&arity1),
        "single-argument parser predicates such as eat(code) use the same internal boolean carrier"
    );
}

#[test]
fn pure_primitive_boolean_predicate_effect_candidate_admits_parameter_equality() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 10);
    encode_op(&mut bc, Op::StrictEq);
    encode_op(&mut bc, Op::JumpIfFalse);
    encode_i32(&mut bc, 2);
    encode_op(&mut bc, Op::PushTrue);
    encode_op(&mut bc, Op::Return);
    encode_op(&mut bc, Op::PushFalse);
    encode_op(&mut bc, Op::Return);

    let proto = empty_proto(bc, 1);
    assert!(
        pure_primitive_boolean_predicate_effect_candidate(&proto),
        "parameter-only strict-equality predicates carry no write/call/coercion effect"
    );
}

#[test]
fn pure_primitive_boolean_predicate_effect_candidate_rejects_effectful_or_dynamic_ops() {
    let mut property_write = Vec::new();
    encode_op(&mut property_write, Op::PushTrue);
    encode_op(&mut property_write, Op::PushI32);
    encode_i32(&mut property_write, 1);
    encode_op(&mut property_write, Op::SetProp);
    encode_u16(&mut property_write, 0);
    encode_op(&mut property_write, Op::PushTrue);
    encode_op(&mut property_write, Op::Return);
    let property_write = empty_proto(property_write, 1);
    assert!(
        !pure_primitive_boolean_predicate_effect_candidate(&property_write),
        "property writes cannot share a pure predicate effect fact"
    );

    let mut dynamic_call = Vec::new();
    encode_op(&mut dynamic_call, Op::LoadLocal);
    encode_u16(&mut dynamic_call, 0);
    encode_op(&mut dynamic_call, Op::Call);
    encode_u8(&mut dynamic_call, 0);
    encode_op(&mut dynamic_call, Op::PushTrue);
    encode_op(&mut dynamic_call, Op::Return);
    let dynamic_call = empty_proto(dynamic_call, 1);
    assert!(
        !pure_primitive_boolean_predicate_effect_candidate(&dynamic_call),
        "calls need a separately proven callee effect contract"
    );

    let mut dynamic_this = Vec::new();
    encode_op(&mut dynamic_this, Op::PushThis);
    encode_op(&mut dynamic_this, Op::Pop);
    encode_op(&mut dynamic_this, Op::PushTrue);
    encode_op(&mut dynamic_this, Op::Return);
    let dynamic_this = empty_proto(dynamic_this, 0);
    assert!(
        !pure_primitive_boolean_predicate_effect_candidate(&dynamic_this),
        "dynamic this is ambient state, not a primitive predicate input"
    );
}

#[test]
fn predicate_leaf_result_abi_rejects_call_bearing_boolean_return() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 2);
    encode_op(&mut bc, Op::JumpIfFalse);
    encode_i32(&mut bc, 2);
    encode_op(&mut bc, Op::PushTrue);
    encode_op(&mut bc, Op::Return);
    encode_op(&mut bc, Op::PushFalse);
    encode_op(&mut bc, Op::Return);

    let proto = empty_proto(bc, 2);
    assert_eq!(
        entry_return_projection_kind(&proto),
        EntryReturnProjectionKind::BooleanLiteral
    );
    assert!(
        !predicate_leaf_result_abi_candidate(&proto),
        "nested calls need an explicit continuation before entering the predicate leaf ABI"
    );
    assert!(
        predicate_call_bearing_result_abi_candidate(&proto),
        "call-bearing boolean predicates route through the explicit continuation ABI"
    );
    assert!(predicate_result_abi_candidate(&proto));
    let err = compile_function_predicate_leaf_result_abi(&proto)
        .expect_err("call-bearing predicates must stay on the ordinary call path");
    assert!(
        err.contains("arity-0/1/2 boolean-expression return candidate"),
        "unexpected predicate ABI error: {err}"
    );
    compile_function_predicate_call_bearing_result_abi(&proto)
        .expect_err("synthetic call-bearing predicate still needs a direct callee preload");
}

#[test]
fn predicate_call_bearing_result_abi_refuses_dynamic_method_result_comparison() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::Ge);
    encode_op(&mut bc, Op::Return);

    let proto = empty_proto(bc, 2);
    assert_eq!(
        entry_return_projection_kind(&proto),
        EntryReturnProjectionKind::BooleanLiteral
    );
    assert!(predicate_leaf_result_abi_has_runtime_call(&proto));
    assert!(predicate_call_bearing_result_abi_has_unproven_method_result(&proto));
    assert!(
        !predicate_call_bearing_result_abi_candidate(&proto),
        "a dynamic method result needs a published Number-domain fact before predicate ABI admission"
    );
    assert!(
        !predicate_result_abi_candidate(&proto),
        "the combined predicate ABI must fail closed for the unproven method result"
    );
}

#[test]
fn predicate_leaf_result_abi_compiles_internal_boolean_literals() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::PushTrue);
    encode_op(&mut bc, Op::Return);

    let proto = empty_proto(bc, 2);
    let escaped_err = compile_function(&proto)
        .expect_err("ordinary entry must not expose boolean literals as numeric f64");
    assert!(
        escaped_err.contains("predicate-result ABI"),
        "unexpected ordinary entry error: {escaped_err}"
    );

    let jit = compile_function_predicate_leaf_result_abi(&proto)
        .expect("predicate leaf ABI should compile the internal boolean channel");
    assert_eq!(jit.func.call2(7.0, 7.0), 1.0);

    let mut bc = Vec::new();
    encode_op(&mut bc, Op::PushFalse);
    encode_op(&mut bc, Op::Return);
    let proto = empty_proto(bc, 2);
    let jit = compile_function_predicate_leaf_result_abi(&proto)
        .expect("predicate leaf ABI should compile false literals too");
    assert_eq!(jit.func.call2(7.0, 9.0), 0.0);
}

#[test]
fn predicate_relational_op_helper_consumes_stable_object_domain_admission() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::Gt);
    encode_op(&mut bc, Op::Return);

    let mut proto = empty_proto(bc, 1);
    proto.locals.push(LocalDescriptor {
        name: "obj".to_string(),
        kind: rusty_js_ast::VariableKind::Let,
        depth: 0,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: false,
    });
    let object_preload = StableObjectUpvaluePreloadSpec {
        upvalue_slot: Some(0),
        local_slot: 1,
        object_payload: 7,
        numeric_return_arity: None,
        object_return_nonnull_guard_factory: false,
        object_arg_param_mask: 0,
        object_mutation_arg_param_mask: 0,
    };
    let jit = compile_function_predicate_result_abi_with_stable_preloads_object_and_string(
        &proto,
        &[],
        &[],
        &[],
        &[object_preload],
        &[],
        &[],
    )
    .expect("stable object/local Gt predicate should compile through relational helper");
    assert_eq!(jit.helper_coercion_relational_op_emit_count, 1);
}

#[test]
fn predicate_result_abi_derives_num_obj_leaf_from_object_upvalue_preload() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 65);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 2);
    encode_op(&mut bc, Op::Return);

    let mut proto = empty_proto(bc, 2);
    proto.locals.push(LocalDescriptor {
        name: "helper".to_string(),
        kind: rusty_js_ast::VariableKind::Let,
        depth: 0,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: false,
    });
    let object_preload = StableObjectUpvaluePreloadSpec {
        upvalue_slot: Some(0),
        local_slot: 1,
        object_payload: 7,
        numeric_return_arity: None,
        object_return_nonnull_guard_factory: false,
        object_arg_param_mask: 0b10,
        object_mutation_arg_param_mask: 0,
    };

    compile_function_predicate_result_abi_with_stable_preloads_object_and_string(
        &proto,
        &[],
        &[],
        &[],
        &[object_preload],
        &[],
        &[],
    )
    .expect("num/object predicate upvalue preload should synthesize a direct leaf certificate");
}

#[test]
fn predicate_leaf_result_abi_compiles_boolean_expression_returns() {
    let src = r#"
        function sameValueLike(a, b) {
            if (a === b) { return a !== 0 || 1 / a === 1 / b; }
            return a !== a && b !== b;
        }
    "#;
    let module = compile_module(src).expect("compile SameValue-shaped predicate");
    let proto = module
        .constants
        .entries()
        .iter()
        .find_map(|constant| match constant {
            Constant::Function(proto) if proto.display_name == "sameValueLike" => {
                Some(proto.clone())
            }
            _ => None,
        })
        .expect("find sameValueLike proto");

    assert_eq!(
        entry_return_projection_kind(&proto),
        EntryReturnProjectionKind::BooleanLiteral
    );
    assert!(predicate_leaf_result_abi_candidate(&proto));
    let jit = compile_function_predicate_leaf_result_abi(&proto)
        .expect("SameValue-shaped boolean expression returns should compile");
    assert_eq!(jit.func.call2(7.0, 7.0), 1.0);
    assert_eq!(jit.func.call2(7.0, 8.0), 0.0);
    assert_eq!(jit.func.call2(f64::NAN, f64::NAN), 1.0);
}

#[test]
fn predicate_leaf_result_abi_normalizes_short_circuit_join_payload() {
    let src = r#"
        function isDigit(code) {
            return code >= 48 && code <= 57
        }
    "#;
    let module = compile_module(src).expect("compile digit predicate");
    let proto = module
        .constants
        .entries()
        .iter()
        .find_map(|constant| match constant {
            Constant::Function(proto) if proto.display_name == "isDigit" => Some(proto.clone()),
            _ => None,
        })
        .expect("find isDigit proto");

    assert!(predicate_leaf_result_abi_candidate(&proto));
    let jit = compile_function_predicate_leaf_result_abi(&proto)
        .expect("short-circuit predicate join should keep f64 block params");
    assert_eq!(jit.func.call1(47.0), 0.0);
    assert_eq!(jit.func.call1(48.0), 1.0);
    assert_eq!(jit.func.call1(57.0), 1.0);
    assert_eq!(jit.func.call1(58.0), 0.0);
}

#[test]
fn predicate_result_abi_compiles_numeric_equality_predicate_without_mixed_domain() {
    let src = r#"
        function isNewline(code) {
            return code === 10
        }
    "#;
    let module = compile_module(src).expect("compile numeric equality predicate");
    let proto = module
        .constants
        .entries()
        .iter()
        .find_map(|constant| match constant {
            Constant::Function(proto) if proto.display_name == "isNewline" => Some(proto.clone()),
            _ => None,
        })
        .expect("find isNewline proto");

    assert!(predicate_result_abi_candidate(&proto));
    let jit = compile_function_predicate_result_abi_with_stable_preloads_object_and_string(
        &proto,
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
    )
    .expect("pure numeric predicate-result ABI should not require a mixed-domain slot map");

    assert!(
        !jit.mixed_domain_osr,
        "empty-slot pure numeric predicates must stay on the scalar predicate ABI"
    );
    assert_eq!(jit.func.call1(10.0), 1.0);
    assert_eq!(jit.func.call1(65.0), 0.0);
}

#[test]
fn predicate_result_abi_compiles_line_break_truekeep_chain_payload() {
    let src = r#"
        function isLineBreak(code) {
            return code === 10 || code === 13 || code === 8232 || code === 8233
        }
    "#;
    let module = compile_module(src).expect("compile line-break predicate");
    let proto = module
        .constants
        .entries()
        .iter()
        .find_map(|constant| match constant {
            Constant::Function(proto) if proto.display_name == "isLineBreak" => Some(proto.clone()),
            _ => None,
        })
        .expect("find isLineBreak proto");

    assert!(predicate_result_abi_candidate(&proto));
    let jit = compile_function_predicate_result_abi_with_stable_preloads_object_and_string(
        &proto,
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
    )
    .expect("line-break OR-chain predicate should compile without kept-stack payload leakage");

    assert!(
        !jit.mixed_domain_osr,
        "line-break predicate has no mixed-domain facts to materialize"
    );
    assert_eq!(jit.func.call1(10.0), 1.0);
    assert_eq!(jit.func.call1(13.0), 1.0);
    assert_eq!(jit.func.call1(8232.0), 1.0);
    assert_eq!(jit.func.call1(8233.0), 1.0);
    assert_eq!(jit.func.call1(65.0), 0.0);
}

#[test]
fn predicate_leaf_result_abi_compiles_early_return_ladder() {
    let src = r#"
        function isIdentifierStart(code, astral) {
            if (code < 65) { return code === 36 }
            if (code < 91) { return true }
            if (code < 97) { return code === 95 }
            if (code < 123) { return true }
            return false
        }
    "#;
    let module = compile_module(src).expect("compile Acorn-shaped predicate");
    let proto = module
        .constants
        .entries()
        .iter()
        .find_map(|constant| match constant {
            Constant::Function(proto) if proto.display_name == "isIdentifierStart" => {
                Some(proto.clone())
            }
            _ => None,
        })
        .expect("find isIdentifierStart proto");

    assert!(predicate_leaf_result_abi_candidate(&proto));
    let jit = compile_function_predicate_leaf_result_abi(&proto)
        .expect("early-return boolean predicate ladder should compile");
    assert_eq!(jit.func.call2(105.0, 1.0), 1.0);
    assert_eq!(jit.func.call2(35.0, 1.0), 0.0);
    assert_eq!(jit.func.call2(36.0, 1.0), 1.0);
    assert_eq!(jit.func.call2(200.0, 1.0), 0.0);
}

#[test]
fn predicate_leaf_result_abi_admits_undefined_compare_domain() {
    let mut constants = ConstantsPool::new();
    let undef_idx = constants.intern(Constant::String("undefined".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadGlobal);
    encode_u16(&mut bc, undef_idx);
    encode_op(&mut bc, Op::StrictEq);
    encode_op(&mut bc, Op::JumpIfFalse);
    encode_i32(&mut bc, 2);
    encode_op(&mut bc, Op::PushFalse);
    encode_op(&mut bc, Op::Return);
    encode_op(&mut bc, Op::PushTrue);
    encode_op(&mut bc, Op::Return);

    let mut proto = empty_proto(bc, 2);
    proto.constants = constants;
    let escaped_err = compile_function(&proto)
        .expect_err("ordinary entry must not expose boolean literals as numeric f64");
    assert!(
        escaped_err.contains("predicate-result ABI"),
        "unexpected ordinary entry error: {escaped_err}"
    );

    let jit = compile_function_predicate_leaf_result_abi(&proto)
        .expect("predicate leaf ABI should admit stack-only undefined comparisons");
    assert!(jit.mixed_domain_osr);
    assert_eq!(jit.mixed_domain_slots.object_slots, vec![0, 1]);
}

#[test]
fn predicate_leaf_result_abi_refuses_unlowered_string_local_strict_eq_domain() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::StrictEq);
    encode_op(&mut bc, Op::JumpIfFalse);
    encode_i32(&mut bc, 2);
    encode_op(&mut bc, Op::PushTrue);
    encode_op(&mut bc, Op::Return);
    encode_op(&mut bc, Op::PushFalse);
    encode_op(&mut bc, Op::Return);

    let proto = empty_proto(bc, 2);
    assert!(predicate_leaf_result_abi_candidate(&proto));

    set_string_slot_hint(&[0, 1]);
    let err = compile_function_predicate_leaf_result_abi(&proto)
        .expect_err("unlowered string equality must stay out of ordinary generated entry");
    clear_string_slot_hint();

    assert!(
        err.contains(
            "ordinary entry string equality requires a generated string comparison lowering"
        ),
        "unexpected error: {err}"
    );
}

#[test]
fn parameterized_string_entry_preserves_owned_handle_bits_to_generated_helper() {
    let mut constants = ConstantsPool::new();
    let needle_idx = constants.intern(Constant::String("needle".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::PushConst);
    encode_u16(&mut bc, needle_idx);
    encode_op(&mut bc, Op::StrictEq);
    encode_op(&mut bc, Op::JumpIfFalse);
    encode_i32(&mut bc, 2);
    encode_op(&mut bc, Op::PushTrue);
    encode_op(&mut bc, Op::Return);
    encode_op(&mut bc, Op::PushFalse);
    encode_op(&mut bc, Op::Return);

    let mut proto = empty_proto(bc, 1);
    proto.constants = constants;
    assert!(predicate_result_abi_candidate(&proto));

    set_string_slot_hint(&[0]);
    let jit = compile_function_predicate_result_abi_with_stable_preloads_object_and_string(
        &proto,
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
    )
    .expect("string predicate entry should compile through the equality helper");
    clear_string_slot_hint();

    PARAMETERIZED_STRING_ENTRY_SEEN_BITS.store(0, Ordering::SeqCst);
    PARAMETERIZED_STRING_ENTRY_HELPER_CALLS.store(0, Ordering::SeqCst);
    crate::deopt::set_active_string_local_const_strict_eq_fn(
        parameterized_string_entry_strict_eq_probe,
    );
    let result = jit.func.call1(f64::from_bits(0xfff2_0000_0000_0042));
    crate::deopt::clear_active_string_local_const_strict_eq_fn();

    assert_eq!(result, 1.0);
    assert_eq!(
        PARAMETERIZED_STRING_ENTRY_HELPER_CALLS.load(Ordering::SeqCst),
        1
    );
    assert_eq!(
        PARAMETERIZED_STRING_ENTRY_SEEN_BITS.load(Ordering::SeqCst),
        0xfff2_0000_0000_0042,
        "the generated string helper must observe the exact owned-handle bits"
    );
}

#[test]
fn predicate_leaf_result_abi_rewrites_terminal_keep_return() {
    let mut parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::PushUndefined),
        (6, ParsedOp::StrictEq),
        (7, ParsedOp::JumpIfFalseKeep(14)),
        (12, ParsedOp::Pop),
        (13, ParsedOp::PushI32(0)),
        (14, ParsedOp::Return),
    ];

    rewrite_predicate_leaf_terminal_keep_return(&mut parsed);

    assert!(matches!(parsed[3], (7, ParsedOp::JumpIfFalse(15))));
    assert!(!parsed
        .iter()
        .any(|entry| matches!(entry, (12, ParsedOp::Pop))));
    assert!(matches!(
        parsed.as_slice(),
        [.., (15, ParsedOp::PushI32(0)), (16, ParsedOp::Return)]
    ));
}

#[test]
fn predicate_leaf_result_abi_rewrites_tailcall_terminal_keep_return() {
    let mut parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::PushI32(65535)),
        (8, ParsedOp::Le),
        (9, ParsedOp::JumpIfFalse(30)),
        (14, ParsedOp::LoadLocal(0)),
        (17, ParsedOp::PushI32(170)),
        (22, ParsedOp::Ge),
        (23, ParsedOp::JumpIfFalseKeep(50)),
        (28, ParsedOp::Pop),
        (29, ParsedOp::LoadLocal(2)),
        (32, ParsedOp::LoadLocal(0)),
        (
            35,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 2,
            },
        ),
        (37, ParsedOp::Return),
        (38, ParsedOp::ReturnUndef),
    ];

    rewrite_predicate_leaf_terminal_keep_return(&mut parsed);

    assert!(matches!(parsed[7], (23, ParsedOp::JumpIfFalse(39))));
    assert!(!parsed
        .iter()
        .any(|entry| matches!(entry, (28, ParsedOp::Pop))));
    assert!(matches!(
        parsed.as_slice(),
        [.., (39, ParsedOp::PushI32(0)), (40, ParsedOp::Return)]
    ));
}

#[test]
fn predicate_leaf_result_abi_rewrites_true_tailcall_terminal_keep_return() {
    let mut parsed = vec![
        (0, ParsedOp::LoadLocal(1)),
        (3, ParsedOp::LoadLocal(0)),
        (6, ParsedOp::LoadLocal(2)),
        (
            9,
            ParsedOp::CallDirect {
                arity: 2,
                callee_slot: 1,
            },
        ),
        (11, ParsedOp::JumpIfTrueKeep(44)),
        (16, ParsedOp::Pop),
        (17, ParsedOp::LoadLocal(1)),
        (20, ParsedOp::LoadLocal(0)),
        (23, ParsedOp::LoadLocal(3)),
        (
            26,
            ParsedOp::CallDirect {
                arity: 2,
                callee_slot: 1,
            },
        ),
        (28, ParsedOp::Return),
        (29, ParsedOp::ReturnUndef),
    ];

    rewrite_predicate_leaf_terminal_keep_return(&mut parsed);

    assert!(matches!(parsed[4], (11, ParsedOp::JumpIfTrue(286))));
    assert!(!parsed
        .iter()
        .any(|entry| matches!(entry, (16, ParsedOp::Pop))));
    assert!(matches!(
        parsed.as_slice(),
        [.., (286, ParsedOp::PushI32(1)), (287, ParsedOp::Return)]
    ));
}

#[test]
fn predicate_leaf_result_abi_compiles_terminal_keep_return() {
    let mut constants = ConstantsPool::new();
    let undef_idx = constants.intern(Constant::String("undefined".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadGlobal);
    encode_u16(&mut bc, undef_idx);
    encode_op(&mut bc, Op::StrictEq);
    encode_op(&mut bc, Op::JumpIfFalseKeep);
    encode_i32(&mut bc, 2);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::PushFalse);
    encode_op(&mut bc, Op::Return);

    let mut proto = empty_proto(bc, 2);
    proto.constants = constants;
    let jit = compile_function_predicate_leaf_result_abi(&proto)
        .expect("terminal kept false return should compile in predicate ABI");
    assert!(jit.mixed_domain_osr);
}

#[test]
fn predicate_leaf_result_abi_compiles_zero_arg_boolean_projection() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::PushFalse);
    encode_op(&mut bc, Op::Return);

    let proto = empty_proto(bc, 0);
    let escaped_err = compile_function(&proto)
        .expect_err("ordinary entry must not expose zero-arg boolean literals as numeric f64");
    assert!(
        escaped_err.contains("predicate-result ABI"),
        "unexpected ordinary entry error: {escaped_err}"
    );
    let jit = compile_function_predicate_leaf_result_abi(&proto)
        .expect("zero-arg boolean helpers use the internal predicate ABI");
    assert_eq!(jit.func.call0(), 0.0);
}
