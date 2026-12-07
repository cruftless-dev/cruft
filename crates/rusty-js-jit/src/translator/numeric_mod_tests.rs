use super::*;

#[test]
fn mod_ext1_lowers_number_remainder() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 17);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 5);
    encode_op(&mut bc, Op::Mod);
    encode_op(&mut bc, Op::Return);

    let proto = empty_proto(bc, 0);
    let jit = compile_function(&proto).expect("Mod should lower in f64 mode");
    assert_eq!(jit.func.call0(), 2.0);
}

#[test]
fn r167_fast_const_mod_falls_back_for_negative_lhs() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, -17);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 5);
    encode_op(&mut bc, Op::Mod);
    encode_op(&mut bc, Op::Return);

    let proto = empty_proto(bc, 0);
    let jit = compile_function(&proto).expect("negative lhs must preserve JS remainder");
    assert_eq!(jit.func.call0(), -2.0);
}

#[test]
fn r167_fast_const_mod_falls_back_for_fractional_lhs() {
    let mut constants = ConstantsPool::new();
    let lhs = constants.intern(Constant::Number(17.5));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::PushConst);
    encode_u16(&mut bc, lhs);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 5);
    encode_op(&mut bc, Op::Mod);
    encode_op(&mut bc, Op::Return);

    let mut proto = empty_proto(bc, 0);
    proto.constants = constants;
    proto.display_name = "r167_fractional_mod".to_string();
    let jit = compile_function(&proto).expect("fractional lhs must preserve JS remainder");
    assert_eq!(jit.func.call0(), 2.5);
}
