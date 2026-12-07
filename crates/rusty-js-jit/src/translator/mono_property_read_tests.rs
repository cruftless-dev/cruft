use super::*;

#[test]
fn mono_prop_read_collects_numeric_this_region_past_cold_method_arm() {
    let pos_idx = 66;
    let cold_idx = 74;
    let parsed = vec![
        (0, ParsedOp::PushThis),
        (1, ParsedOp::GetPropOnObject(pos_idx)),
        (4, ParsedOp::PushI32(10)),
        (9, ParsedOp::Lt),
        (10, ParsedOp::JumpIfFalse(64)),
        (15, ParsedOp::PushThis),
        (16, ParsedOp::StoreLocal(3)),
        (19, ParsedOp::LoadLocal(3)),
        (22, ParsedOp::GetPropOnObject(pos_idx)),
        (25, ParsedOp::ToNumeric),
        (26, ParsedOp::Inc),
        (27, ParsedOp::StoreLocal(4)),
        (30, ParsedOp::LoadLocal(3)),
        (33, ParsedOp::LoadLocal(4)),
        (36, ParsedOp::SetPropOnObject(pos_idx)),
        (39, ParsedOp::Pop),
        (44, ParsedOp::LoadLocal(0)),
        (47, ParsedOp::Dup),
        (48, ParsedOp::GetPropOnObject(cold_idx)),
        (
            51,
            ParsedOp::CallObjectMethod2MixedVoid { prop_idx: cold_idx },
        ),
        (53, ParsedOp::Pop),
        (64, ParsedOp::ReturnUndef),
    ];

    let candidate = monomorphic_property_read_candidate(&parsed)
        .expect("numeric this/alias reads should form a region-local mono-read candidate");

    assert_eq!(candidate.receiver_slot, 0);
    assert_eq!(candidate.prop_indices, vec![pos_idx]);
    assert_eq!(candidate.getprop_site_indices, vec![1, 8]);
}

#[test]
fn mono_string_prop_read_collects_entry_this_string_sites() {
    let input_idx = 70;
    let cold_idx = 74;
    let char_code_at = crate::ic_table::lookup_by_key("charCodeAt").unwrap();
    let parsed = vec![
        (0, ParsedOp::PushThis),
        (1, ParsedOp::GetPropStringOnObject(input_idx)),
        (4, ParsedOp::Dup),
        (5, ParsedOp::IcMethodResolve(char_code_at)),
        (8, ParsedOp::PushI32(0)),
        (13, ParsedOp::IcMethodCall(char_code_at)),
        (16, ParsedOp::LoadLocal(0)),
        (19, ParsedOp::GetPropOnObject(cold_idx)),
        (
            22,
            ParsedOp::CallObjectMethod2MixedVoid { prop_idx: cold_idx },
        ),
        (24, ParsedOp::ReturnUndef),
    ];

    let candidate = monomorphic_string_property_read_candidate(&parsed)
        .expect("entry-this string reads should form a region-local mono-read candidate");

    assert_eq!(candidate.receiver_slot, 0);
    assert_eq!(candidate.prop_indices, vec![input_idx]);
    assert_eq!(candidate.getprop_site_indices, vec![1]);
}
