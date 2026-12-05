use super::*;
use rusty_js_bytecode::compile_module;

#[test]
fn jit_add_two_args() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadArg);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadArg);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::Return);
    let proto = empty_proto(bc, 2);
    let jit = compile_function(&proto).expect("compile failed");
    assert_eq!(jit.func.call2(2.0_f64, 3.0_f64), 5.0_f64);
    assert_eq!(jit.func.call2(-10.0_f64, 100.0_f64), 90.0_f64);
}

#[test]
fn jit_combined_arith() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadArg);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadArg);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::LoadArg);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadArg);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::Sub);
    encode_op(&mut bc, Op::Mul);
    encode_op(&mut bc, Op::Return);
    let proto = empty_proto(bc, 2);
    let jit = compile_function(&proto).expect("compile failed");
    assert_eq!(jit.func.call2(5.0_f64, 3.0_f64), 16.0_f64);
    assert_eq!(jit.func.call2(10.0_f64, 4.0_f64), 84.0_f64);
}

#[test]
fn jit_rejects_unsupported_op() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::PushNull);
    encode_op(&mut bc, Op::Return);
    let proto = empty_proto(bc, 2);
    assert!(compile_function(&proto).is_err());
}

#[test]
#[ignore = "Φ-EXT 3: i64-specific behavior; revisit at Move 2 typed-i64 fast path"]
fn jit_compile_sum_function() {

    let src = r#"function sum(n) { var s = 0; for (var i = 0; i < n; i++) s = s + i; return s; }"#;
    let m = compile_module(src).expect("compile module");
    let sum_proto = m
        .constants
        .entries()
        .iter()
        .find_map(|c| match c {
            Constant::Function(p) if p.display_name == "sum" => Some((**p).clone()),
            _ => None,
        })
        .expect("find sum proto");
    let jit = compile_function(&sum_proto).expect("JIT compile sum failed");

    assert_eq!(jit.func.call1(0.0_f64), 0.0_f64);
    assert_eq!(jit.func.call1(1.0_f64), 0.0_f64);
    assert_eq!(jit.func.call1(5.0_f64), 10.0_f64);
    assert_eq!(jit.func.call1(100.0_f64), 4950.0_f64);
    assert_eq!(jit.func.call1(1_000_000 as f64), 499999500000.0_f64);
}
