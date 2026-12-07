use super::admission_sim::simulate_expr_stack;
use super::admission_types::ParsedOp;
use super::compile_context::osr_livein_numeric_const_hint;
use super::deopt_lowering::{
    deopt_payload_i64, emit_cwc_suffix_frame_base_deopt_trip,
    emit_cwc_suffix_frame_base_expression_deopt_trip, emit_deopt_if,
    emit_deopt_if_with_reason_live_locals_and_stack_payload_and_resume_pc,
    emit_deopt_if_with_reason_stack_payload_and_resume_pc,
    emit_deopt_trip_with_reason_stack_payload_and_resume_pc, emit_indexed_post_write_deopt_trip,
};
use super::numeric_helpers::livein_const_safe_i64;
use super::object_rmw_contracts::{
    CwcSuffixFrameBaseDeoptPlan, IndexedPostWriteDeoptSiteCandidate,
};
use super::policy::indexed_post_write_force_edge_enabled;
use super::LocalDomain;
use crate::deopt::{DeoptLiveLocal, DeoptReason, DeoptSite, JitLocation};
use cranelift_codegen::ir::condcodes::{FloatCC, IntCC};
use cranelift_codegen::ir::types::{F64, I32, I64, I8};
use cranelift_codegen::ir::{Block, FuncRef, InstBuilder, MemFlags, Value as ClValue};
use cranelift_frontend::{FunctionBuilder, Variable};

pub(super) fn emit_ordinary_packed_read_from_meta_or_deopt(
    builder: &mut FunctionBuilder,
    receiver: ClValue,
    index_i64: ClValue,
    data: ClValue,
    len: ClValue,
    trip_ref: FuncRef,
    read_pc: usize,
    safe_i64_prefix: Option<ClValue>,
    deopt_sites: &mut crate::deopt::DeoptSiteTable,
) -> ClValue {
    let zero = builder.ins().iconst(I64, 0);
    let data_present = builder.ins().icmp(IntCC::NotEqual, data, zero);
    let in_bounds = builder.ins().icmp(IntCC::UnsignedLessThan, index_i64, len);
    let fast_ok = builder.ins().band(data_present, in_bounds);
    let fast_blk = builder.create_block();
    let miss_blk = builder.create_block();
    let cont_blk = builder.create_block();
    builder.append_block_param(cont_blk, F64);
    builder.ins().brif(fast_ok, fast_blk, &[], miss_blk, &[]);

    builder.switch_to_block(fast_blk);
    builder.seal_block(fast_blk);
    let read = crate::stub_aarch64::emit_packed_array_read_inbounds_from_meta(
        builder,
        index_i64,
        data,
        MemFlags::trusted(),
    );
    builder.ins().jump(cont_blk, &[read]);

    builder.switch_to_block(miss_blk);
    builder.seal_block(miss_blk);
    let stack_payload = if let Some(prefix) = safe_i64_prefix {
        vec![
            (0, prefix, LocalDomain::SafeI64),
            (1, receiver, LocalDomain::ObjectBits),
            (2, index_i64, LocalDomain::SafeI64),
        ]
    } else {
        vec![
            (0, receiver, LocalDomain::ObjectBits),
            (1, index_i64, LocalDomain::SafeI64),
        ]
    };
    emit_deopt_trip_with_reason_stack_payload_and_resume_pc(
        builder,
        trip_ref,
        read_pc,
        deopt_sites,
        DeoptReason::Site135HolePrototypeMiss {
            read_pc: read_pc as u32,
        },
        &stack_payload,
    );

    builder.switch_to_block(cont_blk);
    builder.seal_block(cont_blk);
    builder.block_params(cont_blk)[0]
}

#[allow(clippy::too_many_arguments)]
pub(super) fn emit_buffer_write_u32be_epoch_guarded_raw(
    builder: &mut FunctionBuilder,
    epoch_ref: Option<FuncRef>,
    fallback_ref: FuncRef,
    receiver_payload: i64,
    buffer_payload: i64,
    data_ptr: i64,
    byte_len: i64,
    epoch: i64,
    value_i64: ClValue,
    offset_i64: ClValue,
) -> ClValue {
    let fast_blk = builder.create_block();
    let slow_blk = builder.create_block();
    let cont_blk = builder.create_block();
    builder.append_block_param(cont_blk, F64);

    let zero = builder.ins().iconst(I64, 0);
    let offset_nonnegative = builder
        .ins()
        .icmp(IntCC::SignedGreaterThanOrEqual, offset_i64, zero);
    let four = builder.ins().iconst(I64, 4);
    let offset_end = builder.ins().iadd(offset_i64, four);
    let len = builder.ins().iconst(I64, byte_len);
    let offset_in_bounds = builder
        .ins()
        .icmp(IntCC::UnsignedLessThanOrEqual, offset_end, len);
    let offset_guard = builder.ins().band(offset_nonnegative, offset_in_bounds);
    let guard = if let Some(epoch_ref) = epoch_ref {
        let buffer = builder.ins().iconst(I64, buffer_payload);
        let epoch_call = builder.ins().call(epoch_ref, &[buffer]);
        let current_epoch = builder.inst_results(epoch_call)[0];
        let expected_epoch = builder.ins().iconst(I64, epoch);
        let epoch_ok = builder
            .ins()
            .icmp(IntCC::Equal, current_epoch, expected_epoch);
        builder.ins().band(epoch_ok, offset_guard)
    } else {
        let _ = (buffer_payload, epoch);
        offset_guard
    };
    builder.ins().brif(guard, fast_blk, &[], slow_blk, &[]);

    builder.switch_to_block(fast_blk);
    builder.seal_block(fast_blk);
    let m = MemFlags::trusted();
    let base = builder.ins().iconst(I64, data_ptr);
    let data_at_offset = builder.ins().iadd(base, offset_i64);
    let value_u32 = builder.ins().ireduce(I32, value_i64);
    let shift24 = builder.ins().ushr_imm(value_u32, 24);
    let shift16 = builder.ins().ushr_imm(value_u32, 16);
    let shift8 = builder.ins().ushr_imm(value_u32, 8);
    let b0 = builder.ins().ireduce(I8, shift24);
    let b1 = builder.ins().ireduce(I8, shift16);
    let b2 = builder.ins().ireduce(I8, shift8);
    let b3 = builder.ins().ireduce(I8, value_u32);
    builder.ins().store(m, b0, data_at_offset, 0);
    builder.ins().store(m, b1, data_at_offset, 1);
    builder.ins().store(m, b2, data_at_offset, 2);
    builder.ins().store(m, b3, data_at_offset, 3);
    let direct_result = builder.ins().fcvt_from_sint(F64, offset_end);
    builder.ins().jump(cont_blk, &[direct_result]);

    builder.switch_to_block(slow_blk);
    builder.seal_block(slow_blk);
    let receiver = builder.ins().iconst(I64, receiver_payload);
    let fallback = builder
        .ins()
        .call(fallback_ref, &[receiver, value_i64, offset_i64]);
    let fallback_result = builder.inst_results(fallback)[0];
    builder.ins().jump(cont_blk, &[fallback_result]);

    builder.switch_to_block(cont_blk);
    builder.seal_block(cont_blk);
    builder.block_params(cont_blk)[0]
}

pub(super) fn emit_scanner_linebreak_predicate_bool(
    builder: &mut FunctionBuilder,
    code: ClValue,
) -> ClValue {
    let c10 = builder.ins().f64const(10.0);
    let c13 = builder.ins().f64const(13.0);
    let c8232 = builder.ins().f64const(8232.0);
    let c8233 = builder.ins().f64const(8233.0);
    let is_lf = builder.ins().fcmp(FloatCC::Equal, code, c10);
    let is_cr = builder.ins().fcmp(FloatCC::Equal, code, c13);
    let is_ls = builder.ins().fcmp(FloatCC::Equal, code, c8232);
    let is_ps = builder.ins().fcmp(FloatCC::Equal, code, c8233);
    let is_ascii_break = builder.ins().bor(is_lf, is_cr);
    let is_unicode_break = builder.ins().bor(is_ls, is_ps);
    builder.ins().bor(is_ascii_break, is_unicode_break)
}

pub(super) fn emit_scanner_linebreak_predicate_f64(
    builder: &mut FunctionBuilder,
    code: ClValue,
) -> ClValue {
    let is_linebreak = emit_scanner_linebreak_predicate_bool(builder, code);
    let one = builder.ins().f64const(1.0);
    let zero = builder.ins().f64const(0.0);
    builder.ins().select(is_linebreak, one, zero)
}

pub(super) fn emit_scanner_ascii_word_predicate(
    builder: &mut FunctionBuilder,
    code: ClValue,
) -> ClValue {
    let code_ty = builder.func.dfg.value_type(code);
    if code_ty == I64 {
        let c95 = builder.ins().iconst(I64, 95);
        let c48 = builder.ins().iconst(I64, 48);
        let c57 = builder.ins().iconst(I64, 57);
        let c65 = builder.ins().iconst(I64, 65);
        let c90 = builder.ins().iconst(I64, 90);
        let c97 = builder.ins().iconst(I64, 97);
        let c122 = builder.ins().iconst(I64, 122);
        let is_underscore = builder.ins().icmp(IntCC::Equal, code, c95);
        let digit_ge = builder
            .ins()
            .icmp(IntCC::SignedGreaterThanOrEqual, code, c48);
        let digit_le = builder.ins().icmp(IntCC::SignedLessThanOrEqual, code, c57);
        let is_digit = builder.ins().band(digit_ge, digit_le);
        let upper_ge = builder
            .ins()
            .icmp(IntCC::SignedGreaterThanOrEqual, code, c65);
        let upper_le = builder.ins().icmp(IntCC::SignedLessThanOrEqual, code, c90);
        let is_upper = builder.ins().band(upper_ge, upper_le);
        let lower_ge = builder
            .ins()
            .icmp(IntCC::SignedGreaterThanOrEqual, code, c97);
        let lower_le = builder.ins().icmp(IntCC::SignedLessThanOrEqual, code, c122);
        let is_lower = builder.ins().band(lower_ge, lower_le);
        let is_underscore_or_digit = builder.ins().bor(is_underscore, is_digit);
        let is_upper_or_lower = builder.ins().bor(is_upper, is_lower);
        builder.ins().bor(is_underscore_or_digit, is_upper_or_lower)
    } else {
        let c95 = builder.ins().f64const(95.0);
        let c48 = builder.ins().f64const(48.0);
        let c57 = builder.ins().f64const(57.0);
        let c65 = builder.ins().f64const(65.0);
        let c90 = builder.ins().f64const(90.0);
        let c97 = builder.ins().f64const(97.0);
        let c122 = builder.ins().f64const(122.0);
        let is_underscore = builder.ins().fcmp(FloatCC::Equal, code, c95);
        let digit_ge = builder.ins().fcmp(FloatCC::GreaterThanOrEqual, code, c48);
        let digit_le = builder.ins().fcmp(FloatCC::LessThanOrEqual, code, c57);
        let is_digit = builder.ins().band(digit_ge, digit_le);
        let upper_ge = builder.ins().fcmp(FloatCC::GreaterThanOrEqual, code, c65);
        let upper_le = builder.ins().fcmp(FloatCC::LessThanOrEqual, code, c90);
        let is_upper = builder.ins().band(upper_ge, upper_le);
        let lower_ge = builder.ins().fcmp(FloatCC::GreaterThanOrEqual, code, c97);
        let lower_le = builder.ins().fcmp(FloatCC::LessThanOrEqual, code, c122);
        let is_lower = builder.ins().band(lower_ge, lower_le);
        let is_underscore_or_digit = builder.ins().bor(is_underscore, is_digit);
        let is_upper_or_lower = builder.ins().bor(is_upper, is_lower);
        builder.ins().bor(is_underscore_or_digit, is_upper_or_lower)
    }
}

pub(super) fn emit_scanner_ascii_ident_predicate_f64(
    builder: &mut FunctionBuilder,
    code: ClValue,
) -> ClValue {
    let c45 = builder.ins().f64const(45.0);
    let c95 = builder.ins().f64const(95.0);
    let c48 = builder.ins().f64const(48.0);
    let c57 = builder.ins().f64const(57.0);
    let c65 = builder.ins().f64const(65.0);
    let c90 = builder.ins().f64const(90.0);
    let c97 = builder.ins().f64const(97.0);
    let c122 = builder.ins().f64const(122.0);
    let is_hyphen = builder.ins().fcmp(FloatCC::Equal, code, c45);
    let is_underscore = builder.ins().fcmp(FloatCC::Equal, code, c95);
    let digit_ge = builder.ins().fcmp(FloatCC::GreaterThanOrEqual, code, c48);
    let digit_le = builder.ins().fcmp(FloatCC::LessThanOrEqual, code, c57);
    let is_digit = builder.ins().band(digit_ge, digit_le);
    let upper_ge = builder.ins().fcmp(FloatCC::GreaterThanOrEqual, code, c65);
    let upper_le = builder.ins().fcmp(FloatCC::LessThanOrEqual, code, c90);
    let is_upper = builder.ins().band(upper_ge, upper_le);
    let lower_ge = builder.ins().fcmp(FloatCC::GreaterThanOrEqual, code, c97);
    let lower_le = builder.ins().fcmp(FloatCC::LessThanOrEqual, code, c122);
    let is_lower = builder.ins().band(lower_ge, lower_le);
    let is_alpha = builder.ins().bor(is_upper, is_lower);
    let is_alnum = builder.ins().bor(is_digit, is_alpha);
    let is_punct = builder.ins().bor(is_hyphen, is_underscore);
    builder.ins().bor(is_alnum, is_punct)
}

pub(super) fn emit_scanner_ascii_identifier_start_predicate_f64(
    builder: &mut FunctionBuilder,
    code: ClValue,
) -> ClValue {
    let c36 = builder.ins().f64const(36.0);
    let c65 = builder.ins().f64const(65.0);
    let c90 = builder.ins().f64const(90.0);
    let c95 = builder.ins().f64const(95.0);
    let c97 = builder.ins().f64const(97.0);
    let c122 = builder.ins().f64const(122.0);
    let is_dollar = builder.ins().fcmp(FloatCC::Equal, code, c36);
    let is_underscore = builder.ins().fcmp(FloatCC::Equal, code, c95);
    let upper_ge = builder.ins().fcmp(FloatCC::GreaterThanOrEqual, code, c65);
    let upper_le = builder.ins().fcmp(FloatCC::LessThanOrEqual, code, c90);
    let is_upper = builder.ins().band(upper_ge, upper_le);
    let lower_ge = builder.ins().fcmp(FloatCC::GreaterThanOrEqual, code, c97);
    let lower_le = builder.ins().fcmp(FloatCC::LessThanOrEqual, code, c122);
    let is_lower = builder.ins().band(lower_ge, lower_le);
    let is_punct = builder.ins().bor(is_dollar, is_underscore);
    let is_alpha = builder.ins().bor(is_upper, is_lower);
    builder.ins().bor(is_punct, is_alpha)
}

pub(super) fn emit_scanner_ascii_identifier_char_predicate_i64(
    builder: &mut FunctionBuilder,
    code: ClValue,
    trip_ref: FuncRef,
    pc: usize,
    local_vars: &[Variable],
    deopt_sites: &mut crate::deopt::DeoptSiteTable,
) -> ClValue {
    let c0 = builder.ins().f64const(0.0);
    let c127 = builder.ins().f64const(127.0);

    let finite = builder.ins().fcmp(FloatCC::Equal, code, code);
    let nonfinite = builder.ins().icmp_imm(IntCC::Equal, finite, 0);
    let below_ascii = builder.ins().fcmp(FloatCC::LessThan, code, c0);
    let above_ascii = builder.ins().fcmp(FloatCC::GreaterThan, code, c127);
    let out_of_ascii = builder.ins().bor(below_ascii, above_ascii);
    let code_i64 = builder.ins().fcvt_to_sint_sat(I64, code);
    let code_roundtrip = builder.ins().fcvt_from_sint(F64, code_i64);
    let integral = builder.ins().fcmp(FloatCC::Equal, code, code_roundtrip);
    let nonintegral = builder.ins().icmp_imm(IntCC::Equal, integral, 0);
    let bad_ascii = builder.ins().bor(nonfinite, out_of_ascii);
    let bad = builder.ins().bor(bad_ascii, nonintegral);

    let is_dollar = builder.ins().icmp_imm(IntCC::Equal, code_i64, 36);
    let is_underscore = builder.ins().icmp_imm(IntCC::Equal, code_i64, 95);
    let digit_ge = builder
        .ins()
        .icmp_imm(IntCC::SignedGreaterThanOrEqual, code_i64, 48);
    let digit_le = builder
        .ins()
        .icmp_imm(IntCC::SignedLessThanOrEqual, code_i64, 57);
    let is_digit = builder.ins().band(digit_ge, digit_le);
    let case_bit = builder.ins().iconst(I64, 32);
    let folded = builder.ins().bor(code_i64, case_bit);
    let alpha_ge = builder
        .ins()
        .icmp_imm(IntCC::UnsignedGreaterThanOrEqual, folded, 97);
    let alpha_le = builder
        .ins()
        .icmp_imm(IntCC::UnsignedLessThanOrEqual, folded, 122);
    let is_alpha = builder.ins().band(alpha_ge, alpha_le);
    let is_punct = builder.ins().bor(is_dollar, is_underscore);
    let is_alnum = builder.ins().bor(is_digit, is_alpha);
    let is_ident = builder.ins().bor(is_punct, is_alnum);
    let one = builder.ins().iconst(I64, 1);
    let zero = builder.ins().iconst(I64, 0);
    let result = builder.ins().select(is_ident, one, zero);
    emit_deopt_if(builder, bad, result, trip_ref, pc, local_vars, deopt_sites)
}

pub(super) fn emit_scanner_ascii_identifier_start_predicate_i64(
    builder: &mut FunctionBuilder,
    code: ClValue,
    trip_ref: FuncRef,
    pc: usize,
    local_vars: &[Variable],
    deopt_sites: &mut crate::deopt::DeoptSiteTable,
) -> ClValue {
    let c0 = builder.ins().f64const(0.0);
    let c36 = builder.ins().f64const(36.0);
    let c65 = builder.ins().f64const(65.0);
    let c90 = builder.ins().f64const(90.0);
    let c95 = builder.ins().f64const(95.0);
    let c97 = builder.ins().f64const(97.0);
    let c122 = builder.ins().f64const(122.0);
    let c127 = builder.ins().f64const(127.0);

    let finite = builder.ins().fcmp(FloatCC::Equal, code, code);
    let nonfinite = builder.ins().icmp_imm(IntCC::Equal, finite, 0);
    let below_ascii = builder.ins().fcmp(FloatCC::LessThan, code, c0);
    let above_ascii = builder.ins().fcmp(FloatCC::GreaterThan, code, c127);
    let out_of_ascii = builder.ins().bor(below_ascii, above_ascii);
    let bad = builder.ins().bor(nonfinite, out_of_ascii);

    let is_dollar = builder.ins().fcmp(FloatCC::Equal, code, c36);
    let is_underscore = builder.ins().fcmp(FloatCC::Equal, code, c95);
    let upper_ge = builder.ins().fcmp(FloatCC::GreaterThanOrEqual, code, c65);
    let upper_le = builder.ins().fcmp(FloatCC::LessThanOrEqual, code, c90);
    let is_upper = builder.ins().band(upper_ge, upper_le);
    let lower_ge = builder.ins().fcmp(FloatCC::GreaterThanOrEqual, code, c97);
    let lower_le = builder.ins().fcmp(FloatCC::LessThanOrEqual, code, c122);
    let is_lower = builder.ins().band(lower_ge, lower_le);
    let is_punct = builder.ins().bor(is_dollar, is_underscore);
    let is_alpha = builder.ins().bor(is_upper, is_lower);
    let is_ident_start = builder.ins().bor(is_punct, is_alpha);
    let one = builder.ins().iconst(I64, 1);
    let zero = builder.ins().iconst(I64, 0);
    let result = builder.ins().select(is_ident_start, one, zero);
    emit_deopt_if(builder, bad, result, trip_ref, pc, local_vars, deopt_sites)
}

fn i64_number_value(builder: &mut FunctionBuilder, value: ClValue) -> ClValue {
    if builder.func.dfg.value_type(value) == I64 {
        value
    } else {
        builder.ins().fcvt_to_sint_sat(I64, value)
    }
}

pub(super) fn numeric_i64_to_local_domain_value(
    builder: &mut FunctionBuilder,
    value: ClValue,
    domain: LocalDomain,
) -> Result<ClValue, String> {
    match domain {
        LocalDomain::SafeI64 => Ok(value),
        LocalDomain::RawF64 | LocalDomain::NumberF64 => {
            Ok(builder.ins().fcvt_from_sint(F64, value))
        }
        other => Err(format!(
            "numeric slot update cannot publish into non-numeric domain {other:?}"
        )),
    }
}

pub(super) fn emit_numeric_delta_slot_update(
    builder: &mut FunctionBuilder,
    local_vars: &[Variable],
    local_domains: Option<&[LocalDomain]>,
    slot: u16,
    delta_i64: ClValue,
) -> Result<(), String> {
    let var = local_vars
        .get(usize::from(slot))
        .ok_or_else(|| format!("numeric delta slot {slot} out of range"))?;
    let domain = local_domains
        .and_then(|domains| domains.get(usize::from(slot)).copied())
        .unwrap_or(LocalDomain::RawF64);
    let current = builder.use_var(*var);
    let current_i64 = super::domain_value_to_i64(builder, current, domain);
    let next_i64 = builder.ins().iadd(current_i64, delta_i64);
    let next = numeric_i64_to_local_domain_value(builder, next_i64, domain)?;
    builder.def_var(*var, next);
    Ok(())
}

pub(super) fn emit_guarded_add(
    stack: &mut Vec<ClValue>,
    builder: &mut FunctionBuilder,
    trip_ref: FuncRef,
    pc: usize,
    local_vars: &[Variable],
    deopt_sites: &mut crate::deopt::DeoptSiteTable,
) -> Result<(), String> {
    let r = stack.pop().ok_or("guarded_add: stack underflow (rhs)")?;
    let l = stack.pop().ok_or("guarded_add: stack underflow (lhs)")?;

    let result = builder.ins().iadd(l, r);
    let xor_a = builder.ins().bxor(l, result);
    let xor_b = builder.ins().bxor(r, result);
    let combined = builder.ins().band(xor_a, xor_b);
    let zero = builder.ins().iconst(I64, 0);
    let overflowed = builder.ins().icmp(IntCC::SignedLessThan, combined, zero);

    let deopt_block = builder.create_block();
    let cont_block = builder.create_block();
    let cont_result = builder.append_block_param(cont_block, I64);

    builder
        .ins()
        .brif(overflowed, deopt_block, &[], cont_block, &[result]);

    builder.switch_to_block(deopt_block);
    builder.seal_block(deopt_block);
    let site_id = deopt_sites.len() as i64;
    let site_id_v = builder.ins().iconst(I64, site_id);
    let local0 = if !local_vars.is_empty() {
        let local = builder.use_var(local_vars[0]);
        deopt_payload_i64(builder, local)
    } else {
        builder.ins().iconst(I64, 0)
    };
    let local1 = if local_vars.len() > 1 {
        let local = builder.use_var(local_vars[1]);
        deopt_payload_i64(builder, local)
    } else {
        builder.ins().iconst(I64, 0)
    };
    let call_inst = builder
        .ins()
        .call(trip_ref, &[site_id_v, l, r, local0, local1]);
    let sentinel = builder.inst_results(call_inst)[0];
    let sentinel_f64 = builder.ins().fcvt_from_sint(F64, sentinel);
    builder.ins().return_(&[sentinel_f64]);

    push_guarded_arithmetic_deopt_site(deopt_sites, pc);

    builder.switch_to_block(cont_block);
    builder.seal_block(cont_block);
    stack.push(cont_result);
    Ok(())
}

pub(super) fn emit_guarded_sub(
    stack: &mut Vec<ClValue>,
    builder: &mut FunctionBuilder,
    trip_ref: FuncRef,
    pc: usize,
    local_vars: &[Variable],
    deopt_sites: &mut crate::deopt::DeoptSiteTable,
) -> Result<(), String> {
    let r = stack.pop().ok_or("guarded_sub: stack underflow (rhs)")?;
    let l = stack.pop().ok_or("guarded_sub: stack underflow (lhs)")?;

    let result = builder.ins().isub(l, r);
    let xor_lr = builder.ins().bxor(l, r);
    let xor_lres = builder.ins().bxor(l, result);
    let combined = builder.ins().band(xor_lr, xor_lres);
    let zero = builder.ins().iconst(I64, 0);
    let overflowed = builder.ins().icmp(IntCC::SignedLessThan, combined, zero);

    let deopt_block = builder.create_block();
    let cont_block = builder.create_block();
    let cont_result = builder.append_block_param(cont_block, I64);

    builder
        .ins()
        .brif(overflowed, deopt_block, &[], cont_block, &[result]);

    builder.switch_to_block(deopt_block);
    builder.seal_block(deopt_block);
    let site_id = deopt_sites.len() as i64;
    let site_id_v = builder.ins().iconst(I64, site_id);
    let local0 = if !local_vars.is_empty() {
        let local = builder.use_var(local_vars[0]);
        deopt_payload_i64(builder, local)
    } else {
        builder.ins().iconst(I64, 0)
    };
    let local1 = if local_vars.len() > 1 {
        let local = builder.use_var(local_vars[1]);
        deopt_payload_i64(builder, local)
    } else {
        builder.ins().iconst(I64, 0)
    };
    let call_inst = builder
        .ins()
        .call(trip_ref, &[site_id_v, l, r, local0, local1]);
    let sentinel = builder.inst_results(call_inst)[0];
    let sentinel_f64 = builder.ins().fcvt_from_sint(F64, sentinel);
    builder.ins().return_(&[sentinel_f64]);

    push_guarded_arithmetic_deopt_site(deopt_sites, pc);

    builder.switch_to_block(cont_block);
    builder.seal_block(cont_block);
    stack.push(cont_result);
    Ok(())
}

pub(super) fn emit_guarded_mul(
    stack: &mut Vec<ClValue>,
    builder: &mut FunctionBuilder,
    trip_ref: FuncRef,
    pc: usize,
    local_vars: &[Variable],
    deopt_sites: &mut crate::deopt::DeoptSiteTable,
) -> Result<(), String> {
    let r = stack.pop().ok_or("guarded_mul: stack underflow (rhs)")?;
    let l = stack.pop().ok_or("guarded_mul: stack underflow (lhs)")?;

    let result = builder.ins().imul(l, r);
    let hi = builder.ins().smulhi(l, r);
    let sign_ext = builder.ins().sshr_imm(result, 63);
    let overflowed = builder.ins().icmp(IntCC::NotEqual, hi, sign_ext);

    let deopt_block = builder.create_block();
    let cont_block = builder.create_block();
    let cont_result = builder.append_block_param(cont_block, I64);

    builder
        .ins()
        .brif(overflowed, deopt_block, &[], cont_block, &[result]);

    builder.switch_to_block(deopt_block);
    builder.seal_block(deopt_block);
    let site_id = deopt_sites.len() as i64;
    let site_id_v = builder.ins().iconst(I64, site_id);
    let local0 = if !local_vars.is_empty() {
        let local = builder.use_var(local_vars[0]);
        deopt_payload_i64(builder, local)
    } else {
        builder.ins().iconst(I64, 0)
    };
    let local1 = if local_vars.len() > 1 {
        let local = builder.use_var(local_vars[1]);
        deopt_payload_i64(builder, local)
    } else {
        builder.ins().iconst(I64, 0)
    };
    let call_inst = builder
        .ins()
        .call(trip_ref, &[site_id_v, l, r, local0, local1]);
    let sentinel = builder.inst_results(call_inst)[0];
    let sentinel_f64 = builder.ins().fcvt_from_sint(F64, sentinel);
    builder.ins().return_(&[sentinel_f64]);

    push_guarded_arithmetic_deopt_site(deopt_sites, pc);

    builder.switch_to_block(cont_block);
    builder.seal_block(cont_block);
    stack.push(cont_result);
    Ok(())
}

fn push_guarded_arithmetic_deopt_site(deopt_sites: &mut crate::deopt::DeoptSiteTable, pc: usize) {
    deopt_sites.push(DeoptSite {
        reason: DeoptReason::IntegerOverflow { op_pc: pc as u32 },
        resume_pc: pc as u32,
        live_locals: vec![
            DeoptLiveLocal {
                interp_slot: 0,
                jit_location: JitLocation::Register(2),
            },
            DeoptLiveLocal {
                interp_slot: 1,
                jit_location: JitLocation::Register(3),
            },
        ],
        stack_depth: 2,
        stack_slots: vec![
            DeoptLiveLocal {
                interp_slot: 0,
                jit_location: JitLocation::Register(0),
            },
            DeoptLiveLocal {
                interp_slot: 1,
                jit_location: JitLocation::Register(1),
            },
        ],
    });
}

pub(super) fn emit_safe_int_guard(
    builder: &mut FunctionBuilder,
    value: ClValue,
    trip_ref: FuncRef,
    pc: usize,
    local_vars: &[Variable],
    changed_live_slots: Option<&[usize]>,
    local_domains: Option<&[LocalDomain]>,
    stack_prefix: Option<(&[ClValue], &[LocalDomain])>,
    deopt_sites: &mut crate::deopt::DeoptSiteTable,
    safe_int_overflow_deopt_domain_maps: &mut Vec<super::SafeIntOverflowDeoptDomainMap>,
    owner: &'static str,
) -> ClValue {
    if super::ssa_integer_range::proven_safe_integer_add(&builder.func.dfg, value) {
        return value;
    }
    if super::env_flag_truthy("CRUFT_LEJIT_SAFE_INT_GUARD_TRACE") {
        eprintln!(
            "[safe-int-guard] owner={owner} pc={pc} local_vars={} existing_deopt_sites={}",
            local_vars.len(),
            deopt_sites.len()
        );
    }
    let hi = builder.ins().iconst(I64, 9_007_199_254_740_992);
    let lo = builder.ins().iconst(I64, -9_007_199_254_740_992);
    let too_hi = builder.ins().icmp(IntCC::SignedGreaterThan, value, hi);
    let too_lo = builder.ins().icmp(IntCC::SignedLessThan, value, lo);
    let computed_unsafe_i8 = builder.ins().bor(too_hi, too_lo);
    let force_exact_site = crate::deopt::arm_exact_integer_overflow_deopt_force(
        pc as u32,
        pc.saturating_add(1) as u32,
    );
    let forced_unsafe_i8 = if force_exact_site {
        let force_addr = builder.ins().iconst(
            I64,
            crate::deopt::get_force_exact_integer_overflow_deopt_addr() as i64,
        );
        let force = builder.ins().load(I8, MemFlags::trusted(), force_addr, 0);
        let zero = builder.ins().iconst(I8, 0);
        builder
            .ins()
            .store(MemFlags::trusted(), zero, force_addr, 0);
        force
    } else {
        builder.ins().iconst(I8, 0)
    };
    let unsafe_i8 = builder.ins().bor(computed_unsafe_i8, forced_unsafe_i8);
    let live_local_payload = changed_live_slots.and_then(|slots| {
        let domains = local_domains?;
        if slots.is_empty()
            || slots.len() + 1 > crate::deopt::DEOPT_TRIP_FIXED_REGISTER_ARG_CAPACITY
        {
            return None;
        }
        slots
            .iter()
            .map(|slot| {
                let domain = *domains.get(*slot)?;
                let local = *local_vars.get(*slot)?;
                let local_value = builder.use_var(local);
                let local_type = builder.func.dfg.value_type(local_value);
                match domain {
                    LocalDomain::NumberF64 | LocalDomain::RawF64 if local_type == F64 => {
                        Some((*slot, local_value, domain))
                    }
                    LocalDomain::SafeI64 | LocalDomain::BooleanI64 if local_type == I64 => {
                        Some((*slot, local_value, domain))
                    }
                    LocalDomain::ObjectBits | LocalDomain::ObjectOrNullBits
                        if local_type == I64 =>
                    {
                        Some((*slot, local_value, domain))
                    }
                    _ => None,
                }
            })
            .collect::<Option<Vec<_>>>()
    });
    let stack_payload = stack_prefix.and_then(|(values, domains)| {
        let supported_prefix = (values.len() == 1 && domains == [LocalDomain::ObjectBits])
            || (values.len() == 2
                && matches!(
                    domains,
                    [
                        LocalDomain::SafeI64 | LocalDomain::NumberF64,
                        LocalDomain::ObjectBits
                    ]
                ));
        if !supported_prefix
            || live_local_payload.as_ref()?.len() + values.len() + 1
                > crate::deopt::DEOPT_TRIP_FIXED_REGISTER_ARG_CAPACITY
        {
            return None;
        }
        let mut payload = values
            .iter()
            .zip(domains.iter().copied())
            .enumerate()
            .map(|(index, (&value, domain))| (index, value, domain))
            .collect::<Vec<_>>();
        payload.push((values.len(), value, LocalDomain::SafeI64));
        Some(payload)
    });
    let site_id = deopt_sites.len() as u32;
    let resume_pc = pc.saturating_add(1) as u32;
    let safe_i64_local_slots = live_local_payload
        .as_ref()
        .map(|payload| {
            payload
                .iter()
                .filter_map(|(slot, _, domain)| {
                    (*domain == LocalDomain::SafeI64).then_some(*slot as u16)
                })
                .collect()
        })
        .unwrap_or_default();
    let safe_i64_stack_indices = stack_payload
        .as_ref()
        .map(|payload| {
            payload
                .iter()
                .filter_map(|(slot, _, domain)| {
                    (*domain == LocalDomain::SafeI64).then_some(*slot as u8)
                })
                .collect()
        })
        .unwrap_or_else(|| vec![0]);
    let object_stack_indices = stack_payload
        .as_ref()
        .map(|payload| {
            payload
                .iter()
                .filter_map(|(slot, _, domain)| {
                    (*domain == LocalDomain::ObjectBits).then_some(*slot as u8)
                })
                .collect()
        })
        .unwrap_or_default();
    let f64_bits_stack_indices = stack_payload
        .as_ref()
        .map(|payload| {
            payload
                .iter()
                .filter_map(|(slot, _, domain)| {
                    (*domain == LocalDomain::NumberF64).then_some(*slot as u8)
                })
                .collect()
        })
        .unwrap_or_default();
    let result = if let (Some(live_local_payload), Some(stack_payload)) =
        (live_local_payload.as_ref(), stack_payload.as_deref())
    {
        emit_deopt_if_with_reason_live_locals_and_stack_payload_and_resume_pc(
            builder,
            unsafe_i8,
            value,
            trip_ref,
            None,
            pc.saturating_add(1),
            deopt_sites,
            DeoptReason::IntegerOverflow { op_pc: pc as u32 },
            live_local_payload,
            stack_payload,
        )
    } else if let Some(live_local_payload) = live_local_payload {
        emit_deopt_if_with_reason_live_locals_and_stack_payload_and_resume_pc(
            builder,
            unsafe_i8,
            value,
            trip_ref,
            None,
            pc.saturating_add(1),
            deopt_sites,
            DeoptReason::IntegerOverflow { op_pc: pc as u32 },
            &live_local_payload,
            &[(0, value, LocalDomain::SafeI64)],
        )
    } else {
        emit_deopt_if_with_reason_stack_payload_and_resume_pc(
            builder,
            unsafe_i8,
            value,
            trip_ref,
            pc.saturating_add(1),
            deopt_sites,
            DeoptReason::IntegerOverflow { op_pc: pc as u32 },
            &[(0, value, LocalDomain::SafeI64)],
        )
    };
    let site = deopt_sites
        .get(site_id as usize)
        .expect("safe-int guard must publish its deopt site");
    debug_assert!(
        matches!(site.reason, crate::deopt::DeoptReason::IntegerOverflow { op_pc } if op_pc == pc as u32)
    );
    debug_assert_eq!(site.resume_pc, resume_pc);
    safe_int_overflow_deopt_domain_maps.push(super::SafeIntOverflowDeoptDomainMap {
        site_id,
        op_pc: pc as u32,
        resume_pc,
        safe_i64_local_slots,
        safe_i64_stack_indices,
        f64_bits_stack_indices,
        object_stack_indices,
    });
    if super::env_flag_truthy("CRUFT_LEJIT_SAFE_INT_DOMAIN_MAP_TRACE") {
        let map = safe_int_overflow_deopt_domain_maps
            .last()
            .expect("safe-int guard must publish its domain map");
        eprintln!(
            "[safe-int-deopt-domain-map] owner={owner} site_id={} op_pc={} resume_pc={} safe_i64_locals={:?} safe_i64_stack={:?} f64_bits_stack={:?} object_stack={:?}",
            map.site_id,
            map.op_pc,
            map.resume_pc,
            map.safe_i64_local_slots,
            map.safe_i64_stack_indices,
            map.f64_bits_stack_indices,
            map.object_stack_indices,
        );
    }
    result
}

pub(super) fn emit_safe_i64_packed_read_guard(
    builder: &mut FunctionBuilder,
    obj_addr: ClValue,
    value_f64: ClValue,
    trip_ref: FuncRef,
    layout: &crate::deopt::InlineIcLayout,
    local_vars: &[Variable],
    deopt_sites: &mut crate::deopt::DeoptSiteTable,
) -> ClValue {
    let flag = builder.ins().load(
        I8,
        MemFlags::trusted(),
        obj_addr,
        layout.object_array_packed_all_safe_i64_off,
    );
    let zero = builder.ins().iconst(I64, 0);
    let flag64 = builder.ins().uextend(I64, flag);
    let missing_fact = builder.ins().icmp(IntCC::Equal, flag64, zero);
    let value_i64 = builder.ins().fcvt_to_sint_sat(I64, value_f64);
    emit_deopt_if(
        builder,
        missing_fact,
        value_i64,
        trip_ref,
        0,
        local_vars,
        deopt_sites,
    )
}

pub(super) fn emit_osr_deopt_check_for_contract(
    builder: &mut FunctionBuilder,
    deopt_block: Block,
    local_vars: &[Variable],
    osr_arr_ptr_var: Option<Variable>,
    cwc_plan: Option<&CwcSuffixFrameBaseDeoptPlan>,
    cwc_trip_ref: Option<FuncRef>,
    cwc_site_id: Option<i64>,
) -> Result<(), String> {
    if let (Some(plan), Some(trip_ref), Some(site_id)) = (cwc_plan, cwc_trip_ref, cwc_site_id) {
        emit_cwc_suffix_frame_base_deopt_check(builder, plan, trip_ref, site_id, local_vars)?;
    } else {
        emit_osr_deopt_check(builder, deopt_block, local_vars, osr_arr_ptr_var);
    }
    Ok(())
}

pub(super) fn emit_cwc_suffix_frame_base_deopt_check(
    builder: &mut FunctionBuilder,
    plan: &CwcSuffixFrameBaseDeoptPlan,
    trip_ref: FuncRef,
    site_id: i64,
    local_vars: &[Variable],
) -> Result<(), String> {
    let tripped = emit_osr_deopt_flag_trip_predicate(builder);
    let trip_block = builder.create_block();
    let cont = builder.create_block();
    builder.ins().brif(tripped, trip_block, &[], cont, &[]);

    builder.switch_to_block(trip_block);
    builder.seal_block(trip_block);
    let sentinel =
        emit_cwc_suffix_frame_base_deopt_trip(builder, plan, trip_ref, site_id, local_vars)?;
    let sentinel_f64 = builder.ins().fcvt_from_sint(F64, sentinel);
    builder.ins().return_(&[sentinel_f64]);

    builder.switch_to_block(cont);
    builder.seal_block(cont);
    Ok(())
}

pub(super) fn emit_indexed_post_write_deopt_check(
    builder: &mut FunctionBuilder,
    candidate: &IndexedPostWriteDeoptSiteCandidate,
    trip_ref: FuncRef,
    site_id: i64,
    local_vars: &[Variable],
) -> Result<(), String> {
    if candidate.requires_spill_payload || candidate.requires_memory_payload {
        return Err(
            "indexed post-write fixed trip cannot carry spill or memory payload".to_string(),
        );
    }
    let tripped = emit_indexed_post_write_trip_predicate(builder, false, true);
    let trip_block = builder.create_block();
    let cont = builder.create_block();
    builder.ins().brif(tripped, trip_block, &[], cont, &[]);

    builder.switch_to_block(trip_block);
    builder.seal_block(trip_block);
    let sentinel =
        emit_indexed_post_write_deopt_trip(builder, candidate, trip_ref, site_id, local_vars)?;
    let sentinel_f64 = builder.ins().fcvt_from_sint(F64, sentinel);
    builder.ins().return_(&[sentinel_f64]);

    builder.switch_to_block(cont);
    builder.seal_block(cont);
    Ok(())
}

pub(super) fn emit_indexed_post_write_frame_base_deopt_check(
    builder: &mut FunctionBuilder,
    plan: &CwcSuffixFrameBaseDeoptPlan,
    trip_ref: FuncRef,
    site_id: i64,
    local_vars: &[Variable],
    default_force_edge: bool,
    allow_env_force_edge: bool,
) -> Result<(), String> {
    let tripped =
        emit_indexed_post_write_trip_predicate(builder, default_force_edge, allow_env_force_edge);
    let trip_block = builder.create_block();
    let cont = builder.create_block();
    builder.ins().brif(tripped, trip_block, &[], cont, &[]);

    builder.switch_to_block(trip_block);
    builder.seal_block(trip_block);
    let sentinel =
        emit_cwc_suffix_frame_base_deopt_trip(builder, plan, trip_ref, site_id, local_vars)?;
    let sentinel_f64 = builder.ins().fcvt_from_sint(F64, sentinel);
    builder.ins().return_(&[sentinel_f64]);

    builder.switch_to_block(cont);
    builder.seal_block(cont);
    Ok(())
}

pub(super) fn emit_indexed_post_write_frame_base_expression_deopt_check(
    builder: &mut FunctionBuilder,
    plan: &CwcSuffixFrameBaseDeoptPlan,
    trip_ref: FuncRef,
    site_id: i64,
    local_vars: &[Variable],
    expression_payload_values: &[(u16, ClValue)],
    default_force_edge: bool,
    allow_env_force_edge: bool,
) -> Result<(), String> {
    let tripped =
        emit_indexed_post_write_trip_predicate(builder, default_force_edge, allow_env_force_edge);
    let trip_block = builder.create_block();
    let cont = builder.create_block();
    builder.ins().brif(tripped, trip_block, &[], cont, &[]);

    builder.switch_to_block(trip_block);
    builder.seal_block(trip_block);
    let sentinel = emit_cwc_suffix_frame_base_expression_deopt_trip(
        builder,
        plan,
        trip_ref,
        site_id,
        local_vars,
        expression_payload_values,
    )?;
    let sentinel_f64 = builder.ins().fcvt_from_sint(F64, sentinel);
    builder.ins().return_(&[sentinel_f64]);

    builder.switch_to_block(cont);
    builder.seal_block(cont);
    Ok(())
}

fn emit_osr_deopt_check(
    builder: &mut FunctionBuilder,
    deopt_block: Block,
    local_vars: &[Variable],
    osr_arr_ptr_var: Option<Variable>,
) {
    let tripped = emit_osr_deopt_flag_trip_predicate(builder);
    let mut args: Vec<ClValue> = local_vars.iter().map(|v| builder.use_var(*v)).collect();
    if let Some(ap_var) = osr_arr_ptr_var {
        args.push(builder.use_var(ap_var));
    }
    let cont = builder.create_block();
    builder.ins().brif(tripped, deopt_block, &args, cont, &[]);
    builder.switch_to_block(cont);
    builder.seal_block(cont);
}

fn emit_osr_deopt_flag_trip_predicate(builder: &mut FunctionBuilder) -> ClValue {
    let addr = builder
        .ins()
        .iconst(I64, crate::deopt::get_osr_deopt_flag_addr() as i64);
    let flag = builder.ins().load(I8, MemFlags::trusted(), addr, 0);
    let flag64 = builder.ins().uextend(I64, flag);
    let zero = builder.ins().iconst(I64, 0);
    builder.ins().icmp(IntCC::NotEqual, flag64, zero)
}

fn emit_indexed_post_write_trip_predicate(
    builder: &mut FunctionBuilder,
    default_force_edge: bool,
    allow_env_force_edge: bool,
) -> ClValue {
    let tripped = emit_osr_deopt_flag_trip_predicate(builder);
    if default_force_edge || (allow_env_force_edge && indexed_post_write_force_edge_enabled()) {
        let one = builder.ins().iconst(I64, 1);
        builder.ins().icmp(IntCC::Equal, one, one)
    } else {
        tripped
    }
}

pub(super) fn binop<F>(
    stack: &mut Vec<ClValue>,
    builder: &mut FunctionBuilder,
    f: F,
) -> Result<(), String>
where
    F: FnOnce(&mut FunctionBuilder, ClValue, ClValue) -> ClValue,
{
    let r = stack.pop().ok_or("binop: stack underflow (rhs)")?;
    let l = stack.pop().ok_or("binop: stack underflow (lhs)")?;
    let v = f(builder, l, r);
    stack.push(v);
    Ok(())
}

#[path = "number_bitwise.rs"]
mod number_bitwise;

fn bitwise_operand_i64(
    builder: &mut FunctionBuilder,
    value: ClValue,
    domain: LocalDomain,
) -> ClValue {
    match domain {
        LocalDomain::NumberF64 | LocalDomain::RawF64 => {
            number_bitwise::number_to_int32(builder, value)
        }
        _ => super::domain_value_to_i64(builder, value, domain),
    }
}

pub(super) fn emit_bool_bitwise<F>(
    stack: &mut Vec<ClValue>,
    stack_domains: &mut Vec<LocalDomain>,
    builder: &mut FunctionBuilder,
    typed_i64: bool,
    mixed: bool,
    op: F,
) -> Result<(), String>
where
    F: FnOnce(&mut FunctionBuilder, ClValue, ClValue) -> ClValue,
{
    let rv = stack.pop().ok_or("bitwise: stack underflow (rhs)")?;
    let lv = stack.pop().ok_or("bitwise: stack underflow (lhs)")?;
    let (l_i64, r_i64) = if typed_i64 {
        (lv, rv)
    } else if mixed {
        let rd = stack_domains
            .pop()
            .ok_or("bitwise: domain underflow (rhs)")?;
        let ld = stack_domains
            .pop()
            .ok_or("bitwise: domain underflow (lhs)")?;
        (
            bitwise_operand_i64(builder, lv, ld),
            bitwise_operand_i64(builder, rv, rd),
        )
    } else {
        (
            number_bitwise::number_to_int32(builder, lv),
            number_bitwise::number_to_int32(builder, rv),
        )
    };
    let res = op(builder, l_i64, r_i64);
    let trunc = builder.ins().ireduce(I32, res);
    let sext = builder.ins().sextend(I64, trunc);
    if typed_i64 {
        stack.push(sext);
    } else if mixed {
        stack.push(sext);
        stack_domains.push(LocalDomain::SafeI64);
    } else {
        stack.push(builder.ins().fcvt_from_sint(F64, sext));
    }
    Ok(())
}

pub(super) fn emit_unsigned_shift_right(
    stack: &mut Vec<ClValue>,
    stack_domains: &mut Vec<LocalDomain>,
    builder: &mut FunctionBuilder,
    typed_i64: bool,
    mixed: bool,
) -> Result<(), String> {
    let rv = stack.pop().ok_or("ushr: stack underflow (rhs)")?;
    let lv = stack.pop().ok_or("ushr: stack underflow (lhs)")?;
    let (l_i64, r_i64) = if typed_i64 {
        (lv, rv)
    } else if mixed {
        let rd = stack_domains.pop().ok_or("ushr: domain underflow (rhs)")?;
        let ld = stack_domains.pop().ok_or("ushr: domain underflow (lhs)")?;
        (
            bitwise_operand_i64(builder, lv, ld),
            bitwise_operand_i64(builder, rv, rd),
        )
    } else {
        (
            number_bitwise::number_to_int32(builder, lv),
            number_bitwise::number_to_int32(builder, rv),
        )
    };
    let l32 = builder.ins().ireduce(I32, l_i64);
    let r32 = builder.ins().ireduce(I32, r_i64);
    let mask = builder.ins().iconst(I32, 0x1f);
    let shift = builder.ins().band(r32, mask);
    let shifted = builder.ins().ushr(l32, shift);
    let result = builder.ins().uextend(I64, shifted);
    if typed_i64 {
        stack.push(result);
    } else if mixed {
        stack.push(result);
        stack_domains.push(LocalDomain::SafeI64);
    } else {
        stack.push(builder.ins().fcvt_from_uint(F64, result));
    }
    Ok(())
}

pub(super) fn emit_signed_shift(
    stack: &mut Vec<ClValue>,
    stack_domains: &mut Vec<LocalDomain>,
    builder: &mut FunctionBuilder,
    typed_i64: bool,
    mixed: bool,
    left: bool,
) -> Result<(), String> {
    let rv = stack.pop().ok_or("shift: stack underflow (rhs)")?;
    let lv = stack.pop().ok_or("shift: stack underflow (lhs)")?;
    let (l_i64, r_i64) = if typed_i64 {
        (lv, rv)
    } else if mixed {
        let rd = stack_domains.pop().ok_or("shift: domain underflow (rhs)")?;
        let ld = stack_domains.pop().ok_or("shift: domain underflow (lhs)")?;
        (
            bitwise_operand_i64(builder, lv, ld),
            bitwise_operand_i64(builder, rv, rd),
        )
    } else {
        (
            number_bitwise::number_to_int32(builder, lv),
            number_bitwise::number_to_int32(builder, rv),
        )
    };
    let l32 = builder.ins().ireduce(I32, l_i64);
    let r32 = builder.ins().ireduce(I32, r_i64);
    let mask = builder.ins().iconst(I32, 0x1f);
    let shift = builder.ins().band(r32, mask);
    let shifted = if left {
        builder.ins().ishl(l32, shift)
    } else {
        builder.ins().sshr(l32, shift)
    };
    let result = builder.ins().sextend(I64, shifted);
    if typed_i64 {
        stack.push(result);
    } else if mixed {
        stack.push(result);
        stack_domains.push(LocalDomain::SafeI64);
    } else {
        stack.push(builder.ins().fcvt_from_sint(F64, result));
    }
    Ok(())
}

pub(super) fn emit_bit_not(
    stack: &mut Vec<ClValue>,
    stack_domains: &mut Vec<LocalDomain>,
    builder: &mut FunctionBuilder,
    typed_i64: bool,
    mixed: bool,
) -> Result<(), String> {
    let v = stack.pop().ok_or("bitnot: stack underflow")?;
    let v_i64 = if typed_i64 {
        v
    } else if mixed {
        let domain = stack_domains.pop().ok_or("bitnot: domain underflow")?;
        bitwise_operand_i64(builder, v, domain)
    } else {
        number_bitwise::number_to_int32(builder, v)
    };
    let v32 = builder.ins().ireduce(I32, v_i64);
    let all_ones = builder.ins().iconst(I32, -1);
    let result32 = builder.ins().bxor(v32, all_ones);
    let result = builder.ins().sextend(I64, result32);
    if typed_i64 {
        stack.push(result);
    } else if mixed {
        stack.push(result);
        stack_domains.push(LocalDomain::SafeI64);
    } else {
        stack.push(builder.ins().fcvt_from_sint(F64, result));
    }
    Ok(())
}

pub(super) fn cmpop(
    stack: &mut Vec<ClValue>,
    builder: &mut FunctionBuilder,
    cc: IntCC,
) -> Result<(), String> {
    let r = stack.pop().ok_or("cmp: stack underflow (rhs)")?;
    let l = stack.pop().ok_or("cmp: stack underflow (lhs)")?;
    let i8_result = builder.ins().icmp(cc, l, r);
    let i64_result = builder.ins().uextend(I64, i8_result);
    stack.push(i64_result);
    Ok(())
}

pub(super) fn fcmpop(
    stack: &mut Vec<ClValue>,
    builder: &mut FunctionBuilder,
    cc: FloatCC,
) -> Result<(), String> {
    let r = stack.pop().ok_or("fcmp: stack underflow (rhs)")?;
    let l = stack.pop().ok_or("fcmp: stack underflow (lhs)")?;
    let lt = builder.func.dfg.value_type(l);
    let rt = builder.func.dfg.value_type(r);
    let i8_result = if matches!(cc, FloatCC::Equal | FloatCC::NotEqual) && (lt == I64 || rt == I64)
    {
        let li = if lt == I64 {
            l
        } else {
            builder.ins().bitcast(I64, MemFlags::new(), l)
        };
        let ri = if rt == I64 {
            r
        } else {
            builder.ins().bitcast(I64, MemFlags::new(), r)
        };
        let icc = if cc == FloatCC::Equal {
            IntCC::Equal
        } else {
            IntCC::NotEqual
        };
        builder.ins().icmp(icc, li, ri)
    } else {
        let lf = if lt == I64 {
            builder.ins().fcvt_from_sint(F64, l)
        } else {
            l
        };
        let rf = if rt == I64 {
            builder.ins().fcvt_from_sint(F64, r)
        } else {
            r
        };
        builder.ins().fcmp(cc, lf, rf)
    };
    let i64_result = builder.ins().uextend(I64, i8_result);
    let f64_result = builder.ins().fcvt_from_uint(F64, i64_result);
    stack.push(f64_result);
    Ok(())
}

fn mixed_cmp_numeric_domain(domain: LocalDomain) -> bool {
    matches!(
        domain,
        LocalDomain::SafeI64
            | LocalDomain::BooleanI64
            | LocalDomain::NumberF64
            | LocalDomain::RawF64
    )
}

pub(super) fn cmpop_mixed(
    stack: &mut Vec<ClValue>,
    stack_domains: &mut Vec<LocalDomain>,
    builder: &mut FunctionBuilder,
    fcc: FloatCC,
    icc: IntCC,
    string_local_strict_eq_ref: Option<FuncRef>,
) -> Result<(), String> {
    let r = stack.pop().ok_or("cmp: stack underflow (rhs)")?;
    let l = stack.pop().ok_or("cmp: stack underflow (lhs)")?;
    let rd = stack_domains.pop().ok_or("cmp: domain underflow (rhs)")?;
    let ld = stack_domains.pop().ok_or("cmp: domain underflow (lhs)")?;
    let i8_result = if ld == LocalDomain::SafeI64 && rd == LocalDomain::SafeI64 {
        builder.ins().icmp(icc, l, r)
    } else if matches!(
        (ld, rd),
        (LocalDomain::ObjectOrNullBits, LocalDomain::Null)
            | (LocalDomain::Null, LocalDomain::ObjectOrNullBits)
    ) {
        let value = if ld == LocalDomain::ObjectOrNullBits {
            l
        } else {
            r
        };
        let normal_null = builder
            .ins()
            .iconst(I64, crate::deopt::REGEXP_EXEC_NORMAL_NULL_SENTINEL);
        match icc {
            IntCC::Equal => builder.ins().icmp(IntCC::Equal, value, normal_null),
            IntCC::NotEqual => builder.ins().icmp(IntCC::NotEqual, value, normal_null),
            _ => {
                return Err(format!(
                    "mixed-domain object-or-null comparison only supports strict equality, got {icc:?}"
                ));
            }
        }
    } else if matches!((ld, rd), (LocalDomain::Undefined, LocalDomain::Undefined)) {
        match icc {
            IntCC::Equal => builder.ins().iconst(I8, 1),
            IntCC::NotEqual => builder.ins().iconst(I8, 0),
            _ => {
                return Err(format!(
                    "mixed-domain undefined comparison only supports strict equality, got {icc:?}"
                ));
            }
        }
    } else if matches!(ld, LocalDomain::Undefined) || matches!(rd, LocalDomain::Undefined) {
        match icc {
            IntCC::Equal => builder.ins().iconst(I8, 0),
            IntCC::NotEqual => builder.ins().iconst(I8, 1),
            _ => {
                return Err(format!(
                    "mixed-domain undefined comparison unsupported for domains {ld:?}/{rd:?}"
                ));
            }
        }
    } else if matches!(
        (ld, rd),
        (LocalDomain::ObjectBits, LocalDomain::Null) | (LocalDomain::Null, LocalDomain::ObjectBits)
    ) {
        match icc {
            IntCC::Equal => builder.ins().iconst(I8, 0),
            IntCC::NotEqual => builder.ins().iconst(I8, 1),
            _ => {
                return Err(format!(
                    "mixed-domain null/object comparison only supports strict equality, got {icc:?}"
                ));
            }
        }
    } else if matches!((ld, rd), (LocalDomain::ObjectBits, LocalDomain::ObjectBits)) {
        match icc {
            IntCC::Equal => builder.ins().icmp(IntCC::Equal, l, r),
            IntCC::NotEqual => builder.ins().icmp(IntCC::NotEqual, l, r),
            _ => {
                return Err(format!(
                    "mixed-domain object comparison only supports strict equality, got {icc:?}"
                ));
            }
        }
    } else if matches!(icc, IntCC::Equal | IntCC::NotEqual)
        && ((builder.func.dfg.value_type(l) == I64 && builder.func.dfg.value_type(r) == F64)
            || (builder.func.dfg.value_type(l) == F64 && builder.func.dfg.value_type(r) == I64))
        && !(mixed_cmp_numeric_domain(ld) && mixed_cmp_numeric_domain(rd))
    {

        let li = if builder.func.dfg.value_type(l) == I64 {
            l
        } else {
            builder.ins().bitcast(I64, MemFlags::new(), l)
        };
        let ri = if builder.func.dfg.value_type(r) == I64 {
            r
        } else {
            builder.ins().bitcast(I64, MemFlags::new(), r)
        };
        builder.ins().icmp(icc, li, ri)
    } else if matches!(ld, LocalDomain::Null) || matches!(rd, LocalDomain::Null) {
        match icc {
            IntCC::Equal => builder.ins().iconst(I8, 0),
            IntCC::NotEqual => builder.ins().iconst(I8, 1),
            _ => {
                return Err(format!(
                    "mixed-domain null comparison unsupported for domains {ld:?}/{rd:?}"
                ));
            }
        }
    } else if matches!(
        (ld, rd),
        (
            LocalDomain::OwnedStringResult,
            LocalDomain::OwnedStringResult
        )
    ) {
        let helper = string_local_strict_eq_ref
            .ok_or("string local strict equality requires helper FuncRef")?;
        let l = builder.ins().bitcast(F64, MemFlags::new(), l);
        let r = builder.ins().bitcast(F64, MemFlags::new(), r);
        let call = builder.ins().call(helper, &[l, r]);
        let result_f64 = builder.inst_results(call)[0];
        let one = builder.ins().f64const(1.0);
        match icc {
            IntCC::Equal => builder.ins().fcmp(FloatCC::Equal, result_f64, one),
            IntCC::NotEqual => builder.ins().fcmp(FloatCC::NotEqual, result_f64, one),
            _ => {
                return Err(format!(
                    "mixed-domain string comparison only supports strict equality, got {icc:?}"
                ));
            }
        }
    } else {
        let lf = super::domain_value_to_f64(builder, l, ld);
        let lf = if builder.func.dfg.value_type(lf) == I64 {
            if matches!(
                ld,
                LocalDomain::SafeI64 | LocalDomain::BooleanI64 | LocalDomain::NumberF64
            ) {
                builder.ins().fcvt_from_sint(F64, lf)
            } else {
                builder.ins().bitcast(F64, MemFlags::new(), lf)
            }
        } else {
            lf
        };
        let rf = super::domain_value_to_f64(builder, r, rd);
        let rf = if builder.func.dfg.value_type(rf) == I64 {
            if matches!(
                rd,
                LocalDomain::SafeI64 | LocalDomain::BooleanI64 | LocalDomain::NumberF64
            ) {
                builder.ins().fcvt_from_sint(F64, rf)
            } else {
                builder.ins().bitcast(F64, MemFlags::new(), rf)
            }
        } else {
            rf
        };
        builder.ins().fcmp(fcc, lf, rf)
    };
    let i64_result = builder.ins().uextend(I64, i8_result);
    stack.push(i64_result);
    stack_domains.push(LocalDomain::BooleanI64);
    Ok(())
}

pub(super) fn domain_binop_safe_i64_or_f64<FInt, FFloat>(
    stack: &mut Vec<ClValue>,
    stack_domains: &mut Vec<LocalDomain>,
    builder: &mut FunctionBuilder,
    trip_ref: FuncRef,
    pc: usize,
    local_vars: &[Variable],
    changed_live_slots: Option<&[usize]>,
    local_domains: Option<&[LocalDomain]>,
    deopt_sites: &mut crate::deopt::DeoptSiteTable,
    safe_int_overflow_deopt_domain_maps: &mut Vec<super::SafeIntOverflowDeoptDomainMap>,
    elide_safe_i64_guard: bool,
    numeric_result_trace_ref: Option<FuncRef>,
    opname: &'static str,
    int_op: FInt,
    float_op: FFloat,
) -> Result<(), String>
where
    FInt: FnOnce(&mut FunctionBuilder, ClValue, ClValue) -> ClValue,
    FFloat: FnOnce(&mut FunctionBuilder, ClValue, ClValue) -> ClValue,
{
    let r = stack
        .pop()
        .ok_or_else(|| format!("{opname}: stack underflow (rhs)"))?;
    let l = stack
        .pop()
        .ok_or_else(|| format!("{opname}: stack underflow (lhs)"))?;
    let rd = stack_domains
        .pop()
        .ok_or_else(|| format!("{opname}: domain underflow (rhs)"))?;
    let ld = stack_domains
        .pop()
        .ok_or_else(|| format!("{opname}: domain underflow (lhs)"))?;
    if ld == LocalDomain::SafeI64 && rd == LocalDomain::SafeI64 {
        let result = int_op(builder, l, r);
        let guarded = if elide_safe_i64_guard
            || super::env_flag_truthy("CRUFT_LEJIT_MDOA_STRIP_SAFE_GUARD")
        {
            result
        } else {
            if super::env_flag_truthy("CRUFT_LEJIT_SAFE_INT_GUARD_STACK_TRACE") {
                let changed_live_count = changed_live_slots.map_or(0, <[usize]>::len);
                let prefix_depth = stack.len();
                let payload_count = changed_live_count + prefix_depth + 1;
                eprintln!(
                    "[safe-int-guard-stack-plan] owner={opname} pc={pc} prefix_depth={prefix_depth} prefix_domains={stack_domains:?} changed_locals={changed_live_count} result_lanes=1 fixed_register_capacity={} payload_count={payload_count} execute=false",
                    crate::deopt::DEOPT_TRIP_FIXED_REGISTER_ARG_CAPACITY,
                );
            }
            emit_safe_int_guard(
                builder,
                result,
                trip_ref,
                pc,
                local_vars,
                changed_live_slots,
                local_domains,
                Some((&stack[..], &stack_domains[..])),
                deopt_sites,
                safe_int_overflow_deopt_domain_maps,
                opname,
            )
        };
        stack.push(guarded);
        stack_domains.push(LocalDomain::SafeI64);
    } else {
        let lf = super::domain_value_to_f64(builder, l, ld);
        let rf = super::domain_value_to_f64(builder, r, rd);
        let result = float_op(builder, lf, rf);
        if let Some(trace_ref) = numeric_result_trace_ref {
            let site = builder.ins().iconst(I64, pc as i64);
            let result_bits = builder.ins().bitcast(I64, MemFlags::new(), result);
            let numeric_result_marker = builder.ins().iconst(I64, -1);
            builder
                .ins()
                .call(trace_ref, &[site, result_bits, numeric_result_marker]);
        }
        stack.push(result);
        stack_domains.push(LocalDomain::NumberF64);
    }
    Ok(())
}

pub(super) fn livein_const_rhs_at(parsed: &[(usize, ParsedOp)], parsed_idx: usize) -> Option<f64> {
    match parsed.get(parsed_idx.wrapping_sub(1)).map(|(_, op)| op) {
        Some(ParsedOp::LoadLocal(slot)) => osr_livein_numeric_const_hint(*slot),
        Some(ParsedOp::PushI32(value)) => Some(f64::from(*value)),
        Some(ParsedOp::PushConst(value)) if livein_const_safe_i64(*value).is_some() => Some(*value),
        _ => None,
    }
}

pub(super) fn emit_livein_const_rhs_binop<FInt, FFloat>(
    stack: &mut Vec<ClValue>,
    stack_domains: &mut Vec<LocalDomain>,
    builder: &mut FunctionBuilder,
    mixed: bool,
    trip_ref: Option<FuncRef>,
    pc: usize,
    local_vars: &[Variable],
    changed_live_slots: Option<&[usize]>,
    local_domains: Option<&[LocalDomain]>,
    deopt_sites: &mut crate::deopt::DeoptSiteTable,
    safe_int_overflow_deopt_domain_maps: &mut Vec<super::SafeIntOverflowDeoptDomainMap>,
    elide_safe_i64_guard: bool,
    opname: &'static str,
    rhs_const: f64,
    int_op: FInt,
    float_op: FFloat,
) -> Result<(), String>
where
    FInt: FnOnce(&mut FunctionBuilder, ClValue, ClValue) -> ClValue,
    FFloat: FnOnce(&mut FunctionBuilder, ClValue, ClValue) -> ClValue,
{
    let _rhs = stack
        .pop()
        .ok_or_else(|| format!("{opname}: stack underflow (const rhs)"))?;
    let lhs = stack
        .pop()
        .ok_or_else(|| format!("{opname}: stack underflow (lhs)"))?;
    if mixed {
        let rhs_domain = stack_domains
            .pop()
            .ok_or_else(|| format!("{opname}: domain underflow (const rhs)"))?;
        let lhs_domain = stack_domains
            .pop()
            .ok_or_else(|| format!("{opname}: domain underflow (lhs)"))?;
        if lhs_domain == LocalDomain::SafeI64 && rhs_domain == LocalDomain::SafeI64 {
            let rhs_i64 = livein_const_safe_i64(rhs_const).ok_or_else(|| {
                format!("{opname}: live-in constant rhs is not safe-i64: {rhs_const}")
            })?;
            let rhs = builder.ins().iconst(I64, rhs_i64);
            let result = int_op(builder, lhs, rhs);
            let guarded = if elide_safe_i64_guard
                || super::env_flag_truthy("CRUFT_LEJIT_MDOA_STRIP_SAFE_GUARD")
            {
                result
            } else {
                let tr = trip_ref
                    .ok_or_else(|| format!("{opname}: missing trip_ref for safe-i64 guard"))?;
                emit_safe_int_guard(
                    builder,
                    result,
                    tr,
                    pc,
                    local_vars,
                    changed_live_slots,
                    local_domains,
                    Some((&stack[..], &stack_domains[..])),
                    deopt_sites,
                    safe_int_overflow_deopt_domain_maps,
                    opname,
                )
            };
            stack.push(guarded);
            stack_domains.push(LocalDomain::SafeI64);
        } else {
            let lhs_f64 = super::domain_value_to_f64(builder, lhs, lhs_domain);
            let rhs = builder.ins().f64const(rhs_const);
            stack.push(float_op(builder, lhs_f64, rhs));
            stack_domains.push(LocalDomain::NumberF64);
        }
    } else {
        let rhs = builder.ins().f64const(rhs_const);
        stack.push(float_op(builder, lhs, rhs));
    }
    Ok(())
}

pub(super) fn elide_affine_index_value_materialization(
    stack: &mut Vec<ClValue>,
    stack_domains: &mut Vec<LocalDomain>,
    parsed: &[(usize, ParsedOp)],
    parsed_idx: usize,
    opname: &'static str,
) -> Result<(), String> {
    let r = stack
        .pop()
        .ok_or_else(|| format!("{opname}: stack underflow (rhs)"))?;
    let l = stack
        .pop()
        .ok_or_else(|| format!("{opname}: stack underflow (lhs)"))?;
    let rd = stack_domains
        .pop()
        .ok_or_else(|| format!("{opname}: domain underflow (rhs)"))?;
    let ld = stack_domains
        .pop()
        .ok_or_else(|| format!("{opname}: domain underflow (lhs)"))?;
    let expr_stack = simulate_expr_stack(&parsed[..parsed_idx])
        .ok_or_else(|| format!("{opname}: cannot simulate affine elision stack"))?;
    if expr_stack.len() < 2 {
        return Err(format!(
            "{opname}: affine elision expression stack underflow"
        ));
    }
    let lhs = &expr_stack[expr_stack.len() - 2];
    let rhs = &expr_stack[expr_stack.len() - 1];
    let use_rhs = matches!(parsed[parsed_idx].1, ParsedOp::Add | ParsedOp::AddI64)
        && rhs.affine_index.is_some()
        && lhs.const_i32.is_some();
    let use_lhs = lhs.affine_index.is_some() && rhs.const_i32.is_some();
    match (use_lhs, use_rhs) {
        (true, _) => {
            stack.push(l);
            stack_domains.push(ld);
        }
        (false, true) => {
            stack.push(r);
            stack_domains.push(rd);
        }
        _ => {
            return Err(format!(
                "{opname}: affine elision site did not expose affine+const operands"
            ));
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub(super) fn emit_scanner_word_count_hash_storeback_loop(
    builder: &mut FunctionBuilder,
    source_handle: ClValue,
    count_value: ClValue,
    hash_value: ClValue,
    cursor_value: ClValue,
    out_ptr: ClValue,
    publish_cursor: bool,
    direct_data_ref: FuncRef,
    direct_len_ref: FuncRef,
    owned_len_ref: FuncRef,
    owned_charcode_ref: FuncRef,
) {
    let source_handle = super::f64_handle_value(builder, source_handle);
    let data_call = builder.ins().call(direct_data_ref, &[source_handle]);
    let data_ptr = builder.inst_results(data_call)[0];
    let len_call = builder.ins().call(direct_len_ref, &[source_handle]);
    let direct_len = builder.inst_results(len_call)[0];
    let owned_len_call = builder.ins().call(owned_len_ref, &[source_handle]);
    let owned_len_f64 = builder.inst_results(owned_len_call)[0];
    let owned_len = builder.ins().fcvt_to_sint_sat(I64, owned_len_f64);
    let zero = builder.ins().iconst(I64, 0);
    let has_data = builder.ins().icmp(IntCC::NotEqual, data_ptr, zero);
    let len = builder.ins().select(has_data, direct_len, owned_len);

    let entry = builder.create_block();
    let body = builder.create_block();
    let direct_char = builder.create_block();
    let helper_char = builder.create_block();
    let classify = builder.create_block();
    let word = builder.create_block();
    let advance = builder.create_block();
    let done = builder.create_block();

    builder.append_block_param(entry, I64);
    builder.append_block_param(entry, I64);
    builder.append_block_param(entry, I64);
    builder.append_block_param(body, I64);
    builder.append_block_param(body, I64);
    builder.append_block_param(body, I64);
    builder.append_block_param(direct_char, I64);
    builder.append_block_param(direct_char, I64);
    builder.append_block_param(direct_char, I64);
    builder.append_block_param(helper_char, I64);
    builder.append_block_param(helper_char, I64);
    builder.append_block_param(helper_char, I64);
    builder.append_block_param(classify, I64);
    builder.append_block_param(classify, I64);
    builder.append_block_param(classify, I64);
    builder.append_block_param(classify, I64);
    builder.append_block_param(word, I64);
    builder.append_block_param(word, I64);
    builder.append_block_param(word, I64);
    builder.append_block_param(word, I64);
    builder.append_block_param(advance, I64);
    builder.append_block_param(advance, I64);
    builder.append_block_param(advance, I64);
    builder.append_block_param(done, I64);
    builder.append_block_param(done, I64);
    builder.append_block_param(done, I64);

    let count_i64 = i64_number_value(builder, count_value);
    let hash_i64 = i64_number_value(builder, hash_value);
    let cursor_i64 = i64_number_value(builder, cursor_value);
    builder
        .ins()
        .jump(entry, &[cursor_i64, count_i64, hash_i64]);

    builder.switch_to_block(entry);
    let p = builder.block_params(entry)[0];
    let count = builder.block_params(entry)[1];
    let hash = builder.block_params(entry)[2];
    let in_bounds = builder.ins().icmp(IntCC::UnsignedLessThan, p, len);
    builder
        .ins()
        .brif(in_bounds, body, &[p, count, hash], done, &[p, count, hash]);

    builder.switch_to_block(body);
    let p = builder.block_params(body)[0];
    let count = builder.block_params(body)[1];
    let hash = builder.block_params(body)[2];
    builder.ins().brif(
        has_data,
        direct_char,
        &[p, count, hash],
        helper_char,
        &[p, count, hash],
    );

    builder.switch_to_block(direct_char);
    let p = builder.block_params(direct_char)[0];
    let count = builder.block_params(direct_char)[1];
    let hash = builder.block_params(direct_char)[2];
    let elem_addr = builder.ins().iadd(data_ptr, p);
    let byte = builder.ins().load(I8, MemFlags::trusted(), elem_addr, 0);
    let c = builder.ins().uextend(I64, byte);
    builder.ins().jump(classify, &[p, count, hash, c]);

    builder.switch_to_block(helper_char);
    let p = builder.block_params(helper_char)[0];
    let count = builder.block_params(helper_char)[1];
    let hash = builder.block_params(helper_char)[2];
    let helper_call = builder.ins().call(owned_charcode_ref, &[source_handle, p]);
    let helper_value = builder.inst_results(helper_call)[0];
    let c = builder.ins().fcvt_to_sint_sat(I64, helper_value);
    builder.ins().jump(classify, &[p, count, hash, c]);

    builder.switch_to_block(classify);
    let p = builder.block_params(classify)[0];
    let count = builder.block_params(classify)[1];
    let hash = builder.block_params(classify)[2];
    let c = builder.block_params(classify)[3];
    let underscore = builder.ins().iconst(I64, 95);
    let digit_lo = builder.ins().iconst(I64, 48);
    let digit_hi = builder.ins().iconst(I64, 57);
    let upper_lo = builder.ins().iconst(I64, 65);
    let upper_hi = builder.ins().iconst(I64, 90);
    let lower_lo = builder.ins().iconst(I64, 97);
    let lower_hi = builder.ins().iconst(I64, 122);
    let is_underscore = builder.ins().icmp(IntCC::Equal, c, underscore);
    let ge_digit = builder
        .ins()
        .icmp(IntCC::SignedGreaterThanOrEqual, c, digit_lo);
    let le_digit = builder
        .ins()
        .icmp(IntCC::SignedLessThanOrEqual, c, digit_hi);
    let is_digit = builder.ins().band(ge_digit, le_digit);
    let ge_upper = builder
        .ins()
        .icmp(IntCC::SignedGreaterThanOrEqual, c, upper_lo);
    let le_upper = builder
        .ins()
        .icmp(IntCC::SignedLessThanOrEqual, c, upper_hi);
    let is_upper = builder.ins().band(ge_upper, le_upper);
    let ge_lower = builder
        .ins()
        .icmp(IntCC::SignedGreaterThanOrEqual, c, lower_lo);
    let le_lower = builder
        .ins()
        .icmp(IntCC::SignedLessThanOrEqual, c, lower_hi);
    let is_lower = builder.ins().band(ge_lower, le_lower);
    let word_left = builder.ins().bor(is_underscore, is_digit);
    let word_right = builder.ins().bor(is_upper, is_lower);
    let is_word = builder.ins().bor(word_left, word_right);
    builder.ins().brif(
        is_word,
        word,
        &[p, count, hash, c],
        advance,
        &[p, count, hash],
    );

    builder.switch_to_block(word);
    let p = builder.block_params(word)[0];
    let count = builder.block_params(word)[1];
    let hash = builder.block_params(word)[2];
    let c = builder.block_params(word)[3];
    let one = builder.ins().iconst(I64, 1);
    let count_next = builder.ins().iadd(count, one);
    let xored = builder.ins().bxor(hash, c);
    let xored32 = builder.ins().ireduce(I32, xored);
    let prime = builder.ins().iconst(I32, 16_777_619);
    let product32 = builder.ins().imul(xored32, prime);
    let hash_next = builder.ins().uextend(I64, product32);
    builder.ins().jump(advance, &[p, count_next, hash_next]);

    builder.switch_to_block(advance);
    let p = builder.block_params(advance)[0];
    let count = builder.block_params(advance)[1];
    let hash = builder.block_params(advance)[2];
    let one = builder.ins().iconst(I64, 1);
    let p_next = builder.ins().iadd(p, one);
    builder.ins().jump(entry, &[p_next, count, hash]);

    builder.switch_to_block(done);
    let p = builder.block_params(done)[0];
    let count = builder.block_params(done)[1];
    let hash = builder.block_params(done)[2];
    let count_out = builder.ins().fcvt_from_sint(F64, count);
    let hash_out = builder.ins().fcvt_from_uint(F64, hash);
    let p_out = builder.ins().fcvt_from_sint(F64, p);
    builder
        .ins()
        .store(MemFlags::trusted(), count_out, out_ptr, 0);
    builder
        .ins()
        .store(MemFlags::trusted(), hash_out, out_ptr, 8);
    if publish_cursor {
        builder.ins().store(MemFlags::trusted(), p_out, out_ptr, 16);
    }
    let z = builder.ins().f64const(0.0);
    builder.ins().return_(&[z]);

    builder.seal_block(entry);
    builder.seal_block(body);
    builder.seal_block(direct_char);
    builder.seal_block(helper_char);
    builder.seal_block(classify);
    builder.seal_block(word);
    builder.seal_block(advance);
    builder.seal_block(done);
}

#[allow(clippy::too_many_arguments)]
pub(super) fn emit_identifier_keyword_continuation_publication(
    builder: &mut FunctionBuilder,
    local_vars: &[Variable],
    local_domains: Option<&[LocalDomain]>,
    packed: ClValue,
    hash_result: ClValue,
    p_slot: u16,
    keyword_count_slot: u16,
    ident_count_slot: u16,
    hash_slot: u16,
    token_slot: u16,
    string_literal_ref: Option<FuncRef>,
) -> Result<(), String> {
    let consumed_mask = builder.ins().iconst(I64, 0x001f_ffff);
    let count_mask = builder.ins().iconst(I64, 0x001f_ffff);
    let consumed = builder.ins().band(packed, consumed_mask);
    let keyword_shifted = builder.ins().ushr_imm(packed, 21);
    let keyword_delta = builder.ins().band(keyword_shifted, count_mask);
    let ident_shifted = builder.ins().ushr_imm(packed, 42);
    let ident_delta = builder.ins().band(ident_shifted, count_mask);

    let p_var = local_vars
        .get(usize::from(p_slot))
        .ok_or_else(|| format!("identifier keyword p slot {p_slot} out of range"))?;
    let p_current = builder.use_var(*p_var);
    let p_domain = local_domains
        .and_then(|domains| domains.get(usize::from(p_slot)).copied())
        .unwrap_or(LocalDomain::RawF64);
    let p_current_i64 = super::domain_value_to_i64(builder, p_current, p_domain);
    let p_next_i64 = builder.ins().iadd(p_current_i64, consumed);
    let p_next = numeric_i64_to_local_domain_value(builder, p_next_i64, p_domain)?;
    builder.def_var(*p_var, p_next);

    emit_numeric_delta_slot_update(
        builder,
        local_vars,
        local_domains,
        keyword_count_slot,
        keyword_delta,
    )?;
    emit_numeric_delta_slot_update(
        builder,
        local_vars,
        local_domains,
        ident_count_slot,
        ident_delta,
    )?;

    let hash_var = local_vars
        .get(usize::from(hash_slot))
        .ok_or_else(|| format!("identifier keyword hash slot {hash_slot} out of range"))?;
    let hash_domain = local_domains
        .and_then(|domains| domains.get(usize::from(hash_slot)).copied())
        .unwrap_or(LocalDomain::RawF64);
    let hash_next = numeric_i64_to_local_domain_value(builder, hash_result, hash_domain)?;
    builder.def_var(*hash_var, hash_next);

    let token_var = local_vars
        .get(usize::from(token_slot))
        .ok_or_else(|| format!("identifier keyword token slot {token_slot} out of range"))?;
    let Some(string_literal_ref) = string_literal_ref else {
        return Err("IdentifierKeywordContinuationProduce requires string literal ref".to_string());
    };
    let empty_ptr = builder.ins().iconst(I64, 0);
    let empty_len = builder.ins().iconst(I64, 0);
    let empty_call = builder
        .ins()
        .call(string_literal_ref, &[empty_ptr, empty_len]);
    let empty_token_raw = builder.inst_results(empty_call)[0];
    let token_domain = local_domains
        .and_then(|domains| domains.get(usize::from(token_slot)).copied())
        .unwrap_or(LocalDomain::RawF64);
    let empty_token = if token_domain == LocalDomain::OwnedStringResult {
        super::domain_value_to_i64(builder, empty_token_raw, token_domain)
    } else {
        super::domain_value_to_f64(builder, empty_token_raw, token_domain)
    };
    builder.def_var(*token_var, empty_token);
    Ok(())
}

pub(super) fn emit_packed_array_write_fact_maintenance(
    builder: &mut FunctionBuilder,
    obj_addr: ClValue,
    value_f64: ClValue,
    layout: &crate::deopt::InlineIcLayout,
) {
    let m = MemFlags::trusted();
    let zero = builder.ins().iconst(I64, 0);
    let old_safe_i8 = builder.ins().load(
        cranelift_codegen::ir::types::I8,
        m,
        obj_addr,
        layout.object_array_packed_all_safe_i64_off,
    );
    let old_safe64 = builder.ins().uextend(I64, old_safe_i8);
    let old_safe = builder.ins().icmp(IntCC::NotEqual, old_safe64, zero);
    let value_i64 = builder.ins().fcvt_to_sint_sat(I64, value_f64);
    let value_roundtrip = builder.ins().fcvt_from_sint(F64, value_i64);
    let value_integer = builder
        .ins()
        .fcmp(FloatCC::Equal, value_roundtrip, value_f64);
    let safe_hi = builder.ins().iconst(I64, 9_007_199_254_740_992);
    let safe_lo = builder.ins().iconst(I64, -9_007_199_254_740_992);
    let not_too_hi = builder
        .ins()
        .icmp(IntCC::SignedLessThanOrEqual, value_i64, safe_hi);
    let not_too_lo = builder
        .ins()
        .icmp(IntCC::SignedGreaterThanOrEqual, value_i64, safe_lo);
    let in_safe_range = builder.ins().band(not_too_hi, not_too_lo);
    let value_safe = builder.ins().band(value_integer, in_safe_range);
    let new_safe_i8 = builder.ins().band(old_safe, value_safe);
    builder.ins().store(
        m,
        new_safe_i8,
        obj_addr,
        layout.object_array_packed_all_safe_i64_off,
    );
    let false_i8 = builder.ins().iconst(cranelift_codegen::ir::types::I8, 0);
    builder.ins().store(
        m,
        false_i8,
        obj_addr,
        layout.object_dense_i64_sidecar_valid_off,
    );
}

pub(super) fn emit_inline_setindex_ic(
    builder: &mut FunctionBuilder,
    receiver: ClValue,
    index_i64: ClValue,
    value_f64: ClValue,
    siref: cranelift_codegen::ir::FuncRef,
    layout: &crate::deopt::InlineIcLayout,
    allow_packed_prefix_append: bool,
) -> ClValue {
    let m = MemFlags::trusted();
    let mask = builder.ins().iconst(I64, 0x003F_FFFF);
    let id = builder.ins().band(receiver, mask);
    let hb_addr = builder
        .ins()
        .iconst(I64, crate::deopt::inline_ic_heap_base_addr() as i64);
    let heap_base = builder.ins().load(I64, m, hb_addr, 0);
    let stride = builder.ins().iconst(I64, layout.slot_stride as i64);
    let scaled = builder.ins().imul(id, stride);
    let obj0 = builder.ins().iadd(heap_base, scaled);
    let obj_addr = builder.ins().iadd_imm(obj0, layout.slot_payload_off as i64);
    let zero = builder.ins().iconst(I64, 0);

    let packed_blk = builder.create_block();
    let packed_append_chk_blk = builder.create_block();
    let packed_append_blk = builder.create_block();
    let dense_chk_blk = builder.create_block();
    let dense_tag_blk = builder.create_block();
    let dense_store_blk = builder.create_block();
    let slow_blk = builder.create_block();
    let cont_blk = builder.create_block();
    builder.append_block_param(cont_blk, I64);
    let success = builder.ins().iconst(I64, 1);

    let packed_flag = builder.ins().load(
        cranelift_codegen::ir::types::I8,
        m,
        obj_addr,
        layout.object_array_packed_off,
    );
    let packed_flag64 = builder.ins().uextend(I64, packed_flag);
    let is_packed = builder.ins().icmp(IntCC::NotEqual, packed_flag64, zero);
    let plen = builder.ins().load(
        I64,
        m,
        obj_addr,
        layout.object_dense_doubles_off + layout.vec_len_off,
    );
    let p_in_bounds = builder.ins().icmp(IntCC::UnsignedLessThan, index_i64, plen);
    let p_guard = builder.ins().band(is_packed, p_in_bounds);
    if allow_packed_prefix_append {
        builder
            .ins()
            .brif(p_guard, packed_blk, &[], packed_append_chk_blk, &[]);
    } else {
        builder
            .ins()
            .brif(p_guard, packed_blk, &[], dense_chk_blk, &[]);
    }

    builder.switch_to_block(packed_blk);
    builder.seal_block(packed_blk);
    let pdata = builder.ins().load(
        I64,
        m,
        obj_addr,
        layout.object_dense_doubles_off + layout.vec_ptr_off,
    );
    let eight = builder.ins().iconst(I64, 8);
    let p_elem_off = builder.ins().imul(index_i64, eight);
    let p_elem_addr = builder.ins().iadd(pdata, p_elem_off);
    builder.ins().store(m, value_f64, p_elem_addr, 0);

    let old_safe_i8 = builder.ins().load(
        cranelift_codegen::ir::types::I8,
        m,
        obj_addr,
        layout.object_array_packed_all_safe_i64_off,
    );
    let old_safe64 = builder.ins().uextend(I64, old_safe_i8);
    let old_safe = builder.ins().icmp(IntCC::NotEqual, old_safe64, zero);
    let value_i64 = builder.ins().fcvt_to_sint_sat(I64, value_f64);
    let value_roundtrip = builder.ins().fcvt_from_sint(F64, value_i64);
    let value_integer = builder
        .ins()
        .fcmp(FloatCC::Equal, value_roundtrip, value_f64);
    let safe_hi = builder.ins().iconst(I64, 9_007_199_254_740_992);
    let safe_lo = builder.ins().iconst(I64, -9_007_199_254_740_992);
    let not_too_hi = builder
        .ins()
        .icmp(IntCC::SignedLessThanOrEqual, value_i64, safe_hi);
    let not_too_lo = builder
        .ins()
        .icmp(IntCC::SignedGreaterThanOrEqual, value_i64, safe_lo);
    let in_safe_range = builder.ins().band(not_too_hi, not_too_lo);
    let value_safe = builder.ins().band(value_integer, in_safe_range);
    let new_safe_i8 = builder.ins().band(old_safe, value_safe);
    builder.ins().store(
        m,
        new_safe_i8,
        obj_addr,
        layout.object_array_packed_all_safe_i64_off,
    );

    let false_i8 = builder.ins().iconst(cranelift_codegen::ir::types::I8, 0);
    builder.ins().store(
        m,
        false_i8,
        obj_addr,
        layout.object_dense_i64_sidecar_valid_off,
    );
    builder.ins().jump(cont_blk, &[success]);

    if allow_packed_prefix_append {
        builder.switch_to_block(packed_append_chk_blk);
        builder.seal_block(packed_append_chk_blk);
        let p_at_append = builder.ins().icmp(IntCC::Equal, index_i64, plen);
        let pcap = builder.ins().load(
            I64,
            m,
            obj_addr,
            layout.object_dense_doubles_off + layout.vec_cap_off,
        );
        let p_has_spare_capacity = builder.ins().icmp(IntCC::UnsignedLessThan, plen, pcap);
        let p_append_guard = builder.ins().band(is_packed, p_at_append);
        let p_append_guard = builder.ins().band(p_append_guard, p_has_spare_capacity);
        builder
            .ins()
            .brif(p_append_guard, packed_append_blk, &[], dense_chk_blk, &[]);

        builder.switch_to_block(packed_append_blk);
        builder.seal_block(packed_append_blk);
        let pdata = builder.ins().load(
            I64,
            m,
            obj_addr,
            layout.object_dense_doubles_off + layout.vec_ptr_off,
        );
        let eight = builder.ins().iconst(I64, 8);
        let p_elem_off = builder.ins().imul(index_i64, eight);
        let p_elem_addr = builder.ins().iadd(pdata, p_elem_off);
        builder.ins().store(m, value_f64, p_elem_addr, 0);
        let new_plen = builder.ins().iadd_imm(plen, 1);
        builder.ins().store(
            m,
            new_plen,
            obj_addr,
            layout.object_dense_doubles_off + layout.vec_len_off,
        );
        emit_packed_array_write_fact_maintenance(builder, obj_addr, value_f64, layout);
        let false_i8 = builder.ins().iconst(cranelift_codegen::ir::types::I8, 0);
        builder.ins().store(
            m,
            false_i8,
            obj_addr,
            layout.object_dense_i64_sidecar_valid_off,
        );
        builder.ins().jump(cont_blk, &[success]);
    }

    builder.switch_to_block(dense_chk_blk);
    builder.seal_block(dense_chk_blk);
    let dense_flag = builder.ins().load(
        cranelift_codegen::ir::types::I8,
        m,
        obj_addr,
        layout.object_array_dense_off,
    );
    let dense_flag64 = builder.ins().uextend(I64, dense_flag);
    let is_dense = builder.ins().icmp(IntCC::NotEqual, dense_flag64, zero);
    let len = builder.ins().load(
        I64,
        m,
        obj_addr,
        layout.object_dense_elements_off + layout.vec_len_off,
    );
    let in_bounds = builder.ins().icmp(IntCC::UnsignedLessThan, index_i64, len);
    let d_guard = builder.ins().band(is_dense, in_bounds);
    builder
        .ins()
        .brif(d_guard, dense_tag_blk, &[], slow_blk, &[]);

    builder.switch_to_block(dense_tag_blk);
    builder.seal_block(dense_tag_blk);
    let data = builder.ins().load(
        I64,
        m,
        obj_addr,
        layout.object_dense_elements_off + layout.vec_ptr_off,
    );
    let vsize = builder.ins().iconst(I64, layout.value_size as i64);
    let elem_off = builder.ins().imul(index_i64, vsize);
    let elem_addr = builder.ins().iadd(data, elem_off);
    let tag = builder
        .ins()
        .load(cranelift_codegen::ir::types::I8, m, elem_addr, 0);
    let tag64 = builder.ins().uextend(I64, tag);
    let numtag = builder.ins().iconst(I64, layout.value_tag_number as i64);
    let is_num = builder.ins().icmp(IntCC::Equal, tag64, numtag);
    builder
        .ins()
        .brif(is_num, dense_store_blk, &[], slow_blk, &[]);

    builder.switch_to_block(dense_store_blk);
    builder.seal_block(dense_store_blk);
    builder.ins().store(
        m,
        value_f64,
        elem_addr,
        layout.value_number_payload_off as i32,
    );
    builder.ins().jump(cont_blk, &[success]);

    builder.switch_to_block(slow_blk);
    builder.seal_block(slow_blk);
    builder.ins().call(siref, &[receiver, index_i64, value_f64]);

    builder.ins().jump(cont_blk, &[success]);

    builder.switch_to_block(cont_blk);
    builder.seal_block(cont_blk);
    builder.block_params(cont_blk)[0]
}

pub(super) fn emit_inline_setprop_ic(
    builder: &mut FunctionBuilder,
    receiver: ClValue,
    prop_v: ClValue,
    value_f64: ClValue,
    site_id: crate::stub_aarch64::ICSiteId,
    spref: cranelift_codegen::ir::FuncRef,
    layout: &crate::deopt::InlineIcLayout,
) {
    let m = MemFlags::trusted();
    let mask = builder.ins().iconst(I64, 0x003F_FFFF);
    let id = builder.ins().band(receiver, mask);
    let hb_addr = builder
        .ins()
        .iconst(I64, crate::deopt::inline_ic_heap_base_addr() as i64);
    let heap_base = builder.ins().load(I64, m, hb_addr, 0);
    let stride = builder.ins().iconst(I64, layout.slot_stride as i64);
    let scaled = builder.ins().imul(id, stride);
    let obj0 = builder.ins().iadd(heap_base, scaled);
    let obj_addr = builder.ins().iadd_imm(obj0, layout.slot_payload_off as i64);
    let shape = builder
        .ins()
        .load(I64, m, obj_addr, layout.object_shape_off);
    let cs_addr = builder.ins().iconst(
        I64,
        (crate::deopt::inline_ic_shape_base_addr() + (site_id as usize) * 8) as i64,
    );
    let cached_shape = builder.ins().load(I64, m, cs_addr, 0);
    let csl_addr = builder.ins().iconst(
        I64,
        (crate::deopt::inline_ic_slot_base_addr() + (site_id as usize) * 4) as i64,
    );
    let cached_slot32 = builder
        .ins()
        .load(cranelift_codegen::ir::types::I32, m, csl_addr, 0);
    let cached_slot = builder.ins().uextend(I64, cached_slot32);
    let zero = builder.ins().iconst(I64, 0);
    let nonzero = builder.ins().icmp(IntCC::NotEqual, cached_shape, zero);
    let shape_eq = builder.ins().icmp(IntCC::Equal, shape, cached_shape);
    let guard = builder.ins().band(nonzero, shape_eq);

    let chk_blk = builder.create_block();
    let store_blk = builder.create_block();
    let slow_blk = builder.create_block();
    let cont_blk = builder.create_block();
    builder.ins().brif(guard, chk_blk, &[], slow_blk, &[]);

    builder.switch_to_block(chk_blk);
    builder.seal_block(chk_blk);
    let vals = builder.ins().load(
        I64,
        m,
        obj_addr,
        layout.object_shape_values_off + layout.vec_ptr_off,
    );
    let vsize = builder.ins().iconst(I64, layout.value_size as i64);
    let elem_off = builder.ins().imul(cached_slot, vsize);
    let elem_addr = builder.ins().iadd(vals, elem_off);
    let tag = builder
        .ins()
        .load(cranelift_codegen::ir::types::I8, m, elem_addr, 0);
    let tag64 = builder.ins().uextend(I64, tag);
    let numtag = builder.ins().iconst(I64, layout.value_tag_number as i64);
    let is_num = builder.ins().icmp(IntCC::Equal, tag64, numtag);
    builder.ins().brif(is_num, store_blk, &[], slow_blk, &[]);

    builder.switch_to_block(store_blk);
    builder.seal_block(store_blk);
    builder
        .ins()
        .store(m, value_f64, elem_addr, layout.value_number_payload_off);
    builder.ins().jump(cont_blk, &[]);

    builder.switch_to_block(slow_blk);
    builder.seal_block(slow_blk);
    let site_v = builder.ins().iconst(I64, site_id as i64);
    builder
        .ins()
        .call(spref, &[site_v, receiver, prop_v, value_f64]);
    builder.ins().jump(cont_blk, &[]);

    builder.switch_to_block(cont_blk);
    builder.seal_block(cont_blk);
}

pub(super) fn emit_inline_array_object_addr(
    builder: &mut FunctionBuilder,
    receiver_bits: ClValue,
    layout: &crate::deopt::InlineIcLayout,
) -> (ClValue, ClValue) {
    let m = MemFlags::trusted();
    let payload_mask = builder.ins().iconst(I64, 0x0000_FFFF_FFFF_FFFF_u64 as i64);
    let recv_payload = builder.ins().band(receiver_bits, payload_mask);
    let id_mask = builder.ins().iconst(I64, 0x003F_FFFF);
    let id = builder.ins().band(receiver_bits, id_mask);
    let hb_addr = builder
        .ins()
        .iconst(I64, crate::deopt::inline_ic_heap_base_addr() as i64);
    let heap_base = builder.ins().load(I64, m, hb_addr, 0);
    let stride = builder.ins().iconst(I64, layout.slot_stride as i64);
    let scaled = builder.ins().imul(id, stride);
    let obj0 = builder.ins().iadd(heap_base, scaled);
    let obj_addr = builder.ins().iadd_imm(obj0, layout.slot_payload_off as i64);
    (recv_payload, obj_addr)
}

pub(super) fn emit_inline_array_push1_packed(
    builder: &mut FunctionBuilder,
    receiver_bits: ClValue,
    value_f64: ClValue,
    push_ref: cranelift_codegen::ir::FuncRef,
    layout: &crate::deopt::InlineIcLayout,
) -> ClValue {
    let m = MemFlags::trusted();
    let (recv_payload, obj_addr) = emit_inline_array_object_addr(builder, receiver_bits, layout);
    let zero = builder.ins().iconst(I64, 0);

    let fast_blk = builder.create_block();
    let slow_blk = builder.create_block();
    let cont_blk = builder.create_block();
    builder.append_block_param(cont_blk, F64);

    let packed_flag = builder.ins().load(
        cranelift_codegen::ir::types::I8,
        m,
        obj_addr,
        layout.object_array_packed_off,
    );
    let packed_flag64 = builder.ins().uextend(I64, packed_flag);
    let is_packed = builder.ins().icmp(IntCC::NotEqual, packed_flag64, zero);
    let len = builder.ins().load(
        I64,
        m,
        obj_addr,
        layout.object_dense_doubles_off + layout.vec_len_off,
    );
    let cap = builder.ins().load(
        I64,
        m,
        obj_addr,
        layout.object_dense_doubles_off + layout.vec_cap_off,
    );
    let has_capacity = builder.ins().icmp(IntCC::UnsignedLessThan, len, cap);
    let guard = builder.ins().band(is_packed, has_capacity);
    builder.ins().brif(guard, fast_blk, &[], slow_blk, &[]);

    builder.switch_to_block(fast_blk);
    builder.seal_block(fast_blk);
    let data = builder.ins().load(
        I64,
        m,
        obj_addr,
        layout.object_dense_doubles_off + layout.vec_ptr_off,
    );
    let eight = builder.ins().iconst(I64, 8);
    let elem_off = builder.ins().imul(len, eight);
    let elem_addr = builder.ins().iadd(data, elem_off);
    builder.ins().store(m, value_f64, elem_addr, 0);
    let new_len = builder.ins().iadd_imm(len, 1);
    builder.ins().store(
        m,
        new_len,
        obj_addr,
        layout.object_dense_doubles_off + layout.vec_len_off,
    );
    let result = builder.ins().fcvt_from_uint(F64, new_len);
    builder.ins().jump(cont_blk, &[result]);

    builder.switch_to_block(slow_blk);
    builder.seal_block(slow_blk);
    let call_inst = builder.ins().call(push_ref, &[recv_payload, value_f64]);
    let fallback = builder.inst_results(call_inst)[0];
    builder.ins().jump(cont_blk, &[fallback]);

    builder.switch_to_block(cont_blk);
    builder.seal_block(cont_blk);
    builder.block_params(cont_blk)[0]
}

pub(super) fn emit_inline_array_push1_packed_from_meta(
    builder: &mut FunctionBuilder,
    receiver_bits: ClValue,
    value_f64: ClValue,
    scaled_off: ClValue,
    push_ref: cranelift_codegen::ir::FuncRef,
    layout: &crate::deopt::InlineIcLayout,
) -> ClValue {
    let m = MemFlags::trusted();
    let recv_payload = emit_object_payload_from_bits(builder, receiver_bits);
    let obj_addr = crate::stub_aarch64::emit_array_object_addr_from_scaled(builder, scaled_off);
    let zero = builder.ins().iconst(I64, 0);

    let fast_blk = builder.create_block();
    let slow_blk = builder.create_block();
    let cont_blk = builder.create_block();
    builder.append_block_param(cont_blk, F64);

    let packed_flag = builder.ins().load(
        cranelift_codegen::ir::types::I8,
        m,
        obj_addr,
        layout.object_array_packed_off,
    );
    let packed_flag64 = builder.ins().uextend(I64, packed_flag);
    let is_packed = builder.ins().icmp(IntCC::NotEqual, packed_flag64, zero);
    let len = builder.ins().load(
        I64,
        m,
        obj_addr,
        layout.object_dense_doubles_off + layout.vec_len_off,
    );
    let cap = builder.ins().load(
        I64,
        m,
        obj_addr,
        layout.object_dense_doubles_off + layout.vec_cap_off,
    );
    let has_capacity = builder.ins().icmp(IntCC::UnsignedLessThan, len, cap);
    let guard = builder.ins().band(is_packed, has_capacity);
    builder.ins().brif(guard, fast_blk, &[], slow_blk, &[]);

    builder.switch_to_block(fast_blk);
    builder.seal_block(fast_blk);
    let data = builder.ins().load(
        I64,
        m,
        obj_addr,
        layout.object_dense_doubles_off + layout.vec_ptr_off,
    );
    let eight = builder.ins().iconst(I64, 8);
    let elem_off = builder.ins().imul(len, eight);
    let elem_addr = builder.ins().iadd(data, elem_off);
    builder.ins().store(m, value_f64, elem_addr, 0);
    let new_len = builder.ins().iadd_imm(len, 1);
    builder.ins().store(
        m,
        new_len,
        obj_addr,
        layout.object_dense_doubles_off + layout.vec_len_off,
    );
    let result = builder.ins().fcvt_from_uint(F64, new_len);
    builder.ins().jump(cont_blk, &[result]);

    builder.switch_to_block(slow_blk);
    builder.seal_block(slow_blk);
    let call_inst = builder.ins().call(push_ref, &[recv_payload, value_f64]);
    let fallback = builder.inst_results(call_inst)[0];
    builder.ins().jump(cont_blk, &[fallback]);

    builder.switch_to_block(cont_blk);
    builder.seal_block(cont_blk);
    builder.block_params(cont_blk)[0]
}

pub(super) fn emit_inline_array_pop_packed(
    builder: &mut FunctionBuilder,
    receiver_bits: ClValue,
    pop_ref: cranelift_codegen::ir::FuncRef,
    layout: &crate::deopt::InlineIcLayout,
) -> ClValue {
    let m = MemFlags::trusted();
    let (recv_payload, obj_addr) = emit_inline_array_object_addr(builder, receiver_bits, layout);
    let zero = builder.ins().iconst(I64, 0);

    let fast_blk = builder.create_block();
    let slow_blk = builder.create_block();
    let cont_blk = builder.create_block();
    builder.append_block_param(cont_blk, F64);

    let packed_flag = builder.ins().load(
        cranelift_codegen::ir::types::I8,
        m,
        obj_addr,
        layout.object_array_packed_off,
    );
    let packed_flag64 = builder.ins().uextend(I64, packed_flag);
    let is_packed = builder.ins().icmp(IntCC::NotEqual, packed_flag64, zero);
    let len = builder.ins().load(
        I64,
        m,
        obj_addr,
        layout.object_dense_doubles_off + layout.vec_len_off,
    );
    let non_empty = builder.ins().icmp(IntCC::UnsignedGreaterThan, len, zero);
    let guard = builder.ins().band(is_packed, non_empty);
    builder.ins().brif(guard, fast_blk, &[], slow_blk, &[]);

    builder.switch_to_block(fast_blk);
    builder.seal_block(fast_blk);
    let new_len = builder.ins().iadd_imm(len, -1);
    let data = builder.ins().load(
        I64,
        m,
        obj_addr,
        layout.object_dense_doubles_off + layout.vec_ptr_off,
    );
    let eight = builder.ins().iconst(I64, 8);
    let elem_off = builder.ins().imul(new_len, eight);
    let elem_addr = builder.ins().iadd(data, elem_off);
    let result = builder.ins().load(F64, m, elem_addr, 0);
    builder.ins().store(
        m,
        new_len,
        obj_addr,
        layout.object_dense_doubles_off + layout.vec_len_off,
    );
    builder.ins().jump(cont_blk, &[result]);

    builder.switch_to_block(slow_blk);
    builder.seal_block(slow_blk);
    let call_inst = builder.ins().call(pop_ref, &[recv_payload]);
    let fallback = builder.inst_results(call_inst)[0];
    builder.ins().jump(cont_blk, &[fallback]);

    builder.switch_to_block(cont_blk);
    builder.seal_block(cont_blk);
    builder.block_params(cont_blk)[0]
}

pub(super) fn emit_inline_array_pop_packed_from_meta(
    builder: &mut FunctionBuilder,
    receiver_bits: ClValue,
    scaled_off: ClValue,
    pop_ref: cranelift_codegen::ir::FuncRef,
    layout: &crate::deopt::InlineIcLayout,
) -> ClValue {
    let m = MemFlags::trusted();
    let recv_payload = emit_object_payload_from_bits(builder, receiver_bits);
    let obj_addr = crate::stub_aarch64::emit_array_object_addr_from_scaled(builder, scaled_off);
    let zero = builder.ins().iconst(I64, 0);

    let fast_blk = builder.create_block();
    let slow_blk = builder.create_block();
    let cont_blk = builder.create_block();
    builder.append_block_param(cont_blk, F64);

    let packed_flag = builder.ins().load(
        cranelift_codegen::ir::types::I8,
        m,
        obj_addr,
        layout.object_array_packed_off,
    );
    let packed_flag64 = builder.ins().uextend(I64, packed_flag);
    let is_packed = builder.ins().icmp(IntCC::NotEqual, packed_flag64, zero);
    let len = builder.ins().load(
        I64,
        m,
        obj_addr,
        layout.object_dense_doubles_off + layout.vec_len_off,
    );
    let non_empty = builder.ins().icmp(IntCC::UnsignedGreaterThan, len, zero);
    let guard = builder.ins().band(is_packed, non_empty);
    builder.ins().brif(guard, fast_blk, &[], slow_blk, &[]);

    builder.switch_to_block(fast_blk);
    builder.seal_block(fast_blk);
    let new_len = builder.ins().iadd_imm(len, -1);
    let data = builder.ins().load(
        I64,
        m,
        obj_addr,
        layout.object_dense_doubles_off + layout.vec_ptr_off,
    );
    let eight = builder.ins().iconst(I64, 8);
    let elem_off = builder.ins().imul(new_len, eight);
    let elem_addr = builder.ins().iadd(data, elem_off);
    let result = builder.ins().load(F64, m, elem_addr, 0);
    builder.ins().store(
        m,
        new_len,
        obj_addr,
        layout.object_dense_doubles_off + layout.vec_len_off,
    );
    builder.ins().jump(cont_blk, &[result]);

    builder.switch_to_block(slow_blk);
    builder.seal_block(slow_blk);
    let call_inst = builder.ins().call(pop_ref, &[recv_payload]);
    let fallback = builder.inst_results(call_inst)[0];
    builder.ins().jump(cont_blk, &[fallback]);

    builder.switch_to_block(cont_blk);
    builder.seal_block(cont_blk);
    builder.block_params(cont_blk)[0]
}

pub(super) fn emit_object_payload_from_bits(
    builder: &mut FunctionBuilder,
    receiver_bits: ClValue,
) -> ClValue {
    let payload_mask = builder.ins().iconst(I64, 0xFFFF_FFFF_FFFF);
    builder.ins().band(receiver_bits, payload_mask)
}
