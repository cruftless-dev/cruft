use super::admission_rewrite::slot_is_numeric_stable;
use super::*;

#[test]
fn const_ternary_add_fold_consumes_carried_base_stack() {
    let mut parsed = vec![
        (69, ParsedOp::LoadLocal(8)),
        (72, ParsedOp::GetPropOnObject(71)),
        (75, ParsedOp::JumpIfFalse(90)),
        (80, ParsedOp::PushI32(3)),
        (85, ParsedOp::Jump(95)),
        (90, ParsedOp::PushI32(7)),
        (95, ParsedOp::Add),
        (96, ParsedOp::PushI32(0)),
    ];

    fold_const_ternary_binary_i32(&mut parsed);

    assert!(matches!(
        parsed[2].1,
        ParsedOp::AddConstTernaryI32 {
            true_value: 3,
            false_value: 7
        }
    ));
    assert!(matches!(parsed[3].1, ParsedOp::PushI32(0)));
    assert_eq!(parsed[3].0, 96);
    assert_eq!(parsed.len(), 4);
}

#[test]
fn const_ternary_bitor_fold_preserves_storeback_shape() {
    let mut parsed = vec![
        (213, ParsedOp::LoadLocal(4)),
        (216, ParsedOp::PushI32(1)),
        (221, ParsedOp::Shl),
        (222, ParsedOp::LoadLocal(10)),
        (225, ParsedOp::LoadLocal(11)),
        (228, ParsedOp::Add),
        (229, ParsedOp::PushI32(4)),
        (234, ParsedOp::Le),
        (235, ParsedOp::JumpIfFalse(250)),
        (240, ParsedOp::PushI32(1)),
        (245, ParsedOp::Jump(255)),
        (250, ParsedOp::PushI32(0)),
        (255, ParsedOp::BitOr),
        (256, ParsedOp::StoreLocal(4)),
    ];

    fold_const_ternary_binary_i32(&mut parsed);

    assert!(matches!(
        parsed[8],
        (
            235,
            ParsedOp::BitOrConstTernaryI32 {
                true_value: 1,
                false_value: 0
            }
        )
    ));
    assert!(matches!(parsed[9], (256, ParsedOp::StoreLocal(4))));
    assert_eq!(parsed.len(), 10);
}

#[test]
fn const_ternary_folded_ops_are_numeric_store_sources() {
    let add = vec![
        (57, ParsedOp::LoadLocal(8)),
        (60, ParsedOp::GetPropOnObject(67)),
        (63, ParsedOp::LoadLocal(5)),
        (66, ParsedOp::PushI32(65535)),
        (71, ParsedOp::Le),
        (
            72,
            ParsedOp::AddConstTernaryI32 {
                true_value: 1,
                false_value: 2,
            },
        ),
        (93, ParsedOp::StoreLocal(9)),
    ];
    assert!(slot_is_numeric_stable(&add, 9));

    let bitor = vec![
        (213, ParsedOp::LoadLocal(4)),
        (216, ParsedOp::PushI32(1)),
        (221, ParsedOp::Shl),
        (222, ParsedOp::LoadLocal(10)),
        (225, ParsedOp::LoadLocal(11)),
        (228, ParsedOp::Add),
        (229, ParsedOp::PushI32(4)),
        (234, ParsedOp::Le),
        (
            235,
            ParsedOp::BitOrConstTernaryI32 {
                true_value: 1,
                false_value: 0,
            },
        ),
        (256, ParsedOp::StoreLocal(4)),
    ];
    assert!(slot_is_numeric_stable(&bitor, 4));
}
