use super::test_fixtures::empty_proto;
use super::*;
use crate::translator::function_tier::function_tier_simple_value_setprop_status_contract;
use rusty_js_bytecode::compile_module;
use rusty_js_bytecode::constants::{Constant, ConstantsPool};
use rusty_js_bytecode::op::{encode_i32, encode_op, encode_u16};

#[test]
fn function_tier_refuses_named_property_write_without_value_descriptor_contract() {
    let mut constants = ConstantsPool::new();
    let symbol_idx = constants.intern(Constant::String("symbol".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::SetProp);
    encode_u16(&mut bc, symbol_idx);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::ReturnUndef);

    let mut proto = empty_proto(bc, 1);
    proto.constants = constants;

    assert!(function_tier_has_named_property_write(&proto));
    let err = compile_function(&proto)
        .expect_err("function-tier SetProp must stay interpreted until Value/descriptor lowering");
    assert!(
        err.contains("function-tier SetPropOnObject disabled"),
        "unexpected compile error: {err}"
    );
}

#[test]
fn function_tier_simple_value_setprop_accepts_entry_this_null_and_boolean_writes() {
    let parsed = vec![
        (0, ParsedOp::PushThis),
        (1, ParsedOp::PushBooleanLiteral(false)),
        (2, ParsedOp::SetPropOnObject(66)),
        (5, ParsedOp::Pop),
        (6, ParsedOp::PushThis),
        (7, ParsedOp::PushNull),
        (8, ParsedOp::SetPropOnObject(67)),
        (11, ParsedOp::Pop),
        (12, ParsedOp::ReturnUndef),
    ];

    assert!(function_tier_simple_value_setprop_status_contract(&parsed));
}

#[test]
fn function_tier_simple_value_setprop_accepts_local_receiver_local_value_write() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::LoadLocal(4)),
        (6, ParsedOp::SetPropOnObject(69)),
        (9, ParsedOp::Pop),
        (10, ParsedOp::ReturnUndef),
    ];

    assert!(function_tier_simple_value_setprop_status_contract(&parsed));
}

#[test]
fn function_tier_simple_value_setprop_rejects_unproven_expression_value() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::LoadLocal(4)),
        (6, ParsedOp::PushI32(1)),
        (11, ParsedOp::Add),
        (12, ParsedOp::SetPropOnObject(69)),
        (15, ParsedOp::Pop),
        (16, ParsedOp::ReturnUndef),
    ];

    assert!(!function_tier_simple_value_setprop_status_contract(&parsed));
}

#[test]
fn ordinary_packed_positive_step_request_rejects_boolean_cached_length_pair_scan() {
    let module = compile_module(
        r#"
        function isInAstralSet(code, set) {
            let pos = 0x10000;
            for (let i = 0, length = set.length; i < length; i += 2) {
                pos += set[i];
                if (pos > code) return false;
                pos += set[i + 1];
                if (pos >= code) return true;
            }
            return false;
        }
        "#,
    )
    .expect("compile Boolean pair-scan sibling");
    let proto = module
        .constants
        .entries()
        .iter()
        .find_map(|constant| match constant {
            Constant::Function(proto) if proto.display_name == "isInAstralSet" => {
                Some(proto.clone())
            }
            _ => None,
        })
        .expect("find Boolean pair-scan proto");

    assert!(
        ordinary_packed_positive_step_range_request(&proto).is_none(),
        "cached-length Boolean pair scan must not alias the direct-length ordinary-packed request"
    );
}
