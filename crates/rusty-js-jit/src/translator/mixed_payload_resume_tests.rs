use super::*;

#[test]
fn mixed_payload_pre_codegen_resume_accepts_source_relative_storelocal_resume() {
    let parsed = vec![(52, ParsedOp::LoadLocal(3)), (134, ParsedOp::StoreLocal(3))];
    let deopt_sites = vec![crate::deopt::DeoptSite {
        reason: crate::deopt::DeoptReason::SideEffectCallError { call_pc: 79 },
        resume_pc: 82,
        live_locals: vec![crate::deopt::DeoptLiveLocal {
            interp_slot: 3,
            jit_location: crate::deopt::JitLocation::Register(0),
        }],
        stack_depth: 0,
        stack_slots: Vec::new(),
    }];
    let mut domains = vec![LocalDomain::RawF64; 5];
    domains[3] = LocalDomain::NumberF64;

    assert!(
        dynamic_call_mixed_payload_pre_codegen_resume_mode_ready(
            &parsed,
            &[],
            &deopt_sites,
            5,
            Some(&domains),
        ),
        "source-relative deopt resume pc should match the absolute parsed StoreLocal"
    );
}

#[test]
fn mixed_payload_pre_codegen_resume_predicts_callmethod_storelocal_deopt_site() {
    let parsed = vec![
        (52, ParsedOp::LoadLocal(1)),
        (55, ParsedOp::LoadLocal(4)),
        (79, ParsedOp::CallObjectMethod1MixedVoid { prop_idx: 0 }),
        (127, ParsedOp::Pop),
        (128, ParsedOp::LoadLocal(3)),
        (131, ParsedOp::ResetLocalCellNop),
        (134, ParsedOp::StoreLocal(3)),
        (137, ParsedOp::LoadLocal(3)),
    ];
    let mut domains = vec![LocalDomain::RawF64; 5];
    domains[1] = LocalDomain::ObjectBits;
    domains[3] = LocalDomain::NumberF64;
    domains[4] = LocalDomain::OwnedStringResult;

    assert!(
        dynamic_call_mixed_payload_pre_codegen_resume_mode_ready(
            &parsed,
            &[],
            &[],
            5,
            Some(&domains),
        ),
        "pre-codegen predictor should publish the later status-deopt storelocal continuation"
    );
}

#[test]
fn mixed_payload_pre_codegen_resume_predicts_host_native_storelocal_deopt_site() {
    let parsed = vec![
        (52, ParsedOp::LoadLocal(1)),
        (55, ParsedOp::LoadLocal(4)),
        (
            79,
            ParsedOp::HostNativeMethod2Void {
                receiver_slot: 1,
                prop_idx: 0,
                object_kind: crate::ic_table::HostNativeObjectKind::Map,
            },
        ),
        (127, ParsedOp::Pop),
        (128, ParsedOp::LoadLocal(3)),
        (131, ParsedOp::ResetLocalCellNop),
        (134, ParsedOp::StoreLocal(3)),
        (137, ParsedOp::LoadLocal(3)),
    ];
    let mut domains = vec![LocalDomain::RawF64; 5];
    domains[1] = LocalDomain::ObjectBits;
    domains[3] = LocalDomain::NumberF64;
    domains[4] = LocalDomain::OwnedStringResult;

    assert!(
        dynamic_call_mixed_payload_pre_codegen_resume_mode_ready(
            &parsed,
            &[],
            &[],
            5,
            Some(&domains),
        ),
        "host-native status-deopt path should publish the later storelocal continuation"
    );
}
