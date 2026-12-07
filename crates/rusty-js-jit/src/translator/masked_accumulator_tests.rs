use super::*;

#[test]
fn r154_classifies_masked_accumulator_u30_guard() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(5)),
        (1, ParsedOp::LoadLocal(3)),
        (2, ParsedOp::LoadLocal(8)),
        (3, ParsedOp::GetIndexOnObject),
        (4, ParsedOp::Add),
        (5, ParsedOp::LoadLocal(3)),
        (6, ParsedOp::LoadLocal(8)),
        (7, ParsedOp::PushI32(1)),
        (8, ParsedOp::Add),
        (9, ParsedOp::GetIndexOnObject),
        (10, ParsedOp::Add),
        (11, ParsedOp::PushI32(1_073_741_823)),
        (12, ParsedOp::BitAnd),
        (13, ParsedOp::Dup),
        (14, ParsedOp::StoreLocal(5)),
    ];
    let sites = [3usize, 9usize].into_iter().collect();

    let guards = masked_accumulator_u30_guards(&parsed, &sites);

    assert_eq!(
        guards,
        vec![MaskedAccumulatorU30Guard {
            accumulator_slot: 5,
            receiver_slots: vec![3],
            add_site_indices: vec![4, 10],
        }]
    );
}

#[test]
fn r154_rejects_unmasked_accumulator_u30_guard() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(5)),
        (1, ParsedOp::LoadLocal(3)),
        (2, ParsedOp::LoadLocal(8)),
        (3, ParsedOp::GetIndexOnObject),
        (4, ParsedOp::Add),
        (5, ParsedOp::Dup),
        (6, ParsedOp::StoreLocal(5)),
    ];
    let sites = [3usize].into_iter().collect();

    assert!(masked_accumulator_u30_guards(&parsed, &sites).is_empty());
}

#[test]
fn r104_classifies_pure_numeric_masked_accumulator_guard_elision_sites() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(6)),
        (1, ParsedOp::LoadLocal(5)),
        (2, ParsedOp::Lt),
        (3, ParsedOp::JumpIfFalse(140)),
        (4, ParsedOp::LoadLocal(7)),
        (5, ParsedOp::LoadLocal(2)),
        (6, ParsedOp::Lt),
        (7, ParsedOp::JumpIfFalse(113)),
        (8, ParsedOp::LoadLocal(4)),
        (9, ParsedOp::LoadLocal(7)),
        (10, ParsedOp::LoadLocal(6)),
        (11, ParsedOp::Add),
        (12, ParsedOp::LoadLocal(3)),
        (13, ParsedOp::BitAnd),
        (14, ParsedOp::Add),
        (15, ParsedOp::LoadLocal(7)),
        (16, ParsedOp::PushI32(2)),
        (17, ParsedOp::Mul),
        (18, ParsedOp::LoadLocal(3)),
        (19, ParsedOp::BitAnd),
        (20, ParsedOp::Add),
        (21, ParsedOp::LoadLocal(7)),
        (22, ParsedOp::PushI32(7)),
        (23, ParsedOp::BitXor),
        (24, ParsedOp::LoadLocal(3)),
        (25, ParsedOp::BitAnd),
        (26, ParsedOp::Add),
        (27, ParsedOp::PushI32(1_073_741_823)),
        (28, ParsedOp::BitAnd),
        (29, ParsedOp::Dup),
        (30, ParsedOp::StoreLocal(4)),
    ];

    let sites = pure_numeric_masked_accumulator_guard_elision_sites(&parsed);

    assert_eq!(sites, [11usize, 14, 17, 20, 26].into_iter().collect());
}
