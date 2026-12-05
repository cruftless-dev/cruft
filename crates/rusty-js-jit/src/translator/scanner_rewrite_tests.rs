use super::admission_parse::normalize_local_i32_predicate_cmp_backedges;
use super::test_fixtures::osr_proto_with_locals;
use super::*;
use rusty_js_bytecode::op::{encode_i32, encode_op, encode_u16, encode_u8};

#[test]

fn scan_identifier_kept_return_is_numeric_token_site_not_object_return() {
    let parsed = vec![
        (6732, ParsedOp::LoadLocal(240)),
        (6735, ParsedOp::InitLocal(196)),
        (6738, ParsedOp::LoadLocal(196)),
        (6741, ParsedOp::LoadLocal(0)),
        (6744, ParsedOp::LoadLocal(235)),
        (
            6747,
            ParsedOp::CallDirect {
                arity: 2,

                callee_slot: 240,
            },
        ),
        (6749, ParsedOp::InitLocal(5)),
        (6752, ParsedOp::LoadLocal(5)),
        (6755, ParsedOp::JumpIfFalse(6768)),
        (6760, ParsedOp::LoadLocal(5)),
        (6763, ParsedOp::Dup),
        (6764, ParsedOp::StoreLocal(208)),
        (6767, ParsedOp::Return),
    ];

    let scanner_slots = [240u16].into_iter().collect();

    assert_eq!(
        direct_call2_scanner_identifier_numeric_return_sites(&parsed, &scanner_slots),
        vec![ScannerIdentifierNumericReturnSite {
            pc: 6747,

            callee_slot: 240,

            dst_slot: 5,

            arg_local_slots: vec![0, 235],
        }],
        "scanIdentifier(ch, languageVersion) returns a numeric token enum into identifierKind"
    );

    assert_eq!(
        direct_call2_object_return_sites(&parsed)
            .into_iter()
            .filter(|(_, callee_slot, _)| !scanner_slots.contains(callee_slot))
            .collect::<Vec<_>>(),
        Vec::new(),
        "scanner numeric-token return must be filtered before generic object-return consumption"
    );
}

#[test]

fn scanner_tokenvalue_store_admits_literal_value_store_dead() {
    let mut bc = Vec::new();

    encode_op(&mut bc, Op::PushI32);

    encode_i32(&mut bc, 11);

    encode_op(&mut bc, Op::Dup);

    encode_op(&mut bc, Op::StoreUpvalue);

    encode_u16(&mut bc, 14);

    encode_op(&mut bc, Op::Pop);

    encode_op(&mut bc, Op::ReturnUndef);

    let proto = osr_proto_with_locals(bc, 1);

    let parsed = parse_bytecode_with_stable_callee_preloads(
        &proto.bytecode,
        &proto.constants,
        &proto.locals,
        &std::collections::HashSet::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
    .expect("literal upvalue publication should route to bounded value-store op");

    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::ValueStoreDead {
                upvalue_slot: 14,

                ..
            }
        )),
        "expected ValueStoreDead lowering, got {parsed:?}"
    );
}

#[test]

fn scanner_tokenvalue_truthiness_admits_captured_upvalue_not() {
    let mut bc = Vec::new();

    encode_op(&mut bc, Op::LoadUpvalue);

    encode_u16(&mut bc, 14);

    encode_op(&mut bc, Op::Not);

    encode_op(&mut bc, Op::JumpIfFalse);

    encode_i32(&mut bc, 1);

    encode_op(&mut bc, Op::ReturnUndef);

    let proto = osr_proto_with_locals(bc, 1);

    let parsed = parse_bytecode_with_stable_callee_preloads(
        &proto.bytecode,
        &proto.constants,
        &proto.locals,
        &std::collections::HashSet::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
    .expect("captured tokenValue truthiness should lower through the captured-value helper");

    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::CapturedUpvalueNot {
                upvalue_slot: 14,

                ..
            }
        )),
        "expected CapturedUpvalueNot lowering, got {parsed:?}"
    );
}

#[test]

fn scanner_entry_prefix_admits_captured_upvalue_copy_dead() {
    let mut bc = Vec::new();

    encode_op(&mut bc, Op::LoadUpvalue);

    encode_u16(&mut bc, 0);

    encode_op(&mut bc, Op::Dup);

    encode_op(&mut bc, Op::StoreUpvalue);

    encode_u16(&mut bc, 1);

    encode_op(&mut bc, Op::Pop);

    encode_op(&mut bc, Op::ReturnUndef);

    let proto = osr_proto_with_locals(bc, 1);

    let parsed = parse_bytecode_with_stable_callee_preloads(
        &proto.bytecode,
        &proto.constants,
        &proto.locals,
        &std::collections::HashSet::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
    .expect("captured upvalue copy prefix should route to a dead-copy helper op");

    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::CapturedUpvalueCopyDead {
                source_upvalue_slot: 0,

                target_upvalue_slot: 1,

                ..
            }
        )),
        "expected CapturedUpvalueCopyDead lowering, got {parsed:?}"
    );
}

#[test]

fn scanner_entry_prefix_admits_captured_upvalue_ge() {
    let mut bc = Vec::new();

    encode_op(&mut bc, Op::LoadUpvalue);

    encode_u16(&mut bc, 0);

    encode_op(&mut bc, Op::LoadUpvalue);

    encode_u16(&mut bc, 4);

    encode_op(&mut bc, Op::Ge);

    encode_op(&mut bc, Op::JumpIfFalse);

    encode_i32(&mut bc, 1);

    encode_op(&mut bc, Op::ReturnUndef);

    let proto = osr_proto_with_locals(bc, 1);

    let parsed = parse_bytecode_with_stable_callee_preloads(
        &proto.bytecode,
        &proto.constants,
        &proto.locals,
        &std::collections::HashSet::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
    .expect("captured upvalue >= should route to a numeric comparison helper op");

    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::CapturedUpvalueGe {
                lhs_upvalue_slot: 0,

                rhs_upvalue_slot: 4,

                ..
            }
        )),
        "expected CapturedUpvalueGe lowering, got {parsed:?}"
    );
}

#[test]

fn scanner_entry_prefix_admits_captured_upvalue_lt() {
    let mut bc = Vec::new();

    encode_op(&mut bc, Op::LoadUpvalue);

    encode_u16(&mut bc, 0);

    encode_op(&mut bc, Op::LoadUpvalue);

    encode_u16(&mut bc, 4);

    encode_op(&mut bc, Op::Lt);

    encode_op(&mut bc, Op::JumpIfFalse);

    encode_i32(&mut bc, 50);

    encode_op(&mut bc, Op::ReturnUndef);

    let proto = osr_proto_with_locals(bc, 1);

    let parsed = parse_bytecode_with_stable_callee_preloads(
        &proto.bytecode,
        &proto.constants,
        &proto.locals,
        &std::collections::HashSet::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
    .expect("captured upvalue < should route to a numeric comparison helper op");

    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::CapturedUpvalueLt {
                lhs_upvalue_slot: 0,

                rhs_upvalue_slot: 4,

                ..
            }
        )),
        "expected CapturedUpvalueLt lowering, got {parsed:?}"
    );

    assert!(
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::JumpIfFalse(_))),
        "expected following JumpIfFalse consumer to remain after captured lt, got {parsed:?}"
    );
}

#[test]

fn scanner_tokenvalue_string_add_consumes_captured_upvalue() {
    let mut constants = ConstantsPool::new();

    let lit_idx = constants.intern_literal(Constant::String("0x".to_string()));

    let mut bc = Vec::new();

    encode_op(&mut bc, Op::PushLiteral);

    encode_u16(&mut bc, lit_idx as u16);

    encode_op(&mut bc, Op::LoadUpvalue);

    encode_u16(&mut bc, 14);

    encode_op(&mut bc, Op::Add);

    encode_op(&mut bc, Op::Dup);

    encode_op(&mut bc, Op::StoreUpvalue);

    encode_u16(&mut bc, 14);

    encode_op(&mut bc, Op::Pop);

    encode_op(&mut bc, Op::ReturnUndef);

    let mut proto = osr_proto_with_locals(bc, 1);

    proto.constants = constants;

    let parsed = parse_bytecode_with_stable_callee_preloads(
        &proto.bytecode,
        &proto.constants,
        &proto.locals,
        &std::collections::HashSet::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
    .expect("captured tokenValue string Add should lower through exact captured concat");

    assert!(
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::CapturedUpvalueStringAdd { upvalue_slot: 14 })),
        "expected CapturedUpvalueStringAdd lowering, got {parsed:?}"
    );

    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::ValueStoreDead {
                upvalue_slot: 14,

                ..
            }
        )),
        "expected concat result to write back through ValueStoreDead, got {parsed:?}"
    );
}

#[test]
fn scanner_tokenvalue_store_routes_stable_call0_publication_boundary() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 13);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 95);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 95);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 0);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreUpvalue);
    encode_u16(&mut bc, 14);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::ReturnUndef);

    let mut proto = osr_proto_with_locals(bc, 96);
    proto.locals[95].name = "scanString".to_string();

    let mut stable_callees = std::collections::HashSet::new();
    stable_callees.insert(95);
    let parsed = parse_bytecode_with_stable_callee_preloads(
        &proto.bytecode,
        &proto.constants,
        &proto.locals,
        &stable_callees,
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
    .expect("stable arity-0 captured tokenValue writeback should lower through the dead-store ABI");

    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::CallDirect0ValueStoreDead {
                callee_slot: 95,
                upvalue_slot: 14,
                ..
            }
        )),
        "expected CallDirect0ValueStoreDead lowering, got {parsed:?}"
    );
}

#[test]
fn scanner_captured_call0_value_store_dead_routes_to_upvalue_publication() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 13);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 0);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreUpvalue);
    encode_u16(&mut bc, 14);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 11);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreUpvalue);
    encode_u16(&mut bc, 5);
    encode_op(&mut bc, Op::Return);

    let proto = osr_proto_with_locals(bc, 1);
    let parsed = parse_bytecode_with_stable_callee_preloads(
        &proto.bytecode,
        &proto.constants,
        &proto.locals,
        &std::collections::HashSet::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
    .expect("captured call0 result publication should lower through captured value-store ABI");

    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::CapturedUpvalueCall0ValueStoreDead {
                callee_upvalue_slot: 13,
                upvalue_slot: 14,
                ..
            }
        )),
        "expected CapturedUpvalueCall0ValueStoreDead lowering, got {parsed:?}"
    );
    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::ValueStoreKeep {
                upvalue_slot: 5,
                ..
            }
        )),
        "expected following token publication to remain visible, got {parsed:?}"
    );
}

#[test]
fn delayed_dead_dup_storeupvalue_routes_to_value_store_keep() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::ToNumeric);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::Inc);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    let store_pc = bc.len();
    encode_op(&mut bc, Op::StoreUpvalue);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::ReturnUndef);

    let proto = osr_proto_with_locals(bc, 4);
    let parsed = parse_bytecode_with_stable_callee_preloads(
        &proto.bytecode,
        &proto.constants,
        &proto.locals,
        &std::collections::HashSet::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
    .expect("delayed-dead duplicated StoreUpvalue should route through ValueStoreKeep");

    assert!(
        parsed.iter().any(|(pc, op)| matches!(
            (pc, op),
            (
                observed_pc,
                ParsedOp::ValueStoreKeep {
                    upvalue_slot: 0,
                    resume_pc,
                }
            ) if *observed_pc == store_pc && *resume_pc == (store_pc + 7) as u32
        )),
        "expected delayed-dead ValueStoreKeep lowering, got {parsed:?}"
    );
}

#[test]
fn scanner_captured_call0_pop_token_return_routes_to_side_effect_token_return() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 18);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 0);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 9);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreUpvalue);
    encode_u16(&mut bc, 5);
    encode_op(&mut bc, Op::Return);

    let proto = osr_proto_with_locals(bc, 1);
    let parsed = parse_bytecode_with_stable_callee_preloads(
        &proto.bytecode,
        &proto.constants,
        &proto.locals,
        &std::collections::HashSet::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
    .expect("captured call0 pop token return should lower through side-effect token ABI");

    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::CapturedUpvalueCall0PopTokenReturn {
                callee_upvalue_slot: 18,
                token_upvalue_slot: 5,
                token_const: 9,
                ..
            }
        )),
        "expected CapturedUpvalueCall0PopTokenReturn lowering, got {parsed:?}"
    );
    assert!(
        parsed.iter().any(|(_, op)| matches!(op, ParsedOp::Return)),
        "expected final Return consumer to remain after side-effect token receiver, got {parsed:?}"
    );
}

#[test]
fn scanner_captured_call1_bool_value_store_keep_routes_to_token_return() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 15);
    encode_op(&mut bc, Op::PushFalse);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreUpvalue);
    encode_u16(&mut bc, 5);
    encode_op(&mut bc, Op::Return);

    let proto = osr_proto_with_locals(bc, 1);
    let parsed = parse_bytecode_with_stable_callee_preloads(
        &proto.bytecode,
        &proto.constants,
        &proto.locals,
        &std::collections::HashSet::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
    .expect("captured call1 literal bool storekeep should lower through token return ABI");

    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::CapturedUpvalueCall1BoolValueStoreKeep {
                callee_upvalue_slot: 15,
                upvalue_slot: 5,
                arg_bool: false,
                ..
            }
        )),
        "expected CapturedUpvalueCall1BoolValueStoreKeep lowering, got {parsed:?}"
    );
    assert!(
        parsed.iter().any(|(_, op)| matches!(op, ParsedOp::Return)),
        "expected Return to consume the kept helper result, got {parsed:?}"
    );
}

#[test]
fn scanner_token_store_before_return_routes_value_store_keep() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreUpvalue);
    encode_u16(&mut bc, 5);
    encode_op(&mut bc, Op::Return);

    let proto = osr_proto_with_locals(bc, 1);
    let parsed = parse_bytecode_with_stable_callee_preloads(
        &proto.bytecode,
        &proto.constants,
        &proto.locals,
        &std::collections::HashSet::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
    .expect("literal token publication before Return should keep the duplicate return value");

    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::ValueStoreKeep {
                upvalue_slot: 5,
                ..
            }
        )),
        "expected ValueStoreKeep lowering, got {parsed:?}"
    );
    assert!(
        parsed.iter().any(|(_, op)| matches!(op, ParsedOp::Return)),
        "expected Return to remain after the captured publication, got {parsed:?}"
    );
}

#[test]
fn scanner_captured_callee_arg_call1_routes_to_upvalue_call() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 6);
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::ReturnUndef);

    let proto = osr_proto_with_locals(bc, 1);
    let parsed = parse_bytecode_with_stable_callee_preloads(
        &proto.bytecode,
        &proto.constants,
        &proto.locals,
        &std::collections::HashSet::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
    .expect("captured callee + captured numeric arg call should lower through upvalue call ABI");

    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::CapturedUpvalueCall1 {
                callee_upvalue_slot: 6,
                arg_upvalue_slot: 0,
            }
        )),
        "expected CapturedUpvalueCall1 lowering, got {parsed:?}"
    );
    assert!(
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::InitLocal(0))),
        "expected InitLocal consumer to remain after captured call, got {parsed:?}"
    );
}

#[test]
fn scanner_captured_upvalue_const_strict_eq_routes_to_predicate() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::StrictEq);
    encode_op(&mut bc, Op::JumpIfFalse);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::ReturnUndef);

    let proto = osr_proto_with_locals(bc, 1);
    let parsed = parse_bytecode_with_stable_callee_preloads(
        &proto.bytecode,
        &proto.constants,
        &proto.locals,
        &std::collections::HashSet::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
    .expect("captured upvalue const StrictEq should lower through predicate helper");

    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::CapturedUpvalueConstStrictEq {
                upvalue_slot: 0,
                const_i32: 0,
                ..
            }
        )),
        "expected CapturedUpvalueConstStrictEq lowering, got {parsed:?}"
    );
}

#[test]
fn scanner_captured_upvalue_string_const_strict_eq_routes_to_predicate() {
    let mut constants = ConstantsPool::new();
    let lit_idx = constants.intern_literal(Constant::String("call".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::PushLiteral);
    encode_u16(&mut bc, lit_idx as u16);
    encode_op(&mut bc, Op::StrictEq);
    encode_op(&mut bc, Op::JumpIfFalse);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::ReturnUndef);

    let mut proto = osr_proto_with_locals(bc, 1);
    proto.constants = constants;
    let parsed = parse_bytecode_with_stable_callee_preloads(
        &proto.bytecode,
        &proto.constants,
        &proto.locals,
        &std::collections::HashSet::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
    .expect("captured string upvalue const StrictEq should lower through predicate helper");

    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::CapturedUpvalueStringConstStrictEq {
                upvalue_slot: 0,
                len: 4,
                ..
            }
        )),
        "expected CapturedUpvalueStringConstStrictEq lowering, got {parsed:?}"
    );
}

#[test]
fn captured_string_const_predicate_generated_status_deopt_metadata() {
    use crate::deopt::{
        clear_active_captured_upvalue_string_const_strict_eq_fn, clear_current_deopt_sites,
        clear_current_value_writeback_cells, set_active_captured_upvalue_string_const_strict_eq_fn,
        set_current_deopt_sites, set_current_value_writeback_cells, take_last_deopt, DeoptReason,
    };
    use std::sync::atomic::{AtomicI64, Ordering};

    static STATUS: AtomicI64 = AtomicI64::new(1);
    extern "C" fn predicate(_cell: i64, _ptr: i64, _len: i64) -> i64 {
        STATUS.load(Ordering::Relaxed)
    }

    let mut constants = ConstantsPool::new();
    let literal = constants.intern_literal(Constant::String("call".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::PushLiteral);
    encode_u16(&mut bc, literal as u16);
    encode_op(&mut bc, Op::StrictEq);
    encode_op(&mut bc, Op::JumpIfFalse);
    encode_i32(&mut bc, 6);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::Return);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::Return);
    let mut proto = osr_proto_with_locals(bc, 1);
    proto.constants = constants;
    let compiled = compile_function(&proto).expect("captured predicate should compile");
    set_current_value_writeback_cells(&[(0, 1)]);
    set_active_captured_upvalue_string_const_strict_eq_fn(predicate);
    set_current_deopt_sites(&compiled.deopt_sites);

    STATUS.store(1, Ordering::Relaxed);
    assert_eq!(compiled.func.call0(), 1.0);
    assert!(take_last_deopt().is_none());
    STATUS.store(0, Ordering::Relaxed);
    assert_eq!(compiled.func.call0(), 0.0);
    assert!(take_last_deopt().is_none());
    STATUS.store(-1, Ordering::Relaxed);
    let _ = compiled.func.call0();
    let state = take_last_deopt().expect("negative helper status should deopt");
    assert!(matches!(
        state.reason,
        DeoptReason::SideEffectCallError { .. }
    ));
    let site = compiled
        .deopt_sites
        .iter()
        .find(|site| site.resume_pc == state.resume_pc)
        .expect("deopt state should identify a compiled site");
    assert_eq!(site.stack_depth, 2);
    assert!(site.stack_slots.is_empty());

    clear_current_deopt_sites();
    clear_current_value_writeback_cells();
    clear_active_captured_upvalue_string_const_strict_eq_fn();
}

#[test]
fn scanner_scoped_function_call3_routes_to_stable_function_call_leaf() {
    let mut constants = ConstantsPool::new();
    let call_idx = constants.intern(Constant::String("call".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 5);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, call_idx);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 3);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::ReturnUndef);

    let mut proto = osr_proto_with_locals(bc, 6);
    proto.constants = constants;
    proto.locals[5].name = "<scoped@5>f".to_string();

    let parsed = parse_bytecode_with_stable_callee_preloads(
        &proto.bytecode,
        &proto.constants,
        &proto.locals,
        &std::collections::HashSet::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
    .expect("scoped function .call arity 3 should route to stable function call leaf");

    assert!(
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::StableFunctionCall3Mixed { receiver_slot: 5 })),
        "expected StableFunctionCall3Mixed lowering for scoped f.call, got {parsed:?}"
    );
}

#[test]
fn scanner_captured_boolean_predicate_call2_routes_to_upvalue_predicate() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 7);
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 8);
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 2);
    encode_op(&mut bc, Op::JumpIfFalse);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::ReturnUndef);

    let proto = osr_proto_with_locals(bc, 1);
    let parsed = parse_bytecode_with_stable_callee_preloads(
        &proto.bytecode,
        &proto.constants,
        &proto.locals,
        &std::collections::HashSet::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
    .expect("captured boolean predicate call2 should lower through predicate helper");

    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::CapturedUpvaluePredicateCall2 {
                callee_upvalue_slot: 7,
                arg0_upvalue_slot: 8,
                arg1_upvalue_slot: 0,
                ..
            }
        )),
        "expected CapturedUpvaluePredicateCall2 lowering, got {parsed:?}"
    );
}

#[test]
fn scanner_captured_boolean_branch_routes_to_upvalue_bool() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 10);
    encode_op(&mut bc, Op::JumpIfFalse);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::ReturnUndef);

    let proto = osr_proto_with_locals(bc, 1);
    let parsed = parse_bytecode_with_stable_callee_preloads(
        &proto.bytecode,
        &proto.constants,
        &proto.locals,
        &std::collections::HashSet::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
    .expect("captured boolean branch should lower through bool helper");

    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::CapturedUpvalueBool {
                upvalue_slot: 10,
                ..
            }
        )),
        "expected CapturedUpvalueBool lowering, got {parsed:?}"
    );
    assert!(
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::JumpIfFalse(_))),
        "expected JumpIfFalse consumer to remain after bool load, got {parsed:?}"
    );
}

#[test]
fn scanner_captured_numeric_bitmask_routes_to_upvalue_predicate() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 64);
    encode_op(&mut bc, Op::BitAnd);
    encode_op(&mut bc, Op::JumpIfFalse);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::ReturnUndef);

    let proto = osr_proto_with_locals(bc, 1);
    let parsed = parse_bytecode_with_stable_callee_preloads(
        &proto.bytecode,
        &proto.constants,
        &proto.locals,
        &std::collections::HashSet::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
    .expect("captured numeric bitmask predicate should lower through bitmask helper");

    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::CapturedUpvalueBitmaskTruthy {
                upvalue_slot: 2,
                mask: 64,
                ..
            }
        )),
        "expected CapturedUpvalueBitmaskTruthy lowering, got {parsed:?}"
    );
    assert!(
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::JumpIfFalse(_))),
        "expected JumpIfFalse consumer to remain after bitmask predicate, got {parsed:?}"
    );
}

#[test]
fn scanner_captured_numeric_truthy_bitmask_keep_chain_routes_to_predicate() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 16);
    encode_op(&mut bc, Op::JumpIfFalseKeep);
    encode_i32(&mut bc, 16);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 32768);
    encode_op(&mut bc, Op::BitAnd);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::StrictEq);
    encode_op(&mut bc, Op::JumpIfFalseKeep);
    encode_i32(&mut bc, 10);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::BitAnd);
    encode_op(&mut bc, Op::JumpIfFalse);
    encode_i32(&mut bc, 19);
    encode_op(&mut bc, Op::ReturnUndef);

    let proto = osr_proto_with_locals(bc, 1);
    let parsed = parse_bytecode_with_stable_callee_preloads(
        &proto.bytecode,
        &proto.constants,
        &proto.locals,
        &std::collections::HashSet::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
    .expect("captured numeric truthy bitmask keep-chain should lower through fused helper");

    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::CapturedUpvalueNumericTruthyBitmaskKeepChain {
                truthy_upvalue_slot: 16,
                flags_upvalue_slot: 2,
                zero_mask: 32768,
                truthy_mask: 1,
                ..
            }
        )),
        "expected CapturedUpvalueNumericTruthyBitmaskKeepChain lowering, got {parsed:?}"
    );
    assert!(
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::JumpIfFalse(_))),
        "expected final JumpIfFalse consumer to remain after keep-chain predicate, got {parsed:?}"
    );
}

#[test]
fn scanner_captured_numeric_bitor_store_routes_to_upvalue_writeback() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::BitOr);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreUpvalue);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::ReturnUndef);

    let proto = osr_proto_with_locals(bc, 1);
    let parsed = parse_bytecode_with_stable_callee_preloads(
        &proto.bytecode,
        &proto.constants,
        &proto.locals,
        &std::collections::HashSet::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
    .expect("captured numeric bit-or publication should lower through upvalue writeback helper");

    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::CapturedUpvalueBitOrStoreDead {
                upvalue_slot: 2,
                mask: 1,
                ..
            }
        )),
        "expected CapturedUpvalueBitOrStoreDead lowering, got {parsed:?}"
    );
    assert!(
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::ReturnUndef)),
        "expected ReturnUndef to remain after dead-store bit-or publication, got {parsed:?}"
    );
}

#[test]
fn scanner_captured_numeric_bitor_raw_store_routes_to_upvalue_writeback() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::BitOr);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreUpvalueRaw);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 10);
    encode_op(&mut bc, Op::JumpIfFalse);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::ReturnUndef);

    let proto = osr_proto_with_locals(bc, 1);
    let parsed = parse_bytecode_with_stable_callee_preloads(
        &proto.bytecode,
        &proto.constants,
        &proto.locals,
        &std::collections::HashSet::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
    .expect(
        "captured numeric bit-or raw publication should lower through upvalue writeback helper",
    );

    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::CapturedUpvalueBitOrStoreDead {
                upvalue_slot: 2,
                mask: 1,
                ..
            }
        )),
        "expected CapturedUpvalueBitOrStoreDead lowering, got {parsed:?}"
    );
    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::CapturedUpvalueBool {
                upvalue_slot: 10,
                ..
            }
        )),
        "expected following CapturedUpvalueBool lowering after raw bit-or publication, got {parsed:?}"
    );
}

#[test]
fn scanner_captured_numeric_post_inc_dead_routes_to_upvalue_writeback() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::ToNumeric);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 7);
    encode_op(&mut bc, Op::Inc);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 8);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 8);
    encode_op(&mut bc, Op::StoreUpvalue);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 7);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::ReturnUndef);

    let proto = osr_proto_with_locals(bc, 9);
    let parsed = parse_bytecode_with_stable_callee_preloads(
        &proto.bytecode,
        &proto.constants,
        &proto.locals,
        &std::collections::HashSet::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
    .expect(
        "captured numeric dead postfix increment should lower through upvalue writeback helper",
    );

    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::CapturedUpvaluePostIncStoreDead {
                upvalue_slot: 0,
                ..
            }
        )),
        "expected CapturedUpvaluePostIncStoreDead lowering, got {parsed:?}"
    );
    assert!(
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::ReturnUndef)),
        "expected following ReturnUndef to remain after dead postfix increment, got {parsed:?}"
    );
}

#[test]
fn scanner_captured_affine_charcode_strict_eq_routes_to_predicate() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 4);
    encode_op(&mut bc, Op::Lt);
    encode_op(&mut bc, Op::JumpIfFalseKeep);
    encode_i32(&mut bc, 21);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 11);
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 10);
    encode_op(&mut bc, Op::StrictEq);
    encode_op(&mut bc, Op::JumpIfFalse);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::ReturnUndef);

    let proto = osr_proto_with_locals(bc, 1);
    let parsed = parse_bytecode_with_stable_callee_preloads(
        &proto.bytecode,
        &proto.constants,
        &proto.locals,
        &std::collections::HashSet::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
    .expect("captured affine CRLF predicate should lower through bounded helper");

    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::CapturedUpvalueAffineCharCodeStrictEq {
                pos_upvalue_slot: 0,
                end_upvalue_slot: 4,
                callee_upvalue_slot: 11,
                offset: 1,
                eq_const: 10,
                ..
            }
        )),
        "expected CapturedUpvalueAffineCharCodeStrictEq lowering, got {parsed:?}"
    );
    assert!(
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::JumpIfFalse(_))),
        "expected following JumpIfFalse consumer to remain after affine predicate, got {parsed:?}"
    );
}

#[test]
fn scanner_captured_range_helper_whitespace_routes_to_predicate() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 4);
    encode_op(&mut bc, Op::Lt);
    encode_op(&mut bc, Op::JumpIfFalseKeep);
    encode_i32(&mut bc, 14);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 12);
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 11);
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::JumpIfFalse);
    encode_i32(&mut bc, 27);
    encode_op(&mut bc, Op::ReturnUndef);

    let proto = osr_proto_with_locals(bc, 1);
    let parsed = parse_bytecode_with_stable_callee_preloads(
        &proto.bytecode,
        &proto.constants,
        &proto.locals,
        &std::collections::HashSet::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
    .expect("captured range-helper whitespace predicate should lower through bounded helper");

    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::CapturedUpvalueRangeHelperPredicate {
                pos_upvalue_slot: 0,
                end_upvalue_slot: 4,
                outer_callee_upvalue_slot: 12,
                inner_callee_upvalue_slot: 11,
                ..
            }
        )),
        "expected CapturedUpvalueRangeHelperPredicate lowering, got {parsed:?}"
    );
    assert!(
        parsed.iter().any(|(_, op)| matches!(op, ParsedOp::JumpIfFalse(_))),
        "expected following JumpIfFalse consumer to remain after range-helper predicate, got {parsed:?}"
    );
}

#[test]
fn scanner_captured_affine_helper_const_strict_eq_routes_to_predicate() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 11);
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 61);
    encode_op(&mut bc, Op::StrictEq);
    encode_op(&mut bc, Op::JumpIfFalse);
    encode_i32(&mut bc, 73);
    encode_op(&mut bc, Op::ReturnUndef);

    let proto = osr_proto_with_locals(bc, 1);
    let parsed = parse_bytecode_with_stable_callee_preloads(
        &proto.bytecode,
        &proto.constants,
        &proto.locals,
        &std::collections::HashSet::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
    .expect("captured affine helper const predicate should lower through bounded helper");

    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::CapturedUpvalueAffineHelperConstStrictEq {
                callee_upvalue_slot: 11,
                pos_upvalue_slot: 0,
                offset: 1,
                eq_const: 61,
                ..
            }
        )),
        "expected CapturedUpvalueAffineHelperConstStrictEq lowering, got {parsed:?}"
    );
    assert!(
        parsed.iter().any(|(_, op)| matches!(op, ParsedOp::JumpIfFalse(_))),
        "expected following JumpIfFalse consumer to remain after affine helper predicate, got {parsed:?}"
    );
}

#[test]
fn scanner_captured_affine_helper_const_strict_ne_routes_to_boolean_local() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 11);
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 47);
    encode_op(&mut bc, Op::StrictNe);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 37);
    encode_op(&mut bc, Op::PushFalse);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 38);
    encode_op(&mut bc, Op::ReturnUndef);

    let proto = osr_proto_with_locals(bc, 40);
    let parsed = parse_bytecode_with_stable_callee_preloads(
        &proto.bytecode,
        &proto.constants,
        &proto.locals,
        &std::collections::HashSet::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
    .expect("captured affine helper const strict-ne should lower through Boolean local receiver");

    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::CapturedUpvalueAffineHelperConstStrictNe {
                callee_upvalue_slot: 11,
                pos_upvalue_slot: 0,
                offset: 1,
                ne_const: 47,
                ..
            }
        )),
        "expected CapturedUpvalueAffineHelperConstStrictNe lowering, got {parsed:?}"
    );
    assert!(
        parsed.iter().any(|(_, op)| matches!(op, ParsedOp::InitLocal(37))),
        "expected following InitLocal(37) Boolean materialization consumer to remain, got {parsed:?}"
    );
}

#[test]
fn scanner_captured_affine_helper_predicate_routes_nested_calls() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 17);
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 11);
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::JumpIfFalse);
    encode_i32(&mut bc, 16);
    encode_op(&mut bc, Op::ReturnUndef);

    let proto = osr_proto_with_locals(bc, 1);
    let parsed = parse_bytecode_with_stable_callee_preloads(
        &proto.bytecode,
        &proto.constants,
        &proto.locals,
        &std::collections::HashSet::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
    .expect("captured affine helper predicate should lower through bounded helper");

    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::CapturedUpvalueAffineHelperPredicate {
                outer_callee_upvalue_slot: 17,
                inner_callee_upvalue_slot: 11,
                pos_upvalue_slot: 0,
                offset: 1,
                ..
            }
        )),
        "expected CapturedUpvalueAffineHelperPredicate lowering, got {parsed:?}"
    );
    assert!(
        parsed.iter().any(|(_, op)| matches!(op, ParsedOp::JumpIfFalse(_))),
        "expected following JumpIfFalse consumer to remain after affine helper predicate, got {parsed:?}"
    );
}

#[test]
fn scanner_captured_direct_helper_predicate_routes_nested_calls() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 19);
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 11);
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::JumpIfFalse);
    encode_i32(&mut bc, 5);
    encode_op(&mut bc, Op::ReturnUndef);

    let proto = osr_proto_with_locals(bc, 1);
    let parsed = parse_bytecode_with_stable_callee_preloads(
        &proto.bytecode,
        &proto.constants,
        &proto.locals,
        &std::collections::HashSet::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
    .expect("captured direct helper predicate should lower through bounded helper");

    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::CapturedUpvalueAffineHelperPredicate {
                outer_callee_upvalue_slot: 19,
                inner_callee_upvalue_slot: 11,
                pos_upvalue_slot: 0,
                offset: 0,
                ..
            }
        )),
        "expected zero-offset CapturedUpvalueAffineHelperPredicate lowering, got {parsed:?}"
    );
    assert!(
        parsed.iter().any(|(_, op)| matches!(op, ParsedOp::JumpIfFalse(_))),
        "expected following JumpIfFalse consumer to remain after direct helper predicate, got {parsed:?}"
    );
}

#[test]
fn scanner_captured_comment_directive_helper_routes_slice_call_writeback() {
    let mut constants = ConstantsPool::new();
    let slice_idx = constants.intern(Constant::String("slice".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 20);
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 21);
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 8);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, slice_idx);
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 2);
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 22);
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 4);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreUpvalue);
    encode_u16(&mut bc, 21);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::ReturnUndef);

    let proto = osr_proto_with_locals(bc, 1);
    let parsed = parse_bytecode_with_stable_callee_preloads(
        &proto.bytecode,
        &constants,
        &proto.locals,
        &std::collections::HashSet::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
    .expect("captured comment directive helper should lower through exact slice/call/writeback receiver");

    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::CapturedCommentDirectiveHelper {
                callee_upvalue_slot: 20,
                target_upvalue_slot: 21,
                directives_upvalue_slot: 21,
                text_upvalue_slot: 8,
                token_start_upvalue_slot: 3,
                pos_upvalue_slot: 0,
                regex_upvalue_slot: 22,
                slice_prop_idx,
                ..
            } if *slice_prop_idx == slice_idx
        )),
        "expected CapturedCommentDirectiveHelper lowering, got {parsed:?}"
    );
}

#[test]
fn scanner_captured_affine_add_raw_store_routes_to_upvalue_writeback() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 2);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreUpvalueRaw);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::ReturnUndef);

    let proto = osr_proto_with_locals(bc, 1);
    let parsed = parse_bytecode_with_stable_callee_preloads(
        &proto.bytecode,
        &proto.constants,
        &proto.locals,
        &std::collections::HashSet::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
    .expect("captured affine add raw writeback should lower through upvalue writeback helper");

    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::CapturedUpvalueAddStoreDead {
                upvalue_slot: 0,
                delta: 2,
                ..
            }
        )),
        "expected CapturedUpvalueAddStoreDead lowering, got {parsed:?}"
    );
    assert!(
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::ReturnUndef)),
        "expected following ReturnUndef to remain after affine writeback, got {parsed:?}"
    );
}

#[test]
fn scanner_tokenvalue_store_admits_stable_call2_value_store_dead() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 27);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 129);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 129);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::PushTrue);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 2);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreUpvalue);
    encode_u16(&mut bc, 14);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::ReturnUndef);

    let mut proto = osr_proto_with_locals(bc, 130);
    proto.locals[129].name = "scanMinimumNumberOfHexDigits".to_string();

    let mut stable_callees = std::collections::HashSet::new();
    stable_callees.insert(129);
    let parsed = parse_bytecode_with_stable_callee_preloads(
        &proto.bytecode,
        &proto.constants,
        &proto.locals,
        &stable_callees,
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
    .expect("stable arity-2 helper publication should route to bounded value-store op");

    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::CallDirect2ValueStoreDead {
                callee_slot: 129,
                upvalue_slot: 14,
                ..
            }
        )),
        "expected CallDirect2ValueStoreDead, got {parsed:?}"
    );
}

#[test]
fn scanner_tokenvalue_store_admits_stable_call1_value_store_dead() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 29);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 229);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 229);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 2);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreUpvalue);
    encode_u16(&mut bc, 14);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::ReturnUndef);

    let mut proto = osr_proto_with_locals(bc, 230);
    proto.locals[229].name = "scanBinaryOrOctalDigits".to_string();

    let mut stable_callees = std::collections::HashSet::new();
    stable_callees.insert(229);
    let parsed = parse_bytecode_with_stable_callee_preloads(
        &proto.bytecode,
        &proto.constants,
        &proto.locals,
        &stable_callees,
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
    .expect("stable arity-1 helper publication should route to bounded value-store op");

    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::CallDirect1ValueStoreDead {
                callee_slot: 229,
                upvalue_slot: 14,
                ..
            }
        )),
        "expected CallDirect1ValueStoreDead, got {parsed:?}"
    );
}

#[test]
fn scanner_tokenvalue_store_admits_stable_call4_value_store_dead() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 24);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 224);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 224);
    for arg in [1, 2, 3, 4] {
        encode_op(&mut bc, Op::PushI32);
        encode_i32(&mut bc, arg);
    }
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 4);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreUpvalue);
    encode_u16(&mut bc, 21);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::ReturnUndef);

    let mut proto = osr_proto_with_locals(bc, 225);
    proto.locals[224].name = "appendIfCommentDirective".to_string();

    let mut stable_callees = std::collections::HashSet::new();
    stable_callees.insert(224);
    let parsed = parse_bytecode_with_stable_callee_preloads(
        &proto.bytecode,
        &proto.constants,
        &proto.locals,
        &stable_callees,
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
    .expect("stable arity-4 helper publication should route to bounded value-store op");

    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::CallDirect4ValueStoreDead {
                callee_slot: 224,
                upvalue_slot: 21,
                ..
            }
        )),
        "expected CallDirect4ValueStoreDead, got {parsed:?}"
    );
}

#[test]
fn scanner_call4_publication_suffix_fuses_after_value_store_dead_fallback() {
    let mut parsed = vec![
        (2908, ParsedOp::LoadLocal(221)),
        (2917, ParsedOp::PushUndefined),
        (2939, ParsedOp::LoadLocal(222)),
        (2942, ParsedOp::LoadLocal(206)),
        (
            2945,
            ParsedOp::CallDirect {
                arity: 4,
                callee_slot: 221,
            },
        ),
        (2947, ParsedOp::Dup),
        (
            2948,
            ParsedOp::ValueStoreDead {
                upvalue_slot: 21,
                resume_pc: 2952,
            },
        ),
        (2952, ParsedOp::PushI32(1)),
    ];

    rewrite_call_direct4_value_store_dead_publication_suffix(&mut parsed);

    assert!(
        parsed.iter().any(|entry| matches!(
            entry,
            (
                2945,
                ParsedOp::CallDirect4ValueStoreDead {
                    callee_slot: 221,
                    upvalue_slot: 21,
                    resume_pc: 2952,
                }
            )
        )),
        "expected CallDirect4ValueStoreDead suffix fusion, got {parsed:?}"
    );
    assert!(
        !parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::Dup | ParsedOp::ValueStoreDead { .. })),
        "publication suffix should be consumed: {parsed:?}"
    );
}

#[test]
fn scanner_call4_publication_suffix_consumes_preclassified_value_store_dead() {
    let mut parsed = vec![
        (
            2945,
            ParsedOp::CallDirect {
                arity: 4,
                callee_slot: 221,
            },
        ),
        (2947, ParsedOp::Dup),
        (
            2948,
            ParsedOp::CallDirect4ValueStoreDead {
                callee_slot: 221,
                upvalue_slot: 21,
                resume_pc: 2952,
            },
        ),
        (2952, ParsedOp::PushI32(1)),
    ];

    rewrite_call_direct4_value_store_dead_publication_suffix(&mut parsed);

    assert!(matches!(
        parsed.as_slice(),
        [
            (
                2945,
                ParsedOp::CallDirect4ValueStoreDead {
                    callee_slot: 221,
                    upvalue_slot: 21,
                    resume_pc: 2952,
                }
            ),
            (2952, ParsedOp::PushI32(1))
        ]
    ));
}

#[test]
fn scanner_call1_void_object_prop_arg_rewrites_to_stable_object_arg() {
    let mut parsed = vec![
        (3380, ParsedOp::LoadLocal(225)),
        (3395, ParsedOp::LoadLocal(226)),
        (3398, ParsedOp::GetPropOnObject(67)),
        (
            3401,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 225,
            },
        ),
        (3403, ParsedOp::Pop),
    ];

    rewrite_call_direct1_void_object_prop_arg(&mut parsed);

    assert!(matches!(
        parsed.as_slice(),
        [
            (3380, ParsedOp::LoadLocal(225)),
            (3395, ParsedOp::LoadLocal(226)),
            (3398, ParsedOp::StableHelperObjectPropArg { prop_idx: 67 }),
            (
                3401,
                ParsedOp::CallDirect {
                    arity: 1,
                    callee_slot: 225,
                }
            ),
            (3403, ParsedOp::Pop)
        ]
    ));
}

#[test]
fn scanner_jsdoc_comment_keep_chain_synthesizes_false_lhs() {
    let mut parsed = vec![
        (3039, ParsedOp::LoadLocal(213)),
        (3042, ParsedOp::InitLocal(118)),
        (3045, ParsedOp::LoadLocal(118)),
        (3048, ParsedOp::LoadLocal(203)),
        (
            3051,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 213,
            },
        ),
        (3053, ParsedOp::PushI32(42)),
        (3058, ParsedOp::StrictEq),
        (3059, ParsedOp::JumpIfFalseKeep(3085)),
        (3064, ParsedOp::Pop),
        (3065, ParsedOp::LoadLocal(213)),
        (3068, ParsedOp::InitLocal(119)),
        (3071, ParsedOp::LoadLocal(119)),
        (3074, ParsedOp::LoadLocal(203)),
        (3077, ParsedOp::PushI32(1)),
        (3082, ParsedOp::Add),
        (
            3083,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 213,
            },
        ),
        (3085, ParsedOp::PushI32(47)),
        (3090, ParsedOp::StrictNe),
        (3091, ParsedOp::InitLocal(37)),
        (3094, ParsedOp::PushBooleanLiteral(false)),
        (3095, ParsedOp::InitLocal(38)),
    ];

    rewrite_scanner_jsdoc_comment_keep_chain(&mut parsed);

    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (3059, ParsedOp::JumpIfFalse(13086)))));
    assert!(
        !parsed.iter().any(|entry| matches!(
            entry,
            (3064, ParsedOp::Pop) | (3059, ParsedOp::JumpIfFalseKeep(_))
        )),
        "private keep pop and keep branch should be consumed: {parsed:?}"
    );
    let jump_idx = parsed
        .iter()
        .position(|entry| matches!(entry, (13085, ParsedOp::Jump(3094))))
        .expect("true path should jump over synthetic false-path materialization");
    assert!(matches!(
        parsed[jump_idx - 3],
        (3085, ParsedOp::PushI32(47))
    ));
    assert!(matches!(parsed[jump_idx - 2], (3090, ParsedOp::StrictNe)));
    assert!(matches!(
        parsed[jump_idx - 1],
        (3091, ParsedOp::InitLocal(37))
    ));
    assert!(matches!(
        parsed[jump_idx + 1],
        (13086, ParsedOp::PushBooleanLiteral(true))
    ));
    assert!(matches!(
        parsed[jump_idx + 2],
        (13087, ParsedOp::InitLocal(37))
    ));
    assert!(matches!(
        parsed[jump_idx + 3],
        (3094, ParsedOp::PushBooleanLiteral(false))
    ));
}

#[test]
fn scanner_jsdoc_comment_closed_keep_chain_rewrites_to_final_false_branch() {
    let mut parsed = vec![
        (
            3132,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 213,
            },
        ),
        (3134, ParsedOp::InitLocal(40)),
        (3137, ParsedOp::LoadLocal(40)),
        (3140, ParsedOp::PushI32(42)),
        (3145, ParsedOp::StrictEq),
        (3146, ParsedOp::JumpIfFalseKeep(3172)),
        (3151, ParsedOp::Pop),
        (3152, ParsedOp::LoadLocal(213)),
        (3155, ParsedOp::InitLocal(121)),
        (3158, ParsedOp::LoadLocal(121)),
        (3161, ParsedOp::LoadLocal(203)),
        (3164, ParsedOp::PushI32(1)),
        (3169, ParsedOp::Add),
        (
            3170,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 213,
            },
        ),
        (3172, ParsedOp::PushI32(47)),
        (3177, ParsedOp::StrictEq),
        (3178, ParsedOp::JumpIfFalse(3208)),
        (3183, ParsedOp::LoadLocal(203)),
    ];

    rewrite_scanner_jsdoc_comment_closed_keep_chain(&mut parsed);

    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (3146, ParsedOp::JumpIfFalse(3208)))));
    assert!(
        !parsed.iter().any(|entry| matches!(
            entry,
            (3151, ParsedOp::Pop) | (3146, ParsedOp::JumpIfFalseKeep(_))
        )),
        "closed keep branch should consume the private pop and branch to final false: {parsed:?}"
    );
    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (3178, ParsedOp::JumpIfFalse(3208)))));
}

#[test]
fn scanner_jsdoc_token_return_keep_chain_rewrites_to_call_false_branch() {
    let mut parsed = vec![
        (3276, ParsedOp::LoadLocal(37)),
        (3279, ParsedOp::JumpIfFalseKeep(3290)),
        (3284, ParsedOp::Pop),
        (
            3285,
            ParsedOp::StableObjectUpvaluePreload {
                upvalue_slot: 23,
                local_slot: 223,
            },
        ),
        (3291, ParsedOp::LoadLocal(223)),
        (3294, ParsedOp::InitLocal(123)),
        (3297, ParsedOp::LoadLocal(123)),
        (
            3300,
            ParsedOp::CallDirect {
                arity: 0,
                callee_slot: 223,
            },
        ),
        (3302, ParsedOp::JumpIfFalse(3321)),
        (3307, ParsedOp::LoadLocal(205)),
        (3310, ParsedOp::PushI32(2)),
        (3315, ParsedOp::BitOr),
        (3316, ParsedOp::Dup),
        (3317, ParsedOp::StoreLocal(205)),
        (3320, ParsedOp::Pop),
        (3321, ParsedOp::LoadLocal(221)),
    ];

    rewrite_scanner_jsdoc_token_return_keep_chain(&mut parsed);

    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (3279, ParsedOp::JumpIfFalse(3321)))));
    assert!(
        !parsed.iter().any(|entry| matches!(
            entry,
            (3284, ParsedOp::Pop) | (3279, ParsedOp::JumpIfFalseKeep(_))
        )),
        "token-return keep branch should consume the private pop: {parsed:?}"
    );
    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (3302, ParsedOp::JumpIfFalse(3321)))));
}

#[test]
fn scanner_hex_prefix_keep_chain_rewrites_range_and_or_branches() {
    let mut parsed = vec![
        (3544, ParsedOp::LoadLocal(203)),
        (3547, ParsedOp::PushI32(2)),
        (3552, ParsedOp::Add),
        (3553, ParsedOp::LoadLocal(207)),
        (3556, ParsedOp::Lt),
        (3557, ParsedOp::JumpIfFalseKeep(3609)),
        (3562, ParsedOp::Pop),
        (3563, ParsedOp::LoadLocal(213)),
        (3566, ParsedOp::InitLocal(127)),
        (3569, ParsedOp::LoadLocal(127)),
        (3572, ParsedOp::LoadLocal(203)),
        (3575, ParsedOp::PushI32(1)),
        (3580, ParsedOp::Add),
        (
            3581,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 213,
            },
        ),
        (3583, ParsedOp::PushI32(88)),
        (3588, ParsedOp::StrictEq),
        (3589, ParsedOp::JumpIfTrueKeep(3615)),
        (3594, ParsedOp::Pop),
        (3595, ParsedOp::LoadLocal(213)),
        (3598, ParsedOp::InitLocal(128)),
        (3601, ParsedOp::LoadLocal(128)),
        (3604, ParsedOp::LoadLocal(203)),
        (3607, ParsedOp::PushI32(1)),
        (3612, ParsedOp::Add),
        (
            3613,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 213,
            },
        ),
        (3615, ParsedOp::PushI32(120)),
        (3620, ParsedOp::StrictEq),
        (3621, ParsedOp::JumpIfFalse(3756)),
        (3626, ParsedOp::LoadLocal(203)),
    ];

    rewrite_scanner_numeric_prefix_keep_chain(&mut parsed);

    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (3557, ParsedOp::JumpIfFalse(3756)))));
    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (3589, ParsedOp::JumpIfTrue(3626)))));
    assert!(
        !parsed.iter().any(|entry| matches!(
            entry,
            (3562, ParsedOp::Pop)
                | (3594, ParsedOp::Pop)
                | (3557, ParsedOp::JumpIfFalseKeep(_))
                | (3589, ParsedOp::JumpIfTrueKeep(_))
        )),
        "hex prefix keep branches should consume private pops: {parsed:?}"
    );
    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (3621, ParsedOp::JumpIfFalse(3756)))));
}

#[test]
fn scanner_binary_prefix_keep_chain_rewrites_range_and_or_branches() {
    let mut parsed = vec![
        (3756, ParsedOp::LoadLocal(203)),
        (3759, ParsedOp::PushI32(2)),
        (3764, ParsedOp::Add),
        (3765, ParsedOp::LoadLocal(207)),
        (3768, ParsedOp::Lt),
        (3769, ParsedOp::JumpIfFalseKeep(3821)),
        (3774, ParsedOp::Pop),
        (3775, ParsedOp::LoadLocal(213)),
        (3778, ParsedOp::InitLocal(132)),
        (3781, ParsedOp::LoadLocal(132)),
        (3784, ParsedOp::LoadLocal(203)),
        (3787, ParsedOp::PushI32(1)),
        (3792, ParsedOp::Add),
        (
            3793,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 213,
            },
        ),
        (3795, ParsedOp::PushI32(66)),
        (3800, ParsedOp::StrictEq),
        (3801, ParsedOp::JumpIfTrueKeep(3827)),
        (3806, ParsedOp::Pop),
        (3807, ParsedOp::LoadLocal(213)),
        (3810, ParsedOp::InitLocal(133)),
        (3813, ParsedOp::LoadLocal(133)),
        (3816, ParsedOp::LoadLocal(203)),
        (3819, ParsedOp::PushI32(1)),
        (3824, ParsedOp::Add),
        (
            3825,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 213,
            },
        ),
        (3827, ParsedOp::PushI32(98)),
        (3832, ParsedOp::StrictEq),
        (3833, ParsedOp::JumpIfFalse(3958)),
        (3838, ParsedOp::LoadLocal(203)),
    ];

    rewrite_scanner_numeric_prefix_keep_chain(&mut parsed);

    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (3769, ParsedOp::JumpIfFalse(3958)))));
    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (3801, ParsedOp::JumpIfTrue(3838)))));
    assert!(
        !parsed.iter().any(|entry| matches!(
            entry,
            (3774, ParsedOp::Pop)
                | (3806, ParsedOp::Pop)
                | (3769, ParsedOp::JumpIfFalseKeep(_))
                | (3801, ParsedOp::JumpIfTrueKeep(_))
        )),
        "binary prefix keep branches should consume private pops: {parsed:?}"
    );
    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (3833, ParsedOp::JumpIfFalse(3958)))));
}

#[test]
fn scanner_octal_prefix_keep_chain_rewrites_range_and_or_branches() {
    let mut parsed = vec![
        (3961, ParsedOp::LoadLocal(203)),
        (3964, ParsedOp::PushI32(2)),
        (3969, ParsedOp::Add),
        (3970, ParsedOp::LoadLocal(207)),
        (3973, ParsedOp::Lt),
        (3974, ParsedOp::JumpIfFalseKeep(4026)),
        (3979, ParsedOp::Pop),
        (3980, ParsedOp::LoadLocal(213)),
        (3983, ParsedOp::InitLocal(137)),
        (3986, ParsedOp::LoadLocal(137)),
        (3989, ParsedOp::LoadLocal(203)),
        (3992, ParsedOp::PushI32(1)),
        (3997, ParsedOp::Add),
        (
            3998,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 213,
            },
        ),
        (4000, ParsedOp::PushI32(79)),
        (4005, ParsedOp::StrictEq),
        (4006, ParsedOp::JumpIfTrueKeep(4032)),
        (4011, ParsedOp::Pop),
        (4012, ParsedOp::LoadLocal(213)),
        (4015, ParsedOp::InitLocal(138)),
        (4018, ParsedOp::LoadLocal(138)),
        (4021, ParsedOp::LoadLocal(203)),
        (4024, ParsedOp::PushI32(1)),
        (4029, ParsedOp::Add),
        (
            4030,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 213,
            },
        ),
        (4032, ParsedOp::PushI32(111)),
        (4037, ParsedOp::StrictEq),
        (4038, ParsedOp::JumpIfFalse(4163)),
        (4043, ParsedOp::LoadLocal(203)),
    ];

    rewrite_scanner_numeric_prefix_keep_chain(&mut parsed);

    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (3974, ParsedOp::JumpIfFalse(4163)))));
    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (4006, ParsedOp::JumpIfTrue(4043)))));
    assert!(
        !parsed.iter().any(|entry| matches!(
            entry,
            (3979, ParsedOp::Pop)
                | (4011, ParsedOp::Pop)
                | (3974, ParsedOp::JumpIfFalseKeep(_))
                | (4006, ParsedOp::JumpIfTrueKeep(_))
        )),
        "octal prefix keep branches should consume private pops: {parsed:?}"
    );
    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (4038, ParsedOp::JumpIfFalse(4163)))));
}

#[test]
fn scanner_languagevariant_regex_comment_keep_chain_rewrites_false_arms() {
    let mut parsed = vec![
        (4495, ParsedOp::LoadLocal(232)),
        (4504, ParsedOp::PushI32(1)),
        (4509, ParsedOp::StrictEq),
        (4510, ParsedOp::JumpIfFalseKeep(4516)),
        (4515, ParsedOp::Pop),
        (4516, ParsedOp::LoadLocal(213)),
        (4519, ParsedOp::InitLocal(149)),
        (4522, ParsedOp::LoadLocal(149)),
        (4525, ParsedOp::LoadLocal(203)),
        (4528, ParsedOp::PushI32(1)),
        (4533, ParsedOp::Add),
        (
            4534,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 213,
            },
        ),
        (4536, ParsedOp::PushI32(47)),
        (4541, ParsedOp::StrictEq),
        (4542, ParsedOp::JumpIfFalseKeep(4548)),
        (4547, ParsedOp::Pop),
        (4548, ParsedOp::LoadLocal(213)),
        (4551, ParsedOp::InitLocal(150)),
        (4554, ParsedOp::LoadLocal(150)),
        (4557, ParsedOp::LoadLocal(203)),
        (4560, ParsedOp::PushI32(2)),
        (4565, ParsedOp::Add),
        (
            4566,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 213,
            },
        ),
        (4568, ParsedOp::PushI32(42)),
        (4573, ParsedOp::StrictNe),
        (4574, ParsedOp::JumpIfFalse(4603)),
        (4579, ParsedOp::LoadLocal(203)),
    ];

    rewrite_scanner_languagevariant_regex_comment_keep_chain(&mut parsed);

    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (4510, ParsedOp::JumpIfFalse(4603)))));
    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (4542, ParsedOp::JumpIfFalse(4603)))));
    assert!(
        !parsed.iter().any(|entry| matches!(
            entry,
            (4515, ParsedOp::Pop)
                | (4547, ParsedOp::Pop)
                | (4510, ParsedOp::JumpIfFalseKeep(_))
                | (4542, ParsedOp::JumpIfFalseKeep(_))
        )),
        "languageVariant regex-comment keep branches should consume private pops: {parsed:?}"
    );
    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (4574, ParsedOp::JumpIfFalse(4603)))));
}

#[test]
fn scanner_dot_nondigit_keep_chain_rewrites_to_tail_false_branch() {
    let mut parsed = vec![
        (5030, ParsedOp::LoadLocal(213)),
        (5033, ParsedOp::InitLocal(160)),
        (5036, ParsedOp::LoadLocal(160)),
        (5039, ParsedOp::LoadLocal(203)),
        (5042, ParsedOp::PushI32(1)),
        (5047, ParsedOp::Add),
        (
            5048,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 213,
            },
        ),
        (5050, ParsedOp::PushI32(46)),
        (5055, ParsedOp::StrictEq),
        (5056, ParsedOp::JumpIfFalseKeep(5062)),
        (5061, ParsedOp::Pop),
        (5062, ParsedOp::LoadLocal(218)),
        (5065, ParsedOp::InitLocal(161)),
        (5068, ParsedOp::LoadLocal(161)),
        (5071, ParsedOp::LoadLocal(213)),
        (5074, ParsedOp::InitLocal(162)),
        (5077, ParsedOp::LoadLocal(162)),
        (5080, ParsedOp::LoadLocal(203)),
        (5083, ParsedOp::PushI32(2)),
        (5088, ParsedOp::Add),
        (
            5089,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 213,
            },
        ),
        (
            5091,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 218,
            },
        ),
        (5093, ParsedOp::Not),
        (5094, ParsedOp::JumpIfFalse(5123)),
        (5099, ParsedOp::LoadLocal(203)),
    ];

    rewrite_scanner_dot_nondigit_keep_chain(&mut parsed);

    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (5056, ParsedOp::JumpIfFalse(5123)))));
    assert!(
        !parsed.iter().any(|entry| matches!(
            entry,
            (5061, ParsedOp::Pop) | (5056, ParsedOp::JumpIfFalseKeep(_))
        )),
        "dot non-digit keep branch should consume the private pop: {parsed:?}"
    );
    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (5094, ParsedOp::JumpIfFalse(5123)))));
}

#[test]
fn scanner_extended_unicode_identifier_keep_chain_rewrites_range_false() {
    let mut parsed = vec![
        (5824, ParsedOp::LoadLocal(233)),
        (5827, ParsedOp::InitLocal(172)),
        (5830, ParsedOp::LoadLocal(172)),
        (
            5839,
            ParsedOp::CallDirect {
                arity: 0,
                callee_slot: 233,
            },
        ),
        (5841, ParsedOp::InitLocal(2)),
        (5844, ParsedOp::LoadLocal(2)),
        (5847, ParsedOp::PushI32(0)),
        (5852, ParsedOp::Ge),
        (5853, ParsedOp::JumpIfFalseKeep(5859)),
        (5858, ParsedOp::Pop),
        (5859, ParsedOp::LoadLocal(234)),
        (5862, ParsedOp::InitLocal(173)),
        (5865, ParsedOp::LoadLocal(173)),
        (5874, ParsedOp::LoadLocal(2)),
        (5877, ParsedOp::LoadLocal(235)),
        (5880, ParsedOp::InitLocal(235)),
        (5883, ParsedOp::LoadLocal(235)),
        (
            5886,
            ParsedOp::CallDirect {
                arity: 2,
                callee_slot: 234,
            },
        ),
        (5888, ParsedOp::JumpIfFalse(5949)),
        (5893, ParsedOp::LoadLocal(236)),
    ];

    rewrite_scanner_extended_unicode_identifier_keep_chain(&mut parsed);

    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (5853, ParsedOp::JumpIfFalse(5949)))));
    assert!(
        !parsed.iter().any(|entry| matches!(
            entry,
            (5858, ParsedOp::Pop) | (5853, ParsedOp::JumpIfFalseKeep(_))
        )),
        "extended unicode identifier keep branch should consume the private pop: {parsed:?}"
    );
    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (5888, ParsedOp::JumpIfFalse(5949)))));
}

#[test]
fn scanner_extended_unicode_identifier_keep_chain_rewrites_stable_preload_shape() {
    let mut parsed = vec![
        (
            5824,
            ParsedOp::StableObjectUpvaluePreload {
                upvalue_slot: 33,
                local_slot: 233,
            },
        ),
        (5830, ParsedOp::LoadLocal(233)),
        (5833, ParsedOp::InitLocal(172)),
        (5836, ParsedOp::LoadLocal(172)),
        (
            5839,
            ParsedOp::CallDirect {
                arity: 0,
                callee_slot: 233,
            },
        ),
        (5841, ParsedOp::InitLocal(2)),
        (5844, ParsedOp::LoadLocal(2)),
        (5847, ParsedOp::PushI32(0)),
        (5852, ParsedOp::Ge),
        (5853, ParsedOp::JumpIfFalseKeep(5859)),
        (5858, ParsedOp::Pop),
        (
            5859,
            ParsedOp::StableObjectUpvaluePreload {
                upvalue_slot: 34,
                local_slot: 234,
            },
        ),
        (5865, ParsedOp::LoadLocal(234)),
        (5868, ParsedOp::InitLocal(173)),
        (5871, ParsedOp::LoadLocal(173)),
        (5874, ParsedOp::LoadLocal(2)),
        (
            5877,
            ParsedOp::StableNumericUpvaluePreload {
                upvalue_slot: 35,
                local_slot: 235,
            },
        ),
        (5883, ParsedOp::LoadLocal(235)),
        (
            5886,
            ParsedOp::CallDirect {
                arity: 2,
                callee_slot: 234,
            },
        ),
        (5888, ParsedOp::JumpIfFalse(5949)),
        (5893, ParsedOp::LoadLocal(236)),
    ];

    rewrite_scanner_extended_unicode_identifier_keep_chain(&mut parsed);

    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (5853, ParsedOp::JumpIfFalse(5949)))));
    assert!(
        !parsed.iter().any(|entry| matches!(
            entry,
            (5858, ParsedOp::Pop) | (5853, ParsedOp::JumpIfFalseKeep(_))
        )),
        "stable preload extended unicode keep branch should consume the private pop: {parsed:?}"
    );
    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (5888, ParsedOp::JumpIfFalse(5949)))));
}

#[test]
fn scanner_extended_unicode_identifier_keep_chain_rewrites_direct_language_local_shape() {
    let mut parsed = vec![
        (6298, ParsedOp::LoadLocal(233)),
        (6301, ParsedOp::InitLocal(184)),
        (6304, ParsedOp::LoadLocal(184)),
        (
            6307,
            ParsedOp::CallDirect {
                arity: 0,
                callee_slot: 233,
            },
        ),
        (6309, ParsedOp::InitLocal(77)),
        (6312, ParsedOp::LoadLocal(77)),
        (6315, ParsedOp::PushI32(0)),
        (6320, ParsedOp::Ge),
        (6321, ParsedOp::JumpIfFalseKeep(6327)),
        (6326, ParsedOp::Pop),
        (6327, ParsedOp::LoadLocal(234)),
        (6330, ParsedOp::InitLocal(185)),
        (6333, ParsedOp::LoadLocal(185)),
        (6336, ParsedOp::LoadLocal(77)),
        (6339, ParsedOp::LoadLocal(235)),
        (
            6342,
            ParsedOp::CallDirect {
                arity: 2,
                callee_slot: 234,
            },
        ),
        (6344, ParsedOp::JumpIfFalse(6392)),
        (6349, ParsedOp::PushI32(81)),
    ];

    rewrite_scanner_extended_unicode_identifier_keep_chain(&mut parsed);

    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (6321, ParsedOp::JumpIfFalse(6392)))));
    assert!(
        !parsed.iter().any(|entry| matches!(
            entry,
            (6326, ParsedOp::Pop) | (6321, ParsedOp::JumpIfFalseKeep(_))
        )),
        "direct-language extended unicode keep branch should consume the private pop: {parsed:?}"
    );
    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (6344, ParsedOp::JumpIfFalse(6392)))));
}

#[test]
fn scanner_peek_unicode_identifier_keep_chain_rewrites_stable_preload_shape() {
    let mut parsed = vec![
        (
            5956,
            ParsedOp::StableObjectUpvaluePreload {
                upvalue_slot: 39,
                local_slot: 239,
            },
        ),
        (5962, ParsedOp::LoadLocal(239)),
        (5965, ParsedOp::InitLocal(177)),
        (5968, ParsedOp::LoadLocal(177)),
        (
            5971,
            ParsedOp::CallDirect {
                arity: 0,
                callee_slot: 239,
            },
        ),
        (5973, ParsedOp::InitLocal(3)),
        (5976, ParsedOp::LoadLocal(3)),
        (5979, ParsedOp::PushI32(0)),
        (5984, ParsedOp::Ge),
        (5985, ParsedOp::JumpIfFalseKeep(5991)),
        (5990, ParsedOp::Pop),
        (5991, ParsedOp::LoadLocal(234)),
        (5994, ParsedOp::InitLocal(178)),
        (5997, ParsedOp::LoadLocal(178)),
        (6000, ParsedOp::LoadLocal(3)),
        (6003, ParsedOp::LoadLocal(235)),
        (
            6006,
            ParsedOp::CallDirect {
                arity: 2,
                callee_slot: 234,
            },
        ),
        (6008, ParsedOp::JumpIfFalse(6132)),
        (6013, ParsedOp::LoadLocal(203)),
    ];

    rewrite_scanner_peek_unicode_identifier_keep_chain(&mut parsed);

    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (5985, ParsedOp::JumpIfFalse(6132)))));
    assert!(
        !parsed.iter().any(|entry| matches!(
            entry,
            (5990, ParsedOp::Pop) | (5985, ParsedOp::JumpIfFalseKeep(_))
        )),
        "peek unicode identifier keep branch should consume the private pop: {parsed:?}"
    );
    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (6008, ParsedOp::JumpIfFalse(6132)))));
}

#[test]
fn scanner_charcode_shape_retains_generic_deopt_obligation() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(88)),
        (6, ParsedOp::Lt),
        (7, ParsedOp::JumpIfFalse(196)),
        (16, ParsedOp::LoadLocal(91)),
        (19, ParsedOp::LoadLocal(88)),
        (
            22,
            ParsedOp::CallDirectLeaf {
                callee_slot: 91,
                leaf: DirectCallLeaf::CapturedStringCharCodeAt { cell_ptr: 1 },
            },
        ),
        (42, ParsedOp::LoadLocal(92)),
        (45, ParsedOp::LoadLocal(88)),
        (
            48,
            ParsedOp::CallDirectLeaf {
                callee_slot: 92,
                leaf: DirectCallLeaf::CapturedStringCharCodeAt { cell_ptr: 1 },
            },
        ),
        (
            150,
            ParsedOp::StableObjectUpvaluePreload {
                upvalue_slot: 19,
                local_slot: 93,
            },
        ),
        (153, ParsedOp::InitLocal(93)),
        (156, ParsedOp::LoadLocal(93)),
        (159, ParsedOp::LoadLocal(40)),
        (
            162,
            ParsedOp::CallDirectLeaf {
                callee_slot: 93,
                leaf: DirectCallLeaf::ScannerLineBreakPredicate,
            },
        ),
        (164, ParsedOp::JumpIfFalse(196)),
    ];

    assert!(osr_region_may_deopt(&parsed));

    let mut unrelated = parsed.clone();
    unrelated.push((170, ParsedOp::GetPropOnObject(1)));
    assert!(osr_region_may_deopt(&unrelated));
}

#[test]
fn scanner_predicate_rewrite_materializes_ascii_word_predicate() {
    let mut parsed = vec![
        (30, ParsedOp::LoadLocal(8)),
        (33, ParsedOp::PushI32(95)),
        (38, ParsedOp::StrictEq),
        (39, ParsedOp::JumpIfTrueKeep(64)),
        (44, ParsedOp::Pop),
        (45, ParsedOp::LoadLocal(8)),
        (48, ParsedOp::PushI32(48)),
        (53, ParsedOp::Ge),
        (54, ParsedOp::JumpIfFalseKeep(64)),
        (59, ParsedOp::Pop),
        (60, ParsedOp::LoadLocal(8)),
        (63, ParsedOp::PushI32(57)),
        (68, ParsedOp::Le),
        (69, ParsedOp::JumpIfTrueKeep(94)),
        (74, ParsedOp::Pop),
        (75, ParsedOp::LoadLocal(8)),
        (78, ParsedOp::PushI32(65)),
        (83, ParsedOp::Ge),
        (84, ParsedOp::JumpIfFalseKeep(94)),
        (89, ParsedOp::Pop),
        (90, ParsedOp::LoadLocal(8)),
        (93, ParsedOp::PushI32(90)),
        (98, ParsedOp::Le),
        (99, ParsedOp::JumpIfTrueKeep(124)),
        (104, ParsedOp::Pop),
        (105, ParsedOp::LoadLocal(8)),
        (108, ParsedOp::PushI32(97)),
        (113, ParsedOp::Ge),
        (114, ParsedOp::JumpIfFalseKeep(124)),
        (119, ParsedOp::Pop),
        (120, ParsedOp::LoadLocal(8)),
        (123, ParsedOp::PushI32(122)),
        (128, ParsedOp::Le),
        (129, ParsedOp::InitLocal(9)),
        (132, ParsedOp::LoadLocal(9)),
        (135, ParsedOp::JumpIfFalse(176)),
    ];

    rewrite_scanner_ascii_word_predicate(&mut parsed);

    assert!(matches!(
        parsed.as_slice(),
        [
            (
                30,
                ParsedOp::ScannerAsciiWordPredicate {
                    tested_slot: 8,
                    materialized_slot: 9
                }
            ),
            (132, ParsedOp::LoadLocal(9)),
            (135, ParsedOp::JumpIfFalse(176))
        ]
    ));
}

#[test]
fn scanner_predicate_rewrite_materializes_ascii_word_direct_branch() {
    let mut parsed = vec![
        (30, ParsedOp::LoadLocal(6)),
        (33, ParsedOp::PushI32(48)),
        (38, ParsedOp::Ge),
        (39, ParsedOp::JumpIfFalseKeep(54)),
        (44, ParsedOp::Pop),
        (45, ParsedOp::LoadLocal(6)),
        (48, ParsedOp::PushI32(57)),
        (53, ParsedOp::Le),
        (54, ParsedOp::JumpIfTrueKeep(144)),
        (59, ParsedOp::Pop),
        (60, ParsedOp::LoadLocal(6)),
        (63, ParsedOp::PushI32(65)),
        (68, ParsedOp::Ge),
        (69, ParsedOp::JumpIfFalseKeep(84)),
        (74, ParsedOp::Pop),
        (75, ParsedOp::LoadLocal(6)),
        (78, ParsedOp::PushI32(90)),
        (83, ParsedOp::Le),
        (84, ParsedOp::JumpIfTrueKeep(144)),
        (89, ParsedOp::Pop),
        (90, ParsedOp::LoadLocal(6)),
        (93, ParsedOp::PushI32(97)),
        (98, ParsedOp::Ge),
        (99, ParsedOp::JumpIfFalseKeep(114)),
        (104, ParsedOp::Pop),
        (105, ParsedOp::LoadLocal(6)),
        (108, ParsedOp::PushI32(122)),
        (113, ParsedOp::Le),
        (114, ParsedOp::JumpIfTrueKeep(144)),
        (119, ParsedOp::Pop),
        (120, ParsedOp::LoadLocal(6)),
        (123, ParsedOp::PushI32(95)),
        (128, ParsedOp::StrictEq),
        (129, ParsedOp::JumpIfFalse(200)),
    ];
    let locals = (0..10)
        .map(|slot| LocalDescriptor {
            name: if slot == 9 {
                "<update.old>".to_string()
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

    rewrite_scanner_ascii_word_predicate_branch(&mut parsed, &locals);

    assert!(matches!(
        parsed.as_slice(),
        [
            (
                30,
                ParsedOp::ScannerAsciiWordPredicate {
                    tested_slot: 6,
                    materialized_slot: 9
                }
            ),
            (31, ParsedOp::LoadLocal(9)),
            (129, ParsedOp::JumpIfFalse(200))
        ]
    ));
}

#[test]
fn scanner_predicate_rewrite_uses_stack_value_without_synthetic_local() {
    let mut parsed = vec![
        (30, ParsedOp::LoadLocal(6)),
        (33, ParsedOp::PushI32(48)),
        (38, ParsedOp::Ge),
        (39, ParsedOp::JumpIfFalseKeep(54)),
        (44, ParsedOp::Pop),
        (45, ParsedOp::LoadLocal(6)),
        (48, ParsedOp::PushI32(57)),
        (53, ParsedOp::Le),
        (54, ParsedOp::JumpIfTrueKeep(84)),
        (59, ParsedOp::Pop),
        (60, ParsedOp::LoadLocal(6)),
        (63, ParsedOp::PushI32(65)),
        (68, ParsedOp::Ge),
        (69, ParsedOp::JumpIfFalseKeep(84)),
        (74, ParsedOp::Pop),
        (75, ParsedOp::LoadLocal(6)),
        (78, ParsedOp::PushI32(90)),
        (83, ParsedOp::Le),
        (84, ParsedOp::JumpIfTrueKeep(114)),
        (89, ParsedOp::Pop),
        (90, ParsedOp::LoadLocal(6)),
        (93, ParsedOp::PushI32(97)),
        (98, ParsedOp::Ge),
        (99, ParsedOp::JumpIfFalseKeep(114)),
        (104, ParsedOp::Pop),
        (105, ParsedOp::LoadLocal(6)),
        (108, ParsedOp::PushI32(122)),
        (113, ParsedOp::Le),
        (114, ParsedOp::JumpIfTrueKeep(144)),
        (119, ParsedOp::Pop),
        (120, ParsedOp::LoadLocal(6)),
        (123, ParsedOp::PushI32(95)),
        (128, ParsedOp::StrictEq),
        (129, ParsedOp::JumpIfFalse(200)),
    ];

    rewrite_scanner_ascii_word_predicate_stack_branch(&mut parsed);

    assert_eq!(
        parsed,
        vec![
            (
                30,
                ParsedOp::ScannerAsciiWordPredicatePush { tested_slot: 6 }
            ),
            (129, ParsedOp::JumpIfFalse(200)),
        ]
    );
}

#[test]
fn scanner_predicate_materialized_slot_enters_boolean_domain() {
    let parsed = vec![
        (
            30,
            ParsedOp::ScannerAsciiWordPredicate {
                tested_slot: 6,
                materialized_slot: 7,
            },
        ),
        (31, ParsedOp::LoadLocal(7)),
        (129, ParsedOp::JumpIfFalse(200)),
    ];

    assert_eq!(mixed_domain_slots(&parsed, &[]).boolean_slots, vec![7]);
    assert!(!mixed_domain_slots(&parsed, &[]).f64_slots.contains(&7));
}

#[test]
fn scanner_predicate_rewrite_materializes_ascii_linebreak_predicate() {
    let mut parsed = vec![
        (30, ParsedOp::LoadLocal(8)),
        (33, ParsedOp::PushI32(10)),
        (38, ParsedOp::StrictEq),
        (39, ParsedOp::JumpIfTrueKeep(64)),
        (44, ParsedOp::Pop),
        (45, ParsedOp::LoadLocal(8)),
        (48, ParsedOp::PushI32(13)),
        (53, ParsedOp::StrictEq),
        (54, ParsedOp::JumpIfTrueKeep(79)),
        (59, ParsedOp::Pop),
        (60, ParsedOp::LoadLocal(8)),
        (63, ParsedOp::PushI32(8232)),
        (68, ParsedOp::StrictEq),
        (69, ParsedOp::JumpIfTrueKeep(94)),
        (74, ParsedOp::Pop),
        (75, ParsedOp::LoadLocal(8)),
        (78, ParsedOp::PushI32(8233)),
        (83, ParsedOp::StrictEq),
        (84, ParsedOp::InitLocal(9)),
        (87, ParsedOp::LoadLocal(9)),
        (90, ParsedOp::JumpIfFalse(176)),
    ];

    rewrite_scanner_ascii_linebreak_predicate(&mut parsed);

    assert!(matches!(
        parsed.as_slice(),
        [
            (
                30,
                ParsedOp::ScannerAsciiLineBreakPredicate {
                    tested_slot: 8,
                    materialized_slot: 9
                }
            ),
            (87, ParsedOp::LoadLocal(9)),
            (90, ParsedOp::JumpIfFalse(176))
        ]
    ));
}

#[test]
fn scanner_predicate_rewrite_materializes_ascii_ident_direct_branch() {
    let mut parsed = vec![
        (30, ParsedOp::LoadLocal(6)),
        (33, ParsedOp::PushI32(48)),
        (38, ParsedOp::Ge),
        (39, ParsedOp::JumpIfFalseKeep(54)),
        (44, ParsedOp::Pop),
        (45, ParsedOp::LoadLocal(6)),
        (48, ParsedOp::PushI32(57)),
        (53, ParsedOp::Le),
        (54, ParsedOp::JumpIfTrueKeep(144)),
        (59, ParsedOp::Pop),
        (60, ParsedOp::LoadLocal(6)),
        (63, ParsedOp::PushI32(65)),
        (68, ParsedOp::Ge),
        (69, ParsedOp::JumpIfFalseKeep(84)),
        (74, ParsedOp::Pop),
        (75, ParsedOp::LoadLocal(6)),
        (78, ParsedOp::PushI32(90)),
        (83, ParsedOp::Le),
        (84, ParsedOp::JumpIfTrueKeep(144)),
        (89, ParsedOp::Pop),
        (90, ParsedOp::LoadLocal(6)),
        (93, ParsedOp::PushI32(97)),
        (98, ParsedOp::Ge),
        (99, ParsedOp::JumpIfFalseKeep(114)),
        (104, ParsedOp::Pop),
        (105, ParsedOp::LoadLocal(6)),
        (108, ParsedOp::PushI32(122)),
        (113, ParsedOp::Le),
        (114, ParsedOp::JumpIfTrueKeep(144)),
        (119, ParsedOp::Pop),
        (120, ParsedOp::LoadLocal(6)),
        (123, ParsedOp::PushI32(45)),
        (128, ParsedOp::StrictEq),
        (129, ParsedOp::JumpIfTrueKeep(144)),
        (134, ParsedOp::Pop),
        (135, ParsedOp::LoadLocal(6)),
        (138, ParsedOp::PushI32(95)),
        (143, ParsedOp::StrictEq),
        (144, ParsedOp::JumpIfFalse(200)),
    ];
    let locals = (0..10)
        .map(|slot| LocalDescriptor {
            name: if slot == 9 {
                "<update.old>".to_string()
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

    rewrite_scanner_ascii_ident_predicate_branch(&mut parsed, &locals);

    assert!(matches!(
        parsed.as_slice(),
        [
            (
                30,
                ParsedOp::ScannerAsciiIdentPredicate {
                    tested_slot: 6,
                    materialized_slot: 9
                }
            ),
            (31, ParsedOp::LoadLocal(9)),
            (144, ParsedOp::JumpIfFalse(200))
        ]
    ));
}

#[test]
fn scanner_predicate_keep_chain_rejects_single_keep() {
    let parsed = vec![
        (30, ParsedOp::LoadLocal(8)),
        (33, ParsedOp::PushI32(95)),
        (38, ParsedOp::StrictEq),
        (39, ParsedOp::JumpIfTrueKeep(64)),
        (44, ParsedOp::Pop),
        (45, ParsedOp::LoadLocal(8)),
        (48, ParsedOp::InitLocal(9)),
    ];

    assert_eq!(scanner_predicate_keep_chain(&parsed, 3), None);
}

#[test]
fn scanner_ascii_identifier_start_predicate_materializes_exact_dollar_shape() {
    let mut parsed = vec![
        (30, ParsedOp::LoadLocal(2)),
        (33, ParsedOp::PushI32(36)),
        (38, ParsedOp::StrictEq),
        (39, ParsedOp::JumpIfTrueKeep(54)),
        (44, ParsedOp::Pop),
        (45, ParsedOp::LoadLocal(2)),
        (48, ParsedOp::PushI32(95)),
        (53, ParsedOp::StrictEq),
        (54, ParsedOp::JumpIfTrueKeep(84)),
        (59, ParsedOp::Pop),
        (60, ParsedOp::LoadLocal(2)),
        (63, ParsedOp::PushI32(65)),
        (68, ParsedOp::Ge),
        (69, ParsedOp::JumpIfFalseKeep(84)),
        (74, ParsedOp::Pop),
        (75, ParsedOp::LoadLocal(2)),
        (78, ParsedOp::PushI32(90)),
        (83, ParsedOp::Le),
        (84, ParsedOp::JumpIfTrueKeep(114)),
        (89, ParsedOp::Pop),
        (90, ParsedOp::LoadLocal(2)),
        (93, ParsedOp::PushI32(97)),
        (98, ParsedOp::Ge),
        (99, ParsedOp::JumpIfFalseKeep(114)),
        (104, ParsedOp::Pop),
        (105, ParsedOp::LoadLocal(2)),
        (108, ParsedOp::PushI32(122)),
        (113, ParsedOp::Le),
        (114, ParsedOp::JumpIfTrueKeep(144)),
        (119, ParsedOp::InitLocal(3)),
    ];

    rewrite_scanner_ascii_identifier_start_predicate(&mut parsed);

    assert_eq!(
        parsed,
        vec![(
            30,
            ParsedOp::ScannerAsciiIdentifierStartPredicate {
                tested_slot: 2,
                materialized_slot: 3,
            },
        )]
    );
}

#[test]
fn scanner_ascii_identifier_start_predicate_rejects_hyphen_for_dollar() {
    let mut parsed = vec![
        (30, ParsedOp::LoadLocal(2)),
        (33, ParsedOp::PushI32(45)),
        (38, ParsedOp::StrictEq),
        (39, ParsedOp::JumpIfTrueKeep(54)),
        (44, ParsedOp::Pop),
        (45, ParsedOp::LoadLocal(2)),
        (48, ParsedOp::PushI32(95)),
        (53, ParsedOp::StrictEq),
        (54, ParsedOp::JumpIfTrueKeep(84)),
        (59, ParsedOp::Pop),
        (60, ParsedOp::LoadLocal(2)),
        (63, ParsedOp::PushI32(65)),
        (68, ParsedOp::Ge),
        (69, ParsedOp::JumpIfFalseKeep(84)),
        (74, ParsedOp::Pop),
        (75, ParsedOp::LoadLocal(2)),
        (78, ParsedOp::PushI32(90)),
        (83, ParsedOp::Le),
        (84, ParsedOp::JumpIfTrueKeep(114)),
        (89, ParsedOp::Pop),
        (90, ParsedOp::LoadLocal(2)),
        (93, ParsedOp::PushI32(97)),
        (98, ParsedOp::Ge),
        (99, ParsedOp::JumpIfFalseKeep(114)),
        (104, ParsedOp::Pop),
        (105, ParsedOp::LoadLocal(2)),
        (108, ParsedOp::PushI32(122)),
        (113, ParsedOp::Le),
        (114, ParsedOp::JumpIfTrueKeep(144)),
        (119, ParsedOp::InitLocal(3)),
    ];
    let original = parsed.clone();

    rewrite_scanner_ascii_identifier_start_predicate(&mut parsed);

    assert_eq!(parsed, original);
}

#[test]
fn scanner_predicate_materialization_contract_rejects_one_sided_chain() {
    let parsed = vec![
        (30, ParsedOp::LoadLocal(8)),
        (33, ParsedOp::PushI32(95)),
        (38, ParsedOp::StrictEq),
        (39, ParsedOp::JumpIfTrueKeep(64)),
        (44, ParsedOp::Pop),
        (45, ParsedOp::LoadLocal(8)),
        (48, ParsedOp::PushI32(48)),
        (53, ParsedOp::StrictEq),
        (54, ParsedOp::JumpIfTrueKeep(64)),
        (59, ParsedOp::InitLocal(9)),
    ];

    assert_eq!(scanner_predicate_materialization_contract(&parsed, 3), None);
}

#[test]
fn scanner_predicate_envelope_probe_names_surviving_chain() {
    std::env::set_var("CRUFT_LEJIT_SCANNER_PREDICATE_ENVELOPE_PROBE", "1");
    let mut parsed = vec![
        (30, ParsedOp::LoadLocal(8)),
        (33, ParsedOp::PushI32(95)),
        (38, ParsedOp::StrictEq),
        (39, ParsedOp::JumpIfTrueKeep(64)),
        (44, ParsedOp::Pop),
        (45, ParsedOp::LoadLocal(8)),
        (48, ParsedOp::PushI32(48)),
        (53, ParsedOp::Ge),
        (54, ParsedOp::JumpIfFalseKeep(64)),
        (59, ParsedOp::Pop),
        (60, ParsedOp::LoadLocal(8)),
        (63, ParsedOp::PushI32(57)),
        (68, ParsedOp::Le),
        (69, ParsedOp::JumpIfTrueKeep(94)),
        (74, ParsedOp::InitLocal(9)),
    ];

    rewrite_scanner_predicate_envelope_probe(&mut parsed);
    std::env::remove_var("CRUFT_LEJIT_SCANNER_PREDICATE_ENVELOPE_PROBE");

    let ParsedOp::ScannerPredicateEnvelope {
        first_keep_pc,
        keep_count,
        tested_slot,
        materialized_slot,
    } = parsed[3].1
    else {
        panic!("expected scanner predicate envelope probe");
    };
    assert_eq!(
        (first_keep_pc, keep_count, tested_slot, materialized_slot),
        (39, 3, 8, Some(9))
    );
}

#[test]
fn local_i32_predicate_jump_carrier_parses_as_source_blind_envelope() {
    let constants = rusty_js_bytecode::constants::ConstantsPool::new();
    let mut bc = Vec::new();
    bc.push(Op::LocalI32PredicateJump as u8);
    bc.extend_from_slice(&7u16.to_le_bytes());
    bc.extend_from_slice(&95i32.to_le_bytes());
    bc.push(Op::StrictEq as u8);
    bc.push(0);
    bc.push(Op::JumpIfTrue as u8);
    bc.extend_from_slice(&17i32.to_le_bytes());
    let target = bc.len() + 17;

    let parsed = parse_bytecode(&bc, &constants, &[]).expect("carrier should parse");
    assert_eq!(
        parsed,
        vec![
            (0, ParsedOp::LoadLocal(7)),
            (3, ParsedOp::PushI32(95)),
            (8, ParsedOp::StrictEq),
            (9, ParsedOp::JumpIfTrue(target)),
        ]
    );
}

#[test]
fn local_i32_predicate_cmp_backedge_restarts_the_carrier() {
    let mut parsed = vec![
        (0, ParsedOp::LoadLocal(7)),
        (3, ParsedOp::PushI32(95)),
        (8, ParsedOp::StrictEq),
        (9, ParsedOp::JumpIfTrue(31)),
        (20, ParsedOp::Jump(8)),
        (24, ParsedOp::Jump(9)),
        (4, ParsedOp::Jump(8)),
    ];

    normalize_local_i32_predicate_cmp_backedges(&mut parsed, &[8]);

    assert!(matches!(parsed[4], (20, ParsedOp::Jump(0))));
    assert!(matches!(parsed[5], (24, ParsedOp::Jump(9))));
    assert!(matches!(parsed[6], (4, ParsedOp::Jump(8))));
}

#[test]
fn local_i32_add_store_backedge_to_predicate_cmp_restarts_the_carrier() {
    let constants = rusty_js_bytecode::constants::ConstantsPool::new();
    let mut bc = Vec::new();
    bc.push(Op::LocalI32PredicateJump as u8);
    bc.extend_from_slice(&7u16.to_le_bytes());
    bc.extend_from_slice(&95i32.to_le_bytes());
    bc.push(Op::StrictEq as u8);
    bc.push(0);
    bc.push(Op::JumpIfTrue as u8);
    bc.extend_from_slice(&0i32.to_le_bytes());

    let add_start = bc.len();
    bc.push(Op::LocalI32AddStorePopJump as u8);
    bc.extend_from_slice(&1u16.to_le_bytes());
    bc.extend_from_slice(&1i32.to_le_bytes());
    bc.extend_from_slice(&1u16.to_le_bytes());
    bc.extend_from_slice(&[0; 5]);
    bc.push(Op::Jump as u8);
    let jump_end = add_start + 19;
    bc.extend_from_slice(&((8isize - jump_end as isize) as i32).to_le_bytes());

    let parsed = parse_bytecode(&bc, &constants, &[]).expect("carriers should parse");
    assert!(parsed.contains(&(add_start + 14, ParsedOp::Jump(0))));
}

#[test]
fn local_i32_predicate_jump_keep_carrier_preserves_pop_fallthrough() {
    let constants = rusty_js_bytecode::constants::ConstantsPool::new();
    let mut bc = Vec::new();
    bc.push(Op::LocalI32PredicateJumpKeep as u8);
    bc.extend_from_slice(&11u16.to_le_bytes());
    bc.extend_from_slice(&57i32.to_le_bytes());
    bc.push(Op::Le as u8);
    bc.push(0);
    bc.push(Op::JumpIfFalseKeep as u8);
    bc.extend_from_slice(&23i32.to_le_bytes());
    bc.push(Op::Pop as u8);

    let target = 14 + 23;

    let parsed = parse_bytecode(&bc, &constants, &[]).expect("keep carrier should parse");
    assert_eq!(
        parsed,
        vec![
            (0, ParsedOp::LoadLocal(11)),
            (3, ParsedOp::PushI32(57)),
            (8, ParsedOp::Le),
            (9, ParsedOp::JumpIfFalseKeep(target)),
            (14, ParsedOp::Pop),
        ]
    );
}
