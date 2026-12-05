use super::test_fixtures::osr_proto_with_locals;
use super::*;
use rusty_js_bytecode::op::{encode_i32, encode_op, encode_u16};

#[test]
fn age_ext2_marks_read_only_getindex_receiver_slot() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 4);
    encode_op(&mut bc, Op::GetIndex);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::ReturnUndef);

    let proto = osr_proto_with_locals(bc, 3);
    let jit = compile_function_osr(&proto).expect("read-only GetIndex OSR body should compile");
    assert_eq!(jit.packed_read_elision_slots, vec![1]);
}

#[test]
fn typed_array_meta_hoist_marks_unassigned_receiver_slot() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (1, ParsedOp::LoadLocal(1)),
        (2, ParsedOp::GetIndexOnObject),
        (3, ParsedOp::StoreLocal(2)),
        (4, ParsedOp::ReturnUndef),
    ];

    assert_eq!(
        hoistable_typed_array_receiver_slots(&parsed, false),
        vec![0]
    );
}

#[test]
fn typed_array_meta_hoist_rejects_assigned_receiver_slot() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (1, ParsedOp::LoadLocal(1)),
        (2, ParsedOp::GetIndexOnObject),
        (3, ParsedOp::StoreLocal(2)),
        (4, ParsedOp::LoadLocal(1)),
        (5, ParsedOp::StoreLocal(0)),
        (6, ParsedOp::ReturnUndef),
    ];

    assert!(hoistable_typed_array_receiver_slots(&parsed, false).is_empty());
}

#[test]
fn typed_array_meta_hoist_allows_indexed_write_region_when_requested() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (1, ParsedOp::LoadLocal(1)),
        (2, ParsedOp::GetIndexOnObject),
        (3, ParsedOp::LoadLocal(2)),
        (4, ParsedOp::LoadLocal(3)),
        (5, ParsedOp::LoadLocal(4)),
        (6, ParsedOp::SetIndexOnObject),
        (7, ParsedOp::Pop),
        (8, ParsedOp::ReturnUndef),
    ];

    assert!(hoistable_typed_array_receiver_slots(&parsed, false).is_empty());
    assert_eq!(hoistable_typed_array_receiver_slots(&parsed, true), vec![0]);
}

#[test]
fn array_mutator_meta_hoist_marks_push_pop_receiver_slot() {
    let push_idx = crate::ic_table::lookup_by_key("push").expect("push IC entry");
    let pop_idx = crate::ic_table::lookup_by_key("pop").expect("pop IC entry");
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (1, ParsedOp::Dup),
        (2, ParsedOp::IcMethodResolve(push_idx)),
        (3, ParsedOp::LoadLocal(1)),
        (4, ParsedOp::IcMethodCall(push_idx)),
        (5, ParsedOp::Pop),
        (6, ParsedOp::LoadLocal(0)),
        (7, ParsedOp::Dup),
        (8, ParsedOp::IcMethodResolve(pop_idx)),
        (9, ParsedOp::IcMethodCall(pop_idx)),
        (10, ParsedOp::StoreLocal(2)),
        (11, ParsedOp::ReturnUndef),
    ];

    assert_eq!(array_method_receiver_slot(&parsed[..4], "push"), Some(0));
    assert_eq!(array_method_receiver_slot(&parsed[..9], "pop"), Some(0));
    assert_eq!(hoistable_array_mutator_receiver_slots(&parsed), vec![0]);
}

#[test]
fn array_mutator_meta_hoist_rejects_assigned_receiver_slot() {
    let push_idx = crate::ic_table::lookup_by_key("push").expect("push IC entry");
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (1, ParsedOp::Dup),
        (2, ParsedOp::IcMethodResolve(push_idx)),
        (3, ParsedOp::LoadLocal(1)),
        (4, ParsedOp::IcMethodCall(push_idx)),
        (5, ParsedOp::Pop),
        (6, ParsedOp::LoadLocal(1)),
        (7, ParsedOp::StoreLocal(0)),
        (8, ParsedOp::ReturnUndef),
    ];

    assert!(hoistable_array_mutator_receiver_slots(&parsed).is_empty());
}

#[test]
fn age_ext2_rejects_body_with_array_write() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::GetIndex);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::PushI32);
    bc.extend_from_slice(&7i32.to_le_bytes());
    encode_op(&mut bc, Op::SetIndex);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::ReturnUndef);

    let proto = osr_proto_with_locals(bc, 3);
    let jit = compile_function_osr(&proto).expect("RMW-shape body should still compile");
    assert!(
        jit.packed_read_elision_slots.is_empty(),
        "packed-read elision must not classify bodies with SetIndex"
    );
}

#[test]
fn age_ext2_rejects_body_with_property_read() {
    let mut constants = ConstantsPool::new();
    let prop_idx = constants.intern(Constant::String("x".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::GetIndex);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, prop_idx);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::ReturnUndef);

    let mut proto = osr_proto_with_locals(bc, 3);
    proto.constants = constants;
    let jit = compile_function_osr(&proto).expect("property-read body should still compile");
    assert!(
        jit.packed_read_elision_slots.is_empty(),
        "packed-read elision must not classify bodies with GetProp"
    );
}
