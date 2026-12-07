use cranelift_codegen::ir::condcodes::{FloatCC, IntCC};
use cranelift_codegen::ir::types::{F64, I32, I64, I8};
use cranelift_codegen::ir::{AbiParam, FuncRef, InstBuilder, MemFlags, Value as ClValue};
use cranelift_codegen::settings::{self, Configurable};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext, Variable};
use cranelift_jit::{JITBuilder, JITModule};
use cranelift_module::{Linkage, Module};

use super::active_emitters::{
    emit_inline_array_object_addr, emit_scanner_word_count_hash_storeback_loop,
};
use super::admission_rewrite::fresh_array_nostore_final_length_descriptor_at;
use super::compiled_fn::GeneratedCompiledFnDefaults;
use super::direct_call_continuations::direct_leaf_additive_loop_continuation_sites;
use super::direct_call_facts::{DirectCallLeaf, DirectCallLeafSpec, OsrScalarReturnContract};
use super::generated_loop_specs::{
    mandelbrot_generated_full_tail_body_spec, site119_range_membership_generated_loop_spec,
    GeneratedBoundedPredicateSpec, GeneratedNumericRecurrenceKind, GeneratedNumericRecurrenceSpec,
    MandelbrotGeneratedFullTailAbiSlots, MandelbrotGeneratedFullTailBodySpec,
};
use super::numeric_helpers::mul_mod_period_constants;
use super::object_rmw_contracts::{
    PolymorphicPeriodicStorebackLoopDescriptor, StableObjectUpvalueIndexedPropertyShapeProof,
};
use super::osr_metadata::IcSiteDescriptor;
use super::policy::{cruft_env_var, env_flag_truthy};
use super::scalar_loop_shapes::{
    packed_array_unrolled_scalar_loop_shape, packed_periodic_loop_descriptor,
    scalar_return_arg0_affine_loop_shape, scalar_return_arg0_bitwise_loop_shape,
    scalar_return_arg0_mod_div_loop_shape, scalar_return_arg0_sum_loop_shape,
    scalar_storeback_arg0_sum_loop_shape, PackedArrayUnrolledScalarLoopShape,
    PackedPeriodicLoopDescriptor, SpectralRowStoreLoopShape,
};
use super::scanner_continuations::scanner_word_charcode_count_hash_generic_slots;
use super::typed_array_classifiers::typed_array_nested_reduction_storeback_shape;
use super::LocalDomain;
use super::{
    CompiledFn, JitFn, JitFnOsr, JitFnOsrTypedArrayMetaReturn9, ParsedOp, TypedArrayKindSpec,
};

pub(super) fn emit_packed_range_membership_generated_body_or_fallback(
    builder: &mut FunctionBuilder<'_>,
    data: ClValue,
    len: ClValue,
    callee_payload: ClValue,
    code: ClValue,
    set_obj: ClValue,
    call_ref: FuncRef,
    trace: Option<(usize, u16)>,
) -> ClValue {
    if let Some((pc, callee_slot)) = trace {
        eprintln!(
            "[lejit-packed-range-membership-generated] pc={pc} callee_slot={callee_slot} lowering=generated-body-with-helper-fallback execute=true"
        );
    }
    let data_present = builder.create_block();
    let slow = builder.create_block();
    let loop_head = builder.create_block();
    let lower_check = builder.create_block();
    let upper_check = builder.create_block();
    let advance = builder.create_block();
    let true_block = builder.create_block();
    let false_block = builder.create_block();
    let cont = builder.create_block();
    builder.append_block_param(cont, F64);

    let zero_i64 = builder.ins().iconst(I64, 0);
    let has_data = builder.ins().icmp(IntCC::NotEqual, data, zero_i64);
    builder.ins().brif(has_data, data_present, &[], slow, &[]);

    builder.switch_to_block(data_present);
    builder.seal_block(data_present);
    let acc0 = builder.ins().f64const(65536.0);
    let index0 = builder.ins().iconst(I64, 0);
    builder.ins().jump(loop_head, &[acc0, index0]);

    builder.switch_to_block(loop_head);
    builder.append_block_param(loop_head, F64);
    builder.append_block_param(loop_head, I64);
    let acc = builder.block_params(loop_head)[0];
    let index = builder.block_params(loop_head)[1];
    let exhausted = builder
        .ins()
        .icmp(IntCC::UnsignedGreaterThanOrEqual, index, len);
    builder
        .ins()
        .brif(exhausted, false_block, &[], lower_check, &[acc, index]);

    builder.switch_to_block(lower_check);
    builder.append_block_param(lower_check, F64);
    builder.append_block_param(lower_check, I64);
    let acc = builder.block_params(lower_check)[0];
    let index = builder.block_params(lower_check)[1];
    let elem_size = builder.ins().iconst(I64, 8);
    let lower_offset = builder.ins().imul(index, elem_size);
    let lower_addr = builder.ins().iadd(data, lower_offset);
    let lower = builder.ins().load(F64, MemFlags::trusted(), lower_addr, 0);
    let acc_after_lower = builder.ins().fadd(acc, lower);
    let lower_exits = builder
        .ins()
        .fcmp(FloatCC::GreaterThan, acc_after_lower, code);
    builder.ins().brif(
        lower_exits,
        false_block,
        &[],
        upper_check,
        &[acc_after_lower, index],
    );

    builder.switch_to_block(upper_check);
    builder.append_block_param(upper_check, F64);
    builder.append_block_param(upper_check, I64);
    let acc = builder.block_params(upper_check)[0];
    let index = builder.block_params(upper_check)[1];
    let one_i64 = builder.ins().iconst(I64, 1);
    let upper_index = builder.ins().iadd(index, one_i64);
    let upper_oob = builder
        .ins()
        .icmp(IntCC::UnsignedGreaterThanOrEqual, upper_index, len);
    let upper_inbounds = builder.create_block();
    builder.ins().brif(
        upper_oob,
        false_block,
        &[],
        upper_inbounds,
        &[acc, upper_index],
    );

    builder.switch_to_block(upper_inbounds);
    builder.append_block_param(upper_inbounds, F64);
    builder.append_block_param(upper_inbounds, I64);
    let acc = builder.block_params(upper_inbounds)[0];
    let upper_index = builder.block_params(upper_inbounds)[1];
    let upper_offset = builder.ins().imul(upper_index, elem_size);
    let upper_addr = builder.ins().iadd(data, upper_offset);
    let upper = builder.ins().load(F64, MemFlags::trusted(), upper_addr, 0);
    let acc_after_upper = builder.ins().fadd(acc, upper);
    let upper_matches = builder
        .ins()
        .fcmp(FloatCC::GreaterThanOrEqual, acc_after_upper, code);
    builder.ins().brif(
        upper_matches,
        true_block,
        &[],
        advance,
        &[acc_after_upper, upper_index],
    );

    builder.switch_to_block(advance);
    builder.append_block_param(advance, F64);
    builder.append_block_param(advance, I64);
    let acc = builder.block_params(advance)[0];
    let upper_index = builder.block_params(advance)[1];
    let stride_minus_one = builder.ins().iconst(I64, 1);
    let next_index = builder.ins().iadd(upper_index, stride_minus_one);
    builder.ins().jump(loop_head, &[acc, next_index]);

    builder.switch_to_block(true_block);
    builder.seal_block(true_block);
    let one_f = builder.ins().f64const(1.0);
    builder.ins().jump(cont, &[one_f]);

    builder.switch_to_block(false_block);
    builder.seal_block(false_block);
    let zero_f = builder.ins().f64const(0.0);
    builder.ins().jump(cont, &[zero_f]);

    builder.switch_to_block(slow);
    builder.seal_block(slow);
    let call_inst = builder
        .ins()
        .call(call_ref, &[callee_payload, code, set_obj]);
    let fallback = builder.inst_results(call_inst)[0];
    builder.ins().jump(cont, &[fallback]);

    builder.switch_to_block(cont);
    builder.seal_block(cont);
    builder.seal_block(loop_head);
    builder.seal_block(lower_check);
    builder.seal_block(upper_check);
    builder.seal_block(upper_inbounds);
    builder.seal_block(advance);
    builder.block_params(cont)[0]
}

pub fn compile_site119_range_membership_generated_loop_consumer() -> Result<CompiledFn, String> {
    let spec = site119_range_membership_generated_loop_spec();
    let mut flag_builder = settings::builder();
    flag_builder
        .set("use_colocated_libcalls", "false")
        .map_err(|e| format!("flag: {e:?}"))?;
    flag_builder
        .set("is_pic", "false")
        .map_err(|e| format!("flag: {e:?}"))?;
    flag_builder
        .set("opt_level", "speed")
        .map_err(|e| format!("flag: {e:?}"))?;
    let isa_builder = cranelift_native::builder().map_err(|e| format!("isa builder: {e}"))?;
    let isa = isa_builder
        .finish(settings::Flags::new(flag_builder))
        .map_err(|e| format!("isa finish: {e:?}"))?;
    let jit_builder = JITBuilder::with_isa(isa, cranelift_module::default_libcall_names());
    let mut module = JITModule::new(jit_builder);
    let mut ctx = module.make_context();
    for _ in 0..9 {
        ctx.func.signature.params.push(AbiParam::new(F64));
    }
    ctx.func.signature.params.push(AbiParam::new(I64));
    ctx.func.signature.params.push(AbiParam::new(I64));
    ctx.func.signature.params.push(AbiParam::new(I64));
    ctx.func.signature.returns.push(AbiParam::new(F64));

    {
        let mut fb_ctx = FunctionBuilderContext::new();
        let mut builder = FunctionBuilder::new(&mut ctx.func, &mut fb_ctx);
        let entry = builder.create_block();
        let loop_head = builder.create_block();
        let lower_check = builder.create_block();
        let upper_check = builder.create_block();
        let advance = builder.create_block();
        let true_block = builder.create_block();
        let false_block = builder.create_block();

        builder.append_block_params_for_function_params(entry);
        builder.switch_to_block(entry);
        let params = builder.block_params(entry).to_vec();
        let code = builder
            .ins()
            .fcvt_to_sint_sat(I64, params[usize::from(spec.code_slot)]);
        let pos = builder
            .ins()
            .fcvt_to_sint_sat(I64, params[usize::from(spec.pos_slot)]);
        let index = builder
            .ins()
            .fcvt_to_uint_sat(I64, params[usize::from(spec.index_slot)]);
        let set_ptr = params[9];
        let set_len = params[10];
        builder.ins().jump(loop_head, &[pos, index]);

        builder.switch_to_block(loop_head);
        builder.append_block_param(loop_head, I64);
        builder.append_block_param(loop_head, I64);
        let pos = builder.block_params(loop_head)[0];
        let index = builder.block_params(loop_head)[1];
        let exhausted = builder
            .ins()
            .icmp(IntCC::UnsignedGreaterThanOrEqual, index, set_len);
        builder
            .ins()
            .brif(exhausted, false_block, &[], lower_check, &[pos, index]);

        builder.switch_to_block(lower_check);
        builder.append_block_param(lower_check, I64);
        builder.append_block_param(lower_check, I64);
        let pos = builder.block_params(lower_check)[0];
        let index = builder.block_params(lower_check)[1];
        let elem_size = builder.ins().iconst(I64, 8);
        let lower_offset = builder.ins().imul(index, elem_size);
        let lower_addr = builder.ins().iadd(set_ptr, lower_offset);
        let lower_f = builder.ins().load(F64, MemFlags::trusted(), lower_addr, 0);
        let lower = builder.ins().fcvt_to_sint_sat(I64, lower_f);
        let pos_after_lower = builder.ins().iadd(pos, lower);
        let lower_exits = builder
            .ins()
            .icmp(IntCC::SignedGreaterThan, pos_after_lower, code);
        builder.ins().brif(
            lower_exits,
            false_block,
            &[],
            upper_check,
            &[pos_after_lower, index],
        );

        builder.switch_to_block(upper_check);
        builder.append_block_param(upper_check, I64);
        builder.append_block_param(upper_check, I64);
        let pos = builder.block_params(upper_check)[0];
        let index = builder.block_params(upper_check)[1];
        let one = builder.ins().iconst(I64, 1);
        let upper_index = builder.ins().iadd(index, one);
        let upper_oob = builder
            .ins()
            .icmp(IntCC::UnsignedGreaterThanOrEqual, upper_index, set_len);
        let upper_inbounds = builder.create_block();
        builder.ins().brif(
            upper_oob,
            false_block,
            &[],
            upper_inbounds,
            &[pos, upper_index],
        );

        builder.switch_to_block(upper_inbounds);
        builder.append_block_param(upper_inbounds, I64);
        builder.append_block_param(upper_inbounds, I64);
        let pos = builder.block_params(upper_inbounds)[0];
        let upper_index = builder.block_params(upper_inbounds)[1];
        let upper_offset = builder.ins().imul(upper_index, elem_size);
        let upper_addr = builder.ins().iadd(set_ptr, upper_offset);
        let upper_f = builder.ins().load(F64, MemFlags::trusted(), upper_addr, 0);
        let upper = builder.ins().fcvt_to_sint_sat(I64, upper_f);
        let pos_after_upper = builder.ins().iadd(pos, upper);
        let upper_matches =
            builder
                .ins()
                .icmp(IntCC::SignedGreaterThanOrEqual, pos_after_upper, code);
        builder.ins().brif(
            upper_matches,
            true_block,
            &[],
            advance,
            &[pos_after_upper, upper_index],
        );

        builder.switch_to_block(advance);
        builder.append_block_param(advance, I64);
        builder.append_block_param(advance, I64);
        let pos = builder.block_params(advance)[0];
        let upper_index = builder.block_params(advance)[1];
        let stride_minus_one = builder
            .ins()
            .iconst(I64, spec.range_pair_stride.saturating_sub(1) as i64);
        let next_index = builder.ins().iadd(upper_index, stride_minus_one);
        builder.ins().jump(loop_head, &[pos, next_index]);

        builder.switch_to_block(true_block);
        let one_f = builder.ins().f64const(1.0);
        builder.ins().return_(&[one_f]);

        builder.switch_to_block(false_block);
        let zero_f = builder.ins().f64const(0.0);
        builder.ins().return_(&[zero_f]);

        builder.seal_block(entry);
        builder.seal_block(loop_head);
        builder.seal_block(lower_check);
        builder.seal_block(upper_check);
        builder.seal_block(upper_inbounds);
        builder.seal_block(advance);
        builder.seal_block(true_block);
        builder.seal_block(false_block);
        builder.finalize();
    }

    if let Err(errors) =
        cranelift_codegen::verifier::verify_function(&ctx.func, module.isa().flags())
    {
        let pretty =
            cranelift_codegen::print_errors::pretty_verifier_error(&ctx.func, None, errors);
        return Err(format!(
            "site119 generated range-membership verifier failed:\n{pretty}"
        ));
    }
    let id = module
        .declare_function(
            "jit_site119_range_membership_generated_loop_consumer",
            Linkage::Export,
            &ctx.func.signature,
        )
        .expect("declare site119 range-membership generated consumer");
    module
        .define_function(id, &mut ctx)
        .expect("define site119 range-membership generated consumer");
    module.clear_context(&mut ctx);
    module.finalize_definitions().expect("finalize definitions");
    let code_ptr = module.get_finalized_function(id);
    let func = unsafe {
        JitFn::ArityOsrTypedArrayMetaReturn9(std::mem::transmute::<
            *const u8,
            JitFnOsrTypedArrayMetaReturn9,
        >(code_ptr))
    };
    let leaked = Box::leak(Box::new(module));
    let live_slots: Vec<usize> = spec.live_slots().into_iter().map(usize::from).collect();
    let storeback_slots: Vec<usize> = spec
        .storeback_slots()
        .into_iter()
        .map(usize::from)
        .collect();

    Ok(CompiledFn::generated_osr_defaults(
        GeneratedCompiledFnDefaults {
            func,
            module: leaked,
            typed_i64: true,
            osr_snapshot_live_slots: live_slots.clone(),
            osr_storeback_slots: storeback_slots,
            osr_scalar_payload_slots: live_slots,
            osr_scalar_i64_payload_slots: Vec::new(),
            value_number_slots: spec.live_slots().into_iter().collect(),
            frame_array_packed_metadata_receiver_slots: vec![spec.set_slot],
            packed_read_all_safe_i64_slots: vec![spec.set_slot],
            stable_object_upvalue_indexed_property_shape_proofs: Vec::new(),
            ic_site_ids: Vec::new(),
            ic_site_descriptors: Vec::new(),
        },
    ))
}

pub fn compile_mandelbrot_scale10_generated_full_tail_consumer() -> Result<CompiledFn, String> {
    compile_mandelbrot_generated_full_tail_consumer_for_slots(
        MandelbrotGeneratedFullTailAbiSlots::NEUTRAL_TOP_LEVEL,
    )
}

pub fn compile_mandelbrot_generated_full_tail_consumer_for_slots(
    slots: MandelbrotGeneratedFullTailAbiSlots,
) -> Result<CompiledFn, String> {
    compile_generated_numeric_loop_bitpack_full_tail_consumer_for_slots(
        slots,
        mandelbrot_generated_full_tail_body_spec(),
    )
}

pub fn compile_generated_numeric_loop_bitpack_full_tail_consumer_for_slots(
    slots: MandelbrotGeneratedFullTailAbiSlots,
    body_spec: MandelbrotGeneratedFullTailBodySpec,
) -> Result<CompiledFn, String> {
    let all_slots = [
        slots.n,
        slots.sum,
        slots.y,
        slots.byte_acc,
        slots.bit_num,
        slots.x,
    ];
    if all_slots.iter().any(|slot| *slot < 0) {
        return Err("recon: mandelbrot generated full-tail negative ABI slot".to_string());
    }
    let mut sorted_slots = all_slots;
    sorted_slots.sort_unstable();
    if sorted_slots.windows(2).any(|pair| pair[0] == pair[1]) {
        return Err("recon: mandelbrot generated full-tail duplicate ABI slot".to_string());
    }
    let mut flag_builder = settings::builder();
    flag_builder
        .set("use_colocated_libcalls", "false")
        .map_err(|e| format!("flag: {e:?}"))?;
    flag_builder
        .set("is_pic", "false")
        .map_err(|e| format!("flag: {e:?}"))?;
    flag_builder
        .set("opt_level", "speed")
        .map_err(|e| format!("flag: {e:?}"))?;
    let isa_builder = cranelift_native::builder().map_err(|e| format!("isa builder: {e}"))?;
    let isa = isa_builder
        .finish(settings::Flags::new(flag_builder))
        .map_err(|e| format!("isa finish: {e:?}"))?;
    let jit_builder = JITBuilder::with_isa(isa, cranelift_module::default_libcall_names());
    let mut module = JITModule::new(jit_builder);
    let mut ctx = module.make_context();
    ctx.func.signature.params.push(AbiParam::new(I64));
    ctx.func.signature.returns.push(AbiParam::new(F64));

    {
        let mut fb_ctx = FunctionBuilderContext::new();
        let mut builder = FunctionBuilder::new(&mut ctx.func, &mut fb_ctx);
        let entry = builder.create_block();
        let y_check = builder.create_block();
        let x_check = builder.create_block();
        let pixel_entry = builder.create_block();
        let byte_group_body = builder.create_block();
        let scalar_pixel_entry = builder.create_block();
        let iter_body = builder.create_block();
        let pixel_done = builder.create_block();
        let flush_check = builder.create_block();
        let flush_body = builder.create_block();
        let next_row = builder.create_block();
        let done = builder.create_block();

        builder.append_block_params_for_function_params(entry);
        builder.append_block_param(y_check, I64);
        builder.append_block_param(y_check, F64);
        builder.append_block_param(y_check, I64);
        builder.append_block_param(y_check, I64);
        builder.append_block_param(y_check, I64);
        builder.append_block_param(x_check, I64);
        builder.append_block_param(x_check, F64);
        builder.append_block_param(x_check, I64);
        builder.append_block_param(x_check, I64);
        builder.append_block_param(x_check, I64);
        builder.append_block_param(pixel_entry, I64);
        builder.append_block_param(pixel_entry, F64);
        builder.append_block_param(pixel_entry, F64);
        builder.append_block_param(pixel_entry, I64);
        builder.append_block_param(pixel_entry, I64);
        builder.append_block_param(pixel_entry, I64);
        builder.append_block_param(pixel_entry, I64);
        builder.append_block_param(byte_group_body, I64);
        builder.append_block_param(byte_group_body, F64);
        builder.append_block_param(byte_group_body, F64);
        builder.append_block_param(byte_group_body, I64);
        builder.append_block_param(byte_group_body, I64);
        builder.append_block_param(byte_group_body, I64);
        builder.append_block_param(byte_group_body, I64);
        builder.append_block_param(scalar_pixel_entry, I64);
        builder.append_block_param(scalar_pixel_entry, F64);
        builder.append_block_param(scalar_pixel_entry, F64);
        builder.append_block_param(scalar_pixel_entry, I64);
        builder.append_block_param(scalar_pixel_entry, I64);
        builder.append_block_param(scalar_pixel_entry, I64);
        builder.append_block_param(scalar_pixel_entry, I64);
        builder.append_block_param(iter_body, F64);
        builder.append_block_param(iter_body, F64);
        builder.append_block_param(iter_body, F64);
        builder.append_block_param(iter_body, F64);
        builder.append_block_param(iter_body, F64);
        builder.append_block_param(iter_body, F64);
        builder.append_block_param(iter_body, I64);
        builder.append_block_param(pixel_done, I8);
        builder.append_block_param(flush_check, I64);
        builder.append_block_param(flush_check, F64);
        builder.append_block_param(flush_check, I64);
        builder.append_block_param(flush_check, I64);
        builder.append_block_param(flush_check, I64);
        builder.append_block_param(flush_body, I64);
        builder.append_block_param(flush_body, F64);
        builder.append_block_param(flush_body, I64);
        builder.append_block_param(flush_body, I64);
        builder.append_block_param(flush_body, I64);
        builder.append_block_param(next_row, I64);
        builder.append_block_param(next_row, F64);
        builder.append_block_param(next_row, I64);
        builder.append_block_param(next_row, I64);
        builder.append_block_param(next_row, I64);
        builder.append_block_param(done, I64);

        builder.switch_to_block(entry);
        builder.seal_block(entry);
        let arr = builder.block_params(entry)[0];
        let m = MemFlags::trusted();
        let load_slot =
            |builder: &mut FunctionBuilder, slot: i32| builder.ins().load(F64, m, arr, slot * 8);
        let n_f = load_slot(&mut builder, slots.n);
        let sum_f = load_slot(&mut builder, slots.sum);
        let y_f = load_slot(&mut builder, slots.y);
        let byte_acc_f = load_slot(&mut builder, slots.byte_acc);
        let bit_num_f = load_slot(&mut builder, slots.bit_num);
        let n = builder.ins().fcvt_to_sint_sat(I64, n_f);
        let sum = builder.ins().fcvt_to_sint_sat(I64, sum_f);
        let y = builder.ins().fcvt_to_sint_sat(I64, y_f);
        let byte_acc = builder.ins().fcvt_to_sint_sat(I64, byte_acc_f);
        let bit_num = builder.ins().fcvt_to_sint_sat(I64, bit_num_f);
        let one = builder.ins().iconst(I64, 1);
        let two = builder.ins().f64const(2.0);
        let denominator = n_f;
        let start_y = builder.ins().iadd(y, one);
        builder
            .ins()
            .jump(y_check, &[start_y, denominator, sum, byte_acc, bit_num]);

        builder.switch_to_block(y_check);
        let y = builder.block_params(y_check)[0];
        let denominator = builder.block_params(y_check)[1];
        let sum = builder.block_params(y_check)[2];
        let byte_acc = builder.block_params(y_check)[3];
        let bit_num = builder.block_params(y_check)[4];
        let y_more = builder.ins().icmp(IntCC::SignedLessThan, y, n);
        builder.ins().brif(
            y_more,
            x_check,
            &[y, denominator, sum, byte_acc, bit_num],
            done,
            &[sum],
        );

        builder.switch_to_block(x_check);
        let y = builder.block_params(x_check)[0];
        let denominator = builder.block_params(x_check)[1];
        let sum = builder.block_params(x_check)[2];
        let byte_acc = builder.block_params(x_check)[3];
        let bit_num = builder.block_params(x_check)[4];
        let zero_i = builder.ins().iconst(I64, 0);
        let y_f = builder.ins().fcvt_from_sint(F64, y);
        let one_f = builder.ins().f64const(1.0);
        let ci_doubled = builder.ins().fmul(two, y_f);
        let ci_scaled = builder.ins().fdiv(ci_doubled, denominator);
        let ci_arg = builder.ins().fsub(ci_scaled, one_f);
        builder.ins().jump(
            pixel_entry,
            &[y, denominator, ci_arg, zero_i, sum, byte_acc, bit_num],
        );

        builder.switch_to_block(pixel_entry);
        let y = builder.block_params(pixel_entry)[0];
        let denominator = builder.block_params(pixel_entry)[1];
        let ci_arg = builder.block_params(pixel_entry)[2];
        let x = builder.block_params(pixel_entry)[3];
        let sum = builder.block_params(pixel_entry)[4];
        let byte_acc = builder.block_params(pixel_entry)[5];
        let bit_num = builder.block_params(pixel_entry)[6];
        let x_more = builder.ins().icmp(IntCC::SignedLessThan, x, n);
        let group_width = builder
            .ins()
            .iconst(I64, body_spec.reduction.bit_pack_width as i64);
        let group_last_offset = builder.ins().iconst(I64, 7);
        let group_last_x = builder.ins().iadd(x, group_last_offset);
        let group_fits = builder.ins().icmp(IntCC::SignedLessThan, group_last_x, n);
        let can_group = builder.ins().band(x_more, group_fits);
        builder.ins().brif(
            can_group,
            byte_group_body,
            &[y, denominator, ci_arg, x, sum, byte_acc, bit_num],
            scalar_pixel_entry,
            &[y, denominator, ci_arg, x, sum, byte_acc, bit_num],
        );

        builder.switch_to_block(byte_group_body);
        let y = builder.block_params(byte_group_body)[0];
        let denominator = builder.block_params(byte_group_body)[1];
        let ci_arg = builder.block_params(byte_group_body)[2];
        let x = builder.block_params(byte_group_body)[3];
        let sum = builder.block_params(byte_group_body)[4];
        let one_half = builder.ins().f64const(1.5);
        let mut byte = builder.ins().iconst(I64, 0);
        for offset in 0..8 {

            let pixel = builder.ins().iadd_imm(x, offset);
            let pixel_f = builder.ins().fcvt_from_sint(F64, pixel);
            let cr_doubled = builder.ins().fmul(two, pixel_f);
            let cr_scaled = builder.ins().fdiv(cr_doubled, denominator);
            let cr_arg = builder.ins().fsub(cr_scaled, one_half);
            let inside_i = emit_generated_numeric_mandelbrot_inside_i64(
                &mut builder,
                body_spec.recurrence,
                body_spec.predicate,
                ci_arg,
                cr_arg,
            );
            byte = builder.ins().ishl(byte, one);
            byte = builder.ins().bor(byte, inside_i);
        }
        let byte_mask = builder
            .ins()
            .iconst(I64, body_spec.reduction.byte_mask as i64);
        let masked = builder.ins().band(byte, byte_mask);
        let sum_flushed = builder.ins().iadd(sum, masked);
        let next_x = builder.ins().iadd(x, group_width);
        builder.ins().jump(
            pixel_entry,
            &[y, denominator, ci_arg, next_x, sum_flushed, zero_i, zero_i],
        );

        builder.switch_to_block(scalar_pixel_entry);
        let y = builder.block_params(scalar_pixel_entry)[0];
        let denominator = builder.block_params(scalar_pixel_entry)[1];
        let ci_arg = builder.block_params(scalar_pixel_entry)[2];
        let x = builder.block_params(scalar_pixel_entry)[3];
        let sum = builder.block_params(scalar_pixel_entry)[4];
        let byte_acc = builder.block_params(scalar_pixel_entry)[5];
        let bit_num = builder.block_params(scalar_pixel_entry)[6];
        let x_more = builder.ins().icmp(IntCC::SignedLessThan, x, n);
        let x_f = builder.ins().fcvt_from_sint(F64, x);
        let one_half = builder.ins().f64const(1.5);
        let cr_doubled = builder.ins().fmul(two, x_f);
        let cr_scaled = builder.ins().fdiv(cr_doubled, denominator);
        let cr_arg = builder.ins().fsub(cr_scaled, one_half);
        let zr_arg = builder.ins().f64const(0.0);
        let zi_arg = builder.ins().f64const(0.0);
        let tr_arg = builder.ins().f64const(0.0);
        let ti_arg = builder.ins().f64const(0.0);
        builder.ins().brif(
            x_more,
            iter_body,
            &[ci_arg, cr_arg, zr_arg, zi_arg, tr_arg, ti_arg, zero_i],
            flush_check,
            &[y, denominator, sum, byte_acc, bit_num],
        );

        builder.switch_to_block(iter_body);
        let ci = builder.block_params(iter_body)[0];
        let cr = builder.block_params(iter_body)[1];
        let zr = builder.block_params(iter_body)[2];
        let zi = builder.block_params(iter_body)[3];
        let tr = builder.block_params(iter_body)[4];
        let ti = builder.block_params(iter_body)[5];
        let i = builder.block_params(iter_body)[6];
        let two = builder.ins().f64const(2.0);
        let recurrence = emit_generated_numeric_recurrence_step(
            &mut builder,
            body_spec.recurrence,
            ci,
            cr,
            zr,
            zi,
            tr,
            ti,
            two,
        );
        let i_next = builder.ins().iadd(i, one);
        let max_iter = builder
            .ins()
            .iconst(I64, body_spec.predicate.max_iter as i64);
        let under_max = builder.ins().icmp(IntCC::SignedLessThan, i_next, max_iter);
        let radius = builder.ins().fadd(recurrence.tr, recurrence.ti);
        let four = builder
            .ins()
            .f64const(body_spec.predicate.escape_radius_squared as f64);
        let inside = builder.ins().fcmp(FloatCC::LessThanOrEqual, radius, four);
        let keep_going = builder.ins().band(under_max, inside);
        builder.ins().brif(
            keep_going,
            iter_body,
            &[
                ci,
                cr,
                recurrence.zr,
                recurrence.zi,
                recurrence.tr,
                recurrence.ti,
                i_next,
            ],
            pixel_done,
            &[inside],
        );

        builder.switch_to_block(pixel_done);
        let inside = builder.block_params(pixel_done)[0];
        let inside_i = builder.ins().uextend(I64, inside);
        let shifted = builder.ins().ishl(byte_acc, one);
        let next_byte_acc = builder.ins().bor(shifted, inside_i);
        let next_bit_num = builder.ins().iadd(bit_num, one);
        let eight = builder
            .ins()
            .iconst(I64, body_spec.reduction.bit_pack_width as i64);
        let byte_full = builder.ins().icmp(IntCC::Equal, next_bit_num, eight);
        let next_x = builder.ins().iadd(x, one);
        let byte_mask = builder
            .ins()
            .iconst(I64, body_spec.reduction.byte_mask as i64);
        let masked = builder.ins().band(next_byte_acc, byte_mask);
        let sum_flushed = builder.ins().iadd(sum, masked);
        builder.ins().brif(
            byte_full,
            pixel_entry,
            &[y, denominator, ci_arg, next_x, sum_flushed, zero_i, zero_i],
            pixel_entry,
            &[
                y,
                denominator,
                ci_arg,
                next_x,
                sum,
                next_byte_acc,
                next_bit_num,
            ],
        );

        builder.switch_to_block(flush_check);
        let y = builder.block_params(flush_check)[0];
        let denominator = builder.block_params(flush_check)[1];
        let sum = builder.block_params(flush_check)[2];
        let byte_acc = builder.block_params(flush_check)[3];
        let bit_num = builder.block_params(flush_check)[4];
        let has_tail = builder.ins().icmp(IntCC::NotEqual, bit_num, zero_i);
        builder.ins().brif(
            has_tail,
            flush_body,
            &[y, denominator, sum, byte_acc, bit_num],
            next_row,
            &[y, denominator, sum, zero_i, zero_i],
        );

        builder.switch_to_block(flush_body);
        let y = builder.block_params(flush_body)[0];
        let denominator = builder.block_params(flush_body)[1];
        let sum = builder.block_params(flush_body)[2];
        let byte_acc = builder.block_params(flush_body)[3];
        let seven = builder.ins().iconst(
            I64,
            body_spec.reduction.bit_pack_width.saturating_sub(1) as i64,
        );
        let size_mod = builder.ins().band(n, seven);
        let eight = builder
            .ins()
            .iconst(I64, body_spec.reduction.bit_pack_width as i64);
        let shift = builder.ins().isub(eight, size_mod);
        let shifted_tail = builder.ins().ishl(byte_acc, shift);
        let byte_mask = builder
            .ins()
            .iconst(I64, body_spec.reduction.byte_mask as i64);
        let masked_tail = builder.ins().band(shifted_tail, byte_mask);
        let tail_sum = builder.ins().iadd(sum, masked_tail);
        builder
            .ins()
            .jump(next_row, &[y, denominator, tail_sum, zero_i, zero_i]);

        builder.switch_to_block(next_row);
        let y = builder.block_params(next_row)[0];
        let denominator = builder.block_params(next_row)[1];
        let sum = builder.block_params(next_row)[2];
        let byte_acc = builder.block_params(next_row)[3];
        let bit_num = builder.block_params(next_row)[4];
        let next_y = builder.ins().iadd(y, one);
        builder
            .ins()
            .jump(y_check, &[next_y, denominator, sum, byte_acc, bit_num]);

        builder.switch_to_block(done);
        let sum = builder.block_params(done)[0];
        let sum_f = builder.ins().fcvt_from_sint(F64, sum);
        let n_f = builder.ins().fcvt_from_sint(F64, n);
        let zero_f = builder.ins().f64const(0.0);
        builder.ins().store(m, sum_f, arr, slots.sum * 8);
        builder.ins().store(m, n_f, arr, slots.y * 8);
        builder.ins().store(m, zero_f, arr, slots.byte_acc * 8);
        builder.ins().store(m, zero_f, arr, slots.bit_num * 8);
        builder.ins().store(m, n_f, arr, slots.x * 8);
        builder.ins().return_(&[zero_f]);

        for block in [
            y_check,
            x_check,
            pixel_entry,
            byte_group_body,
            scalar_pixel_entry,
            iter_body,
            pixel_done,
            flush_check,
            flush_body,
            next_row,
            done,
        ] {
            builder.seal_block(block);
        }
        builder.finalize();
    }

    if let Err(errors) = cranelift_codegen::verify_function(&ctx.func, module.isa().flags()) {
        let pretty =
            cranelift_codegen::print_errors::pretty_verifier_error(&ctx.func, None, errors);
        panic!("generated Mandelbrot full-tail verifier failed:\n{pretty}");
    }
    if env_flag_truthy("CRUFT_LEJIT_MANDELBROT_GENERATED_FULL_TAIL_IR_SUMMARY") {
        let ir_dump = format!("{}", ctx.func.display());
        let fdiv_count = ir_dump.matches("fdiv").count();
        let fcvt_from_count = ir_dump.matches("fcvt_from_sint").count();
        let fcvt_to_count = ir_dump.matches("fcvt_to_sint_sat").count();
        let block_count = ir_dump
            .lines()
            .filter(|line| line.trim_start().starts_with("block"))
            .count();
        let block_param_count = ir_dump.matches('(').count().saturating_sub(1);
        eprintln!(
            "[mandelbrot-generated-full-tail-ir-summary] fdiv={fdiv_count} fcvt_from_sint={fcvt_from_count} fcvt_to_sint_sat={fcvt_to_count} blocks={block_count} block_param_markers={block_param_count} source_coordinate_order_preserved=true per_pixel_division_removed=false",
        );
        if env_flag_truthy("CRUFT_LEJIT_MANDELBROT_GENERATED_FULL_TAIL_DUMP_IR") {
            eprintln!(
                "=== MANDELBROT GENERATED FULL TAIL CLIF ===\n{ir_dump}\n=== END MANDELBROT GENERATED FULL TAIL CLIF ==="
            );
        }
    }
    if env_flag_truthy("CRUFT_LEJIT_MANDELBROT_GENERATED_FULL_TAIL_DUMP_ASM") {
        let mut cp = cranelift_codegen::control::ControlPlane::default();
        ctx.set_disasm(true);
        match ctx.compile(module.isa(), &mut cp) {
            Ok(compiled) => {
                if let Some(vcode) = compiled.vcode.as_ref() {
                    eprintln!(
                        "=== MANDELBROT GENERATED FULL TAIL ASM ===\n{vcode}\n=== END MANDELBROT GENERATED FULL TAIL ASM ==="
                    );
                } else {
                    eprintln!(
                        "[mandelbrot-generated-full-tail-asm] status=no-vcode next=P-LEJIT-MANDELBROT-SCALE10-GENERATED-FULL-TAIL-BLOCK-PARAM-AND-ASM-SCHEDULE-DIAGNOSTIC-2026-08-30"
                    );
                }
            }
            Err(error) => {
                eprintln!(
                    "[mandelbrot-generated-full-tail-asm] status=compile-error error={error:?} next=P-LEJIT-MANDELBROT-SCALE10-GENERATED-FULL-TAIL-BLOCK-PARAM-AND-ASM-SCHEDULE-DIAGNOSTIC-2026-08-30"
                );
            }
        }
        return Err("recon: mandelbrot generated full-tail dump-asm abort".to_string());
    }
    let id = module
        .declare_function(
            "jit_mandelbrot_generated_full_tail_consumer",
            Linkage::Export,
            &ctx.func.signature,
        )
        .expect("declare generated Mandelbrot full-tail consumer");
    module
        .define_function(id, &mut ctx)
        .expect("define generated Mandelbrot full-tail consumer");
    module.clear_context(&mut ctx);
    module.finalize_definitions().expect("finalize definitions");
    let code_ptr = module.get_finalized_function(id);
    let func = unsafe { JitFn::ArityOsr(std::mem::transmute::<*const u8, JitFnOsr>(code_ptr)) };
    let leaked = Box::leak(Box::new(module));

    Ok(CompiledFn::generated_osr_defaults(
        GeneratedCompiledFnDefaults {
            func,
            module: leaked,
            typed_i64: false,
            osr_snapshot_live_slots: slots.as_live_slots(),
            osr_storeback_slots: slots.as_storeback_slots(),
            osr_scalar_payload_slots: Vec::new(),
            osr_scalar_i64_payload_slots: Vec::new(),
            stable_object_upvalue_indexed_property_shape_proofs: Vec::new(),
            ic_site_ids: Vec::new(),
            ic_site_descriptors: Vec::new(),
            value_number_slots: Vec::new(),
            frame_array_packed_metadata_receiver_slots: Vec::new(),
            packed_read_all_safe_i64_slots: Vec::new(),
        },
    ))
}

#[derive(Clone, Copy)]
struct GeneratedNumericRecurrenceStepValues {
    zr: ClValue,
    zi: ClValue,
    tr: ClValue,
    ti: ClValue,
}

fn emit_generated_numeric_mandelbrot_inside_i64(
    builder: &mut FunctionBuilder<'_>,
    recurrence: GeneratedNumericRecurrenceSpec,
    predicate: GeneratedBoundedPredicateSpec,
    ci: ClValue,
    cr: ClValue,
) -> ClValue {
    let iter_body = builder.create_block();
    let pixel_done = builder.create_block();
    builder.append_block_param(iter_body, F64);
    builder.append_block_param(iter_body, F64);
    builder.append_block_param(iter_body, F64);
    builder.append_block_param(iter_body, F64);
    builder.append_block_param(iter_body, F64);
    builder.append_block_param(iter_body, F64);
    builder.append_block_param(iter_body, I64);
    builder.append_block_param(pixel_done, I8);

    let zero_i = builder.ins().iconst(I64, 0);
    let zero_f = builder.ins().f64const(0.0);
    builder
        .ins()
        .jump(iter_body, &[ci, cr, zero_f, zero_f, zero_f, zero_f, zero_i]);

    builder.switch_to_block(iter_body);
    let ci = builder.block_params(iter_body)[0];
    let cr = builder.block_params(iter_body)[1];
    let zr = builder.block_params(iter_body)[2];
    let zi = builder.block_params(iter_body)[3];
    let tr = builder.block_params(iter_body)[4];
    let ti = builder.block_params(iter_body)[5];
    let i = builder.block_params(iter_body)[6];
    let one = builder.ins().iconst(I64, 1);
    let two = builder.ins().f64const(2.0);
    let recurrence_step =
        emit_generated_numeric_recurrence_step(builder, recurrence, ci, cr, zr, zi, tr, ti, two);
    let i_next = builder.ins().iadd(i, one);
    let max_iter = builder.ins().iconst(I64, predicate.max_iter as i64);
    let under_max = builder.ins().icmp(IntCC::SignedLessThan, i_next, max_iter);
    let radius = builder.ins().fadd(recurrence_step.tr, recurrence_step.ti);
    let escape_radius = builder
        .ins()
        .f64const(predicate.escape_radius_squared as f64);
    let inside = builder
        .ins()
        .fcmp(FloatCC::LessThanOrEqual, radius, escape_radius);
    let keep_going = builder.ins().band(under_max, inside);
    builder.ins().brif(
        keep_going,
        iter_body,
        &[
            ci,
            cr,
            recurrence_step.zr,
            recurrence_step.zi,
            recurrence_step.tr,
            recurrence_step.ti,
            i_next,
        ],
        pixel_done,
        &[inside],
    );

    builder.switch_to_block(pixel_done);
    builder.seal_block(iter_body);
    builder.seal_block(pixel_done);
    let inside = builder.block_params(pixel_done)[0];
    builder.ins().uextend(I64, inside)
}

fn emit_generated_numeric_recurrence_step(
    builder: &mut FunctionBuilder<'_>,
    recurrence: GeneratedNumericRecurrenceSpec,
    ci: ClValue,
    cr: ClValue,
    zr: ClValue,
    zi: ClValue,
    tr: ClValue,
    ti: ClValue,
    two: ClValue,
) -> GeneratedNumericRecurrenceStepValues {
    match recurrence.kind {
        GeneratedNumericRecurrenceKind::MandelbrotEscape => {
            debug_assert_eq!(recurrence.state_lanes, 4);
            let zrzi = builder.ins().fmul(zr, zi);
            let two_zrzi = builder.ins().fmul(two, zrzi);
            let next_zi = builder.ins().fadd(two_zrzi, ci);
            let next_zr_base = builder.ins().fsub(tr, ti);
            let next_zr = builder.ins().fadd(next_zr_base, cr);
            let next_tr = builder.ins().fmul(next_zr, next_zr);
            let next_ti = builder.ins().fmul(next_zi, next_zi);
            GeneratedNumericRecurrenceStepValues {
                zr: next_zr,
                zi: next_zi,
                tr: next_tr,
                ti: next_ti,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masked_additive_leaf_storeback_emitter_writes_complete_frame_vector() {
        let mut flags = settings::builder();
        flags
            .set("use_colocated_libcalls", "false")
            .expect("configure direct-entry test ISA");
        let isa = cranelift_native::builder()
            .expect("native ISA")
            .finish(settings::Flags::new(flags))
            .expect("finish direct-entry test ISA");
        let mut module = JITModule::new(JITBuilder::with_isa(
            isa,
            cranelift_module::default_libcall_names(),
        ));
        let mut ctx = module.make_context();
        ctx.func.signature.params.push(AbiParam::new(I64));
        ctx.func.signature.returns.push(AbiParam::new(F64));
        {
            let mut fb_ctx = FunctionBuilderContext::new();
            let mut builder = FunctionBuilder::new(&mut ctx.func, &mut fb_ctx);
            let entry = builder.create_block();
            builder.append_block_params_for_function_params(entry);
            builder.switch_to_block(entry);
            builder.seal_block(entry);
            let arr = builder.block_params(entry)[0];
            let acc = builder.ins().load(F64, MemFlags::trusted(), arr, 0);
            let induction = builder.ins().load(F64, MemFlags::trusted(), arr, 8);
            emit_masked_additive_leaf_storeback_loop(
                &mut builder,
                arr,
                acc,
                induction,
                super::super::DirectLeafAdditiveLoopContinuationSite {
                    call_pc: 29,
                    callee_slot: 1,
                    addend_bits: 3.0f64.to_bits(),
                    bound: 10,
                    mask: 3,
                    accumulator_slot: 2,
                    induction_slot: 3,
                    tmp_pre_increment_slot: 4,
                    tmp_post_increment_slot: 5,
                    backedge_pc: 57,
                    backedge_target_pc: 0,
                },
            );
            let zero = builder.ins().f64const(0.0);
            builder.ins().return_(&[zero]);
            builder.finalize();
        }
        let id = module
            .declare_function(
                "masked_additive_leaf_direct_entry",
                Linkage::Export,
                &ctx.func.signature,
            )
            .expect("declare direct-entry test");
        module
            .define_function(id, &mut ctx)
            .expect("define direct-entry test");
        module.clear_context(&mut ctx);
        module
            .finalize_definitions()
            .expect("finalize direct-entry test");
        let entry: JitFnOsr = unsafe { std::mem::transmute(module.get_finalized_function(id)) };

        let mut frame = [100.0, 6.0, 0.0, 0.0];
        let result = entry(frame.as_mut_ptr());
        assert_eq!(result, 0.0);
        assert_eq!(frame, [118.0, 10.0, 9.0, 10.0]);
    }

    #[test]
    fn mandelbrot_generated_full_tail_consumer_emits_final_state() {
        let func = compile_mandelbrot_scale10_generated_full_tail_consumer()
            .expect("generated full-tail consumer should compile");
        assert!(matches!(func.func, JitFn::ArityOsr(_)));
        assert!(func.deopt_sites.is_empty());
        assert!(!func.osr_resume_mode);
        assert_eq!(func.osr_storeback_slots, vec![2, 3, 5, 6, 7]);

        let mut frame = [0.0; 14];
        frame[1] = 4000.0;
        frame[2] = 0.0;
        frame[3] = -1.0;
        frame[5] = 0.0;
        frame[6] = 0.0;
        frame[7] = 4000.0;

        assert_eq!(func.func.call_osr(frame.as_mut_ptr()), 0.0);
        assert_eq!(frame[2], 202451496.0);
        assert_eq!(frame[3], 4000.0);
        assert_eq!(frame[5], 0.0);
        assert_eq!(frame[6], 0.0);
        assert_eq!(frame[7], 4000.0);
    }

    #[test]
    fn mandelbrot_generated_full_tail_consumer_accepts_shifted_abi_slots() {
        let slots = MandelbrotGeneratedFullTailAbiSlots {
            n: 1,
            sum: 6,
            y: 7,
            byte_acc: 9,
            bit_num: 10,
            x: 11,
        };
        let func = compile_mandelbrot_generated_full_tail_consumer_for_slots(slots)
            .expect("shifted generated full-tail consumer should compile");
        assert!(matches!(func.func, JitFn::ArityOsr(_)));
        assert!(func.deopt_sites.is_empty());
        assert!(!func.osr_resume_mode);
        assert_eq!(func.osr_snapshot_live_slots, vec![1, 6, 7, 9, 10, 11]);
        assert_eq!(func.osr_storeback_slots, vec![6, 7, 9, 10, 11]);

        let mut frame = [0.0; 18];
        frame[slots.n as usize] = 4000.0;
        frame[slots.sum as usize] = 0.0;
        frame[slots.y as usize] = -1.0;
        frame[slots.byte_acc as usize] = 0.0;
        frame[slots.bit_num as usize] = 0.0;
        frame[slots.x as usize] = 4000.0;

        assert_eq!(func.func.call_osr(frame.as_mut_ptr()), 0.0);
        assert_eq!(frame[slots.sum as usize], 202451496.0);
        assert_eq!(frame[slots.y as usize], 4000.0);
        assert_eq!(frame[slots.byte_acc as usize], 0.0);
        assert_eq!(frame[slots.bit_num as usize], 0.0);
        assert_eq!(frame[slots.x as usize], 4000.0);
    }

    #[test]
    fn generated_numeric_loop_bitpack_consumer_accepts_descriptor_boundary() {
        let slots = MandelbrotGeneratedFullTailAbiSlots {
            n: 1,
            sum: 4,
            y: 5,
            byte_acc: 7,
            bit_num: 8,
            x: 9,
        };
        let body_spec = mandelbrot_generated_full_tail_body_spec();
        let func =
            compile_generated_numeric_loop_bitpack_full_tail_consumer_for_slots(slots, body_spec)
                .expect("descriptor-backed generated full-tail consumer should compile");
        assert!(matches!(func.func, JitFn::ArityOsr(_)));
        assert_eq!(func.osr_snapshot_live_slots, vec![1, 4, 5, 7, 8, 9]);
        assert_eq!(func.osr_storeback_slots, vec![4, 5, 7, 8, 9]);

        let mut frame = [0.0; 14];
        frame[slots.n as usize] = 4000.0;
        frame[slots.sum as usize] = 0.0;
        frame[slots.y as usize] = -1.0;
        frame[slots.byte_acc as usize] = 0.0;
        frame[slots.bit_num as usize] = 0.0;
        frame[slots.x as usize] = 4000.0;

        assert_eq!(func.func.call_osr(frame.as_mut_ptr()), 0.0);
        assert_eq!(frame[slots.sum as usize], 202451496.0);
        assert_eq!(frame[slots.y as usize], 4000.0);
        assert_eq!(frame[slots.byte_acc as usize], 0.0);
        assert_eq!(frame[slots.bit_num as usize], 0.0);
        assert_eq!(frame[slots.x as usize], 4000.0);
    }

    #[test]
    fn site119_generated_range_membership_emitter_matches_spec_on_valid_domain() {
        let spec = site119_range_membership_generated_loop_spec();
        let compiled = compile_site119_range_membership_generated_loop_consumer()
            .expect("site119 generated range-membership consumer compiles");
        let set = [10.0, 5.0, 20.0, 5.0];
        let payload_for = |code: f64, pos: f64, index: f64| {
            let mut payload = [0.0; 9];
            payload[usize::from(spec.code_slot)] = code;
            payload[usize::from(spec.pos_slot)] = pos;
            payload[usize::from(spec.index_slot)] = index;
            payload
        };
        let meta = (set.as_ptr() as i64, set.len() as i64, 0);

        for (code, pos, index) in [
            (12.0, 0.0, 0.0),
            (9.0, 0.0, 0.0),
            (41.0, 0.0, 0.0),
            (24.0, 0.0, 2.0),
        ] {
            let payload = payload_for(code, pos, index);
            let generated = compiled
                .func
                .call_osr_typed_array_meta_return(&payload, meta)
                .expect("site119 generated consumer uses typed-array-meta ABI");
            let expected = match spec
                .execute_raw_slice_for_test(&set, code, pos, index)
                .expect("fixture stays inside the valid generated-consumer domain")
            {
                true => 1.0,
                false => 0.0,
            };
            assert_eq!(
                generated, expected,
                "generated site119 consumer matches the semantic spec for code={code} pos={pos} index={index}"
            );
        }
    }
}

pub(super) fn emit_arg0_packed_sum_arg1_or_fallback(
    builder: &mut FunctionBuilder,
    callee_payload: ClValue,
    receiver_bits: ClValue,
    bound_f64: ClValue,
    fallback_ref: FuncRef,
    layout: &crate::deopt::InlineIcLayout,
) -> ClValue {
    let m = MemFlags::trusted();
    let (_recv_payload, obj_addr) = emit_inline_array_object_addr(builder, receiver_bits, layout);
    let zero = builder.ins().iconst(I64, 0);
    let one = builder.ins().iconst(I64, 1);

    let fast_blk = builder.create_block();
    let fallback_blk = builder.create_block();
    let loop_blk = builder.create_block();
    let body_blk = builder.create_block();
    let done_blk = builder.create_block();
    let cont_blk = builder.create_block();
    builder.append_block_param(loop_blk, F64);
    builder.append_block_param(loop_blk, I64);
    builder.append_block_param(body_blk, F64);
    builder.append_block_param(body_blk, I64);
    builder.append_block_param(done_blk, F64);
    builder.append_block_param(cont_blk, F64);

    let packed_flag = builder.ins().load(
        cranelift_codegen::ir::types::I8,
        m,
        obj_addr,
        layout.object_array_packed_off,
    );
    let packed_flag64 = builder.ins().uextend(I64, packed_flag);
    let is_packed = builder.ins().icmp(IntCC::NotEqual, packed_flag64, zero);
    let bound_i64 = builder.ins().fcvt_to_sint_sat(I64, bound_f64);
    let roundtrip = builder.ins().fcvt_from_sint(F64, bound_i64);
    let is_integral = builder.ins().fcmp(FloatCC::Equal, roundtrip, bound_f64);
    let nonnegative = builder
        .ins()
        .icmp(IntCC::SignedGreaterThanOrEqual, bound_i64, zero);
    let len = builder.ins().load(
        I64,
        m,
        obj_addr,
        layout.object_dense_doubles_off + layout.vec_len_off,
    );
    let in_len = builder
        .ins()
        .icmp(IntCC::UnsignedLessThanOrEqual, bound_i64, len);
    let guard_a = builder.ins().band(is_packed, is_integral);
    let guard_b = builder.ins().band(nonnegative, in_len);
    let guard = builder.ins().band(guard_a, guard_b);
    builder.ins().brif(guard, fast_blk, &[], fallback_blk, &[]);

    builder.switch_to_block(fast_blk);
    builder.seal_block(fast_blk);
    let data = builder.ins().load(
        I64,
        m,
        obj_addr,
        layout.object_dense_doubles_off + layout.vec_ptr_off,
    );
    let acc0 = builder.ins().f64const(0.0);
    builder.ins().jump(loop_blk, &[acc0, zero]);

    builder.switch_to_block(loop_blk);
    let acc = builder.block_params(loop_blk)[0];
    let i = builder.block_params(loop_blk)[1];
    let keep_going = builder.ins().icmp(IntCC::UnsignedLessThan, i, bound_i64);
    builder
        .ins()
        .brif(keep_going, body_blk, &[acc, i], done_blk, &[acc]);

    builder.switch_to_block(body_blk);
    let body_acc = builder.block_params(body_blk)[0];
    let body_i = builder.block_params(body_blk)[1];
    let val =
        crate::stub_aarch64::emit_packed_array_read_inbounds_from_meta(builder, body_i, data, m);
    let next_acc = builder.ins().fadd(body_acc, val);
    let next_i = builder.ins().iadd(body_i, one);
    builder.ins().jump(loop_blk, &[next_acc, next_i]);

    builder.switch_to_block(done_blk);
    builder.seal_block(done_blk);
    let done_acc = builder.block_params(done_blk)[0];
    builder.ins().jump(cont_blk, &[done_acc]);

    builder.switch_to_block(fallback_blk);
    builder.seal_block(fallback_blk);
    let call_inst = builder
        .ins()
        .call(fallback_ref, &[callee_payload, receiver_bits, bound_f64]);
    let fallback = builder.inst_results(call_inst)[0];
    builder.ins().jump(cont_blk, &[fallback]);

    builder.switch_to_block(cont_blk);
    builder.seal_block(loop_blk);
    builder.seal_block(body_blk);
    builder.seal_block(cont_blk);
    builder.block_params(cont_blk)[0]
}

pub(super) fn emit_arg0_arg1_spectral_norm_a(
    builder: &mut FunctionBuilder,
    arg0: ClValue,
    arg1: ClValue,
) -> ClValue {
    let one = builder.ins().f64const(1.0);
    let half_const = builder.ins().f64const(0.5);
    let sum = builder.ins().fadd(arg0, arg1);
    let sum_plus_one = builder.ins().fadd(sum, one);
    let product = builder.ins().fmul(sum, sum_plus_one);
    let half = builder.ins().fmul(product, half_const);
    let with_i = builder.ins().fadd(half, arg0);
    let denom = builder.ins().fadd(with_i, one);
    builder.ins().fdiv(one, denom)
}

pub(super) fn emit_arg0_arg1_affine_div(
    builder: &mut FunctionBuilder,
    arg0: ClValue,
    arg1: ClValue,
    arg0_add: f64,
    arg0_mul: f64,
    arg1_add: f64,
    arg1_mul: f64,
    denom_add: f64,
) -> ClValue {
    let arg0_add_const = builder.ins().f64const(arg0_add);
    let arg0_mul_const = builder.ins().f64const(arg0_mul);
    let arg1_add_const = builder.ins().f64const(arg1_add);
    let arg1_mul_const = builder.ins().f64const(arg1_mul);
    let denom_add_const = builder.ins().f64const(denom_add);
    let arg0_shifted = builder.ins().fadd(arg0, arg0_add_const);
    let arg0_term = builder.ins().fmul(arg0_shifted, arg0_mul_const);
    let arg1_shifted = builder.ins().fadd(arg1, arg1_add_const);
    let arg1_term = builder.ins().fmul(arg1_shifted, arg1_mul_const);
    let numerator = builder.ins().fadd(arg0_term, arg1_term);
    let denom_sum = builder.ins().fadd(arg0, arg1);
    let denom = builder.ins().fadd(denom_sum, denom_add_const);
    builder.ins().fdiv(numerator, denom)
}

pub(super) fn emit_arg0_packed_sum_const_i64_or_fallback(
    builder: &mut FunctionBuilder,
    callee_payload: ClValue,
    receiver_bits: ClValue,
    bound_i64: i64,
    receiver_slot: Option<u16>,
    published_fact: Option<(ClValue, ClValue)>,
    fallback_ref: FuncRef,
    layout: &crate::deopt::InlineIcLayout,
) -> ClValue {
    let m = MemFlags::trusted();
    if let Some((data, len)) = published_fact {
        return emit_arg0_packed_sum_const_i64_published_meta_or_fallback(
            builder,
            callee_payload,
            receiver_bits,
            bound_i64,
            data,
            len,
            fallback_ref,
        );
    }
    if let Some(receiver_slot) = receiver_slot {
        return emit_arg0_packed_sum_const_i64_published_or_fallback(
            builder,
            callee_payload,
            receiver_bits,
            bound_i64,
            receiver_slot,
            fallback_ref,
        );
    }
    let (_recv_payload, obj_addr) = emit_inline_array_object_addr(builder, receiver_bits, layout);
    let zero = builder.ins().iconst(I64, 0);
    let one = builder.ins().iconst(I64, 1);
    let bound = builder.ins().iconst(I64, bound_i64);
    let bound_f64 = builder.ins().f64const(bound_i64 as f64);

    let fast_blk = builder.create_block();
    let fallback_blk = builder.create_block();
    let loop_blk = builder.create_block();
    let body_blk = builder.create_block();
    let done_blk = builder.create_block();
    let cont_blk = builder.create_block();
    builder.append_block_param(loop_blk, F64);
    builder.append_block_param(loop_blk, I64);
    builder.append_block_param(body_blk, F64);
    builder.append_block_param(body_blk, I64);
    builder.append_block_param(done_blk, F64);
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
    let in_len = builder
        .ins()
        .icmp(IntCC::UnsignedLessThanOrEqual, bound, len);
    let nonnegative = builder
        .ins()
        .icmp(IntCC::SignedGreaterThanOrEqual, bound, zero);
    let bound_guard = builder.ins().band(nonnegative, in_len);
    let guard = builder.ins().band(is_packed, bound_guard);
    builder.ins().brif(guard, fast_blk, &[], fallback_blk, &[]);

    builder.switch_to_block(fast_blk);
    builder.seal_block(fast_blk);
    let data = builder.ins().load(
        I64,
        m,
        obj_addr,
        layout.object_dense_doubles_off + layout.vec_ptr_off,
    );
    let acc0 = builder.ins().f64const(0.0);
    builder.ins().jump(loop_blk, &[acc0, zero]);

    builder.switch_to_block(loop_blk);
    let acc = builder.block_params(loop_blk)[0];
    let i = builder.block_params(loop_blk)[1];
    let keep_going = builder.ins().icmp(IntCC::UnsignedLessThan, i, bound);
    builder
        .ins()
        .brif(keep_going, body_blk, &[acc, i], done_blk, &[acc]);

    builder.switch_to_block(body_blk);
    let body_acc = builder.block_params(body_blk)[0];
    let body_i = builder.block_params(body_blk)[1];
    let val =
        crate::stub_aarch64::emit_packed_array_read_inbounds_from_meta(builder, body_i, data, m);
    let next_acc = builder.ins().fadd(body_acc, val);
    let next_i = builder.ins().iadd(body_i, one);
    builder.ins().jump(loop_blk, &[next_acc, next_i]);

    builder.switch_to_block(done_blk);
    builder.seal_block(done_blk);
    let done_acc = builder.block_params(done_blk)[0];
    builder.ins().jump(cont_blk, &[done_acc]);

    builder.switch_to_block(fallback_blk);
    builder.seal_block(fallback_blk);
    let call_inst = builder
        .ins()
        .call(fallback_ref, &[callee_payload, receiver_bits, bound_f64]);
    let fallback = builder.inst_results(call_inst)[0];
    builder.ins().jump(cont_blk, &[fallback]);

    builder.switch_to_block(cont_blk);
    builder.seal_block(loop_blk);
    builder.seal_block(body_blk);
    builder.seal_block(cont_blk);
    builder.block_params(cont_blk)[0]
}

pub(super) fn emit_packed_leaf_dense_meta_load(
    builder: &mut FunctionBuilder,
    receiver_slot: u16,
) -> (ClValue, ClValue) {
    let m = MemFlags::trusted();
    let slot_off = i32::from(receiver_slot) * 8;

    let ptr_base = builder
        .ins()
        .iconst(I64, crate::deopt::packed_leaf_dense_ptr_base_addr() as i64);
    let len_base = builder
        .ins()
        .iconst(I64, crate::deopt::packed_leaf_dense_len_base_addr() as i64);
    let data = builder.ins().load(I64, m, ptr_base, slot_off);
    let len = builder.ins().load(I64, m, len_base, slot_off);
    (data, len)
}

fn emit_arg0_packed_sum_const_i64_published_or_fallback(
    builder: &mut FunctionBuilder,
    callee_payload: ClValue,
    receiver_bits: ClValue,
    bound_i64: i64,
    receiver_slot: u16,
    fallback_ref: FuncRef,
) -> ClValue {
    let (data, len) = emit_packed_leaf_dense_meta_load(builder, receiver_slot);
    emit_arg0_packed_sum_const_i64_published_meta_or_fallback(
        builder,
        callee_payload,
        receiver_bits,
        bound_i64,
        data,
        len,
        fallback_ref,
    )
}

fn emit_arg0_packed_sum_const_i64_published_meta_or_fallback(
    builder: &mut FunctionBuilder,
    callee_payload: ClValue,
    receiver_bits: ClValue,
    bound_i64: i64,
    data: ClValue,
    len: ClValue,
    fallback_ref: FuncRef,
) -> ClValue {
    let m = MemFlags::trusted();
    let zero = builder.ins().iconst(I64, 0);
    let one = builder.ins().iconst(I64, 1);
    let bound = builder.ins().iconst(I64, bound_i64);
    let bound_f64 = builder.ins().f64const(bound_i64 as f64);

    let fast_blk = builder.create_block();
    let fallback_blk = builder.create_block();
    let loop_blk = builder.create_block();
    let body_blk = builder.create_block();
    let done_blk = builder.create_block();
    let cont_blk = builder.create_block();
    builder.append_block_param(loop_blk, F64);
    builder.append_block_param(loop_blk, I64);
    builder.append_block_param(body_blk, F64);
    builder.append_block_param(body_blk, I64);
    builder.append_block_param(done_blk, F64);
    builder.append_block_param(cont_blk, F64);

    let has_data = builder.ins().icmp(IntCC::NotEqual, data, zero);
    let in_len = builder
        .ins()
        .icmp(IntCC::UnsignedLessThanOrEqual, bound, len);
    let guard = builder.ins().band(has_data, in_len);
    builder.ins().brif(guard, fast_blk, &[], fallback_blk, &[]);

    builder.switch_to_block(fast_blk);
    builder.seal_block(fast_blk);
    let acc0 = builder.ins().f64const(0.0);
    builder.ins().jump(loop_blk, &[acc0, zero]);

    builder.switch_to_block(loop_blk);
    let acc = builder.block_params(loop_blk)[0];
    let i = builder.block_params(loop_blk)[1];
    let keep_going = builder.ins().icmp(IntCC::UnsignedLessThan, i, bound);
    builder
        .ins()
        .brif(keep_going, body_blk, &[acc, i], done_blk, &[acc]);

    builder.switch_to_block(body_blk);
    let body_acc = builder.block_params(body_blk)[0];
    let body_i = builder.block_params(body_blk)[1];
    let val =
        crate::stub_aarch64::emit_packed_array_read_inbounds_from_meta(builder, body_i, data, m);
    let next_acc = builder.ins().fadd(body_acc, val);
    let next_i = builder.ins().iadd(body_i, one);
    builder.ins().jump(loop_blk, &[next_acc, next_i]);

    builder.switch_to_block(done_blk);
    builder.seal_block(done_blk);
    let done_acc = builder.block_params(done_blk)[0];
    builder.ins().jump(cont_blk, &[done_acc]);

    builder.switch_to_block(fallback_blk);
    builder.seal_block(fallback_blk);
    let call_inst = builder
        .ins()
        .call(fallback_ref, &[callee_payload, receiver_bits, bound_f64]);
    let fallback = builder.inst_results(call_inst)[0];
    builder.ins().jump(cont_blk, &[fallback]);

    builder.switch_to_block(cont_blk);
    builder.seal_block(loop_blk);
    builder.seal_block(body_blk);
    builder.seal_block(cont_blk);
    builder.block_params(cont_blk)[0]
}

pub(super) fn emit_positive_const_f64_mod_or_fallback_probe(
    builder: &mut FunctionBuilder,
    lhs_f64: ClValue,
    rhs_f64: ClValue,
    rhs_i32: i32,
    fallback_ref: FuncRef,
) -> ClValue {
    let fast_blk = builder.create_block();
    let slow_blk = builder.create_block();
    let cont_blk = builder.create_block();
    builder.append_block_param(cont_blk, F64);

    let lhs_i64 = builder.ins().fcvt_to_sint_sat(I64, lhs_f64);
    let lhs_roundtrip = builder.ins().fcvt_from_sint(F64, lhs_i64);
    let lhs_integer = builder.ins().fcmp(FloatCC::Equal, lhs_roundtrip, lhs_f64);
    let zero_i64 = builder.ins().iconst(I64, 0);

    let lhs_positive = builder
        .ins()
        .icmp(IntCC::SignedGreaterThan, lhs_i64, zero_i64);
    let guard = builder.ins().band(lhs_integer, lhs_positive);
    builder.ins().brif(guard, fast_blk, &[], slow_blk, &[]);

    builder.switch_to_block(fast_blk);
    builder.seal_block(fast_blk);
    let rhs_i64 = builder.ins().iconst(I64, rhs_i32 as i64);
    let rem = builder.ins().urem(lhs_i64, rhs_i64);
    let rem_f64 = builder.ins().fcvt_from_uint(F64, rem);
    builder.ins().jump(cont_blk, &[rem_f64]);

    builder.switch_to_block(slow_blk);
    builder.seal_block(slow_blk);
    let call_inst = builder.ins().call(fallback_ref, &[lhs_f64, rhs_f64]);
    let fallback = builder.inst_results(call_inst)[0];
    builder.ins().jump(cont_blk, &[fallback]);

    builder.switch_to_block(cont_blk);
    builder.seal_block(cont_blk);
    builder.block_params(cont_blk)[0]
}

pub(super) fn emit_arg0_loop_sum_mul_mod_loop(
    builder: &mut FunctionBuilder,
    bound_f64: ClValue,
    mul: i64,
    modulus: i64,
    step: i64,
) -> ClValue {
    let loop_blk = builder.create_block();
    let body_blk = builder.create_block();
    let done_blk = builder.create_block();
    builder.append_block_param(loop_blk, I64);
    builder.append_block_param(loop_blk, I64);
    builder.append_block_param(body_blk, I64);
    builder.append_block_param(body_blk, I64);
    builder.append_block_param(done_blk, F64);

    let zero = builder.ins().iconst(I64, 0);
    builder.ins().jump(loop_blk, &[zero, zero]);

    builder.switch_to_block(loop_blk);
    let acc = builder.block_params(loop_blk)[0];
    let i = builder.block_params(loop_blk)[1];
    let i_f64 = builder.ins().fcvt_from_sint(F64, i);
    let keep_going = builder.ins().fcmp(FloatCC::LessThan, i_f64, bound_f64);
    let result = builder.ins().fcvt_from_sint(F64, acc);
    builder
        .ins()
        .brif(keep_going, body_blk, &[acc, i], done_blk, &[result]);

    builder.switch_to_block(body_blk);
    let body_acc = builder.block_params(body_blk)[0];
    let body_i = builder.block_params(body_blk)[1];
    let mul_v = builder.ins().iconst(I64, mul);
    let modulus_v = builder.ins().iconst(I64, modulus);
    let product = builder.ins().imul(body_i, mul_v);
    let rem = builder.ins().urem(product, modulus_v);
    let sum = builder.ins().iadd(body_acc, rem);
    let sum32 = builder.ins().ireduce(I32, sum);
    let next_acc = builder.ins().sextend(I64, sum32);
    let step_v = builder.ins().iconst(I64, step);
    let next_i = builder.ins().iadd(body_i, step_v);
    builder.ins().jump(loop_blk, &[next_acc, next_i]);

    builder.switch_to_block(done_blk);
    builder.seal_block(loop_blk);
    builder.seal_block(body_blk);
    builder.seal_block(done_blk);
    builder.block_params(done_blk)[0]
}

pub(super) fn emit_arg0_loop_sum_mul_mod(
    builder: &mut FunctionBuilder,
    bound_f64: ClValue,
    mul: i64,
    modulus: i64,
    step: i64,
) -> ClValue {
    let Some((period, period_sum)) = mul_mod_period_constants(mul, modulus, step) else {
        return emit_arg0_loop_sum_mul_mod_loop(builder, bound_f64, mul, modulus, step);
    };

    let fast_blk = builder.create_block();
    let rem_loop_blk = builder.create_block();
    let rem_body_blk = builder.create_block();
    let fallback_blk = builder.create_block();
    let done_blk = builder.create_block();
    builder.append_block_param(rem_loop_blk, I64);
    builder.append_block_param(rem_loop_blk, I64);
    builder.append_block_param(rem_loop_blk, I64);
    builder.append_block_param(rem_body_blk, I64);
    builder.append_block_param(rem_body_blk, I64);
    builder.append_block_param(rem_body_blk, I64);
    builder.append_block_param(done_blk, F64);

    let bound_i64 = builder.ins().fcvt_to_sint_sat(I64, bound_f64);
    let bound_roundtrip = builder.ins().fcvt_from_sint(F64, bound_i64);
    let exact_integer = builder
        .ins()
        .fcmp(FloatCC::Equal, bound_roundtrip, bound_f64);
    let zero = builder.ins().iconst(I64, 0);
    let non_negative = builder
        .ins()
        .icmp(IntCC::SignedGreaterThanOrEqual, bound_i64, zero);
    let max_exact_n = builder.ins().iconst(I64, 134_217_728);
    let exact_result_range =
        builder
            .ins()
            .icmp(IntCC::SignedLessThanOrEqual, bound_i64, max_exact_n);
    let integer_and_non_negative = builder.ins().band(exact_integer, non_negative);
    let fast_ok = builder
        .ins()
        .band(integer_and_non_negative, exact_result_range);
    builder
        .ins()
        .brif(fast_ok, fast_blk, &[], fallback_blk, &[]);

    builder.switch_to_block(fast_blk);
    builder.seal_block(fast_blk);
    let period_v = builder.ins().iconst(I64, period);
    let full_cycles = builder.ins().udiv(bound_i64, period_v);
    let covered = builder.ins().imul(full_cycles, period_v);
    let rem_count = builder.ins().isub(bound_i64, covered);
    let period_sum_v = builder.ins().iconst(I64, period_sum);
    let base_sum = builder.ins().imul(full_cycles, period_sum_v);
    builder
        .ins()
        .jump(rem_loop_blk, &[base_sum, zero, rem_count]);

    builder.switch_to_block(rem_loop_blk);
    let acc = builder.block_params(rem_loop_blk)[0];
    let j = builder.block_params(rem_loop_blk)[1];
    let rem_count_param = builder.block_params(rem_loop_blk)[2];
    let keep_going = builder
        .ins()
        .icmp(IntCC::UnsignedLessThan, j, rem_count_param);
    let acc32 = builder.ins().ireduce(I32, acc);
    let acc_wrapped = builder.ins().sextend(I64, acc32);
    let result = builder.ins().fcvt_from_sint(F64, acc_wrapped);
    builder.ins().brif(
        keep_going,
        rem_body_blk,
        &[acc, j, rem_count_param],
        done_blk,
        &[result],
    );

    builder.switch_to_block(rem_body_blk);
    let body_acc = builder.block_params(rem_body_blk)[0];
    let body_j = builder.block_params(rem_body_blk)[1];
    let body_rem_count = builder.block_params(rem_body_blk)[2];
    let stride_v = builder.ins().iconst(I64, mul * step);
    let modulus_v = builder.ins().iconst(I64, modulus);
    let product = builder.ins().imul(body_j, stride_v);
    let rem = builder.ins().urem(product, modulus_v);
    let next_acc = builder.ins().iadd(body_acc, rem);
    let one = builder.ins().iconst(I64, 1);
    let next_j = builder.ins().iadd(body_j, one);
    builder
        .ins()
        .jump(rem_loop_blk, &[next_acc, next_j, body_rem_count]);

    builder.switch_to_block(fallback_blk);
    builder.seal_block(fallback_blk);
    let fallback = emit_arg0_loop_sum_mul_mod_loop(builder, bound_f64, mul, modulus, step);
    builder.ins().jump(done_blk, &[fallback]);

    builder.switch_to_block(done_blk);
    builder.seal_block(rem_loop_blk);
    builder.seal_block(rem_body_blk);
    builder.seal_block(done_blk);
    builder.block_params(done_blk)[0]
}

pub(super) fn emit_arg0_loop_sum_mul_mod_i64_loop(
    builder: &mut FunctionBuilder,
    bound_i64: ClValue,
    mul: i64,
    modulus: i64,
    step: i64,
) -> ClValue {
    let loop_blk = builder.create_block();
    let body_blk = builder.create_block();
    let done_blk = builder.create_block();
    builder.append_block_param(loop_blk, I64);
    builder.append_block_param(loop_blk, I64);
    builder.append_block_param(body_blk, I64);
    builder.append_block_param(body_blk, I64);
    builder.append_block_param(done_blk, I64);

    let zero = builder.ins().iconst(I64, 0);
    builder.ins().jump(loop_blk, &[zero, zero]);

    builder.switch_to_block(loop_blk);
    let acc = builder.block_params(loop_blk)[0];
    let i = builder.block_params(loop_blk)[1];
    let keep_going = builder.ins().icmp(IntCC::SignedLessThan, i, bound_i64);
    let acc32 = builder.ins().ireduce(I32, acc);
    let result = builder.ins().sextend(I64, acc32);
    builder
        .ins()
        .brif(keep_going, body_blk, &[acc, i], done_blk, &[result]);

    builder.switch_to_block(body_blk);
    let body_acc = builder.block_params(body_blk)[0];
    let body_i = builder.block_params(body_blk)[1];
    let mul_v = builder.ins().iconst(I64, mul);
    let modulus_v = builder.ins().iconst(I64, modulus);
    let product = builder.ins().imul(body_i, mul_v);
    let rem = builder.ins().urem(product, modulus_v);
    let sum = builder.ins().iadd(body_acc, rem);
    let sum32 = builder.ins().ireduce(I32, sum);
    let next_acc = builder.ins().sextend(I64, sum32);
    let step_v = builder.ins().iconst(I64, step);
    let next_i = builder.ins().iadd(body_i, step_v);
    builder.ins().jump(loop_blk, &[next_acc, next_i]);

    builder.switch_to_block(done_blk);
    builder.seal_block(loop_blk);
    builder.seal_block(body_blk);
    builder.seal_block(done_blk);
    builder.block_params(done_blk)[0]
}

pub(super) fn emit_arg0_loop_sum_mul_mod_i64(
    builder: &mut FunctionBuilder,
    bound_i64: ClValue,
    mul: i64,
    modulus: i64,
    step: i64,
) -> ClValue {
    let Some((period, period_sum)) = mul_mod_period_constants(mul, modulus, step) else {
        return emit_arg0_loop_sum_mul_mod_i64_loop(builder, bound_i64, mul, modulus, step);
    };

    let fast_blk = builder.create_block();
    let fallback_blk = builder.create_block();
    let rem_loop_blk = builder.create_block();
    let rem_body_blk = builder.create_block();
    let done_blk = builder.create_block();
    builder.append_block_param(rem_loop_blk, I64);
    builder.append_block_param(rem_loop_blk, I64);
    builder.append_block_param(rem_loop_blk, I64);
    builder.append_block_param(rem_body_blk, I64);
    builder.append_block_param(rem_body_blk, I64);
    builder.append_block_param(rem_body_blk, I64);
    builder.append_block_param(done_blk, I64);

    let zero = builder.ins().iconst(I64, 0);
    let non_negative = builder
        .ins()
        .icmp(IntCC::SignedGreaterThanOrEqual, bound_i64, zero);
    builder
        .ins()
        .brif(non_negative, fast_blk, &[], fallback_blk, &[]);

    builder.switch_to_block(fast_blk);
    builder.seal_block(fast_blk);
    let period_v = builder.ins().iconst(I64, period);
    let full_cycles = builder.ins().udiv(bound_i64, period_v);
    let covered = builder.ins().imul(full_cycles, period_v);
    let rem_count = builder.ins().isub(bound_i64, covered);
    let period_sum_v = builder.ins().iconst(I64, period_sum);
    let base_sum = builder.ins().imul(full_cycles, period_sum_v);
    builder
        .ins()
        .jump(rem_loop_blk, &[base_sum, zero, rem_count]);

    builder.switch_to_block(rem_loop_blk);
    let acc = builder.block_params(rem_loop_blk)[0];
    let j = builder.block_params(rem_loop_blk)[1];
    let rem_count_param = builder.block_params(rem_loop_blk)[2];
    let keep_going = builder
        .ins()
        .icmp(IntCC::UnsignedLessThan, j, rem_count_param);
    let acc32 = builder.ins().ireduce(I32, acc);
    let acc_wrapped = builder.ins().sextend(I64, acc32);
    builder.ins().brif(
        keep_going,
        rem_body_blk,
        &[acc, j, rem_count_param],
        done_blk,
        &[acc_wrapped],
    );

    builder.switch_to_block(rem_body_blk);
    let body_acc = builder.block_params(rem_body_blk)[0];
    let body_j = builder.block_params(rem_body_blk)[1];
    let body_rem_count = builder.block_params(rem_body_blk)[2];
    let stride_v = builder.ins().iconst(I64, mul * step);
    let modulus_v = builder.ins().iconst(I64, modulus);
    let product = builder.ins().imul(body_j, stride_v);
    let rem = builder.ins().urem(product, modulus_v);
    let next_acc = builder.ins().iadd(body_acc, rem);
    let one = builder.ins().iconst(I64, 1);
    let next_j = builder.ins().iadd(body_j, one);
    builder
        .ins()
        .jump(rem_loop_blk, &[next_acc, next_j, body_rem_count]);

    builder.switch_to_block(fallback_blk);
    builder.seal_block(fallback_blk);
    let fallback = emit_arg0_loop_sum_mul_mod_i64_loop(builder, bound_i64, mul, modulus, step);
    builder.ins().jump(done_blk, &[fallback]);

    builder.switch_to_block(done_blk);
    builder.seal_block(rem_loop_blk);
    builder.seal_block(rem_body_blk);
    builder.seal_block(done_blk);
    builder.block_params(done_blk)[0]
}

pub(super) fn emit_arg0_loop_sum_f64(
    builder: &mut FunctionBuilder,
    bound_f64: ClValue,
    step: i64,
) -> ClValue {
    let loop_blk = builder.create_block();
    let body_blk = builder.create_block();
    let done_blk = builder.create_block();
    builder.append_block_param(loop_blk, F64);
    builder.append_block_param(loop_blk, I64);
    builder.append_block_param(body_blk, F64);
    builder.append_block_param(body_blk, I64);
    builder.append_block_param(done_blk, F64);

    let zero_i64 = builder.ins().iconst(I64, 0);
    let zero_f64 = builder.ins().f64const(0.0);
    builder.ins().jump(loop_blk, &[zero_f64, zero_i64]);

    builder.switch_to_block(loop_blk);
    let acc = builder.block_params(loop_blk)[0];
    let i = builder.block_params(loop_blk)[1];
    let i_f64 = builder.ins().fcvt_from_sint(F64, i);
    let keep_going = builder.ins().fcmp(FloatCC::LessThan, i_f64, bound_f64);
    builder
        .ins()
        .brif(keep_going, body_blk, &[acc, i], done_blk, &[acc]);

    builder.switch_to_block(body_blk);
    let body_acc = builder.block_params(body_blk)[0];
    let body_i = builder.block_params(body_blk)[1];
    let body_i_f64 = builder.ins().fcvt_from_sint(F64, body_i);
    let next_acc = builder.ins().fadd(body_acc, body_i_f64);
    let step_v = builder.ins().iconst(I64, step);
    let next_i = builder.ins().iadd(body_i, step_v);
    builder.ins().jump(loop_blk, &[next_acc, next_i]);

    builder.switch_to_block(done_blk);
    builder.seal_block(loop_blk);
    builder.seal_block(body_blk);
    builder.seal_block(done_blk);
    builder.block_params(done_blk)[0]
}

pub(super) fn emit_arg0_recursive_dec_add_f64(
    builder: &mut FunctionBuilder,
    arg0_f64: ClValue,
    base: i64,
    add: i64,
    step: i64,
) -> ClValue {
    let loop_blk = builder.create_block();
    let body_blk = builder.create_block();
    let done_blk = builder.create_block();
    builder.append_block_param(loop_blk, F64);
    builder.append_block_param(loop_blk, F64);
    builder.append_block_param(body_blk, F64);
    builder.append_block_param(body_blk, F64);
    builder.append_block_param(done_blk, F64);

    let base_f64 = builder.ins().f64const(base as f64);
    builder.ins().jump(loop_blk, &[arg0_f64, base_f64]);

    builder.switch_to_block(loop_blk);
    let k = builder.block_params(loop_blk)[0];
    let acc = builder.block_params(loop_blk)[1];
    let zero = builder.ins().f64const(0.0);
    let keep_going = builder.ins().fcmp(FloatCC::GreaterThan, k, zero);
    builder
        .ins()
        .brif(keep_going, body_blk, &[k, acc], done_blk, &[acc]);

    builder.switch_to_block(body_blk);
    let body_k = builder.block_params(body_blk)[0];
    let body_acc = builder.block_params(body_blk)[1];
    let add_f64 = builder.ins().f64const(add as f64);
    let step_f64 = builder.ins().f64const(step as f64);
    let next_acc = builder.ins().fadd(body_acc, add_f64);
    let next_k = builder.ins().fsub(body_k, step_f64);
    builder.ins().jump(loop_blk, &[next_k, next_acc]);

    builder.switch_to_block(done_blk);
    builder.seal_block(loop_blk);
    builder.seal_block(body_blk);
    builder.seal_block(done_blk);
    builder.block_params(done_blk)[0]
}

pub(super) fn emit_arg0_loop_sum_affine_f64(
    builder: &mut FunctionBuilder,
    bound_f64: ClValue,
    mul: i64,
    add: i64,
    step: i64,
) -> ClValue {
    let loop_blk = builder.create_block();
    let body_blk = builder.create_block();
    let done_blk = builder.create_block();
    builder.append_block_param(loop_blk, F64);
    builder.append_block_param(loop_blk, I64);
    builder.append_block_param(body_blk, F64);
    builder.append_block_param(body_blk, I64);
    builder.append_block_param(done_blk, F64);

    let zero_i64 = builder.ins().iconst(I64, 0);
    let zero_f64 = builder.ins().f64const(0.0);
    builder.ins().jump(loop_blk, &[zero_f64, zero_i64]);

    builder.switch_to_block(loop_blk);
    let acc = builder.block_params(loop_blk)[0];
    let i = builder.block_params(loop_blk)[1];
    let i_f64 = builder.ins().fcvt_from_sint(F64, i);
    let keep_going = builder.ins().fcmp(FloatCC::LessThan, i_f64, bound_f64);
    builder
        .ins()
        .brif(keep_going, body_blk, &[acc, i], done_blk, &[acc]);

    builder.switch_to_block(body_blk);
    let body_acc = builder.block_params(body_blk)[0];
    let body_i = builder.block_params(body_blk)[1];
    let body_i_f64 = builder.ins().fcvt_from_sint(F64, body_i);
    let mul_f64 = builder.ins().f64const(mul as f64);
    let add_f64 = builder.ins().f64const(add as f64);
    let term = builder.ins().fmul(body_i_f64, mul_f64);
    let term = builder.ins().fadd(term, add_f64);
    let next_acc = builder.ins().fadd(body_acc, term);
    let step_v = builder.ins().iconst(I64, step);
    let next_i = builder.ins().iadd(body_i, step_v);
    builder.ins().jump(loop_blk, &[next_acc, next_i]);

    builder.switch_to_block(done_blk);
    builder.seal_block(loop_blk);
    builder.seal_block(body_blk);
    builder.seal_block(done_blk);
    builder.block_params(done_blk)[0]
}

pub(super) fn emit_arg0_loop_sum_mod_div_floor_f64(
    builder: &mut FunctionBuilder,
    bound_f64: ClValue,
    start: i64,
    modulus: i64,
    divisor: i64,
    step: i64,
) -> ClValue {
    let loop_blk = builder.create_block();
    let body_blk = builder.create_block();
    let done_blk = builder.create_block();
    builder.append_block_param(loop_blk, I64);
    builder.append_block_param(loop_blk, I64);
    builder.append_block_param(body_blk, I64);
    builder.append_block_param(body_blk, I64);
    builder.append_block_param(done_blk, F64);

    let zero = builder.ins().iconst(I64, 0);
    let start_v = builder.ins().iconst(I64, start);
    builder.ins().jump(loop_blk, &[zero, start_v]);

    builder.switch_to_block(loop_blk);
    let acc = builder.block_params(loop_blk)[0];
    let i = builder.block_params(loop_blk)[1];
    let i_f64 = builder.ins().fcvt_from_sint(F64, i);
    let keep_going = builder.ins().fcmp(FloatCC::LessThan, i_f64, bound_f64);
    let result = builder.ins().fcvt_from_sint(F64, acc);
    builder
        .ins()
        .brif(keep_going, body_blk, &[acc, i], done_blk, &[result]);

    builder.switch_to_block(body_blk);
    let body_acc = builder.block_params(body_blk)[0];
    let body_i = builder.block_params(body_blk)[1];
    let modulus_v = builder.ins().iconst(I64, modulus);
    let divisor_v = builder.ins().iconst(I64, divisor);
    let rem = builder.ins().urem(body_i, modulus_v);
    let div = builder.ins().udiv(body_i, divisor_v);
    let term = builder.ins().iadd(rem, div);
    let next_acc = builder.ins().iadd(body_acc, term);
    let step_v = builder.ins().iconst(I64, step);
    let next_i = builder.ins().iadd(body_i, step_v);
    builder.ins().jump(loop_blk, &[next_acc, next_i]);

    builder.switch_to_block(done_blk);
    builder.seal_block(loop_blk);
    builder.seal_block(body_blk);
    builder.seal_block(done_blk);
    builder.block_params(done_blk)[0]
}

pub(super) fn emit_arg0_loop_sum_f64_closed_form_or_loop(
    builder: &mut FunctionBuilder,
    bound_f64: ClValue,
    step: i64,
) -> ClValue {
    let fast_blk = builder.create_block();
    let loop_blk = builder.create_block();
    let done_blk = builder.create_block();
    builder.append_block_param(done_blk, F64);

    let bound_i64 = builder.ins().fcvt_to_sint_sat(I64, bound_f64);
    let bound_roundtrip = builder.ins().fcvt_from_sint(F64, bound_i64);
    let exact_integer = builder
        .ins()
        .fcmp(FloatCC::Equal, bound_roundtrip, bound_f64);
    let zero = builder.ins().iconst(I64, 0);
    let non_negative = builder
        .ins()
        .icmp(IntCC::SignedGreaterThanOrEqual, bound_i64, zero);
    let max_exact_n = builder.ins().iconst(I64, 134_217_728);
    let exact_result_range =
        builder
            .ins()
            .icmp(IntCC::SignedLessThanOrEqual, bound_i64, max_exact_n);
    let integer_and_non_negative = builder.ins().band(exact_integer, non_negative);
    let fast_ok = builder
        .ins()
        .band(integer_and_non_negative, exact_result_range);
    builder.ins().brif(fast_ok, fast_blk, &[], loop_blk, &[]);

    builder.switch_to_block(fast_blk);
    builder.seal_block(fast_blk);
    let one = builder.ins().iconst(I64, 1);
    let prev = builder.ins().isub(bound_i64, one);
    let product = builder.ins().imul(bound_i64, prev);
    let two = builder.ins().iconst(I64, 2);
    let half = builder.ins().sdiv(product, two);
    let result = builder.ins().fcvt_from_sint(F64, half);
    builder.ins().jump(done_blk, &[result]);

    builder.switch_to_block(loop_blk);
    builder.seal_block(loop_blk);
    let loop_result = emit_arg0_loop_sum_f64(builder, bound_f64, step);
    builder.ins().jump(done_blk, &[loop_result]);

    builder.switch_to_block(done_blk);
    builder.seal_block(done_blk);
    builder.block_params(done_blk)[0]
}

pub(super) fn emit_scalar_return_arg0_closed_form_if_ready(
    builder: &mut FunctionBuilder,
    parsed: &[(usize, ParsedOp)],
    osr_scalar_single_return_slot: Option<usize>,
    osr_scalar_payload_slots: &[usize],
    local_vars: &[Variable],
    enabled: bool,
) -> bool {
    if !enabled {
        return false;
    }
    let Some(shape) = scalar_return_arg0_sum_loop_shape(
        parsed,
        osr_scalar_single_return_slot,
        osr_scalar_payload_slots,
    ) else {
        return false;
    };
    let bound = builder.use_var(local_vars[usize::from(shape.bound_slot)]);
    let result = emit_arg0_loop_sum_f64_closed_form_or_loop(builder, bound, 1);
    builder.ins().return_(&[result]);
    true
}

#[allow(clippy::too_many_arguments)]
pub(super) fn emit_scalar_storeback_closed_form_if_ready(
    builder: &mut FunctionBuilder,
    parsed: &[(usize, ParsedOp)],
    osr_scalar_payload_slots: &[usize],
    osr_storeback_slots: &[usize],
    typed_array_kind_specs: &[TypedArrayKindSpec],
    typed_array_meta_cache: &std::collections::HashMap<u16, (ClValue, ClValue, ClValue)>,
    typed_array_direct_read: bool,
    local_vars: &[Variable],
    osr_arr_ptr_var: Option<Variable>,
    trace_shape: bool,
    trace_osr: bool,
    scalar_storeback_enabled: bool,
    typed_array_nested_storeback_enabled: bool,
) -> bool {
    if !scalar_storeback_enabled {
        return false;
    }
    if trace_shape {
        let shape = scalar_storeback_arg0_sum_loop_shape(
            parsed,
            osr_scalar_payload_slots,
            osr_storeback_slots,
        );
        let nested_typed_array_shape = typed_array_nested_reduction_storeback_shape(
            parsed,
            osr_scalar_payload_slots,
            osr_storeback_slots,
            typed_array_kind_specs,
        );
        eprintln!(
            "[sum-scalar-storeback-shape-probe] status={} parsed_len={} payload_slots={:?} storeback_slots={:?} shape={:?}",
            if shape.is_some() { "ok" } else { "ineligible" },
            parsed.len(),
            osr_scalar_payload_slots,
            osr_storeback_slots,
            shape
        );
        eprintln!(
            "[typed-array-nested-storeback-shape-probe] status={} parsed_len={} payload_slots={:?} storeback_slots={:?} shape={:?}",
            if nested_typed_array_shape.is_some() {
                "ok"
            } else {
                "ineligible"
            },
            parsed.len(),
            osr_scalar_payload_slots,
            osr_storeback_slots,
            nested_typed_array_shape
        );
    }
    if let Some(shape) =
        scalar_storeback_arg0_sum_loop_shape(parsed, osr_scalar_payload_slots, osr_storeback_slots)
    {
        let bound = builder.use_var(local_vars[usize::from(shape.bound_slot)]);
        let accumulator = builder.use_var(local_vars[usize::from(shape.accumulator_slot)]);
        let induction = builder.use_var(local_vars[usize::from(shape.induction_slot)]);
        let ap = builder.use_var(osr_arr_ptr_var.expect("scalar storeback requires out ptr"));
        emit_scalar_storeback_sum_suffix_f64_or_loop(builder, ap, bound, accumulator, induction);
        if trace_osr {
            eprintln!(
                "[sum-scalar-storeback] continuation closed form emitted bound_slot={} accumulator_slot={} induction_slot={} tmp_pre_inc_slot={} tmp_post_inc_slot={}",
                shape.bound_slot,
                shape.accumulator_slot,
                shape.induction_slot,
                shape.tmp_pre_inc_slot,
                shape.tmp_post_inc_slot
            );
        }
        let z = builder.ins().f64const(0.0);
        builder.ins().return_(&[z]);
        return true;
    }
    if let Some(shape) = direct_leaf_additive_loop_continuation_sites(parsed)
        .into_iter()
        .find(|shape| {
            osr_storeback_slots
                == [
                    usize::from(shape.accumulator_slot),
                    usize::from(shape.induction_slot),
                    usize::from(shape.tmp_pre_increment_slot),
                    usize::from(shape.tmp_post_increment_slot),
                ]
        })
    {
        let accumulator = builder.use_var(local_vars[usize::from(shape.accumulator_slot)]);
        let induction = builder.use_var(local_vars[usize::from(shape.induction_slot)]);
        let ap =
            builder.use_var(osr_arr_ptr_var.expect("additive leaf storeback requires out ptr"));
        emit_masked_additive_leaf_storeback_loop(builder, ap, accumulator, induction, shape);
        if trace_osr {
            eprintln!(
                "[masked-additive-leaf-storeback] emitted call_pc={} accumulator_slot={} induction_slot={} storeback_slots={osr_storeback_slots:?}",
                shape.call_pc, shape.accumulator_slot, shape.induction_slot,
            );
        }
        let z = builder.ins().f64const(0.0);
        builder.ins().return_(&[z]);
        return true;
    }
    if !typed_array_nested_storeback_enabled || !typed_array_direct_read {
        return false;
    }
    let Some(shape) = typed_array_nested_reduction_storeback_shape(
        parsed,
        osr_scalar_payload_slots,
        osr_storeback_slots,
        typed_array_kind_specs,
    )
    .filter(|shape| shape.accumulator_only_storeback) else {
        return false;
    };
    let receiver_slot = shape.receiver_slot;
    let expected_kind = typed_array_kind_specs
        .iter()
        .find(|spec| spec.receiver_slot == receiver_slot)
        .map(|spec| spec.kind);
    if expected_kind != Some(4) {
        if trace_osr {
            eprintln!(
                "[typed-array-nested-storeback] skipped unsupported kind receiver_slot={receiver_slot} kind={expected_kind:?}"
            );
        }
        return false;
    }
    let Some((data_ptr, len, _kind)) = typed_array_meta_cache.get(&receiver_slot).copied() else {
        if trace_osr {
            eprintln!(
                "[typed-array-nested-storeback] skipped missing metadata receiver_slot={receiver_slot}"
            );
        }
        return false;
    };
    let bound = builder.use_var(local_vars[usize::from(shape.bound_slot)]);
    let accumulator = builder.use_var(local_vars[usize::from(shape.accumulator_slot)]);
    let outer = builder.use_var(local_vars[usize::from(shape.outer_induction_slot)]);
    let ap = builder.use_var(osr_arr_ptr_var.expect("typed-array storeback requires out ptr"));
    emit_typed_array_nested_storeback_f64_loop(
        builder,
        ap,
        data_ptr,
        len,
        bound,
        accumulator,
        outer,
    );
    if trace_osr {
        eprintln!(
            "[typed-array-nested-storeback] generated f64 nested loop emitted receiver_slot={} bound_slot={} accumulator_slot={} outer_slot={} inner_slot={} storeback_slots={:?}",
            shape.receiver_slot,
            shape.bound_slot,
            shape.accumulator_slot,
            shape.outer_induction_slot,
            shape.inner_induction_slot,
            osr_storeback_slots
        );
    }
    let z = builder.ins().f64const(0.0);
    builder.ins().return_(&[z]);
    true
}

pub(super) fn emit_fresh_array_nostore_final_length_storeback_if_ready(
    builder: &mut FunctionBuilder,
    parsed: &[(usize, ParsedOp)],
    osr_scalar_payload_slots: &[usize],
    osr_storeback_slots: &[usize],
    local_vars: &[Variable],
    osr_arr_ptr_var: Option<Variable>,
    trace_osr: bool,
    enabled: bool,
) -> bool {
    if !enabled {
        return false;
    }
    let trace_candidate = trace_osr || env_flag_truthy("CRUFT_LEJIT_FRESH_ARRAY_NOSTORE_TRACE");
    let Some((branch_idx, descriptor)) = parsed.iter().enumerate().find_map(|(idx, (_, op))| {
        if matches!(op, ParsedOp::JumpIfFalse(_)) {
            fresh_array_nostore_final_length_descriptor_at(parsed, idx)
                .map(|descriptor| (idx, descriptor))
        } else {
            None
        }
    }) else {
        if trace_candidate {
            eprintln!(
                "[fresh-array-nostore-final-length-storeback] status=ineligible reason=no-descriptor parsed_len={} payload_slots={osr_scalar_payload_slots:?} storeback_slots={osr_storeback_slots:?} execute=false",
                parsed.len()
            );
            for (idx, (pc, op)) in parsed.iter().enumerate() {
                eprintln!(
                    "[fresh-array-nostore-final-length-storeback-op] idx={idx} pc={pc} op={op:?}"
                );
            }
        }
        return false;
    };
    if osr_storeback_slots != [usize::from(descriptor.induction_slot)]
        || !osr_scalar_payload_slots.contains(&usize::from(descriptor.bound_slot))
        || !osr_scalar_payload_slots.contains(&usize::from(descriptor.induction_slot))
    {
        if trace_candidate {
            eprintln!(
                "[fresh-array-nostore-final-length-storeback] status=ineligible reason=contract-mismatch branch_idx={branch_idx} receiver_slot={} induction_slot={} bound_slot={} bound_scale={} payload_slots={osr_scalar_payload_slots:?} storeback_slots={osr_storeback_slots:?} execute=false",
                descriptor.receiver_slot,
                descriptor.induction_slot,
                descriptor.bound_slot,
                descriptor.bound_scale
            );
        }
        return false;
    }
    let Some(ap_var) = osr_arr_ptr_var else {
        return false;
    };
    let bound = builder.use_var(local_vars[usize::from(descriptor.bound_slot)]);
    let final_len = if descriptor.bound_scale == 1 {
        bound
    } else {
        let scale = builder.ins().f64const(descriptor.bound_scale as f64);
        builder.ins().fmul(bound, scale)
    };
    let ap = builder.use_var(ap_var);
    builder.ins().store(MemFlags::trusted(), final_len, ap, 0);
    if trace_osr {
        eprintln!(
            "[fresh-array-nostore-final-length-storeback] branch_idx={branch_idx} receiver_slot={} induction_slot={} bound_slot={} bound_scale={} storeback_slots={osr_storeback_slots:?} execute=true next=prove-runtime-payload-consumer-parity",
            descriptor.receiver_slot,
            descriptor.induction_slot,
            descriptor.bound_slot,
            descriptor.bound_scale
        );
    }
    let z = builder.ins().f64const(0.0);
    builder.ins().return_(&[z]);
    true
}

#[allow(clippy::too_many_arguments)]
pub(super) fn emit_scanner_word_count_hash_helper_body_if_ready(
    builder: &mut FunctionBuilder,
    parsed: &[(usize, ParsedOp)],
    osr_scalar_payload_slots: &[usize],
    osr_storeback_slots: &[usize],
    mixed_local_domains: Option<&[LocalDomain]>,
    local_vars: &[Variable],
    osr_arr_ptr_var: Option<Variable>,
    owned_string_result_direct_data_ptr_ref: Option<FuncRef>,
    owned_string_result_direct_len_ref: Option<FuncRef>,
    owned_string_result_len_ref: Option<FuncRef>,
    owned_string_result_charcode_ref: Option<FuncRef>,
    trace_osr: bool,
    enabled: bool,
) -> bool {
    if !enabled {
        return false;
    }
    let Some((source_slot, cursor_slot, count_slot, hash_slot)) =
        scanner_word_charcode_count_hash_generic_slots(parsed)
    else {
        return false;
    };
    let expected_payload = [
        usize::from(source_slot),
        usize::from(count_slot),
        usize::from(hash_slot),
        usize::from(cursor_slot),
    ];
    let expected_storeback = [
        usize::from(count_slot),
        usize::from(hash_slot),
        usize::from(cursor_slot),
    ];
    let pass_carried_payload = osr_scalar_payload_slots.len() == 5
        && osr_scalar_payload_slots[0] == usize::from(source_slot)
        && osr_scalar_payload_slots[1] == usize::from(count_slot)
        && osr_scalar_payload_slots[2] == usize::from(hash_slot)
        && osr_scalar_payload_slots[4] == usize::from(cursor_slot)
        && osr_storeback_slots == [usize::from(count_slot), usize::from(hash_slot)];
    let source_is_owned = mixed_local_domains.is_some_and(|domains| {
        domains.get(usize::from(source_slot)).copied() == Some(LocalDomain::OwnedStringResult)
    });
    let exact_cursor_storeback =
        osr_scalar_payload_slots == expected_payload && osr_storeback_slots == expected_storeback;
    if !(exact_cursor_storeback || pass_carried_payload) || !source_is_owned {
        if trace_osr {
            eprintln!(
                "[scanner-word-count-hash-helper-body] skipped source_slot={source_slot} expected_payload={expected_payload:?} actual_payload={osr_scalar_payload_slots:?} expected_storeback={expected_storeback:?} actual_storeback={osr_storeback_slots:?} source_is_owned={source_is_owned} execute=false next=derive-contract-or-domain-publication"
            );
        }
        return false;
    }
    let source = builder.use_var(local_vars[usize::from(source_slot)]);
    let count = builder.use_var(local_vars[usize::from(count_slot)]);
    let hash = builder.use_var(local_vars[usize::from(hash_slot)]);
    let cursor = builder.use_var(local_vars[usize::from(cursor_slot)]);
    let ap = builder
        .use_var(osr_arr_ptr_var.expect("scanner word count/hash storeback requires out ptr"));
    let data_ref = owned_string_result_direct_data_ptr_ref.expect(
        "owned_string_result_direct_data_ptr_ref must be declared for scanner word count/hash body",
    );
    let len_ref = owned_string_result_direct_len_ref.expect(
        "owned_string_result_direct_len_ref must be declared for scanner word count/hash body",
    );
    let owned_len_ref = owned_string_result_len_ref
        .expect("owned_string_result_len_ref must be declared for scanner word count/hash body");
    let owned_charcode_ref = owned_string_result_charcode_ref.expect(
        "owned_string_result_charcode_ref must be declared for scanner word count/hash body",
    );
    emit_scanner_word_count_hash_storeback_loop(
        builder,
        source,
        count,
        hash,
        cursor,
        ap,
        exact_cursor_storeback,
        data_ref,
        len_ref,
        owned_len_ref,
        owned_charcode_ref,
    );
    if trace_osr {
        eprintln!(
            "[scanner-word-count-hash-helper-body] emitted source_slot={source_slot} count_slot={count_slot} hash_slot={hash_slot} cursor_slot={cursor_slot} storeback_slots={osr_storeback_slots:?} publish_cursor={exact_cursor_storeback} pass_carried_payload={pass_carried_payload} execute=true next=prove-node-checksum-parity-and-cost"
        );
    }
    true
}

pub(super) fn emit_affine_scalar_return_closed_form_if_ready(
    builder: &mut FunctionBuilder,
    parsed: &[(usize, ParsedOp)],
    osr_scalar_single_return_slot: Option<usize>,
    osr_scalar_payload_slots: &[usize],
    local_vars: &[Variable],
    trace_osr: bool,
    enabled: bool,
) -> bool {
    if !enabled {
        return false;
    }
    let Some(shape) = scalar_return_arg0_affine_loop_shape(
        parsed,
        osr_scalar_single_return_slot,
        osr_scalar_payload_slots,
    ) else {
        return false;
    };
    let bound = builder.use_var(local_vars[usize::from(shape.bound_slot)]);
    let accumulator = builder.use_var(local_vars[usize::from(shape.accumulator_slot)]);
    let induction = builder.use_var(local_vars[usize::from(shape.induction_slot)]);
    let result = emit_scalar_return_affine_suffix_f64_or_loop(
        builder,
        bound,
        accumulator,
        induction,
        shape.mul,
        shape.add,
    );
    if trace_osr {
        eprintln!(
            "[affine-scalar-return] continuation closed form emitted bound_slot={} accumulator_slot={} induction_slot={} mul={} add={}",
            shape.bound_slot,
            shape.accumulator_slot,
            shape.induction_slot,
            shape.mul,
            shape.add
        );
    }
    builder.ins().return_(&[result]);
    true
}

pub(super) fn emit_mod_div_scalar_return_closed_form_if_ready(
    builder: &mut FunctionBuilder,
    parsed: &[(usize, ParsedOp)],
    osr_scalar_single_return_slot: Option<usize>,
    osr_scalar_payload_slots: &[usize],
    local_vars: &[Variable],
    trace_osr: bool,
    enabled: bool,
) -> bool {
    if !enabled {
        return false;
    }
    let Some(shape) = scalar_return_arg0_mod_div_loop_shape(
        parsed,
        osr_scalar_single_return_slot,
        osr_scalar_payload_slots,
    ) else {
        return false;
    };
    let bound = builder.use_var(local_vars[usize::from(shape.bound_slot)]);
    let accumulator = builder.use_var(local_vars[usize::from(shape.accumulator_slot)]);
    let induction = builder.use_var(local_vars[usize::from(shape.induction_slot)]);
    let result = emit_scalar_return_mod_div_suffix_f64_or_loop(
        builder,
        bound,
        accumulator,
        induction,
        shape.modulus,
        shape.divisor,
    );
    if trace_osr {
        eprintln!(
            "[mod-div-scalar-return] continuation closed form emitted bound_slot={} accumulator_slot={} induction_slot={} modulus={} divisor={}",
            shape.bound_slot,
            shape.accumulator_slot,
            shape.induction_slot,
            shape.modulus,
            shape.divisor
        );
    }
    builder.ins().return_(&[result]);
    true
}

pub(super) fn emit_bitwise_scalar_return_unroll_if_ready(
    builder: &mut FunctionBuilder,
    parsed: &[(usize, ParsedOp)],
    osr_scalar_single_return_slot: Option<usize>,
    osr_scalar_payload_slots: &[usize],
    local_vars: &[Variable],
    unroll_factor: i64,
    trace_osr: bool,
    enabled: bool,
) -> bool {
    if !enabled {
        return false;
    }
    let Some(shape) = scalar_return_arg0_bitwise_loop_shape(
        parsed,
        osr_scalar_single_return_slot,
        osr_scalar_payload_slots,
    ) else {
        return false;
    };
    let bound = builder.use_var(local_vars[usize::from(shape.bound_slot)]);
    let accumulator = builder.use_var(local_vars[usize::from(shape.accumulator_slot)]);
    let induction = builder.use_var(local_vars[usize::from(shape.induction_slot)]);
    let result = emit_scalar_return_bitwise_suffix_unrolled_f64(
        builder,
        bound,
        accumulator,
        induction,
        unroll_factor,
    );
    if trace_osr {
        eprintln!(
            "[bitwise-scalar-return] continuation unrolled body emitted bound_slot={} accumulator_slot={} induction_slot={} unroll={}",
            shape.bound_slot,
            shape.accumulator_slot,
            shape.induction_slot,
            unroll_factor
        );
    }
    builder.ins().return_(&[result]);
    true
}

pub(super) fn emit_crypto_mix32_scalar_return_suffix_if_ready(
    builder: &mut FunctionBuilder,
    scalar_return_contract: Option<&OsrScalarReturnContract>,
    direct_call_leafs: &[DirectCallLeafSpec],
    local_vars: &[Variable],
    trace_osr: bool,
    enabled: bool,
) -> bool {
    if !enabled {
        return false;
    }
    if !scalar_return_contract.is_some_and(|contract| {
        contract.payload_slots == [0, 3, 4]
            && contract.i64_payload_slots == [0, 3, 4]
            && contract.return_slot == 3
    }) {
        return false;
    }
    if !direct_call_leafs
        .iter()
        .any(|spec| matches!(spec.leaf, DirectCallLeaf::Arg0CryptoHashMix32 { step: 1 }))
    {
        return false;
    }
    let bound = builder.use_var(local_vars[0]);
    let accumulator = builder.use_var(local_vars[3]);
    let induction = builder.use_var(local_vars[4]);
    let result =
        emit_crypto_hash_mix32_suffix_i64_return_f64(builder, bound, accumulator, induction, 1);
    if trace_osr {
        eprintln!(
            "[crypto-mix32-scalar-return] suffix direct leaf emitted bound_slot=0 accumulator_slot=3 induction_slot=4"
        );
    }
    builder.ins().return_(&[result]);
    true
}

pub(super) fn emit_branch_mix_scalar_return_if_ready(
    builder: &mut FunctionBuilder,
    scalar_return_contract: Option<&OsrScalarReturnContract>,
    branch_mix_exact_bytecode: bool,
    local_vars: &[Variable],
    branch_mix_suffix_enabled: bool,
    trace_osr: bool,
    enabled: bool,
) -> bool {
    if !enabled || !branch_mix_exact_bytecode {
        return false;
    }
    let Some(contract) = scalar_return_contract else {
        return false;
    };
    let bound = builder.use_var(local_vars[0]);
    let suffix = contract.payload_slots.contains(&0)
        && contract.payload_slots.contains(&3)
        && contract.payload_slots.contains(&4)
        && contract.return_slot == 3
        && branch_mix_suffix_enabled;
    let result = if suffix {
        let accumulator = builder.use_var(local_vars[3]);
        let induction = builder.use_var(local_vars[4]);
        emit_scalar_return_branch_mix_suffix_f64_or_loop(builder, bound, accumulator, induction)
    } else {
        emit_arg0_loop_branch_mix_f64(builder, bound, 1)
    };
    if trace_osr {
        eprintln!(
            "[branch-mix-scalar-return] exact branch leaf closed form emitted suffix={suffix}"
        );
    }
    builder.ins().return_(&[result]);
    true
}

#[allow(clippy::too_many_arguments)]
pub(super) fn emit_packed_array_unrolled_scalar_if_ready(
    builder: &mut FunctionBuilder,
    parsed: &[(usize, ParsedOp)],
    osr_scalar_single_return_slot: Option<usize>,
    osr_scalar_payload_slots: &[usize],
    scalar_return_contract: Option<&OsrScalarReturnContract>,
    packed_array_metadata_abi_slot_pre: Option<u16>,
    packed_read_meta_cache: &std::collections::HashMap<u16, (ClValue, ClValue)>,
    local_vars: &[Variable],
    unroll_factor: i64,
    grouped_accumulator: bool,
    trace_osr: bool,
    trace_periodic_descriptor: bool,
    periodic_closed_form_enabled: bool,
    enabled: bool,
) -> bool {
    if !enabled {
        return false;
    }
    let Some(shape) = packed_array_unrolled_scalar_loop_shape(
        parsed,
        osr_scalar_single_return_slot,
        osr_scalar_payload_slots,
        scalar_return_contract,
        packed_array_metadata_abi_slot_pre,
    ) else {
        return false;
    };
    let Some((packed_len, packed_data)) =
        packed_read_meta_cache.get(&shape.receiver_slot()).copied()
    else {
        return false;
    };
    if trace_osr {
        eprintln!(
            "[packed-array-unrolled-scalar] shape={:?} receiver_slot={} unroll={} grouped_acc={}",
            shape.kind_name(),
            shape.receiver_slot(),
            unroll_factor,
            grouped_accumulator
        );
    }
    if trace_periodic_descriptor {
        match packed_periodic_loop_descriptor(parsed, shape) {
            Some(descriptor) => {
                eprintln!("[packed-periodic-descriptor] accepted descriptor={descriptor:?}")
            }
            None => eprintln!(
                "[packed-periodic-descriptor] rejected shape={:?} receiver_slot={}",
                shape.kind_name(),
                shape.receiver_slot()
            ),
        }
    }
    let result = if periodic_closed_form_enabled {
        packed_periodic_loop_descriptor(parsed, shape)
            .and_then(|descriptor| {
                emit_packed_periodic_closed_form(
                    builder,
                    descriptor,
                    local_vars,
                    packed_len,
                    packed_data,
                )
            })
            .unwrap_or_else(|| {
                emit_packed_array_unrolled_scalar_loop(
                    builder,
                    shape,
                    local_vars,
                    packed_len,
                    packed_data,
                    unroll_factor,
                    grouped_accumulator,
                )
            })
    } else {
        emit_packed_array_unrolled_scalar_loop(
            builder,
            shape,
            local_vars,
            packed_len,
            packed_data,
            unroll_factor,
            grouped_accumulator,
        )
    };
    builder.ins().return_(&[result]);
    true
}

pub(super) fn emit_arg0_array_push_pop64(
    builder: &mut FunctionBuilder,
    bound_f64: ClValue,
) -> ClValue {
    let fast_blk = builder.create_block();
    let loop_blk = builder.create_block();
    let small_blk = builder.create_block();
    let large_blk = builder.create_block();
    let done_blk = builder.create_block();
    builder.append_block_param(done_blk, F64);

    let iter_count = builder.ins().ceil(bound_f64);
    let iter_i64 = builder.ins().fcvt_to_sint_sat(I64, iter_count);
    let iter_roundtrip = builder.ins().fcvt_from_sint(F64, iter_i64);
    let exact_integer = builder
        .ins()
        .fcmp(FloatCC::Equal, iter_roundtrip, iter_count);
    let zero = builder.ins().iconst(I64, 0);
    let non_negative = builder
        .ins()
        .icmp(IntCC::SignedGreaterThanOrEqual, iter_i64, zero);
    let max_exact_n = builder.ins().iconst(I64, 134_217_728);
    let exact_result_range =
        builder
            .ins()
            .icmp(IntCC::SignedLessThanOrEqual, iter_i64, max_exact_n);
    let integer_and_non_negative = builder.ins().band(exact_integer, non_negative);
    let fast_ok = builder
        .ins()
        .band(integer_and_non_negative, exact_result_range);
    builder.ins().brif(fast_ok, fast_blk, &[], loop_blk, &[]);

    builder.switch_to_block(fast_blk);
    builder.seal_block(fast_blk);
    let sixty_four = builder.ins().iconst(I64, 64);
    let is_small = builder
        .ins()
        .icmp(IntCC::SignedLessThanOrEqual, iter_i64, sixty_four);
    builder.ins().brif(is_small, small_blk, &[], large_blk, &[]);

    builder.switch_to_block(small_blk);
    builder.seal_block(small_blk);
    let small_result = builder.ins().fcvt_from_sint(F64, iter_i64);
    builder.ins().jump(done_blk, &[small_result]);

    builder.switch_to_block(large_blk);
    builder.seal_block(large_blk);
    let one = builder.ins().iconst(I64, 1);
    let high = builder.ins().isub(iter_i64, one);
    let count = builder.ins().isub(iter_i64, sixty_four);
    let low_plus_high = builder.ins().iadd(sixty_four, high);
    let product = builder.ins().imul(low_plus_high, count);
    let two = builder.ins().iconst(I64, 2);
    let suffix_sum = builder.ins().sdiv(product, two);
    let result_i64 = builder.ins().iadd(suffix_sum, sixty_four);
    let result = builder.ins().fcvt_from_sint(F64, result_i64);
    builder.ins().jump(done_blk, &[result]);

    builder.switch_to_block(loop_blk);
    builder.seal_block(loop_blk);
    let loop_result = emit_arg0_array_push_pop64_loop(builder, bound_f64);
    builder.ins().jump(done_blk, &[loop_result]);

    builder.switch_to_block(done_blk);
    builder.seal_block(done_blk);
    builder.block_params(done_blk)[0]
}

pub(super) fn emit_arg0_array_push_pop64_loop(
    builder: &mut FunctionBuilder,
    bound_f64: ClValue,
) -> ClValue {
    let loop_blk = builder.create_block();
    let body_blk = builder.create_block();
    let pop_blk = builder.create_block();
    let keep_blk = builder.create_block();
    let done_blk = builder.create_block();
    builder.append_block_param(loop_blk, I64);
    builder.append_block_param(loop_blk, F64);
    builder.append_block_param(loop_blk, I64);
    builder.append_block_param(body_blk, I64);
    builder.append_block_param(body_blk, F64);
    builder.append_block_param(body_blk, I64);
    builder.append_block_param(pop_blk, I64);
    builder.append_block_param(pop_blk, F64);
    builder.append_block_param(pop_blk, I64);
    builder.append_block_param(keep_blk, I64);
    builder.append_block_param(keep_blk, F64);
    builder.append_block_param(keep_blk, I64);
    builder.append_block_param(done_blk, F64);

    let zero_i64 = builder.ins().iconst(I64, 0);
    let zero_f64 = builder.ins().f64const(0.0);
    builder
        .ins()
        .jump(loop_blk, &[zero_i64, zero_f64, zero_i64]);

    builder.switch_to_block(loop_blk);
    let i = builder.block_params(loop_blk)[0];
    let acc = builder.block_params(loop_blk)[1];
    let len = builder.block_params(loop_blk)[2];
    let i_f64 = builder.ins().fcvt_from_sint(F64, i);
    let keep_going = builder.ins().fcmp(FloatCC::LessThan, i_f64, bound_f64);
    let len_f64 = builder.ins().fcvt_from_sint(F64, len);
    let final_result = builder.ins().fadd(acc, len_f64);
    builder.ins().brif(
        keep_going,
        body_blk,
        &[i, acc, len],
        done_blk,
        &[final_result],
    );

    builder.switch_to_block(body_blk);
    let body_i = builder.block_params(body_blk)[0];
    let body_acc = builder.block_params(body_blk)[1];
    let body_len = builder.block_params(body_blk)[2];
    let one = builder.ins().iconst(I64, 1);
    let pushed_len = builder.ins().iadd(body_len, one);
    let sixty_four = builder.ins().iconst(I64, 64);
    let should_pop = builder
        .ins()
        .icmp(IntCC::SignedGreaterThan, pushed_len, sixty_four);
    builder.ins().brif(
        should_pop,
        pop_blk,
        &[body_i, body_acc, pushed_len],
        keep_blk,
        &[body_i, body_acc, pushed_len],
    );

    builder.switch_to_block(pop_blk);
    let pop_i = builder.block_params(pop_blk)[0];
    let pop_acc = builder.block_params(pop_blk)[1];
    let pop_len = builder.block_params(pop_blk)[2];
    let pop_i_f64 = builder.ins().fcvt_from_sint(F64, pop_i);
    let next_acc = builder.ins().fadd(pop_acc, pop_i_f64);
    let next_len = builder.ins().isub(pop_len, one);
    let next_i = builder.ins().iadd(pop_i, one);
    builder.ins().jump(loop_blk, &[next_i, next_acc, next_len]);

    builder.switch_to_block(keep_blk);
    let keep_i = builder.block_params(keep_blk)[0];
    let keep_acc = builder.block_params(keep_blk)[1];
    let keep_len = builder.block_params(keep_blk)[2];
    let next_i = builder.ins().iadd(keep_i, one);
    builder.ins().jump(loop_blk, &[next_i, keep_acc, keep_len]);

    builder.switch_to_block(done_blk);
    builder.seal_block(loop_blk);
    builder.seal_block(body_blk);
    builder.seal_block(pop_blk);
    builder.seal_block(keep_blk);
    builder.seal_block(done_blk);
    builder.block_params(done_blk)[0]
}

pub(super) fn emit_arg0_loop_sum_mul_mod_f64(
    builder: &mut FunctionBuilder,
    bound_f64: ClValue,
    mul: i64,
    modulus: i64,
    step: i64,
) -> ClValue {
    let loop_blk = builder.create_block();
    let body_blk = builder.create_block();
    let done_blk = builder.create_block();
    builder.append_block_param(loop_blk, F64);
    builder.append_block_param(loop_blk, I64);
    builder.append_block_param(body_blk, F64);
    builder.append_block_param(body_blk, I64);
    builder.append_block_param(done_blk, F64);

    let zero_i64 = builder.ins().iconst(I64, 0);
    let zero_f64 = builder.ins().f64const(0.0);
    builder.ins().jump(loop_blk, &[zero_f64, zero_i64]);

    builder.switch_to_block(loop_blk);
    let acc = builder.block_params(loop_blk)[0];
    let i = builder.block_params(loop_blk)[1];
    let i_f64 = builder.ins().fcvt_from_sint(F64, i);
    let keep_going = builder.ins().fcmp(FloatCC::LessThan, i_f64, bound_f64);
    builder
        .ins()
        .brif(keep_going, body_blk, &[acc, i], done_blk, &[acc]);

    builder.switch_to_block(body_blk);
    let body_acc = builder.block_params(body_blk)[0];
    let body_i = builder.block_params(body_blk)[1];
    let mul_v = builder.ins().iconst(I64, mul);
    let modulus_v = builder.ins().iconst(I64, modulus);
    let product = builder.ins().imul(body_i, mul_v);
    let rem = builder.ins().urem(product, modulus_v);
    let rem_f64 = builder.ins().fcvt_from_sint(F64, rem);
    let next_acc = builder.ins().fadd(body_acc, rem_f64);
    let step_v = builder.ins().iconst(I64, step);
    let next_i = builder.ins().iadd(body_i, step_v);
    builder.ins().jump(loop_blk, &[next_acc, next_i]);

    builder.switch_to_block(done_blk);
    builder.seal_block(loop_blk);
    builder.seal_block(body_blk);
    builder.seal_block(done_blk);
    builder.block_params(done_blk)[0]
}

pub(super) fn emit_arg0_loop_return_arg0_after_sum_mul_mod(
    builder: &mut FunctionBuilder,
    bound_f64: ClValue,
    mul: i64,
    modulus: i64,
    step: i64,
) -> ClValue {
    let loop_blk = builder.create_block();
    let body_blk = builder.create_block();
    let done_blk = builder.create_block();
    builder.append_block_param(loop_blk, I64);
    builder.append_block_param(body_blk, I64);
    builder.append_block_param(done_blk, F64);

    let zero = builder.ins().iconst(I64, 0);
    builder.ins().jump(loop_blk, &[zero]);

    builder.switch_to_block(loop_blk);
    let i = builder.block_params(loop_blk)[0];
    let i_f64 = builder.ins().fcvt_from_sint(F64, i);
    let keep_going = builder.ins().fcmp(FloatCC::LessThan, i_f64, bound_f64);
    builder
        .ins()
        .brif(keep_going, body_blk, &[i], done_blk, &[bound_f64]);

    builder.switch_to_block(body_blk);
    let body_i = builder.block_params(body_blk)[0];
    let mul_v = builder.ins().iconst(I64, mul);
    let modulus_v = builder.ins().iconst(I64, modulus);
    let product = builder.ins().imul(body_i, mul_v);
    let _rem = builder.ins().urem(product, modulus_v);
    let step_v = builder.ins().iconst(I64, step);
    let next_i = builder.ins().iadd(body_i, step_v);
    builder.ins().jump(loop_blk, &[next_i]);

    builder.switch_to_block(done_blk);
    builder.seal_block(loop_blk);
    builder.seal_block(body_blk);
    builder.seal_block(done_blk);
    builder.block_params(done_blk)[0]
}

pub(super) fn emit_scalar_return_affine_suffix_f64_or_loop(
    builder: &mut FunctionBuilder,
    bound_f64: ClValue,
    accumulator_f64: ClValue,
    induction_f64: ClValue,
    mul: i64,
    add: i64,
) -> ClValue {
    let fast_blk = builder.create_block();
    let fast_calc_blk = builder.create_block();
    let fallback_loop_blk = builder.create_block();
    let fallback_body_blk = builder.create_block();
    let done_blk = builder.create_block();
    builder.append_block_param(fallback_loop_blk, F64);
    builder.append_block_param(fallback_loop_blk, F64);
    builder.append_block_param(fallback_body_blk, F64);
    builder.append_block_param(fallback_body_blk, F64);
    builder.append_block_param(done_blk, F64);

    let iter_limit_f64 = builder.ins().ceil(bound_f64);
    let iter_limit = builder.ins().fcvt_to_sint_sat(I64, iter_limit_f64);
    let iter_roundtrip = builder.ins().fcvt_from_sint(F64, iter_limit);
    let exact_integer_limit = builder
        .ins()
        .fcmp(FloatCC::Equal, iter_roundtrip, iter_limit_f64);
    let induction_i64 = builder.ins().fcvt_to_sint_sat(I64, induction_f64);
    let induction_roundtrip = builder.ins().fcvt_from_sint(F64, induction_i64);
    let exact_induction = builder
        .ins()
        .fcmp(FloatCC::Equal, induction_roundtrip, induction_f64);
    let accumulator_i64 = builder.ins().fcvt_to_sint_sat(I64, accumulator_f64);
    let accumulator_roundtrip = builder.ins().fcvt_from_sint(F64, accumulator_i64);
    let exact_accumulator =
        builder
            .ins()
            .fcmp(FloatCC::Equal, accumulator_roundtrip, accumulator_f64);
    let zero = builder.ins().iconst(I64, 0);
    let induction_non_negative =
        builder
            .ins()
            .icmp(IntCC::SignedGreaterThanOrEqual, induction_i64, zero);
    let max_exact_limit = builder.ins().iconst(I64, 134_217_728);
    let exact_result_range =
        builder
            .ins()
            .icmp(IntCC::SignedLessThanOrEqual, iter_limit, max_exact_limit);
    let fast_guard = builder.ins().band(exact_integer_limit, exact_induction);
    let fast_guard = builder.ins().band(fast_guard, exact_accumulator);
    let fast_guard = builder.ins().band(fast_guard, induction_non_negative);
    let fast_guard = builder.ins().band(fast_guard, exact_result_range);
    builder.ins().brif(
        fast_guard,
        fast_blk,
        &[],
        fallback_loop_blk,
        &[accumulator_f64, induction_f64],
    );

    builder.switch_to_block(fast_blk);
    builder.seal_block(fast_blk);
    let has_iterations = builder
        .ins()
        .icmp(IntCC::SignedGreaterThan, iter_limit, induction_i64);
    builder.ins().brif(
        has_iterations,
        fast_calc_blk,
        &[],
        done_blk,
        &[accumulator_f64],
    );

    builder.switch_to_block(fast_calc_blk);
    builder.seal_block(fast_calc_blk);
    let one = builder.ins().iconst(I64, 1);
    let count = builder.ins().isub(iter_limit, induction_i64);
    let last = builder.ins().isub(iter_limit, one);
    let first_plus_last = builder.ins().iadd(induction_i64, last);
    let product = builder.ins().imul(first_plus_last, count);
    let two = builder.ins().iconst(I64, 2);
    let sum_i = builder.ins().sdiv(product, two);
    let mul_v = builder.ins().iconst(I64, mul);
    let add_v = builder.ins().iconst(I64, add);
    let linear_sum = builder.ins().imul(sum_i, mul_v);
    let add_sum = builder.ins().imul(count, add_v);
    let suffix = builder.ins().iadd(linear_sum, add_sum);
    let result_i64 = builder.ins().iadd(accumulator_i64, suffix);
    let result = builder.ins().fcvt_from_sint(F64, result_i64);
    builder.ins().jump(done_blk, &[result]);

    builder.switch_to_block(fallback_loop_blk);
    let acc = builder.block_params(fallback_loop_blk)[0];
    let i = builder.block_params(fallback_loop_blk)[1];
    let keep_going = builder.ins().fcmp(FloatCC::LessThan, i, bound_f64);
    builder
        .ins()
        .brif(keep_going, fallback_body_blk, &[acc, i], done_blk, &[acc]);

    builder.switch_to_block(fallback_body_blk);
    let body_acc = builder.block_params(fallback_body_blk)[0];
    let body_i = builder.block_params(fallback_body_blk)[1];
    let mul_f64 = builder.ins().f64const(mul as f64);
    let add_f64 = builder.ins().f64const(add as f64);
    let term = builder.ins().fmul(body_i, mul_f64);
    let term = builder.ins().fadd(term, add_f64);
    let next_acc = builder.ins().fadd(body_acc, term);
    let one_f64 = builder.ins().f64const(1.0);
    let next_i = builder.ins().fadd(body_i, one_f64);
    builder.ins().jump(fallback_loop_blk, &[next_acc, next_i]);

    builder.switch_to_block(done_blk);
    builder.seal_block(fallback_loop_blk);
    builder.seal_block(fallback_body_blk);
    builder.seal_block(done_blk);
    builder.block_params(done_blk)[0]
}

pub(super) fn emit_scalar_storeback_sum_suffix_f64_or_loop(
    builder: &mut FunctionBuilder,
    out_ptr: ClValue,
    bound_f64: ClValue,
    accumulator_f64: ClValue,
    induction_f64: ClValue,
) {
    let fast_blk = builder.create_block();
    let fast_calc_blk = builder.create_block();
    let fallback_loop_blk = builder.create_block();
    let fallback_body_blk = builder.create_block();
    let done_blk = builder.create_block();
    builder.append_block_param(fallback_loop_blk, F64);
    builder.append_block_param(fallback_loop_blk, F64);
    builder.append_block_param(fallback_body_blk, F64);
    builder.append_block_param(fallback_body_blk, F64);
    builder.append_block_param(done_blk, F64);
    builder.append_block_param(done_blk, F64);
    builder.append_block_param(done_blk, F64);
    builder.append_block_param(done_blk, F64);

    let iter_limit_f64 = builder.ins().ceil(bound_f64);
    let iter_limit = builder.ins().fcvt_to_sint_sat(I64, iter_limit_f64);
    let iter_roundtrip = builder.ins().fcvt_from_sint(F64, iter_limit);
    let exact_integer_limit = builder
        .ins()
        .fcmp(FloatCC::Equal, iter_roundtrip, iter_limit_f64);
    let induction_i64 = builder.ins().fcvt_to_sint_sat(I64, induction_f64);
    let induction_roundtrip = builder.ins().fcvt_from_sint(F64, induction_i64);
    let exact_induction = builder
        .ins()
        .fcmp(FloatCC::Equal, induction_roundtrip, induction_f64);
    let accumulator_i64 = builder.ins().fcvt_to_sint_sat(I64, accumulator_f64);
    let accumulator_roundtrip = builder.ins().fcvt_from_sint(F64, accumulator_i64);
    let exact_accumulator =
        builder
            .ins()
            .fcmp(FloatCC::Equal, accumulator_roundtrip, accumulator_f64);
    let zero = builder.ins().iconst(I64, 0);
    let induction_non_negative =
        builder
            .ins()
            .icmp(IntCC::SignedGreaterThanOrEqual, induction_i64, zero);
    let max_exact_limit = builder.ins().iconst(I64, 134_217_728);
    let exact_result_range =
        builder
            .ins()
            .icmp(IntCC::SignedLessThanOrEqual, iter_limit, max_exact_limit);
    let fast_guard = builder.ins().band(exact_integer_limit, exact_induction);
    let fast_guard = builder.ins().band(fast_guard, exact_accumulator);
    let fast_guard = builder.ins().band(fast_guard, induction_non_negative);
    let fast_guard = builder.ins().band(fast_guard, exact_result_range);
    builder.ins().brif(
        fast_guard,
        fast_blk,
        &[],
        fallback_loop_blk,
        &[accumulator_f64, induction_f64],
    );

    builder.switch_to_block(fast_blk);
    builder.seal_block(fast_blk);
    let has_iterations = builder
        .ins()
        .icmp(IntCC::SignedGreaterThan, iter_limit, induction_i64);
    builder.ins().brif(
        has_iterations,
        fast_calc_blk,
        &[],
        done_blk,
        &[accumulator_f64, induction_f64, induction_f64, induction_f64],
    );

    builder.switch_to_block(fast_calc_blk);
    builder.seal_block(fast_calc_blk);
    let one = builder.ins().iconst(I64, 1);
    let count = builder.ins().isub(iter_limit, induction_i64);
    let last = builder.ins().isub(iter_limit, one);
    let first_plus_last = builder.ins().iadd(induction_i64, last);
    let product = builder.ins().imul(first_plus_last, count);
    let two = builder.ins().iconst(I64, 2);
    let suffix = builder.ins().sdiv(product, two);
    let result_i64 = builder.ins().iadd(accumulator_i64, suffix);
    let result = builder.ins().fcvt_from_sint(F64, result_i64);
    let final_i = builder.ins().fcvt_from_sint(F64, iter_limit);
    let last_f64 = builder.ins().fcvt_from_sint(F64, last);
    builder
        .ins()
        .jump(done_blk, &[result, final_i, last_f64, final_i]);

    builder.switch_to_block(fallback_loop_blk);
    let acc = builder.block_params(fallback_loop_blk)[0];
    let i = builder.block_params(fallback_loop_blk)[1];
    let keep_going = builder.ins().fcmp(FloatCC::LessThan, i, bound_f64);
    builder.ins().brif(
        keep_going,
        fallback_body_blk,
        &[acc, i],
        done_blk,
        &[acc, i, i, i],
    );

    builder.switch_to_block(fallback_body_blk);
    let body_acc = builder.block_params(fallback_body_blk)[0];
    let body_i = builder.block_params(fallback_body_blk)[1];
    let next_acc = builder.ins().fadd(body_acc, body_i);
    let one_f64 = builder.ins().f64const(1.0);
    let next_i = builder.ins().fadd(body_i, one_f64);
    builder.ins().jump(fallback_loop_blk, &[next_acc, next_i]);

    builder.switch_to_block(done_blk);
    builder.seal_block(fallback_loop_blk);
    builder.seal_block(fallback_body_blk);
    builder.seal_block(done_blk);
    for dense_index in 0..4 {
        let value = builder.block_params(done_blk)[dense_index];
        let offset = (dense_index * 8) as i32;
        builder
            .ins()
            .store(MemFlags::trusted(), value, out_ptr, offset);
    }
}

fn emit_masked_additive_leaf_storeback_loop(
    builder: &mut FunctionBuilder,
    out_ptr: ClValue,
    accumulator_f64: ClValue,
    induction_f64: ClValue,
    shape: super::DirectLeafAdditiveLoopContinuationSite,
) {
    let head = builder.create_block();
    let body = builder.create_block();
    let done = builder.create_block();
    builder.append_block_param(head, F64);
    builder.append_block_param(head, I64);
    builder.append_block_param(body, F64);
    builder.append_block_param(body, I64);
    builder.append_block_param(done, F64);
    builder.append_block_param(done, I64);

    let start_i = builder.ins().fcvt_to_sint_sat(I64, induction_f64);
    builder.ins().jump(head, &[accumulator_f64, start_i]);

    builder.switch_to_block(head);
    let acc = builder.block_params(head)[0];
    let index = builder.block_params(head)[1];
    let bound = builder.ins().iconst(I64, i64::from(shape.bound));
    let more = builder.ins().icmp(IntCC::SignedLessThan, index, bound);
    builder
        .ins()
        .brif(more, body, &[acc, index], done, &[acc, index]);

    builder.switch_to_block(body);
    let acc = builder.block_params(body)[0];
    let index = builder.block_params(body)[1];
    let mask = builder.ins().iconst(I64, i64::from(shape.mask));
    let masked = builder.ins().band(index, mask);
    let arg = builder.ins().fcvt_from_sint(F64, masked);
    let addend = builder.ins().f64const(f64::from_bits(shape.addend_bits));
    let leaf_result = builder.ins().fadd(arg, addend);
    let next_acc = builder.ins().fadd(acc, leaf_result);
    let one = builder.ins().iconst(I64, 1);
    let next_index = builder.ins().iadd(index, one);
    builder.ins().jump(head, &[next_acc, next_index]);

    builder.switch_to_block(done);
    builder.seal_block(head);
    builder.seal_block(body);
    builder.seal_block(done);
    let final_acc = builder.block_params(done)[0];
    let final_index = builder.block_params(done)[1];
    let final_i = builder.ins().fcvt_from_sint(F64, final_index);
    let one = builder.ins().iconst(I64, 1);
    let pre_i = builder.ins().isub(final_index, one);
    let pre_i = builder.ins().fcvt_from_sint(F64, pre_i);
    builder
        .ins()
        .store(MemFlags::trusted(), final_acc, out_ptr, 0);
    builder
        .ins()
        .store(MemFlags::trusted(), final_i, out_ptr, 8);
    builder.ins().store(MemFlags::trusted(), pre_i, out_ptr, 16);
    builder
        .ins()
        .store(MemFlags::trusted(), final_i, out_ptr, 24);
}

pub(super) fn emit_typed_array_nested_storeback_f64_loop(
    builder: &mut FunctionBuilder,
    out_ptr: ClValue,
    data_ptr: ClValue,
    len: ClValue,
    bound_f64: ClValue,
    accumulator_f64: ClValue,
    outer_i64: ClValue,
) {
    let outer_loop_blk = builder.create_block();
    let outer_body_blk = builder.create_block();
    let inner_loop_blk = builder.create_block();
    let inner_body_blk = builder.create_block();
    let outer_next_blk = builder.create_block();
    let done_blk = builder.create_block();

    builder.append_block_param(outer_loop_blk, F64);
    builder.append_block_param(outer_loop_blk, I64);
    builder.append_block_param(outer_body_blk, F64);
    builder.append_block_param(outer_body_blk, I64);
    builder.append_block_param(inner_loop_blk, F64);
    builder.append_block_param(inner_loop_blk, I64);
    builder.append_block_param(inner_loop_blk, I64);
    builder.append_block_param(inner_body_blk, F64);
    builder.append_block_param(inner_body_blk, I64);
    builder.append_block_param(inner_body_blk, I64);
    builder.append_block_param(outer_next_blk, F64);
    builder.append_block_param(outer_next_blk, I64);
    builder.append_block_param(done_blk, F64);

    let bound_i64 = builder.ins().fcvt_to_sint_sat(I64, bound_f64);
    builder
        .ins()
        .jump(outer_loop_blk, &[accumulator_f64, outer_i64]);

    builder.switch_to_block(outer_loop_blk);
    let outer_acc = builder.block_params(outer_loop_blk)[0];
    let outer = builder.block_params(outer_loop_blk)[1];
    let keep_outer = builder.ins().icmp(IntCC::SignedLessThan, outer, bound_i64);
    builder.ins().brif(
        keep_outer,
        outer_body_blk,
        &[outer_acc, outer],
        done_blk,
        &[outer_acc],
    );

    builder.switch_to_block(outer_body_blk);
    let body_acc = builder.block_params(outer_body_blk)[0];
    let body_outer = builder.block_params(outer_body_blk)[1];
    let zero = builder.ins().iconst(I64, 0);
    builder
        .ins()
        .jump(inner_loop_blk, &[body_acc, zero, body_outer]);

    builder.switch_to_block(inner_loop_blk);
    let inner_acc = builder.block_params(inner_loop_blk)[0];
    let index = builder.block_params(inner_loop_blk)[1];
    let current_outer = builder.block_params(inner_loop_blk)[2];
    let keep_inner = builder.ins().icmp(IntCC::UnsignedLessThan, index, len);
    builder.ins().brif(
        keep_inner,
        inner_body_blk,
        &[inner_acc, index, current_outer],
        outer_next_blk,
        &[inner_acc, current_outer],
    );

    builder.switch_to_block(inner_body_blk);
    let read_acc = builder.block_params(inner_body_blk)[0];
    let read_index = builder.block_params(inner_body_blk)[1];
    let read_outer = builder.block_params(inner_body_blk)[2];
    let eight = builder.ins().iconst(I64, 8);
    let elem_off = builder.ins().imul(read_index, eight);
    let elem_addr = builder.ins().iadd(data_ptr, elem_off);
    let elem = builder.ins().load(F64, MemFlags::trusted(), elem_addr, 0);
    let next_acc = builder.ins().fadd(read_acc, elem);
    let one_i64 = builder.ins().iconst(I64, 1);
    let next_index = builder.ins().iadd(read_index, one_i64);
    builder
        .ins()
        .jump(inner_loop_blk, &[next_acc, next_index, read_outer]);

    builder.switch_to_block(outer_next_blk);
    let completed_acc = builder.block_params(outer_next_blk)[0];
    let completed_outer = builder.block_params(outer_next_blk)[1];
    let one_i64 = builder.ins().iconst(I64, 1);
    let next_outer = builder.ins().iadd(completed_outer, one_i64);
    builder
        .ins()
        .jump(outer_loop_blk, &[completed_acc, next_outer]);

    builder.switch_to_block(done_blk);
    builder.seal_block(outer_loop_blk);
    builder.seal_block(outer_body_blk);
    builder.seal_block(inner_loop_blk);
    builder.seal_block(inner_body_blk);
    builder.seal_block(outer_next_blk);
    builder.seal_block(done_blk);
    let result = builder.block_params(done_blk)[0];
    builder.ins().store(MemFlags::trusted(), result, out_ptr, 0);
}

pub(super) fn emit_scalar_return_mod_div_suffix_f64_or_loop(
    builder: &mut FunctionBuilder,
    bound_f64: ClValue,
    accumulator_f64: ClValue,
    induction_f64: ClValue,
    modulus: i64,
    divisor: i64,
) -> ClValue {
    let fast_blk = builder.create_block();
    let empty_blk = builder.create_block();
    let loop_blk = builder.create_block();
    let loop_body_blk = builder.create_block();
    let done_blk = builder.create_block();
    builder.append_block_param(loop_blk, I64);
    builder.append_block_param(loop_blk, I64);
    builder.append_block_param(loop_body_blk, I64);
    builder.append_block_param(loop_body_blk, I64);
    builder.append_block_param(done_blk, F64);

    let iter_limit_f64 = builder.ins().ceil(bound_f64);
    let iter_limit = builder.ins().fcvt_to_sint_sat(I64, iter_limit_f64);
    let iter_roundtrip = builder.ins().fcvt_from_sint(F64, iter_limit);
    let exact_integer_limit = builder
        .ins()
        .fcmp(FloatCC::Equal, iter_roundtrip, iter_limit_f64);
    let induction_i64 = builder.ins().fcvt_to_sint_sat(I64, induction_f64);
    let induction_roundtrip = builder.ins().fcvt_from_sint(F64, induction_i64);
    let exact_induction = builder
        .ins()
        .fcmp(FloatCC::Equal, induction_roundtrip, induction_f64);
    let accumulator_i64 = builder.ins().fcvt_to_sint_sat(I64, accumulator_f64);
    let accumulator_roundtrip = builder.ins().fcvt_from_sint(F64, accumulator_i64);
    let exact_accumulator =
        builder
            .ins()
            .fcmp(FloatCC::Equal, accumulator_roundtrip, accumulator_f64);
    let one = builder.ins().iconst(I64, 1);
    let induction_at_least_one =
        builder
            .ins()
            .icmp(IntCC::SignedGreaterThanOrEqual, induction_i64, one);
    let has_iterations = builder
        .ins()
        .icmp(IntCC::SignedGreaterThan, iter_limit, induction_i64);
    let max_exact_limit = builder.ins().iconst(I64, 134_217_728);
    let exact_result_range =
        builder
            .ins()
            .icmp(IntCC::SignedLessThanOrEqual, iter_limit, max_exact_limit);
    let fast_guard = builder.ins().band(exact_integer_limit, exact_induction);
    let fast_guard = builder.ins().band(fast_guard, exact_accumulator);
    let fast_guard = builder.ins().band(fast_guard, exact_result_range);
    let fast_guard = builder.ins().band(fast_guard, induction_at_least_one);
    let fast_ok = builder.ins().band(fast_guard, has_iterations);
    let not_has_iterations = builder.ins().bnot(has_iterations);
    let no_iterations = builder.ins().band(fast_guard, not_has_iterations);
    builder.ins().brif(fast_ok, fast_blk, &[], empty_blk, &[]);

    builder.switch_to_block(fast_blk);
    builder.seal_block(fast_blk);
    let last = builder.ins().isub(iter_limit, one);
    let prefix_last = emit_i64_prefix_mod_plus_div_sum(builder, last, modulus, divisor);
    let before_induction = builder.ins().isub(induction_i64, one);
    let prefix_before_induction =
        emit_i64_prefix_mod_plus_div_sum(builder, before_induction, modulus, divisor);
    let suffix_i64 = builder.ins().isub(prefix_last, prefix_before_induction);
    let result_i64 = builder.ins().iadd(accumulator_i64, suffix_i64);
    let result = builder.ins().fcvt_from_sint(F64, result_i64);
    builder.ins().jump(done_blk, &[result]);

    builder.switch_to_block(empty_blk);
    builder.seal_block(empty_blk);
    builder.ins().brif(
        no_iterations,
        done_blk,
        &[accumulator_f64],
        loop_blk,
        &[accumulator_i64, induction_i64],
    );

    builder.switch_to_block(loop_blk);
    let acc = builder.block_params(loop_blk)[0];
    let i = builder.block_params(loop_blk)[1];
    let i_f64 = builder.ins().fcvt_from_sint(F64, i);
    let keep_going = builder.ins().fcmp(FloatCC::LessThan, i_f64, bound_f64);
    let acc_f64 = builder.ins().fcvt_from_sint(F64, acc);
    builder
        .ins()
        .brif(keep_going, loop_body_blk, &[acc, i], done_blk, &[acc_f64]);

    builder.switch_to_block(loop_body_blk);
    let body_acc = builder.block_params(loop_body_blk)[0];
    let body_i = builder.block_params(loop_body_blk)[1];
    let modulus_v = builder.ins().iconst(I64, modulus);
    let divisor_v = builder.ins().iconst(I64, divisor);
    let rem = builder.ins().urem(body_i, modulus_v);
    let div = builder.ins().udiv(body_i, divisor_v);
    let term = builder.ins().iadd(rem, div);
    let next_acc = builder.ins().iadd(body_acc, term);
    let next_i = builder.ins().iadd(body_i, one);
    builder.ins().jump(loop_blk, &[next_acc, next_i]);

    builder.switch_to_block(done_blk);
    builder.seal_block(loop_blk);
    builder.seal_block(loop_body_blk);
    builder.seal_block(done_blk);
    builder.block_params(done_blk)[0]
}

pub(super) fn emit_i64_prefix_mod_plus_div_sum(
    builder: &mut FunctionBuilder,
    n: ClValue,
    modulus: i64,
    divisor: i64,
) -> ClValue {
    let one = builder.ins().iconst(I64, 1);
    let count = builder.ins().iadd(n, one);

    let modulus_v = builder.ins().iconst(I64, modulus);
    let mod_cycles = builder.ins().sdiv(count, modulus_v);
    let mod_tail_count = builder.ins().srem(count, modulus_v);
    let cycle_sum_const = modulus.checked_mul(modulus - 1).unwrap_or(0) / 2;
    let cycle_sum = builder.ins().iconst(I64, cycle_sum_const);
    let mod_cycle_sum = builder.ins().imul(mod_cycles, cycle_sum);
    let mod_tail_prev = builder.ins().isub(mod_tail_count, one);
    let mod_tail_product = builder.ins().imul(mod_tail_count, mod_tail_prev);
    let two = builder.ins().iconst(I64, 2);
    let mod_tail_sum = builder.ins().sdiv(mod_tail_product, two);
    let mod_sum = builder.ins().iadd(mod_cycle_sum, mod_tail_sum);

    let divisor_v = builder.ins().iconst(I64, divisor);
    let q = builder.ins().sdiv(n, divisor_v);
    let r = builder.ins().srem(n, divisor_v);
    let q_prev = builder.ins().isub(q, one);
    let q_product = builder.ins().imul(q, q_prev);
    let div_cycle_pairs = builder.ins().sdiv(q_product, two);
    let div_cycle_scaled = builder.ins().imul(divisor_v, div_cycle_pairs);
    let r_plus_one = builder.ins().iadd(r, one);
    let div_tail = builder.ins().imul(q, r_plus_one);
    let div_sum = builder.ins().iadd(div_cycle_scaled, div_tail);

    builder.ins().iadd(mod_sum, div_sum)
}

pub(super) fn emit_arg0_loop_sum_bitwise_mix_f64(
    builder: &mut FunctionBuilder,
    bound_f64: ClValue,
    step: i64,
) -> ClValue {
    let loop_blk = builder.create_block();
    let body_blk = builder.create_block();
    let done_blk = builder.create_block();
    builder.append_block_param(loop_blk, I64);
    builder.append_block_param(loop_blk, I64);
    builder.append_block_param(body_blk, I64);
    builder.append_block_param(body_blk, I64);
    builder.append_block_param(done_blk, F64);

    let zero = builder.ins().iconst(I64, 0);
    builder.ins().jump(loop_blk, &[zero, zero]);

    builder.switch_to_block(loop_blk);
    let acc = builder.block_params(loop_blk)[0];
    let i = builder.block_params(loop_blk)[1];
    let i_f64 = builder.ins().fcvt_from_sint(F64, i);
    let keep_going = builder.ins().fcmp(FloatCC::LessThan, i_f64, bound_f64);
    let result = builder.ins().fcvt_from_sint(F64, acc);
    builder
        .ins()
        .brif(keep_going, body_blk, &[acc, i], done_blk, &[result]);

    builder.switch_to_block(body_blk);
    let body_acc = builder.block_params(body_blk)[0];
    let body_i = builder.block_params(body_blk)[1];
    let shl = builder.ins().ishl_imm(body_i, 1);
    let shr = builder.ins().sshr_imm(body_i, 1);
    let xor = builder.ins().bxor(shl, shr);
    let ushr = builder.ins().ushr_imm(body_i, 2);
    let all_ones = builder.ins().iconst(I64, -1);
    let not_i = builder.ins().bxor(body_i, all_ones);
    let and = builder.ins().band(ushr, not_i);
    let term = builder.ins().bor(xor, and);
    let next_acc = builder.ins().iadd(body_acc, term);
    let step_v = builder.ins().iconst(I64, step);
    let next_i = builder.ins().iadd(body_i, step_v);
    builder.ins().jump(loop_blk, &[next_acc, next_i]);

    builder.switch_to_block(done_blk);
    builder.seal_block(loop_blk);
    builder.seal_block(body_blk);
    builder.seal_block(done_blk);
    builder.block_params(done_blk)[0]
}

pub(super) fn emit_arg0_crypto_hash_mix32(
    builder: &mut FunctionBuilder,
    bound_f64: ClValue,
    step: i64,
) -> ClValue {
    let loop_blk = builder.create_block();
    let body_blk = builder.create_block();
    let done_blk = builder.create_block();
    builder.append_block_param(loop_blk, I32);
    builder.append_block_param(loop_blk, I64);
    builder.append_block_param(body_blk, I32);
    builder.append_block_param(body_blk, I64);
    builder.append_block_param(done_blk, I32);

    let initial_x = builder.ins().iconst(I32, 0x811c_9dc5_u32 as i32 as i64);
    let zero = builder.ins().iconst(I64, 0);
    let bound_i64 = builder.ins().fcvt_to_sint_sat(I64, bound_f64);
    builder.ins().jump(loop_blk, &[initial_x, zero]);

    builder.switch_to_block(loop_blk);
    let x = builder.block_params(loop_blk)[0];
    let i = builder.block_params(loop_blk)[1];
    let keep_going = builder.ins().icmp(IntCC::SignedLessThan, i, bound_i64);
    builder
        .ins()
        .brif(keep_going, body_blk, &[x, i], done_blk, &[x]);

    builder.switch_to_block(body_blk);
    let body_x = builder.block_params(body_blk)[0];
    let body_i = builder.block_params(body_blk)[1];
    let i32_value = builder.ins().ireduce(I32, body_i);
    let mix_const = builder.ins().iconst(I32, 0x9e37_79b1_u32 as i32 as i64);
    let product = builder.ins().imul(i32_value, mix_const);
    let xored = builder.ins().bxor(body_x, product);
    let imul_const = builder.ins().iconst(I32, 16_777_619);
    let imul = builder.ins().imul(xored, imul_const);
    let shifted = builder.ins().ushr_imm(imul, 13);
    let next_x = builder.ins().bxor(imul, shifted);
    let step_v = builder.ins().iconst(I64, step);
    let next_i = builder.ins().iadd(body_i, step_v);
    builder.ins().jump(loop_blk, &[next_x, next_i]);

    builder.switch_to_block(done_blk);
    builder.seal_block(loop_blk);
    builder.seal_block(body_blk);
    builder.seal_block(done_blk);
    let result_u32 = builder.block_params(done_blk)[0];
    let result_u64 = builder.ins().uextend(I64, result_u32);
    builder.ins().fcvt_from_uint(F64, result_u64)
}

pub(super) fn emit_arg0_crypto_hash_mix32_i64_return_f64(
    builder: &mut FunctionBuilder,
    bound_i64: ClValue,
    step: i64,
) -> ClValue {
    let loop_blk = builder.create_block();
    let body_blk = builder.create_block();
    let done_blk = builder.create_block();
    builder.append_block_param(loop_blk, I32);
    builder.append_block_param(loop_blk, I64);
    builder.append_block_param(body_blk, I32);
    builder.append_block_param(body_blk, I64);
    builder.append_block_param(done_blk, I32);

    let initial_x = builder.ins().iconst(I32, 0x811c_9dc5_u32 as i32 as i64);
    let zero = builder.ins().iconst(I64, 0);
    builder.ins().jump(loop_blk, &[initial_x, zero]);

    builder.switch_to_block(loop_blk);
    let x = builder.block_params(loop_blk)[0];
    let i = builder.block_params(loop_blk)[1];
    let keep_going = builder.ins().icmp(IntCC::SignedLessThan, i, bound_i64);
    builder
        .ins()
        .brif(keep_going, body_blk, &[x, i], done_blk, &[x]);

    builder.switch_to_block(body_blk);
    let body_x = builder.block_params(body_blk)[0];
    let body_i = builder.block_params(body_blk)[1];
    let i32_value = builder.ins().ireduce(I32, body_i);
    let mix_const = builder.ins().iconst(I32, 0x9e37_79b1_u32 as i32 as i64);
    let product = builder.ins().imul(i32_value, mix_const);
    let xored = builder.ins().bxor(body_x, product);
    let imul_const = builder.ins().iconst(I32, 16_777_619);
    let imul = builder.ins().imul(xored, imul_const);
    let shifted = builder.ins().ushr_imm(imul, 13);
    let next_x = builder.ins().bxor(imul, shifted);
    let step_v = builder.ins().iconst(I64, step);
    let next_i = builder.ins().iadd(body_i, step_v);
    builder.ins().jump(loop_blk, &[next_x, next_i]);

    builder.switch_to_block(done_blk);
    builder.seal_block(loop_blk);
    builder.seal_block(body_blk);
    builder.seal_block(done_blk);
    let result_u32 = builder.block_params(done_blk)[0];
    let result_u64 = builder.ins().uextend(I64, result_u32);
    builder.ins().fcvt_from_uint(F64, result_u64)
}

pub(super) fn emit_crypto_hash_mix32_suffix_i64_return_f64(
    builder: &mut FunctionBuilder,
    bound_i64: ClValue,
    accumulator_i64: ClValue,
    induction_i64: ClValue,
    step: i64,
) -> ClValue {
    let loop_blk = builder.create_block();
    let body_blk = builder.create_block();
    let done_blk = builder.create_block();
    builder.append_block_param(loop_blk, I32);
    builder.append_block_param(loop_blk, I64);
    builder.append_block_param(body_blk, I32);
    builder.append_block_param(body_blk, I64);
    builder.append_block_param(done_blk, I32);

    let accumulator_i32 = builder.ins().ireduce(I32, accumulator_i64);
    builder
        .ins()
        .jump(loop_blk, &[accumulator_i32, induction_i64]);

    builder.switch_to_block(loop_blk);
    let x = builder.block_params(loop_blk)[0];
    let i = builder.block_params(loop_blk)[1];
    let keep_going = builder.ins().icmp(IntCC::SignedLessThan, i, bound_i64);
    builder
        .ins()
        .brif(keep_going, body_blk, &[x, i], done_blk, &[x]);

    builder.switch_to_block(body_blk);
    let body_x = builder.block_params(body_blk)[0];
    let body_i = builder.block_params(body_blk)[1];
    let i32_value = builder.ins().ireduce(I32, body_i);
    let mix_const = builder.ins().iconst(I32, 0x9e37_79b1_u32 as i32 as i64);
    let product = builder.ins().imul(i32_value, mix_const);
    let xored = builder.ins().bxor(body_x, product);
    let imul_const = builder.ins().iconst(I32, 16_777_619);
    let imul = builder.ins().imul(xored, imul_const);
    let shifted = builder.ins().ushr_imm(imul, 13);
    let next_x = builder.ins().bxor(imul, shifted);
    let step_v = builder.ins().iconst(I64, step);
    let next_i = builder.ins().iadd(body_i, step_v);
    builder.ins().jump(loop_blk, &[next_x, next_i]);

    builder.switch_to_block(done_blk);
    builder.seal_block(loop_blk);
    builder.seal_block(body_blk);
    builder.seal_block(done_blk);
    let result_u32 = builder.block_params(done_blk)[0];
    let result_u64 = builder.ins().uextend(I64, result_u32);
    builder.ins().fcvt_from_uint(F64, result_u64)
}

pub(super) fn emit_scalar_return_bitwise_suffix_unrolled_f64(
    builder: &mut FunctionBuilder,
    bound_f64: ClValue,
    accumulator_f64: ClValue,
    induction_f64: ClValue,
    unroll_factor: i64,
) -> ClValue {
    let unroll_chk_blk = builder.create_block();
    let unroll_body_blk = builder.create_block();
    let tail_chk_blk = builder.create_block();
    let tail_body_blk = builder.create_block();
    let done_blk = builder.create_block();
    builder.append_block_param(unroll_chk_blk, I64);
    builder.append_block_param(unroll_chk_blk, I64);
    builder.append_block_param(unroll_body_blk, I64);
    builder.append_block_param(unroll_body_blk, I64);
    builder.append_block_param(tail_chk_blk, I64);
    builder.append_block_param(tail_chk_blk, I64);
    builder.append_block_param(tail_body_blk, I64);
    builder.append_block_param(tail_body_blk, I64);
    builder.append_block_param(done_blk, F64);

    let accumulator_i64 = builder.ins().fcvt_to_sint_sat(I64, accumulator_f64);
    let induction_i64 = builder.ins().fcvt_to_sint_sat(I64, induction_f64);
    builder
        .ins()
        .jump(unroll_chk_blk, &[accumulator_i64, induction_i64]);

    builder.switch_to_block(unroll_chk_blk);
    let acc = builder.block_params(unroll_chk_blk)[0];
    let i = builder.block_params(unroll_chk_blk)[1];
    let i_plus_last = builder.ins().iadd_imm(i, unroll_factor - 1);
    let i_plus_last_f64 = builder.ins().fcvt_from_sint(F64, i_plus_last);
    let can_unroll = builder
        .ins()
        .fcmp(FloatCC::LessThan, i_plus_last_f64, bound_f64);
    builder.ins().brif(
        can_unroll,
        unroll_body_blk,
        &[acc, i],
        tail_chk_blk,
        &[acc, i],
    );

    builder.switch_to_block(unroll_body_blk);
    let mut body_acc = builder.block_params(unroll_body_blk)[0];
    let body_i = builder.block_params(unroll_body_blk)[1];
    for offset in 0..unroll_factor {
        let item_i = if offset == 0 {
            body_i
        } else {
            builder.ins().iadd_imm(body_i, offset)
        };
        let term = emit_bitwise_mix_term_i64(builder, item_i);
        body_acc = builder.ins().iadd(body_acc, term);
    }
    let next_i = builder.ins().iadd_imm(body_i, unroll_factor);
    builder.ins().jump(unroll_chk_blk, &[body_acc, next_i]);

    builder.switch_to_block(tail_chk_blk);
    let tail_acc = builder.block_params(tail_chk_blk)[0];
    let tail_i = builder.block_params(tail_chk_blk)[1];
    let tail_i_f64 = builder.ins().fcvt_from_sint(F64, tail_i);
    let keep_going = builder.ins().fcmp(FloatCC::LessThan, tail_i_f64, bound_f64);
    let result = builder.ins().fcvt_from_sint(F64, tail_acc);
    builder.ins().brif(
        keep_going,
        tail_body_blk,
        &[tail_acc, tail_i],
        done_blk,
        &[result],
    );

    builder.switch_to_block(tail_body_blk);
    let body_acc = builder.block_params(tail_body_blk)[0];
    let body_i = builder.block_params(tail_body_blk)[1];
    let term = emit_bitwise_mix_term_i64(builder, body_i);
    let next_acc = builder.ins().iadd(body_acc, term);
    let next_i = builder.ins().iadd_imm(body_i, 1);
    builder.ins().jump(tail_chk_blk, &[next_acc, next_i]);

    builder.switch_to_block(done_blk);
    builder.seal_block(unroll_chk_blk);
    builder.seal_block(unroll_body_blk);
    builder.seal_block(tail_chk_blk);
    builder.seal_block(tail_body_blk);
    builder.seal_block(done_blk);
    builder.block_params(done_blk)[0]
}

pub(super) fn emit_bitwise_mix_term_i64(builder: &mut FunctionBuilder, i: ClValue) -> ClValue {
    let shl = builder.ins().ishl_imm(i, 1);
    let shr = builder.ins().sshr_imm(i, 1);
    let xor = builder.ins().bxor(shl, shr);
    let ushr = builder.ins().ushr_imm(i, 2);
    let all_ones = builder.ins().iconst(I64, -1);
    let not_i = builder.ins().bxor(i, all_ones);
    let and = builder.ins().band(ushr, not_i);
    builder.ins().bor(xor, and)
}

pub(super) fn emit_arg0_loop_branch_mix_f64(
    builder: &mut FunctionBuilder,
    bound_f64: ClValue,
    step: i64,
) -> ClValue {
    let loop_blk = builder.create_block();
    let body_blk = builder.create_block();
    let done_blk = builder.create_block();
    builder.append_block_param(loop_blk, I64);
    builder.append_block_param(loop_blk, I64);
    builder.append_block_param(body_blk, I64);
    builder.append_block_param(body_blk, I64);
    builder.append_block_param(done_blk, F64);

    let zero = builder.ins().iconst(I64, 0);
    builder.ins().jump(loop_blk, &[zero, zero]);

    builder.switch_to_block(loop_blk);
    let acc = builder.block_params(loop_blk)[0];
    let i = builder.block_params(loop_blk)[1];
    let i_f64 = builder.ins().fcvt_from_sint(F64, i);
    let keep_going = builder.ins().fcmp(FloatCC::LessThan, i_f64, bound_f64);
    let result = builder.ins().fcvt_from_sint(F64, acc);
    builder
        .ins()
        .brif(keep_going, body_blk, &[acc, i], done_blk, &[result]);

    builder.switch_to_block(body_blk);
    let body_acc = builder.block_params(body_blk)[0];
    let body_i = builder.block_params(body_blk)[1];
    let zero = builder.ins().iconst(I64, 0);
    let one = builder.ins().iconst(I64, 1);
    let two = builder.ins().iconst(I64, 2);
    let three = builder.ins().iconst(I64, 3);
    let ten = builder.ins().iconst(I64, 10);

    let gt_ten = builder.ins().icmp(IntCC::SignedGreaterThan, body_i, ten);
    let neg_i = builder.ins().isub(zero, body_i);
    let first_term = builder.ins().select(gt_ten, body_i, neg_i);
    let acc1 = builder.ins().iadd(body_acc, first_term);

    let gt_two = builder.ins().icmp(IntCC::SignedGreaterThan, body_i, two);
    let body_i_f64 = builder.ins().fcvt_from_sint(F64, body_i);
    let two_f64 = builder.ins().f64const(2.0);
    let bound_minus_two = builder.ins().fsub(bound_f64, two_f64);
    let lt_n_minus_two = builder
        .ins()
        .fcmp(FloatCC::LessThan, body_i_f64, bound_minus_two);
    let middle_ok = builder.ins().band(gt_two, lt_n_minus_two);
    let acc2_add = builder.ins().iadd(acc1, body_i);
    let acc2 = builder.ins().select(middle_ok, acc2_add, acc1);

    let rem2 = builder.ins().urem(body_i, two);
    let even = builder.ins().icmp(IntCC::Equal, rem2, zero);
    let rem3 = builder.ins().urem(body_i, three);
    let div3 = builder.ins().icmp(IntCC::Equal, rem3, zero);
    let mod_ok = builder.ins().bor(even, div3);
    let acc3_add = builder.ins().iadd(acc2, one);
    let acc3 = builder.ins().select(mod_ok, acc3_add, acc2);

    let step_v = builder.ins().iconst(I64, step);
    let next_i = builder.ins().iadd(body_i, step_v);
    builder.ins().jump(loop_blk, &[acc3, next_i]);

    builder.switch_to_block(done_blk);
    builder.seal_block(loop_blk);
    builder.seal_block(body_blk);
    builder.seal_block(done_blk);
    builder.block_params(done_blk)[0]
}

pub(super) fn emit_scalar_return_branch_mix_suffix_f64_or_loop(
    builder: &mut FunctionBuilder,
    bound_f64: ClValue,
    accumulator_f64: ClValue,
    induction_f64: ClValue,
) -> ClValue {
    let fast_blk = builder.create_block();
    let fast_calc_blk = builder.create_block();
    let fallback_loop_blk = builder.create_block();
    let fallback_body_blk = builder.create_block();
    let done_blk = builder.create_block();
    builder.append_block_param(fallback_loop_blk, F64);
    builder.append_block_param(fallback_loop_blk, F64);
    builder.append_block_param(fallback_body_blk, F64);
    builder.append_block_param(fallback_body_blk, F64);
    builder.append_block_param(done_blk, F64);

    let iter_limit_f64 = builder.ins().ceil(bound_f64);
    let iter_limit = builder.ins().fcvt_to_sint_sat(I64, iter_limit_f64);
    let iter_roundtrip = builder.ins().fcvt_from_sint(F64, iter_limit);
    let exact_integer_limit = builder
        .ins()
        .fcmp(FloatCC::Equal, iter_roundtrip, iter_limit_f64);
    let induction_i64 = builder.ins().fcvt_to_sint_sat(I64, induction_f64);
    let induction_roundtrip = builder.ins().fcvt_from_sint(F64, induction_i64);
    let exact_induction = builder
        .ins()
        .fcmp(FloatCC::Equal, induction_roundtrip, induction_f64);
    let accumulator_i64 = builder.ins().fcvt_to_sint_sat(I64, accumulator_f64);
    let accumulator_roundtrip = builder.ins().fcvt_from_sint(F64, accumulator_i64);
    let exact_accumulator =
        builder
            .ins()
            .fcmp(FloatCC::Equal, accumulator_roundtrip, accumulator_f64);
    let zero = builder.ins().iconst(I64, 0);
    let induction_non_negative =
        builder
            .ins()
            .icmp(IntCC::SignedGreaterThanOrEqual, induction_i64, zero);
    let max_exact_limit = builder.ins().iconst(I64, 134_217_728);
    let exact_result_range =
        builder
            .ins()
            .icmp(IntCC::SignedLessThanOrEqual, iter_limit, max_exact_limit);
    let fast_guard = builder.ins().band(exact_integer_limit, exact_induction);
    let fast_guard = builder.ins().band(fast_guard, exact_accumulator);
    let fast_guard = builder.ins().band(fast_guard, induction_non_negative);
    let fast_guard = builder.ins().band(fast_guard, exact_result_range);
    builder.ins().brif(
        fast_guard,
        fast_blk,
        &[],
        fallback_loop_blk,
        &[accumulator_f64, induction_f64],
    );

    builder.switch_to_block(fast_blk);
    builder.seal_block(fast_blk);
    let has_iterations = builder
        .ins()
        .icmp(IntCC::SignedGreaterThan, iter_limit, induction_i64);
    builder.ins().brif(
        has_iterations,
        fast_calc_blk,
        &[],
        done_blk,
        &[accumulator_f64],
    );

    builder.switch_to_block(fast_calc_blk);
    builder.seal_block(fast_calc_blk);
    let one = builder.ins().iconst(I64, 1);
    let last = builder.ins().isub(iter_limit, one);
    let prefix_last = emit_branch_mix_prefix_sum_i64(builder, last, iter_limit);
    let before_induction = builder.ins().isub(induction_i64, one);
    let prefix_before = emit_branch_mix_prefix_sum_i64(builder, before_induction, iter_limit);
    let suffix = builder.ins().isub(prefix_last, prefix_before);
    let result_i64 = builder.ins().iadd(accumulator_i64, suffix);
    let result = builder.ins().fcvt_from_sint(F64, result_i64);
    builder.ins().jump(done_blk, &[result]);

    builder.switch_to_block(fallback_loop_blk);
    let acc = builder.block_params(fallback_loop_blk)[0];
    let i = builder.block_params(fallback_loop_blk)[1];
    let keep_going = builder.ins().fcmp(FloatCC::LessThan, i, bound_f64);
    builder
        .ins()
        .brif(keep_going, fallback_body_blk, &[acc, i], done_blk, &[acc]);

    builder.switch_to_block(fallback_body_blk);
    let body_acc = builder.block_params(fallback_body_blk)[0];
    let body_i = builder.block_params(fallback_body_blk)[1];
    let body_i_i64 = builder.ins().fcvt_to_sint_sat(I64, body_i);
    let term_i64 = emit_branch_mix_term_i64(builder, body_i_i64, bound_f64);
    let term = builder.ins().fcvt_from_sint(F64, term_i64);
    let next_acc = builder.ins().fadd(body_acc, term);
    let one_f64 = builder.ins().f64const(1.0);
    let next_i = builder.ins().fadd(body_i, one_f64);
    builder.ins().jump(fallback_loop_blk, &[next_acc, next_i]);

    builder.switch_to_block(done_blk);
    builder.seal_block(fallback_loop_blk);
    builder.seal_block(fallback_body_blk);
    builder.seal_block(done_blk);
    builder.block_params(done_blk)[0]
}

pub(super) fn emit_branch_mix_prefix_sum_i64(
    builder: &mut FunctionBuilder,
    upto: ClValue,
    bound_limit: ClValue,
) -> ClValue {
    let zero = builder.ins().iconst(I64, 0);
    let one = builder.ins().iconst(I64, 1);
    let two = builder.ins().iconst(I64, 2);
    let three = builder.ins().iconst(I64, 3);
    let six = builder.ins().iconst(I64, 6);
    let ten = builder.ins().iconst(I64, 10);
    let neg_fifty_five = builder.ins().iconst(I64, -55);

    let active = builder
        .ins()
        .icmp(IntCC::SignedGreaterThanOrEqual, upto, zero);
    let m = builder.ins().select(active, upto, zero);

    let m_plus_one = builder.ins().iadd(m, one);
    let m_product = builder.ins().imul(m, m_plus_one);
    let m_sum = builder.ins().sdiv(m_product, two);
    let neg_m_sum = builder.ins().isub(zero, m_sum);
    let gt_ten = builder.ins().icmp(IntCC::SignedGreaterThan, m, ten);
    let sum_0_to_10 = builder.ins().iconst(I64, 55);
    let sum_11_to_m = builder.ins().isub(m_sum, sum_0_to_10);
    let term1_large = builder.ins().iadd(neg_fifty_five, sum_11_to_m);
    let term1 = builder.ins().select(gt_ten, term1_large, neg_m_sum);

    let bound_minus_three = builder.ins().isub(bound_limit, three);
    let upper = emit_i64_min(builder, m, bound_minus_three);
    let upper_ge_three = builder
        .ins()
        .icmp(IntCC::SignedGreaterThanOrEqual, upper, three);
    let upper_plus_one = builder.ins().iadd(upper, one);
    let upper_product = builder.ins().imul(upper, upper_plus_one);
    let upper_sum = builder.ins().sdiv(upper_product, two);
    let three_prefix = builder.ins().iconst(I64, 3);
    let term2_raw = builder.ins().isub(upper_sum, three_prefix);
    let term2 = builder.ins().select(upper_ge_three, term2_raw, zero);

    let div2 = builder.ins().sdiv(m, two);
    let div3 = builder.ins().sdiv(m, three);
    let div6 = builder.ins().sdiv(m, six);
    let div2_plus_div3 = builder.ins().iadd(div2, div3);
    let inclusion_exclusion = builder.ins().isub(div2_plus_div3, div6);
    let multiples = builder.ins().iadd(inclusion_exclusion, one);

    let partial = builder.ins().iadd(term1, term2);
    let total = builder.ins().iadd(partial, multiples);
    builder.ins().select(active, total, zero)
}

pub(super) fn emit_i64_min(builder: &mut FunctionBuilder, a: ClValue, b: ClValue) -> ClValue {
    let a_lt_b = builder.ins().icmp(IntCC::SignedLessThan, a, b);
    builder.ins().select(a_lt_b, a, b)
}

pub(super) fn emit_branch_mix_term_i64(
    builder: &mut FunctionBuilder,
    body_i: ClValue,
    bound_f64: ClValue,
) -> ClValue {
    let zero = builder.ins().iconst(I64, 0);
    let one = builder.ins().iconst(I64, 1);
    let two = builder.ins().iconst(I64, 2);
    let three = builder.ins().iconst(I64, 3);
    let ten = builder.ins().iconst(I64, 10);

    let gt_ten = builder.ins().icmp(IntCC::SignedGreaterThan, body_i, ten);
    let neg_i = builder.ins().isub(zero, body_i);
    let first_term = builder.ins().select(gt_ten, body_i, neg_i);

    let gt_two = builder.ins().icmp(IntCC::SignedGreaterThan, body_i, two);
    let body_i_f64 = builder.ins().fcvt_from_sint(F64, body_i);
    let two_f64 = builder.ins().f64const(2.0);
    let bound_minus_two = builder.ins().fsub(bound_f64, two_f64);
    let lt_n_minus_two = builder
        .ins()
        .fcmp(FloatCC::LessThan, body_i_f64, bound_minus_two);
    let middle_ok = builder.ins().band(gt_two, lt_n_minus_two);
    let second_term = builder.ins().select(middle_ok, body_i, zero);

    let rem2 = builder.ins().urem(body_i, two);
    let even = builder.ins().icmp(IntCC::Equal, rem2, zero);
    let rem3 = builder.ins().urem(body_i, three);
    let div3 = builder.ins().icmp(IntCC::Equal, rem3, zero);
    let mod_ok = builder.ins().bor(even, div3);
    let third_term = builder.ins().select(mod_ok, one, zero);

    let first_second = builder.ins().iadd(first_term, second_term);
    builder.ins().iadd(first_second, third_term)
}

pub(super) fn emit_spectral_row_store_loop(
    builder: &mut FunctionBuilder,
    shape: SpectralRowStoreLoopShape,
    local_vars: &[Variable],
    read_len: ClValue,
    read_data: ClValue,
    write_len: ClValue,
    write_data: ClValue,
    out_ptr: ClValue,
) {
    let recurrence_denominator =
        env_flag_truthy("CRUFT_LEJIT_SPECTRAL_ROW_KERNEL_DENOM_RECURRENCE");
    if env_flag_truthy("CRUFT_LEJIT_SPECTRAL_ROW_KERNEL_CODEQUALITY_PROBE") {
        eprintln!(
            "[spectral-row-kernel-codequality] shape={shape:?} recurrence_denominator={recurrence_denominator} inner_carried=[inner_i64,acc,denom,step] hot_ops_per_element=load_f64+fdiv+fmul+fadd+iadd+fadd_denom+fadd_step branch_per_element=true execute=false next=derive-divide-scheduling-or-region-fusion"
        );
    }
    let m = MemFlags::trusted();
    let zero_i64 = builder.ins().iconst(I64, 0);
    let zero_f64 = builder.ins().f64const(0.0);
    let outer0 = builder.use_var(local_vars[usize::from(shape.outer_slot)]);
    let mut outer_i64 = if builder.func.dfg.value_type(outer0) == I64 {
        outer0
    } else {
        builder.ins().fcvt_to_sint_sat(I64, outer0)
    };
    let data_present = builder.ins().icmp(IntCC::NotEqual, read_data, zero_i64);
    let write_present = builder.ins().icmp(IntCC::NotEqual, write_data, zero_i64);
    let len_ok = builder
        .ins()
        .icmp(IntCC::UnsignedLessThanOrEqual, read_len, write_len);
    let guard = builder.ins().band(data_present, write_present);
    let guard = builder.ins().band(guard, len_ok);

    let outer_chk_blk = builder.create_block();
    let outer_body_blk = builder.create_block();
    let inner_chk_blk = builder.create_block();
    let inner_body_blk = builder.create_block();
    let after_inner_blk = builder.create_block();
    let done_blk = builder.create_block();
    let one_f64 = builder.ins().f64const(1.0);
    let two_f64 = builder.ins().f64const(2.0);
    let half_f64 = builder.ins().f64const(0.5);
    builder.append_block_param(outer_chk_blk, I64);
    builder.append_block_param(outer_body_blk, I64);
    builder.append_block_param(inner_chk_blk, I64);
    builder.append_block_param(inner_chk_blk, F64);
    builder.append_block_param(inner_chk_blk, F64);
    builder.append_block_param(inner_chk_blk, F64);
    builder.append_block_param(inner_body_blk, I64);
    builder.append_block_param(inner_body_blk, F64);
    builder.append_block_param(inner_body_blk, F64);
    builder.append_block_param(inner_body_blk, F64);
    builder.append_block_param(after_inner_blk, I64);
    builder.append_block_param(after_inner_blk, F64);
    builder.append_block_param(done_blk, I64);
    builder.append_block_param(done_blk, F64);
    builder.append_block_param(done_blk, I64);
    builder.ins().brif(
        guard,
        outer_chk_blk,
        &[outer_i64],
        done_blk,
        &[outer_i64, zero_f64, zero_i64],
    );

    builder.switch_to_block(outer_chk_blk);
    outer_i64 = builder.block_params(outer_chk_blk)[0];
    let more_rows = builder
        .ins()
        .icmp(IntCC::UnsignedLessThan, outer_i64, read_len);
    builder.ins().brif(
        more_rows,
        outer_body_blk,
        &[outer_i64],
        done_blk,
        &[outer_i64, zero_f64, read_len],
    );

    builder.switch_to_block(outer_body_blk);
    let row_i64 = builder.block_params(outer_body_blk)[0];
    let row_f64 = builder.ins().fcvt_from_sint(F64, row_i64);
    let row_plus_one = builder.ins().fadd(row_f64, one_f64);
    let row_product = builder.ins().fmul(row_f64, row_plus_one);
    let row_triangular = builder.ins().fmul(row_product, half_f64);
    let denom0 = if shape.transposed_call {
        builder.ins().fadd(row_triangular, one_f64)
    } else {
        let with_row = builder.ins().fadd(row_triangular, row_f64);
        builder.ins().fadd(with_row, one_f64)
    };
    let step0 = if shape.transposed_call {
        builder.ins().fadd(row_f64, two_f64)
    } else {
        builder.ins().fadd(row_f64, one_f64)
    };
    builder
        .ins()
        .jump(inner_chk_blk, &[zero_i64, zero_f64, denom0, step0]);

    builder.switch_to_block(inner_chk_blk);
    let inner_i64 = builder.block_params(inner_chk_blk)[0];
    let acc = builder.block_params(inner_chk_blk)[1];
    let denom = builder.block_params(inner_chk_blk)[2];
    let step = builder.block_params(inner_chk_blk)[3];
    let more_inner = builder
        .ins()
        .icmp(IntCC::UnsignedLessThan, inner_i64, read_len);
    builder.ins().brif(
        more_inner,
        inner_body_blk,
        &[inner_i64, acc, denom, step],
        after_inner_blk,
        &[row_i64, acc],
    );

    builder.switch_to_block(inner_body_blk);
    let inner_i64 = builder.block_params(inner_body_blk)[0];
    let acc = builder.block_params(inner_body_blk)[1];
    let denom = builder.block_params(inner_body_blk)[2];
    let step = builder.block_params(inner_body_blk)[3];
    let read = crate::stub_aarch64::emit_packed_array_read_inbounds_from_meta(
        builder, inner_i64, read_data, m,
    );
    let next_inner = builder.ins().iadd_imm(inner_i64, 1);
    let next_denom = builder.ins().fadd(denom, step);
    let next_step = builder.ins().fadd(step, one_f64);
    let a = if recurrence_denominator {
        builder.ins().fdiv(one_f64, denom)
    } else {
        let inner_f64 = builder.ins().fcvt_from_sint(F64, inner_i64);
        if shape.transposed_call {
            emit_arg0_arg1_spectral_norm_a(builder, inner_f64, row_f64)
        } else {
            emit_arg0_arg1_spectral_norm_a(builder, row_f64, inner_f64)
        }
    };
    let product = builder.ins().fmul(a, read);
    let next_acc = builder.ins().fadd(acc, product);
    builder.ins().jump(
        inner_chk_blk,
        &[next_inner, next_acc, next_denom, next_step],
    );

    builder.switch_to_block(after_inner_blk);
    let row_i64 = builder.block_params(after_inner_blk)[0];
    let acc = builder.block_params(after_inner_blk)[1];
    let write_addr = builder.ins().imul_imm(row_i64, 8);
    let write_addr = builder.ins().iadd(write_data, write_addr);
    builder.ins().store(m, acc, write_addr, 0);
    let next_row = builder.ins().iadd_imm(row_i64, 1);
    builder.ins().jump(outer_chk_blk, &[next_row]);

    builder.switch_to_block(done_blk);
    let final_outer = builder.block_params(done_blk)[0];
    let final_acc = builder.block_params(done_blk)[1];
    let final_inner = builder.block_params(done_blk)[2];
    let final_outer_f64 = builder.ins().fcvt_from_sint(F64, final_outer);
    let final_inner_f64 = builder.ins().fcvt_from_sint(F64, final_inner);
    builder
        .ins()
        .store(m, final_outer_f64, out_ptr, i32::from(shape.outer_slot) * 8);
    builder
        .ins()
        .store(m, final_acc, out_ptr, i32::from(shape.accumulator_slot) * 8);
    builder
        .ins()
        .store(m, final_inner_f64, out_ptr, i32::from(shape.inner_slot) * 8);
    builder.ins().return_(&[zero_f64]);
    builder.seal_block(outer_chk_blk);
    builder.seal_block(outer_body_blk);
    builder.seal_block(inner_chk_blk);
    builder.seal_block(inner_body_blk);
    builder.seal_block(after_inner_blk);
    builder.seal_block(done_blk);
}

pub(super) fn emit_spectral_row_store_loop_if_ready(
    builder: &mut FunctionBuilder,
    shape: SpectralRowStoreLoopShape,
    local_vars: &[Variable],
    packed_leaf_fact_vars: &std::collections::HashMap<u16, (Variable, Variable)>,
    osr_arr_ptr_var: Option<Variable>,
    trace: bool,
) -> bool {
    let (Some((read_data_var, read_len_var)), Some((write_data_var, write_len_var))) = (
        packed_leaf_fact_vars
            .get(&shape.read_receiver_slot)
            .copied(),
        packed_leaf_fact_vars
            .get(&shape.write_receiver_slot)
            .copied(),
    ) else {
        if trace {
            eprintln!(
                "[spectral-row-store-loop] skipped missing packed metadata shape={shape:?} execute=false next=publish-write-receiver-packed-metadata"
            );
        }
        return false;
    };
    let read_data = builder.use_var(read_data_var);
    let read_len = builder.use_var(read_len_var);
    let write_data = builder.use_var(write_data_var);
    let write_len = builder.use_var(write_len_var);
    let out_ptr = builder.use_var(osr_arr_ptr_var.expect("spectral row loop requires out ptr"));
    emit_spectral_row_store_loop(
        builder, shape, local_vars, read_len, read_data, write_len, write_data, out_ptr,
    );
    if trace {
        eprintln!(
            "[spectral-row-store-loop] emitted shape={shape:?} execute=true next=prove-scale-parity-and-cost"
        );
    }
    true
}

pub(super) fn emit_spectral_row_store_subroutine(
    builder: &mut FunctionBuilder,
    transposed_call: bool,
    write_receiver_bits: ClValue,
    read_len: ClValue,
    read_data: ClValue,
    write_len: ClValue,
    write_data: ClValue,
    layout: &crate::deopt::InlineIcLayout,
) -> ClValue {
    let recurrence_denominator =
        env_flag_truthy("CRUFT_LEJIT_SPECTRAL_ROW_KERNEL_DENOM_RECURRENCE");
    let m = MemFlags::trusted();
    let zero_i64 = builder.ins().iconst(I64, 0);
    let one_i64 = builder.ins().iconst(I64, 1);
    let zero_f64 = builder.ins().f64const(0.0);
    let one_f64 = builder.ins().f64const(1.0);
    let two_f64 = builder.ins().f64const(2.0);
    let half_f64 = builder.ins().f64const(0.5);

    let data_present = builder.ins().icmp(IntCC::NotEqual, read_data, zero_i64);
    let write_present = builder.ins().icmp(IntCC::NotEqual, write_data, zero_i64);
    let len_ok = builder
        .ins()
        .icmp(IntCC::UnsignedLessThanOrEqual, read_len, write_len);
    let guard = builder.ins().band(data_present, write_present);
    let guard = builder.ins().band(guard, len_ok);

    let outer_chk_blk = builder.create_block();
    let outer_body_blk = builder.create_block();
    let inner_chk_blk = builder.create_block();
    let inner_body_blk = builder.create_block();
    let after_inner_blk = builder.create_block();
    let done_blk = builder.create_block();
    let cont_blk = builder.create_block();
    builder.append_block_param(outer_chk_blk, I64);
    builder.append_block_param(outer_body_blk, I64);
    builder.append_block_param(inner_chk_blk, I64);
    builder.append_block_param(inner_chk_blk, F64);
    builder.append_block_param(inner_chk_blk, F64);
    builder.append_block_param(inner_chk_blk, F64);
    builder.append_block_param(inner_body_blk, I64);
    builder.append_block_param(inner_body_blk, F64);
    builder.append_block_param(inner_body_blk, F64);
    builder.append_block_param(inner_body_blk, F64);
    builder.append_block_param(after_inner_blk, I64);
    builder.append_block_param(after_inner_blk, F64);
    builder.append_block_param(done_blk, I64);
    builder.append_block_param(cont_blk, I64);

    builder
        .ins()
        .brif(guard, outer_chk_blk, &[zero_i64], cont_blk, &[zero_i64]);

    builder.switch_to_block(outer_chk_blk);
    let row_i64 = builder.block_params(outer_chk_blk)[0];
    let (_, write_obj_addr) = emit_inline_array_object_addr(builder, write_receiver_bits, layout);
    let false_i8 = builder.ins().iconst(cranelift_codegen::ir::types::I8, 0);
    builder.ins().store(
        m,
        false_i8,
        write_obj_addr,
        layout.object_array_packed_all_safe_i64_off,
    );
    builder.ins().store(
        m,
        false_i8,
        write_obj_addr,
        layout.object_dense_i64_sidecar_valid_off,
    );
    let more_rows = builder
        .ins()
        .icmp(IntCC::UnsignedLessThan, row_i64, read_len);
    builder
        .ins()
        .brif(more_rows, outer_body_blk, &[row_i64], done_blk, &[row_i64]);

    builder.switch_to_block(outer_body_blk);
    let row_i64 = builder.block_params(outer_body_blk)[0];
    let row_f64 = builder.ins().fcvt_from_sint(F64, row_i64);
    let row_plus_one = builder.ins().fadd(row_f64, one_f64);
    let row_product = builder.ins().fmul(row_f64, row_plus_one);
    let row_triangular = builder.ins().fmul(row_product, half_f64);
    let denom0 = if transposed_call {
        builder.ins().fadd(row_triangular, one_f64)
    } else {
        let with_row = builder.ins().fadd(row_triangular, row_f64);
        builder.ins().fadd(with_row, one_f64)
    };
    let step0 = if transposed_call {
        builder.ins().fadd(row_f64, two_f64)
    } else {
        builder.ins().fadd(row_f64, one_f64)
    };
    builder
        .ins()
        .jump(inner_chk_blk, &[zero_i64, zero_f64, denom0, step0]);

    builder.switch_to_block(inner_chk_blk);
    let inner_i64 = builder.block_params(inner_chk_blk)[0];
    let acc = builder.block_params(inner_chk_blk)[1];
    let denom = builder.block_params(inner_chk_blk)[2];
    let step = builder.block_params(inner_chk_blk)[3];
    let more_inner = builder
        .ins()
        .icmp(IntCC::UnsignedLessThan, inner_i64, read_len);
    builder.ins().brif(
        more_inner,
        inner_body_blk,
        &[inner_i64, acc, denom, step],
        after_inner_blk,
        &[row_i64, acc],
    );

    builder.switch_to_block(inner_body_blk);
    let inner_i64 = builder.block_params(inner_body_blk)[0];
    let acc = builder.block_params(inner_body_blk)[1];
    let denom = builder.block_params(inner_body_blk)[2];
    let step = builder.block_params(inner_body_blk)[3];
    let read = crate::stub_aarch64::emit_packed_array_read_inbounds_from_meta(
        builder, inner_i64, read_data, m,
    );
    let next_inner = builder.ins().iadd(inner_i64, one_i64);
    let next_denom = builder.ins().fadd(denom, step);
    let next_step = builder.ins().fadd(step, one_f64);
    let row_f64 = builder.ins().fcvt_from_sint(F64, row_i64);
    let a = if recurrence_denominator {
        builder.ins().fdiv(one_f64, denom)
    } else {
        let inner_f64 = builder.ins().fcvt_from_sint(F64, inner_i64);
        if transposed_call {
            emit_arg0_arg1_spectral_norm_a(builder, inner_f64, row_f64)
        } else {
            emit_arg0_arg1_spectral_norm_a(builder, row_f64, inner_f64)
        }
    };
    let product = builder.ins().fmul(a, read);
    let next_acc = builder.ins().fadd(acc, product);
    builder.ins().jump(
        inner_chk_blk,
        &[next_inner, next_acc, next_denom, next_step],
    );

    builder.switch_to_block(after_inner_blk);
    let row_i64 = builder.block_params(after_inner_blk)[0];
    let acc = builder.block_params(after_inner_blk)[1];
    let write_addr = builder.ins().imul_imm(row_i64, 8);
    let write_addr = builder.ins().iadd(write_data, write_addr);
    builder.ins().store(m, acc, write_addr, 0);
    let next_row = builder.ins().iadd(row_i64, one_i64);
    builder.ins().jump(outer_chk_blk, &[next_row]);

    builder.switch_to_block(done_blk);
    builder.seal_block(done_blk);
    let ok = builder.ins().iconst(I64, 1);
    builder.ins().jump(cont_blk, &[ok]);

    builder.switch_to_block(cont_blk);
    builder.seal_block(outer_chk_blk);
    builder.seal_block(outer_body_blk);
    builder.seal_block(inner_chk_blk);
    builder.seal_block(inner_body_blk);
    builder.seal_block(after_inner_blk);
    builder.seal_block(cont_blk);
    builder.block_params(cont_blk)[0]
}

pub(super) fn emit_spectral_row_store_pair_entry_transaction(
    builder: &mut FunctionBuilder,
    shape: SpectralRowStoreLoopShape,
    _read_object_payload: ClValue,
    write_object_payload: ClValue,
    read_data: ClValue,
    write_data: ClValue,
    common_length: ClValue,
    layout: &crate::deopt::InlineIcLayout,
) -> ClValue {
    emit_spectral_row_store_subroutine(
        builder,
        shape.transposed_call,
        write_object_payload,
        common_length,
        read_data,
        common_length,
        write_data,
        layout,
    )
}

pub(super) fn emit_packed_array_unrolled_scalar_loop(
    builder: &mut FunctionBuilder,
    shape: PackedArrayUnrolledScalarLoopShape,
    local_vars: &[Variable],
    packed_len: ClValue,
    packed_data: ClValue,
    unroll_factor: i64,
    grouped_accumulator: bool,
) -> ClValue {
    let zero = builder.ins().iconst(I64, 0);
    let has_data = builder.ins().icmp(IntCC::NotEqual, packed_data, zero);
    let m = MemFlags::trusted();

    match shape {
        PackedArrayUnrolledScalarLoopShape::Affine {
            accumulator_slot,
            induction_slot,
            bound_const,
            mask_const,
            ..
        } => {
            let acc0 = builder.use_var(local_vars[usize::from(accumulator_slot)]);
            let i0 = builder.use_var(local_vars[usize::from(induction_slot)]);
            let bound = builder.ins().iconst(I64, bound_const);
            let mask = builder.ins().iconst(I64, mask_const);
            let unroll = builder.ins().iconst(I64, unroll_factor);
            let max_index = builder.ins().iconst(I64, mask_const);
            let max_index_in_bounds =
                builder
                    .ins()
                    .icmp(IntCC::UnsignedLessThan, max_index, packed_len);
            let guard = builder.ins().band(has_data, max_index_in_bounds);

            let fast_blk = builder.create_block();
            let done_blk = builder.create_block();
            let unroll_chk_blk = builder.create_block();
            let unroll_body_blk = builder.create_block();
            let tail_chk_blk = builder.create_block();
            let tail_body_blk = builder.create_block();
            builder.append_block_param(unroll_chk_blk, I64);
            builder.append_block_param(unroll_chk_blk, I64);
            builder.append_block_param(unroll_body_blk, I64);
            builder.append_block_param(unroll_body_blk, I64);
            builder.append_block_param(tail_chk_blk, I64);
            builder.append_block_param(tail_chk_blk, I64);
            builder.append_block_param(tail_body_blk, I64);
            builder.append_block_param(tail_body_blk, I64);
            builder.append_block_param(done_blk, I64);
            builder.ins().brif(guard, fast_blk, &[], done_blk, &[acc0]);

            builder.switch_to_block(fast_blk);
            builder.seal_block(fast_blk);
            builder.ins().jump(unroll_chk_blk, &[acc0, i0]);

            builder.switch_to_block(unroll_chk_blk);
            let acc = builder.block_params(unroll_chk_blk)[0];
            let i = builder.block_params(unroll_chk_blk)[1];
            let i_plus_last = builder.ins().iadd_imm(i, unroll_factor - 1);
            let can_unroll = builder
                .ins()
                .icmp(IntCC::SignedLessThan, i_plus_last, bound);
            builder.ins().brif(
                can_unroll,
                unroll_body_blk,
                &[acc, i],
                tail_chk_blk,
                &[acc, i],
            );

            builder.switch_to_block(unroll_body_blk);
            let carried_acc = builder.block_params(unroll_body_blk)[0];
            let body_i = builder.block_params(unroll_body_blk)[1];
            let mut body_acc = if grouped_accumulator {
                zero
            } else {
                carried_acc
            };
            for offset in 0..unroll_factor {
                let raw_index = if offset == 0 {
                    body_i
                } else {
                    builder.ins().iadd_imm(body_i, offset)
                };
                let index = builder.ins().band(raw_index, mask);
                let val = crate::stub_aarch64::emit_packed_array_read_inbounds_from_meta(
                    builder,
                    index,
                    packed_data,
                    m,
                );
                let val_i64 = builder.ins().fcvt_to_sint_sat(I64, val);
                body_acc = builder.ins().iadd(body_acc, val_i64);
            }
            if grouped_accumulator {
                body_acc = builder.ins().iadd(carried_acc, body_acc);
            }
            let next_i = builder.ins().iadd(body_i, unroll);
            builder.ins().jump(unroll_chk_blk, &[body_acc, next_i]);

            builder.switch_to_block(tail_chk_blk);
            let tail_acc = builder.block_params(tail_chk_blk)[0];
            let tail_i = builder.block_params(tail_chk_blk)[1];
            let keep_going = builder.ins().icmp(IntCC::SignedLessThan, tail_i, bound);
            builder.ins().brif(
                keep_going,
                tail_body_blk,
                &[tail_acc, tail_i],
                done_blk,
                &[tail_acc],
            );

            builder.switch_to_block(tail_body_blk);
            let body_acc = builder.block_params(tail_body_blk)[0];
            let body_i = builder.block_params(tail_body_blk)[1];
            let index = builder.ins().band(body_i, mask);
            let val = crate::stub_aarch64::emit_packed_array_read_inbounds_from_meta(
                builder,
                index,
                packed_data,
                m,
            );
            let val_i64 = builder.ins().fcvt_to_sint_sat(I64, val);
            let next_acc = builder.ins().iadd(body_acc, val_i64);
            let next_i = builder.ins().iadd_imm(body_i, 1);
            builder.ins().jump(tail_chk_blk, &[next_acc, next_i]);

            builder.switch_to_block(done_blk);
            builder.seal_block(unroll_chk_blk);
            builder.seal_block(unroll_body_blk);
            builder.seal_block(tail_chk_blk);
            builder.seal_block(tail_body_blk);
            builder.seal_block(done_blk);
            let done_acc = builder.block_params(done_blk)[0];
            builder.ins().fcvt_from_sint(F64, done_acc)
        }
        PackedArrayUnrolledScalarLoopShape::Computed {
            accumulator_slot,
            state_slot,
            induction_slot,
            bound_const,
            step_const,
            mask_const,
            ..
        } => {
            let acc0 = builder.use_var(local_vars[usize::from(accumulator_slot)]);
            let j0 = builder.use_var(local_vars[usize::from(state_slot)]);
            let i0 = builder.use_var(local_vars[usize::from(induction_slot)]);
            let bound = builder.ins().iconst(I64, bound_const);
            let step = builder.ins().iconst(I64, step_const);
            let mask = builder.ins().iconst(I64, mask_const);
            let unroll = builder.ins().iconst(I64, unroll_factor);
            let max_index = builder.ins().iconst(I64, mask_const);
            let max_index_in_bounds =
                builder
                    .ins()
                    .icmp(IntCC::UnsignedLessThan, max_index, packed_len);
            let guard = builder.ins().band(has_data, max_index_in_bounds);

            let fast_blk = builder.create_block();
            let done_blk = builder.create_block();
            let unroll_chk_blk = builder.create_block();
            let unroll_body_blk = builder.create_block();
            let tail_chk_blk = builder.create_block();
            let tail_body_blk = builder.create_block();
            builder.append_block_param(unroll_chk_blk, I64);
            builder.append_block_param(unroll_chk_blk, I64);
            builder.append_block_param(unroll_chk_blk, I64);
            builder.append_block_param(unroll_body_blk, I64);
            builder.append_block_param(unroll_body_blk, I64);
            builder.append_block_param(unroll_body_blk, I64);
            builder.append_block_param(tail_chk_blk, I64);
            builder.append_block_param(tail_chk_blk, I64);
            builder.append_block_param(tail_chk_blk, I64);
            builder.append_block_param(tail_body_blk, I64);
            builder.append_block_param(tail_body_blk, I64);
            builder.append_block_param(tail_body_blk, I64);
            builder.append_block_param(done_blk, I64);
            builder.ins().brif(guard, fast_blk, &[], done_blk, &[acc0]);

            builder.switch_to_block(fast_blk);
            builder.seal_block(fast_blk);
            builder.ins().jump(unroll_chk_blk, &[acc0, i0, j0]);

            builder.switch_to_block(unroll_chk_blk);
            let acc = builder.block_params(unroll_chk_blk)[0];
            let i = builder.block_params(unroll_chk_blk)[1];
            let j = builder.block_params(unroll_chk_blk)[2];
            let i_plus_last = builder.ins().iadd_imm(i, unroll_factor - 1);
            let can_unroll = builder
                .ins()
                .icmp(IntCC::SignedLessThan, i_plus_last, bound);
            builder.ins().brif(
                can_unroll,
                unroll_body_blk,
                &[acc, i, j],
                tail_chk_blk,
                &[acc, i, j],
            );

            builder.switch_to_block(unroll_body_blk);
            let carried_acc = builder.block_params(unroll_body_blk)[0];
            let body_i = builder.block_params(unroll_body_blk)[1];
            let mut body_j = builder.block_params(unroll_body_blk)[2];
            let mut body_acc = if grouped_accumulator {
                zero
            } else {
                carried_acc
            };
            for _ in 0..unroll_factor {
                let advanced = builder.ins().iadd(body_j, step);
                body_j = builder.ins().band(advanced, mask);
                let val = crate::stub_aarch64::emit_packed_array_read_inbounds_from_meta(
                    builder,
                    body_j,
                    packed_data,
                    m,
                );
                let val_i64 = builder.ins().fcvt_to_sint_sat(I64, val);
                body_acc = builder.ins().iadd(body_acc, val_i64);
            }
            if grouped_accumulator {
                body_acc = builder.ins().iadd(carried_acc, body_acc);
            }
            let next_i = builder.ins().iadd(body_i, unroll);
            builder
                .ins()
                .jump(unroll_chk_blk, &[body_acc, next_i, body_j]);

            builder.switch_to_block(tail_chk_blk);
            let tail_acc = builder.block_params(tail_chk_blk)[0];
            let tail_i = builder.block_params(tail_chk_blk)[1];
            let tail_j = builder.block_params(tail_chk_blk)[2];
            let keep_going = builder.ins().icmp(IntCC::SignedLessThan, tail_i, bound);
            builder.ins().brif(
                keep_going,
                tail_body_blk,
                &[tail_acc, tail_i, tail_j],
                done_blk,
                &[tail_acc],
            );

            builder.switch_to_block(tail_body_blk);
            let body_acc = builder.block_params(tail_body_blk)[0];
            let body_i = builder.block_params(tail_body_blk)[1];
            let body_j = builder.block_params(tail_body_blk)[2];
            let advanced = builder.ins().iadd(body_j, step);
            let next_j = builder.ins().band(advanced, mask);
            let val = crate::stub_aarch64::emit_packed_array_read_inbounds_from_meta(
                builder,
                next_j,
                packed_data,
                m,
            );
            let val_i64 = builder.ins().fcvt_to_sint_sat(I64, val);
            let next_acc = builder.ins().iadd(body_acc, val_i64);
            let next_i = builder.ins().iadd_imm(body_i, 1);
            builder
                .ins()
                .jump(tail_chk_blk, &[next_acc, next_i, next_j]);

            builder.switch_to_block(done_blk);
            builder.seal_block(unroll_chk_blk);
            builder.seal_block(unroll_body_blk);
            builder.seal_block(tail_chk_blk);
            builder.seal_block(tail_body_blk);
            builder.seal_block(done_blk);
            let done_acc = builder.block_params(done_blk)[0];
            builder.ins().fcvt_from_sint(F64, done_acc)
        }
    }
}

fn emit_packed_periodic_affine_closed_form(
    builder: &mut FunctionBuilder,
    descriptor: PackedPeriodicLoopDescriptor,
    local_vars: &[Variable],
    packed_len: ClValue,
    packed_data: ClValue,
) -> Option<ClValue> {
    let PackedPeriodicLoopDescriptor::AffineMask {
        accumulator_slot,
        induction_slot,
        bound_const,
        mask_const,
        period_len,
        ..
    } = descriptor
    else {
        return None;
    };
    if period_len != 8 || mask_const != 7 {
        return None;
    }

    let m = MemFlags::trusted();
    let zero = builder.ins().iconst(I64, 0);
    let acc0 = builder.use_var(local_vars[usize::from(accumulator_slot)]);
    let i0 = builder.use_var(local_vars[usize::from(induction_slot)]);
    let bound = builder.ins().iconst(I64, bound_const);
    let max_index = builder.ins().iconst(I64, mask_const);
    let has_data = builder.ins().icmp(IntCC::NotEqual, packed_data, zero);
    let max_index_in_bounds = builder
        .ins()
        .icmp(IntCC::UnsignedLessThan, max_index, packed_len);
    let start_in_range = builder.ins().icmp(IntCC::SignedLessThanOrEqual, i0, bound);
    let data_and_bounds = builder.ins().band(has_data, max_index_in_bounds);
    let guard = builder.ins().band(data_and_bounds, start_in_range);

    let fast_blk = builder.create_block();
    let tail_chk_blk = builder.create_block();
    let tail_body_blk = builder.create_block();
    let done_blk = builder.create_block();
    builder.append_block_param(tail_chk_blk, I64);
    builder.append_block_param(tail_chk_blk, I64);
    builder.append_block_param(tail_chk_blk, I64);
    builder.append_block_param(tail_body_blk, I64);
    builder.append_block_param(tail_body_blk, I64);
    builder.append_block_param(tail_body_blk, I64);
    builder.append_block_param(done_blk, I64);
    builder.ins().brif(guard, fast_blk, &[], done_blk, &[acc0]);

    builder.switch_to_block(fast_blk);
    builder.seal_block(fast_blk);
    let mut period_sum = zero;
    for index in 0..8 {
        let index_v = builder.ins().iconst(I64, index);
        let val = crate::stub_aarch64::emit_packed_array_read_inbounds_from_meta(
            builder,
            index_v,
            packed_data,
            m,
        );
        let val_i64 = builder.ins().fcvt_to_sint_sat(I64, val);
        period_sum = builder.ins().iadd(period_sum, val_i64);
    }
    let remaining = builder.ins().isub(bound, i0);
    let period = builder.ins().iconst(I64, period_len);
    let full_cycles = builder.ins().udiv(remaining, period);
    let covered = builder.ins().imul(full_cycles, period);
    let rem_count = builder.ins().isub(remaining, covered);
    let period_delta = builder.ins().imul(full_cycles, period_sum);
    let base_acc = builder.ins().iadd(acc0, period_delta);
    builder
        .ins()
        .jump(tail_chk_blk, &[base_acc, zero, rem_count]);

    builder.switch_to_block(tail_chk_blk);
    let acc = builder.block_params(tail_chk_blk)[0];
    let tail_idx = builder.block_params(tail_chk_blk)[1];
    let rem = builder.block_params(tail_chk_blk)[2];
    let keep_going = builder.ins().icmp(IntCC::UnsignedLessThan, tail_idx, rem);
    builder.ins().brif(
        keep_going,
        tail_body_blk,
        &[acc, tail_idx, rem],
        done_blk,
        &[acc],
    );

    builder.switch_to_block(tail_body_blk);
    let body_acc = builder.block_params(tail_body_blk)[0];
    let body_tail_idx = builder.block_params(tail_body_blk)[1];
    let body_rem = builder.block_params(tail_body_blk)[2];
    let raw_index = builder.ins().iadd(i0, body_tail_idx);
    let mask = builder.ins().iconst(I64, mask_const);
    let index = builder.ins().band(raw_index, mask);
    let val = crate::stub_aarch64::emit_packed_array_read_inbounds_from_meta(
        builder,
        index,
        packed_data,
        m,
    );
    let val_i64 = builder.ins().fcvt_to_sint_sat(I64, val);
    let next_acc = builder.ins().iadd(body_acc, val_i64);
    let one = builder.ins().iconst(I64, 1);
    let next_tail_idx = builder.ins().iadd(body_tail_idx, one);
    builder
        .ins()
        .jump(tail_chk_blk, &[next_acc, next_tail_idx, body_rem]);

    builder.switch_to_block(done_blk);
    builder.seal_block(tail_chk_blk);
    builder.seal_block(tail_body_blk);
    builder.seal_block(done_blk);
    let done_acc = builder.block_params(done_blk)[0];
    Some(builder.ins().fcvt_from_sint(F64, done_acc))
}

pub(super) fn emit_packed_periodic_closed_form(
    builder: &mut FunctionBuilder,
    descriptor: PackedPeriodicLoopDescriptor,
    local_vars: &[Variable],
    packed_len: ClValue,
    packed_data: ClValue,
) -> Option<ClValue> {
    match descriptor {
        PackedPeriodicLoopDescriptor::AffineMask { .. } => emit_packed_periodic_affine_closed_form(
            builder,
            descriptor,
            local_vars,
            packed_len,
            packed_data,
        ),
        PackedPeriodicLoopDescriptor::ComputedMask { .. } => {
            emit_packed_periodic_computed_closed_form(
                builder,
                descriptor,
                local_vars,
                packed_len,
                packed_data,
            )
        }
    }
}

fn emit_packed_periodic_computed_closed_form(
    builder: &mut FunctionBuilder,
    descriptor: PackedPeriodicLoopDescriptor,
    local_vars: &[Variable],
    packed_len: ClValue,
    packed_data: ClValue,
) -> Option<ClValue> {
    let PackedPeriodicLoopDescriptor::ComputedMask {
        accumulator_slot,
        state_slot,
        induction_slot,
        bound_const,
        step_const,
        mask_const,
        period_len,
        ..
    } = descriptor
    else {
        return None;
    };
    if period_len != 16 || mask_const != 15 || step_const != 5 {
        return None;
    }

    let m = MemFlags::trusted();
    let zero = builder.ins().iconst(I64, 0);
    let acc0 = builder.use_var(local_vars[usize::from(accumulator_slot)]);
    let state0 = builder.use_var(local_vars[usize::from(state_slot)]);
    let i0 = builder.use_var(local_vars[usize::from(induction_slot)]);
    let bound = builder.ins().iconst(I64, bound_const);
    let max_index = builder.ins().iconst(I64, mask_const);
    let has_data = builder.ins().icmp(IntCC::NotEqual, packed_data, zero);
    let max_index_in_bounds = builder
        .ins()
        .icmp(IntCC::UnsignedLessThan, max_index, packed_len);
    let start_in_range = builder.ins().icmp(IntCC::SignedLessThanOrEqual, i0, bound);
    let data_and_bounds = builder.ins().band(has_data, max_index_in_bounds);
    let guard = builder.ins().band(data_and_bounds, start_in_range);

    let fast_blk = builder.create_block();
    let tail_chk_blk = builder.create_block();
    let tail_body_blk = builder.create_block();
    let done_blk = builder.create_block();
    builder.append_block_param(tail_chk_blk, I64);
    builder.append_block_param(tail_chk_blk, I64);
    builder.append_block_param(tail_chk_blk, I64);
    builder.append_block_param(tail_chk_blk, I64);
    builder.append_block_param(tail_body_blk, I64);
    builder.append_block_param(tail_body_blk, I64);
    builder.append_block_param(tail_body_blk, I64);
    builder.append_block_param(tail_body_blk, I64);
    builder.append_block_param(done_blk, I64);
    builder.ins().brif(guard, fast_blk, &[], done_blk, &[acc0]);

    builder.switch_to_block(fast_blk);
    builder.seal_block(fast_blk);
    let mut period_sum = zero;
    for index in 0..16 {
        let index_v = builder.ins().iconst(I64, index);
        let val = crate::stub_aarch64::emit_packed_array_read_inbounds_from_meta(
            builder,
            index_v,
            packed_data,
            m,
        );
        let val_i64 = builder.ins().fcvt_to_sint_sat(I64, val);
        period_sum = builder.ins().iadd(period_sum, val_i64);
    }
    let remaining = builder.ins().isub(bound, i0);
    let period = builder.ins().iconst(I64, period_len);
    let full_cycles = builder.ins().udiv(remaining, period);
    let covered = builder.ins().imul(full_cycles, period);
    let rem_count = builder.ins().isub(remaining, covered);
    let period_delta = builder.ins().imul(full_cycles, period_sum);
    let base_acc = builder.ins().iadd(acc0, period_delta);
    builder
        .ins()
        .jump(tail_chk_blk, &[base_acc, state0, zero, rem_count]);

    builder.switch_to_block(tail_chk_blk);
    let acc = builder.block_params(tail_chk_blk)[0];
    let state = builder.block_params(tail_chk_blk)[1];
    let tail_idx = builder.block_params(tail_chk_blk)[2];
    let rem = builder.block_params(tail_chk_blk)[3];
    let keep_going = builder.ins().icmp(IntCC::UnsignedLessThan, tail_idx, rem);
    builder.ins().brif(
        keep_going,
        tail_body_blk,
        &[acc, state, tail_idx, rem],
        done_blk,
        &[acc],
    );

    builder.switch_to_block(tail_body_blk);
    let body_acc = builder.block_params(tail_body_blk)[0];
    let body_state = builder.block_params(tail_body_blk)[1];
    let body_tail_idx = builder.block_params(tail_body_blk)[2];
    let body_rem = builder.block_params(tail_body_blk)[3];
    let step = builder.ins().iconst(I64, step_const);
    let mask = builder.ins().iconst(I64, mask_const);
    let next_state_unmasked = builder.ins().iadd(body_state, step);
    let next_state = builder.ins().band(next_state_unmasked, mask);
    let val = crate::stub_aarch64::emit_packed_array_read_inbounds_from_meta(
        builder,
        next_state,
        packed_data,
        m,
    );
    let val_i64 = builder.ins().fcvt_to_sint_sat(I64, val);
    let next_acc = builder.ins().iadd(body_acc, val_i64);
    let one = builder.ins().iconst(I64, 1);
    let next_tail_idx = builder.ins().iadd(body_tail_idx, one);
    builder.ins().jump(
        tail_chk_blk,
        &[next_acc, next_state, next_tail_idx, body_rem],
    );

    builder.switch_to_block(done_blk);
    builder.seal_block(tail_chk_blk);
    builder.seal_block(tail_body_blk);
    builder.seal_block(done_blk);
    let done_acc = builder.block_params(done_blk)[0];
    Some(builder.ins().fcvt_from_sint(F64, done_acc))
}

pub(super) fn compile_polymorphic_periodic_value_body(
    descriptor: &PolymorphicPeriodicStorebackLoopDescriptor,
    shape_proofs: Vec<StableObjectUpvalueIndexedPropertyShapeProof>,
    ic_site_ids: Vec<crate::stub_aarch64::ICSiteId>,
    ic_site_descriptors: Vec<IcSiteDescriptor>,
) -> Result<CompiledFn, String> {
    let site_id = *ic_site_ids
        .get(descriptor.getprop_site_index)
        .ok_or("poly periodic value body: missing IC site id")?;
    if descriptor.period_const <= 0
        || descriptor.period_const > crate::deopt::POLY_INDEXED_SLOT_MAX_LEN as i64
    {
        return Err(format!(
            "poly periodic value body: unsupported period {}",
            descriptor.period_const
        ));
    }
    let mut flag_builder = settings::builder();
    flag_builder
        .set("use_colocated_libcalls", "false")
        .map_err(|e| format!("flag: {e:?}"))?;
    flag_builder
        .set("is_pic", "false")
        .map_err(|e| format!("flag: {e:?}"))?;
    let default_opt_level = if cfg!(debug_assertions) {
        "none"
    } else {
        "speed"
    };
    let opt_level = cruft_env_var("CRUFT_JIT_OPT").unwrap_or_else(|_| default_opt_level.into());
    flag_builder
        .set("opt_level", &opt_level)
        .map_err(|e| format!("flag: {e:?}"))?;
    let isa_builder = cranelift_native::builder().map_err(|e| format!("isa: {e}"))?;
    let isa = isa_builder
        .finish(settings::Flags::new(flag_builder))
        .map_err(|e| format!("isa: {e:?}"))?;
    let jit_builder = JITBuilder::with_isa(isa, cranelift_module::default_libcall_names());
    let mut module = JITModule::new(jit_builder);
    let mut ctx = module.make_context();
    ctx.func.signature.params.push(AbiParam::new(I64));
    ctx.func.signature.returns.push(AbiParam::new(F64));

    {
        let mut fb_ctx = FunctionBuilderContext::new();
        let mut builder = FunctionBuilder::new(&mut ctx.func, &mut fb_ctx);
        let entry = builder.create_block();
        let period_sum_blk = builder.create_block();
        let period_body_blk = builder.create_block();
        let compute_blk = builder.create_block();
        let tail_chk_blk = builder.create_block();
        let tail_body_blk = builder.create_block();
        let done_blk = builder.create_block();
        builder.append_block_params_for_function_params(entry);
        builder.append_block_param(period_sum_blk, I64);
        builder.append_block_param(period_sum_blk, F64);
        builder.append_block_param(period_body_blk, I64);
        builder.append_block_param(period_body_blk, F64);
        builder.append_block_param(compute_blk, F64);
        builder.append_block_param(tail_chk_blk, F64);
        builder.append_block_param(tail_chk_blk, I64);
        builder.append_block_param(tail_chk_blk, I64);
        builder.append_block_param(tail_body_blk, F64);
        builder.append_block_param(tail_body_blk, I64);
        builder.append_block_param(tail_body_blk, I64);
        builder.append_block_param(done_blk, F64);

        builder.switch_to_block(entry);
        builder.seal_block(entry);
        let m = MemFlags::trusted();
        let arr_ptr = builder.block_params(entry)[0];
        let acc_offset = i32::from(descriptor.accumulator_slot) * 8;
        let ind_offset = i32::from(descriptor.induction_slot) * 8;
        let cursor_offset = descriptor.index_cursor_slot.map(|slot| i32::from(slot) * 8);
        let acc0 = builder.ins().load(F64, m, arr_ptr, acc_offset);
        let i0_f64 = builder.ins().load(F64, m, arr_ptr, ind_offset);
        let i0 = builder.ins().fcvt_to_sint_sat(I64, i0_f64);
        let cursor0 = if let Some(offset) = cursor_offset {
            let cursor0_f64 = builder.ins().load(F64, m, arr_ptr, offset);
            builder.ins().fcvt_to_sint_sat(I64, cursor0_f64)
        } else {
            i0
        };
        let zero_i = builder.ins().iconst(I64, 0);
        let zero_f = builder.ins().f64const(0.0);
        let period = builder.ins().iconst(I64, descriptor.period_const);
        let bound = builder.ins().iconst(I64, descriptor.bound_const);
        let eight = builder.ins().iconst(I64, 8);
        let one = builder.ins().iconst(I64, 1);
        let value_ptr_addr = builder.ins().iconst(
            I64,
            (crate::deopt::poly_indexed_value_ptr_base_addr() + (site_id as usize) * 8) as i64,
        );
        let value_base = builder.ins().load(I64, m, value_ptr_addr, 0);
        builder.ins().jump(period_sum_blk, &[zero_i, zero_f]);

        builder.switch_to_block(period_sum_blk);
        let ps_index = builder.block_params(period_sum_blk)[0];
        let ps_acc = builder.block_params(period_sum_blk)[1];
        let ps_more = builder
            .ins()
            .icmp(IntCC::UnsignedLessThan, ps_index, period);
        builder.ins().brif(
            ps_more,
            period_body_blk,
            &[ps_index, ps_acc],
            compute_blk,
            &[ps_acc],
        );

        builder.switch_to_block(period_body_blk);
        let body_index = builder.block_params(period_body_blk)[0];
        let body_acc = builder.block_params(period_body_blk)[1];
        let value_off = builder.ins().imul(body_index, eight);
        let value_addr = builder.ins().iadd(value_base, value_off);
        let value_bits = builder.ins().load(I64, m, value_addr, 0);
        let value_f64 =
            builder
                .ins()
                .bitcast(F64, cranelift_codegen::ir::MemFlags::new(), value_bits);
        let next_period_acc = builder.ins().fadd(body_acc, value_f64);
        let next_period_index = builder.ins().iadd(body_index, one);
        builder
            .ins()
            .jump(period_sum_blk, &[next_period_index, next_period_acc]);

        builder.switch_to_block(compute_blk);
        let period_sum = builder.block_params(compute_blk)[0];
        let remaining = builder.ins().isub(bound, i0);
        let full_cycles = builder.ins().udiv(remaining, period);
        let covered = builder.ins().imul(full_cycles, period);
        let rem = builder.ins().isub(remaining, covered);
        let cycles_f = builder.ins().fcvt_from_uint(F64, full_cycles);
        let period_delta = builder.ins().fmul(cycles_f, period_sum);
        let base_acc = builder.ins().fadd(acc0, period_delta);
        builder.ins().jump(tail_chk_blk, &[base_acc, zero_i, rem]);

        builder.switch_to_block(tail_chk_blk);
        let tc_acc = builder.block_params(tail_chk_blk)[0];
        let tc_tail = builder.block_params(tail_chk_blk)[1];
        let tc_rem = builder.block_params(tail_chk_blk)[2];
        let tail_more = builder.ins().icmp(IntCC::UnsignedLessThan, tc_tail, tc_rem);
        builder.ins().brif(
            tail_more,
            tail_body_blk,
            &[tc_acc, tc_tail, tc_rem],
            done_blk,
            &[tc_acc],
        );

        builder.switch_to_block(tail_body_blk);
        let tb_acc = builder.block_params(tail_body_blk)[0];
        let tb_tail = builder.block_params(tail_body_blk)[1];
        let tb_rem = builder.block_params(tail_body_blk)[2];
        let raw_index = builder.ins().iadd(cursor0, tb_tail);
        let table_index = builder.ins().urem(raw_index, period);
        let tail_off = builder.ins().imul(table_index, eight);
        let tail_addr = builder.ins().iadd(value_base, tail_off);
        let tail_bits = builder.ins().load(I64, m, tail_addr, 0);
        let tail_value =
            builder
                .ins()
                .bitcast(F64, cranelift_codegen::ir::MemFlags::new(), tail_bits);
        let next_acc = builder.ins().fadd(tb_acc, tail_value);
        let next_tail = builder.ins().iadd(tb_tail, one);
        builder
            .ins()
            .jump(tail_chk_blk, &[next_acc, next_tail, tb_rem]);

        builder.switch_to_block(done_blk);
        let done_acc = builder.block_params(done_blk)[0];
        let bound_f = builder.ins().fcvt_from_sint(F64, bound);
        builder.ins().store(m, done_acc, arr_ptr, acc_offset);
        builder.ins().store(m, bound_f, arr_ptr, ind_offset);
        if let Some(offset) = cursor_offset {
            let final_cursor_raw = builder.ins().iadd(cursor0, remaining);
            let final_cursor = builder.ins().urem(final_cursor_raw, period);
            let final_cursor_f = builder.ins().fcvt_from_sint(F64, final_cursor);
            builder.ins().store(m, final_cursor_f, arr_ptr, offset);
        }
        builder.ins().return_(&[zero_f]);

        builder.seal_block(period_sum_blk);
        builder.seal_block(period_body_blk);
        builder.seal_block(compute_blk);
        builder.seal_block(tail_chk_blk);
        builder.seal_block(tail_body_blk);
        builder.seal_block(done_blk);
        builder.finalize();
    }

    if env_flag_truthy("CRUFT_JIT_VERIFY_DETAIL") {
        if let Err(errors) = cranelift_codegen::verify_function(&ctx.func, module.isa().flags()) {
            let pretty =
                cranelift_codegen::print_errors::pretty_verifier_error(&ctx.func, None, errors);
            return Err(format!(
                "poly periodic value body verify_function:\n{pretty}\nIR:\n{}",
                ctx.func.display()
            ));
        }
    }
    let id = module
        .declare_function(
            "jit_poly_periodic_value_body",
            Linkage::Export,
            &ctx.func.signature,
        )
        .map_err(|e| format!("declare_function: {e}"))?;
    let ir_dump = format!("{}", ctx.func.display());
    module
        .define_function(id, &mut ctx)
        .map_err(|e| format!("define_function: {e}\nIR:\n{ir_dump}"))?;
    module.clear_context(&mut ctx);
    module
        .finalize_definitions()
        .map_err(|e| format!("finalize_definitions: {e}"))?;
    let code_ptr = module.get_finalized_function(id);
    let func = unsafe { JitFn::ArityOsr(std::mem::transmute::<*const u8, JitFnOsr>(code_ptr)) };
    let leaked = Box::leak(Box::new(module));
    if env_flag_truthy("CRUFT_OSR_TRACE") {
        eprintln!("[poly-periodic-value-body] emitted descriptor={descriptor:?} site_id={site_id}");
    }
    Ok(CompiledFn::generated_osr_defaults(
        GeneratedCompiledFnDefaults {
            func,
            module: leaked,
            typed_i64: false,
            osr_snapshot_live_slots: {
                let mut slots = vec![
                    usize::from(descriptor.accumulator_slot),
                    usize::from(descriptor.induction_slot),
                ];
                if let Some(slot) = descriptor.index_cursor_slot {
                    slots.push(usize::from(slot));
                }
                slots
            },
            osr_storeback_slots: {
                let mut slots = vec![
                    usize::from(descriptor.accumulator_slot),
                    usize::from(descriptor.induction_slot),
                ];
                if let Some(slot) = descriptor.index_cursor_slot {
                    slots.push(usize::from(slot));
                }
                slots
            },
            osr_scalar_payload_slots: Vec::new(),
            osr_scalar_i64_payload_slots: Vec::new(),
            stable_object_upvalue_indexed_property_shape_proofs: shape_proofs,
            ic_site_ids,
            ic_site_descriptors,
            value_number_slots: Vec::new(),
            frame_array_packed_metadata_receiver_slots: Vec::new(),
            packed_read_all_safe_i64_slots: Vec::new(),
        },
    ))
}
