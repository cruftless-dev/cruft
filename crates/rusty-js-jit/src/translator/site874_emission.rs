use cranelift_codegen::ir::condcodes::IntCC;
use cranelift_codegen::ir::types::{F64, I64};
use cranelift_codegen::ir::{AbiParam, FuncRef, InstBuilder, Type, Value as ClValue};
use cranelift_frontend::{FunctionBuilder, Variable};
use cranelift_jit::{JITBuilder, JITModule};
use cranelift_module::{FuncId, Linkage, Module};

use super::deopt_lowering::emit_deopt_if;
use super::domain::LocalDomain;
use super::domain_lowering::domain_value_to_f64;

pub(super) const SITE874_TOKEN_FINALIZATION_STRING_CONSUMERS_SYMBOL: &str =
    "jit_site874_token_finalization_string_consumers";
pub(super) const SITE874_WORD_RUN_CONTINUATION_PACK_SYMBOL: &str =
    "jit_site874_word_run_continuation_pack";
pub(super) const SITE874_TOKEN_FINALIZATION_STRING_CONSUMERS_PARAMS: &[Type] = &[F64];
pub(super) const SITE874_TOKEN_FINALIZATION_STRING_CONSUMERS_RETURNS: &[Type] = &[I64];
pub(super) const SITE874_WORD_RUN_CONTINUATION_PACK_PARAMS: &[Type] = &[F64, F64, F64];
pub(super) const SITE874_WORD_RUN_CONTINUATION_PACK_RETURNS: &[Type] = &[I64];

pub(super) struct Site874HelperFuncRefs {
    pub(super) token_finalization_string_consumers_ref: Option<FuncRef>,
    pub(super) word_run_continuation_pack_ref: Option<FuncRef>,
}

pub(super) fn register_site874_helper_symbols(
    jit_builder: &mut JITBuilder,
    has_token_finalization_aggregate_produce: bool,
    has_word_run_continuation_produce: bool,
) {
    if has_token_finalization_aggregate_produce {
        jit_builder.symbol(
            SITE874_TOKEN_FINALIZATION_STRING_CONSUMERS_SYMBOL,
            crate::deopt::jit_site874_token_finalization_string_consumers as *const u8,
        );
    }
    if has_word_run_continuation_produce {
        jit_builder.symbol(
            SITE874_WORD_RUN_CONTINUATION_PACK_SYMBOL,
            crate::deopt::jit_site874_word_run_continuation_pack as *const u8,
        );
    }
}

pub(super) fn declare_site874_token_finalization_string_consumers(
    module: &mut JITModule,
) -> Result<FuncId, String> {
    let mut sig = module.make_signature();
    sig.params.extend(
        SITE874_TOKEN_FINALIZATION_STRING_CONSUMERS_PARAMS
            .iter()
            .copied()
            .map(AbiParam::new),
    );
    sig.returns.extend(
        SITE874_TOKEN_FINALIZATION_STRING_CONSUMERS_RETURNS
            .iter()
            .copied()
            .map(AbiParam::new),
    );
    module
        .declare_function(
            SITE874_TOKEN_FINALIZATION_STRING_CONSUMERS_SYMBOL,
            Linkage::Import,
            &sig,
        )
        .map_err(|e| format!("declare {SITE874_TOKEN_FINALIZATION_STRING_CONSUMERS_SYMBOL}: {e}"))
}

pub(super) fn declare_site874_word_run_continuation_pack(
    module: &mut JITModule,
) -> Result<FuncId, String> {
    let mut sig = module.make_signature();
    sig.params.extend(
        SITE874_WORD_RUN_CONTINUATION_PACK_PARAMS
            .iter()
            .copied()
            .map(AbiParam::new),
    );
    sig.returns.extend(
        SITE874_WORD_RUN_CONTINUATION_PACK_RETURNS
            .iter()
            .copied()
            .map(AbiParam::new),
    );
    module
        .declare_function(
            SITE874_WORD_RUN_CONTINUATION_PACK_SYMBOL,
            Linkage::Import,
            &sig,
        )
        .map_err(|e| format!("declare {SITE874_WORD_RUN_CONTINUATION_PACK_SYMBOL}: {e}"))
}

pub(super) fn declare_site874_helper_func_refs(
    module: &mut JITModule,
    builder: &mut FunctionBuilder,
    token_finalization_string_consumers_id_opt: Option<FuncId>,
    word_run_continuation_pack_id_opt: Option<FuncId>,
) -> Site874HelperFuncRefs {
    let token_finalization_string_consumers_ref = token_finalization_string_consumers_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let word_run_continuation_pack_ref = word_run_continuation_pack_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));

    Site874HelperFuncRefs {
        token_finalization_string_consumers_ref,
        word_run_continuation_pack_ref,
    }
}

pub(super) fn emit_site874_token_finalization_aggregate_lowering(
    builder: &mut FunctionBuilder,
    local_vars: &[Variable],
    mixed_local_domains: Option<&[LocalDomain]>,
    helper_ref: FuncRef,
    string_literal_ref: Option<FuncRef>,
    token_slot: u16,
    exports_slot: u16,
    functions_slot: u16,
    constants_slot: u16,
    checksum_slot: u16,
) -> Result<(), String> {
    let token_var = local_vars
        .get(usize::from(token_slot))
        .ok_or_else(|| format!("site874 token slot {token_slot} out of range"))?;
    let token_value = builder.use_var(*token_var);
    let token_f64 = if let Some(domains) = mixed_local_domains {
        domain_value_to_f64(builder, token_value, domains[usize::from(token_slot)])
    } else {
        token_value
    };
    let call = builder.ins().call(helper_ref, &[token_f64]);
    let packed = builder.inst_results(call)[0];
    emit_site874_packed_token_aggregate_publication(
        builder,
        local_vars,
        packed,
        exports_slot,
        functions_slot,
        constants_slot,
        checksum_slot,
    )?;

    let empty_token = if let Some(string_literal_ref) = string_literal_ref {
        let ptr = builder.ins().iconst(I64, 0);
        let len = builder.ins().iconst(I64, 0);
        let call = builder.ins().call(string_literal_ref, &[ptr, len]);
        builder.inst_results(call)[0]
    } else {
        builder.ins().f64const(0.0)
    };
    builder.def_var(*token_var, empty_token);
    Ok(())
}

pub(super) fn emit_site874_word_run_continuation_lowering(
    builder: &mut FunctionBuilder,
    local_vars: &[Variable],
    mixed_local_domains: Option<&[LocalDomain]>,
    helper_ref: FuncRef,
    trip_ref: FuncRef,
    pc: usize,
    deopt_sites: &mut crate::deopt::DeoptSiteTable,
    source_slot: u16,
    token_slot: u16,
    p_slot: u16,
    exports_slot: u16,
    functions_slot: u16,
    constants_slot: u16,
    checksum_slot: u16,
) -> Result<(), String> {
    let source_var = local_vars
        .get(usize::from(source_slot))
        .ok_or_else(|| format!("site874 source slot {source_slot} out of range"))?;
    let token_var = local_vars
        .get(usize::from(token_slot))
        .ok_or_else(|| format!("site874 token slot {token_slot} out of range"))?;
    let p_var = local_vars
        .get(usize::from(p_slot))
        .ok_or_else(|| format!("site874 p slot {p_slot} out of range"))?;
    let source_value = builder.use_var(*source_var);
    let token_value = builder.use_var(*token_var);
    let p_value = builder.use_var(*p_var);
    let source_f64 = if let Some(domains) = mixed_local_domains {
        domain_value_to_f64(builder, source_value, domains[usize::from(source_slot)])
    } else {
        source_value
    };
    let token_f64 = if let Some(domains) = mixed_local_domains {
        domain_value_to_f64(builder, token_value, domains[usize::from(token_slot)])
    } else {
        token_value
    };
    let p_f64 = if let Some(domains) = mixed_local_domains {
        domain_value_to_f64(builder, p_value, domains[usize::from(p_slot)])
    } else {
        p_value
    };
    let call = builder
        .ins()
        .call(helper_ref, &[source_f64, token_f64, p_f64]);
    let packed_raw = builder.inst_results(call)[0];
    let deopt_sentinel = builder.ins().iconst(I64, -1);
    let helper_failed = builder.ins().icmp(IntCC::Equal, packed_raw, deopt_sentinel);
    let packed = emit_deopt_if(
        builder,
        helper_failed,
        packed_raw,
        trip_ref,
        pc,
        local_vars,
        deopt_sites,
    );
    emit_site874_word_run_continuation_aggregate_publication(
        builder,
        local_vars,
        packed,
        exports_slot,
        functions_slot,
        constants_slot,
        checksum_slot,
    )
}

pub(super) fn emit_site874_packed_token_aggregate_publication(
    builder: &mut FunctionBuilder,
    local_vars: &[Variable],
    packed: ClValue,
    exports_slot: u16,
    functions_slot: u16,
    constants_slot: u16,
    checksum_slot: u16,
) -> Result<(), String> {
    let shifted = builder.ins().ushr_imm(packed, 32);
    let kind_mask = builder.ins().iconst(I64, 0x3);
    let kind = builder.ins().band(shifted, kind_mask);
    let checksum_mask = builder.ins().iconst(I64, 0xffff_ffff);
    let checksum_delta = builder.ins().band(packed, checksum_mask);

    emit_site874_count_slot_update(builder, local_vars, exports_slot, kind, 1)?;
    emit_site874_count_slot_update(builder, local_vars, functions_slot, kind, 2)?;
    emit_site874_count_slot_update(builder, local_vars, constants_slot, kind, 3)?;

    let checksum_var = local_vars
        .get(usize::from(checksum_slot))
        .ok_or_else(|| format!("site874 checksum slot {checksum_slot} out of range"))?;
    let checksum_current = builder.use_var(*checksum_var);
    let checksum_current_i64 = builder.ins().fcvt_to_sint_sat(I64, checksum_current);
    let checksum_next_i64 = builder.ins().iadd(checksum_current_i64, checksum_delta);
    let checksum_next = builder.ins().fcvt_from_sint(F64, checksum_next_i64);
    builder.def_var(*checksum_var, checksum_next);
    Ok(())
}

pub(super) fn emit_site874_word_run_continuation_aggregate_publication(
    builder: &mut FunctionBuilder,
    local_vars: &[Variable],
    packed: ClValue,
    exports_slot: u16,
    functions_slot: u16,
    constants_slot: u16,
    checksum_slot: u16,
) -> Result<(), String> {
    let checksum_mask = builder.ins().iconst(I64, 0xffff_ffff);
    let checksum_delta = builder.ins().band(packed, checksum_mask);
    let count_mask = builder.ins().iconst(I64, 0x03ff);

    let exports_shifted = builder.ins().ushr_imm(packed, 32);
    let exports_delta = builder.ins().band(exports_shifted, count_mask);
    let functions_shifted = builder.ins().ushr_imm(packed, 42);
    let functions_delta = builder.ins().band(functions_shifted, count_mask);
    let constants_shifted = builder.ins().ushr_imm(packed, 52);
    let constants_delta = builder.ins().band(constants_shifted, count_mask);

    emit_site874_delta_slot_update(builder, local_vars, exports_slot, exports_delta)?;
    emit_site874_delta_slot_update(builder, local_vars, functions_slot, functions_delta)?;
    emit_site874_delta_slot_update(builder, local_vars, constants_slot, constants_delta)?;

    let checksum_var = local_vars
        .get(usize::from(checksum_slot))
        .ok_or_else(|| format!("site874 checksum slot {checksum_slot} out of range"))?;
    let checksum_current = builder.use_var(*checksum_var);
    let checksum_current_i64 = builder.ins().fcvt_to_sint_sat(I64, checksum_current);
    let checksum_next_i64 = builder.ins().iadd(checksum_current_i64, checksum_delta);
    let checksum_next = builder.ins().fcvt_from_sint(F64, checksum_next_i64);
    builder.def_var(*checksum_var, checksum_next);
    Ok(())
}

fn emit_site874_delta_slot_update(
    builder: &mut FunctionBuilder,
    local_vars: &[Variable],
    slot: u16,
    delta_i64: ClValue,
) -> Result<(), String> {
    let var = local_vars
        .get(usize::from(slot))
        .ok_or_else(|| format!("site874 aggregate slot {slot} out of range"))?;
    let current = builder.use_var(*var);
    let delta = builder.ins().fcvt_from_sint(F64, delta_i64);
    let next = builder.ins().fadd(current, delta);
    builder.def_var(*var, next);
    Ok(())
}

fn emit_site874_count_slot_update(
    builder: &mut FunctionBuilder,
    local_vars: &[Variable],
    slot: u16,
    kind: ClValue,
    expected_kind: i64,
) -> Result<(), String> {
    let var = local_vars
        .get(usize::from(slot))
        .ok_or_else(|| format!("site874 aggregate slot {slot} out of range"))?;
    let expected = builder.ins().iconst(I64, expected_kind);
    let should_inc = builder.ins().icmp(IntCC::Equal, kind, expected);
    let one = builder.ins().f64const(1.0);
    let zero = builder.ins().f64const(0.0);
    let addend = builder.ins().select(should_inc, one, zero);
    let current = builder.use_var(*var);
    let next = builder.ins().fadd(current, addend);
    builder.def_var(*var, next);
    Ok(())
}
