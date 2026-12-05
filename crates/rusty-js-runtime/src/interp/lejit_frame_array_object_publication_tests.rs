
use super::*;

#[test]
fn classifies_helper68_stackslot_object_publication_local() {
    let sites = vec![
        rusty_js_jit::DeoptSite {
            reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id: 68 },
            resume_pc: 102,
            live_locals: vec![
                rusty_js_jit::DeoptLiveLocal {
                    interp_slot: 2,
                    jit_location: rusty_js_jit::deopt::JitLocation::StackSlot(0),
                },
                rusty_js_jit::DeoptLiveLocal {
                    interp_slot: 3,
                    jit_location: rusty_js_jit::deopt::JitLocation::StackSlot(8),
                },
            ],
            stack_depth: 0,
            stack_slots: Vec::new(),
        },
        rusty_js_jit::DeoptSite {
            reason: rusty_js_jit::DeoptReason::IntegerOverflow { op_pc: 64 },
            resume_pc: 65,
            live_locals: Vec::new(),
            stack_depth: 1,
            stack_slots: vec![rusty_js_jit::DeoptLiveLocal {
                interp_slot: 0,
                jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
            }],
        },
    ];

    let blockers = lejit_frame_array_object_publication_deopt_blockers(&sites, &[3, 4]);

    assert_eq!(
        blockers,
        vec![
            "0:helper=RuntimeHelperBailout { helper_id: 68 }:local=3:stack8:publication-object"
                .to_string()
        ]
    );
}

#[test]
fn ignores_stackslot_live_locals_outside_object_publication_slots() {
    let sites = vec![rusty_js_jit::DeoptSite {
        reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id: 68 },
        resume_pc: 102,
        live_locals: vec![rusty_js_jit::DeoptLiveLocal {
            interp_slot: 2,
            jit_location: rusty_js_jit::deopt::JitLocation::StackSlot(0),
        }],
        stack_depth: 0,
        stack_slots: Vec::new(),
    }];

    let blockers = lejit_frame_array_object_publication_deopt_blockers(&sites, &[3, 4]);

    assert!(blockers.is_empty());
}

#[test]
fn classifies_snapshot_object_root_for_stackslot_publication_local() {
    let sites = vec![rusty_js_jit::DeoptSite {
        reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id: 68 },
        resume_pc: 102,
        live_locals: vec![rusty_js_jit::DeoptLiveLocal {
            interp_slot: 3,
            jit_location: rusty_js_jit::deopt::JitLocation::StackSlot(8),
        }],
        stack_depth: 0,
        stack_slots: Vec::new(),
    }];
    let snapshot = vec![
        Value::Undefined,
        Value::Undefined,
        Value::Undefined,
        Value::Object(rusty_js_gc::ObjectId(17)),
    ];

    let roots = lejit_frame_array_object_publication_snapshot_roots(&sites, &[3, 4], &snapshot);

    assert_eq!(roots.len(), 1);
    assert!(roots[0].contains("local=3:stack8"), "{roots:?}");
    assert!(roots[0].contains("rooted=true"), "{roots:?}");
}

#[test]
fn classifies_missing_snapshot_object_root_for_stackslot_publication_local() {
    let sites = vec![rusty_js_jit::DeoptSite {
        reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id: 68 },
        resume_pc: 102,
        live_locals: vec![rusty_js_jit::DeoptLiveLocal {
            interp_slot: 3,
            jit_location: rusty_js_jit::deopt::JitLocation::StackSlot(8),
        }],
        stack_depth: 0,
        stack_slots: Vec::new(),
    }];
    let snapshot = vec![
        Value::Undefined,
        Value::Undefined,
        Value::Undefined,
        Value::Number(17.0),
    ];

    let roots = lejit_frame_array_object_publication_snapshot_roots(&sites, &[3, 4], &snapshot);

    assert_eq!(roots.len(), 1);
    assert!(roots[0].contains("rooted=false"), "{roots:?}");
}

#[test]
fn derives_coordinate_checked_site135_shape_trip_candidate() {
    let snapshot = vec![
        Value::Undefined,
        Value::Undefined,
        Value::Undefined,
        Value::Undefined,
        Value::Undefined,
        Value::Object(rusty_js_gc::ObjectId(3304)),
    ];

    let candidate = lejit_frame_array_object_publication_shape_trip_frame_base_candidate(
        58,
        140,
        82,
        &[3, 4, 5],
        &[1, 0, 6, 2, 3, 7],
        &snapshot,
    )
    .expect("the normalized slice end must name the sole missing object storeback slot");

    assert_eq!(candidate.request.interp_slot, 5);
    assert_eq!(candidate.request.synthetic_resume_pc, 82);
    assert_eq!(candidate.snapshot_object_id, rusty_js_gc::ObjectId(3304));
    assert_eq!(candidate.source_resume_pc, 140);
}

#[test]
fn rejects_site135_candidate_when_normalized_coordinate_misses_source_end() {
    let snapshot = vec![
        Value::Undefined,
        Value::Undefined,
        Value::Undefined,
        Value::Undefined,
        Value::Undefined,
        Value::Object(rusty_js_gc::ObjectId(3304)),
    ];

    assert!(
        lejit_frame_array_object_publication_shape_trip_frame_base_candidate(
            58,
            141,
            82,
            &[3, 4, 5],
            &[1, 0, 6, 2, 3, 7],
            &snapshot,
        )
        .is_none()
    );
}

#[test]
fn roots_coordinate_checked_site135_carrier_only_for_transaction_lifetime() {
    let mut rt = Runtime::new();
    let object_id = rt.alloc_object(crate::value::Object::new_ordinary());
    let candidate =
        super::lejit_frame_array_object_publication::ShapeTripFrameBaseCarrierCandidate {
            request: rusty_js_jit::deopt::ShapeTripFrameBaseCarrierRequest::new(5, 0, 5, 82, 5)
                .expect("coherent Site135 carrier request"),
            snapshot_object_id: object_id,
            source_resume_pc: 140,
        };
    let roots_before = super::frame::TEMP_VALUE_ROOTS.with(|roots| roots.borrow().len());

    let carrier = super::lejit_frame_array_object_publication::
        lejit_frame_array_object_publication_shape_trip_frame_base_rooted_carrier(
            &mut rt, candidate,
        )
        .expect("a live candidate object must receive a scoped root");
    assert_eq!(carrier.object_id, object_id);
    assert_eq!(carrier.request.synthetic_resume_pc, 82);
    assert_eq!(carrier.source_resume_pc, 140);
    assert!(carrier.rooted);
    assert!(!carrier.execution_admitted);
    assert_eq!(
        carrier.next_owner,
        "site135-generated-invocation-and-no-replay-recovery-transaction"
    );
    assert_eq!(
        super::frame::TEMP_VALUE_ROOTS.with(|roots| roots.borrow().len()),
        roots_before + 1,
        "the carrier must retain exactly one temporary object root"
    );

    let module = rusty_js_bytecode::compile_module("0;").expect("collection probe module");
    let mut frame = Frame::new_module(&module);
    rt.request_collect();
    rt.run_frame(&mut frame)
        .expect("rooted collection probe must complete");
    assert!(
        rt.heap.get(object_id).is_some(),
        "the carrier root must keep the object alive across collection"
    );

    drop(carrier);
    assert_eq!(
        super::frame::TEMP_VALUE_ROOTS.with(|roots| roots.borrow().len()),
        roots_before,
        "the root must leave with the transaction"
    );
    let mut post_drop_frame = Frame::new_module(&module);
    rt.request_collect();
    rt.run_frame(&mut post_drop_frame)
        .expect("post-drop collection probe must complete");
    assert!(
        rt.heap.get(object_id).is_none(),
        "the object must become collectible once the transaction drops"
    );
}

#[test]
fn roots_site135_carrier_from_live_boundary_coordinate() {
    let mut rt = Runtime::new();
    let object_id = rt.alloc_object(crate::value::Object::new_ordinary());
    let snapshot = vec![
        Value::Undefined,
        Value::Undefined,
        Value::Undefined,
        Value::Undefined,
        Value::Undefined,
        Value::Object(object_id),
    ];

    let carrier = super::lejit_frame_array_object_publication::
        lejit_frame_array_object_publication_shape_trip_frame_base_rooted_boundary_carrier(
            &mut rt,
            58,
            140,
            82,
            &[3, 4, 5],
            &[1, 0, 6, 2, 3, 7],
            &snapshot,
        )
        .expect("the live boundary must retain the coordinate-checked object");

    assert_eq!(carrier.object_id, object_id);
    assert_eq!(carrier.request.synthetic_resume_pc, 82);
    assert_eq!(carrier.source_resume_pc, 140);
    assert!(carrier.rooted);
    assert!(!carrier.execution_admitted);
}

#[test]
fn accepts_only_the_exact_rooted_site135_frame_base_packet() {
    let mut rt = Runtime::new();
    let object_id = rt.alloc_object(crate::value::Object::new_ordinary());
    let snapshot = vec![
        Value::Undefined,
        Value::Undefined,
        Value::Undefined,
        Value::Undefined,
        Value::Undefined,
        Value::Object(object_id),
    ];
    let carrier = super::lejit_frame_array_object_publication::
        lejit_frame_array_object_publication_shape_trip_frame_base_rooted_boundary_carrier(
            &mut rt,
            58,
            140,
            82,
            &[3, 4, 5],
            &[1, 0, 6, 2, 3, 7],
            &snapshot,
        )
        .expect("the rooted Site135 carrier should exist");
    let state = rusty_js_jit::DeoptRecoveredState {
        reason: rusty_js_jit::DeoptReason::ICShapeMismatch { ic_id: 0 },
        resume_pc: 82,
        local_values: vec![(5, i64::from(object_id.0))],
        stack_values: Vec::new(),
    };

    let packet = super::lejit_frame_array_object_publication::
        lejit_frame_array_object_publication_shape_trip_frame_base_packet(&carrier, &state)
        .expect("the exact carrier packet should be accepted");
    assert_eq!(packet.source_resume_pc, 140);
    assert_eq!(packet.interp_slot, 5);
    assert_eq!(packet.object_id, object_id);

    let wrong_identity = rusty_js_jit::DeoptRecoveredState {
        local_values: vec![(5, i64::from(object_id.0) + 1)],
        ..state
    };
    assert!(super::lejit_frame_array_object_publication::
        lejit_frame_array_object_publication_shape_trip_frame_base_packet(
            &carrier,
            &wrong_identity,
        )
        .is_none());
}

#[test]
fn routes_writebackrmw_owned_string_add_compile_error_to_specific_successor() {
    let err =
        "Add at pc=271: owned string result requires exact local-string concat/writeback shape";

    assert_eq!(
        lejit_compile_error_next_receiver(err),
        "P-LEJIT-SURFACE-STRESS-WRITEBACKRMW-OWNED-STRING-ADD-PC271-COMPILE-ADMISSION-2026-09-20"
    );
}

#[test]
fn routes_initpropstatic_compile_error_to_specific_successor() {
    let err = "InitPropStaticSlot at pc=147: only fresh-object static init with represented value domain admitted";

    assert_eq!(
        lejit_compile_error_next_receiver(err),
        "P-LEJIT-SURFACE-STRESS-WRITEBACKRMW-INITPROPSTATIC-FRESH-OBJECT-VALUE-DOMAIN-2026-09-20"
    );
}

#[test]
fn routes_writebackrmw_setprop_compile_error_to_specific_successor() {
    let err =
        "function-tier SetPropOnObject disabled until named property writeback/deopt contract closes";

    assert_eq!(
        lejit_compile_error_next_receiver(err),
        "P-LEJIT-SURFACE-STRESS-WRITEBACKRMW-SETPROPONOBJECT-NAMED-WRITEBACK-DEOPT-CONTRACT-2026-09-20"
    );
}
