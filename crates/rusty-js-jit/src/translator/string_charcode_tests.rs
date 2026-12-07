use super::*;

#[test]
fn string_charcode_meta_hoist_marks_direct_receiver_slot() {
    let char_idx = crate::ic_table::lookup_by_key("charCodeAt").expect("charCodeAt IC entry");
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (1, ParsedOp::Dup),
        (2, ParsedOp::IcMethodResolve(char_idx)),
        (3, ParsedOp::LoadLocal(1)),
        (4, ParsedOp::IcMethodCall(char_idx)),
        (5, ParsedOp::StoreLocal(2)),
        (6, ParsedOp::ReturnUndef),
    ];

    assert_eq!(string_charcode_receiver_slot(&parsed[..4]), Some(0));
    assert_eq!(hoistable_string_charcode_receiver_slots(&parsed), vec![0]);
    assert!(hoistable_string_charcode_receiver_site(&parsed, 4));
}

#[test]
fn string_charcode_meta_hoist_rejects_assigned_receiver_slot() {
    let char_idx = crate::ic_table::lookup_by_key("charCodeAt").expect("charCodeAt IC entry");
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (1, ParsedOp::Dup),
        (2, ParsedOp::IcMethodResolve(char_idx)),
        (3, ParsedOp::LoadLocal(1)),
        (4, ParsedOp::IcMethodCall(char_idx)),
        (5, ParsedOp::StoreLocal(2)),
        (6, ParsedOp::LoadLocal(1)),
        (7, ParsedOp::StoreLocal(0)),
        (8, ParsedOp::ReturnUndef),
    ];

    assert!(hoistable_string_charcode_receiver_slots(&parsed).is_empty());
    assert!(!hoistable_string_charcode_receiver_site(&parsed, 4));
}

#[test]
fn string_charcode_mixed_string_receiver_keeps_structural_direct_metadata() {
    let char_idx = crate::ic_table::lookup_by_key("charCodeAt").expect("charCodeAt IC entry");
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (1, ParsedOp::Dup),
        (2, ParsedOp::IcMethodResolve(char_idx)),
        (3, ParsedOp::LoadLocal(1)),
        (4, ParsedOp::IcMethodCall(char_idx)),
        (5, ParsedOp::StoreLocal(2)),
        (6, ParsedOp::ReturnUndef),
    ];

    let facts = ic_string_metadata_facts(&[], &parsed, None, &[0]);
    assert_eq!(facts.string_direct_metadata_slots, vec![0]);
}

#[test]
fn string_charcode_mixed_string_assignment_does_not_keep_direct_metadata() {
    let char_idx = crate::ic_table::lookup_by_key("charCodeAt").expect("charCodeAt IC entry");
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (1, ParsedOp::Dup),
        (2, ParsedOp::IcMethodResolve(char_idx)),
        (3, ParsedOp::LoadLocal(1)),
        (4, ParsedOp::IcMethodCall(char_idx)),
        (5, ParsedOp::StoreLocal(2)),
        (6, ParsedOp::LoadLocal(1)),
        (7, ParsedOp::StoreLocal(0)),
        (8, ParsedOp::ReturnUndef),
    ];

    let facts = ic_string_metadata_facts(&[], &parsed, None, &[0]);
    assert!(facts.string_direct_metadata_slots.is_empty());
}

#[test]
fn string_charcode_meta_gate_names_region_side_effect_blocker() {
    let char_idx = crate::ic_table::lookup_by_key("charCodeAt").expect("charCodeAt IC entry");
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (1, ParsedOp::Dup),
        (2, ParsedOp::IcMethodResolve(char_idx)),
        (3, ParsedOp::LoadLocal(1)),
        (4, ParsedOp::IcMethodCall(char_idx)),
        (5, ParsedOp::StoreLocal(2)),
        (6, ParsedOp::LoadLocal(3)),
        (7, ParsedOp::LoadLocal(4)),
        (8, ParsedOp::LoadLocal(5)),
        (9, ParsedOp::SetIndexOnObject),
        (10, ParsedOp::Pop),
        (11, ParsedOp::ReturnUndef),
    ];

    assert_eq!(string_charcode_receiver_slot(&parsed[..4]), Some(0));
    assert_eq!(
        string_charcode_metadata_region_blockers(&parsed),
        vec!["set-index-on-object"]
    );
    assert!(hoistable_string_charcode_receiver_slots(&parsed).is_empty());
    assert!(!hoistable_string_charcode_receiver_site(&parsed, 4));
}

#[test]
fn string_charcode_setindex_region_probe_allows_unassigned_receiver_admission() {
    let _guard = ENV_TEST_LOCK.lock().unwrap();
    std::env::set_var("CRUFT_LEJIT_STRING_CHARCODE_SETINDEX_REGION_PROBE", "1");
    let char_idx = crate::ic_table::lookup_by_key("charCodeAt").expect("charCodeAt IC entry");
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (1, ParsedOp::Dup),
        (2, ParsedOp::IcMethodResolve(char_idx)),
        (3, ParsedOp::LoadLocal(1)),
        (4, ParsedOp::IcMethodCall(char_idx)),
        (5, ParsedOp::StoreLocal(2)),
        (6, ParsedOp::LoadLocal(3)),
        (7, ParsedOp::LoadLocal(4)),
        (8, ParsedOp::LoadLocal(5)),
        (9, ParsedOp::SetIndexOnObject),
        (10, ParsedOp::Pop),
        (11, ParsedOp::ReturnUndef),
    ];

    assert_eq!(
        string_charcode_metadata_region_blockers(&parsed),
        vec!["set-index-on-object"]
    );
    assert!(string_charcode_metadata_admission_blockers(&parsed).is_empty());
    assert_eq!(hoistable_string_charcode_receiver_slots(&parsed), vec![0]);
    std::env::remove_var("CRUFT_LEJIT_STRING_CHARCODE_SETINDEX_REGION_PROBE");
}

#[test]
fn string_charcode_write_only_setindex_default_is_generated_decode_narrow() {
    let _guard = ENV_TEST_LOCK.lock().unwrap();
    std::env::remove_var("CRUFT_LEJIT_STRING_CHARCODE_SETINDEX_REGION_DEFAULT");
    let char_idx = crate::ic_table::lookup_by_key("charCodeAt").expect("charCodeAt IC entry");
    let parsed = vec![
        (0, ParsedOp::LoadLocal(2)),
        (3, ParsedOp::Dup),
        (4, ParsedOp::IcMethodResolve(char_idx)),
        (7, ParsedOp::LoadLocal(5)),
        (8, ParsedOp::IcMethodCall(char_idx)),
        (9, ParsedOp::InitLocal(7)),
        (12, ParsedOp::LoadLocal(2)),
        (15, ParsedOp::Dup),
        (16, ParsedOp::IcMethodResolve(char_idx)),
        (19, ParsedOp::LoadLocal(5)),
        (20, ParsedOp::PushI32(1)),
        (25, ParsedOp::Add),
        (26, ParsedOp::IcMethodCall(char_idx)),
        (27, ParsedOp::InitLocal(8)),
        (30, ParsedOp::LoadLocal(4)),
        (33, ParsedOp::LoadLocal(6)),
        (36, ParsedOp::LoadLocal(7)),
        (39, ParsedOp::SetIndexOnObject),
        (40, ParsedOp::Pop),
        (41, ParsedOp::ReturnUndef),
    ];

    assert_eq!(
        string_charcode_metadata_region_blockers(&parsed),
        vec!["set-index-on-object"]
    );
    assert!(string_charcode_write_only_setindex_osr_ready(&parsed));
    assert!(string_charcode_metadata_admission_blockers(&parsed).is_empty());

    std::env::set_var("CRUFT_LEJIT_STRING_CHARCODE_SETINDEX_REGION_DEFAULT", "0");
    assert!(!string_charcode_write_only_setindex_osr_ready(&parsed));
    assert_eq!(
        string_charcode_metadata_admission_blockers(&parsed),
        vec!["set-index-on-object"]
    );
    std::env::remove_var("CRUFT_LEJIT_STRING_CHARCODE_SETINDEX_REGION_DEFAULT");
}

#[test]
fn string_charcode_write_only_setindex_default_rejects_other_receiver_slots() {
    let _guard = ENV_TEST_LOCK.lock().unwrap();
    std::env::remove_var("CRUFT_LEJIT_STRING_CHARCODE_SETINDEX_REGION_DEFAULT");
    let char_idx = crate::ic_table::lookup_by_key("charCodeAt").expect("charCodeAt IC entry");
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::Dup),
        (4, ParsedOp::IcMethodResolve(char_idx)),
        (7, ParsedOp::LoadLocal(5)),
        (8, ParsedOp::IcMethodCall(char_idx)),
        (9, ParsedOp::InitLocal(7)),
        (12, ParsedOp::LoadLocal(0)),
        (15, ParsedOp::Dup),
        (16, ParsedOp::IcMethodResolve(char_idx)),
        (19, ParsedOp::LoadLocal(5)),
        (20, ParsedOp::PushI32(1)),
        (25, ParsedOp::Add),
        (26, ParsedOp::IcMethodCall(char_idx)),
        (27, ParsedOp::InitLocal(8)),
        (30, ParsedOp::LoadLocal(4)),
        (33, ParsedOp::LoadLocal(6)),
        (36, ParsedOp::LoadLocal(7)),
        (39, ParsedOp::SetIndexOnObject),
        (40, ParsedOp::Pop),
        (41, ParsedOp::ReturnUndef),
    ];

    assert!(!string_charcode_write_only_setindex_osr_ready(&parsed));
    assert_eq!(
        string_charcode_metadata_admission_blockers(&parsed),
        vec!["set-index-on-object"]
    );
}

#[test]
fn assigned_local_string_charcode_sites_name_assigned_receiver_only_without_region_blockers() {
    let char_idx = crate::ic_table::lookup_by_key("charCodeAt").expect("charCodeAt IC entry");
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (1, ParsedOp::StoreLocal(5)),
        (2, ParsedOp::LoadLocal(5)),
        (3, ParsedOp::Dup),
        (4, ParsedOp::IcMethodResolve(char_idx)),
        (5, ParsedOp::LoadLocal(1)),
        (6, ParsedOp::IcMethodCall(char_idx)),
        (7, ParsedOp::StoreLocal(2)),
        (8, ParsedOp::ReturnUndef),
    ];

    assert_eq!(string_charcode_receiver_slot(&parsed[..6]), Some(5));
    assert!(hoistable_string_charcode_receiver_slots(&parsed).is_empty());
    assert_eq!(
        assigned_local_string_charcode_receiver_sites(&parsed),
        vec![6]
    );

    let blocked = vec![
        (0, ParsedOp::LoadLocal(0)),
        (1, ParsedOp::StoreLocal(5)),
        (2, ParsedOp::LoadLocal(5)),
        (3, ParsedOp::Dup),
        (4, ParsedOp::IcMethodResolve(char_idx)),
        (5, ParsedOp::LoadLocal(1)),
        (6, ParsedOp::IcMethodCall(char_idx)),
        (7, ParsedOp::LoadLocal(3)),
        (8, ParsedOp::LoadLocal(4)),
        (9, ParsedOp::LoadLocal(2)),
        (10, ParsedOp::SetIndexOnObject),
        (11, ParsedOp::ReturnUndef),
    ];

    assert!(assigned_local_string_charcode_receiver_sites(&blocked).is_empty());
}

#[test]
fn assigned_local_string_charcode_getindex_direct_source_is_exact() {
    let char_idx = crate::ic_table::lookup_by_key("charCodeAt").expect("charCodeAt IC entry");
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (1, ParsedOp::LoadLocal(1)),
        (2, ParsedOp::GetIndexOnObject),
        (3, ParsedOp::StoreLocal(5)),
        (4, ParsedOp::LoadLocal(5)),
        (5, ParsedOp::Dup),
        (6, ParsedOp::IcMethodResolve(char_idx)),
        (7, ParsedOp::PushI32(0)),
        (12, ParsedOp::IcMethodCall(char_idx)),
        (13, ParsedOp::StoreLocal(2)),
        (14, ParsedOp::ReturnUndef),
    ];

    assert_eq!(
        assigned_local_string_charcode_receiver_sites(&parsed),
        vec![8]
    );
    assert!(assigned_local_string_charcode_receiver_from_getindex_site(
        &parsed, 8
    ));

    let overwritten = vec![
        (0, ParsedOp::LoadLocal(0)),
        (1, ParsedOp::LoadLocal(1)),
        (2, ParsedOp::GetIndexOnObject),
        (3, ParsedOp::StoreLocal(5)),
        (4, ParsedOp::PushI32(99)),
        (9, ParsedOp::StoreLocal(5)),
        (10, ParsedOp::LoadLocal(5)),
        (11, ParsedOp::Dup),
        (12, ParsedOp::IcMethodResolve(char_idx)),
        (13, ParsedOp::PushI32(0)),
        (18, ParsedOp::IcMethodCall(char_idx)),
        (19, ParsedOp::StoreLocal(2)),
        (20, ParsedOp::ReturnUndef),
    ];

    assert_eq!(
        assigned_local_string_charcode_receiver_sites(&overwritten),
        vec![10]
    );
    assert!(!assigned_local_string_charcode_receiver_from_getindex_site(
        &overwritten,
        10
    ));
    assert_eq!(
        borrowed_string_result_direct_charcode_receiver_slots_for_metadata(&parsed),
        vec![5]
    );
    assert!(
        borrowed_string_result_direct_charcode_receiver_slots_for_metadata(&overwritten).is_empty()
    );
}

#[test]
fn borrowed_string_charcode_getindex_survives_prior_call_leaf_region_blocker() {
    let char_idx = crate::ic_table::lookup_by_key("charCodeAt").expect("charCodeAt IC entry");
    let parsed = vec![
        (0, ParsedOp::LoadLocal(13)),
        (
            3,
            ParsedOp::CallDirectLeaf {
                callee_slot: 13,
                leaf: DirectCallLeaf::Arg0AddConst(1.0),
            },
        ),
        (6, ParsedOp::StoreLocal(1)),
        (9, ParsedOp::LoadLocal(14)),
        (12, ParsedOp::LoadLocal(5)),
        (15, ParsedOp::GetIndexOnObject),
        (16, ParsedOp::StoreLocal(6)),
        (19, ParsedOp::LoadLocal(6)),
        (22, ParsedOp::PushI32(0)),
        (27, ParsedOp::GetIndexOnObject),
        (28, ParsedOp::StoreLocal(7)),
        (31, ParsedOp::LoadLocal(7)),
        (34, ParsedOp::Dup),
        (35, ParsedOp::IcMethodResolve(char_idx)),
        (38, ParsedOp::PushI32(0)),
        (43, ParsedOp::IcMethodCall(char_idx)),
        (44, ParsedOp::StoreLocal(8)),
        (47, ParsedOp::ReturnUndef),
    ];

    assert_eq!(
        string_charcode_metadata_region_blockers(&parsed),
        vec!["call-direct-leaf"]
    );
    assert!(assigned_local_string_charcode_receiver_sites(&parsed).is_empty());
    assert_eq!(
        borrowed_string_result_direct_charcode_receiver_slots_for_metadata(&parsed),
        vec![7]
    );
    assert_eq!(
        string_direct_charcode_receiver_slots_for_metadata(&parsed),
        vec![7]
    );
}

#[test]
fn assigned_local_string_charcode_sites_survive_primitive_index_def() {
    let char_idx = crate::ic_table::lookup_by_key("charCodeAt").expect("charCodeAt IC entry");
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::LoadLocal(7)),
        (
            6,
            ParsedOp::PrimitiveStringIndexRead {
                predicate_pc: 135,
                accumulator_slot: 5,
                receiver_slot: 0,
                index_slot: 7,
            },
        ),
        (7, ParsedOp::StoreLocal(5)),
        (10, ParsedOp::LoadLocal(5)),
        (13, ParsedOp::Dup),
        (14, ParsedOp::IcMethodResolve(char_idx)),
        (17, ParsedOp::LoadLocal(10)),
        (20, ParsedOp::IcMethodCall(char_idx)),
        (22, ParsedOp::StoreLocal(8)),
        (25, ParsedOp::ReturnUndef),
    ];

    assert_eq!(string_charcode_receiver_slot(&parsed[..8]), Some(5));
    assert_eq!(
        assigned_local_string_charcode_receiver_sites(&parsed),
        vec![8]
    );
    assert_eq!(
        assigned_local_string_charcode_receiver_slots(&parsed),
        vec![5]
    );

    let slots = mixed_domain_slots(&parsed, &[]);
    assert!(slots.string_slots.contains(&5));
    assert!(!slots.f64_slots.contains(&5));
}

#[test]
fn getindex_result_feeds_assigned_local_string_charcode_receiver_exactly() {
    let char_idx = crate::ic_table::lookup_by_key("charCodeAt").expect("charCodeAt IC entry");
    let parsed = vec![
        (0, ParsedOp::LoadLocal(6)),
        (3, ParsedOp::PushI32(0)),
        (8, ParsedOp::GetIndexOnObject),
        (9, ParsedOp::InitLocal(7)),
        (12, ParsedOp::LoadLocal(7)),
        (15, ParsedOp::Dup),
        (16, ParsedOp::IcMethodResolve(char_idx)),
        (19, ParsedOp::PushI32(0)),
        (24, ParsedOp::IcMethodCall(char_idx)),
        (25, ParsedOp::StoreLocal(8)),
        (28, ParsedOp::ReturnUndef),
    ];

    assert!(getindex_result_feeds_assigned_local_string_charcode_receiver(&parsed, 2));

    let overwritten = vec![
        (0, ParsedOp::LoadLocal(6)),
        (3, ParsedOp::PushI32(0)),
        (8, ParsedOp::GetIndexOnObject),
        (9, ParsedOp::InitLocal(7)),
        (10, ParsedOp::PushI32(1)),
        (11, ParsedOp::StoreLocal(7)),
        (12, ParsedOp::LoadLocal(7)),
        (15, ParsedOp::Dup),
        (16, ParsedOp::IcMethodResolve(char_idx)),
        (19, ParsedOp::PushI32(0)),
        (24, ParsedOp::IcMethodCall(char_idx)),
    ];

    assert!(!getindex_result_feeds_assigned_local_string_charcode_receiver(&overwritten, 2));
}

#[test]
fn string_charcode_bound_elision_classifies_same_receiver_length_guard() {
    let char_idx = crate::ic_table::lookup_by_key("charCodeAt").expect("charCodeAt IC entry");
    let length_idx = crate::ic_table::lookup_by_key("length").expect("length IC entry");
    let parsed = vec![
        (0, ParsedOp::PushI32(0)),
        (1, ParsedOp::StoreLocal(1)),
        (2, ParsedOp::LoadLocal(1)),
        (3, ParsedOp::LoadLocal(0)),
        (4, ParsedOp::IcPropertyGet(length_idx)),
        (5, ParsedOp::Lt),
        (6, ParsedOp::JumpIfFalse(0)),
        (7, ParsedOp::LoadLocal(0)),
        (8, ParsedOp::Dup),
        (9, ParsedOp::IcMethodResolve(char_idx)),
        (10, ParsedOp::LoadLocal(1)),
        (11, ParsedOp::IcMethodCall(char_idx)),
        (12, ParsedOp::StoreLocal(2)),
        (13, ParsedOp::LoadLocal(1)),
        (14, ParsedOp::Inc),
        (15, ParsedOp::StoreLocal(1)),
        (16, ParsedOp::ReturnUndef),
    ];

    assert_eq!(string_charcode_length_bound_sites(&parsed), vec![11]);
}

#[test]
fn string_charcode_bound_elision_rejects_different_receiver_length_guard() {
    let char_idx = crate::ic_table::lookup_by_key("charCodeAt").expect("charCodeAt IC entry");
    let length_idx = crate::ic_table::lookup_by_key("length").expect("length IC entry");
    let parsed = vec![
        (0, ParsedOp::PushI32(0)),
        (1, ParsedOp::StoreLocal(1)),
        (2, ParsedOp::LoadLocal(1)),
        (3, ParsedOp::LoadLocal(3)),
        (4, ParsedOp::IcPropertyGet(length_idx)),
        (5, ParsedOp::Lt),
        (6, ParsedOp::JumpIfFalse(0)),
        (7, ParsedOp::LoadLocal(0)),
        (8, ParsedOp::Dup),
        (9, ParsedOp::IcMethodResolve(char_idx)),
        (10, ParsedOp::LoadLocal(1)),
        (11, ParsedOp::IcMethodCall(char_idx)),
        (12, ParsedOp::StoreLocal(2)),
        (13, ParsedOp::LoadLocal(1)),
        (14, ParsedOp::Inc),
        (15, ParsedOp::StoreLocal(1)),
        (16, ParsedOp::ReturnUndef),
    ];

    assert!(string_charcode_length_bound_sites(&parsed).is_empty());
}

#[test]
fn string_charcode_i64_index_slots_follow_bound_elision_sites() {
    let char_idx = crate::ic_table::lookup_by_key("charCodeAt").expect("charCodeAt IC entry");
    let length_idx = crate::ic_table::lookup_by_key("length").expect("length IC entry");
    let parsed = vec![
        (0, ParsedOp::PushI32(0)),
        (1, ParsedOp::StoreLocal(1)),
        (2, ParsedOp::LoadLocal(1)),
        (3, ParsedOp::LoadLocal(0)),
        (4, ParsedOp::IcPropertyGet(length_idx)),
        (5, ParsedOp::Lt),
        (6, ParsedOp::JumpIfFalse(0)),
        (7, ParsedOp::LoadLocal(0)),
        (8, ParsedOp::Dup),
        (9, ParsedOp::IcMethodResolve(char_idx)),
        (10, ParsedOp::LoadLocal(1)),
        (11, ParsedOp::IcMethodCall(char_idx)),
        (12, ParsedOp::StoreLocal(2)),
        (13, ParsedOp::LoadLocal(1)),
        (14, ParsedOp::Inc),
        (15, ParsedOp::StoreLocal(1)),
        (16, ParsedOp::ReturnUndef),
    ];

    assert_eq!(string_charcode_length_bound_index_slots(&parsed), vec![1]);
    assert_eq!(
        mixed_domain_slots(&parsed, &[]),
        MixedDomainSlots {

            object_slots: vec![],
            object_or_null_slots: Vec::new(),
            i64_slots: vec![1, 2],
            f64_slots: vec![],
            string_slots: vec![0],
            boolean_slots: vec![],
        }
    );
}

#[test]
fn string_charcode_bound_elision_accepts_assigned_concat_receiver_metadata() {
    let char_idx = crate::ic_table::lookup_by_key("charCodeAt").expect("charCodeAt IC entry");
    let length_idx = crate::ic_table::lookup_by_key("length").expect("length IC entry");
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (1, ParsedOp::PushStringConst { ptr: 0, len: 8 }),
        (2, ParsedOp::StringConcatOwnedResult { left_slot: 0 }),
        (3, ParsedOp::StoreLocal(0)),
        (4, ParsedOp::PushI32(0)),
        (5, ParsedOp::StoreLocal(1)),
        (6, ParsedOp::LoadLocal(1)),
        (7, ParsedOp::LoadLocal(0)),
        (8, ParsedOp::IcPropertyGet(length_idx)),
        (9, ParsedOp::Lt),
        (10, ParsedOp::JumpIfFalse(0)),
        (11, ParsedOp::LoadLocal(0)),
        (12, ParsedOp::Dup),
        (13, ParsedOp::IcMethodResolve(char_idx)),
        (14, ParsedOp::LoadLocal(1)),
        (15, ParsedOp::IcMethodCall(char_idx)),
        (16, ParsedOp::StoreLocal(2)),
        (17, ParsedOp::LoadLocal(1)),
        (18, ParsedOp::Inc),
        (19, ParsedOp::StoreLocal(1)),
        (20, ParsedOp::ReturnUndef),
    ];

    assert!(hoistable_string_charcode_receiver_slots(&parsed).is_empty());
    assert_eq!(
        string_direct_charcode_receiver_slots_for_metadata(&parsed),
        vec![0]
    );
    assert_eq!(string_charcode_length_bound_sites(&parsed), vec![15]);
    assert_eq!(string_charcode_length_bound_index_slots(&parsed), vec![1]);
}

#[test]
fn string_charcode_metadata_no_deopt_covers_length_resolve_and_call() {
    let _guard = ENV_TEST_LOCK.lock().unwrap();
    std::env::remove_var("CRUFT_LEJIT_STRING_CHARCODE_METADATA_NO_DEOPT");

    let char_idx = crate::ic_table::lookup_by_key("charCodeAt").expect("charCodeAt IC entry");
    let length_idx = crate::ic_table::lookup_by_key("length").expect("length IC entry");
    let parsed = vec![
        (0, ParsedOp::PushI32(0)),
        (1, ParsedOp::StoreLocal(1)),
        (2, ParsedOp::LoadLocal(1)),
        (3, ParsedOp::LoadLocal(0)),
        (4, ParsedOp::IcPropertyGet(length_idx)),
        (5, ParsedOp::Lt),
        (6, ParsedOp::JumpIfFalse(0)),
        (7, ParsedOp::LoadLocal(0)),
        (8, ParsedOp::Dup),
        (9, ParsedOp::IcMethodResolve(char_idx)),
        (10, ParsedOp::LoadLocal(1)),
        (11, ParsedOp::IcMethodCall(char_idx)),
        (12, ParsedOp::StoreLocal(2)),
        (13, ParsedOp::ReturnUndef),
    ];

    assert_eq!(string_charcode_inbounds_sites(&parsed), vec![11]);
    assert!(!osr_region_may_deopt(&parsed));

    std::env::set_var("CRUFT_LEJIT_STRING_CHARCODE_METADATA_NO_DEOPT", "0");
    assert!(osr_region_may_deopt(&parsed));
    std::env::remove_var("CRUFT_LEJIT_STRING_CHARCODE_METADATA_NO_DEOPT");

    let mut unrelated = parsed.clone();
    unrelated.push((14, ParsedOp::IcMethodResolve(char_idx)));
    assert!(osr_region_may_deopt(&unrelated));
}

#[test]
fn string_charcode_metadata_no_deopt_covers_later_direct_string_length() {
    let _guard = ENV_TEST_LOCK.lock().unwrap();
    std::env::remove_var("CRUFT_LEJIT_STRING_CHARCODE_METADATA_NO_DEOPT");

    let char_idx = crate::ic_table::lookup_by_key("charCodeAt").expect("charCodeAt IC entry");
    let length_idx = crate::ic_table::lookup_by_key("length").expect("length IC entry");
    let parsed = vec![
        (0, ParsedOp::PushI32(0)),
        (1, ParsedOp::StoreLocal(1)),
        (2, ParsedOp::LoadLocal(1)),
        (3, ParsedOp::LoadLocal(0)),
        (4, ParsedOp::IcPropertyGet(length_idx)),
        (5, ParsedOp::Lt),
        (6, ParsedOp::JumpIfFalse(40)),
        (7, ParsedOp::LoadLocal(0)),
        (8, ParsedOp::Dup),
        (9, ParsedOp::IcMethodResolve(char_idx)),
        (10, ParsedOp::LoadLocal(1)),
        (11, ParsedOp::IcMethodCall(char_idx)),
        (12, ParsedOp::StoreLocal(2)),
        (13, ParsedOp::PushStringConst { ptr: 0, len: 1 }),
        (14, ParsedOp::Dup),
        (15, ParsedOp::StoreLocal(5)),
        (16, ParsedOp::Pop),
        (17, ParsedOp::LoadLocal(5)),
        (18, ParsedOp::IcPropertyGet(length_idx)),
        (19, ParsedOp::JumpIfFalse(34)),
        (20, ParsedOp::LoadLocal(1)),
        (21, ParsedOp::Inc),
        (22, ParsedOp::StoreLocal(1)),
        (23, ParsedOp::Jump(2)),
        (40, ParsedOp::ReturnUndef),
    ];

    assert_eq!(string_charcode_inbounds_sites(&parsed), vec![11]);
    assert!(!osr_region_may_deopt(&parsed));

    let mut unrelated = parsed.clone();
    unrelated.push((41, ParsedOp::LoadLocal(9)));
    unrelated.push((42, ParsedOp::IcPropertyGet(length_idx)));
    assert!(osr_region_may_deopt(&unrelated));
}

#[test]
fn string_charcode_reduction_keeps_unproven_accumulator_f64() {
    let char_idx = crate::ic_table::lookup_by_key("charCodeAt").expect("charCodeAt IC entry");
    let length_idx = crate::ic_table::lookup_by_key("length").expect("length IC entry");
    let parsed = vec![
        (0, ParsedOp::PushI32(0)),
        (1, ParsedOp::StoreLocal(1)),
        (2, ParsedOp::LoadLocal(1)),
        (3, ParsedOp::LoadLocal(0)),
        (4, ParsedOp::IcPropertyGet(length_idx)),
        (5, ParsedOp::Lt),
        (6, ParsedOp::JumpIfFalse(0)),
        (7, ParsedOp::LoadLocal(4)),
        (8, ParsedOp::LoadLocal(0)),
        (9, ParsedOp::Dup),
        (10, ParsedOp::IcMethodResolve(char_idx)),
        (11, ParsedOp::LoadLocal(1)),
        (12, ParsedOp::IcMethodCall(char_idx)),
        (13, ParsedOp::Add),
        (14, ParsedOp::Dup),
        (15, ParsedOp::StoreLocal(4)),
        (16, ParsedOp::Pop),
        (17, ParsedOp::LoadLocal(1)),
        (18, ParsedOp::Inc),
        (19, ParsedOp::StoreLocal(1)),
        (20, ParsedOp::ReturnUndef),
    ];

    assert_eq!(
        string_charcode_reduction_sites(&parsed),
        vec![StringCharCodeReductionSite {
            charcode_site: 12,
            add_site: 13,
            receiver_slot: 0,
            index_slot: 1,
            accumulator_slot: 4,
        }]
    );
    let slots = mixed_domain_slots(&parsed, &[]);
    assert!(slots.i64_slots.contains(&1));
    assert!(!slots.i64_slots.contains(&4));
    assert!(slots.f64_slots.contains(&4));
}

#[test]
fn string_charcode_bitwise_hash_storeback_enters_i64_domain() {
    let char_idx = crate::ic_table::lookup_by_key("charCodeAt").expect("charCodeAt IC entry");
    let length_idx = crate::ic_table::lookup_by_key("length").expect("length IC entry");
    let parsed = vec![
        (0, ParsedOp::PushI32(0)),
        (1, ParsedOp::StoreLocal(1)),
        (2, ParsedOp::PushI32(0)),
        (3, ParsedOp::StoreLocal(4)),
        (4, ParsedOp::LoadLocal(1)),
        (5, ParsedOp::LoadLocal(0)),
        (6, ParsedOp::IcPropertyGet(length_idx)),
        (7, ParsedOp::Lt),
        (8, ParsedOp::JumpIfFalse(40)),
        (9, ParsedOp::LoadLocal(0)),
        (10, ParsedOp::Dup),
        (11, ParsedOp::IcMethodResolve(char_idx)),
        (12, ParsedOp::LoadLocal(1)),
        (13, ParsedOp::IcMethodCall(char_idx)),
        (14, ParsedOp::StoreLocal(2)),
        (15, ParsedOp::LoadLocal(1)),
        (16, ParsedOp::LoadLocal(3)),
        (17, ParsedOp::Lt),
        (18, ParsedOp::JumpIfFalse(40)),
        (19, ParsedOp::LoadLocal(4)),
        (20, ParsedOp::LoadLocal(2)),
        (21, ParsedOp::BitXor),
        (22, ParsedOp::PushI32(16_777_619)),
        (23, ParsedOp::StaticMathImul),
        (24, ParsedOp::PushI32(0)),
        (25, ParsedOp::UShr),
        (26, ParsedOp::StoreLocal(4)),
        (27, ParsedOp::LoadLocal(1)),
        (28, ParsedOp::Inc),
        (29, ParsedOp::StoreLocal(1)),
        (30, ParsedOp::Jump(4)),
        (40, ParsedOp::ReturnUndef),
    ];

    assert_eq!(string_charcode_inbounds_sites(&parsed), vec![13]);
    assert_eq!(string_charcode_bitwise_int_store_slots(&parsed), vec![1, 4]);
    let slots = mixed_domain_slots(&parsed, &[]);
    assert!(slots.i64_slots.contains(&1));
    assert!(slots.i64_slots.contains(&2));
    assert!(slots.i64_slots.contains(&4));
    assert!(!slots.f64_slots.contains(&4));
}

#[test]
fn string_charcode_djb_uint32_hash_add_sites_elide_overflow_guards() {
    let char_idx = crate::ic_table::lookup_by_key("charCodeAt").expect("charCodeAt IC entry");
    let parsed = vec![
        (0, ParsedOp::LoadLocal(3)),
        (3, ParsedOp::PushI32(5)),
        (8, ParsedOp::Shl),
        (9, ParsedOp::LoadLocal(3)),
        (12, ParsedOp::Add),
        (13, ParsedOp::LoadLocal(4)),
        (16, ParsedOp::Dup),
        (17, ParsedOp::IcMethodResolve(char_idx)),
        (20, ParsedOp::LoadLocal(9)),
        (23, ParsedOp::IcMethodCall(char_idx)),
        (25, ParsedOp::Add),
        (26, ParsedOp::PushI32(0)),
        (31, ParsedOp::UShr),
        (32, ParsedOp::Dup),
        (33, ParsedOp::StoreLocal(3)),
        (36, ParsedOp::Pop),
    ];

    assert_eq!(
        string_charcode_djb_uint32_hash_add_sites(&parsed),
        vec![4, 10]
    );

    let mut wrong_store = parsed.clone();
    wrong_store[13] = (33, ParsedOp::StoreLocal(8));
    assert!(string_charcode_djb_uint32_hash_add_sites(&wrong_store).is_empty());
}

#[test]
fn string_cursor_plus_one_length_guard_sites_elide_overflow_guards() {
    let char_idx = crate::ic_table::lookup_by_key("charCodeAt").expect("charCodeAt IC entry");
    let length_idx = crate::ic_table::lookup_by_key("length").expect("length IC entry");
    let parsed = vec![
        (0, ParsedOp::LoadLocal(7)),
        (3, ParsedOp::PushI32(1)),
        (8, ParsedOp::Add),
        (9, ParsedOp::LoadLocal(0)),
        (12, ParsedOp::IcPropertyGet(length_idx)),
        (15, ParsedOp::Lt),
        (16, ParsedOp::JumpIfFalse(71)),
        (22, ParsedOp::LoadLocal(0)),
        (25, ParsedOp::Dup),
        (26, ParsedOp::IcMethodResolve(char_idx)),
        (29, ParsedOp::LoadLocal(7)),
        (56, ParsedOp::PushI32(1)),
        (61, ParsedOp::Add),
        (62, ParsedOp::IcMethodCall(char_idx)),
        (76, ParsedOp::LoadLocal(7)),
        (79, ParsedOp::Inc),
        (80, ParsedOp::StoreLocal(7)),
    ];

    assert_eq!(
        string_cursor_plus_one_length_guard_add_sites(&parsed),
        vec![2, 12]
    );

    let mut wrong_source = parsed.clone();
    wrong_source[7] = (22, ParsedOp::LoadLocal(3));
    assert_eq!(
        string_cursor_plus_one_length_guard_add_sites(&wrong_source),
        vec![2]
    );
}

#[test]
fn string_charcode_surrogate_pair_sites_elide_overflow_guards() {
    let char_idx = crate::ic_table::lookup_by_key("charCodeAt").expect("charCodeAt IC entry");
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (1, ParsedOp::Dup),
        (5, ParsedOp::IcMethodResolve(char_idx)),
        (8, ParsedOp::LoadLocal(7)),
        (12, ParsedOp::IcMethodCall(char_idx)),
        (14, ParsedOp::InitLocal(1)),
        (17, ParsedOp::LoadLocal(1)),
        (20, ParsedOp::PushI32(55295)),
        (25, ParsedOp::Le),
        (26, ParsedOp::JumpIfTrueKeep(10)),
        (31, ParsedOp::Pop),
        (32, ParsedOp::LoadLocal(1)),
        (35, ParsedOp::PushI32(57344)),
        (40, ParsedOp::Ge),
        (41, ParsedOp::JumpIfFalse(4)),
        (46, ParsedOp::LoadLocal(1)),
        (49, ParsedOp::Return),
        (50, ParsedOp::LoadLocal(0)),
        (51, ParsedOp::Dup),
        (55, ParsedOp::IcMethodResolve(char_idx)),
        (58, ParsedOp::LoadLocal(7)),
        (62, ParsedOp::PushI32(1)),
        (67, ParsedOp::Add),
        (68, ParsedOp::IcMethodCall(char_idx)),
        (70, ParsedOp::InitLocal(2)),
        (73, ParsedOp::LoadLocal(1)),
        (76, ParsedOp::PushI32(10)),
        (81, ParsedOp::Shl),
        (82, ParsedOp::LoadLocal(2)),
        (85, ParsedOp::Add),
        (86, ParsedOp::PushI32(56_613_888)),
        (91, ParsedOp::Sub),
        (92, ParsedOp::Return),
    ];

    assert_eq!(
        string_charcode_surrogate_pair_i64_guard_elision_sites(&parsed),
        vec![StringCharCodeSurrogatePairGuardElisionSite {
            first_charcode_site: 4,
            second_charcode_site: 23,
            shl_site: 27,
            add_site: 29,
            sub_site: 31,
            source_slot: 0,
            cursor_slot: 7,
            code_slot: 1,
            next_slot: 2,
        }]
    );

    let mut wrong_formula = parsed.clone();
    wrong_formula[30] = (86, ParsedOp::PushI32(56_613_887));
    assert!(string_charcode_surrogate_pair_i64_guard_elision_sites(&wrong_formula).is_empty());

    let mut wrong_source = parsed.clone();
    wrong_source[17] = (50, ParsedOp::LoadLocal(9));
    assert!(string_charcode_surrogate_pair_i64_guard_elision_sites(&wrong_source).is_empty());

    let dynamic_this = vec![
        (0, ParsedOp::PushThis),
        (1, ParsedOp::GetPropOnObject(66)),
        (4, ParsedOp::Dup),
        (5, ParsedOp::IcMethodResolve(char_idx)),
        (8, ParsedOp::PushThis),
        (9, ParsedOp::GetPropOnObject(68)),
        (12, ParsedOp::IcMethodCall(char_idx)),
        (14, ParsedOp::InitLocal(0)),
        (17, ParsedOp::LoadLocal(0)),
        (20, ParsedOp::PushI32(55295)),
        (25, ParsedOp::Le),
        (26, ParsedOp::JumpIfTrueKeep(10)),
        (31, ParsedOp::Pop),
        (32, ParsedOp::LoadLocal(0)),
        (35, ParsedOp::PushI32(57344)),
        (40, ParsedOp::Ge),
        (41, ParsedOp::JumpIfFalse(4)),
        (46, ParsedOp::LoadLocal(0)),
        (49, ParsedOp::Return),
        (50, ParsedOp::PushThis),
        (51, ParsedOp::GetPropOnObject(66)),
        (54, ParsedOp::Dup),
        (55, ParsedOp::IcMethodResolve(char_idx)),
        (58, ParsedOp::PushThis),
        (59, ParsedOp::GetPropOnObject(68)),
        (62, ParsedOp::PushI32(1)),
        (67, ParsedOp::Add),
        (68, ParsedOp::IcMethodCall(char_idx)),
        (70, ParsedOp::InitLocal(1)),
        (73, ParsedOp::LoadLocal(0)),
        (76, ParsedOp::PushI32(10)),
        (81, ParsedOp::Shl),
        (82, ParsedOp::LoadLocal(1)),
        (85, ParsedOp::Add),
        (86, ParsedOp::PushI32(56_613_888)),
        (91, ParsedOp::Sub),
        (92, ParsedOp::Return),
    ];
    assert_eq!(
        string_charcode_surrogate_pair_i64_guard_elision_sites(&dynamic_this),
        vec![
            StringCharCodeSurrogatePairGuardElisionSite {
                first_charcode_site: 6,
                second_charcode_site: 27,
                shl_site: 30,
                add_site: 32,
                sub_site: 34,
                source_slot: 0,
                cursor_slot: 0,
                code_slot: 0,
                next_slot: 1,
            },
            StringCharCodeSurrogatePairGuardElisionSite {
                first_charcode_site: 6,
                second_charcode_site: 27,
                shl_site: 31,
                add_site: 33,
                sub_site: 35,
                source_slot: 0,
                cursor_slot: 0,
                code_slot: 0,
                next_slot: 1,
            },
        ]
    );

    let mut wrong_cursor_prop = dynamic_this.clone();
    wrong_cursor_prop[24] = (59, ParsedOp::GetPropOnObject(69));
    assert!(string_charcode_surrogate_pair_i64_guard_elision_sites(&wrong_cursor_prop).is_empty());

    let mut string_receiver = dynamic_this.clone();
    string_receiver[1] = (1, ParsedOp::GetPropStringOnObject(66));
    string_receiver[20] = (51, ParsedOp::GetPropStringOnObject(66));
    assert_eq!(
        string_charcode_surrogate_pair_i64_guard_elision_sites(&string_receiver),
        string_charcode_surrogate_pair_i64_guard_elision_sites(&dynamic_this)
    );

    let mut no_pop_branch = string_receiver.clone();
    no_pop_branch.remove(12);
    no_pop_branch[11] = (26, ParsedOp::JumpIfTrue(46));
    assert!(
        string_charcode_surrogate_pair_i64_guard_elision_sites(&no_pop_branch)
            .iter()
            .any(|site| site.add_site == 32 && site.sub_site == 34)
    );
}

#[test]
fn string_charcode_mod_length_bound_keeps_unproven_accumulator_f64() {
    let char_idx = crate::ic_table::lookup_by_key("charCodeAt").expect("charCodeAt IC entry");
    let length_idx = crate::ic_table::lookup_by_key("length").expect("length IC entry");
    let parsed = vec![
        (0, ParsedOp::PushI32(0)),
        (1, ParsedOp::StoreLocal(1)),
        (2, ParsedOp::LoadLocal(1)),
        (3, ParsedOp::PushI32(3000000)),
        (4, ParsedOp::Lt),
        (5, ParsedOp::JumpIfFalse(0)),
        (6, ParsedOp::LoadLocal(4)),
        (7, ParsedOp::LoadLocal(0)),
        (8, ParsedOp::Dup),
        (9, ParsedOp::IcMethodResolve(char_idx)),
        (10, ParsedOp::LoadLocal(1)),
        (11, ParsedOp::LoadLocal(0)),
        (12, ParsedOp::IcPropertyGet(length_idx)),
        (13, ParsedOp::Mod),
        (14, ParsedOp::IcMethodCall(char_idx)),
        (15, ParsedOp::Add),
        (16, ParsedOp::Dup),
        (17, ParsedOp::StoreLocal(4)),
        (18, ParsedOp::Pop),
        (19, ParsedOp::LoadLocal(1)),
        (20, ParsedOp::PushI32(1)),
        (21, ParsedOp::Add),
        (22, ParsedOp::Dup),
        (23, ParsedOp::StoreLocal(1)),
        (24, ParsedOp::Pop),
        (25, ParsedOp::ReturnUndef),
    ];

    assert!(string_charcode_length_bound_sites(&parsed).is_empty());
    assert_eq!(string_charcode_mod_length_bound_sites(&parsed), vec![14]);
    assert_eq!(string_charcode_length_bound_index_slots(&parsed), vec![1]);
    assert_eq!(
        string_charcode_reduction_sites(&parsed),
        vec![StringCharCodeReductionSite {
            charcode_site: 14,
            add_site: 15,
            receiver_slot: 0,
            index_slot: 1,
            accumulator_slot: 4,
        }]
    );
    let slots = mixed_domain_slots(&parsed, &[]);
    assert!(slots.i64_slots.contains(&1));
    assert!(!slots.i64_slots.contains(&4));
    assert!(slots.f64_slots.contains(&4));
}

#[test]
fn string_charcode_mod_length_bound_rejects_different_receiver() {
    let char_idx = crate::ic_table::lookup_by_key("charCodeAt").expect("charCodeAt IC entry");
    let length_idx = crate::ic_table::lookup_by_key("length").expect("length IC entry");
    let parsed = vec![
        (0, ParsedOp::PushI32(0)),
        (1, ParsedOp::StoreLocal(1)),
        (2, ParsedOp::LoadLocal(1)),
        (3, ParsedOp::PushI32(3000000)),
        (4, ParsedOp::Lt),
        (5, ParsedOp::JumpIfFalse(0)),
        (6, ParsedOp::LoadLocal(4)),
        (7, ParsedOp::LoadLocal(0)),
        (8, ParsedOp::Dup),
        (9, ParsedOp::IcMethodResolve(char_idx)),
        (10, ParsedOp::LoadLocal(1)),
        (11, ParsedOp::LoadLocal(3)),
        (12, ParsedOp::IcPropertyGet(length_idx)),
        (13, ParsedOp::Mod),
        (14, ParsedOp::IcMethodCall(char_idx)),
        (15, ParsedOp::Add),
        (16, ParsedOp::Dup),
        (17, ParsedOp::StoreLocal(4)),
        (18, ParsedOp::Pop),
        (19, ParsedOp::LoadLocal(1)),
        (20, ParsedOp::PushI32(1)),
        (21, ParsedOp::Add),
        (22, ParsedOp::Dup),
        (23, ParsedOp::StoreLocal(1)),
        (24, ParsedOp::Pop),
        (25, ParsedOp::ReturnUndef),
    ];

    assert!(string_charcode_mod_length_bound_sites(&parsed).is_empty());
    assert!(string_charcode_reduction_sites(&parsed).is_empty());
}

#[test]
fn string_charcode_mod_length_bound_keeps_osr_accumulator_f64() {
    let char_idx = crate::ic_table::lookup_by_key("charCodeAt").expect("charCodeAt IC entry");
    let length_idx = crate::ic_table::lookup_by_key("length").expect("length IC entry");
    let parsed = vec![
        (0, ParsedOp::LoadLocal(4)),
        (3, ParsedOp::PushI32(3000000)),
        (8, ParsedOp::Lt),
        (9, ParsedOp::JumpIfFalse(61)),
        (14, ParsedOp::LoadLocal(3)),
        (17, ParsedOp::LoadLocal(2)),
        (20, ParsedOp::Dup),
        (21, ParsedOp::IcMethodResolve(char_idx)),
        (24, ParsedOp::LoadLocal(4)),
        (27, ParsedOp::LoadLocal(2)),
        (30, ParsedOp::IcPropertyGet(length_idx)),
        (33, ParsedOp::Mod),
        (34, ParsedOp::IcMethodCall(char_idx)),
        (36, ParsedOp::Add),
        (37, ParsedOp::Dup),
        (38, ParsedOp::StoreLocal(3)),
        (41, ParsedOp::Pop),
        (42, ParsedOp::LoadLocal(4)),
        (45, ParsedOp::PushI32(1)),
        (50, ParsedOp::Add),
        (51, ParsedOp::Dup),
        (52, ParsedOp::StoreLocal(4)),
        (55, ParsedOp::Pop),
        (56, ParsedOp::Jump(0)),
        (61, ParsedOp::ReturnUndef),
    ];

    assert_eq!(hoistable_string_charcode_receiver_slots(&parsed), vec![2]);
    let expr_stack = simulate_expr_stack(&parsed[..12]).expect("expr stack");
    assert_eq!(
        expr_stack
            .last()
            .and_then(|expr| expr.string_mod_length_index),
        Some((4, 2))
    );
    assert_eq!(string_charcode_mod_length_bound_sites(&parsed), vec![12]);
    assert_eq!(string_charcode_length_bound_index_slots(&parsed), vec![4]);
    assert_eq!(
        string_charcode_reduction_sites(&parsed),
        vec![StringCharCodeReductionSite {
            charcode_site: 12,
            add_site: 13,
            receiver_slot: 2,
            index_slot: 4,
            accumulator_slot: 3,
        }]
    );
    let slots = mixed_domain_slots(&parsed, &[]);
    assert!(!slots.i64_slots.contains(&3));
    assert!(slots.i64_slots.contains(&4));
    assert!(slots.f64_slots.contains(&3));
}

#[test]
fn siper_admits_rewritten_string_method_ic_pair() {
    let char_idx = crate::ic_table::lookup_by_key("charCodeAt").expect("charCodeAt IC entry");
    let mut constants = ConstantsPool::new();
    let key_idx = constants.intern(Constant::String("charCodeAt".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetPropSkipForMethod);
    encode_u16(&mut bc, key_idx);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::CallMethodIcCached);
    encode_u8(&mut bc, 0);
    encode_op(&mut bc, Op::Return);

    let mut proto = osr_proto_with_locals(bc, 2);
    proto.constants = constants;
    let parsed = parse_bytecode(&proto.bytecode, &proto.constants, &proto.locals)
        .expect("rewritten string method IC pair should parse");
    assert!(
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::IcMethodResolve(i) if *i == char_idx)),
        "expected IcMethodResolve({char_idx}), got {parsed:?}"
    );
    assert!(
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::IcMethodCall(i) if *i == char_idx)),
        "expected IcMethodCall({char_idx}), got {parsed:?}"
    );
    compile_function(&proto).expect("rewritten string method IC pair should compile");
}

#[test]
fn entry_this_alias_string_property_feeding_charcodeat_uses_string_getprop() {
    let mut constants = ConstantsPool::new();
    let input_idx = constants.intern(Constant::String("input".to_string()));
    let charcode_idx = constants.intern(Constant::String("charCodeAt".to_string()));
    let locals = vec![LocalDescriptor {
        name: "this$1".to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: false,
    }];
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, input_idx);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, charcode_idx);

    let parsed = with_entry_this_object_payload_policy(|| parse_bytecode(&bc, &constants, &locals))
        .expect("entry-this alias string property charCodeAt receiver should parse");
    assert_eq!(parsed.len(), 4, "unexpected parse: {parsed:?}");
    assert!(matches!(parsed[0], (0, ParsedOp::LoadLocal(0))));
    assert!(matches!(
        parsed[1],
        (3, ParsedOp::GetPropStringOnObject(idx)) if idx == input_idx
    ));
    assert!(matches!(parsed[2], (6, ParsedOp::Dup)));
    assert!(matches!(parsed[3], (7, ParsedOp::IcMethodResolve(_))));
}

#[test]
fn local_object_string_property_feeding_length_uses_string_getprop() {
    let mut constants = ConstantsPool::new();
    let text_idx = constants.intern(Constant::String("text".to_string()));
    let length_idx = constants.intern(Constant::String("length".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, text_idx);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, length_idx);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::Return);

    let parsed = parse_bytecode(&bc, &constants, &[])
        .expect("local object string property length receiver should parse");
    assert_eq!(parsed.len(), 5, "unexpected parse: {parsed:?}");
    assert!(matches!(parsed[0], (0, ParsedOp::LoadLocal(0))));
    assert!(matches!(
        parsed[1],
        (3, ParsedOp::GetPropStringOnObject(idx)) if idx == text_idx
    ));
    assert!(
        matches!(parsed[2], (6, ParsedOp::IcPropertyGet(idx)) if crate::ic_table::IC_TABLE[idx as usize].key == "length")
    );
    assert!(matches!(parsed[3], (9, ParsedOp::Add)));
    assert!(
        !getprop_result_flows_to_numeric_use(&parsed, 1),
        "string property length receiver must not be reclassified as numeric because Add follows"
    );
}

#[test]
fn entry_this_alias_unknown_property_feeding_length_uses_object_getprop() {
    let mut constants = ConstantsPool::new();
    let context_idx = constants.intern(Constant::String("context".to_string()));
    let length_idx = constants.intern(Constant::String("length".to_string()));
    let locals = vec![LocalDescriptor {
        name: "this$1".to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: false,
    }];
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, context_idx);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, length_idx);
    encode_op(&mut bc, Op::Return);

    let parsed = with_entry_this_object_payload_policy(|| parse_bytecode(&bc, &constants, &locals))
        .expect("entry-this alias unknown property length receiver should parse");
    assert_eq!(parsed.len(), 4, "unexpected parse: {parsed:?}");
    assert!(matches!(parsed[0], (0, ParsedOp::LoadLocal(0))));
    assert!(matches!(
        parsed[1],
        (3, ParsedOp::GetPropOnObject(idx)) if idx == context_idx
    ));
    assert!(
        !matches!(parsed[1], (3, ParsedOp::GetPropStringOnObject(_))),
        "unknown entry-this property must not claim the owned-string lane: {parsed:?}"
    );
    assert!(
        matches!(parsed[2], (6, ParsedOp::IcPropertyGet(idx)) if crate::ic_table::IC_TABLE[idx as usize].key == "length")
    );
}

#[test]
fn entry_this_alias_string_property_stored_then_length_uses_string_getprop() {
    let mut constants = ConstantsPool::new();
    let text_idx = constants.intern(Constant::String("text".to_string()));
    let length_idx = constants.intern(Constant::String("length".to_string()));
    let locals = vec![
        LocalDescriptor {
            name: "this$1".to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        },
        LocalDescriptor {
            name: "s".to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        },
    ];
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, text_idx);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, length_idx);
    encode_op(&mut bc, Op::Return);

    let parsed = with_entry_this_object_payload_policy(|| parse_bytecode(&bc, &constants, &locals))
        .expect("entry-this stored local string property length receiver should parse");
    assert_eq!(parsed.len(), 6, "unexpected parse: {parsed:?}");
    assert!(matches!(parsed[0], (0, ParsedOp::LoadLocal(0))));
    assert!(matches!(
        parsed[1],
        (3, ParsedOp::GetPropStringOnObject(idx)) if idx == text_idx
    ));
    assert!(matches!(parsed[2], (6, ParsedOp::InitLocal(1))));
    assert!(matches!(parsed[3], (9, ParsedOp::LoadLocal(1))));
    assert!(
        matches!(parsed[4], (12, ParsedOp::IcPropertyGet(idx)) if crate::ic_table::IC_TABLE[idx as usize].key == "length")
    );
}

#[test]
fn entry_this_alias_string_property_charcodeat_is_owned_result_not_slot_metadata() {
    let mut constants = ConstantsPool::new();
    let input_idx = constants.intern(Constant::String("input".to_string()));
    let charcode_idx = constants.intern(Constant::String("charCodeAt".to_string()));
    let pos_idx = constants.intern(Constant::String("pos".to_string()));
    let locals = vec![LocalDescriptor {
        name: "this$1".to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: false,
    }];
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, input_idx);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, charcode_idx);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, pos_idx);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Return);

    let parsed = with_entry_this_object_payload_policy(|| parse_bytecode(&bc, &constants, &locals))
        .expect("entry-this string-property charCodeAt should parse");
    let char_call_idx = parsed
        .iter()
        .position(|(_, op)| {
            matches!(op, ParsedOp::IcMethodCall(idx) if crate::ic_table::lookup_by_key("charCodeAt") == Some(*idx))
        })
        .expect("expected charCodeAt method call in parsed ops");

    assert!(
        matches!(
            parsed.get(char_call_idx.saturating_sub(5)),
            Some((_, ParsedOp::GetPropStringOnObject(idx))) if *idx == input_idx
        ),
        "expected entry-this string property load before charCodeAt, got {parsed:?}"
    );
    assert!(
        string_charcode_receiver_is_owned_string_result(&parsed[..char_call_idx]),
        "expected charCodeAt receiver to be stack-owned string result, got {parsed:?}"
    );
    assert_eq!(
        string_charcode_receiver_slot(&parsed[..char_call_idx]),
        None,
        "owned stack result should not masquerade as a stable local string slot"
    );
    assert_eq!(
        string_direct_charcode_receiver_slots_for_metadata(&parsed),
        Vec::<u16>::new(),
        "legacy direct metadata is local-slot metadata and must not claim an owned stack result"
    );
}

#[test]
fn entry_this_alias_owned_string_slice1_lowers_to_owned_string_method1() {
    let mut constants = ConstantsPool::new();
    let input_idx = constants.intern(Constant::String("input".to_string()));
    let slice_idx = constants.intern(Constant::String("slice".to_string()));
    let pos_idx = constants.intern(Constant::String("pos".to_string()));
    let locals = vec![LocalDescriptor {
        name: "this$1".to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: false,
    }];
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, input_idx);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, slice_idx);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, pos_idx);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Return);

    let parsed = with_entry_this_object_payload_policy(|| parse_bytecode(&bc, &constants, &locals))
        .expect("entry-this owned string slice(start) continuation should parse");
    assert!(
        parsed.iter().any(|(_, op)| {
            matches!(
                op,
                ParsedOp::HostNativeMethod1OwnedString { prop_idx } if *prop_idx == slice_idx
            )
        }),
        "expected one-arg owned-string slice helper, got {parsed:?}"
    );
}

#[test]
fn local_string_getprop_charcodeat_enters_direct_receiver_metadata() {
    let mut constants = ConstantsPool::new();
    let length_idx = constants.intern(Constant::String("length".to_string()));
    let charcode_idx = constants.intern(Constant::String("charCodeAt".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 6);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, length_idx);
    encode_op(&mut bc, Op::Lt);
    encode_op(&mut bc, Op::JumpIfFalse);
    encode_i32(&mut bc, 40);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, charcode_idx);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 6);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Return);

    let mut proto = osr_proto_with_locals(bc, 7);
    proto.constants = constants;
    let parsed = parse_bytecode(&proto.bytecode, &proto.constants, &proto.locals)
        .expect("local source string length/charCodeAt shape should parse");
    let char_call_idx = parsed
        .iter()
        .position(|(_, op)| {
            matches!(op, ParsedOp::IcMethodCall(idx) if crate::ic_table::lookup_by_key("charCodeAt") == Some(*idx))
        })
        .expect("expected charCodeAt to parse as IC method call");

    assert_eq!(
        string_charcode_receiver_slot(&parsed[..char_call_idx]),
        Some(0)
    );
    assert_eq!(
        string_direct_charcode_receiver_slots_for_metadata(&parsed),
        vec![0]
    );
    assert_eq!(mixed_domain_slots(&parsed, &[]).string_slots, vec![0]);
}

#[test]
fn entry_this_alias_owned_string_charat1_lowers_to_owned_string_method1() {
    let mut constants = ConstantsPool::new();
    let input_idx = constants.intern(Constant::String("input".to_string()));
    let charat_idx = constants.intern(Constant::String("charAt".to_string()));
    let pos_idx = constants.intern(Constant::String("pos".to_string()));
    let locals = vec![LocalDescriptor {
        name: "this$1".to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: false,
    }];
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, input_idx);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, charat_idx);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, pos_idx);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Return);

    let parsed = with_entry_this_object_payload_policy(|| parse_bytecode(&bc, &constants, &locals))
        .expect("entry-this owned string charAt(pos) continuation should parse");
    assert!(
        parsed.iter().any(|(_, op)| {
            matches!(
                op,
                ParsedOp::HostNativeMethod1OwnedString { prop_idx } if *prop_idx == charat_idx
            )
        }),
        "expected one-arg owned-string charAt helper, got {parsed:?}"
    );
}

#[test]
fn entry_this_alias_owned_string_charcodeat1_uses_ic_numeric_method_call() {
    let mut constants = ConstantsPool::new();
    let input_idx = constants.intern(Constant::String("input".to_string()));
    let charcode_idx = constants.intern(Constant::String("charCodeAt".to_string()));
    let pos_idx = constants.intern(Constant::String("pos".to_string()));
    let locals = vec![LocalDescriptor {
        name: "this$1".to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: false,
    }];
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, input_idx);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, charcode_idx);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, pos_idx);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Return);

    let parsed = with_entry_this_object_payload_policy(|| parse_bytecode(&bc, &constants, &locals))
        .expect("entry-this owned string charCodeAt(pos) continuation should parse");
    assert!(
        parsed.iter().any(|(_, op)| {
            matches!(
                op,
                ParsedOp::IcMethodCall(idx)
                    if crate::ic_table::lookup_by_key("charCodeAt") == Some(*idx)
            )
        }),
        "expected one-arg owned-string charCodeAt numeric IC helper, got {parsed:?}"
    );
}

#[test]
fn dynamic_this_owned_string_charcode_result_slot_zero_return_stays_numeric() {
    let mut constants = ConstantsPool::new();
    let input_idx = constants.intern(Constant::String("input".to_string()));
    let charcode_idx = constants.intern(Constant::String("charCodeAt".to_string()));
    let pos_idx = constants.intern(Constant::String("pos".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::PushThis);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, input_idx);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, charcode_idx);
    encode_op(&mut bc, Op::PushThis);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, pos_idx);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Return);

    let mut proto = osr_proto_with_locals(bc, 1);
    proto.constants = constants;
    proto.params = 0;
    proto.locals[0].name = "code".to_string();

    with_entry_this_object_payload_policy(|| {
        compile_function(&proto)
            .expect("dynamic-this charCodeAt result local must stay numeric through return")
    });
}
