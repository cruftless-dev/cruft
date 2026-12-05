
use cranelift_codegen::ir::{
    condcodes::IntCC,
    types::{I32, I64},
    InstBuilder, MemFlags, Value,
};
use cranelift_frontend::FunctionBuilder;

pub(super) fn number_to_int32(builder: &mut FunctionBuilder, value: Value) -> Value {
    let bits = builder.ins().bitcast(I64, MemFlags::new(), value);
    let exponent_bits = builder.ins().ushr_imm(bits, 52);
    let exponent = builder.ins().band_imm(exponent_bits, 0x7ff);
    let fraction = builder.ins().band_imm(bits, 0x000f_ffff_ffff_ffff);
    let significand = builder.ins().bor_imm(fraction, 1_i64 << 52);

    let right_count = builder.ins().irsub_imm(exponent, 1075);
    let left_count = builder.ins().iadd_imm(exponent, -1075);
    let right = builder.ins().ushr(significand, right_count);
    let left = builder.ins().ishl(significand, left_count);
    let below_52 = builder
        .ins()
        .icmp_imm(IntCC::UnsignedLessThan, exponent, 1075);
    let magnitude = builder.ins().select(below_52, right, left);
    let nonfractional = builder
        .ins()
        .icmp_imm(IntCC::UnsignedGreaterThanOrEqual, exponent, 1023);
    let below_84 = builder
        .ins()
        .icmp_imm(IntCC::UnsignedLessThan, exponent, 1107);
    let contributes = builder.ins().band(nonfractional, below_84);
    let zero = builder.ins().iconst(I64, 0);
    let magnitude = builder.ins().select(contributes, magnitude, zero);
    let negative = builder.ins().icmp_imm(IntCC::SignedLessThan, bits, 0);
    let negated = builder.ins().ineg(magnitude);
    let signed = builder.ins().select(negative, negated, magnitude);
    let low = builder.ins().ireduce(I32, signed);
    builder.ins().sextend(I64, low)
}
