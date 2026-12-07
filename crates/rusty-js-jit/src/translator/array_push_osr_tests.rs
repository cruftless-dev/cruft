use super::*;
use crate::translator::admission_rewrite::{
    array_push1_num_poststate_element_count, array_push1_num_pushed_value_slot,
    array_push1_num_receiver_slot, array_push1_num_return_call_pc, array_push1_num_return_slot,
    array_push1_obj_effect_consumer_candidate_count, array_push1_obj_receiver_slot,
    array_push1_obj_result_transport_consumer_count, array_push1_obj_static_init_prop_count,
    array_push_ic_loop_composition_candidate, array_push_ic_loop_counted_resume_contract,
    factory_object_push_counted_prefix_deopt_route_contract,
    factory_object_push_generated_status_branch_deopt_trip_consumer_contract,
    fresh_array_push_indexed_read_numeric_domain_sites, ArrayPushIcLoopCompositionCandidate,
};
use rusty_js_bytecode::{compile_script_goal_with_url, Constant};

fn source_function_proto(source: &str, name: &str) -> std::rc::Rc<FunctionProto> {
    let module = compile_script_goal_with_url(source, "file://array-push-loop-witness.js")
        .expect("source witness should compile");
    module
        .constants
        .entries()
        .iter()
        .find_map(|constant| match constant {
            Constant::Function(proto) if proto.display_name == name => Some(proto.clone()),
            Constant::LazyFunction(lazy) if lazy.metadata().display_name == name => {
                Some(lazy.proto_rc())
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("source witness should materialize {name}"))
}

#[test]
fn array_push_ic_loop_composition_matches_compiler_emitted_copy_loop() {
    let proto = source_function_proto(
        "function copy(src) { const dst = []; for (let i = 0; i < src.length; i++) dst.push(src[i]); return dst; }",
        "copy",
    );
    let parsed = parse_bytecode(&proto.bytecode, &proto.constants, &proto.locals)
        .expect("compiler-emitted copy loop should enter the parsed alphabet");
    let candidate = array_push_ic_loop_composition_candidate(&parsed).unwrap_or_else(|| {
        panic!("compiler-emitted copy loop should classify as an IC push transaction: {parsed:?}")
    });

    assert_eq!(candidate.loop_head_pc, 27);
    assert_eq!(candidate.push_call_pc, 56);
    assert_ne!(candidate.source_slot, candidate.destination_slot);
    assert_ne!(candidate.induction_slot, candidate.destination_slot);
}

#[test]
fn array_push_ic_loop_compilation_emits_numeric_status_consumer() {
    let proto = source_function_proto(
        "function copy(src) { const dst = []; for (let i = 0; i < src.length; i++) dst.push(src[i]); return dst; }",
        "copy",
    );
    let compiled = compile_function_osr(&proto)
        .expect("copy loop should compile its policy-gated numeric status consumer");

    let request = compiled
        .array_push_ic_loop_composition_request
        .expect("copy loop should publish the matching runtime request");
    assert_eq!(request.push_call_pc, 56);
    assert_eq!(compiled.array_push1_num_emit_count, 1);
    assert!(
        !compiled.osr_resume_mode,
        "the counted resume contract must remain unavailable without its bounded probe"
    );
}

#[test]
fn array_push_ic_loop_probe_refuses_unsliced_multi_storeback_resume_abi() {
    let previous = std::env::var_os("CRUFT_LEJIT_ARRAY_PUSH_STATUS_COMPILE_PROBE");
    std::env::set_var("CRUFT_LEJIT_ARRAY_PUSH_STATUS_COMPILE_PROBE", "1");

    let proto = source_function_proto(
        "function copy(src) { const dst = []; for (let i = 0; i < src.length; i++) dst.push(src[i]); return dst; }",
        "copy",
    );
    let compiled = compile_function_osr(&proto)
        .expect("copy loop should compile its counted numeric status arm");

    match previous {
        Some(value) => std::env::set_var("CRUFT_LEJIT_ARRAY_PUSH_STATUS_COMPILE_PROBE", value),
        None => std::env::remove_var("CRUFT_LEJIT_ARRAY_PUSH_STATUS_COMPILE_PROBE"),
    }

    let request = compiled
        .array_push_ic_loop_composition_request
        .expect("counted probe should retain the copy-loop request");
    assert!(compiled.osr_resume_mode);
    assert_ne!(
        compiled.osr_storeback_slots,
        vec![usize::from(request.induction_slot)],
        "an unsliced function compile must not impersonate the one-slot OSR packet"
    );
    assert!(
        compiled.func.osr_scalar_mixed_i64_arity().is_none(),
        "an unsliced function compile must not publish the mixed-scalar OSR ABI"
    );
}

#[test]
fn array_push_ic_loop_composition_candidate_requires_one_source_blind_transaction() {
    let push_idx = crate::ic_table::lookup_by_key("push").expect("push IC entry");
    let length_idx = crate::ic_table::lookup_by_key("length").expect("length IC entry");
    let parsed = vec![
        (0, ParsedOp::NewArrayEmpty),
        (1, ParsedOp::InitLocal(2)),
        (4, ParsedOp::LoadLocal(3)),
        (7, ParsedOp::LoadLocal(1)),
        (10, ParsedOp::IcPropertyGet(length_idx)),
        (13, ParsedOp::Lt),
        (14, ParsedOp::JumpIfFalse(40)),
        (19, ParsedOp::LoadLocal(2)),
        (22, ParsedOp::Dup),
        (23, ParsedOp::IcMethodResolve(push_idx)),
        (26, ParsedOp::LoadLocal(1)),
        (29, ParsedOp::LoadLocal(3)),
        (32, ParsedOp::GetIndexOnObject),
        (33, ParsedOp::IcMethodCall(push_idx)),
        (35, ParsedOp::Pop),
        (
            36,
            ParsedOp::LocalUpdateNoResult {
                slot: 3,
                increment: true,
            },
        ),
        (36, ParsedOp::Jump(4)),
        (40, ParsedOp::ReturnUndef),
    ];
    assert_eq!(
        array_push_ic_loop_composition_candidate(&parsed),
        Some(ArrayPushIcLoopCompositionCandidate {
            loop_head_pc: 4,
            induction_slot: 3,
            source_slot: 1,
            destination_slot: 2,
            length_pc: 10,
            push_call_pc: 33,
        })
    );

    let sliced = parsed[2..].to_vec();
    set_preheader_fresh_array_slot_hint(&[2]);
    assert!(
        array_push_ic_loop_composition_candidate(&sliced).is_some(),
        "the preheader hint should preserve fresh-destination evidence for an OSR slice"
    );
    clear_preheader_fresh_array_slot_hint();

    let mut live_result = parsed.clone();
    live_result[14].1 = ParsedOp::StoreLocal(9);
    assert!(array_push_ic_loop_composition_candidate(&live_result).is_none());

    let mut mismatched_bound_receiver = parsed.clone();
    mismatched_bound_receiver[3].1 = ParsedOp::LoadLocal(8);
    assert!(array_push_ic_loop_composition_candidate(&mismatched_bound_receiver).is_none());

    let mut noncanonical_backedge = parsed.clone();
    noncanonical_backedge[15].1 = ParsedOp::LocalUpdateNoResult {
        slot: 3,
        increment: false,
    };
    assert!(array_push_ic_loop_composition_candidate(&noncanonical_backedge).is_none());
}

#[test]
fn array_push_ic_loop_counted_resume_contract_requires_one_isolated_push_effect() {
    let push_idx = crate::ic_table::lookup_by_key("push").expect("push IC entry");
    let length_idx = crate::ic_table::lookup_by_key("length").expect("length IC entry");
    let parsed = vec![
        (0, ParsedOp::NewArrayEmpty),
        (1, ParsedOp::InitLocal(2)),
        (4, ParsedOp::LoadLocal(3)),
        (7, ParsedOp::LoadLocal(1)),
        (10, ParsedOp::IcPropertyGet(length_idx)),
        (13, ParsedOp::Lt),
        (14, ParsedOp::JumpIfFalse(40)),
        (19, ParsedOp::LoadLocal(2)),
        (22, ParsedOp::Dup),
        (23, ParsedOp::IcMethodResolve(push_idx)),
        (26, ParsedOp::LoadLocal(1)),
        (29, ParsedOp::LoadLocal(3)),
        (32, ParsedOp::GetIndexOnObject),
        (33, ParsedOp::IcMethodCall(push_idx)),
        (35, ParsedOp::Pop),
        (
            36,
            ParsedOp::LocalUpdateNoResult {
                slot: 3,
                increment: true,
            },
        ),
        (36, ParsedOp::Jump(4)),
        (40, ParsedOp::ReturnUndef),
    ];
    let contract = array_push_ic_loop_counted_resume_contract(&parsed)
        .expect("the isolated copy push has a counted no-replay boundary");
    assert_eq!(contract.candidate.push_call_pc, 33);
    assert_eq!(contract.continuation_pc, 35);
    assert_eq!(contract.status_ok_committed_prefix_count, 1);

    let mut competing_effect = parsed.clone();
    competing_effect.insert(17, (38, ParsedOp::IcMethodCall(push_idx)));
    assert!(array_push_ic_loop_counted_resume_contract(&competing_effect).is_none());

    let mut non_dead_result = parsed;
    non_dead_result[14].1 = ParsedOp::StoreLocal(9);
    assert!(array_push_ic_loop_counted_resume_contract(&non_dead_result).is_none());
}

#[test]
fn array_push_ic_loop_composition_publishes_one_loop_head_resume_site() {
    let push_idx = crate::ic_table::lookup_by_key("push").expect("push IC entry");
    let length_idx = crate::ic_table::lookup_by_key("length").expect("length IC entry");
    let parsed = vec![
        (0, ParsedOp::NewArrayEmpty),
        (1, ParsedOp::InitLocal(2)),
        (4, ParsedOp::LoadLocal(3)),
        (7, ParsedOp::LoadLocal(1)),
        (10, ParsedOp::IcPropertyGet(length_idx)),
        (13, ParsedOp::Lt),
        (14, ParsedOp::JumpIfFalse(40)),
        (19, ParsedOp::LoadLocal(2)),
        (22, ParsedOp::Dup),
        (23, ParsedOp::IcMethodResolve(push_idx)),
        (26, ParsedOp::LoadLocal(1)),
        (29, ParsedOp::LoadLocal(3)),
        (32, ParsedOp::GetIndexOnObject),
        (33, ParsedOp::IcMethodCall(push_idx)),
        (35, ParsedOp::Pop),
        (
            36,
            ParsedOp::LocalUpdateNoResult {
                slot: 3,
                increment: true,
            },
        ),
        (36, ParsedOp::Jump(4)),
        (40, ParsedOp::ReturnUndef),
    ];
    let mut deopt_sites = crate::deopt::DeoptSiteTable::default();
    super::osr_metadata::publish_array_push_ic_loop_composition_deopt_site(
        &parsed,
        &mut deopt_sites,
    );
    super::osr_metadata::publish_array_push_ic_loop_composition_deopt_site(
        &parsed,
        &mut deopt_sites,
    );
    assert_eq!(deopt_sites.len(), 1, "publication is idempotent");
    let site = &deopt_sites[0];
    assert_eq!(site.resume_pc, 4);
    assert_eq!(site.stack_depth, 0);
    assert!(site.stack_slots.is_empty());
    assert_eq!(
        site.reason,
        crate::deopt::DeoptReason::CountedCallRegionSideEffectPrefixBailout {
            call_pc: 33,
            loop_head_pc: 4,
            induction_slot: 3,
            committed_prefix_count: 0,
        }
    );
    assert_eq!(
        site.live_locals,
        vec![crate::deopt::DeoptLiveLocal {
            interp_slot: 3,
            jit_location: crate::deopt::JitLocation::RegisterAdd { lhs: 0, rhs: 1 },
        }]
    );
}

#[test]
fn array_push_string_value_origin_is_detected_for_osr_bail() {

    let s = "x";
    let str_const = ParsedOp::PushStringConst {
        ptr: s.as_ptr() as i64,
        len: 1,
    };

    let with_string = vec![(0, ParsedOp::LoadLocal(0)), (3, str_const.clone())];
    assert!(array_method_pushed_value_is_string(&with_string));

    let with_concat = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, str_const),
        (6, ParsedOp::LoadLocal(1)),
        (9, ParsedOp::StringConcatOwnedValue),
    ];
    assert!(array_method_pushed_value_is_string(&with_concat));

    let with_number = vec![(0, ParsedOp::LoadLocal(0)), (3, ParsedOp::LoadLocal(1))];
    assert!(!array_method_pushed_value_is_string(&with_number));

    assert!(!array_method_pushed_value_is_string(&[]));
}

#[test]
fn array_push_dynamic_read_bail_is_recovered_only_for_numeric_domain() {
    let dynamic_read = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::LoadLocal(1)),
        (6, ParsedOp::LoadLocal(2)),
        (9, ParsedOp::GetIndexOnObject),
    ];
    assert!(array_method_pushed_value_is_dynamic_read(&dynamic_read));

    assert!(!array_method_pushed_value_domain_is_numeric(None));
    assert!(array_method_pushed_value_domain_is_numeric(Some(
        LocalDomain::NumberF64
    )));
    assert!(array_method_pushed_value_domain_is_numeric(Some(
        LocalDomain::SafeI64
    )));

    for domain in [
        LocalDomain::RawF64,
        LocalDomain::ObjectBits,
        LocalDomain::ObjectOrNullBits,
        LocalDomain::Null,
        LocalDomain::Undefined,
        LocalDomain::OwnedStringResult,
    ] {
        assert!(
            !array_method_pushed_value_domain_is_numeric(Some(domain)),
            "non-numeric domain {domain:?} must keep F-OSR-PUSH.2 fail-closed",
        );
    }
}

#[test]
fn fresh_array_push_indexed_read_publishes_guarded_numeric_domain_site() {
    let push_idx = crate::ic_table::lookup_by_key("push").expect("push IC entry");
    let parsed = vec![
        (0, ParsedOp::NewArrayEmpty),
        (1, ParsedOp::InitLocal(5)),
        (4, ParsedOp::LoadLocal(8)),
        (7, ParsedOp::LoadLocal(4)),
        (10, ParsedOp::Lt),
        (11, ParsedOp::JumpIfFalse(44)),
        (16, ParsedOp::LoadLocal(1)),
        (19, ParsedOp::LoadLocal(3)),
        (22, ParsedOp::GetIndexOnObject),
        (23, ParsedOp::Dup),
        (24, ParsedOp::StoreLocal(6)),
        (27, ParsedOp::Pop),
        (30, ParsedOp::LoadLocal(5)),
        (33, ParsedOp::Dup),
        (34, ParsedOp::IcMethodResolve(push_idx)),
        (37, ParsedOp::LoadLocal(6)),
        (40, ParsedOp::IcMethodCall(push_idx)),
        (42, ParsedOp::Pop),
        (44, ParsedOp::ReturnUndef),
    ];

    assert_eq!(
        fresh_array_push_indexed_read_numeric_domain_sites(&parsed),
        vec![(1, 6)]
    );
    assert_eq!(array_push1_num_receiver_slot(&parsed), Some(5));
    assert_eq!(array_push1_num_pushed_value_slot(&parsed), Some(6));
    assert_eq!(array_push1_num_return_slot(&parsed), None);
    assert_eq!(array_push1_num_return_call_pc(&parsed), u32::MAX);
    assert_eq!(array_push1_num_poststate_element_count(&parsed), 0);
    let slots = mixed_domain_slots(&parsed, &[]);
    assert!(slots.object_slots.contains(&1));
    assert!(slots.i64_slots.contains(&6));
    assert!(!slots.object_slots.contains(&6));
}

#[test]
fn fresh_array_push_indexed_read_returned_receiver_publishes_poststate_carrier() {
    let push_idx = crate::ic_table::lookup_by_key("push").expect("push IC entry");
    let parsed = vec![
        (0, ParsedOp::NewArrayEmpty),
        (1, ParsedOp::InitLocal(5)),
        (4, ParsedOp::LoadLocal(1)),
        (7, ParsedOp::LoadLocal(3)),
        (10, ParsedOp::GetIndexOnObject),
        (11, ParsedOp::Dup),
        (12, ParsedOp::StoreLocal(6)),
        (15, ParsedOp::Pop),
        (18, ParsedOp::LoadLocal(5)),
        (21, ParsedOp::Dup),
        (22, ParsedOp::IcMethodResolve(push_idx)),
        (25, ParsedOp::LoadLocal(6)),
        (28, ParsedOp::IcMethodCall(push_idx)),
        (30, ParsedOp::Pop),
        (31, ParsedOp::LoadLocal(5)),
        (34, ParsedOp::Return),
    ];

    assert_eq!(array_push1_num_receiver_slot(&parsed), Some(5));
    assert_eq!(array_push1_num_pushed_value_slot(&parsed), Some(6));
    assert_eq!(array_push1_num_return_slot(&parsed), Some(5));
    assert_eq!(array_push1_num_return_call_pc(&parsed), u32::MAX);
    assert_eq!(array_push1_num_poststate_element_count(&parsed), 1);
}

#[test]
fn fresh_array_push_indexed_read_terminal_call_return_publishes_reachability() {
    let push_idx = crate::ic_table::lookup_by_key("push").expect("push IC entry");
    let parsed = vec![
        (0, ParsedOp::NewArrayEmpty),
        (1, ParsedOp::InitLocal(6)),
        (4, ParsedOp::LoadLocal(1)),
        (7, ParsedOp::LoadLocal(3)),
        (10, ParsedOp::GetIndexOnObject),
        (11, ParsedOp::Dup),
        (12, ParsedOp::StoreLocal(5)),
        (15, ParsedOp::Pop),
        (18, ParsedOp::LoadLocal(6)),
        (21, ParsedOp::Dup),
        (22, ParsedOp::IcMethodResolve(push_idx)),
        (25, ParsedOp::LoadLocal(5)),
        (28, ParsedOp::IcMethodCall(push_idx)),
        (30, ParsedOp::Pop),
        (31, ParsedOp::LoadLocal(10)),
        (34, ParsedOp::LoadLocal(6)),
        (
            37,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 10,
            },
        ),
        (39, ParsedOp::Return),
    ];

    assert_eq!(array_push1_num_receiver_slot(&parsed), Some(6));
    assert_eq!(array_push1_num_pushed_value_slot(&parsed), Some(5));
    assert_eq!(array_push1_num_return_slot(&parsed), Some(6));
    assert_eq!(array_push1_num_return_call_pc(&parsed), 37);
    assert_eq!(array_push1_num_poststate_element_count(&parsed), 1);
}

#[test]
fn plain_entry_admits_fresh_array_push_guarded_indexed_read_contract() {
    crate::deopt::set_inline_ic_layout(crate::deopt::InlineIcLayout {
        slot_stride: 64,
        slot_payload_off: 8,
        object_shape_off: 0,
        object_shape_values_off: 0,
        vec_ptr_off: 0,
        value_size: 16,
        value_number_payload_off: 8,
        value_payload_off: 8,
        value_tag_number: 1,
        value_tag_boolean: 2,
        value_tag_string: 4,
        value_tag_object: 7,
        verified: true,
        object_array_dense_off: 16,
        object_dense_elements_off: 24,
        vec_len_off: 8,
        vec_cap_off: 16,
        array_verified: true,
        object_array_packed_all_safe_i64_off: 31,
        object_array_packed_off: 32,
        object_dense_doubles_off: 40,
        object_dense_i64_sidecar_valid_off: 33,
    });
    let mut constants = ConstantsPool::new();
    let push_idx = constants.intern(Constant::String("push".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::NewArray);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 5);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::GetIndex);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 6);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 5);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, push_idx);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 6);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 5);
    encode_op(&mut bc, Op::Return);

    let mut proto = osr_proto_with_locals(bc, 7);
    proto.constants = constants;
    let result = compile_function(&proto);
    crate::deopt::set_inline_ic_layout(crate::deopt::InlineIcLayout::default());
    result.expect("fresh array push of guarded indexed numeric read should compile at entry");
}

#[test]
fn array_push_livein_numeric_const_roots_arithmetic_push_value() {
    let pushed_expr = vec![
        (0, ParsedOp::LoadLocal(6)),
        (3, ParsedOp::LoadLocal(7)),
        (6, ParsedOp::LoadLocal(9)),
        (9, ParsedOp::PushI32(3)),
        (14, ParsedOp::BitAnd),
        (15, ParsedOp::Add),
    ];
    clear_osr_livein_numeric_const_hint();
    assert!(
        !array_method_pushed_value_is_integer_rooted(&pushed_expr),
        "without a live-in numeric fact, F-OSR-PUSH.4 must stay fail-closed"
    );

    set_osr_livein_numeric_const_hint(&[OsrLiveInNumericConst {
        slot: 7,
        value: 32.0,
    }]);
    assert!(
        array_method_pushed_value_is_integer_rooted(&pushed_expr),
        "gap + (i & 3) is numeric only after the guarded live-in fact is published"
    );
    clear_osr_livein_numeric_const_hint();
}

#[test]
fn array_push_factory_object_return_is_narrow_default_admission_shape() {
    let push_idx = crate::ic_table::lookup_by_key("push").expect("push IC entry");
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::Dup),
        (6, ParsedOp::IcMethodResolve(push_idx)),
        (9, ParsedOp::LoadLocal(5)),
        (12, ParsedOp::LoadLocal(1)),
        (15, ParsedOp::LoadLocal(2)),
        (
            18,
            ParsedOp::CallDirect {
                arity: 2,
                callee_slot: 5,
            },
        ),
        (21, ParsedOp::IcMethodCall(push_idx)),
        (23, ParsedOp::Pop),
    ];
    let object_return_pcs: std::collections::HashSet<usize> =
        direct_call2_object_return_sites(&parsed)
            .into_iter()
            .map(|(pc, _, _)| pc)
            .collect();

    assert!(object_return_pcs.contains(&18));
    assert!(array_method_pushed_value_is_direct_call_object_return(
        &parsed[..7],
        &object_return_pcs,
    ));
    assert!(has_factory_object_array_push(&parsed));

    let object_literal = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::Dup),
        (6, ParsedOp::IcMethodResolve(push_idx)),
        (9, ParsedOp::NewObjectLiteral { capacity: 3 }),
        (12, ParsedOp::Dup),
        (13, ParsedOp::StoreLocal(8)),
        (16, ParsedOp::PushI32(1)),
        (
            21,
            ParsedOp::InitPropStaticObject {
                prop_idx: 74,
                slot: 0,
                receiver_home_slot: Some(8),
            },
        ),
        (24, ParsedOp::InitLocal(5)),
        (27, ParsedOp::LoadLocal(5)),
        (30, ParsedOp::IcMethodCall(push_idx)),
    ];
    assert!(array_method_pushed_value_is_factory_object(
        &object_literal[..10],
        &std::collections::HashSet::new(),
    ));
    assert!(has_factory_object_array_push(&object_literal));

    let inline_object_literal = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::Dup),
        (6, ParsedOp::IcMethodResolve(push_idx)),
        (9, ParsedOp::NewObjectLiteral { capacity: 2 }),
        (12, ParsedOp::Dup),
        (13, ParsedOp::StoreLocal(11)),
        (16, ParsedOp::LoadLocal(6)),
        (19, ParsedOp::LoadLocal(8)),
        (22, ParsedOp::PushI32(3)),
        (27, ParsedOp::BitAnd),
        (28, ParsedOp::Add),
        (
            29,
            ParsedOp::InitPropStaticObject {
                prop_idx: 68,
                slot: 0,
                receiver_home_slot: Some(11),
            },
        ),
        (32, ParsedOp::LoadLocal(7)),
        (35, ParsedOp::LoadLocal(8)),
        (38, ParsedOp::LoadLocal(4)),
        (41, ParsedOp::Add),
        (42, ParsedOp::PushI32(1)),
        (47, ParsedOp::BitAnd),
        (48, ParsedOp::Add),
        (
            49,
            ParsedOp::InitPropStaticObject {
                prop_idx: 42,
                slot: 0,
                receiver_home_slot: Some(11),
            },
        ),
        (52, ParsedOp::IcMethodCall(push_idx)),
    ];
    assert!(array_method_pushed_value_is_factory_object(
        &inline_object_literal[..inline_object_literal.len() - 1],
        &std::collections::HashSet::new(),
    ));
    assert!(has_factory_object_array_push(&inline_object_literal));
    assert_eq!(
        array_push1_obj_effect_consumer_candidate_count(&inline_object_literal),
        1
    );
    assert_eq!(
        array_push1_obj_result_transport_consumer_count(&inline_object_literal),
        1
    );
    assert_eq!(
        array_push1_obj_static_init_prop_count(&inline_object_literal),
        2
    );
    assert_eq!(
        array_push1_obj_receiver_slot(&inline_object_literal),
        Some(0)
    );

    let dynamic_read = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::Dup),
        (6, ParsedOp::IcMethodResolve(push_idx)),
        (9, ParsedOp::LoadLocal(1)),
        (12, ParsedOp::LoadLocal(2)),
        (15, ParsedOp::GetIndexOnObject),
        (18, ParsedOp::IcMethodCall(push_idx)),
    ];
    assert!(!has_factory_object_array_push(&dynamic_read));
    assert_eq!(
        array_push1_obj_effect_consumer_candidate_count(&dynamic_read),
        0
    );
    assert_eq!(
        array_push1_obj_result_transport_consumer_count(&dynamic_read),
        0
    );
    assert_eq!(array_push1_obj_static_init_prop_count(&dynamic_read), 0);
    assert_eq!(array_push1_obj_receiver_slot(&dynamic_read), None);
}

#[test]
fn factory_object_push_counted_prefix_route_requires_loop_head_deopt_consumer() {
    let push_idx = crate::ic_table::lookup_by_key("push").expect("push IC entry");
    let parsed = vec![
        (194, ParsedOp::LoadLocal(3)),
        (197, ParsedOp::LoadLocal(1)),
        (200, ParsedOp::Lt),
        (201, ParsedOp::JumpIfFalse(260)),
        (206, ParsedOp::LoadLocal(2)),
        (209, ParsedOp::Dup),
        (212, ParsedOp::IcMethodResolve(push_idx)),
        (215, ParsedOp::LoadLocal(5)),
        (218, ParsedOp::LoadLocal(1)),
        (
            221,
            ParsedOp::CallDirect {
                arity: 2,
                callee_slot: 5,
            },
        ),
        (223, ParsedOp::IcMethodCall(push_idx)),
        (225, ParsedOp::Pop),
        (226, ParsedOp::LoadLocal(3)),
        (229, ParsedOp::Inc),
        (230, ParsedOp::StoreLocal(3)),
        (233, ParsedOp::Jump(194)),
    ];
    let deopt_sites = vec![crate::deopt::DeoptSite {
        reason: crate::deopt::DeoptReason::CountedCallRegionSideEffectPrefixBailout {
            call_pc: 223,
            loop_head_pc: 194,
            induction_slot: 3,
            committed_prefix_count: 0,
        },
        resume_pc: 194,
        live_locals: vec![crate::deopt::DeoptLiveLocal {
            interp_slot: 3,
            jit_location: crate::deopt::JitLocation::RegisterAdd { lhs: 0, rhs: 1 },
        }],
        stack_depth: 0,
        stack_slots: Vec::new(),
    }];

    let contract = factory_object_push_counted_prefix_deopt_route_contract(&parsed, &deopt_sites)
        .expect("factory object push should accept counted-prefix loop-head deopt route");

    assert_eq!(contract.effect_consumer_candidate_count, 1);
    assert_eq!(contract.result_transport_consumer_count, 1);
    assert_eq!(contract.receiver_slot, 2);
    assert_eq!(contract.loop_head_pc, 194);
    assert_eq!(contract.call_pc, 223);
    assert_eq!(contract.induction_slot, 3);
    assert_eq!(
        contract.reconstructed_location,
        crate::deopt::JitLocation::RegisterAdd { lhs: 0, rhs: 1 }
    );
    assert_eq!(
        contract.first_missing,
        "factory-object-push-generated-status-prefix-emitter"
    );

    let overflow_only = vec![crate::deopt::DeoptSite {
        reason: crate::deopt::DeoptReason::IntegerOverflow { op_pc: 225 },
        resume_pc: 226,
        live_locals: Vec::new(),
        stack_depth: 1,
        stack_slots: vec![crate::deopt::DeoptLiveLocal {
            interp_slot: 0,
            jit_location: crate::deopt::JitLocation::Register(0),
        }],
    }];
    assert!(
        factory_object_push_counted_prefix_deopt_route_contract(&parsed, &overflow_only).is_none(),
        "after-push integer-overflow resume must not satisfy committed push replay safety"
    );
}

#[test]
fn factory_object_push_counted_prefix_route_accepts_overflow_plus_prefix_site() {
    let push_idx = crate::ic_table::lookup_by_key("push").expect("push IC entry");
    let parsed = vec![
        (0, ParsedOp::LoadLocal(3)),
        (3, ParsedOp::LoadLocal(1)),
        (6, ParsedOp::Lt),
        (7, ParsedOp::JumpIfFalse(260)),
        (10, ParsedOp::LoadLocal(2)),
        (13, ParsedOp::Dup),
        (16, ParsedOp::IcMethodResolve(push_idx)),
        (19, ParsedOp::NewObjectLiteral { capacity: 1 }),
        (22, ParsedOp::Dup),
        (23, ParsedOp::StoreLocal(8)),
        (26, ParsedOp::PushI32(1)),
        (
            29,
            ParsedOp::InitPropStaticObject {
                prop_idx: 74,
                slot: 0,
                receiver_home_slot: Some(8),
            },
        ),
        (32, ParsedOp::IcMethodCall(push_idx)),
        (34, ParsedOp::Pop),
        (35, ParsedOp::LoadLocal(2)),
        (38, ParsedOp::Dup),
        (41, ParsedOp::IcMethodResolve(push_idx)),
        (44, ParsedOp::NewObjectLiteral { capacity: 1 }),
        (47, ParsedOp::Dup),
        (48, ParsedOp::StoreLocal(9)),
        (51, ParsedOp::PushI32(2)),
        (
            54,
            ParsedOp::InitPropStaticObject {
                prop_idx: 75,
                slot: 0,
                receiver_home_slot: Some(9),
            },
        ),
        (57, ParsedOp::IcMethodCall(push_idx)),
        (59, ParsedOp::Pop),
        (60, ParsedOp::LoadLocal(3)),
        (63, ParsedOp::PushI32(1)),
        (66, ParsedOp::Add),
        (67, ParsedOp::Dup),
        (68, ParsedOp::StoreLocal(3)),
        (69, ParsedOp::Pop),
        (72, ParsedOp::Jump(0)),
    ];
    let deopt_sites = vec![
        crate::deopt::DeoptSite {
            reason: crate::deopt::DeoptReason::IntegerOverflow { op_pc: 66 },
            resume_pc: 67,
            live_locals: Vec::new(),
            stack_depth: 1,
            stack_slots: vec![crate::deopt::DeoptLiveLocal {
                interp_slot: 0,
                jit_location: crate::deopt::JitLocation::Register(0),
            }],
        },
        crate::deopt::DeoptSite {
            reason: crate::deopt::DeoptReason::CountedCallRegionSideEffectPrefixBailout {
                call_pc: 32,
                loop_head_pc: 0,
                induction_slot: 3,
                committed_prefix_count: 0,
            },
            resume_pc: 0,
            live_locals: vec![crate::deopt::DeoptLiveLocal {
                interp_slot: 3,
                jit_location: crate::deopt::JitLocation::RegisterAdd { lhs: 0, rhs: 1 },
            }],
            stack_depth: 0,
            stack_slots: Vec::new(),
        },
    ];

    assert_eq!(array_push1_obj_effect_consumer_candidate_count(&parsed), 0);
    let contract = factory_object_push_counted_prefix_deopt_route_contract(&parsed, &deopt_sites)
        .expect("multi-arm factory push route should accept counted-prefix site beside overflow");

    assert_eq!(contract.effect_consumer_candidate_count, 0);
    assert_eq!(contract.result_transport_consumer_count, 0);
    assert_eq!(contract.receiver_slot, 2);
    assert_eq!(contract.loop_head_pc, 0);
    assert_eq!(contract.call_pc, 32);
    assert_eq!(contract.induction_slot, 3);
    assert_eq!(
        contract.first_missing,
        "factory-object-push-generated-status-prefix-emitter"
    );

    let branch = factory_object_push_generated_status_branch_deopt_trip_consumer_contract(
        &parsed,
        &deopt_sites,
    )
    .expect("factory object push route should publish generated status branch contract");
    assert_eq!(branch.status_helper_symbol, "jit_array_push1_obj_status");
    assert_eq!(
        branch.status_helper_params,
        vec!["receiver_payload:i64", "value_payload:i64"]
    );
    assert_eq!(
        branch.status_helper_result,
        "CountedCallRegionHelperStatusCarrier:i64"
    );
    assert_eq!(branch.status_ok_value, 0);
    assert!(branch.status_ok_commits_effect);
    assert_eq!(branch.status_ok_committed_prefix_count, 1);
    assert_eq!(branch.status_ok_continuation_pc, 34);
    assert_eq!(branch.status_ok_continuation_op, "Pop");
    assert!(branch.status_ok_result_discard_ready);
    assert_eq!(
        branch.status_ok_continuation_requirement,
        "branch-to-post-push-continuation-without-replaying-committed-push"
    );
    assert_eq!(branch.status_branch_condition, "tagged-carrier-failure");
    assert_eq!(branch.deopt_helper_name, "deopt_trip");
    assert_eq!(branch.deopt_trip_arg_count, 5);
    assert_eq!(branch.site_id_arg_index, 0);
    assert_eq!(branch.current_induction_arg_index, 1);
    assert_eq!(branch.committed_prefix_arg_index, 2);
    assert_eq!(
        branch.reconstructed_location,
        crate::deopt::JitLocation::RegisterAdd { lhs: 0, rhs: 1 }
    );
    assert_eq!(
        branch.first_missing,
        "factory-object-push-generated-status-branch-emission"
    );
}
