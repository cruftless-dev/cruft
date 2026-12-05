use super::*;

#[ignore = "Φ-EXT 3: i64-specific behavior; revisit at Move 2 typed-i64 fast path"]
#[test]
fn jit_typed_i64_sum() {

    use rusty_js_bytecode::op::{encode_i32, encode_u16};
    let mut bc = Vec::new();

    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 1);

    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 2);
    let loop_top = bc.len();

    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::LoadArg);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LtI64);

    encode_op(&mut bc, Op::JumpIfFalse);
    let jif_disp_at = bc.len();
    encode_i32(&mut bc, 0);

    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::AddI64);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 1);

    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::IncI64);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 2);

    encode_op(&mut bc, Op::Jump);
    let jump_disp_at = bc.len();
    let jump_next_pc = bc.len() + 4;
    encode_i32(&mut bc, loop_top as i32 - jump_next_pc as i32);

    let exit_pc = bc.len();

    let jif_disp = exit_pc as i32 - (jif_disp_at + 4) as i32;
    bc[jif_disp_at..jif_disp_at + 4].copy_from_slice(&jif_disp.to_le_bytes());

    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::Return);

    encode_op(&mut bc, Op::ReturnUndef);
    let _ = jump_disp_at;

    let mut proto = empty_proto(bc, 1);
    proto.locals.push(LocalDescriptor {
        name: "s".to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: false,
    });
    proto.locals.push(LocalDescriptor {
        name: "i".to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: false,
    });

    let jit = compile_function(&proto).expect("typed-i64 JIT compile failed");
    assert_eq!(jit.func.call1(0.0_f64), 0.0_f64);
    assert_eq!(jit.func.call1(5.0_f64), 10.0_f64);
    assert_eq!(jit.func.call1(100.0_f64), 4950.0_f64);
    assert_eq!(jit.func.call1(1_000_000 as f64), 499_999_500_000_i64 as f64);
}

#[ignore = "Φ-EXT 3: i64-specific behavior; revisit at Move 2 typed-i64 fast path"]
#[test]
fn guarded_sub_trips_on_overflow() {
    use crate::deopt::{
        clear_current_deopt_sites, set_current_deopt_sites, take_last_deopt, DeoptReason,
    };

    std::env::set_var("CRUFT_JIT_GUARD_OVERFLOW", "1");
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadArg);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadArg);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::Sub);
    encode_op(&mut bc, Op::Return);
    let proto = empty_proto(bc, 2);
    let jit = compile_function(&proto).expect("guarded compile failed");
    std::env::remove_var("CRUFT_JIT_GUARD_OVERFLOW");

    assert_eq!(jit.deopt_sites.len(), 1);
    set_current_deopt_sites(&jit.deopt_sites);

    assert_eq!(jit.func.call2(10.0_f64, 3.0_f64), 7.0_f64);
    assert!(take_last_deopt().is_none());

    let r = jit.func.call2(i64::MIN as f64, 1 as f64);
    assert_eq!(r, 0 as f64, "guarded sub trips on i64::MIN - 1");
    let state = take_last_deopt().expect("sub overflow should trip");
    assert!(matches!(state.reason, DeoptReason::IntegerOverflow { .. }));
    assert_eq!(state.local_values, vec![(0, i64::MIN), (1, 1)]);

    clear_current_deopt_sites();
}

#[ignore = "Φ-EXT 3: i64-specific behavior; revisit at Move 2 typed-i64 fast path"]
#[test]
fn guarded_mul_trips_on_overflow() {
    use crate::deopt::{
        clear_current_deopt_sites, set_current_deopt_sites, take_last_deopt, DeoptReason,
    };

    std::env::set_var("CRUFT_JIT_GUARD_OVERFLOW", "1");
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadArg);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadArg);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::Mul);
    encode_op(&mut bc, Op::Return);
    let proto = empty_proto(bc, 2);
    let jit = compile_function(&proto).expect("guarded compile failed");
    std::env::remove_var("CRUFT_JIT_GUARD_OVERFLOW");

    assert_eq!(jit.deopt_sites.len(), 1);
    set_current_deopt_sites(&jit.deopt_sites);

    assert_eq!(jit.func.call2(1000.0_f64, 1000.0_f64), 1_000_000 as f64);
    assert!(take_last_deopt().is_none());

    let r = jit.func.call2(i64::MAX as f64, 2 as f64);
    assert_eq!(r, 0 as f64, "guarded mul trips on i64::MAX * 2");
    let state = take_last_deopt().expect("mul overflow should trip");
    assert!(matches!(state.reason, DeoptReason::IntegerOverflow { .. }));
    assert_eq!(state.local_values, vec![(0, i64::MAX), (1, 2)]);

    clear_current_deopt_sites();
}

#[ignore = "Φ-EXT 3: i64-specific behavior; revisit at Move 2 typed-i64 fast path"]
#[test]
fn jit_lowers_getprop_on_object_calls_stub() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadArg);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::GetPropOnObject);
    encode_u16(&mut bc, 7);
    encode_op(&mut bc, Op::Return);
    let proto = empty_proto(bc, 1);
    let jit = compile_function(&proto).expect("JIT-EXT 20 should compile GetPropOnObject");

    let r = jit.func.call1(100.0_f64);
    assert_eq!(
        r, 25607 as f64,
        "JIT-compiled GetPropOnObject should call the stub helper and return its result; got {r}"
    );

    let r = jit.func.call1(42.0_f64);
    assert_eq!(r, 10759 as f64);
}

#[ignore = "Φ-EXT 3: i64-specific behavior; revisit at Move 2 typed-i64 fast path"]
#[test]
fn shape_trip_at_entry_demonstrator() {
    use crate::deopt::{
        clear_current_deopt_sites, set_current_deopt_sites, set_force_shape_trip, take_last_deopt,
        DeoptReason,
    };

    std::env::set_var("CRUFT_JIT_FORCE_SHAPE_TRIP", "1");
    std::env::set_var("CRUFT_LEJIT_TI64", "0");
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadArg);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadArg);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::Return);
    let proto = empty_proto(bc, 2);
    let jit = compile_function(&proto).expect("shape-trip compile failed");
    std::env::remove_var("CRUFT_JIT_FORCE_SHAPE_TRIP");
    std::env::remove_var("CRUFT_LEJIT_TI64");

    assert_eq!(jit.deopt_sites.len(), 1, "expected one entry-shape site");
    assert!(matches!(
        jit.deopt_sites[0].reason,
        DeoptReason::ICShapeMismatch { .. }
    ));
    assert_eq!(jit.deopt_sites[0].resume_pc, 0);

    set_current_deopt_sites(&jit.deopt_sites);

    set_force_shape_trip(false);
    assert_eq!(jit.func.call2(7.0_f64, 5.0_f64), 12.0_f64);
    assert!(
        take_last_deopt().is_none(),
        "no trip when JIT_FORCE_SHAPE_TRIP is false"
    );

    set_force_shape_trip(true);
    let r = jit.func.call2(7.0_f64, 5.0_f64);
    assert_eq!(r, 0 as f64, "trip should return sentinel; got {r}");
    let state = take_last_deopt().expect("flag-on trip should record state");
    assert!(
        matches!(state.reason, DeoptReason::ICShapeMismatch { .. }),
        "trip reason should be ICShapeMismatch; got {:?}",
        state.reason
    );
    assert_eq!(state.resume_pc, 0, "trip site is at function entry");
    assert_eq!(
        state.local_values,
        vec![(0, 7), (1, 5)],
        "recovered locals should be the original args"
    );

    set_force_shape_trip(false);
    assert_eq!(jit.func.call2(3.0_f64, 4.0_f64), 7.0_f64);
    assert!(take_last_deopt().is_none());

    clear_current_deopt_sites();
}

#[ignore = "Φ-EXT 3: i64-specific behavior; revisit at Move 2 typed-i64 fast path"]
#[test]
fn guarded_inc_trips_on_overflow() {
    use crate::deopt::{
        clear_current_deopt_sites, set_current_deopt_sites, take_last_deopt, DeoptReason,
    };

    std::env::set_var("CRUFT_JIT_GUARD_OVERFLOW", "1");
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadArg);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Inc);
    encode_op(&mut bc, Op::Return);
    let proto = empty_proto(bc, 1);
    let jit = compile_function(&proto).expect("guarded compile failed");
    std::env::remove_var("CRUFT_JIT_GUARD_OVERFLOW");

    assert_eq!(jit.deopt_sites.len(), 1);
    set_current_deopt_sites(&jit.deopt_sites);

    assert_eq!(jit.func.call1(7.0_f64), 8.0_f64);
    assert!(take_last_deopt().is_none());

    let r = jit.func.call1(i64::MAX as f64);
    assert_eq!(r, 0 as f64, "guarded inc trips on i64::MAX + 1");
    let state = take_last_deopt().expect("inc overflow should trip");
    assert!(matches!(state.reason, DeoptReason::IntegerOverflow { .. }));

    clear_current_deopt_sites();
}

#[ignore = "Φ-EXT 3: i64-specific behavior; revisit at Move 2 typed-i64 fast path"]
#[test]
fn guarded_dec_trips_on_overflow() {
    use crate::deopt::{
        clear_current_deopt_sites, set_current_deopt_sites, take_last_deopt, DeoptReason,
    };

    std::env::set_var("CRUFT_JIT_GUARD_OVERFLOW", "1");
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadArg);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Dec);
    encode_op(&mut bc, Op::Return);
    let proto = empty_proto(bc, 1);
    let jit = compile_function(&proto).expect("guarded compile failed");
    std::env::remove_var("CRUFT_JIT_GUARD_OVERFLOW");

    assert_eq!(jit.deopt_sites.len(), 1);
    set_current_deopt_sites(&jit.deopt_sites);

    assert_eq!(jit.func.call1(7.0_f64), 6.0_f64);
    assert!(take_last_deopt().is_none());

    let r = jit.func.call1(i64::MIN as f64);
    assert_eq!(r, 0 as f64, "guarded dec trips on i64::MIN - 1");
    let state = take_last_deopt().expect("dec overflow should trip");
    assert!(matches!(state.reason, DeoptReason::IntegerOverflow { .. }));

    clear_current_deopt_sites();
}

#[ignore = "Φ-EXT 3: i64-specific behavior; revisit at Move 2 typed-i64 fast path"]
#[test]
fn guarded_add_trips_on_overflow() {
    use crate::deopt::{
        clear_current_deopt_sites, set_current_deopt_sites, take_last_deopt, DeoptReason,
    };

    std::env::set_var("CRUFT_JIT_GUARD_OVERFLOW", "1");

    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadArg);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadArg);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::Return);
    let proto = empty_proto(bc, 2);
    let jit = compile_function(&proto).expect("guarded compile failed");

    std::env::remove_var("CRUFT_JIT_GUARD_OVERFLOW");

    assert_eq!(
        jit.deopt_sites.len(),
        1,
        "expected exactly one DeoptSite; got {:?}",
        jit.deopt_sites
    );
    assert!(matches!(
        jit.deopt_sites[0].reason,
        DeoptReason::IntegerOverflow { .. }
    ));

    set_current_deopt_sites(&jit.deopt_sites);

    let r = jit.func.call2(2.0_f64, 3.0_f64);
    assert_eq!(r, 5 as f64);
    assert!(
        take_last_deopt().is_none(),
        "no-overflow call should not trip"
    );

    let r = jit.func.call2(i64::MAX as f64, 1 as f64);
    assert_eq!(
        r, 0 as f64,
        "guarded JIT should return sentinel on trip; got {r}"
    );

    let state = take_last_deopt().expect("overflow should have tripped");
    assert!(matches!(state.reason, DeoptReason::IntegerOverflow { .. }));

    assert_eq!(state.local_values, vec![(0, i64::MAX), (1, 1)]);

    assert_eq!(state.stack_values, vec![(0, i64::MAX), (1, 1)]);

    clear_current_deopt_sites();
}
