use super::*;

#[test]
fn paired_reversal_metadata_is_shape_derived_and_rejects_receiver_drift() {
    let paired = vec![
        (101, ParsedOp::LoadLocal(7)),
        (104, ParsedOp::LoadLocal(8)),
        (107, ParsedOp::Lt),
        (108, ParsedOp::JumpIfFalse(180)),
        (111, ParsedOp::LoadLocal(3)),
        (114, ParsedOp::LoadLocal(7)),
        (117, ParsedOp::GetIndexOnObject),
        (118, ParsedOp::InitLocal(9)),
        (121, ParsedOp::LoadLocal(3)),
        (124, ParsedOp::LoadLocal(7)),
        (127, ParsedOp::LoadLocal(3)),
        (130, ParsedOp::LoadLocal(10)),
        (133, ParsedOp::LoadLocal(7)),
        (136, ParsedOp::Sub),
        (137, ParsedOp::GetIndexOnObject),
        (138, ParsedOp::SetIndexOnObject),
        (139, ParsedOp::Pop),
        (140, ParsedOp::LoadLocal(3)),
        (143, ParsedOp::LoadLocal(10)),
        (146, ParsedOp::LoadLocal(7)),
        (149, ParsedOp::Sub),
        (150, ParsedOp::LoadLocal(9)),
        (153, ParsedOp::SetIndexOnObject),
        (154, ParsedOp::Pop),
        (155, ParsedOp::LoadLocal(7)),
        (158, ParsedOp::ResetLocalCellNop),
        (159, ParsedOp::StoreLocal(7)),
        (
            162,
            ParsedOp::LocalUpdateNoResult {
                slot: 7,
                increment: true,
            },
        ),
        (163, ParsedOp::Jump(101)),
    ];

    let candidate = dense_packed_counted_region_candidates(&paired);
    assert_eq!(candidate.len(), 1);
    assert_eq!(
        candidate[0].operation_shape,
        "dense-packed-same-receiver-paired-reversal"
    );
    assert_eq!(candidate[0].receiver_slots, vec![3]);
    assert_eq!(candidate[0].scalar_slots, vec![8, 7, 10, 9]);

    let mut receiver_drift = paired;
    receiver_drift[17] = (140, ParsedOp::LoadLocal(4));
    assert!(dense_packed_counted_region_candidates(&receiver_drift).is_empty());
}
