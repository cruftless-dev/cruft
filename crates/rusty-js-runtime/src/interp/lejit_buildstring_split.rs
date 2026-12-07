use super::bytecode_utils::{
    instruction_pcs, jump_target_at, local_operand_at, next_pc_after, op_at_pc, op_trace_detail,
    op_window_trace,
};
use super::lejit_env::{osr_compact_frame_metadata_probe_site_matches, osr_trace_enabled};
use super::lejit_osr_preload::osr_rewrite_nonleading_upvalue_call0_preloads;
use super::lejit_osr_types::{
    buildstring_livein_mismatch_kind_for_value, buildstring_livein_mismatch_label,
    buildstring_slot_feeds_relational_compare, osr_memo_key_for_bytecode,
    osr_stack_empty_runtime_helper_side_exit_pc, BuildStringLiveinMismatchSignature, OsrCompiled,
    OsrInvokeKind, OsrMemoKey, OsrMemoVariant, OsrStableCalleePreload,
};
use super::lejit_telemetry::lejit_entry_trace_proto_shape;
use super::runtime_env::cruft_env_var;
use super::{entry_integer_overflow_result_stack_payload_site_allowed, Frame, Runtime};
use crate::value::Value;
use rusty_js_bytecode::op::Op;

pub(super) fn buildstring_parse_region_split_witness_enabled() -> bool {
    cruft_env_var("CRUFT_LEJIT_BUILDSTRING_PARSE_REGION_SPLIT_WITNESS")
        .map(|value| value == "1" || value.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

pub(super) fn buildstring_parse_region_split_install_enabled() -> bool {
    cruft_env_var("CRUFT_LEJIT_BUILDSTRING_PARSE_REGION_SPLIT_INSTALL")
        .map(|value| {
            !(value == "0"
                || value.eq_ignore_ascii_case("false")
                || value.eq_ignore_ascii_case("off"))
        })
        .unwrap_or(false)
}

pub(super) struct BuildStringCarrierRefusalCommitPlan {
    pub cache_none: bool,
    pub mark_bailed: bool,
    pub return_value: bool,
}

impl BuildStringCarrierRefusalCommitPlan {
    pub(super) const fn cache_none(return_value: bool) -> Self {
        Self {
            cache_none: true,
            mark_bailed: false,
            return_value,
        }
    }

    pub(super) const fn cache_none_and_bail() -> Self {
        Self {
            cache_none: true,
            mark_bailed: true,
            return_value: true,
        }
    }
}

pub(super) fn buildstring_carrier_early_cached_livein_mismatch_refusal_plan(
    trace_enabled: bool,
    site_pc: usize,
    entry_pc: usize,
    end_pc: usize,
    mismatch_rows: &[(u16, &'static str)],
) -> BuildStringCarrierRefusalCommitPlan {
    if trace_enabled {
        eprintln!(
            "[buildstring-parse-region-split-install] site={site_pc} source_entry_pc={entry_pc} source_end_pc={end_pc} status=refused-early-cached-current-frame-value-domain-mismatch mismatches=[{}] execute=false next=P-LEJIT-V8-WEBTOOLING-ACORN-BUILDSTRING-DYNAMIC-SPLIT-CARRIER-LOCAL-SHAPE-2026-09-16",
            buildstring_livein_mismatch_label(mismatch_rows),
        );
    }
    BuildStringCarrierRefusalCommitPlan::cache_none_and_bail()
}

pub(super) fn buildstring_carrier_cached_livein_mismatch_refusal_plan(
    trace_enabled: bool,
    site_pc: usize,
    entry_pc: usize,
    end_pc: usize,
    mismatch_rows: &[(u16, &'static str)],
) -> BuildStringCarrierRefusalCommitPlan {
    if trace_enabled {
        eprintln!(
            "[buildstring-parse-region-split-install] site={site_pc} source_entry_pc={entry_pc} source_end_pc={end_pc} status=refused-cached-current-frame-value-domain-mismatch mismatches=[{}] execute=false next=P-LEJIT-V8-WEBTOOLING-ACORN-BUILDSTRING-DYNAMIC-SPLIT-CARRIER-LOCAL-SHAPE-2026-09-16",
            buildstring_livein_mismatch_label(mismatch_rows),
        );
    }
    BuildStringCarrierRefusalCommitPlan::cache_none_and_bail()
}

pub(super) fn buildstring_carrier_witness_shape_refusal_plan(
    trace_enabled: bool,
    source_proto: &rusty_js_bytecode::compiler::FunctionProto,
    site_pc: usize,
    entry_pc: usize,
    end_pc: usize,
    topology: &str,
    refusal_reason: &str,
) -> BuildStringCarrierRefusalCommitPlan {
    if trace_enabled {
        emit_buildstring_refused_witness_shape_install_trace(
            source_proto,
            site_pc,
            entry_pc,
            end_pc,
            topology,
            refusal_reason,
        );
    }
    if topology == "single-region" || refusal_reason == "missing-flush-branch-target" {
        BuildStringCarrierRefusalCommitPlan {
            cache_none: false,
            mark_bailed: false,
            return_value: false,
        }
    } else {
        BuildStringCarrierRefusalCommitPlan::cache_none(true)
    }
}

pub(super) fn buildstring_carrier_current_frame_value_domain_refusal_plan(
    trace_enabled: bool,
    frame: &Frame<'_>,
    site_pc: usize,
    entry_pc: usize,
    end_pc: usize,
    source_string_slots: &[u16],
    value_number_slots: &[u16],
    mismatch_rows: &[(u16, &'static str)],
) -> BuildStringCarrierRefusalCommitPlan {
    buildstring_record_livein_mismatch_signature(
        frame,
        site_pc,
        entry_pc,
        end_pc,
        source_string_slots,
        mismatch_rows,
    );
    if trace_enabled {
        eprintln!(
            "[buildstring-parse-region-split-install] site={site_pc} source_entry_pc={entry_pc} source_end_pc={end_pc} status=refused-current-frame-value-domain-mismatch value_number_slots={:?} mismatches=[{}] execute=false next=P-LEJIT-V8-WEBTOOLING-ACORN-OUTER-SLICE-DIRECT-BODY-LIVEIN-CONTRACT-2026-09-14",
            value_number_slots,
            buildstring_livein_mismatch_label(mismatch_rows),
        );
    }
    BuildStringCarrierRefusalCommitPlan::cache_none_and_bail()
}

pub(super) fn buildstring_carrier_compiled_shape_refusal_plan(
    trace_enabled: bool,
    site_pc: usize,
    entry_pc: usize,
    end_pc: usize,
    func: &rusty_js_jit::CompiledFn,
) -> BuildStringCarrierRefusalCommitPlan {
    if trace_enabled {
        let deopt_table = func
            .deopt_sites
            .iter()
            .enumerate()
            .take(16)
            .map(|(idx, site)| {
                format!(
                    "{idx}:reason={:?}:resume_pc={}:live_locals={:?}:stack_depth={}:stack_slots={:?}",
                    site.reason,
                    site.resume_pc,
                    site.live_locals,
                    site.stack_depth,
                    site.stack_slots
                )
            })
            .collect::<Vec<_>>();
        eprintln!(
            "[buildstring-parse-region-split-install] site={site_pc} source_entry_pc={entry_pc} source_end_pc={end_pc} status=refused-compiled-shape deopt_sites={} osr_resume_mode={} deopt_table={deopt_table:?} execute=false next=P-LEJIT-V8-WEBTOOLING-ACORN-BUILDSTRING-DYNAMIC-SPLIT-DEOPT-RESUME-PUBLICATION-2026-09-14",
            func.deopt_sites.len(),
            func.osr_resume_mode,
        );
    }
    BuildStringCarrierRefusalCommitPlan::cache_none(true)
}

pub(super) fn buildstring_carrier_compile_error_refusal_plan(
    trace_enabled: bool,
    site_pc: usize,
    entry_pc: usize,
    end_pc: usize,
    error: &str,
) -> BuildStringCarrierRefusalCommitPlan {
    if trace_enabled {
        eprintln!(
            "[buildstring-parse-region-split-install] site={site_pc} source_entry_pc={entry_pc} source_end_pc={end_pc} status=compile-error error={error} execute=false next=repair-dual-continuation-compile"
        );
    }
    BuildStringCarrierRefusalCommitPlan::cache_none(true)
}

pub(super) struct BuildStringCarrierPositiveCommitPlan {
    pub memo_key: OsrMemoKey,
    pub compiled: std::rc::Rc<OsrCompiled>,
}

pub(super) fn apply_buildstring_carrier_refusal_commit_plan(
    frame: &mut Frame<'_>,
    site_pc: usize,
    plan: BuildStringCarrierRefusalCommitPlan,
) -> bool {
    if plan.cache_none {
        frame.osr_cache.insert(site_pc, None);
    }
    if plan.mark_bailed {
        frame.mark_osr_bailed(site_pc);
    }
    plan.return_value
}

pub(super) fn apply_buildstring_carrier_positive_commit_plan(
    memo: &mut std::collections::HashMap<OsrMemoKey, Option<std::rc::Rc<OsrCompiled>>>,
    frame: &mut Frame<'_>,
    site_pc: usize,
    plan: BuildStringCarrierPositiveCommitPlan,
) -> bool {
    let result = Some(plan.compiled);
    memo.insert(plan.memo_key, result.clone());
    frame.osr_cache.insert(site_pc, result);
    true
}

pub(super) fn apply_buildstring_carrier_branch_trip_commit_plan(
    memo: &mut std::collections::HashMap<OsrMemoKey, Option<std::rc::Rc<OsrCompiled>>>,
    frame: &mut Frame<'_>,
    site_pc: usize,
    positive_plan: BuildStringCarrierPositiveCommitPlan,
    branch_trip_plan: BuildStringCarrierBranchTripCommitPlan,
) -> bool {
    if branch_trip_plan.admit {
        apply_buildstring_carrier_positive_commit_plan(memo, frame, site_pc, positive_plan)
    } else {
        frame.osr_cache.insert(site_pc, None);
        true
    }
}

pub(super) fn try_install_buildstring_parse_region_split_carrier(
    rt_ptr: *const Runtime,
    frame: &mut Frame,
    site_pc: usize,
    entry_pc: usize,
    end_pc: usize,
    memo: &mut std::collections::HashMap<OsrMemoKey, Option<std::rc::Rc<OsrCompiled>>>,
) -> bool {
    if !buildstring_parse_region_split_install_enabled() {
        return false;
    }
    if let Some(signature) =
        buildstring_cached_livein_mismatch_signature_for_region(frame, site_pc, entry_pc, end_pc)
    {
        let plan = buildstring_carrier_early_cached_livein_mismatch_refusal_plan(
            osr_trace_enabled(),
            site_pc,
            entry_pc,
            end_pc,
            &signature.mismatch_rows,
        );
        return apply_buildstring_carrier_refusal_commit_plan(frame, site_pc, plan);
    }
    let source_proto = buildstring_source_proto_from_frame(frame, site_pc);
    let Some(mut witness_proto) =
        buildstring_inner_hot_slice_compile_witness_proto(&source_proto, site_pc, entry_pc, end_pc)
    else {
        let topology =
            buildstring_inner_hot_slice_topology(&source_proto, site_pc, entry_pc, end_pc);
        let refusal_reason =
            buildstring_inner_hot_slice_refusal_reason(&source_proto, site_pc, entry_pc, end_pc);
        let plan = buildstring_carrier_witness_shape_refusal_plan(
            osr_trace_enabled(),
            &source_proto,
            site_pc,
            entry_pc,
            end_pc,
            topology,
            refusal_reason,
        );
        return apply_buildstring_carrier_refusal_commit_plan(frame, site_pc, plan);
    };
    let (stable_callee_preloads, stable_callee_preload_specs) =
        match osr_rewrite_nonleading_upvalue_call0_preloads(
            rt_ptr,
            frame,
            site_pc,
            entry_pc,
            witness_proto.bytecode.clone(),
            witness_proto.locals.clone(),
        ) {
            Some((bytecode, locals, preloads, specs)) => {
                witness_proto.bytecode = bytecode;
                witness_proto.locals = locals;
                (preloads, specs)
            }
            None => (Vec::new(), Vec::new()),
        };
    let source_string_slots =
        buildstring_inner_hot_slice_source_string_slot(&source_proto, entry_pc, end_pc, frame)
            .into_iter()
            .collect::<Vec<_>>();
    if let Some(signature) = buildstring_cached_livein_mismatch_signature(
        frame,
        site_pc,
        entry_pc,
        end_pc,
        &source_string_slots,
    ) {
        let plan = buildstring_carrier_cached_livein_mismatch_refusal_plan(
            osr_trace_enabled(),
            site_pc,
            entry_pc,
            end_pc,
            &signature.mismatch_rows,
        );
        return apply_buildstring_carrier_refusal_commit_plan(frame, site_pc, plan);
    }
    let compiled = compile_buildstring_carrier_with_string_hint(
        &witness_proto,
        &stable_callee_preload_specs,
        &source_string_slots,
    );
    match compiled {
        Ok(func) if buildstring_split_compile_admitted(&func) => {
            let value_number_mismatches = func
                .value_number_slots
                .iter()
                .filter_map(|slot| {
                    let slot_usize = usize::from(*slot);
                    if !func.osr_snapshot_live_slots.contains(&slot_usize)
                        || func.mixed_domain_slots.string_slots.contains(slot)
                        || matches!(frame.read_local(slot_usize), Value::Number(_))
                    {
                        None
                    } else {
                        Some((
                            *slot,
                            buildstring_livein_mismatch_kind(frame, entry_pc, end_pc, *slot),
                        ))
                    }
                })
                .collect::<Vec<_>>();
            if !value_number_mismatches.is_empty() {
                let plan = buildstring_carrier_current_frame_value_domain_refusal_plan(
                    osr_trace_enabled(),
                    frame,
                    site_pc,
                    entry_pc,
                    end_pc,
                    &source_string_slots,
                    &func.value_number_slots,
                    &value_number_mismatches,
                );
                return apply_buildstring_carrier_refusal_commit_plan(frame, site_pc, plan);
            }
            let positive_plan = buildstring_carrier_positive_install_commit_plan(
                osr_trace_enabled(),
                osr_compact_frame_metadata_probe_site_matches(site_pc),
                frame.bytecode,
                site_pc,
                entry_pc,
                end_pc,
                witness_proto,
                func,
                stable_callee_preloads,
            );
            if let Some(branch_trip_plan) = buildstring_carrier_branch_trip_commit_plan(
                osr_trace_enabled(),
                &source_proto,
                site_pc,
                entry_pc,
                end_pc,
                &source_string_slots,
                &positive_plan.compiled,
            ) {
                return apply_buildstring_carrier_branch_trip_commit_plan(
                    memo,
                    frame,
                    site_pc,
                    positive_plan,
                    branch_trip_plan,
                );
            }
            apply_buildstring_carrier_positive_commit_plan(memo, frame, site_pc, positive_plan)
        }
        Ok(func) => {
            let plan = buildstring_carrier_compiled_shape_refusal_plan(
                osr_trace_enabled(),
                site_pc,
                entry_pc,
                end_pc,
                &func,
            );
            apply_buildstring_carrier_refusal_commit_plan(frame, site_pc, plan)
        }
        Err(error) => {
            let plan = buildstring_carrier_compile_error_refusal_plan(
                osr_trace_enabled(),
                site_pc,
                entry_pc,
                end_pc,
                &error,
            );
            apply_buildstring_carrier_refusal_commit_plan(frame, site_pc, plan)
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn buildstring_carrier_positive_install_commit_plan(
    trace_enabled: bool,
    compact_metadata_probe: bool,
    frame_bytecode: &[u8],
    site_pc: usize,
    entry_pc: usize,
    end_pc: usize,
    witness_proto: rusty_js_bytecode::compiler::FunctionProto,
    func: rusty_js_jit::CompiledFn,
    stable_callee_preloads: Vec<OsrStableCalleePreload>,
) -> BuildStringCarrierPositiveCommitPlan {
    let memo_key = osr_memo_key_for_bytecode(
        frame_bytecode,
        site_pc,
        &[],
        &[],
        OsrMemoVariant::OuterSliceDirectBody,
    );
    let compiled = std::rc::Rc::new(OsrCompiled {
        rewrite_pc_map: None,
        func,
        proto: witness_proto.into(),
        invoke_kind: OsrInvokeKind::FrameArray,
        stable_callee_preloads,
        script_global_callee_preloads: Vec::new(),
        stable_host_global_preloads: Vec::new(),
        stable_host_object_preloads: Vec::new(),
        stable_object_upvalue_preloads: Vec::new(),
        stable_numeric_upvalue_preloads: Vec::new(),
        stable_string_upvalue_preloads: Vec::new(),
        local_object_identity_specs: Vec::new(),
        source_site_pc: site_pc,
        source_entry_pc: entry_pc,
        source_end_pc: end_pc,
        compact_frame_writeback_slots: None,
        compact_frame_continuation_pc: None,
        compact_frame_receiver_metadata: None,
        structural_packed_source_descriptors: None,
    });
    if trace_enabled {
        let source_window = instruction_pcs(frame_bytecode, entry_pc, end_pc)
            .into_iter()
            .filter_map(|pc| op_trace_detail(frame_bytecode, pc))
            .collect::<Vec<_>>();
        eprintln!(
            "[buildstring-parse-region-split-install] site={site_pc} source_entry_pc={entry_pc} source_end_pc={end_pc} status=installed deopt_sites={} osr_resume_mode={} stable_callee_preloads={} storeback_slots={:?} snapshot_live_slots={:?} getprop_receiver_slots={:?} primitive_string_index_receiver_slots={:?} string_direct_charcode_receiver_slots={:?} borrowed_string_result_direct_charcode_receiver_slots={:?} mixed_object_slots={:?} mixed_i64_slots={:?} mixed_f64_slots={:?} mixed_string_slots={:?} source_window={source_window:?} continuation_map=loop-exit:354,flush-true:246,branch-false:jit-suffix-309 execute=true next=probe-hot-suffix-runtime-liveness",
            compiled.func.deopt_sites.len(),
            compiled.func.osr_resume_mode,
            compiled.stable_callee_preloads.len(),
            compiled.func.osr_storeback_slots,
            compiled.func.osr_snapshot_live_slots,
            compiled.func.getprop_receiver_slots,
            compiled.func.primitive_string_index_receiver_slots,
            compiled.func.string_direct_charcode_receiver_slots,
            compiled.func.borrowed_string_result_direct_charcode_receiver_slots,
            compiled.func.mixed_domain_slots.object_slots,
            compiled.func.mixed_domain_slots.i64_slots,
            compiled.func.mixed_domain_slots.f64_slots,
            compiled.func.mixed_domain_slots.string_slots,
        );
    }
    if compact_metadata_probe {
        eprintln!(
            "[osr-compact-frame-metadata-site-probe] site={site_pc} source_entry_pc={entry_pc} source_end_pc={end_pc} status=missing reason=buildstring-parse-region-split-carrier-publishes-no-compact-frame-metadata deopt_sites={} resume={} storeback_slots={:?} snapshot_live_slots={:?} execute=false next=P-LEJIT-V8-WEBTOOLING-ACORN-SITE564-BUILDSTRING-SPLIT-COMPACT-METADATA-PUBLICATION-2026-09-14",
            compiled.func.deopt_sites.len(),
            compiled.func.osr_resume_mode,
            compiled.func.osr_storeback_slots,
            compiled.func.osr_snapshot_live_slots,
        );
    }
    BuildStringCarrierPositiveCommitPlan { memo_key, compiled }
}

pub(super) struct BuildStringCarrierBranchTripCommitPlan {
    pub admit: bool,
}

pub(super) fn buildstring_carrier_branch_trip_commit_plan(
    trace_enabled: bool,
    source_proto: &rusty_js_bytecode::compiler::FunctionProto,
    site_pc: usize,
    entry_pc: usize,
    end_pc: usize,
    source_string_slots: &[u16],
    compiled: &OsrCompiled,
) -> Option<BuildStringCarrierBranchTripCommitPlan> {
    let admission = buildstring_branch_trip_progress_admission(
        source_proto,
        site_pc,
        entry_pc,
        end_pc,
        source_string_slots,
        &compiled.func,
    );
    if !admission.has_source_string_branch_side_exit {
        return None;
    }
    if trace_enabled {
        if let Some((exit_guard_pc, flush_branch_pc, suffix_start_source_pc)) =
            buildstring_dynamic_split_candidate(&source_proto.bytecode, site_pc, entry_pc, end_pc)
        {
            let fallthrough_pc = next_pc_after(&source_proto.bytecode, flush_branch_pc);
            let false_target =
                jump_target_at(&source_proto.bytecode, flush_branch_pc, Op::JumpIfFalse);
            let branch_resume_pc = compiled
                .func
                .deopt_sites
                .iter()
                .find_map(|site| {
                    if matches!(
                        site.reason,
                        rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id }
                            if helper_id
                                == rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_BUILDSTRING_BRANCH_SIDE_EXIT
                    ) {
                        Some(site.resume_pc)
                    } else {
                        None
                    }
                })
                .unwrap_or(53);
            let current_generated_resume_pc = entry_pc + branch_resume_pc as usize;
            eprintln!(
                "[buildstring-branch-trip-progress-witness] site={site_pc} source_entry_pc={entry_pc} source_end_pc={end_pc} status={} exit_guard_pc={exit_guard_pc} flush_branch_pc={flush_branch_pc} normalized_flush_pc=48 true_fallthrough_pc={fallthrough_pc:?} false_target_pc={false_target:?} suffix_start_source_pc={suffix_start_source_pc} source_string_slots={source_string_slots:?} storeback_slots={:?} snapshot_live_slots={:?} execute={} next=P-LEJIT-ACORN-MICRO-NUMERIC-LITERAL-SCAN-BUILDSTRING-SPLIT-BRANCH-TRIP-PROGRESS-CONTRACT-2026-09-17",
                if admission.contract_ready {
                    "admitted-proven-progress-contract"
                } else if admission.probe_enabled {
                    "probe-admitted-before-progress-contract"
                } else {
                    "refused-before-progress-contract"
                },
                compiled.func.osr_storeback_slots,
                compiled.func.osr_snapshot_live_slots,
                admission.admit,
            );
            eprintln!(
                "[buildstring-branch-trip-progress-bytecode-witness] site={site_pc} source_entry_pc={entry_pc} source_end_pc={end_pc} flush_branch_pc={flush_branch_pc} flush_branch_op={:?} true_fallthrough_pc={fallthrough_pc:?} true_fallthrough_op={:?} current_generated_resume_pc={current_generated_resume_pc} current_generated_resume_op={:?} false_target_pc={false_target:?} false_target_op={:?} fallthrough_window=\"{}\" generated_resume_window=\"{}\" false_target_window=\"{}\" execute=false next=derive-buildstring-branch-trip-resume-contract",
                op_trace_detail(&source_proto.bytecode, flush_branch_pc),
                fallthrough_pc.and_then(|pc| op_trace_detail(&source_proto.bytecode, pc)),
                op_trace_detail(&source_proto.bytecode, current_generated_resume_pc),
                false_target.and_then(|pc| op_trace_detail(&source_proto.bytecode, pc)),
                fallthrough_pc
                    .map(|pc| op_window_trace(&source_proto.bytecode, pc, 24).join("|"))
                    .unwrap_or_else(|| "<none>".to_string()),
                op_window_trace(&source_proto.bytecode, current_generated_resume_pc, 24).join("|"),
                false_target
                    .map(|pc| op_window_trace(&source_proto.bytecode, pc, 24).join("|"))
                    .unwrap_or_else(|| "<none>".to_string()),
            );
        } else {
            eprintln!(
                "[buildstring-branch-trip-progress-witness] site={site_pc} source_entry_pc={entry_pc} source_end_pc={end_pc} status=refused-no-dynamic-split-candidate source_string_slots={source_string_slots:?} execute=false next=route-buildstring-side-exit-contract-owner"
            );
        }
        if admission.admit {
            eprintln!(
                "[buildstring-parse-region-split-install] site={site_pc} source_entry_pc={entry_pc} source_end_pc={end_pc} status={} source_string_slots={source_string_slots:?} deopt_sites={} execute=true next=measure-buildstring-branch-trip-progress-drift",
                if admission.contract_ready {
                    "admitted-source-string-side-exit-progress-contract"
                } else {
                    "probe-admitted-source-string-side-exit-stack-carrier"
                },
                compiled.func.deopt_sites.len(),
            );
        } else {
            eprintln!(
                "[buildstring-parse-region-split-install] site={site_pc} source_entry_pc={entry_pc} source_end_pc={end_pc} status=refused-source-string-side-exit-stack-carrier source_string_slots={source_string_slots:?} deopt_sites={} execute=false next=P-LEJIT-ACORN-MICRO-NUMERIC-LITERAL-SCAN-BUILDSTRING-SPLIT-SOURCE-STRING-SIDE-EXIT-STACK-CARRIER-2026-09-17",
                compiled.func.deopt_sites.len(),
            );
        }
    }
    Some(BuildStringCarrierBranchTripCommitPlan {
        admit: admission.admit,
    })
}

fn buildstring_split_deopt_site_resumable(site: &rusty_js_jit::DeoptSite) -> bool {
    (site.stack_depth == 0
        && site.stack_slots.is_empty()
        && !matches!(
            site.reason,
            rusty_js_jit::DeoptReason::RuntimeHelperBailout { .. } if site.resume_pc == 0
        ))
        || entry_integer_overflow_result_stack_payload_site_allowed(site)
}

pub(super) fn buildstring_split_compile_admitted(func: &rusty_js_jit::CompiledFn) -> bool {
    let deopt_sites_resumable = func
        .deopt_sites
        .iter()
        .all(buildstring_split_deopt_site_resumable);
    (func.osr_resume_mode || (!func.osr_resume_mode && func.deopt_sites.len() == 1))
        && deopt_sites_resumable
}

pub(super) struct BuildStringBranchTripProgressAdmission {
    pub has_source_string_branch_side_exit: bool,
    pub contract_ready: bool,
    pub probe_enabled: bool,
    pub admit: bool,
}

pub(super) fn buildstring_branch_trip_progress_admission(
    source_proto: &rusty_js_bytecode::compiler::FunctionProto,
    site_pc: usize,
    entry_pc: usize,
    end_pc: usize,
    source_string_slots: &[u16],
    func: &rusty_js_jit::CompiledFn,
) -> BuildStringBranchTripProgressAdmission {
    let has_source_string_branch_side_exit = !source_string_slots.is_empty()
        && func.deopt_sites.iter().any(|site| {
            matches!(
                site.reason,
                rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id }
                    if helper_id
                        == rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_BUILDSTRING_BRANCH_SIDE_EXIT
            )
        });
    let contract_ready = has_source_string_branch_side_exit
        && buildstring_dynamic_split_candidate(&source_proto.bytecode, site_pc, entry_pc, end_pc)
            .is_some()
        && func.deopt_sites.iter().any(|site| {
            matches!(
                site.reason,
                rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id }
                    if helper_id
                        == rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_BUILDSTRING_BRANCH_SIDE_EXIT
            ) && site.resume_pc == 37
                && site.stack_depth == 0
                && site.stack_slots.is_empty()
                && site
                    .live_locals
                    .iter()
                    .map(|live| live.interp_slot)
                    .collect::<Vec<_>>()
                    == vec![5, 6, 11, 12]
        });
    let probe_enabled = cruft_env_var("CRUFT_LEJIT_BUILDSTRING_BRANCH_TRIP_PROGRESS_PROBE").is_ok();
    BuildStringBranchTripProgressAdmission {
        has_source_string_branch_side_exit,
        contract_ready,
        probe_enabled,
        admit: contract_ready || probe_enabled,
    }
}

pub(super) fn buildstring_source_proto_from_frame(
    frame: &Frame,
    site_pc: usize,
) -> rusty_js_bytecode::compiler::FunctionProto {
    rusty_js_bytecode::compiler::FunctionProto {
        bytecode: frame.bytecode.to_vec(),
        constants: frame.constants.clone(),
        params: 0,
        display_name: format!("<source-osr-loop@{site_pc}>"),
        function_length: 0,
        has_simple_parameters: true,
        locals: frame.locals_names.to_vec(),
        catch_param_names: frame.catch_param_names.to_vec(),
        upvalues: Vec::new(),
        upvalue_binding_origins: None,
        declaration_binding_origin: None,
        rest_param_slot: None,
        arguments_slot: None,
        self_name_slot: None,
        self_name_is_immutable: false,
        param_prologue_end: 0,
        is_generator: false,
        line_starts: std::rc::Rc::new(Vec::new()),
        source_map: Vec::new(),
        call_method_sites: Vec::new(),
        construct_tags: Vec::new(),
        source_url: String::new(),
        source_text: None,
        diagnostic_source_text: None,
        is_async: false,
        strict: frame.strict,
        is_method: false,
        arguments_forbidden: false,
        is_class_constructor: false,
    }
}

pub(super) fn buildstring_inner_hot_slice_compile_witness_proto(
    source_proto: &rusty_js_bytecode::compiler::FunctionProto,
    source_site_pc: usize,
    source_entry_pc: usize,
    source_end_pc: usize,
) -> Option<rusty_js_bytecode::compiler::FunctionProto> {
    let bc = &source_proto.bytecode;
    if bc.len() < source_end_pc {
        return None;
    }
    let exit_guard_pc = source_entry_pc.checked_add(7)?;
    let set_index_pc = source_entry_pc.checked_add(39)?;
    let flush_branch_pc = source_entry_pc.checked_add(48)?;
    let prefix_end_pc = flush_branch_pc.checked_add(5)?;
    let get_prop_pc = prefix_end_pc.checked_add(6)?;
    let call_method_pc = prefix_end_pc.checked_add(17)?;
    let suffix_start_source_pc = jump_target_at(bc, flush_branch_pc, Op::JumpIfFalse);
    let shape_ok = op_at_pc(bc, source_entry_pc) == Some(Op::LoadLocal)
        && op_at_pc(bc, exit_guard_pc) == Some(Op::JumpIfFalse)
        && jump_target_at(bc, exit_guard_pc, Op::JumpIfFalse) == Some(source_end_pc)
        && op_at_pc(bc, set_index_pc) == Some(Op::SetIndex)
        && op_at_pc(bc, flush_branch_pc) == Some(Op::JumpIfFalse)
        && suffix_start_source_pc
            .is_some_and(|target| target > prefix_end_pc && target < source_site_pc)
        && op_at_pc(bc, get_prop_pc) == Some(Op::GetProp)
        && op_at_pc(bc, call_method_pc) == Some(Op::CallMethod)
        && op_at_pc(bc, source_site_pc) == Some(Op::Jump)
        && jump_target_at(bc, source_site_pc, Op::Jump) == Some(source_entry_pc);
    if shape_ok {
        return buildstring_inner_hot_slice_proto_from_split(
            source_proto,
            source_site_pc,
            source_entry_pc,
            source_end_pc,
            exit_guard_pc,
            flush_branch_pc,
            suffix_start_source_pc?,
            48,
        );
    }

    let (dynamic_exit_guard_pc, dynamic_flush_branch_pc, dynamic_suffix_start_source_pc) =
        buildstring_dynamic_split_candidate(bc, source_site_pc, source_entry_pc, source_end_pc)?;
    buildstring_inner_hot_slice_proto_from_split(
        source_proto,
        source_site_pc,
        source_entry_pc,
        source_end_pc,
        dynamic_exit_guard_pc,
        dynamic_flush_branch_pc,
        dynamic_suffix_start_source_pc,
        48,
    )
}

fn buildstring_inner_hot_slice_proto_from_split(
    source_proto: &rusty_js_bytecode::compiler::FunctionProto,
    source_site_pc: usize,
    source_entry_pc: usize,
    source_end_pc: usize,
    exit_guard_pc: usize,
    flush_branch_pc: usize,
    suffix_start_source_pc: usize,
    normalized_flush_branch_pc: usize,
) -> Option<rusty_js_bytecode::compiler::FunctionProto> {
    let bc = &source_proto.bytecode;
    if bc.len() < source_end_pc || flush_branch_pc < source_entry_pc {
        return None;
    }
    let source_flush_offset = flush_branch_pc.checked_sub(source_entry_pc)?;
    if source_flush_offset > normalized_flush_branch_pc {
        return None;
    }
    let prefix_end_pc = flush_branch_pc.checked_add(5)?;
    if prefix_end_pc > suffix_start_source_pc || suffix_start_source_pc >= source_site_pc {
        return None;
    }
    let mut hot = Vec::with_capacity(
        normalized_flush_branch_pc + 5 + (source_end_pc - suffix_start_source_pc) + 1,
    );
    hot.extend_from_slice(&bc[source_entry_pc..flush_branch_pc]);
    while hot.len() < normalized_flush_branch_pc {
        hot.push(Op::Nop as u8);
    }
    if hot.len() != normalized_flush_branch_pc {
        return None;
    }
    hot.extend_from_slice(&bc[flush_branch_pc..prefix_end_pc]);
    let suffix_start_pc = hot.len();
    hot.extend_from_slice(&bc[suffix_start_source_pc..source_end_pc]);

    let exit_pc = hot.len();
    hot.push(Op::ReturnUndef as u8);
    let normalized_exit_guard_pc = if exit_guard_pc < flush_branch_pc {
        exit_guard_pc.checked_sub(source_entry_pc)?
    } else {
        normalized_flush_branch_pc
            .checked_add(5)?
            .checked_add(exit_guard_pc.checked_sub(suffix_start_source_pc)?)?
    };
    let exit_disp =
        i32::try_from(exit_pc).ok()? - (i32::try_from(normalized_exit_guard_pc).ok()? + 5);
    hot[normalized_exit_guard_pc + 1..normalized_exit_guard_pc + 5]
        .copy_from_slice(&exit_disp.to_le_bytes());

    let false_disp = i32::try_from(suffix_start_pc).ok()?
        - (i32::try_from(normalized_flush_branch_pc).ok()? + 5);
    hot[normalized_flush_branch_pc + 1..normalized_flush_branch_pc + 5]
        .copy_from_slice(&false_disp.to_le_bytes());

    let normalized_backedge_pc = suffix_start_pc + (source_site_pc - suffix_start_source_pc);
    let backedge_disp = 0i32 - (i32::try_from(normalized_backedge_pc).ok()? + 5);
    hot[normalized_backedge_pc + 1..normalized_backedge_pc + 5]
        .copy_from_slice(&backedge_disp.to_le_bytes());

    let mut proto = source_proto.clone();
    proto.bytecode = hot;
    proto.params = 0;
    proto.display_name = format!(
        "{}#buildString-hot-slice-witness",
        source_proto.display_name
    );
    proto.upvalues = Vec::new();
    proto.rest_param_slot = None;
    proto.arguments_slot = None;
    proto.self_name_slot = None;
    proto.self_name_is_immutable = false;
    proto.param_prologue_end = 0;
    proto.is_generator = false;
    proto.source_map = Vec::new();
    proto.construct_tags = Vec::new();
    proto.source_url = String::new();
    proto.source_text = None;
    proto.diagnostic_source_text = None;
    proto.is_async = false;
    proto.is_method = false;
    proto.arguments_forbidden = false;
    proto.is_class_constructor = false;
    Some(proto)
}

pub(super) fn emit_buildstring_parse_region_split_compile_witness(
    frame: &Frame,
    synth: &rusty_js_bytecode::compiler::FunctionProto,
    site_pc: usize,
    entry_pc: usize,
    end_pc: usize,
) {
    if !buildstring_parse_region_split_witness_enabled() {
        return;
    }
    let source_proto = buildstring_source_proto_from_frame(frame, site_pc);
    let Some(witness_proto) =
        buildstring_inner_hot_slice_compile_witness_proto(&source_proto, site_pc, entry_pc, end_pc)
    else {
        return;
    };
    let compiled = rusty_js_jit::compile_function(&witness_proto);
    let osr_compiled = rusty_js_jit::compile_function_osr(&witness_proto);
    match &compiled {
        Ok(func) => eprintln!(
            "[buildstring-parse-region-split-witness] site={site_pc} source_entry_pc={entry_pc} source_end_pc={end_pc} status=compiled normalized_len={} source_flush_span=246..309 side_exit_pc=246 false_edge_normalized=53 backedge_normalized=93 deopt_sites={} original_refusal_expected=\"{}\" execute=false next=wire-stack-empty-side-exit-producer-before-install",
            witness_proto.bytecode.len(),
            func.deopt_sites.len(),
            lejit_entry_trace_proto_shape(synth)
        ),
        Err(error) => eprintln!(
            "[buildstring-parse-region-split-witness] site={site_pc} source_entry_pc={entry_pc} source_end_pc={end_pc} status=compile-error normalized_len={} source_flush_span=246..309 side_exit_pc=246 error={error} original_shape=\"{}\" execute=false next=derive-hot-slice-normalization-refusal",
            witness_proto.bytecode.len(),
            lejit_entry_trace_proto_shape(synth)
        ),
    }
    match &osr_compiled {
        Ok(func) => eprintln!(
            "[buildstring-parse-region-split-osr-witness] site={site_pc} source_entry_pc={entry_pc} source_end_pc={end_pc} status=compiled normalized_len={} source_flush_span=246..309 side_exit_pc=246 false_edge_normalized=53 deopt_sites={} osr_resume_mode={} storeback_slots={:?} snapshot_live_slots={:?} execute=false next=derive-safe-false-edge-continuation-before-install",
            witness_proto.bytecode.len(),
            func.deopt_sites.len(),
            func.osr_resume_mode,
            func.osr_storeback_slots,
            func.osr_snapshot_live_slots,
        ),
        Err(error) => eprintln!(
            "[buildstring-parse-region-split-osr-witness] site={site_pc} source_entry_pc={entry_pc} source_end_pc={end_pc} status=compile-error normalized_len={} source_flush_span=246..309 side_exit_pc=246 error={error} execute=false next=derive-osr-abi-carrier-normalization-refusal",
            witness_proto.bytecode.len(),
        ),
    }
    emit_buildstring_branch_side_exit_carrier_witness(frame, site_pc, entry_pc, end_pc);
}

fn emit_buildstring_branch_side_exit_carrier_witness(
    frame: &Frame,
    site_pc: usize,
    entry_pc: usize,
    end_pc: usize,
) {
    let source_proto = buildstring_source_proto_from_frame(frame, site_pc);
    if buildstring_inner_hot_slice_compile_witness_proto(&source_proto, site_pc, entry_pc, end_pc)
        .is_none()
    {
        return;
    }
    let site = rusty_js_jit::deopt::buildstring_branch_side_exit_deopt_site();
    let mut regs = [0_i64; rusty_js_jit::deopt::DEOPT_CALL_FRAME_REGISTER_CAPACITY];
    regs[0] = 1;
    regs[1] = 0;
    regs[2] = 1;
    let call_frame = rusty_js_jit::deopt::DeoptCallFrame {
        site_id: 0,
        regs,
        frame_base: 0,
    };
    let Some(state) = rusty_js_jit::deopt::reconstruct_state(&[site.clone()], &call_frame) else {
        eprintln!(
            "[buildstring-branch-side-exit-carrier-witness] site={site_pc} source_entry_pc={entry_pc} source_end_pc={end_pc} status=reconstruct-refused helper_id={} execute=false next=repair-deopt-site-table-shape",
            rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_BUILDSTRING_BRANCH_SIDE_EXIT
        );
        return;
    };
    let absolute_resume_pc =
        osr_stack_empty_runtime_helper_side_exit_pc(frame.bytecode, entry_pc, end_pc, &state);
    let status = if absolute_resume_pc == Some(246) {
        "accepted"
    } else {
        "refused"
    };
    eprintln!(
        "[buildstring-branch-side-exit-carrier-witness] site={site_pc} source_entry_pc={entry_pc} source_end_pc={end_pc} status={status} helper_id={} normalized_resume_pc={} absolute_resume_pc={:?} expected_absolute_resume_pc={} stack_depth={} payload_slots=[11,12,13,14] deopt_live_locals={:?} reconstructed_locals={:?} omitted_object_slots=[result,length] committed_effect=SetIndex execute=false next={}",
        rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_BUILDSTRING_BRANCH_SIDE_EXIT,
        state.resume_pc,
        absolute_resume_pc,
        entry_pc + 53,
        site.stack_depth,
        site.live_locals,
        state.local_values,
        if status == "accepted" {
            "emit-branch-edge-trip-call"
        } else {
            "repair-runtime-side-exit-pc-mapping"
        }
    );

    let false_site = rusty_js_jit::deopt::buildstring_branch_false_continuation_deopt_site();
    let Some(false_state) =
        rusty_js_jit::deopt::reconstruct_state(&[false_site.clone()], &call_frame)
    else {
        eprintln!(
            "[buildstring-branch-false-continuation-carrier-witness] site={site_pc} source_entry_pc={entry_pc} source_end_pc={end_pc} status=reconstruct-refused helper_id={} execute=false next=repair-deopt-site-table-shape",
            rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_BUILDSTRING_BRANCH_FALSE_CONTINUATION
        );
        return;
    };
    let false_absolute_resume_pc =
        osr_stack_empty_runtime_helper_side_exit_pc(frame.bytecode, entry_pc, end_pc, &false_state);
    let false_status = if false_absolute_resume_pc == Some(309) {
        "accepted"
    } else {
        "refused"
    };
    eprintln!(
        "[buildstring-branch-false-continuation-carrier-witness] site={site_pc} source_entry_pc={entry_pc} source_end_pc={end_pc} status={false_status} helper_id={} normalized_resume_pc={} absolute_resume_pc={:?} expected_absolute_resume_pc=309 stack_depth={} payload_slots=[11,13,14] deopt_live_locals={:?} reconstructed_locals={:?} execute=false next={}",
        rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_BUILDSTRING_BRANCH_FALSE_CONTINUATION,
        false_state.resume_pc,
        false_absolute_resume_pc,
        false_site.stack_depth,
        false_site.live_locals,
        false_state.local_values,
        if false_status == "accepted" {
            "install-dual-continuation-carrier-under-optin"
        } else {
            "repair-runtime-false-continuation-pc-mapping"
        }
    );
}

pub(super) fn buildstring_dynamic_split_candidate(
    bc: &[u8],
    source_site_pc: usize,
    source_entry_pc: usize,
    source_end_pc: usize,
) -> Option<(usize, usize, usize)> {
    if op_at_pc(bc, source_site_pc) != Some(Op::Jump)
        || jump_target_at(bc, source_site_pc, Op::Jump) != Some(source_entry_pc)
    {
        return None;
    }
    let pcs = instruction_pcs(bc, source_entry_pc, source_end_pc.min(bc.len()));
    let exit_guard_pc = pcs.iter().copied().find(|pc| {
        op_at_pc(bc, *pc) == Some(Op::JumpIfFalse)
            && jump_target_at(bc, *pc, Op::JumpIfFalse) == Some(source_end_pc)
    })?;
    for pc in pcs {
        if op_at_pc(bc, pc) != Some(Op::JumpIfFalse) || pc == exit_guard_pc {
            continue;
        }
        let next_pc = next_pc_after(bc, pc)?;
        let target = jump_target_at(bc, pc, Op::JumpIfFalse)?;
        if target <= next_pc || target >= source_site_pc {
            continue;
        }
        let fallthrough_has_buildstring_write = instruction_pcs(bc, next_pc, target)
            .into_iter()
            .any(|span_pc| op_at_pc(bc, span_pc) == Some(Op::SetIndex));
        if !fallthrough_has_buildstring_write {
            continue;
        }
        if pc.checked_sub(source_entry_pc)? <= 48 {
            return Some((exit_guard_pc, pc, target));
        }
    }
    None
}

pub(super) fn buildstring_inner_hot_slice_refusal_reason(
    source_proto: &rusty_js_bytecode::compiler::FunctionProto,
    source_site_pc: usize,
    source_entry_pc: usize,
    source_end_pc: usize,
) -> &'static str {
    let bc = &source_proto.bytecode;
    if bc.len() < source_end_pc {
        return "source-end-out-of-range";
    }
    let Some(exit_guard_pc) = source_entry_pc.checked_add(7) else {
        return "exit-guard-overflow";
    };
    let Some(set_index_pc) = source_entry_pc.checked_add(39) else {
        return "set-index-overflow";
    };
    let Some(flush_branch_pc) = source_entry_pc.checked_add(48) else {
        return "flush-branch-overflow";
    };
    let Some(prefix_end_pc) = flush_branch_pc.checked_add(5) else {
        return "prefix-end-overflow";
    };
    let Some(suffix_start_source_pc) = jump_target_at(bc, flush_branch_pc, Op::JumpIfFalse) else {
        return "missing-flush-branch-target";
    };
    let Some(get_prop_pc) = prefix_end_pc.checked_add(6) else {
        return "get-prop-overflow";
    };
    let Some(call_method_pc) = prefix_end_pc.checked_add(17) else {
        return "call-method-overflow";
    };
    if op_at_pc(bc, source_entry_pc) != Some(Op::LoadLocal) {
        return "entry-not-loadlocal";
    }
    if op_at_pc(bc, exit_guard_pc) != Some(Op::JumpIfFalse) {
        return "exit-guard-not-jumpiffalse";
    }
    if jump_target_at(bc, exit_guard_pc, Op::JumpIfFalse) != Some(source_end_pc) {
        return "exit-guard-target";
    }
    if op_at_pc(bc, set_index_pc) != Some(Op::SetIndex) {
        return "set-index-pc";
    }
    if op_at_pc(bc, flush_branch_pc) != Some(Op::JumpIfFalse) {
        return "flush-branch-not-jumpiffalse";
    }
    if suffix_start_source_pc <= prefix_end_pc {
        return "suffix-not-after-prefix";
    }
    if suffix_start_source_pc >= source_site_pc {
        return "suffix-not-before-backedge";
    }
    if op_at_pc(bc, get_prop_pc) != Some(Op::GetProp) {
        return "suffix-getprop-pc";
    }
    if op_at_pc(bc, call_method_pc) != Some(Op::CallMethod) {
        return "suffix-callmethod-pc";
    }
    if op_at_pc(bc, source_site_pc) != Some(Op::Jump) {
        return "site-not-jump";
    }
    if jump_target_at(bc, source_site_pc, Op::Jump) != Some(source_entry_pc) {
        return "backedge-target";
    }
    "unknown"
}

pub(super) fn buildstring_inner_hot_slice_source_string_slot(
    source_proto: &rusty_js_bytecode::compiler::FunctionProto,
    source_entry_pc: usize,
    source_end_pc: usize,
    frame: &Frame<'_>,
) -> Option<u16> {
    let pcs = instruction_pcs(
        &source_proto.bytecode,
        source_entry_pc,
        source_end_pc.min(source_proto.bytecode.len()),
    );
    let slot = pcs.windows(5).find_map(|window| {
        let [load_pc, dup_pc, get_pc, _, call_pc] = *window else {
            return None;
        };
        if op_at_pc(&source_proto.bytecode, load_pc) != Some(Op::LoadLocal)
            || op_at_pc(&source_proto.bytecode, dup_pc) != Some(Op::Dup)
            || !matches!(
                op_at_pc(&source_proto.bytecode, get_pc),
                Some(Op::GetProp | Op::GetPropSkipForMethod)
            )
            || !matches!(
                op_at_pc(&source_proto.bytecode, call_pc),
                Some(Op::CallMethod | Op::CallMethodIcCached)
            )
        {
            return None;
        }
        let slot = local_operand_at(&source_proto.bytecode, load_pc, Op::LoadLocal)?;
        matches!(frame.locals.get(slot), Some(Value::String(_))).then_some(slot)
    })?;
    u16::try_from(slot).ok()
}

pub(super) fn buildstring_inner_hot_slice_candidate_summary(
    source_proto: &rusty_js_bytecode::compiler::FunctionProto,
    source_site_pc: usize,
    source_entry_pc: usize,
    source_end_pc: usize,
) -> String {
    let bc = &source_proto.bytecode;
    let mut parts = Vec::new();
    for pc in instruction_pcs(bc, source_entry_pc, source_end_pc.min(bc.len())) {
        match op_at_pc(bc, pc) {
            Some(Op::JumpIfFalse) => {
                let target = jump_target_at(bc, pc, Op::JumpIfFalse)
                    .map(|target| target.to_string())
                    .unwrap_or_else(|| "none".to_string());
                parts.push(format!("jif:{pc}->{target}"));
            }
            Some(Op::SetIndex) => parts.push(format!("setindex:{pc}")),
            Some(Op::GetProp) => parts.push(format!("getprop:{pc}")),
            Some(Op::CallMethod) => parts.push(format!("callmethod:{pc}")),
            Some(Op::Jump) if pc == source_site_pc => {
                let target = jump_target_at(bc, pc, Op::Jump)
                    .map(|target| target.to_string())
                    .unwrap_or_else(|| "none".to_string());
                parts.push(format!("backedge:{pc}->{target}"));
            }
            _ => {}
        }
        if parts.len() >= 12 {
            parts.push("truncated".to_string());
            break;
        }
    }
    if parts.is_empty() {
        "none".to_string()
    } else {
        parts.join("|")
    }
}

pub(super) fn buildstring_inner_hot_slice_topology(
    source_proto: &rusty_js_bytecode::compiler::FunctionProto,
    source_site_pc: usize,
    source_entry_pc: usize,
    source_end_pc: usize,
) -> &'static str {
    let bc = &source_proto.bytecode;
    if op_at_pc(bc, source_site_pc) != Some(Op::Jump)
        || jump_target_at(bc, source_site_pc, Op::Jump) != Some(source_entry_pc)
    {
        return "other";
    }
    let mut has_exit_guard = false;
    let mut has_inner_false_continuation = false;
    for pc in instruction_pcs(bc, source_entry_pc, source_end_pc.min(bc.len())) {
        if op_at_pc(bc, pc) != Some(Op::JumpIfFalse) {
            continue;
        }
        let Some(next_pc) = next_pc_after(bc, pc) else {
            return "other";
        };
        let Some(target) = jump_target_at(bc, pc, Op::JumpIfFalse) else {
            return "other";
        };
        if target == source_end_pc {
            has_exit_guard = true;
        } else if target > next_pc && target < source_site_pc {
            has_inner_false_continuation = true;
        }
    }
    if !has_exit_guard {
        return "other";
    }
    if has_inner_false_continuation {
        "dynamic-split"
    } else {
        "single-region"
    }
}

pub(super) fn emit_buildstring_refused_witness_shape_install_trace(
    source_proto: &rusty_js_bytecode::compiler::FunctionProto,
    site_pc: usize,
    entry_pc: usize,
    end_pc: usize,
    topology: &str,
    refusal_reason: &str,
) {
    let candidates =
        buildstring_inner_hot_slice_candidate_summary(source_proto, site_pc, entry_pc, end_pc);
    let emit_source_window = cruft_env_var("CRUFT_OSR_REFUSAL_WINDOW")
        .map(|v| v != "0" && !v.eq_ignore_ascii_case("false"))
        .unwrap_or(false);
    if emit_source_window {
        let source_window = instruction_pcs(
            &source_proto.bytecode,
            entry_pc,
            end_pc.min(source_proto.bytecode.len()),
        )
        .into_iter()
        .filter_map(|pc| op_trace_detail(&source_proto.bytecode, pc))
        .collect::<Vec<_>>()
        .join(";");
        eprintln!(
            "[buildstring-parse-region-split-install] site={site_pc} source_entry_pc={entry_pc} source_end_pc={end_pc} status=refused-witness-shape reason={refusal_reason} topology={topology} candidates={candidates} source_window={source_window:?} execute=false next=classify-buildstring-single-region-vs-dynamic-split"
        );
    } else {
        eprintln!(
            "[buildstring-parse-region-split-install] site={site_pc} source_entry_pc={entry_pc} source_end_pc={end_pc} status=refused-witness-shape reason={refusal_reason} topology={topology} candidates={candidates} execute=false next=classify-buildstring-single-region-vs-dynamic-split"
        );
    }
}

pub(super) fn compile_buildstring_carrier_with_string_hint(
    witness_proto: &rusty_js_bytecode::compiler::FunctionProto,
    stable_callee_preload_specs: &[rusty_js_jit::StableCalleePreloadSpec],
    source_string_slots: &[u16],
) -> Result<rusty_js_jit::CompiledFn, String> {
    rusty_js_jit::set_string_slot_hint(source_string_slots);
    let compiled =
        match rusty_js_jit::compile_function_osr_with_facts_and_stable_preloads_and_string(
            witness_proto,
            &[],
            &[],
            stable_callee_preload_specs,
            &[],
            &[],
            &[],
            &[],
            &[],
        ) {
            Err(error)
                if error.contains("dynamic this requires entry-this object payload policy") =>
            {
                rusty_js_jit::compile_function_osr_entry_this_payload_probe_with_facts_and_stable_preloads_and_string(
                    witness_proto,
                    &[],
                    &[],
                    stable_callee_preload_specs,
                    &[],
                    &[],
                    &[],
                    &[],
                    &[],
                )
            }
            result => result,
        };
    rusty_js_jit::clear_string_slot_hint();
    compiled
}

fn buildstring_livein_mismatch_signatures(
) -> &'static std::sync::Mutex<std::collections::HashSet<BuildStringLiveinMismatchSignature>> {
    static SIGNATURES: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashSet<BuildStringLiveinMismatchSignature>>,
    > = std::sync::OnceLock::new();
    SIGNATURES.get_or_init(|| std::sync::Mutex::new(std::collections::HashSet::new()))
}

pub(super) fn buildstring_livein_mismatch_kind(
    frame: &Frame<'_>,
    entry_pc: usize,
    end_pc: usize,
    slot: u16,
) -> &'static str {
    let value = frame.read_local(usize::from(slot));
    buildstring_livein_mismatch_kind_for_value(
        &value,
        buildstring_slot_feeds_relational_compare(frame.bytecode, entry_pc, end_pc, slot),
    )
}

fn buildstring_livein_mismatch_signature(
    frame: &Frame<'_>,
    site_pc: usize,
    entry_pc: usize,
    end_pc: usize,
    source_string_slots: &[u16],
    mismatch_rows: &[(u16, &'static str)],
) -> BuildStringLiveinMismatchSignature {
    BuildStringLiveinMismatchSignature {
        bytecode_ptr: frame.bytecode.as_ptr() as usize,
        site_pc,
        entry_pc,
        end_pc,
        source_string_slots: source_string_slots.to_vec(),
        mismatch_rows: mismatch_rows.to_vec(),
    }
}

pub(super) fn buildstring_record_livein_mismatch_signature(
    frame: &Frame<'_>,
    site_pc: usize,
    entry_pc: usize,
    end_pc: usize,
    source_string_slots: &[u16],
    mismatch_rows: &[(u16, &'static str)],
) {
    if let Ok(mut signatures) = buildstring_livein_mismatch_signatures().lock() {
        signatures.insert(buildstring_livein_mismatch_signature(
            frame,
            site_pc,
            entry_pc,
            end_pc,
            source_string_slots,
            mismatch_rows,
        ));
    }
}

pub(super) fn buildstring_cached_livein_mismatch_signature(
    frame: &Frame<'_>,
    site_pc: usize,
    entry_pc: usize,
    end_pc: usize,
    source_string_slots: &[u16],
) -> Option<BuildStringLiveinMismatchSignature> {
    let signatures = buildstring_livein_mismatch_signatures().lock().ok()?;
    signatures.iter().find_map(|signature| {
        if signature.bytecode_ptr != frame.bytecode.as_ptr() as usize
            || signature.site_pc != site_pc
            || signature.entry_pc != entry_pc
            || signature.end_pc != end_pc
            || signature.source_string_slots != source_string_slots
        {
            return None;
        }
        let still_mismatched = signature.mismatch_rows.iter().all(|(slot, kind)| {
            buildstring_livein_mismatch_kind(frame, entry_pc, end_pc, *slot) == *kind
        });
        still_mismatched.then(|| signature.clone())
    })
}

pub(super) fn buildstring_cached_livein_mismatch_signature_for_region(
    frame: &Frame<'_>,
    site_pc: usize,
    entry_pc: usize,
    end_pc: usize,
) -> Option<BuildStringLiveinMismatchSignature> {
    let signatures = buildstring_livein_mismatch_signatures().lock().ok()?;
    signatures.iter().find_map(|signature| {
        if signature.bytecode_ptr != frame.bytecode.as_ptr() as usize
            || signature.site_pc != site_pc
            || signature.entry_pc != entry_pc
            || signature.end_pc != end_pc
        {
            return None;
        }
        let still_mismatched = signature.mismatch_rows.iter().all(|(slot, kind)| {
            buildstring_livein_mismatch_kind(frame, entry_pc, end_pc, *slot) == *kind
        });
        still_mismatched.then(|| signature.clone())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusty_js_bytecode::op::{encode_i32, encode_op, encode_u16, encode_u8};

    fn test_proto(bytecode: Vec<u8>) -> rusty_js_bytecode::compiler::FunctionProto {
        rusty_js_bytecode::compiler::FunctionProto {
            bytecode,
            constants: rusty_js_bytecode::constants::ConstantsPool::default(),
            params: 0,
            display_name: "test".to_string(),
            function_length: 0,
            has_simple_parameters: true,
            locals: Vec::new(),
            catch_param_names: Vec::new(),
            upvalues: Vec::new(),
            upvalue_binding_origins: None,
            declaration_binding_origin: None,
            rest_param_slot: None,
            arguments_slot: None,
            self_name_slot: None,
            self_name_is_immutable: false,
            param_prologue_end: 0,
            is_generator: false,
            line_starts: std::rc::Rc::new(Vec::new()),
            source_map: Vec::new(),
            call_method_sites: Vec::new(),
            construct_tags: Vec::new(),
            source_url: String::new(),
            source_text: None,
            diagnostic_source_text: None,
            is_async: false,
            strict: false,
            is_method: false,
            arguments_forbidden: false,
            is_class_constructor: false,
        }
    }

    fn encode_jump_to(bytecode: &mut Vec<u8>, op: Op, pc: usize, target: usize) {
        encode_op(bytecode, op);
        let disp = i32::try_from(target).unwrap() - (i32::try_from(pc).unwrap() + 5);
        encode_i32(bytecode, disp);
    }

    #[test]
    fn buildstring_topology_classifies_single_region_loop() {
        let mut bc = Vec::new();
        encode_op(&mut bc, Op::LoadLocal);
        encode_u16(&mut bc, 1);
        encode_jump_to(&mut bc, Op::JumpIfFalse, 3, 16);
        encode_op(&mut bc, Op::GetProp);
        encode_u16(&mut bc, 2);
        encode_jump_to(&mut bc, Op::Jump, 11, 0);

        let proto = test_proto(bc);
        assert_eq!(
            buildstring_inner_hot_slice_topology(&proto, 11, 0, 16),
            "single-region"
        );
    }

    #[test]
    fn buildstring_topology_classifies_dynamic_split_loop() {
        let mut bc = Vec::new();
        encode_op(&mut bc, Op::LoadLocal);
        encode_u16(&mut bc, 1);
        encode_jump_to(&mut bc, Op::JumpIfFalse, 3, 27);
        encode_op(&mut bc, Op::GetProp);
        encode_u16(&mut bc, 2);
        encode_jump_to(&mut bc, Op::JumpIfFalse, 11, 19);
        encode_op(&mut bc, Op::SetIndex);
        encode_op(&mut bc, Op::GetProp);
        encode_u16(&mut bc, 3);
        encode_op(&mut bc, Op::CallMethod);
        encode_u8(&mut bc, 0);
        encode_jump_to(&mut bc, Op::Jump, 22, 0);

        let proto = test_proto(bc);
        assert_eq!(
            buildstring_inner_hot_slice_topology(&proto, 22, 0, 27),
            "dynamic-split"
        );
    }

    #[test]
    fn buildstring_dynamic_split_candidate_rejects_hot_string_read_fallthrough() {
        let mut bc = Vec::new();
        encode_op(&mut bc, Op::LoadLocal);
        encode_u16(&mut bc, 1);
        encode_jump_to(&mut bc, Op::JumpIfFalse, 3, 27);
        encode_op(&mut bc, Op::GetProp);
        encode_u16(&mut bc, 2);
        encode_jump_to(&mut bc, Op::JumpIfFalse, 11, 19);
        encode_op(&mut bc, Op::Pop);
        encode_op(&mut bc, Op::GetProp);
        encode_u16(&mut bc, 3);
        encode_op(&mut bc, Op::CallMethod);
        encode_u8(&mut bc, 0);
        encode_jump_to(&mut bc, Op::Jump, 22, 0);

        assert_eq!(buildstring_dynamic_split_candidate(&bc, 22, 0, 27), None);
    }
}
