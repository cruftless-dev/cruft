use super::*;

pub(super) fn compile_function_inner(
    proto: &FunctionProto,
    osr_mode: bool,
    typed_i64: bool,
    mixed_domain_osr: bool,
) -> Result<CompiledFn, String> {
    compile_function_inner_with_facts(
        proto,
        osr_mode,
        typed_i64,
        mixed_domain_osr,
        &[],
        &[],
        &[],
        &[],
    )
}

pub(super) fn compile_function_inner_with_direct_call_leafs(
    proto: &FunctionProto,
    osr_mode: bool,
    typed_i64: bool,
    mixed_domain_osr: bool,
    direct_call_leafs: &[DirectCallLeafSpec],
) -> Result<CompiledFn, String> {
    compile_function_inner_with_facts(
        proto,
        osr_mode,
        typed_i64,
        mixed_domain_osr,
        direct_call_leafs,
        &[],
        &[],
        &[],
    )
}

pub(super) fn compile_function_inner_with_facts(
    proto: &FunctionProto,
    osr_mode: bool,
    typed_i64: bool,
    mixed_domain_osr: bool,
    direct_call_leafs: &[DirectCallLeafSpec],
    indexed_direct_call_leaf_arrays: &[IndexedDirectCallLeafArraySpec],
    typed_array_kind_specs: &[TypedArrayKindSpec],
    stable_callee_preloads: &[StableCalleePreloadSpec],
) -> Result<CompiledFn, String> {
    compile_function_inner_with_facts_and_packed_i64(
        proto,
        osr_mode,
        typed_i64,
        mixed_domain_osr,
        direct_call_leafs,
        indexed_direct_call_leaf_arrays,
        typed_array_kind_specs,
        stable_callee_preloads,
        &[],
        &[],
        &[],
        &[],
        &[],
        true,
    )
}

pub(super) fn compile_function_inner_with_all_facts(
    proto: &FunctionProto,
    osr_mode: bool,
    typed_i64: bool,
    mixed_domain_osr: bool,
    direct_call_leafs: &[DirectCallLeafSpec],
    indexed_direct_call_leaf_arrays: &[IndexedDirectCallLeafArraySpec],
    typed_array_kind_specs: &[TypedArrayKindSpec],
    stable_callee_preloads: &[StableCalleePreloadSpec],
    stable_host_global_preloads: &[StableHostGlobalObjectPreloadSpec],
    stable_host_object_preloads: &[StableHostObjectPreloadSpec],
    stable_object_upvalue_preloads: &[StableObjectUpvaluePreloadSpec],
    stable_numeric_upvalue_preloads: &[StableNumericUpvaluePreloadSpec],
    stable_string_upvalue_preloads: &[StableStringUpvaluePreloadSpec],
) -> Result<CompiledFn, String> {
    compile_function_inner_with_facts_and_packed_i64(
        proto,
        osr_mode,
        typed_i64,
        mixed_domain_osr,
        direct_call_leafs,
        indexed_direct_call_leaf_arrays,
        typed_array_kind_specs,
        stable_callee_preloads,
        stable_host_global_preloads,
        stable_host_object_preloads,
        stable_object_upvalue_preloads,
        stable_numeric_upvalue_preloads,
        stable_string_upvalue_preloads,
        true,
    )
}

pub(super) fn compile_function_inner_with_facts_and_packed_i64(
    proto: &FunctionProto,
    osr_mode: bool,
    typed_i64: bool,
    mixed_domain_osr: bool,
    direct_call_leafs: &[DirectCallLeafSpec],
    indexed_direct_call_leaf_arrays: &[IndexedDirectCallLeafArraySpec],
    typed_array_kind_specs: &[TypedArrayKindSpec],
    stable_callee_preloads: &[StableCalleePreloadSpec],
    stable_host_global_preloads: &[StableHostGlobalObjectPreloadSpec],
    stable_host_object_preloads: &[StableHostObjectPreloadSpec],
    stable_object_upvalue_preloads: &[StableObjectUpvaluePreloadSpec],
    stable_numeric_upvalue_preloads: &[StableNumericUpvaluePreloadSpec],
    stable_string_upvalue_preloads: &[StableStringUpvaluePreloadSpec],
    allow_packed_i64_reduction: bool,
) -> Result<CompiledFn, String> {
    compile_function_inner_with_contract(
        proto,
        osr_mode,
        typed_i64,
        mixed_domain_osr,
        direct_call_leafs,
        indexed_direct_call_leaf_arrays,
        typed_array_kind_specs,
        stable_callee_preloads,
        stable_host_global_preloads,
        stable_host_object_preloads,
        stable_object_upvalue_preloads,
        stable_numeric_upvalue_preloads,
        stable_string_upvalue_preloads,
        allow_packed_i64_reduction,
        None,
        None,
    )
}

pub(super) fn compile_function_inner_with_contract(
    proto: &FunctionProto,
    osr_mode: bool,
    typed_i64: bool,
    mixed_domain_osr: bool,
    direct_call_leafs: &[DirectCallLeafSpec],
    indexed_direct_call_leaf_arrays: &[IndexedDirectCallLeafArraySpec],
    typed_array_kind_specs: &[TypedArrayKindSpec],
    stable_callee_preloads: &[StableCalleePreloadSpec],
    stable_host_global_preloads: &[StableHostGlobalObjectPreloadSpec],
    stable_host_object_preloads: &[StableHostObjectPreloadSpec],
    stable_object_upvalue_preloads: &[StableObjectUpvaluePreloadSpec],
    stable_numeric_upvalue_preloads: &[StableNumericUpvaluePreloadSpec],
    stable_string_upvalue_preloads: &[StableStringUpvaluePreloadSpec],
    allow_packed_i64_reduction: bool,
    scalar_return_contract: Option<&OsrScalarReturnContract>,
    scalar_storeback_contract: Option<&OsrScalarStorebackContract>,
) -> Result<CompiledFn, String> {
    compile_function_inner_with_contract_projection(
        proto,
        osr_mode,
        typed_i64,
        mixed_domain_osr,
        direct_call_leafs,
        indexed_direct_call_leaf_arrays,
        typed_array_kind_specs,
        stable_callee_preloads,
        stable_host_global_preloads,
        stable_host_object_preloads,
        stable_object_upvalue_preloads,
        stable_numeric_upvalue_preloads,
        stable_string_upvalue_preloads,
        allow_packed_i64_reduction,
        scalar_return_contract,
        scalar_storeback_contract,
        EntryReturnProjectionAbi::ObservableF64,
        &[],
        None,
    )
}

pub fn compile_function(proto: &FunctionProto) -> Result<CompiledFn, String> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        compile_function_uncaught(proto)
    })) {
        Ok(result) => result.map(|mut compiled| {

            compiled.ordinary_array_object_field_transaction_request =
                ordinary_array_object_field_transaction_request(proto);
            compiled
        }),
        Err(_) => Err("entry compile panicked and was refused".to_string()),
    }
}

fn compile_function_uncaught(proto: &FunctionProto) -> Result<CompiledFn, String> {
    if helper_coercion_relational_lt_lowering_witness_enabled() {
        if let HelperCoercionRelationalLtEdgeClassification::Candidate(candidate) =
            helper_coercion_relational_lt_edge_candidate(proto)
        {
            return Err(format!(
                "lejit-helper-coercion-relational-lt-lowering-witness status=classified site_pc={} object_slot={} rhs_const={} accumulator_slot={} induction_slot={} branch_false_pc={} helper_symbol=jit_helper_coercion_relational_lt result_status=i64_bool_or_bail condition_materialization=missing deopt_resume=missing execute=false next=P-LEJIT-HELPER-COERCION-TO-PRIMITIVE-BOUNDARY-MATERIALIZATION/post-call-condition-materialization",
                candidate.site_pc,
                candidate.object_slot,
                candidate.rhs_const,
                candidate.accumulator_slot,
                candidate.induction_slot,
                candidate.branch_false_pc
            ));
        }
    }

    if let Err(err) = refuse_function_tier_named_property_write(proto, false) {
        return Err(err);
    }

    let ti64 = cruft_env_var("CRUFT_LEJIT_TI64")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(true);
    if ti64 {
        if let Some(promoted) = crate::promote::promote_to_typed_i64(proto) {
            if let Ok(c) = compile_function_inner(&promoted, false, true, false) {
                if cruft_env_var("CRUFT_LEJIT_TI64_DEBUG").is_ok() {
                    eprintln!("[ti64] typed-compiled '{}'", proto.display_name);
                }
                return Ok(c);
            }

        }
    }
    if plain_entry_interop_require_default_object_return_candidate(proto)
        || proto.display_name == "_interopRequireDefault"
    {
        return compile_function_inner(proto, false, false, true);
    }
    if env_flag_truthy("CRUFT_LEJIT_ENTRY_INDEXED_OBJECT_PROPERTY_MDOA_DIAG")
        && plain_entry_indexed_object_property_receiver_candidate(proto)
    {
        if !env_flag_truthy("CRUFT_LEJIT_ENTRY_INDEXED_OBJECT_PROPERTY_MDOA_EXECUTE_PROBE") {
            return Err(
                "indexed-object-property entry MDOA diagnostic: compile/execution remains gated \
                 until direct-object-field-rmw-segment deopt/resume and writeback contract closes"
                    .to_string(),
            );
        }
        return compile_function_inner(proto, false, false, true);
    }
    match compile_function_inner(proto, false, false, false) {
        Ok(c) => Ok(c),
        Err(e)
            if (e.contains("ArrayIsArrayStatic")
                && e.contains("requires mixed-domain object argument"))
                || e.contains("object-domain return requires value-return transport") =>
        {
            compile_function_inner(proto, false, false, true).map_err(|mixed_err| {
                if mixed_err.contains("object-domain return requires value-return transport") {
                    mixed_err
                } else {
                    e
                }
            })
        }
        Err(e) => Err(e),
    }
}

pub fn compile_function_with_direct_call_leafs(
    proto: &FunctionProto,
    direct_call_leafs: &[DirectCallLeafSpec],
) -> Result<CompiledFn, String> {
    compile_function_inner_with_direct_call_leafs(
        proto,
        false,
        false,
        env_flag_truthy("CRUFT_LEJIT_ENTRY_MDOA"),
        direct_call_leafs,
    )
}

pub fn compile_function_with_stable_host_global_preloads(
    proto: &FunctionProto,
    stable_host_global_preloads: &[StableHostGlobalObjectPreloadSpec],
) -> Result<CompiledFn, String> {
    compile_function_with_stable_preloads(proto, &[], stable_host_global_preloads, &[], &[])
}

pub fn compile_function_with_stable_preloads(
    proto: &FunctionProto,
    stable_callee_preloads: &[StableCalleePreloadSpec],
    stable_host_global_preloads: &[StableHostGlobalObjectPreloadSpec],
    stable_host_object_preloads: &[StableHostObjectPreloadSpec],
    stable_numeric_upvalue_preloads: &[StableNumericUpvaluePreloadSpec],
) -> Result<CompiledFn, String> {
    compile_function_with_direct_call_leafs_and_stable_preloads(
        proto,
        &[],
        stable_callee_preloads,
        stable_host_global_preloads,
        stable_host_object_preloads,
        &[],
        stable_numeric_upvalue_preloads,
    )
}

pub fn compile_function_with_direct_call_leafs_and_stable_preloads(
    proto: &FunctionProto,
    direct_call_leafs: &[DirectCallLeafSpec],
    stable_callee_preloads: &[StableCalleePreloadSpec],
    stable_host_global_preloads: &[StableHostGlobalObjectPreloadSpec],
    stable_host_object_preloads: &[StableHostObjectPreloadSpec],
    stable_object_upvalue_preloads: &[StableObjectUpvaluePreloadSpec],
    stable_numeric_upvalue_preloads: &[StableNumericUpvaluePreloadSpec],
) -> Result<CompiledFn, String> {
    compile_function_inner_with_all_facts(
        proto,
        false,
        false,
        true,
        direct_call_leafs,
        &[],
        &[],
        stable_callee_preloads,
        stable_host_global_preloads,
        stable_host_object_preloads,
        stable_object_upvalue_preloads,
        stable_numeric_upvalue_preloads,
        &[],
    )
}

pub fn compile_function_with_entry_object_params_and_direct_call_leafs_and_stable_preloads(
    proto: &FunctionProto,
    entry_object_param_slots: &[u16],
    direct_call_leafs: &[DirectCallLeafSpec],
    stable_callee_preloads: &[StableCalleePreloadSpec],
    stable_host_global_preloads: &[StableHostGlobalObjectPreloadSpec],
    stable_host_object_preloads: &[StableHostObjectPreloadSpec],
    stable_object_upvalue_preloads: &[StableObjectUpvaluePreloadSpec],
    stable_numeric_upvalue_preloads: &[StableNumericUpvaluePreloadSpec],
) -> Result<CompiledFn, String> {
    compile_function_inner_with_contract_projection(
        proto,
        false,
        false,
        true,
        direct_call_leafs,
        &[],
        &[],
        stable_callee_preloads,
        stable_host_global_preloads,
        stable_host_object_preloads,
        stable_object_upvalue_preloads,
        stable_numeric_upvalue_preloads,
        &[],
        true,
        None,
        None,
        EntryReturnProjectionAbi::ObservableF64,
        entry_object_param_slots,
        None,
    )
}

pub fn compile_ordinary_packed_read_entry(proto: &FunctionProto) -> Result<CompiledFn, String> {
    let request = ordinary_packed_read_entry_request(proto)
        .ok_or_else(|| "ordinary packed-read entry request is not established".to_string())?;
    if request.object_param_slot != 1 {
        return Err("ordinary packed-read entry requires object parameter slot 1".to_string());
    }

    let compiled =
        compile_function_with_entry_object_params_and_direct_call_leafs_and_stable_preloads(
            proto,
            &[request.object_param_slot],
            &[],
            &[],
            &[],
            &[],
            &[],
            &[],
        )?;
    if !matches!(compiled.func, JitFn::Arity2ObjectSecond(_)) {
        return Err("ordinary packed-read entry did not publish object-second ABI".to_string());
    }
    if compiled.ordinary_packed_read_entry_request != Some(request) {
        return Err("ordinary packed-read entry did not preserve compiler request".to_string());
    }
    Ok(compiled)
}

pub fn compile_spectral_row_store_pair_entry(
    proto: &FunctionProto,
    direct_call_leafs: &[DirectCallLeafSpec],
    stable_callee_preloads: &[StableCalleePreloadSpec],
) -> Result<CompiledFn, String> {
    let compiled = compile_function_inner_with_contract_projection_and_runtime_payload_contract(
        proto,
        false,
        false,
        true,
        direct_call_leafs,
        &[],
        &[],
        stable_callee_preloads,
        &[],
        &[],
        &[],
        &[],
        &[],
        true,
        None,
        None,
        EntryReturnProjectionAbi::ObservableF64,
        &[0, 1],
        None,
        None,
        None,
        true,
    )?;
    if !matches!(compiled.func, JitFn::SpectralRowStorePairPayload(_)) {
        return Err("spectral row-store entry did not publish the pair payload ABI".into());
    }
    let Some(request) = compiled.spectral_row_store_entry_request else {
        return Err("spectral row-store entry did not preserve compiler request".into());
    };
    if request.read_object_param_slot != 0 || request.write_object_param_slot != 1 {
        return Err("spectral row-store entry requires ordered object parameters".into());
    }
    Ok(compiled)
}

pub fn compile_ordinary_packed_positive_step_range_entry(
    proto: &FunctionProto,
    packed_len_safe_i64: i64,
) -> Result<CompiledFn, String> {
    let request = ordinary_packed_positive_step_range_request(proto).ok_or_else(|| {
        "ordinary packed positive-step range request is not established".to_string()
    })?;
    if request.packed_read.object_param_slot != 1 {
        return Err("ordinary packed positive-step range requires object parameter slot 1".into());
    }
    let safe_add_sites =
        ordinary_packed_positive_step_range_safe_i64_add_sites(proto, packed_len_safe_i64)
            .ok_or_else(|| {
                "ordinary packed positive-step range proof is not established".to_string()
            })?
            .into_iter()
            .collect::<std::collections::HashSet<_>>();
    let compiled = compile_function_inner_with_contract_projection_and_runtime_payload_contract(
        proto,
        false,
        false,
        true,
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
        true,
        None,
        None,
        EntryReturnProjectionAbi::ObservableF64,
        &[request.packed_read.object_param_slot],
        None,
        None,
        Some(&safe_add_sites),
        false,
    )?;
    if !matches!(compiled.func, JitFn::Arity2ObjectSecond(_)) {
        return Err("ordinary packed positive-step range did not publish object-second ABI".into());
    }
    if compiled.ordinary_packed_positive_step_range_request != Some(request) {
        return Err("ordinary packed positive-step range did not preserve compiler request".into());
    }
    Ok(compiled)
}

pub fn compile_ordinary_array_object_field_transaction_entry(
    proto: &FunctionProto,
) -> Result<CompiledFn, String> {
    let request = ordinary_array_object_field_transaction_request(proto).ok_or_else(|| {
        "ordinary array object-field transaction request is not established".to_string()
    })?;
    if request.object_param_slot != 0 || request.numeric_param_slot != 1 {
        return Err(
            "ordinary array object-field transaction requires object-first numeric-second ABI"
                .to_string(),
        );
    }
    let mut compiled =
        compile_function_with_entry_object_params_and_direct_call_leafs_and_stable_preloads(
            proto,
            &[request.object_param_slot],
            &[],
            &[],
            &[],
            &[],
            &[],
            &[],
        )?;
    if !compiled.deopt_sites.is_empty()
        && !env_flag_truthy("CRUFT_LEJIT_OBJECT_FIRST_TRANSACTION_DEOPT_RESUME_PROBE")
    {
        return Err(
            "ordinary array object-field transaction requires a no-deopt generated body"
                .to_string(),
        );
    }

    compiled.ordinary_array_object_field_transaction_request = Some(request);
    if !matches!(compiled.func, JitFn::Arity2ObjectFirst(_)) {
        return Err(
            "ordinary array object-field transaction did not publish object-first ABI".to_string(),
        );
    }
    if compiled.ordinary_array_object_field_transaction_request != Some(request) {
        return Err(
            "ordinary array object-field transaction did not preserve compiler request".to_string(),
        );
    }
    Ok(compiled)
}

pub fn compile_function_with_entry_object_params_direct_call_leafs_stable_preloads_and_string(
    proto: &FunctionProto,
    entry_object_param_slots: &[u16],
    direct_call_leafs: &[DirectCallLeafSpec],
    stable_callee_preloads: &[StableCalleePreloadSpec],
    stable_host_global_preloads: &[StableHostGlobalObjectPreloadSpec],
    stable_host_object_preloads: &[StableHostObjectPreloadSpec],
    stable_object_upvalue_preloads: &[StableObjectUpvaluePreloadSpec],
    stable_numeric_upvalue_preloads: &[StableNumericUpvaluePreloadSpec],
    stable_string_upvalue_preloads: &[StableStringUpvaluePreloadSpec],
) -> Result<CompiledFn, String> {
    compile_function_inner_with_contract_projection(
        proto,
        false,
        false,
        true,
        direct_call_leafs,
        &[],
        &[],
        stable_callee_preloads,
        stable_host_global_preloads,
        stable_host_object_preloads,
        stable_object_upvalue_preloads,
        stable_numeric_upvalue_preloads,
        stable_string_upvalue_preloads,
        true,
        None,
        None,
        EntryReturnProjectionAbi::ObservableF64,
        entry_object_param_slots,
        None,
    )
}

pub fn compile_function_predicate_result_abi_with_entry_object_params(
    proto: &FunctionProto,
    entry_object_param_slots: &[u16],
) -> Result<CompiledFn, String> {
    if !predicate_result_abi_candidate(proto) {
        return Err(
            "object-param predicate result ABI requires an arity-0/1/2 boolean-expression return candidate"
                .to_string(),
        );
    }
    compile_function_inner_with_contract_projection(
        proto,
        false,
        false,
        true,
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
        true,
        None,
        None,
        EntryReturnProjectionAbi::InternalPredicateF64,
        entry_object_param_slots,
        None,
    )
}

pub fn compile_function_entry_this_payload_with_direct_call_leafs_and_stable_preloads(
    proto: &FunctionProto,
    direct_call_leafs: &[DirectCallLeafSpec],
    stable_callee_preloads: &[StableCalleePreloadSpec],
    stable_host_global_preloads: &[StableHostGlobalObjectPreloadSpec],
    stable_host_object_preloads: &[StableHostObjectPreloadSpec],
    stable_object_upvalue_preloads: &[StableObjectUpvaluePreloadSpec],
    stable_numeric_upvalue_preloads: &[StableNumericUpvaluePreloadSpec],
) -> Result<CompiledFn, String> {
    with_entry_this_object_payload_policy(|| {
        compile_function_with_direct_call_leafs_and_stable_preloads(
            proto,
            direct_call_leafs,
            stable_callee_preloads,
            stable_host_global_preloads,
            stable_host_object_preloads,
            stable_object_upvalue_preloads,
            stable_numeric_upvalue_preloads,
        )
    })
}

pub fn compile_function_with_stable_object_upvalue_preloads(
    proto: &FunctionProto,
    stable_callee_preloads: &[StableCalleePreloadSpec],
    stable_host_global_preloads: &[StableHostGlobalObjectPreloadSpec],
    stable_host_object_preloads: &[StableHostObjectPreloadSpec],
    stable_object_upvalue_preloads: &[StableObjectUpvaluePreloadSpec],
    stable_numeric_upvalue_preloads: &[StableNumericUpvaluePreloadSpec],
) -> Result<CompiledFn, String> {
    compile_function_inner_with_all_facts(
        proto,
        false,
        false,
        true,
        &[],
        &[],
        &[],
        stable_callee_preloads,
        stable_host_global_preloads,
        stable_host_object_preloads,
        stable_object_upvalue_preloads,
        stable_numeric_upvalue_preloads,
        &[],
    )
}

pub fn compile_function_with_stable_preloads_and_string(
    proto: &FunctionProto,
    stable_callee_preloads: &[StableCalleePreloadSpec],
    stable_host_global_preloads: &[StableHostGlobalObjectPreloadSpec],
    stable_host_object_preloads: &[StableHostObjectPreloadSpec],
    stable_numeric_upvalue_preloads: &[StableNumericUpvaluePreloadSpec],
    stable_string_upvalue_preloads: &[StableStringUpvaluePreloadSpec],
) -> Result<CompiledFn, String> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        compile_function_inner_with_all_facts(
            proto,
            false,
            false,
            true,
            &[],
            &[],
            &[],
            stable_callee_preloads,
            stable_host_global_preloads,
            stable_host_object_preloads,
            &[],
            stable_numeric_upvalue_preloads,
            stable_string_upvalue_preloads,
        )
    })) {
        Ok(result) => result,
        Err(_) => Err("stable string preload entry compile panicked and was refused".to_string()),
    }
}

pub fn compile_function_with_stable_preloads_object_and_string(
    proto: &FunctionProto,
    stable_callee_preloads: &[StableCalleePreloadSpec],
    stable_host_global_preloads: &[StableHostGlobalObjectPreloadSpec],
    stable_host_object_preloads: &[StableHostObjectPreloadSpec],
    stable_object_upvalue_preloads: &[StableObjectUpvaluePreloadSpec],
    stable_numeric_upvalue_preloads: &[StableNumericUpvaluePreloadSpec],
    stable_string_upvalue_preloads: &[StableStringUpvaluePreloadSpec],
) -> Result<CompiledFn, String> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        compile_function_inner_with_all_facts(
            proto,
            false,
            false,
            true,
            &[],
            &[],
            &[],
            stable_callee_preloads,
            stable_host_global_preloads,
            stable_host_object_preloads,
            stable_object_upvalue_preloads,
            stable_numeric_upvalue_preloads,
            stable_string_upvalue_preloads,
        )
    })) {
        Ok(result) => result,
        Err(_) => {
            Err("stable object/string preload entry compile panicked and was refused".to_string())
        }
    }
}

pub fn compile_function_entry_this_payload_with_stable_preloads_object_and_string(
    proto: &FunctionProto,
    stable_callee_preloads: &[StableCalleePreloadSpec],
    stable_host_global_preloads: &[StableHostGlobalObjectPreloadSpec],
    stable_host_object_preloads: &[StableHostObjectPreloadSpec],
    stable_object_upvalue_preloads: &[StableObjectUpvaluePreloadSpec],
    stable_numeric_upvalue_preloads: &[StableNumericUpvaluePreloadSpec],
    stable_string_upvalue_preloads: &[StableStringUpvaluePreloadSpec],
) -> Result<CompiledFn, String> {
    with_entry_this_object_payload_policy(|| {
        compile_function_with_stable_preloads_object_and_string(
            proto,
            stable_callee_preloads,
            stable_host_global_preloads,
            stable_host_object_preloads,
            stable_object_upvalue_preloads,
            stable_numeric_upvalue_preloads,
            stable_string_upvalue_preloads,
        )
    })
}

pub fn compile_function_predicate_result_abi_with_stable_preloads_object_and_string(
    proto: &FunctionProto,
    stable_callee_preloads: &[StableCalleePreloadSpec],
    stable_host_global_preloads: &[StableHostGlobalObjectPreloadSpec],
    stable_host_object_preloads: &[StableHostObjectPreloadSpec],
    stable_object_upvalue_preloads: &[StableObjectUpvaluePreloadSpec],
    stable_numeric_upvalue_preloads: &[StableNumericUpvaluePreloadSpec],
    stable_string_upvalue_preloads: &[StableStringUpvaluePreloadSpec],
) -> Result<CompiledFn, String> {
    let mut object_upvalue_predicate_leafs = Vec::new();
    for spec in stable_object_upvalue_preloads {
        let leaf = match spec.object_arg_param_mask {
            0 | 0b10 => DirectCallLeaf::PredicateNumObj,
            0b1 => DirectCallLeaf::PredicateObjNum,
            0b11 => DirectCallLeaf::PredicateObjObj,
            _ => continue,
        };
        for callee_slot in [spec.local_slot, spec.local_slot.saturating_add(1)] {
            if !object_upvalue_predicate_leafs
                .iter()
                .any(|existing: &DirectCallLeafSpec| {
                    existing.callee_slot == callee_slot && existing.leaf == leaf
                })
            {
                object_upvalue_predicate_leafs.push(DirectCallLeafSpec { callee_slot, leaf });
            }
        }
    }
    if !predicate_result_abi_candidate(proto) && object_upvalue_predicate_leafs.is_empty() {
        return Err(
            "predicate result ABI requires an arity-0/1/2 boolean-expression return candidate"
                .to_string(),
        );
    }
    let mut callee_preloads = stable_callee_preloads.to_vec();
    for spec in stable_object_upvalue_preloads {
        if !callee_preloads
            .iter()
            .any(|callee| callee.callee_slot == spec.local_slot)
        {
            callee_preloads.push(StableCalleePreloadSpec {
                callee_slot: spec.local_slot,
                callee_payload: spec.object_payload,
                object_return_nonnull_guard_factory: spec.object_return_nonnull_guard_factory,
                object_arg_param_mask: spec.object_arg_param_mask,
                object_mutation_arg_param_mask: spec.object_mutation_arg_param_mask,
                bytecode_effect_descriptor: None,
                pure_primitive_boolean_predicate_effect: false,
                string_return_arity: None,
                numeric_return_arity: None,
            });
        }
    }
    let requires_mixed_domain = !object_upvalue_predicate_leafs.is_empty()
        || !callee_preloads.is_empty()
        || !stable_host_global_preloads.is_empty()
        || !stable_host_object_preloads.is_empty()
        || !stable_object_upvalue_preloads.is_empty()
        || !stable_numeric_upvalue_preloads.is_empty()
        || !stable_string_upvalue_preloads.is_empty();
    compile_function_inner_with_contract_projection(
        proto,
        false,
        false,
        requires_mixed_domain,
        &object_upvalue_predicate_leafs,
        &[],
        &[],
        &callee_preloads,
        stable_host_global_preloads,
        stable_host_object_preloads,
        stable_object_upvalue_preloads,
        stable_numeric_upvalue_preloads,
        stable_string_upvalue_preloads,
        true,
        None,
        None,
        EntryReturnProjectionAbi::InternalPredicateF64,
        &[],
        None,
    )
}

pub fn compile_function_osr(proto: &FunctionProto) -> Result<CompiledFn, String> {
    if env_flag_enabled_by_default("CRUFT_LEJIT_MDOA") {
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            compile_function_inner(proto, true, false, true)
        })) {
            Err(_) => {
                if cruft_env_var("CRUFT_LEJIT_MDOA_DEBUG").is_ok() {
                    eprintln!("[mdoa-osr] mixed-domain OSR compile panicked and was refused");
                }
            }
            Ok(Err(e)) => {
                if cruft_env_var("CRUFT_LEJIT_MDOA_DEBUG").is_ok() {
                    eprintln!("[mdoa-osr] mixed-domain OSR compile rejected: {e}");
                }
                if e.contains("HostNativeObjectProp")
                    || e.contains("HostNativeObjectMethod0")
                    || e.contains("HostNativeConstructor1ObjRet")
                    || e.contains("ArrayIsArrayStatic")
                    || e.contains("object-domain return requires value-return transport")
                {
                    return Err(e);
                }
            }
            Ok(Ok(c)) => {
                if cruft_env_var("CRUFT_LEJIT_MDOA_DEBUG").is_ok() {
                    eprintln!("[mdoa-osr] mixed-domain OSR compile path selected");
                }
                return Ok(c);
            }
        }
    }

    let ti64 = cruft_env_var("CRUFT_LEJIT_TI64")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(true);
    if ti64 {
        if let Some(promoted) = crate::promote::promote_to_typed_i64(proto) {
            if let Ok(Ok(c)) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                compile_function_inner(&promoted, true, true, false)
            })) {
                if cruft_env_var("CRUFT_LEJIT_TI64_DEBUG").is_ok() {
                    eprintln!("[ti64-osr] typed-compiled OSR loop");
                }
                return Ok(c);
            }
        }
    }
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        compile_function_inner(proto, true, false, false)
    })) {
        Ok(result) => result,
        Err(_) => Err("OSR compile panicked and was refused".to_string()),
    }
}

pub fn compile_function_osr_with_continuation(
    proto: &FunctionProto,
    region: &crate::continuation_roles::ContinuationRegion,
) -> Result<CompiledFn, String> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        compile_function_inner_with_contract_projection(
            proto,
            true,
            false,
            true,
            &[],
            &[],
            &[],
            &[],
            &[],
            &[],
            &[],
            &[],
            &[],
            true,
            None,
            None,
            EntryReturnProjectionAbi::ObservableF64,
            &[],
            Some(region),
        )
    })) {
        Ok(result) => result,
        Err(_) => Err("OSR continuation compile panicked and was refused".to_string()),
    }
}

pub fn compile_function_osr_f64(proto: &FunctionProto) -> Result<CompiledFn, String> {
    compile_function_inner(proto, true, false, false)
}

pub fn compile_function_osr_mdoa_f64(proto: &FunctionProto) -> Result<CompiledFn, String> {
    compile_function_osr_mdoa_f64_with_stable_preloads(proto, &[], &[], &[], &[], &[], &[])
}

pub fn compile_function_osr_mdoa_f64_with_stable_preloads(
    proto: &FunctionProto,
    stable_callee_preloads: &[StableCalleePreloadSpec],
    stable_host_global_preloads: &[StableHostGlobalObjectPreloadSpec],
    stable_host_object_preloads: &[StableHostObjectPreloadSpec],
    stable_object_upvalue_preloads: &[StableObjectUpvaluePreloadSpec],
    stable_numeric_upvalue_preloads: &[StableNumericUpvaluePreloadSpec],
    stable_string_upvalue_preloads: &[StableStringUpvaluePreloadSpec],
) -> Result<CompiledFn, String> {
    compile_function_osr_mdoa_f64_with_direct_call_leafs_and_stable_preloads(
        proto,
        &[],
        stable_callee_preloads,
        stable_host_global_preloads,
        stable_host_object_preloads,
        stable_object_upvalue_preloads,
        stable_numeric_upvalue_preloads,
        stable_string_upvalue_preloads,
    )
}

pub fn compile_function_osr_mdoa_f64_with_direct_call_leafs_and_stable_preloads(
    proto: &FunctionProto,
    direct_call_leafs: &[DirectCallLeafSpec],
    stable_callee_preloads: &[StableCalleePreloadSpec],
    stable_host_global_preloads: &[StableHostGlobalObjectPreloadSpec],
    stable_host_object_preloads: &[StableHostObjectPreloadSpec],
    stable_object_upvalue_preloads: &[StableObjectUpvaluePreloadSpec],
    stable_numeric_upvalue_preloads: &[StableNumericUpvaluePreloadSpec],
    stable_string_upvalue_preloads: &[StableStringUpvaluePreloadSpec],
) -> Result<CompiledFn, String> {
    let prior_range_guard = std::env::var_os("CRUFT_LEJIT_OSR_ENTRY_RANGE_GUARDS");
    let prior_acc_range_guard = std::env::var_os("CRUFT_LEJIT_PACKED_READ_ACC_RANGE");
    std::env::set_var("CRUFT_LEJIT_OSR_ENTRY_RANGE_GUARDS", "0");
    std::env::set_var("CRUFT_LEJIT_PACKED_READ_ACC_RANGE", "0");
    let compiled = compile_function_inner_with_facts_and_packed_i64(
        proto,
        true,
        false,
        true,
        direct_call_leafs,
        &[],
        &[],
        stable_callee_preloads,
        stable_host_global_preloads,
        stable_host_object_preloads,
        stable_object_upvalue_preloads,
        stable_numeric_upvalue_preloads,
        stable_string_upvalue_preloads,
        false,
    );
    match prior_range_guard {
        Some(value) => std::env::set_var("CRUFT_LEJIT_OSR_ENTRY_RANGE_GUARDS", value),
        None => std::env::remove_var("CRUFT_LEJIT_OSR_ENTRY_RANGE_GUARDS"),
    }
    match prior_acc_range_guard {
        Some(value) => std::env::set_var("CRUFT_LEJIT_PACKED_READ_ACC_RANGE", value),
        None => std::env::remove_var("CRUFT_LEJIT_PACKED_READ_ACC_RANGE"),
    }
    compiled
}

pub fn compile_function_osr_with_direct_call_leafs(
    proto: &FunctionProto,
    direct_call_leafs: &[DirectCallLeafSpec],
) -> Result<CompiledFn, String> {
    compile_function_inner_with_direct_call_leafs(proto, true, false, false, direct_call_leafs)
}

pub fn compile_function_osr_with_facts(
    proto: &FunctionProto,
    direct_call_leafs: &[DirectCallLeafSpec],
    typed_array_kind_specs: &[TypedArrayKindSpec],
) -> Result<CompiledFn, String> {
    compile_function_osr_with_facts_and_stable_preloads(
        proto,
        direct_call_leafs,
        typed_array_kind_specs,
        &[],
        &[],
        &[],
        &[],
        &[],
    )
}

pub fn compile_function_osr_with_indexed_leaf_arrays(
    proto: &FunctionProto,
    direct_call_leafs: &[DirectCallLeafSpec],
    indexed_direct_call_leaf_arrays: &[IndexedDirectCallLeafArraySpec],
) -> Result<CompiledFn, String> {
    compile_function_inner_with_contract(
        proto,
        true,
        false,
        false,
        direct_call_leafs,
        indexed_direct_call_leaf_arrays,
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
        true,
        None,
        None,
    )
}

pub fn compile_function_osr_with_facts_and_stable_preloads(
    proto: &FunctionProto,
    direct_call_leafs: &[DirectCallLeafSpec],
    typed_array_kind_specs: &[TypedArrayKindSpec],
    stable_callee_preloads: &[StableCalleePreloadSpec],
    stable_host_global_preloads: &[StableHostGlobalObjectPreloadSpec],
    stable_host_object_preloads: &[StableHostObjectPreloadSpec],
    stable_object_upvalue_preloads: &[StableObjectUpvaluePreloadSpec],
    stable_numeric_upvalue_preloads: &[StableNumericUpvaluePreloadSpec],
) -> Result<CompiledFn, String> {
    compile_function_osr_with_facts_and_stable_preloads_and_string(
        proto,
        direct_call_leafs,
        typed_array_kind_specs,
        stable_callee_preloads,
        stable_host_global_preloads,
        stable_host_object_preloads,
        stable_object_upvalue_preloads,
        stable_numeric_upvalue_preloads,
        &[],
    )
}

pub fn compile_function_osr_with_facts_and_stable_preloads_and_string(
    proto: &FunctionProto,
    direct_call_leafs: &[DirectCallLeafSpec],
    typed_array_kind_specs: &[TypedArrayKindSpec],
    stable_callee_preloads: &[StableCalleePreloadSpec],
    stable_host_global_preloads: &[StableHostGlobalObjectPreloadSpec],
    stable_host_object_preloads: &[StableHostObjectPreloadSpec],
    stable_object_upvalue_preloads: &[StableObjectUpvaluePreloadSpec],
    stable_numeric_upvalue_preloads: &[StableNumericUpvaluePreloadSpec],
    stable_string_upvalue_preloads: &[StableStringUpvaluePreloadSpec],
) -> Result<CompiledFn, String> {
    if env_flag_enabled_by_default("CRUFT_LEJIT_MDOA") {
        match compile_function_inner_with_all_facts(
            proto,
            true,
            false,
            true,
            direct_call_leafs,
            &[],
            typed_array_kind_specs,
            stable_callee_preloads,
            stable_host_global_preloads,
            stable_host_object_preloads,
            stable_object_upvalue_preloads,
            stable_numeric_upvalue_preloads,
            stable_string_upvalue_preloads,
        ) {
            Ok(c) => {
                if cruft_env_var("CRUFT_LEJIT_MDOA_DEBUG").is_ok() {
                    eprintln!("[mdoa-osr] mixed-domain OSR compile-with-facts path selected");
                }
                return Ok(c);
            }
            Err(e) => {
                if cruft_env_var("CRUFT_LEJIT_MDOA_DEBUG").is_ok() {
                    eprintln!("[mdoa-osr] mixed-domain OSR compile-with-facts rejected: {e}");
                }
                if !stable_host_global_preloads.is_empty()
                    || !stable_object_upvalue_preloads.is_empty()
                    || !stable_string_upvalue_preloads.is_empty()
                {
                    return Err(e);
                }
            }
        }
    }
    compile_function_inner_with_all_facts(
        proto,
        true,
        false,
        false,
        direct_call_leafs,
        &[],
        typed_array_kind_specs,
        stable_callee_preloads,
        stable_host_global_preloads,
        stable_host_object_preloads,
        stable_object_upvalue_preloads,
        stable_numeric_upvalue_preloads,
        stable_string_upvalue_preloads,
    )
}

pub fn compile_function_osr_entry_this_payload_probe_with_facts_and_stable_preloads_and_string(
    proto: &FunctionProto,
    direct_call_leafs: &[DirectCallLeafSpec],
    typed_array_kind_specs: &[TypedArrayKindSpec],
    stable_callee_preloads: &[StableCalleePreloadSpec],
    stable_host_global_preloads: &[StableHostGlobalObjectPreloadSpec],
    stable_host_object_preloads: &[StableHostObjectPreloadSpec],
    stable_object_upvalue_preloads: &[StableObjectUpvaluePreloadSpec],
    stable_numeric_upvalue_preloads: &[StableNumericUpvaluePreloadSpec],
    stable_string_upvalue_preloads: &[StableStringUpvaluePreloadSpec],
) -> Result<CompiledFn, String> {
    with_entry_this_object_payload_policy(|| {
        compile_function_osr_with_facts_and_stable_preloads_and_string(
            proto,
            direct_call_leafs,
            typed_array_kind_specs,
            stable_callee_preloads,
            stable_host_global_preloads,
            stable_host_object_preloads,
            stable_object_upvalue_preloads,
            stable_numeric_upvalue_preloads,
            stable_string_upvalue_preloads,
        )
    })
}

pub fn compile_function_osr_direct_leaf_scalar_return(
    proto: &FunctionProto,
    direct_call_leafs: &[DirectCallLeafSpec],
    contract: &OsrScalarReturnContract,
) -> Result<CompiledFn, String> {
    compile_function_osr_direct_leaf_scalar_return_with_stable_preloads(
        proto,
        direct_call_leafs,
        contract,
        &[],
        &[],
        &[],
    )
}

pub fn compile_function_osr_direct_leaf_scalar_return_with_stable_preloads(
    proto: &FunctionProto,
    direct_call_leafs: &[DirectCallLeafSpec],
    contract: &OsrScalarReturnContract,
    stable_object_upvalue_preloads: &[StableObjectUpvaluePreloadSpec],
    stable_numeric_upvalue_preloads: &[StableNumericUpvaluePreloadSpec],
    stable_string_upvalue_preloads: &[StableStringUpvaluePreloadSpec],
) -> Result<CompiledFn, String> {
    compile_function_inner_with_contract(
        proto,
        true,
        false,
        false,
        direct_call_leafs,
        &[],
        &[],
        &[],
        &[],
        &[],
        stable_object_upvalue_preloads,
        stable_numeric_upvalue_preloads,
        stable_string_upvalue_preloads,
        true,
        Some(contract),
        None,
    )
}

pub fn compile_function_osr_typed_array_scalar_return(
    proto: &FunctionProto,
    typed_array_kind_specs: &[TypedArrayKindSpec],
    contract: &OsrScalarReturnContract,
) -> Result<CompiledFn, String> {
    compile_function_inner_with_contract(
        proto,
        true,
        false,
        true,
        &[],
        &[],
        typed_array_kind_specs,
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
        true,
        Some(contract),
        None,
    )
}

pub fn compile_function_osr_typed_array_scalar_storeback(
    proto: &FunctionProto,
    typed_array_kind_specs: &[TypedArrayKindSpec],
    contract: &OsrScalarStorebackContract,
) -> Result<CompiledFn, String> {
    with_typed_array_scalar_storeback_prelude_policy(|| {
        compile_function_inner_with_contract(
            proto,
            true,
            false,
            true,
            &[],
            &[],
            typed_array_kind_specs,
            &[],
            &[],
            &[],
            &[],
            &[],
            &[],
            true,
            None,
            Some(contract),
        )
    })
}

pub fn compile_function_entry_typed_array_byte_mask_policy(
    proto: &FunctionProto,
) -> Result<CompiledFn, String> {
    with_typed_array_byte_mask_entry_policy(|| compile_function(proto))
}

pub fn compile_function_osr_typed_array_scalar_storeback_with_continuation(
    proto: &FunctionProto,
    typed_array_kind_specs: &[TypedArrayKindSpec],
    contract: &OsrScalarStorebackContract,
    region: &crate::continuation_roles::ContinuationRegion,
) -> Result<CompiledFn, String> {
    with_typed_array_scalar_storeback_prelude_policy(|| {
        compile_function_inner_with_contract_projection(
            proto,
            true,
            false,
            true,
            &[],
            &[],
            typed_array_kind_specs,
            &[],
            &[],
            &[],
            &[],
            &[],
            &[],
            true,
            None,
            Some(contract),
            EntryReturnProjectionAbi::ObservableF64,
            &[],
            Some(region),
        )
    })
}

pub fn compile_function_entry_typed_array_byte_mask_this_payload_policy(
    proto: &FunctionProto,
) -> Result<CompiledFn, String> {
    with_typed_array_byte_mask_entry_policy(|| {
        with_entry_this_object_payload_policy(|| compile_function(proto))
    })
}

pub fn compile_function_entry_this_object_payload_policy(
    proto: &FunctionProto,
) -> Result<CompiledFn, String> {
    with_entry_this_object_payload_policy(|| compile_function(proto))
}

pub fn compile_function_entry_typed_array_byte_mask_this_payload_symbol_index_policy(
    proto: &FunctionProto,
    specs: &[StableSymbolUpvalueIndexSpec],
) -> Result<CompiledFn, String> {
    with_typed_array_byte_mask_entry_policy(|| {
        with_entry_this_object_payload_policy(|| {
            with_entry_stable_symbol_upvalue_index_specs(specs, || compile_function(proto))
        })
    })
}

pub fn compile_function_entry_typed_array_byte_mask_this_payload_numeric_upvalue_policy(
    proto: &FunctionProto,
    specs: &[StableNumericUpvaluePreloadSpec],
) -> Result<CompiledFn, String> {
    with_typed_array_byte_mask_entry_policy(|| {
        with_entry_this_object_payload_policy(|| {
            compile_function_with_stable_preloads_object_and_string(
                proto,
                &[],
                &[],
                &[],
                &[],
                specs,
                &[],
            )
        })
    })
}

pub fn compile_function_osr_packed_array_scalar_return(
    proto: &FunctionProto,
    contract: &OsrScalarReturnContract,
) -> Result<CompiledFn, String> {
    compile_function_inner_with_contract(
        proto,
        true,
        false,
        true,
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
        true,
        Some(contract),
        None,
    )
}

pub fn compile_function_osr_mixed_scalar_storeback(
    proto: &FunctionProto,
    direct_call_leafs: &[DirectCallLeafSpec],
    contract: &OsrScalarStorebackContract,
    stable_callee_preloads: &[StableCalleePreloadSpec],
    stable_host_global_preloads: &[StableHostGlobalObjectPreloadSpec],
    stable_host_object_preloads: &[StableHostObjectPreloadSpec],
    stable_object_upvalue_preloads: &[StableObjectUpvaluePreloadSpec],
    stable_numeric_upvalue_preloads: &[StableNumericUpvaluePreloadSpec],
    stable_string_upvalue_preloads: &[StableStringUpvaluePreloadSpec],
) -> Result<CompiledFn, String> {
    compile_function_inner_with_contract(
        proto,
        true,
        false,
        true,
        direct_call_leafs,
        &[],
        &[],
        stable_callee_preloads,
        stable_host_global_preloads,
        stable_host_object_preloads,
        stable_object_upvalue_preloads,
        stable_numeric_upvalue_preloads,
        stable_string_upvalue_preloads,
        true,
        None,
        Some(contract),
    )
}

pub fn compile_function_osr_mixed_scalar_storeback_with_runtime_payload_contract(
    proto: &FunctionProto,
    direct_call_leafs: &[DirectCallLeafSpec],
    scalar_contract: &OsrScalarStorebackContract,
    runtime_contract: &OsrRuntimePayloadContinuationContract,
    stable_callee_preloads: &[StableCalleePreloadSpec],
    stable_host_global_preloads: &[StableHostGlobalObjectPreloadSpec],
    stable_host_object_preloads: &[StableHostObjectPreloadSpec],
    stable_object_upvalue_preloads: &[StableObjectUpvaluePreloadSpec],
    stable_numeric_upvalue_preloads: &[StableNumericUpvaluePreloadSpec],
    stable_string_upvalue_preloads: &[StableStringUpvaluePreloadSpec],
) -> Result<CompiledFn, String> {
    let mut compiled =
        compile_function_inner_with_contract_projection_and_runtime_payload_contract(
            proto,
            true,
            false,
            true,
            direct_call_leafs,
            &[],
            &[],
            stable_callee_preloads,
            stable_host_global_preloads,
            stable_host_object_preloads,
            stable_object_upvalue_preloads,
            stable_numeric_upvalue_preloads,
            stable_string_upvalue_preloads,
            true,
            None,
            Some(scalar_contract),
            EntryReturnProjectionAbi::ObservableF64,
            &[],
            None,
            Some(runtime_contract),
            None,
            false,
        )?;

    compiled.runtime_payload_continuation_contract = Some(runtime_contract.clone());
    publish_tagged_runtime_payload_side_exit_maps(&mut compiled, scalar_contract, runtime_contract);
    Ok(compiled)
}

fn publish_tagged_runtime_payload_side_exit_maps(
    compiled: &mut CompiledFn,
    scalar_contract: &OsrScalarStorebackContract,
    runtime_contract: &OsrRuntimePayloadContinuationContract,
) {
    let trace = env_flag_truthy("CRUFT_LEJIT_TAGGED_PAYLOAD_MAP_PUBLICATION_TRACE");
    let tagged_entry = matches!(compiled.func, JitFn::ArityOsrTaggedRuntimePayload(_));
    let mismatch = runtime_contract.scalar_storeback_mismatch_reason(scalar_contract);
    if trace {
        eprintln!(
            "[lejit-tagged-payload-map-publication] phase=entry tagged_entry={tagged_entry} mismatch={mismatch:?} deopt_sites={} existing_maps={} payload_slots={:?} storeback_slots={:?}",
            compiled.deopt_sites.len(),
            compiled.tagged_runtime_payload_deopt_domain_maps.len(),
            runtime_contract.payload_slots,
            runtime_contract.storeback_slots,
        );
    }
    if !tagged_entry || mismatch.is_some() {
        return;
    }

    for site in &compiled.deopt_sites {

        if let Some(map) = tagged_runtime_payload_map_from_mixed_domain_maps(
            site,
            runtime_contract,
            &compiled.object_field_rmw_deopt_domain_maps,
        ) {
            if !compiled
                .tagged_runtime_payload_deopt_domain_maps
                .iter()
                .any(|existing| existing.resume_pc == site.resume_pc)
            {
                if trace {
                    eprintln!(
                        "[lejit-tagged-payload-map-publication] phase=site resume_pc={} published=true reason=exact-mixed-domain-bridge objects={:?} numerics={:?} f64={:?} strings={:?} object_stack={:?} f64_stack={:?} string_stack={:?}",
                        site.resume_pc,
                        map.object_local_slots,
                        map.numeric_local_slots,
                        map.f64_bits_local_slots,
                        map.owned_string_local_slots,
                        map.object_stack_indices,
                        map.f64_bits_stack_indices,
                        map.owned_string_stack_indices,
                    );
                }
                compiled.tagged_runtime_payload_deopt_domain_maps.push(map);
                continue;
            }
        }
        if site.stack_depth != 0 || !site.stack_slots.is_empty() {
            if trace {
                eprintln!(
                    "[lejit-tagged-payload-map-publication] phase=site resume_pc={} published=false reason=stackful stack_depth={} stack_slots={:?}",
                    site.resume_pc, site.stack_depth, site.stack_slots,
                );
            }
            continue;
        }
        let mut object_local_slots = Vec::new();
        let mut numeric_local_slots = Vec::new();
        let f64_bits_local_slots = Vec::new();
        let mut owned_string_local_slots = Vec::new();
        let mut materialized_local_slots = Vec::new();
        let mut complete = true;
        for live in &site.live_locals {
            let slot = usize::from(live.interp_slot);
            if runtime_contract.object_payload_slots.contains(&slot) {
                object_local_slots.push(live.interp_slot);
            } else if runtime_contract.string_payload_slots.contains(&slot) {
                owned_string_local_slots.push(live.interp_slot);
            } else if scalar_contract.i64_payload_slots.contains(&slot) {
                numeric_local_slots.push(live.interp_slot);
            } else if runtime_contract
                .runtime_numeric_payload_slots
                .contains(&slot)
            {

                numeric_local_slots.push(live.interp_slot);
            } else {
                complete = false;
                break;
            }
            materialized_local_slots.push(live.interp_slot);
        }

        if !complete
            || (materialized_local_slots.is_empty()
                && (site.stack_depth != 0 || !site.stack_slots.is_empty()))
        {
            if trace {
                eprintln!(
                    "[lejit-tagged-payload-map-publication] phase=site resume_pc={} published=false reason=incomplete-live-domain live_locals={:?}",
                    site.resume_pc, site.live_locals,
                );
            }
            continue;
        }
        if compiled
            .tagged_runtime_payload_deopt_domain_maps
            .iter()

            .any(|existing| existing.resume_pc == site.resume_pc)
        {
            if trace {
                eprintln!(
                    "[lejit-tagged-payload-map-publication] phase=site resume_pc={} published=false reason=existing-specialized-map",
                    site.resume_pc,
                );
            }
            continue;
        }
        let map = TaggedRuntimePayloadDeoptDomainMap {
            resume_pc: site.resume_pc,
            object_local_slots,
            numeric_local_slots,
            f64_bits_local_slots,
            owned_string_local_slots,
            materialized_local_slots,
            object_stack_indices: Vec::new(),
            f64_bits_stack_indices: Vec::new(),
            owned_string_stack_indices: Vec::new(),
        };
        if map.matches_tagged_runtime_payload_site(site) {
            if trace {
                eprintln!(
                    "[lejit-tagged-payload-map-publication] phase=site resume_pc={} published=true objects={:?} numerics={:?} strings={:?} materialized={:?}",
                    site.resume_pc,
                    map.object_local_slots,
                    map.numeric_local_slots,
                    map.owned_string_local_slots,
                    map.materialized_local_slots,
                );
            }
            compiled.tagged_runtime_payload_deopt_domain_maps.push(map);
        } else if trace {
            eprintln!(
                "[lejit-tagged-payload-map-publication] phase=site resume_pc={} published=false reason=map-site-mismatch live_locals={:?}",
                site.resume_pc, site.live_locals,
            );
        }
    }
}

pub(super) fn tagged_runtime_payload_map_from_mixed_domain_maps(
    site: &crate::deopt::DeoptSite,
    runtime_contract: &OsrRuntimePayloadContinuationContract,
    mixed_maps: &[ObjectFieldRmwDeoptDomainMap],
) -> Option<TaggedRuntimePayloadDeoptDomainMap> {
    let typed_slots = runtime_contract.typed_slots()?;
    let slot_kind = |slot: u16| {
        typed_slots
            .iter()
            .find(|typed| typed.slot == usize::from(slot))
            .map(|typed| typed.kind)
    };
    let mut candidates = mixed_maps
        .iter()
        .filter(|map| mixed_domain_map_is_complete_for_tagged_projection(map, site));
    let map = candidates.next()?;

    if candidates.next().is_some() {
        return None;
    }
    if !map
        .object_local_slots
        .iter()
        .all(|slot| slot_kind(*slot) == Some(OsrRuntimePayloadKind::ObjectIdentity))
        || !map
            .owned_string_local_slots
            .iter()
            .all(|slot| slot_kind(*slot) == Some(OsrRuntimePayloadKind::String))
        || !map
            .numeric_local_slots
            .iter()
            .all(|slot| slot_kind(*slot) == Some(OsrRuntimePayloadKind::NumericF64))
    {
        return None;
    }

    let numeric_local_slots = map
        .numeric_local_slots
        .iter()
        .copied()
        .filter(|slot| !map.f64_bits_local_slots.contains(slot))
        .collect();
    let projected = TaggedRuntimePayloadDeoptDomainMap {
        resume_pc: map.resume_pc,
        object_local_slots: map.object_local_slots.clone(),
        numeric_local_slots,
        f64_bits_local_slots: map.f64_bits_local_slots.clone(),
        owned_string_local_slots: map.owned_string_local_slots.clone(),
        materialized_local_slots: map.materialized_local_slots.clone(),
        object_stack_indices: map.object_stack_indices.clone(),
        f64_bits_stack_indices: map.f64_bits_stack_indices.clone(),
        owned_string_stack_indices: map.owned_string_stack_indices.clone(),
    };
    projected
        .matches_tagged_runtime_payload_site(site)
        .then_some(projected)
}

fn mixed_domain_map_is_complete_for_tagged_projection(
    map: &ObjectFieldRmwDeoptDomainMap,
    site: &crate::deopt::DeoptSite,
) -> bool {
    if !map.ready_for_mixed_domain_frame_snapshot || map.resume_pc != site.resume_pc {
        return false;
    }
    let mut local_slots = std::collections::HashSet::new();
    let normalized_numeric = map
        .numeric_local_slots
        .iter()
        .copied()
        .filter(|slot| !map.f64_bits_local_slots.contains(slot));
    if !map
        .object_local_slots
        .iter()
        .copied()
        .chain(normalized_numeric)
        .chain(map.f64_bits_local_slots.iter().copied())
        .chain(map.owned_string_local_slots.iter().copied())
        .all(|slot| local_slots.insert(slot))
    {
        return false;
    }
    let live_slots = site
        .live_locals
        .iter()
        .map(|live| live.interp_slot)
        .collect::<std::collections::HashSet<_>>();
    let materialized = map
        .materialized_local_slots
        .iter()
        .copied()
        .collect::<std::collections::HashSet<_>>();
    if live_slots.len() != site.live_locals.len()
        || materialized.len() != map.materialized_local_slots.len()
        || local_slots != live_slots
        || materialized != live_slots
        || usize::from(site.stack_depth) != site.stack_slots.len()
        || !site
            .stack_slots
            .iter()
            .enumerate()
            .all(|(index, slot)| slot.interp_slot == index as u16)
    {
        return false;
    }
    let mut stack_lanes = std::collections::HashSet::new();
    map.object_stack_indices
        .iter()
        .chain(&map.f64_bits_stack_indices)
        .chain(&map.owned_string_stack_indices)
        .all(|index| usize::from(*index) < site.stack_slots.len() && stack_lanes.insert(*index))
        && stack_lanes.len() == usize::from(site.stack_depth)
}

pub fn compile_function_osr_mixed_scalar_storeback_entry_this_object_payload_with_runtime_payload_contract(
    proto: &FunctionProto,
    direct_call_leafs: &[DirectCallLeafSpec],
    scalar_contract: &OsrScalarStorebackContract,
    runtime_contract: &OsrRuntimePayloadContinuationContract,
    stable_callee_preloads: &[StableCalleePreloadSpec],
    stable_host_global_preloads: &[StableHostGlobalObjectPreloadSpec],
    stable_host_object_preloads: &[StableHostObjectPreloadSpec],
    stable_object_upvalue_preloads: &[StableObjectUpvaluePreloadSpec],
    stable_numeric_upvalue_preloads: &[StableNumericUpvaluePreloadSpec],
    stable_string_upvalue_preloads: &[StableStringUpvaluePreloadSpec],
) -> Result<CompiledFn, String> {
    with_entry_this_object_payload_policy(|| {
        compile_function_osr_mixed_scalar_storeback_with_runtime_payload_contract(
            proto,
            direct_call_leafs,
            scalar_contract,
            runtime_contract,
            stable_callee_preloads,
            stable_host_global_preloads,
            stable_host_object_preloads,
            stable_object_upvalue_preloads,
            stable_numeric_upvalue_preloads,
            stable_string_upvalue_preloads,
        )
    })
}

pub fn compile_function_osr_mixed_scalar_storeback_entry_this_object_payload_policy(
    proto: &FunctionProto,
    direct_call_leafs: &[DirectCallLeafSpec],
    contract: &OsrScalarStorebackContract,
    stable_callee_preloads: &[StableCalleePreloadSpec],
    stable_host_global_preloads: &[StableHostGlobalObjectPreloadSpec],
    stable_host_object_preloads: &[StableHostObjectPreloadSpec],
    stable_object_upvalue_preloads: &[StableObjectUpvaluePreloadSpec],
    stable_numeric_upvalue_preloads: &[StableNumericUpvaluePreloadSpec],
    stable_string_upvalue_preloads: &[StableStringUpvaluePreloadSpec],
) -> Result<CompiledFn, String> {
    with_entry_this_object_payload_policy(|| {
        compile_function_osr_mixed_scalar_storeback(
            proto,
            direct_call_leafs,
            contract,
            stable_callee_preloads,
            stable_host_global_preloads,
            stable_host_object_preloads,
            stable_object_upvalue_preloads,
            stable_numeric_upvalue_preloads,
            stable_string_upvalue_preloads,
        )
    })
}

pub fn compile_function_osr_mixed_scalar_storeback_shape_trip_frame_base_carrier(
    proto: &FunctionProto,
    direct_call_leafs: &[DirectCallLeafSpec],
    contract: &OsrScalarStorebackContract,
    stable_callee_preloads: &[StableCalleePreloadSpec],
    stable_host_global_preloads: &[StableHostGlobalObjectPreloadSpec],
    stable_host_object_preloads: &[StableHostObjectPreloadSpec],
    stable_object_upvalue_preloads: &[StableObjectUpvaluePreloadSpec],
    stable_numeric_upvalue_preloads: &[StableNumericUpvaluePreloadSpec],
    stable_string_upvalue_preloads: &[StableStringUpvaluePreloadSpec],
    request: &crate::deopt::ShapeTripFrameBaseCarrierRequest,
) -> Result<CompiledFn, String> {
    super::policy::with_shape_trip_frame_base_carrier_request(request, || {
        compile_function_osr_mixed_scalar_storeback(
            proto,
            direct_call_leafs,
            contract,
            stable_callee_preloads,
            stable_host_global_preloads,
            stable_host_object_preloads,
            stable_object_upvalue_preloads,
            stable_numeric_upvalue_preloads,
            stable_string_upvalue_preloads,
        )
    })
}

pub fn compile_function_osr_mixed_scalar_storeback_runtime_payload_shape_trip_frame_base_carrier(
    proto: &FunctionProto,
    direct_call_leafs: &[DirectCallLeafSpec],
    scalar_contract: &OsrScalarStorebackContract,
    runtime_contract: &OsrRuntimePayloadContinuationContract,
    stable_callee_preloads: &[StableCalleePreloadSpec],
    stable_host_global_preloads: &[StableHostGlobalObjectPreloadSpec],
    stable_host_object_preloads: &[StableHostObjectPreloadSpec],
    stable_object_upvalue_preloads: &[StableObjectUpvaluePreloadSpec],
    stable_numeric_upvalue_preloads: &[StableNumericUpvaluePreloadSpec],
    stable_string_upvalue_preloads: &[StableStringUpvaluePreloadSpec],
    request: &crate::deopt::ShapeTripFrameBaseCarrierRequest,
) -> Result<CompiledFn, String> {
    super::policy::with_shape_trip_frame_base_carrier_request(request, || {
        let mut compiled =
            compile_function_osr_mixed_scalar_storeback_with_runtime_payload_contract(
                proto,
                direct_call_leafs,
                scalar_contract,
                runtime_contract,
                stable_callee_preloads,
                stable_host_global_preloads,
                stable_host_object_preloads,
                stable_object_upvalue_preloads,
                stable_numeric_upvalue_preloads,
                stable_string_upvalue_preloads,
            )?;

        let slot = usize::from(request.interp_slot);
        let site = request.deopt_site();
        let object_slots = if runtime_contract.object_payload_slots.contains(&slot) {
            vec![request.interp_slot]
        } else {
            Vec::new()
        };
        let string_slots = if runtime_contract.string_payload_slots.contains(&slot) {
            vec![request.interp_slot]
        } else {
            Vec::new()
        };
        let numeric_slots = if runtime_contract
            .runtime_numeric_payload_slots
            .contains(&slot)
        {
            vec![request.interp_slot]
        } else {
            Vec::new()
        };
        if !(object_slots.is_empty() && string_slots.is_empty() && numeric_slots.is_empty())
            && compiled.deopt_sites.len() == 1
            && compiled.deopt_sites[0].reason == site.reason
            && compiled.deopt_sites[0].resume_pc == site.resume_pc
            && compiled.deopt_sites[0].live_locals.len() == 1
            && compiled.deopt_sites[0].live_locals[0].interp_slot == request.interp_slot
            && compiled.deopt_sites[0].stack_depth == 0
            && compiled.deopt_sites[0].stack_slots.is_empty()
        {

            compiled
                .tagged_runtime_payload_deopt_domain_maps
                .retain(|map| map.resume_pc != site.resume_pc);
            compiled.tagged_runtime_payload_deopt_domain_maps.push(
                TaggedRuntimePayloadDeoptDomainMap {
                    resume_pc: site.resume_pc,
                    object_local_slots: object_slots,
                    numeric_local_slots: Vec::new(),
                    f64_bits_local_slots: numeric_slots,
                    owned_string_local_slots: string_slots,
                    materialized_local_slots: vec![request.interp_slot],
                    object_stack_indices: Vec::new(),
                    f64_bits_stack_indices: Vec::new(),
                    owned_string_stack_indices: Vec::new(),
                },
            );
        }
        Ok(compiled)
    })
}

pub fn compile_function_osr_mdoa_f64_mixed_scalar_storeback(
    proto: &FunctionProto,
    direct_call_leafs: &[DirectCallLeafSpec],
    contract: &OsrScalarStorebackContract,
    stable_callee_preloads: &[StableCalleePreloadSpec],
    stable_host_global_preloads: &[StableHostGlobalObjectPreloadSpec],
    stable_host_object_preloads: &[StableHostObjectPreloadSpec],
    stable_object_upvalue_preloads: &[StableObjectUpvaluePreloadSpec],
    stable_numeric_upvalue_preloads: &[StableNumericUpvaluePreloadSpec],
    stable_string_upvalue_preloads: &[StableStringUpvaluePreloadSpec],
) -> Result<CompiledFn, String> {
    let prior_range_guard = std::env::var_os("CRUFT_LEJIT_OSR_ENTRY_RANGE_GUARDS");
    let prior_acc_range_guard = std::env::var_os("CRUFT_LEJIT_PACKED_READ_ACC_RANGE");
    std::env::set_var("CRUFT_LEJIT_OSR_ENTRY_RANGE_GUARDS", "0");
    std::env::set_var("CRUFT_LEJIT_PACKED_READ_ACC_RANGE", "0");
    let compiled = compile_function_inner_with_contract(
        proto,
        true,
        false,
        true,
        direct_call_leafs,
        &[],
        &[],
        stable_callee_preloads,
        stable_host_global_preloads,
        stable_host_object_preloads,
        stable_object_upvalue_preloads,
        stable_numeric_upvalue_preloads,
        stable_string_upvalue_preloads,
        false,
        None,
        Some(contract),
    );
    match prior_range_guard {
        Some(value) => std::env::set_var("CRUFT_LEJIT_OSR_ENTRY_RANGE_GUARDS", value),
        None => std::env::remove_var("CRUFT_LEJIT_OSR_ENTRY_RANGE_GUARDS"),
    }
    match prior_acc_range_guard {
        Some(value) => std::env::set_var("CRUFT_LEJIT_PACKED_READ_ACC_RANGE", value),
        None => std::env::remove_var("CRUFT_LEJIT_PACKED_READ_ACC_RANGE"),
    }
    compiled
}

pub fn compile_function_predicate_leaf_result_abi(
    proto: &FunctionProto,
) -> Result<CompiledFn, String> {
    if !predicate_leaf_result_abi_candidate(proto) {
        return Err(
            "predicate leaf result ABI requires an arity-0/1/2 boolean-expression return candidate"
                .to_string(),
        );
    }
    compile_function_inner_with_contract_projection(
        proto,
        false,
        false,
        proto.params != 0 || !proto.locals.is_empty(),
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
        true,
        None,
        None,
        EntryReturnProjectionAbi::InternalPredicateF64,
        &[],
        None,
    )
}

pub fn compile_function_predicate_call_bearing_result_abi(
    proto: &FunctionProto,
) -> Result<CompiledFn, String> {
    if !predicate_call_bearing_result_abi_candidate(proto) {
        return Err(
            "call-bearing predicate result ABI requires an arity-0/1/2 boolean-expression return candidate with explicit runtime calls"
                .to_string(),
        );
    }
    compile_function_inner_with_contract_projection(
        proto,
        false,
        false,
        true,
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
        true,
        None,
        None,
        EntryReturnProjectionAbi::InternalPredicateF64,
        &[],
        None,
    )
}

pub fn compile_function_predicate_call_bearing_result_abi_with_direct_call_leafs_and_stable_preloads(
    proto: &FunctionProto,
    direct_call_leafs: &[DirectCallLeafSpec],
    stable_callee_preloads: &[StableCalleePreloadSpec],
    stable_host_global_preloads: &[StableHostGlobalObjectPreloadSpec],
    stable_object_upvalue_preloads: &[StableObjectUpvaluePreloadSpec],
) -> Result<CompiledFn, String> {
    if !predicate_call_bearing_result_abi_candidate(proto) {
        return Err(
            "call-bearing predicate result ABI requires an arity-0/1/2 boolean-expression return candidate with explicit runtime calls"
                .to_string(),
        );
    }
    compile_function_inner_with_contract_projection(
        proto,
        false,
        false,
        true,
        direct_call_leafs,
        &[],
        &[],
        stable_callee_preloads,
        stable_host_global_preloads,
        &[],
        stable_object_upvalue_preloads,
        &[],
        &[],
        true,
        None,
        None,
        EntryReturnProjectionAbi::InternalPredicateF64,
        &[],
        None,
    )
}

pub fn compile_function_entry_this_payload_predicate_call_bearing_result_abi_with_stable_preloads(
    proto: &FunctionProto,
    stable_callee_preloads: &[StableCalleePreloadSpec],
    stable_host_global_preloads: &[StableHostGlobalObjectPreloadSpec],
    stable_object_upvalue_preloads: &[StableObjectUpvaluePreloadSpec],
) -> Result<CompiledFn, String> {
    if !predicate_call_bearing_result_abi_candidate(proto) {
        return Err(
            "entry-this call-bearing predicate result ABI requires an arity-0/1/2 boolean-expression return candidate with explicit runtime calls"
                .to_string(),
        );
    }
    with_entry_this_object_payload_policy(|| {
        compile_function_inner_with_contract_projection(
            proto,
            false,
            false,
            true,
            &[],
            &[],
            &[],
            stable_callee_preloads,
            stable_host_global_preloads,
            &[],
            stable_object_upvalue_preloads,
            &[],
            &[],
            true,
            None,
            None,
            EntryReturnProjectionAbi::InternalPredicateF64,
            &[],
            None,
        )
    })
}

pub fn compile_function_entry_this_payload_predicate_leaf_result_abi_with_stable_preloads(
    proto: &FunctionProto,
    stable_callee_preloads: &[StableCalleePreloadSpec],
    stable_host_global_preloads: &[StableHostGlobalObjectPreloadSpec],
    stable_object_upvalue_preloads: &[StableObjectUpvaluePreloadSpec],
) -> Result<CompiledFn, String> {
    if !predicate_leaf_result_abi_candidate(proto) {
        return Err(
            "entry-this predicate leaf result ABI requires an arity-0/1/2 boolean-expression return candidate"
                .to_string(),
        );
    }
    with_entry_this_object_payload_policy(|| {
        compile_function_inner_with_contract_projection(
            proto,
            false,
            false,
            true,
            &[],
            &[],
            &[],
            stable_callee_preloads,
            stable_host_global_preloads,
            &[],
            stable_object_upvalue_preloads,
            &[],
            &[],
            true,
            None,
            None,
            EntryReturnProjectionAbi::InternalPredicateF64,
            &[],
            None,
        )
    })
}

pub fn compile_function_predicate_leaf_result_abi_with_direct_call_leafs_and_stable_preloads(
    proto: &FunctionProto,
    direct_call_leafs: &[DirectCallLeafSpec],
    stable_callee_preloads: &[StableCalleePreloadSpec],
    stable_host_global_preloads: &[StableHostGlobalObjectPreloadSpec],
    stable_object_upvalue_preloads: &[StableObjectUpvaluePreloadSpec],
) -> Result<CompiledFn, String> {
    if !predicate_leaf_result_abi_candidate(proto) {
        return Err(
            "predicate leaf result ABI requires an arity-0/1/2 boolean-expression return candidate"
                .to_string(),
        );
    }
    compile_function_inner_with_contract_projection(
        proto,
        false,
        false,
        true,
        direct_call_leafs,
        &[],
        &[],
        stable_callee_preloads,
        stable_host_global_preloads,
        &[],
        stable_object_upvalue_preloads,
        &[],
        &[],
        true,
        None,
        None,
        EntryReturnProjectionAbi::InternalPredicateF64,
        &[],
        None,
    )
}

#[cfg(test)]
mod ordinary_packed_read_entry_tests {
    use super::*;
    use rusty_js_bytecode::compiler::LocalDescriptor;
    use rusty_js_bytecode::op::{encode_op, encode_u16, Op};

    fn ordinary_read_proto() -> FunctionProto {
        let mut bytecode = Vec::new();
        encode_op(&mut bytecode, Op::LoadLocal);
        encode_u16(&mut bytecode, 1);
        encode_op(&mut bytecode, Op::LoadLocal);
        encode_u16(&mut bytecode, 0);
        encode_op(&mut bytecode, Op::GetIndex);
        encode_op(&mut bytecode, Op::Return);
        let mut proto = super::super::test_fixtures::empty_proto(bytecode, 2);
        proto.locals = (0..2)
            .map(|slot| LocalDescriptor {
                name: format!("p{slot}"),
                kind: rusty_js_ast::VariableKind::Var,
                depth: 0,
                top_level_lexical: false,
                script_global_var: false,
                pure_local_no_mirror: false,
            })
            .collect();
        proto
    }

    #[test]
    fn ordinary_read_factory_publishes_exact_object_second_abi() {
        let proto = ordinary_read_proto();
        let compiled = compile_ordinary_packed_read_entry(&proto)
            .expect("ordinary read should compile through the exact object ABI");

        assert!(matches!(compiled.func, JitFn::Arity2ObjectSecond(_)));
        assert_eq!(
            compiled.ordinary_packed_read_entry_request,
            Some(OrdinaryPackedReadEntryRequest {
                object_param_slot: 1,
                indexed_read_count: 1,
            })
        );
        assert_eq!(compiled.deopt_sites.len(), 1);
        assert_eq!(compiled.ordinary_packed_positive_step_range_request, None);
        let miss = &compiled.deopt_sites[0];
        assert!(matches!(
            miss.reason,
            crate::deopt::DeoptReason::Site135HolePrototypeMiss { read_pc: 6 }
        ));
        assert_eq!(miss.resume_pc, 6);
        assert!(miss.live_locals.is_empty());
        assert_eq!(miss.stack_depth, 2);
        assert_eq!(miss.stack_slots.len(), 2);
        assert_eq!(miss.stack_slots[0].interp_slot, 0);
        assert_eq!(miss.stack_slots[1].interp_slot, 1);
    }

    #[test]
    fn ordinary_read_factory_refuses_non_read_body() {
        let proto = super::super::test_fixtures::empty_proto(vec![Op::ReturnUndef as u8], 2);
        assert!(compile_ordinary_packed_read_entry(&proto).is_err());
    }
}
