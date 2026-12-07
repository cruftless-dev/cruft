
use super::lejit_direct_call_helpers::osr_stable_callee_direct_call_leaf_specs;
use super::lejit_env::{
    lejit_site182_deopt_bearing_bridge_probe_requested,
    lejit_site182_no_deopt_selector_execute_requested,
};
use super::lejit_osr_invoke_telemetry::{
    trace_osr_outer_slice_runtime_bridge_blocked, trace_osr_outer_slice_runtime_bridge_error,
    trace_osr_outer_slice_runtime_bridge_installed, trace_osr_outer_slice_runtime_bridge_memo,
    trace_site182_deopt_bearing_bridge_probe_compiled,
    trace_site182_no_deopt_direct_body_contract_probe_compile_error,
    trace_site182_no_deopt_direct_body_contract_probe_compiled,
    trace_site182_no_deopt_selector_compiled, OsrOuterSliceRuntimeBridgeCompiledRow,
};
use super::lejit_osr_preload::{
    osr_rewrite_nonleading_upvalue_call0_preloads, osr_rewrite_object_upvalue_preloads,
};
use super::lejit_osr_types::{
    osr_memo_key_for_bytecode, OsrCompiled, OsrInvokeKind, OsrMemoVariant, OsrStableCalleePreload,
    OsrStableObjectUpvaluePreload,
};
use super::lejit_outer_slice::{
    call_result_factor_indexed_read_continuation_contract,
    factor_read_carrier_outer_slice_candidate,
    flow_event_call_result_indexed_read_receiver_carrier,
    flow_event_outer_slice_contract_candidate, osr_deopt_site_remap_samples,
    osr_deopt_site_source_windows, outer_slice_direct_body_abi_probe,
    outer_slice_direct_body_contract_carrier, outer_slice_lowering_contract,
    outer_slice_stable_preload_direct_call_leaf_specs,
    outer_slice_synthetic_proto_normalizer_probe, outer_slice_writeback_resume_plan,
    strict_outer_slice_contract_candidate, OsrOuterSliceCallableAbiPublicationProbe,
    OsrOuterSliceContractCandidate, OsrOuterSliceDirectBodyAbiProbe,
    OsrOuterSliceDirectBodyContractCarrier, OsrOuterSliceSyntheticProtoNormalizerProbe,
    OsrOuterSliceTranslatorEmitterProbe,
};
use super::lejit_outer_slice_proto::outer_slice_synthetic_function_proto_with_locals;
use super::lejit_telemetry::lejit_spectral_array_fact;
use super::osr_admission::slice_local_flow_event_trace;
use super::runtime_env::cruft_env_var;
use super::{Frame, Runtime};

pub(super) struct OuterSliceBridgeCoordinate {
    pub(super) outer_site_pc: usize,
    pub(super) source_entry_pc: usize,
    pub(super) source_end_pc: usize,
}

pub(super) fn materialize_outer_slice_generic_mixed_bridge(
    func: rusty_js_jit::CompiledFn,
    proto: rusty_js_bytecode::compiler::FunctionProto,
    coordinate: OuterSliceBridgeCoordinate,
    contract_carrier: OsrOuterSliceDirectBodyContractCarrier,
    stable_callee_preloads: Vec<OsrStableCalleePreload>,
    stable_object_upvalue_preloads: Vec<OsrStableObjectUpvaluePreload>,
) -> std::rc::Rc<OsrCompiled> {
    std::rc::Rc::new(OsrCompiled {
        rewrite_pc_map: None,
        func,
        proto,
        invoke_kind: OsrInvokeKind::GenericMixedScalarReturn {
            payload_slots: contract_carrier.payload_slots,
            i64_payload_slots: contract_carrier.i64_payload_slots,
            object_payload_slots: contract_carrier.object_payload_slots,
        },
        stable_callee_preloads,
        script_global_callee_preloads: Vec::new(),
        stable_host_global_preloads: Vec::new(),
        stable_host_object_preloads: Vec::new(),
        stable_object_upvalue_preloads,
        stable_numeric_upvalue_preloads: Vec::new(),
        stable_string_upvalue_preloads: Vec::new(),
        local_object_identity_specs: Vec::new(),
        source_site_pc: coordinate.outer_site_pc,
        source_entry_pc: coordinate.source_entry_pc,
        source_end_pc: coordinate.source_end_pc,
        compact_frame_writeback_slots: None,
        compact_frame_continuation_pc: None,
        compact_frame_receiver_metadata: None,
        structural_packed_source_descriptors: None,
    })
}

pub(super) fn materialize_outer_slice_frame_array_bridge(
    func: rusty_js_jit::CompiledFn,
    proto: rusty_js_bytecode::compiler::FunctionProto,
    coordinate: OuterSliceBridgeCoordinate,
    stable_callee_preloads: Vec<OsrStableCalleePreload>,
    stable_object_upvalue_preloads: Vec<OsrStableObjectUpvaluePreload>,
) -> std::rc::Rc<OsrCompiled> {
    std::rc::Rc::new(OsrCompiled {
        rewrite_pc_map: None,
        func,
        proto,
        invoke_kind: OsrInvokeKind::FrameArray,
        stable_callee_preloads,
        script_global_callee_preloads: Vec::new(),
        stable_host_global_preloads: Vec::new(),
        stable_host_object_preloads: Vec::new(),
        stable_object_upvalue_preloads,
        stable_numeric_upvalue_preloads: Vec::new(),
        stable_string_upvalue_preloads: Vec::new(),
        local_object_identity_specs: Vec::new(),
        source_site_pc: coordinate.outer_site_pc,
        source_entry_pc: coordinate.source_entry_pc,
        source_end_pc: coordinate.source_end_pc,
        compact_frame_writeback_slots: None,
        compact_frame_continuation_pc: None,
        compact_frame_receiver_metadata: None,
        structural_packed_source_descriptors: None,
    })
}

pub(super) fn outer_slice_callable_abi_publication_probe(
    rt_ptr: *const Runtime,
    frame: &Frame<'_>,
    site_pc: usize,
    source_entry_pc: usize,
    normalizer: &OsrOuterSliceSyntheticProtoNormalizerProbe,
    abi: &OsrOuterSliceDirectBodyAbiProbe,
) -> OsrOuterSliceCallableAbiPublicationProbe {
    let rewrite = osr_rewrite_nonleading_upvalue_call0_preloads(
        rt_ptr,
        frame,
        site_pc,
        source_entry_pc,
        normalizer.normalized_bytecode.clone(),
        frame.locals_names.to_vec(),
    );
    let (bytecode, locals, stable_callee_preloads, stable_callee_preload_specs) = match rewrite {
        Some((bytecode, locals, preloads, specs)) => (bytecode, locals, preloads, specs),
        None => (
            normalizer.normalized_bytecode.clone(),
            frame.locals_names.to_vec(),
            Vec::new(),
            Vec::new(),
        ),
    };
    let (bytecode, locals, stable_object_upvalue_specs) = match osr_rewrite_object_upvalue_preloads(
        rt_ptr,
        frame,
        site_pc,
        source_entry_pc,
        bytecode.clone(),
        locals.clone(),
    ) {
        Some((bytecode, locals, _preloads, specs)) => (bytecode, locals, specs),
        None => (bytecode, locals, Vec::new()),
    };
    let stable_callee_preload_slots = stable_callee_preload_specs
        .iter()
        .map(|spec| usize::from(spec.callee_slot))
        .collect::<Vec<_>>();
    let proto = outer_slice_synthetic_function_proto_with_locals(frame, site_pc, bytecode, locals);
    let direct_call_leaf_specs = osr_stable_callee_direct_call_leaf_specs(
        unsafe { &*rt_ptr },
        &stable_callee_preloads,
        &proto,
    );
    let mut payload_slots = abi.object_payload_slots.clone();
    payload_slots.extend(abi.numeric_payload_slots.iter().copied());
    payload_slots.sort_unstable();
    payload_slots.dedup();
    let contract = rusty_js_jit::OsrScalarStorebackContract {
        payload_slots: payload_slots.clone(),
        i64_payload_slots: Vec::new(),
        object_payload_slots: abi.object_payload_slots.clone(),
        string_payload_slots: Vec::new(),
        storeback_slots: Some(abi.storeback_slots.clone()),
        storeback_suffix_literals: Vec::new(),
    };
    match rusty_js_jit::compile_function_osr_mixed_scalar_storeback(
        &proto,
        &direct_call_leaf_specs,
        &contract,
        &stable_callee_preload_specs,
        &[],
        &[],
        &stable_object_upvalue_specs,
        &[],
        &[],
    ) {
        Ok(compiled) => {
            let (deopt_resume_remaps, deopt_reason_payload_remaps) =
                osr_deopt_site_remap_samples(&compiled.deopt_sites, source_entry_pc);
            let deopt_reason_source_windows = osr_deopt_site_source_windows(
                frame.bytecode,
                &compiled.deopt_sites,
                source_entry_pc,
            );
            OsrOuterSliceCallableAbiPublicationProbe {
                status: "published",
                payload_slots,
                object_payload_slots: abi.object_payload_slots.clone(),
                storeback_slots: abi.storeback_slots.clone(),
                stable_callee_preload_slots,
                compile_status: "ok".to_string(),
                published_scalar_arity: Some(compiled.func.osr_scalar_arity()),
                deopt_site_count: Some(compiled.deopt_sites.len()),
                deopt_resume_remaps,
                deopt_reason_payload_remaps,
                deopt_reason_source_windows,
                refused_reason: "none",
                next_step: "derive-opt-in-runtime-dispatch-for-published-direct-body-abi",
            }
        }
        Err(error) => OsrOuterSliceCallableAbiPublicationProbe {
            status: "refused",
            payload_slots,
            object_payload_slots: abi.object_payload_slots.clone(),
            storeback_slots: abi.storeback_slots.clone(),
            stable_callee_preload_slots,
            compile_status: error,
            published_scalar_arity: None,
            deopt_site_count: None,
            deopt_resume_remaps: Vec::new(),
            deopt_reason_payload_remaps: Vec::new(),
            deopt_reason_source_windows: Vec::new(),
            refused_reason: "mixed-scalar-storeback-compiler-rejected-direct-body",
            next_step: "derive-compiler-contract-for-outer-slice-direct-body-abi",
        },
    }
}

pub(super) fn outer_slice_translator_emitter_probe(
    rt_ptr: *const Runtime,
    frame: &Frame<'_>,
    site_pc: usize,
    source_entry_pc: usize,
    normalizer: &OsrOuterSliceSyntheticProtoNormalizerProbe,
) -> OsrOuterSliceTranslatorEmitterProbe {
    let rewrite = osr_rewrite_nonleading_upvalue_call0_preloads(
        rt_ptr,
        frame,
        site_pc,
        source_entry_pc,
        normalizer.normalized_bytecode.clone(),
        frame.locals_names.to_vec(),
    );
    let (bytecode, locals, stable_callee_preloads, stable_callee_preload_specs) = match rewrite {
        Some((bytecode, locals, preloads, specs)) => (bytecode, locals, preloads, specs),
        None => (
            normalizer.normalized_bytecode.clone(),
            frame.locals_names.to_vec(),
            Vec::new(),
            Vec::new(),
        ),
    };
    let rewritten_byte_len = bytecode.len();
    let stable_callee_preload_count = stable_callee_preload_specs.len();
    let stable_callee_preload_slots = stable_callee_preload_specs
        .iter()
        .map(|spec| usize::from(spec.callee_slot))
        .collect::<Vec<_>>();
    let proto = outer_slice_synthetic_function_proto_with_locals(frame, site_pc, bytecode, locals);
    let direct_call_leaf_specs = osr_stable_callee_direct_call_leaf_specs(
        unsafe { &*rt_ptr },
        &stable_callee_preloads,
        &proto,
    );
    let compiled = if stable_callee_preload_specs.is_empty() {
        rusty_js_jit::compile_function_osr(&proto)
    } else {
        rusty_js_jit::compile_function_osr_with_facts_and_stable_preloads_and_string(
            &proto,
            &direct_call_leaf_specs,
            &[],
            &stable_callee_preload_specs,
            &[],
            &[],
            &[],
            &[],
            &[],
        )
    };
    match compiled {
        Ok(compiled) => OsrOuterSliceTranslatorEmitterProbe {
            status: "ok",
            normalized_byte_len: normalizer.normalized_byte_len,
            rewritten_byte_len,
            stable_callee_preload_count,
            stable_callee_preload_slots,
            compile_status: "ok".to_string(),
            deopt_site_count: Some(compiled.deopt_sites.len()),
            scalar_arity: Some(compiled.func.osr_scalar_arity()),
            refused_reason: "runtime-invocation-disabled-until-parity",
            bridge_cache_site_pc: Some(site_pc),
            bridge_source_entry_pc: Some(source_entry_pc),
            bridge_source_end_pc: Some(source_entry_pc + normalizer.normalized_byte_len),
            bridge_invoke_kind: Some("frame-array"),
            bridge_install_gate: "CRUFT_LEJIT_OUTER_SLICE_DISPATCH_PROBE",
            next_step: "derive-opt-in-outer-slice-runtime-dispatch-bridge",
        },
        Err(error) => OsrOuterSliceTranslatorEmitterProbe {
            status: "err",
            normalized_byte_len: normalizer.normalized_byte_len,
            rewritten_byte_len,
            stable_callee_preload_count,
            stable_callee_preload_slots,
            next_step: if error.contains("OSR RMW not resume-eligible") {
                "derive-indexed-post-write-resume-or-final-write-no-deopt-proof"
            } else {
                "derive-translator-lowering-for-normalized-outer-slice-op"
            },
            compile_status: error,
            deopt_site_count: None,
            scalar_arity: None,
            refused_reason: "translator-emitter-rejected-normalized-outer-slice",
            bridge_cache_site_pc: None,
            bridge_source_entry_pc: None,
            bridge_source_end_pc: None,
            bridge_invoke_kind: None,
            bridge_install_gate: "not-installable",
        },
    }
}

pub(super) fn compile_outer_slice_runtime_bridge(
    rt_ptr: *const Runtime,
    frame: &Frame<'_>,
    outer_site_pc: usize,
    source_entry_pc: usize,
    source_end_pc: usize,
    normalizer: &OsrOuterSliceSyntheticProtoNormalizerProbe,
    candidate_override: Option<&OsrOuterSliceContractCandidate>,
) -> Result<std::rc::Rc<OsrCompiled>, String> {
    let rewrite = osr_rewrite_nonleading_upvalue_call0_preloads(
        rt_ptr,
        frame,
        outer_site_pc,
        source_entry_pc,
        normalizer.normalized_bytecode.clone(),
        frame.locals_names.to_vec(),
    );
    let (bytecode, locals, stable_callee_preloads, stable_callee_preload_specs) = match rewrite {
        Some((bytecode, locals, preloads, specs)) => (bytecode, locals, preloads, specs),
        None => (
            normalizer.normalized_bytecode.clone(),
            frame.locals_names.to_vec(),
            Vec::new(),
            Vec::new(),
        ),
    };
    let (bytecode, locals, stable_object_upvalue_preloads, stable_object_upvalue_specs) =
        match osr_rewrite_object_upvalue_preloads(
            rt_ptr,
            frame,
            outer_site_pc,
            source_entry_pc,
            bytecode.clone(),
            locals.clone(),
        ) {
            Some(rewrite) => rewrite,
            None => (bytecode, locals, Vec::new(), Vec::new()),
        };
    let proto =
        outer_slice_synthetic_function_proto_with_locals(frame, outer_site_pc, bytecode, locals);
    let factor_direct_body_candidate = outer_site_pc == 176 && candidate_override.is_some();
    let direct_call_leaf_specs = outer_slice_stable_preload_direct_call_leaf_specs(
        unsafe { &*rt_ptr },
        frame,
        &proto,
        &stable_callee_preloads,
        &stable_object_upvalue_preloads,
    );
    let direct_body_abi_execute = factor_direct_body_candidate
        || cruft_env_var("CRUFT_LEJIT_OUTER_SLICE_DIRECT_BODY_ABI_EXECUTE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false);
    if direct_body_abi_execute {
        let candidate = candidate_override
            .cloned()
            .or_else(|| {
                strict_outer_slice_contract_candidate(
                    frame.bytecode,
                    outer_site_pc,
                    source_entry_pc,
                    source_end_pc,
                )
                .or_else(|| {
                    let outer_flow_slots = (0..frame.locals.len()).collect::<Vec<_>>();
                    let outer_flow_events = slice_local_flow_event_trace(
                        frame.bytecode,
                        source_entry_pc,
                        source_end_pc,
                        &outer_flow_slots,
                        64,
                    );
                    flow_event_outer_slice_contract_candidate(
                        &outer_flow_events,
                        outer_site_pc,
                        source_entry_pc,
                        source_end_pc,
                    )
                })
            })
            .ok_or_else(|| "outer-slice direct-body ABI requested without contract".to_string())?;
        let plan = outer_slice_writeback_resume_plan(
            frame.bytecode,
            frame.locals.len(),
            &[
                candidate.outer_induction_slot,
                candidate.accumulator_slot,
                candidate.inner_induction_slot,
            ],
            &candidate,
        );
        let abi = outer_slice_direct_body_abi_probe(
            &candidate,
            &plan,
            &OsrOuterSliceTranslatorEmitterProbe {
                status: "ok",
                normalized_byte_len: normalizer.normalized_byte_len,
                rewritten_byte_len: proto.bytecode.len(),
                stable_callee_preload_count: stable_callee_preload_specs.len(),
                stable_callee_preload_slots: stable_callee_preload_specs
                    .iter()
                    .map(|spec| usize::from(spec.callee_slot))
                    .collect(),
                compile_status: "ok".to_string(),
                deopt_site_count: Some(1),
                scalar_arity: Some(Some(6)),
                refused_reason: "none",
                bridge_cache_site_pc: Some(outer_site_pc),
                bridge_source_entry_pc: Some(source_entry_pc),
                bridge_source_end_pc: Some(source_end_pc),
                bridge_invoke_kind: Some("generic-mixed-scalar-return"),
                bridge_install_gate: "CRUFT_LEJIT_OUTER_SLICE_DIRECT_BODY_ABI_EXECUTE",
                next_step: "probe-runtime-dispatch-for-published-direct-body-abi",
            },
        );
        let site182_final_write_no_deopt_execute = outer_site_pc == 182
            && cruft_env_var("CRUFT_LEJIT_SITE182_FINAL_WRITE_NO_DEOPT_EXECUTE")
                .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
                .unwrap_or(false);
        let suffix_storeback_widen_probe = outer_site_pc == 182
            && (site182_final_write_no_deopt_execute
                || cruft_env_var("CRUFT_LEJIT_SITE182_SUFFIX_STOREBACK_WIDEN_PROBE")
                    .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
                    .unwrap_or(false));
        let contract_carrier = outer_slice_direct_body_contract_carrier(
            frame.bytecode,
            &candidate,
            &abi,
            suffix_storeback_widen_probe,
        );
        let payload_slots = contract_carrier.payload_slots.clone();
        let storeback_slots = contract_carrier.storeback_slots.clone();
        let contract = contract_carrier.contract.clone();
        let site182_no_deopt_selector_execute = site182_final_write_no_deopt_execute
            && lejit_site182_no_deopt_selector_execute_requested();
        if outer_site_pc == 182
            && cruft_env_var("CRUFT_LEJIT_SITE182_NO_DEOPT_CONTRACT_PROBE")
                .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
                .unwrap_or(false)
        {
            let saved_indexed_post_write_probe =
                std::env::var("CRUFT_LEJIT_INDEXED_POST_WRITE_PROBE").ok();
            std::env::set_var("CRUFT_LEJIT_INDEXED_POST_WRITE_PROBE", "0");
            let no_deopt_compile = rusty_js_jit::compile_function_osr_mixed_scalar_storeback(
                &proto,
                &direct_call_leaf_specs,
                &contract,
                &stable_callee_preload_specs,
                &[],
                &[],
                &stable_object_upvalue_specs,
                &[],
                &[],
            );
            match saved_indexed_post_write_probe {
                Some(value) => std::env::set_var("CRUFT_LEJIT_INDEXED_POST_WRITE_PROBE", value),
                None => std::env::remove_var("CRUFT_LEJIT_INDEXED_POST_WRITE_PROBE"),
            }
            match no_deopt_compile {
                Ok(compiled) => {
                    let deopt_site_count = compiled.deopt_sites.len();
                    trace_site182_no_deopt_direct_body_contract_probe_compiled(
                        &payload_slots,
                        &abi.object_payload_slots,
                        &abi.storeback_slots,
                        compiled.func.osr_scalar_arity(),
                        deopt_site_count,
                        if deopt_site_count == 0 {
                            "derive-opt-in-no-deopt-selector-parity-and-cost-proof"
                        } else {
                            "deopt-table-required-by-compiler-even-with-post-write-probe-disabled"
                        },
                    );
                }
                Err(error) => trace_site182_no_deopt_direct_body_contract_probe_compile_error(
                    &payload_slots,
                    &abi.object_payload_slots,
                    &abi.storeback_slots,
                    &error,
                ),
            }
        }
        let saved_indexed_post_write_probe =
            std::env::var("CRUFT_LEJIT_INDEXED_POST_WRITE_PROBE").ok();
        let site182_direct_body_postwrite_compile = outer_site_pc == 182 && direct_body_abi_execute;
        let site182_deopt_bearing_bridge_probe = site182_direct_body_postwrite_compile
            && lejit_site182_deopt_bearing_bridge_probe_requested();
        if site182_no_deopt_selector_execute {
            std::env::set_var("CRUFT_LEJIT_INDEXED_POST_WRITE_PROBE", "0");
        } else if site182_direct_body_postwrite_compile {
            std::env::set_var("CRUFT_LEJIT_INDEXED_POST_WRITE_PROBE", "1");
        }
        let saved_pair_no_deopt_probe =
            std::env::var("CRUFT_LEJIT_INDEXED_POST_WRITE_PAIR_NO_DEOPT").ok();
        if factor_direct_body_candidate
            || site182_final_write_no_deopt_execute
            || (site182_direct_body_postwrite_compile && !site182_deopt_bearing_bridge_probe)
        {
            std::env::set_var("CRUFT_LEJIT_INDEXED_POST_WRITE_PAIR_NO_DEOPT", "1");
        }
        let func = rusty_js_jit::compile_function_osr_mixed_scalar_storeback(
            &proto,
            &direct_call_leaf_specs,
            &contract,
            &stable_callee_preload_specs,
            &[],
            &[],
            &stable_object_upvalue_specs,
            &[],
            &[],
        );
        match saved_indexed_post_write_probe {
            Some(value) => std::env::set_var("CRUFT_LEJIT_INDEXED_POST_WRITE_PROBE", value),
            None => std::env::remove_var("CRUFT_LEJIT_INDEXED_POST_WRITE_PROBE"),
        }
        match saved_pair_no_deopt_probe {
            Some(value) => std::env::set_var("CRUFT_LEJIT_INDEXED_POST_WRITE_PAIR_NO_DEOPT", value),
            None => std::env::remove_var("CRUFT_LEJIT_INDEXED_POST_WRITE_PAIR_NO_DEOPT"),
        }
        let func = func?;
        let factor_deopt_execute_probe =
            cruft_env_var("CRUFT_LEJIT_FACTOR_READ_DEOPT_EXECUTE_PROBE")
                .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
                .unwrap_or(false);
        if factor_direct_body_candidate
            && !factor_deopt_execute_probe
            && !func.deopt_sites.is_empty()
        {
            return Err(format!(
                "factor-read-runtime-bridge-requires-no-deopt-compiled-body deopt_site_count={}",
                func.deopt_sites.len()
            ));
        }
        if site182_deopt_bearing_bridge_probe {
            let first_deopt = func.deopt_sites.first();
            trace_site182_deopt_bearing_bridge_probe_compiled(
                &payload_slots,
                &abi.object_payload_slots,
                &storeback_slots,
                func.func.osr_scalar_arity(),
                func.func.osr_scalar_mixed_i64_arity(),
                func.deopt_sites.len(),
                first_deopt.map(|site| site.resume_pc),
                first_deopt.map(|site| &site.live_locals),
                if func.deopt_sites.is_empty() {
                    "derive-compiler-deopt-site-publication"
                } else {
                    "derive-runtime-consumer-for-published-fixed-register-deopt-site"
                },
            );
        }
        if site182_no_deopt_selector_execute {
            trace_site182_no_deopt_selector_compiled(
                &payload_slots,
                &abi.object_payload_slots,
                &storeback_slots,
                func.func.osr_scalar_arity(),
                func.func.osr_scalar_mixed_i64_arity(),
                func.deopt_sites.len(),
            );
        }
        return Ok(materialize_outer_slice_generic_mixed_bridge(
            func,
            proto,
            OuterSliceBridgeCoordinate {
                outer_site_pc,
                source_entry_pc,
                source_end_pc,
            },
            contract_carrier,
            stable_callee_preloads.to_vec(),
            stable_object_upvalue_preloads.to_vec(),
        ));
    }
    let func = if stable_callee_preload_specs.is_empty() && direct_call_leaf_specs.is_empty() {
        rusty_js_jit::compile_function_osr(&proto)
    } else {
        rusty_js_jit::compile_function_osr_with_facts_and_stable_preloads_and_string(
            &proto,
            &direct_call_leaf_specs,
            &[],
            &stable_callee_preload_specs,
            &[],
            &[],
            &stable_object_upvalue_specs,
            &[],
            &[],
        )
    }?;
    Ok(materialize_outer_slice_frame_array_bridge(
        func,
        proto,
        OuterSliceBridgeCoordinate {
            outer_site_pc,
            source_entry_pc,
            source_end_pc,
        },
        stable_callee_preloads.to_vec(),
        stable_object_upvalue_preloads.to_vec(),
    ))
}

pub(super) fn install_outer_slice_runtime_bridge_probe(
    rt_ptr: *const Runtime,
    frame: &mut Frame<'_>,
    site_pc: usize,
    outer_site_pc: usize,
    source_entry_pc: usize,
    source_end_pc: usize,
    normalizer: &OsrOuterSliceSyntheticProtoNormalizerProbe,
    bridge_gate: &str,
    candidate_override: Option<&OsrOuterSliceContractCandidate>,
) {
    let existing_outer_site_entry = frame.osr_cache.get(&outer_site_pc);
    let may_replace_existing_factor_bridge_site = outer_site_pc == 176
        && candidate_override.is_some()
        && existing_outer_site_entry.is_some_and(|entry| {
            entry
                .as_ref()
                .is_none_or(|compiled| matches!(compiled.invoke_kind, OsrInvokeKind::FrameArray))
        });
    if existing_outer_site_entry.is_some() && !may_replace_existing_factor_bridge_site {
        return;
    }

    let memo_key = osr_memo_key_for_bytecode(
        frame.bytecode,
        outer_site_pc,
        &[],
        &[],
        OsrMemoVariant::OuterSliceDirectBody,
    );
    let memo_hit = unsafe { (&*rt_ptr).osr_memo.get(&memo_key).cloned() };
    if let Some(hit) = memo_hit {
        let status = if hit.is_some() {
            "memo-hit"
        } else {
            "memo-bail"
        };
        frame.osr_cache.insert(outer_site_pc, hit);
        trace_osr_outer_slice_runtime_bridge_memo(site_pc, outer_site_pc, status, bridge_gate);
        return;
    }

    match compile_outer_slice_runtime_bridge(
        rt_ptr,
        frame,
        outer_site_pc,
        source_entry_pc,
        source_end_pc,
        normalizer,
        candidate_override,
    ) {
        Ok(bridge) => {
            let cache_site_pc = bridge.source_site_pc;
            let source_entry_pc = bridge.source_entry_pc;
            let source_end_pc = bridge.source_end_pc;
            let proto_locals = bridge.proto.locals.len();
            let deopt_site_count = bridge.func.deopt_sites.len();
            let (deopt_resume_remaps, deopt_reason_payload_remaps) =
                osr_deopt_site_remap_samples(&bridge.func.deopt_sites, source_entry_pc);
            let invoke_kind = match &bridge.invoke_kind {
                OsrInvokeKind::FrameArray => "frame-array",
                OsrInvokeKind::ScalarSingleReturn { .. } => "scalar-single-return",
                OsrInvokeKind::PackedArrayScalarReturn { .. } => "packed-array-scalar-return",
                OsrInvokeKind::TypedArrayScalarReturn { .. } => "typed-array-scalar-return",
                OsrInvokeKind::GenericMixedScalarReturn { .. } => "generic-mixed-scalar-return",
            };
            if outer_site_pc == 176
                && candidate_override.is_some()
                && deopt_site_count != 0
                && cruft_env_var("CRUFT_LEJIT_FACTOR_READ_ZERO_DEOPT_INSTALL_PROBE").is_err()
            {
                trace_osr_outer_slice_runtime_bridge_blocked(
                    OsrOuterSliceRuntimeBridgeCompiledRow {
                        site_pc,
                        outer_site_pc,
                        cache_site_pc,
                        source_entry_pc,
                        source_end_pc,
                        proto_locals,
                        deopt_site_count,
                        deopt_resume_remaps: &deopt_resume_remaps,
                        deopt_reason_payload_remaps: &deopt_reason_payload_remaps,
                        invoke_kind,
                        bridge_gate,
                    },
                );
                return;
            }
            let bridge = Some(bridge);
            unsafe {
                (&mut *(rt_ptr as *mut Runtime))
                    .osr_memo
                    .insert(memo_key, bridge.clone());
            }
            frame.osr_cache.insert(outer_site_pc, bridge);
            trace_osr_outer_slice_runtime_bridge_installed(OsrOuterSliceRuntimeBridgeCompiledRow {
                site_pc,
                outer_site_pc,
                cache_site_pc,
                source_entry_pc,
                source_end_pc,
                proto_locals,
                deopt_site_count,
                deopt_resume_remaps: &deopt_resume_remaps,
                deopt_reason_payload_remaps: &deopt_reason_payload_remaps,
                invoke_kind,
                bridge_gate,
            });
        }
        Err(error) => trace_osr_outer_slice_runtime_bridge_error(
            site_pc,
            outer_site_pc,
            source_entry_pc,
            source_end_pc,
            bridge_gate,
            &error,
        ),
    }
}
pub(super) fn try_install_site176_factor_read_outer_slice_bridge_probe(
    rt_ptr: *const Runtime,
    rt: &Runtime,
    frame: &mut Frame<'_>,
    site_pc: usize,
    source_entry_pc: usize,
    source_end_pc: usize,
) -> bool {
    if site_pc != 176 {
        return false;
    }
    let carrier = call_result_factor_indexed_read_continuation_contract(
        frame.bytecode,
        site_pc,
        source_entry_pc,
        source_end_pc,
    )
    .or_else(|| {
        let all_local_slots = (0..frame.locals.len()).collect::<Vec<_>>();
        let flow_events = slice_local_flow_event_trace(
            frame.bytecode,
            source_entry_pc,
            source_end_pc,
            &all_local_slots,
            128,
        );
        flow_event_call_result_indexed_read_receiver_carrier(
            &flow_events,
            source_entry_pc,
            source_end_pc,
        )
    });
    let Some(carrier) = carrier else {
        return false;
    };

    let effective_bound_receiver_slot = carrier
        .bound_receiver_slot
        .or(carrier.inner_read_receiver_slot);
    let pair_fact_ready = effective_bound_receiver_slot
        .and_then(|slot| frame.locals.get(slot))
        .and_then(|value| lejit_spectral_array_fact(rt, value))
        .is_some()
        && carrier
            .inner_read_receiver_slot
            .and_then(|slot| frame.locals.get(slot))
            .and_then(|value| lejit_spectral_array_fact(rt, value))
            .is_some()
        && frame
            .locals
            .get(carrier.write_receiver_slot)
            .and_then(|value| lejit_spectral_array_fact(rt, value))
            .is_some();
    if !pair_fact_ready {
        return false;
    }

    let Some(factor_candidate) = effective_bound_receiver_slot.and_then(|slot| {
        factor_read_carrier_outer_slice_candidate(
            frame.bytecode,
            site_pc,
            source_entry_pc,
            source_end_pc,
            &carrier,
            slot,
        )
    }) else {
        return false;
    };

    let factor_plan = outer_slice_writeback_resume_plan(
        frame.bytecode,
        frame.locals.len(),
        &[carrier.accumulator_slot, carrier.inner_induction_slot],
        &factor_candidate,
    );
    let factor_lowering = outer_slice_lowering_contract(&factor_candidate, &factor_plan);
    let Ok(factor_normalizer) = outer_slice_synthetic_proto_normalizer_probe(
        frame.bytecode,
        &factor_candidate,
        &factor_lowering,
    ) else {
        return false;
    };

    install_outer_slice_runtime_bridge_probe(
        rt_ptr,
        frame,
        site_pc,
        site_pc,
        factor_lowering.generated_entry_pc,
        factor_lowering.generated_exit_pc,
        &factor_normalizer,
        "CRUFT_LEJIT_OUTER_SLICE_DISPATCH_PROBE",
        Some(&factor_candidate),
    );
    frame
        .osr_cache
        .get(&site_pc)
        .is_some_and(|entry| entry.is_some())
}
