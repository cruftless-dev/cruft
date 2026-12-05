use super::JitFn;

extern "C" fn scalar_return3_probe(a: f64, b: f64, c: f64) -> f64 {
    a + b + c
}

extern "C" fn scalar_storeback3_probe(a0: f64, a1: f64, a2: f64, out: *mut f64) -> f64 {
    unsafe {
        *out = a0 + a1 + a2;
    }
    0.0
}

extern "C" fn scalar_storeback9_probe(
    a0: f64,
    a1: f64,
    a2: f64,
    a3: f64,
    a4: f64,
    a5: f64,
    a6: f64,
    a7: f64,
    a8: f64,
    out: *mut f64,
) -> f64 {
    unsafe {
        *out = a0 + a1 + a2 + a3 + a4 + a5 + a6 + a7 + a8;
    }
    0.0
}

extern "C" fn scalar_mixed_i64_storeback2_object_head_probe(
    object_id: i64,
    value: f64,
    out: *mut f64,
) -> f64 {
    unsafe {
        *out = value + object_id as f64;
    }
    0.0
}

extern "C" fn scalar_mixed_i64_storeback2_string_head_probe(
    string_handle: i64,
    value: f64,
    out: *mut f64,
) -> f64 {
    unsafe {
        *out = value + string_handle as f64;
    }
    0.0
}

extern "C" fn scalar_mixed_i64_storeback3_string_head_probe(
    string_handle: i64,
    hash: f64,
    index: f64,
    out: *mut f64,
) -> f64 {
    unsafe {
        *out = hash + string_handle as f64;
        *out.add(1) = index + 1.0;
    }
    0.0
}

extern "C" fn scalar_mixed_i64_storeback3_string_object_head_probe(
    string_handle: i64,
    object_id: i64,
    checksum: f64,
    out: *mut f64,
) -> f64 {
    unsafe {
        *out = string_handle as f64 + object_id as f64 + checksum;
    }
    0.0
}

extern "C" fn scalar_mixed_i64_storeback3_object_middle_probe(
    prefix: f64,
    object_id: i64,
    induction: f64,
    out: *mut f64,
) -> f64 {
    unsafe {
        *out = prefix + object_id as f64;
        *out.add(1) = induction + 1.0;
    }
    0.0
}

extern "C" fn scalar_mixed_i64_storeback4_object_second_probe(
    seed: f64,
    object_id: i64,
    hash: f64,
    induction: f64,
    out: *mut f64,
) -> f64 {
    unsafe {
        *out = seed + object_id as f64 + hash;
        *out.add(1) = induction + 1.0;
    }
    0.0
}

extern "C" fn scalar_mixed_i64_storeback4_object_second_deopt_probe(
    _seed: f64,
    object_id: i64,
    _hash: f64,
    _induction: f64,
    _out: *mut f64,
) -> f64 {
    crate::deopt::jit_getprop_object_on_object_with_deopt_site(object_id, 69, 0, 0) as f64
}

extern "C" fn getprop_object_zero_for_object_second_wrapper_test(_: i64, _: i64) -> i64 {
    0
}

extern "C" fn scalar_mixed_i64_storeback4_object_pair_head_probe(
    lhs_object_id: i64,
    rhs_object_id: i64,
    sum: f64,
    index: f64,
    out: *mut f64,
) -> f64 {
    unsafe {
        *out = sum + lhs_object_id as f64 + rhs_object_id as f64;
        *out.add(1) = index + 1.0;
    }
    0.0
}

#[test]
fn r58_scalar_return_arity3_wrapper_invokes_three_payload_slots() {
    let func = JitFn::ArityOsrScalarReturn3(scalar_return3_probe);

    assert_eq!(func.osr_scalar_arity(), Some(3));
    assert_eq!(func.osr_scalar_single_return_arity(), Some(3));
    assert_eq!(func.call_osr_scalar_return(&[1.0, 2.0, 3.0]), Some(6.0));
    assert_eq!(func.call_osr_scalar_return(&[1.0, 2.0]), None);
}

#[test]
fn scalar_storeback_arity3_wrapper_invokes_three_payload_slots() {
    let func = JitFn::ArityOsrScalar3(scalar_storeback3_probe);
    let mut out = [0.0];

    assert_eq!(func.osr_scalar_arity(), Some(3));
    assert_eq!(
        func.call_osr_scalar(&[1.0, 2.0, 3.0], out.as_mut_ptr()),
        Some(0.0)
    );
    assert_eq!(out[0], 6.0);
    assert_eq!(func.call_osr_scalar(&[1.0, 2.0], out.as_mut_ptr()), None);
}

#[test]
fn scalar_storeback_arity9_wrapper_invokes_nine_payload_slots() {
    let func = JitFn::ArityOsrScalar9(scalar_storeback9_probe);
    let mut out = [0.0];

    assert_eq!(func.osr_scalar_arity(), Some(9));
    assert_eq!(
        func.call_osr_scalar(
            &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0],
            out.as_mut_ptr()
        ),
        Some(0.0)
    );
    assert_eq!(out[0], 45.0);
    assert_eq!(
        func.call_osr_scalar(&[1.0, 2.0, 3.0, 4.0], out.as_mut_ptr()),
        None
    );
}

#[test]
fn scalar_mixed_i64_storeback_arity2_object_head_wrapper_invokes_head_object_slot() {
    let func = JitFn::ArityOsrScalarMixedI64Storeback2ObjectHead(
        scalar_mixed_i64_storeback2_object_head_probe,
    );
    let mut out = [0.0];

    assert_eq!(func.osr_scalar_arity(), Some(2));
    assert_eq!(func.osr_scalar_mixed_i64_arity(), Some(2));
    assert_eq!(
        func.call_osr_scalar_mixed_i64_storeback(&[f64::NAN, 5.0], &[7, 0], out.as_mut_ptr()),
        Some(0.0)
    );
    assert_eq!(out[0], 12.0);
    assert_eq!(
        func.call_osr_scalar_mixed_i64_storeback(&[f64::NAN], &[7], out.as_mut_ptr()),
        None
    );
}

#[test]
fn scalar_mixed_i64_storeback_arity2_string_head_wrapper_invokes_head_string_slot() {
    let func = JitFn::ArityOsrScalarMixedI64Storeback2StringHead(
        scalar_mixed_i64_storeback2_string_head_probe,
    );
    let mut out = [0.0];

    assert_eq!(func.osr_scalar_arity(), Some(2));
    assert_eq!(func.osr_scalar_mixed_i64_arity(), Some(2));
    assert_eq!(
        func.call_osr_scalar_mixed_i64_storeback(&[f64::NAN, 5.0], &[7, 0], out.as_mut_ptr()),
        Some(0.0)
    );
    assert_eq!(out[0], 12.0);
    assert_eq!(
        func.call_osr_scalar_mixed_i64_storeback(&[f64::NAN], &[7], out.as_mut_ptr()),
        None
    );
}

#[test]
fn scalar_mixed_i64_storeback_arity3_string_head_wrapper_invokes_head_string_slot() {
    let func = JitFn::ArityOsrScalarMixedI64Storeback3StringHead(
        scalar_mixed_i64_storeback3_string_head_probe,
    );
    let mut out = [0.0, 0.0];

    assert_eq!(func.osr_scalar_arity(), Some(3));
    assert_eq!(func.osr_scalar_mixed_i64_arity(), Some(3));
    assert_eq!(
        func.call_osr_scalar_mixed_i64_storeback(
            &[f64::NAN, 31.0, 4.0],
            &[7, 0, 0],
            out.as_mut_ptr()
        ),
        Some(0.0)
    );
    assert_eq!(out, [38.0, 5.0]);
    assert_eq!(
        func.call_osr_scalar_mixed_i64_storeback(&[f64::NAN, 31.0], &[7, 0], out.as_mut_ptr()),
        None
    );
}

#[test]
fn scalar_mixed_i64_storeback_arity3_string_object_head_wrapper_invokes_exact_pointer_lanes() {
    let func = JitFn::ArityOsrScalarMixedI64Storeback3StringObjectHead(
        scalar_mixed_i64_storeback3_string_object_head_probe,
    );
    let mut out = [0.0];

    assert_eq!(func.osr_scalar_arity(), Some(3));
    assert_eq!(func.osr_scalar_mixed_i64_arity(), Some(3));
    assert_eq!(
        func.call_osr_scalar_mixed_i64_storeback(
            &[f64::NAN, f64::NAN, 4.0],
            &[7, 11, 0],
            out.as_mut_ptr()
        ),
        Some(0.0)
    );
    assert_eq!(out, [22.0]);
    assert_eq!(
        func.call_osr_scalar_mixed_i64_storeback(&[f64::NAN, f64::NAN], &[7, 11], out.as_mut_ptr()),
        None
    );
}

#[test]
fn scalar_mixed_i64_storeback_arity3_object_middle_wrapper_invokes_middle_object_slot() {
    let func = JitFn::ArityOsrScalarMixedI64Storeback3ObjectMiddle(
        scalar_mixed_i64_storeback3_object_middle_probe,
    );
    let mut out = [0.0, 0.0];

    assert_eq!(func.osr_scalar_arity(), Some(3));
    assert_eq!(func.osr_scalar_mixed_i64_arity(), Some(3));
    assert_eq!(
        func.call_osr_scalar_mixed_i64_storeback(
            &[31.0, f64::NAN, 4.0],
            &[0, 7, 0],
            out.as_mut_ptr()
        ),
        Some(0.0)
    );
    assert_eq!(out, [38.0, 5.0]);
    assert_eq!(
        func.call_osr_scalar_mixed_i64_storeback(&[31.0, f64::NAN], &[0, 7], out.as_mut_ptr()),
        None
    );
}

#[test]
fn scalar_mixed_i64_storeback_arity4_object_pair_head_wrapper_invokes_head_object_slots() {
    let func = JitFn::ArityOsrScalarMixedI64Storeback4ObjectPairHead(
        scalar_mixed_i64_storeback4_object_pair_head_probe,
    );
    let mut out = [0.0, 0.0];

    assert_eq!(func.osr_scalar_arity(), Some(4));
    assert_eq!(func.osr_scalar_mixed_i64_arity(), Some(4));
    assert_eq!(
        func.call_osr_scalar_mixed_i64_storeback(
            &[f64::NAN, f64::NAN, 31.0, 4.0],
            &[7, 11, 0, 0],
            out.as_mut_ptr()
        ),
        Some(0.0)
    );
    assert_eq!(out, [49.0, 5.0]);
    assert_eq!(
        func.call_osr_scalar_mixed_i64_storeback(
            &[f64::NAN, f64::NAN, 31.0],
            &[7, 11, 0],
            out.as_mut_ptr()
        ),
        None
    );
}

#[test]
fn scalar_mixed_i64_storeback_arity4_object_second_wrapper_invokes_second_object_slot() {
    let func = JitFn::ArityOsrScalarMixedI64Storeback4ObjectSecond(
        scalar_mixed_i64_storeback4_object_second_probe,
    );
    let mut out = [0.0, 0.0];

    assert_eq!(func.osr_scalar_arity(), Some(4));
    assert_eq!(func.osr_scalar_mixed_i64_arity(), Some(4));
    assert_eq!(
        func.call_osr_scalar_mixed_i64_storeback(
            &[3.0, f64::NAN, 31.0, 4.0],
            &[0, 7, 0, 0],
            out.as_mut_ptr(),
        ),
        Some(0.0)
    );
    assert_eq!(out, [41.0, 5.0]);
    assert_eq!(
        func.call_osr_scalar_mixed_i64_storeback(
            &[3.0, f64::NAN, 31.0],
            &[0, 7, 0],
            out.as_mut_ptr(),
        ),
        None
    );
}

#[test]
fn scalar_mixed_i64_storeback_arity4_object_second_wrapper_preserves_site_aware_deopt() {
    use crate::deopt::{
        clear_active_getprop_object_fn, clear_current_deopt_sites, set_active_getprop_object_fn,
        set_current_deopt_sites, take_last_deopt, DeoptReason, DeoptSite,
    };

    let sites = vec![DeoptSite {
        reason: DeoptReason::RuntimeHelperBailout { helper_id: 69 },
        resume_pc: 153,
        live_locals: Vec::new(),
        stack_depth: 0,
        stack_slots: Vec::new(),
    }];
    set_current_deopt_sites(&sites);
    set_active_getprop_object_fn(getprop_object_zero_for_object_second_wrapper_test);
    take_last_deopt();

    let func = JitFn::ArityOsrScalarMixedI64Storeback4ObjectSecond(
        scalar_mixed_i64_storeback4_object_second_deopt_probe,
    );
    let mut out = [0.0];
    assert_eq!(
        func.call_osr_scalar_mixed_i64_storeback(
            &[3.0, f64::NAN, 31.0, 4.0],
            &[0, 0x2001_000, 0, 0],
            out.as_mut_ptr(),
        ),
        Some(0.0)
    );
    let recovered = take_last_deopt().expect("object-second call must record the helper exit");
    assert!(matches!(
        recovered.reason,
        DeoptReason::RuntimeHelperBailout { helper_id: 69 }
    ));
    assert_eq!(recovered.resume_pc, 153);
    assert!(recovered.local_values.is_empty());
    assert!(recovered.stack_values.is_empty());

    clear_active_getprop_object_fn();
    clear_current_deopt_sites();
}

extern "C" fn scalar_mixed_i64_storeback12_probe(
    a0: f64,
    a1: i64,
    a2: f64,
    a3: f64,
    a4: f64,
    a5: f64,
    a6: f64,
    a7: f64,
    a8: f64,
    a9: f64,
    a10: f64,
    a11: f64,
    out: *mut f64,
) -> f64 {
    unsafe {
        *out = a0 + a1 as f64 + a2 + a3 + a4 + a5 + a6 + a7 + a8 + a9 + a10 + a11;
    }
    0.0
}

extern "C" fn scalar_mixed_i64_storeback13_probe(
    a0: f64,
    a1: i64,
    a2: f64,
    a3: f64,
    a4: i64,
    a5: i64,
    a6: i64,
    a7: f64,
    a8: f64,
    a9: f64,
    a10: f64,
    a11: f64,
    a12: i64,
    out: *mut f64,
) -> f64 {
    unsafe {
        *out = a0
            + a1 as f64
            + a2
            + a3
            + a4 as f64
            + a5 as f64
            + a6 as f64
            + a7
            + a8
            + a9
            + a10
            + a11
            + a12 as f64;
    }
    0.0
}

extern "C" fn scalar_mixed_i64_storeback18_probe(
    a0: f64,
    a1: f64,
    a2: f64,
    a3: f64,
    a4: f64,
    a5: f64,
    a6: f64,
    a7: f64,
    a8: i64,
    a9: f64,
    a10: f64,
    a11: f64,
    a12: f64,
    a13: f64,
    a14: f64,
    a15: f64,
    a16: f64,
    a17: f64,
    out: *mut f64,
) -> f64 {
    unsafe {
        *out = a0
            + a1
            + a2
            + a3
            + a4
            + a5
            + a6
            + a7
            + a8 as f64
            + a9
            + a10
            + a11
            + a12
            + a13
            + a14
            + a15
            + a16
            + a17;
    }
    0.0
}

extern "C" fn scalar_storeback6_probe(
    a0: f64,
    a1: f64,
    a2: f64,
    a3: f64,
    a4: f64,
    a5: f64,
    out: *mut f64,
) -> f64 {
    unsafe {
        *out = a0 + a1 + a2 + a3 + a4 + a5;
    }
    0.0
}

extern "C" fn scalar_storeback7_probe(
    a0: f64,
    a1: f64,
    a2: f64,
    a3: f64,
    a4: f64,
    a5: f64,
    a6: f64,
    out: *mut f64,
) -> f64 {
    unsafe {
        *out = a0 + a1 + a2 + a3 + a4 + a5 + a6;
    }
    0.0
}

extern "C" fn scalar_storeback8_probe(
    a0: f64,
    a1: f64,
    a2: f64,
    a3: f64,
    a4: f64,
    a5: f64,
    a6: f64,
    a7: f64,
    out: *mut f64,
) -> f64 {
    unsafe {
        *out = a0 + a1 + a2 + a3 + a4 + a5 + a6 + a7;
    }
    0.0
}

extern "C" fn scalar_storeback5_probe(
    a0: f64,
    a1: f64,
    a2: f64,
    a3: f64,
    a4: f64,
    out: *mut f64,
) -> f64 {
    unsafe {
        *out = a0 + a1 + a2 + a3 + a4;
    }
    0.0
}

extern "C" fn scalar_mixed_i64_storeback5_string_head_probe(
    a0: i64,
    a1: f64,
    a2: f64,
    a3: f64,
    a4: f64,
    out: *mut f64,
) -> f64 {
    unsafe {
        *out = a0 as f64 + a1 + a2 + a3 + a4;
    }
    0.0
}

extern "C" fn scalar_mixed_i64_storeback5_object_second_no_storeback_probe(
    a0: f64,
    a1: i64,
    a2: f64,
    a3: f64,
    a4: f64,
    out: *mut f64,
) -> f64 {
    unsafe {
        *out = a0 + a1 as f64 + a2 + a3 + a4;
    }
    0.0
}

extern "C" fn scalar_mixed_i64_storeback5_object_head_string_second_probe(
    a0: i64,
    a1: i64,
    a2: f64,
    a3: f64,
    a4: f64,
    out: *mut f64,
) -> f64 {
    unsafe {
        *out = a0 as f64 + a1 as f64 + a2 + a3 + a4;
    }
    0.0
}

extern "C" fn scalar_mixed_i64_storeback5_map_string_key_probe(
    a0: f64,
    a1: i64,
    a2: f64,
    a3: f64,
    a4: i64,
    out: *mut f64,
) -> f64 {
    unsafe {
        *out = a0 + a1 as f64 + a2 + a3 + a4 as f64;
    }
    0.0
}

extern "C" fn scalar_storeback11_probe(
    a0: f64,
    a1: f64,
    a2: f64,
    a3: f64,
    a4: f64,
    a5: f64,
    a6: f64,
    a7: f64,
    a8: f64,
    a9: f64,
    a10: f64,
    out: *mut f64,
) -> f64 {
    unsafe {
        *out = a0 + a1 + a2 + a3 + a4 + a5 + a6 + a7 + a8 + a9 + a10;
    }
    0.0
}

extern "C" fn scalar_storeback12_probe(
    a0: f64,
    a1: f64,
    a2: f64,
    a3: f64,
    a4: f64,
    a5: f64,
    a6: f64,
    a7: f64,
    a8: f64,
    a9: f64,
    a10: f64,
    a11: f64,
    out: *mut f64,
) -> f64 {
    unsafe {
        *out = a0 + a1 + a2 + a3 + a4 + a5 + a6 + a7 + a8 + a9 + a10 + a11;
    }
    0.0
}

extern "C" fn scalar_mixed_i64_storeback12_string_object_head_probe(
    a0: i64,
    a1: i64,
    a2: i64,
    a3: i64,
    a4: i64,
    a5: f64,
    a6: f64,
    a7: f64,
    a8: f64,
    a9: f64,
    a10: f64,
    a11: f64,
    out: *mut f64,
) -> f64 {
    unsafe {
        *out = a0 as f64
            + a1 as f64
            + a2 as f64
            + a3 as f64
            + a4 as f64
            + a5
            + a6
            + a7
            + a8
            + a9
            + a10
            + a11;
    }
    0.0
}

extern "C" fn scalar_storeback13_probe(
    a0: f64,
    a1: f64,
    a2: f64,
    a3: f64,
    a4: f64,
    a5: f64,
    a6: f64,
    a7: f64,
    a8: f64,
    a9: f64,
    a10: f64,
    a11: f64,
    a12: f64,
    out: *mut f64,
) -> f64 {
    unsafe {
        *out = a0 + a1 + a2 + a3 + a4 + a5 + a6 + a7 + a8 + a9 + a10 + a11 + a12;
    }
    0.0
}

extern "C" fn scalar_storeback15_probe(
    a0: f64,
    a1: f64,
    a2: f64,
    a3: f64,
    a4: f64,
    a5: f64,
    a6: f64,
    a7: f64,
    a8: f64,
    a9: f64,
    a10: f64,
    a11: f64,
    a12: f64,
    a13: f64,
    a14: f64,
    out: *mut f64,
) -> f64 {
    unsafe {
        *out = a0 + a1 + a2 + a3 + a4 + a5 + a6 + a7 + a8 + a9 + a10 + a11 + a12 + a13 + a14;
    }
    0.0
}

extern "C" fn scalar_storeback16_probe(
    a0: f64,
    a1: f64,
    a2: f64,
    a3: f64,
    a4: f64,
    a5: f64,
    a6: f64,
    a7: f64,
    a8: f64,
    a9: f64,
    a10: f64,
    a11: f64,
    a12: f64,
    a13: f64,
    a14: f64,
    a15: f64,
    out: *mut f64,
) -> f64 {
    unsafe {
        *out = a0 + a1 + a2 + a3 + a4 + a5 + a6 + a7 + a8 + a9 + a10 + a11 + a12 + a13 + a14 + a15;
    }
    0.0
}

extern "C" fn scalar_storeback17_probe(
    a0: f64,
    a1: f64,
    a2: f64,
    a3: f64,
    a4: f64,
    a5: f64,
    a6: f64,
    a7: f64,
    a8: f64,
    a9: f64,
    a10: f64,
    a11: f64,
    a12: f64,
    a13: f64,
    a14: f64,
    a15: f64,
    a16: f64,
    out: *mut f64,
) -> f64 {
    unsafe {
        *out = a0
            + a1
            + a2
            + a3
            + a4
            + a5
            + a6
            + a7
            + a8
            + a9
            + a10
            + a11
            + a12
            + a13
            + a14
            + a15
            + a16;
    }
    0.0
}

#[test]
fn scalar_storeback_arity17_wrapper_invokes_seventeen_payload_slots() {
    let func = JitFn::ArityOsrScalar17(scalar_storeback17_probe);
    let mut out = [0.0];

    assert_eq!(func.osr_scalar_arity(), Some(17));
    assert_eq!(
        func.call_osr_scalar(
            &[
                1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0, 13.0, 14.0, 15.0,
                16.0, 17.0,
            ],
            out.as_mut_ptr()
        ),
        Some(0.0)
    );
    assert_eq!(out[0], 153.0);
    assert_eq!(
        func.call_osr_scalar(&[1.0, 2.0, 3.0, 4.0], out.as_mut_ptr()),
        None
    );
}

#[test]
fn scalar_mixed_i64_storeback_arity5_string_head_wrapper_invokes_head_i64_slot() {
    let func = JitFn::ArityOsrScalarMixedI64Storeback5StringHead(
        scalar_mixed_i64_storeback5_string_head_probe,
    );
    let mut out = [0.0];

    assert_eq!(func.osr_scalar_arity(), Some(5));
    assert_eq!(func.osr_scalar_mixed_i64_arity(), Some(5));
    assert_eq!(
        func.call_osr_scalar_mixed_i64_storeback(
            &[999.0, 2.0, 3.0, 4.0, 5.0],
            &[7, 0, 0, 0, 0],
            out.as_mut_ptr(),
        ),
        Some(0.0)
    );
    assert_eq!(out[0], 21.0);
    assert_eq!(
        func.call_osr_scalar_mixed_i64_storeback(
            &[999.0, 2.0, 3.0, 4.0],
            &[7, 0, 0, 0],
            out.as_mut_ptr(),
        ),
        None
    );
}

#[test]
fn scalar_mixed_i64_storeback_arity5_object_second_wrapper_invokes_second_i64_slot() {
    let func = JitFn::ArityOsrScalarMixedI64Storeback5ObjectSecondNoStoreback(
        scalar_mixed_i64_storeback5_object_second_no_storeback_probe,
    );
    let mut out = [0.0];

    assert_eq!(func.osr_scalar_arity(), Some(5));
    assert_eq!(func.osr_scalar_mixed_i64_arity(), Some(5));
    assert_eq!(
        func.call_osr_scalar_mixed_i64_storeback(
            &[1.0, f64::NAN, 3.0, 4.0, 5.0],
            &[0, 7, 0, 0, 0],
            out.as_mut_ptr(),
        ),
        Some(0.0)
    );
    assert_eq!(out[0], 20.0);
    assert_eq!(
        func.call_osr_scalar_mixed_i64_storeback(
            &[1.0, f64::NAN, 3.0, 4.0],
            &[0, 7, 0, 0],
            out.as_mut_ptr(),
        ),
        None
    );
}

#[test]
fn scalar_mixed_i64_storeback_arity5_object_head_string_second_wrapper_preserves_both_handles() {
    let func = JitFn::ArityOsrScalarMixedI64Storeback5ObjectHeadStringSecond(
        scalar_mixed_i64_storeback5_object_head_string_second_probe,
    );
    let mut out = [0.0];

    assert_eq!(func.osr_scalar_arity(), Some(5));
    assert_eq!(func.osr_scalar_mixed_i64_arity(), Some(5));
    assert_eq!(
        func.call_osr_scalar_mixed_i64_storeback(
            &[f64::NAN, f64::NAN, 3.0, 4.0, 5.0],
            &[7, 11, 0, 0, 0],
            out.as_mut_ptr(),
        ),
        Some(0.0)
    );
    assert_eq!(out[0], 30.0);
}

#[test]
fn scalar_mixed_i64_storeback_arity5_map_string_key_wrapper_invokes_middle_object_and_tail_string_slots(
) {
    let func = JitFn::ArityOsrScalarMixedI64Storeback5MapStringKey(
        scalar_mixed_i64_storeback5_map_string_key_probe,
    );
    let mut out = [0.0];

    assert_eq!(func.osr_scalar_arity(), Some(5));
    assert_eq!(func.osr_scalar_mixed_i64_arity(), Some(5));
    assert!(func.is_osr_scalar_mixed_i64_storeback5_map_string_key());
    assert_eq!(
        func.call_osr_scalar_mixed_i64_storeback(
            &[1.0, f64::NAN, 3.0, 4.0, f64::NAN],
            &[0, 2, 0, 0, 5],
            out.as_mut_ptr(),
        ),
        Some(0.0)
    );
    assert_eq!(out[0], 15.0);
    assert_eq!(
        func.call_osr_scalar_mixed_i64_storeback(
            &[1.0, f64::NAN, 3.0, 4.0],
            &[0, 2, 0, 0],
            out.as_mut_ptr(),
        ),
        None
    );
}

#[test]
fn scalar_mixed_i64_storeback_arity12_string_object_head_wrapper_invokes_head_i64_slots() {
    let func = JitFn::ArityOsrScalarMixedI64Storeback12StringObjectHead(
        scalar_mixed_i64_storeback12_string_object_head_probe,
    );
    let mut out = [0.0];

    assert_eq!(func.osr_scalar_arity(), Some(12));
    assert_eq!(func.osr_scalar_mixed_i64_arity(), Some(12));
    assert_eq!(
        func.call_osr_scalar_mixed_i64_storeback(
            &[
                f64::NAN,
                f64::NAN,
                f64::NAN,
                f64::NAN,
                f64::NAN,
                6.0,
                7.0,
                8.0,
                9.0,
                10.0,
                11.0,
                12.0,
            ],
            &[1, 2, 3, 4, 5, 0, 0, 0, 0, 0, 0, 0],
            out.as_mut_ptr(),
        ),
        Some(0.0)
    );
    assert_eq!(out[0], 78.0);
    assert_eq!(
        func.call_osr_scalar_mixed_i64_storeback(
            &[f64::NAN, f64::NAN, f64::NAN, f64::NAN],
            &[1, 2, 3, 4],
            out.as_mut_ptr(),
        ),
        None
    );
}

#[test]
fn scalar_storeback_arity11_wrapper_invokes_eleven_payload_slots() {
    let func = JitFn::ArityOsrScalar11(scalar_storeback11_probe);
    let mut out = [0.0];

    assert_eq!(func.osr_scalar_arity(), Some(11));
    assert_eq!(
        func.call_osr_scalar(
            &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0],
            out.as_mut_ptr()
        ),
        Some(0.0)
    );
    assert_eq!(out[0], 66.0);
    assert_eq!(
        func.call_osr_scalar(&[1.0, 2.0, 3.0, 4.0], out.as_mut_ptr()),
        None
    );
}

#[test]
fn scalar_storeback_arity12_wrapper_invokes_twelve_payload_slots() {
    let func = JitFn::ArityOsrScalar12(scalar_storeback12_probe);
    let mut out = [0.0];

    assert_eq!(func.osr_scalar_arity(), Some(12));
    assert_eq!(
        func.call_osr_scalar(
            &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0],
            out.as_mut_ptr()
        ),
        Some(0.0)
    );
    assert_eq!(out[0], 78.0);
    assert_eq!(
        func.call_osr_scalar(&[1.0, 2.0, 3.0, 4.0], out.as_mut_ptr()),
        None
    );
}

#[test]
fn scalar_storeback_arity13_wrapper_invokes_thirteen_payload_slots() {
    let func = JitFn::ArityOsrScalar13(scalar_storeback13_probe);
    let mut out = [0.0];

    assert_eq!(func.osr_scalar_arity(), Some(13));
    assert_eq!(
        func.call_osr_scalar(
            &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0, 13.0,],
            out.as_mut_ptr()
        ),
        Some(0.0)
    );
    assert_eq!(out[0], 91.0);
    assert_eq!(
        func.call_osr_scalar(&[1.0, 2.0, 3.0, 4.0], out.as_mut_ptr()),
        None
    );
}

#[test]
fn scalar_storeback_arity15_wrapper_invokes_fifteen_payload_slots() {
    let func = JitFn::ArityOsrScalar15(scalar_storeback15_probe);
    let mut out = [0.0];

    assert_eq!(func.osr_scalar_arity(), Some(15));
    assert_eq!(
        func.call_osr_scalar(
            &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0, 13.0, 14.0, 15.0,],
            out.as_mut_ptr()
        ),
        Some(0.0)
    );
    assert_eq!(out[0], 120.0);
    assert_eq!(
        func.call_osr_scalar(&[1.0, 2.0, 3.0, 4.0], out.as_mut_ptr()),
        None
    );
}

#[test]
fn scalar_storeback_arity16_wrapper_invokes_sixteen_payload_slots() {
    let func = JitFn::ArityOsrScalar16(scalar_storeback16_probe);
    let mut out = [0.0];

    assert_eq!(func.osr_scalar_arity(), Some(16));
    assert_eq!(
        func.call_osr_scalar(
            &[
                1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0, 13.0, 14.0, 15.0,
                16.0
            ],
            out.as_mut_ptr()
        ),
        Some(0.0)
    );
    assert_eq!(out[0], 136.0);
    assert_eq!(
        func.call_osr_scalar(&[1.0, 2.0, 3.0, 4.0], out.as_mut_ptr()),
        None
    );
}

#[test]
fn scalar_mixed_i64_storeback_arity12_wrapper_invokes_boolean_payload_slot() {
    let func = JitFn::ArityOsrScalarMixedI64Storeback12(scalar_mixed_i64_storeback12_probe);
    let mut out = [0.0];

    assert_eq!(func.osr_scalar_arity(), Some(12));
    assert_eq!(func.osr_scalar_mixed_i64_arity(), Some(12));
    assert_eq!(
        func.call_osr_scalar_mixed_i64_storeback(
            &[1.0, 999.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0,],
            &[0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            out.as_mut_ptr(),
        ),
        Some(0.0)
    );
    assert_eq!(out[0], 78.0);
    assert_eq!(
        func.call_osr_scalar_mixed_i64_storeback(
            &[1.0, 2.0, 3.0, 4.0],
            &[0, 1, 0, 0],
            out.as_mut_ptr(),
        ),
        None
    );
}

#[test]
fn scalar_mixed_i64_storeback_arity13_wrapper_invokes_mandelbrot_payload_slots() {
    let func = JitFn::ArityOsrScalarMixedI64Storeback13(scalar_mixed_i64_storeback13_probe);
    let mut out = [0.0];

    assert_eq!(func.osr_scalar_arity(), Some(13));
    assert_eq!(func.osr_scalar_mixed_i64_arity(), Some(13));
    assert_eq!(
        func.call_osr_scalar_mixed_i64_storeback(
            &[1.0, 999.0, 3.0, 4.0, 999.0, 999.0, 999.0, 8.0, 9.0, 10.0, 11.0, 12.0, 999.0,],
            &[0, 2, 0, 0, 5, 6, 7, 0, 0, 0, 0, 0, 13],
            out.as_mut_ptr(),
        ),
        Some(0.0)
    );
    assert_eq!(out[0], 91.0);
    assert_eq!(
        func.call_osr_scalar_mixed_i64_storeback(
            &[1.0, 2.0, 3.0, 4.0],
            &[0, 1, 0, 0],
            out.as_mut_ptr(),
        ),
        None
    );
}

#[test]
fn scalar_mixed_i64_storeback_arity18_wrapper_invokes_identifier_keyword_payload_slots() {
    let func = JitFn::ArityOsrScalarMixedI64Storeback18(scalar_mixed_i64_storeback18_probe);
    let mut out = [0.0];

    assert_eq!(func.osr_scalar_arity(), Some(18));
    assert_eq!(func.osr_scalar_mixed_i64_arity(), Some(18));
    assert_eq!(
        func.call_osr_scalar_mixed_i64_storeback(
            &[
                1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 999.0, 10.0, 11.0, 12.0, 13.0, 14.0, 15.0,
                16.0, 17.0, 18.0,
            ],
            &[0, 0, 0, 0, 0, 0, 0, 0, 9, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            out.as_mut_ptr(),
        ),
        Some(0.0)
    );
    assert_eq!(out[0], 171.0);
    assert_eq!(
        func.call_osr_scalar_mixed_i64_storeback(
            &[1.0, 2.0, 3.0, 4.0],
            &[0, 1, 0, 0],
            out.as_mut_ptr(),
        ),
        None
    );
}

#[test]
fn scalar_storeback_arity6_wrapper_invokes_six_payload_slots() {
    let func = JitFn::ArityOsrScalar6(scalar_storeback6_probe);
    let mut out = [0.0];

    assert_eq!(func.osr_scalar_arity(), Some(6));
    assert_eq!(
        func.call_osr_scalar(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0], out.as_mut_ptr()),
        Some(0.0)
    );
    assert_eq!(out[0], 21.0);
    assert_eq!(
        func.call_osr_scalar(&[1.0, 2.0, 3.0, 4.0], out.as_mut_ptr()),
        None
    );
}

#[test]
fn scalar_storeback_arity7_wrapper_invokes_seven_payload_slots() {
    let func = JitFn::ArityOsrScalar7(scalar_storeback7_probe);
    let mut out = [0.0];

    assert_eq!(func.osr_scalar_arity(), Some(7));
    assert_eq!(
        func.call_osr_scalar(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0], out.as_mut_ptr()),
        Some(0.0)
    );
    assert_eq!(out[0], 28.0);
    assert_eq!(
        func.call_osr_scalar(&[1.0, 2.0, 3.0, 4.0], out.as_mut_ptr()),
        None
    );
}

#[test]
fn scalar_storeback_arity8_wrapper_invokes_eight_payload_slots() {
    let func = JitFn::ArityOsrScalar8(scalar_storeback8_probe);
    let mut out = [0.0];

    assert_eq!(func.osr_scalar_arity(), Some(8));
    assert_eq!(
        func.call_osr_scalar(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0], out.as_mut_ptr()),
        Some(0.0)
    );
    assert_eq!(out[0], 36.0);
    assert_eq!(
        func.call_osr_scalar(&[1.0, 2.0, 3.0, 4.0], out.as_mut_ptr()),
        None
    );
}

#[test]
fn scalar_storeback_arity5_wrapper_invokes_five_payload_slots() {
    let func = JitFn::ArityOsrScalar5(scalar_storeback5_probe);
    let mut out = [0.0];

    assert_eq!(func.osr_scalar_arity(), Some(5));
    assert_eq!(
        func.call_osr_scalar(&[1.0, 2.0, 3.0, 4.0, 5.0], out.as_mut_ptr()),
        Some(0.0)
    );
    assert_eq!(out[0], 15.0);
    assert_eq!(
        func.call_osr_scalar(&[1.0, 2.0, 3.0, 4.0], out.as_mut_ptr()),
        None
    );
}
