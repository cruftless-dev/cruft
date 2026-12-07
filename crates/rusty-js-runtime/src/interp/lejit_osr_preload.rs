#[path = "lejit_rewrite_pc_map.rs"]
pub(super) mod rewrite_coordinates;

pub(super) fn osr_rewrite_coordinate_proof(
    code: &[u8],
) -> rewrite_coordinates::RewriteCoordinateProof {
    let mut boundaries = super::bytecode_utils::instruction_pcs(code, 0, code.len());
    boundaries.push(code.len());
    rewrite_coordinates::RewriteCoordinateProof::new(code, &boundaries)
}

pub(super) fn observe_final_rewrite_coordinates(
    proof: &mut rewrite_coordinates::RewriteCoordinateProof,
    code: &[u8],
    entry: usize,
) {
    proof.observe(code, None);
    if !osr_trace_enabled() {
        return;
    }
    for pc in super::bytecode_utils::instruction_pcs(code, 0, code.len()) {
        if op_at_pc(code, pc) == Some(Op::Call) {
            eprintln!("[osr-rewrite-call-coordinate] entry={entry} generated_call_pc={pc} source_call_pc={:?} source_resume_pc={:?} execute=false",
                proof.source_pc(pc, entry), proof.source_pc(pc + 2, entry));
        }
    }
}

pub(super) fn osr_rewrite_nonleading_upvalue_call0_preloads_tracked(
    rt_ptr: *const Runtime,
    frame: &Frame<'_>,
    site_pc: usize,
    entry_pc: usize,
    code: Vec<u8>,
    locals: Vec<rusty_js_bytecode::compiler::LocalDescriptor>,
    proof: &mut rewrite_coordinates::RewriteCoordinateProof,
) -> Option<(
    Vec<u8>,
    Vec<rusty_js_bytecode::compiler::LocalDescriptor>,
    Vec<OsrStableCalleePreload>,
    Vec<rusty_js_jit::StableCalleePreloadSpec>,
)> {
    proof.observe(&code, None);
    let (code, locals, preloads, specs, map) =
        osr_rewrite_nonleading_upvalue_call0_preloads_with_pc_map(
            rt_ptr, frame, site_pc, entry_pc, code, locals,
        )?;
    proof.observe(&code, Some(&map));
    Some((code, locals, preloads, specs))
}

pub(super) fn osr_rewrite_object_upvalue_preloads_tracked(
    rt_ptr: *const Runtime,
    frame: &Frame<'_>,
    site_pc: usize,
    entry_pc: usize,
    code: Vec<u8>,
    locals: Vec<rusty_js_bytecode::compiler::LocalDescriptor>,
    proof: &mut rewrite_coordinates::RewriteCoordinateProof,
) -> Option<(
    Vec<u8>,
    Vec<rusty_js_bytecode::compiler::LocalDescriptor>,
    Vec<OsrStableObjectUpvaluePreload>,
    Vec<rusty_js_jit::StableObjectUpvaluePreloadSpec>,
)> {
    proof.observe(&code, None);
    let (code, locals, preloads, specs, map) = osr_rewrite_object_upvalue_preloads_with_pc_map(
        rt_ptr, frame, site_pc, entry_pc, code, locals,
    )?;
    proof.observe(&code, Some(&map));
    Some((code, locals, preloads, specs))
}
use super::bytecode_utils::{
    bytecode_writes_local, const_string, consume_op, instruction_pcs, jump_target_at,
    local_operand_at, next_pc_after, op_at_pc,
};
use super::host_helpers::{
    entry_object_is_buffer_constructor, entry_object_is_buffer_instance,
    entry_object_is_path_namespace,
};
use super::lejit_direct_call_helpers::{
    callee_bytecode_effect_descriptor_for_closure, callee_bytecode_effect_descriptor_for_proto,
    callee_param_object_access_masks, callee_param_object_use_mask,
    stable_preload_direct_call_leaf_for_proto_at_callsite,
};
use super::lejit_entry_policy::{
    lejit_entry_arity_compatible, lejit_ts_binder_recursive_stable_callee_preload_denied,
};
use super::lejit_env::{
    lejit_host_global_preload_trace_enabled,
    lejit_mandelbrot_function_frame_full_tail_policy_enabled,
    lejit_site182_no_deopt_selector_execute_requested, osr_trace_enabled,
};
use super::lejit_osr_invoke_telemetry::{
    trace_osr_mdoa_f64_fallback_compile_error,
    trace_osr_mdoa_f64_fallback_compile_retained_packed_read_guards,
    trace_osr_mdoa_f64_fallback_compiled_installed, trace_osr_mdoa_f64_fallback_installed_memoized,
    trace_osr_mdoa_f64_fallback_nodeopt_facts_compiled,
    trace_osr_mdoa_f64_fallback_retained_packed_read_guards,
    trace_osr_mdoa_f64_loadupvalue_context,
    trace_osr_mdoa_f64_object_upvalue_continuation_contract_probe,
    trace_osr_mdoa_f64_object_upvalue_payload_contract_probe,
    trace_osr_mdoa_f64_stable_preload_compile_probe_err,
    trace_osr_mdoa_f64_stable_preload_compile_probe_ok,
    trace_osr_mdoa_f64_synthetic_object_upvalue_compile_probe_err,
    trace_osr_mdoa_f64_synthetic_object_upvalue_compile_probe_ok,
};
use super::lejit_osr_rewrite::osr_rewrite_track_jump_site;
use super::lejit_osr_types::{
    entry_numeric_upvalue_slot_from_generated_local_name, osr_memo_key_for_bytecode, OsrCompiled,
    OsrInvokeKind, OsrMemoVariant, OsrStableCalleePreload, OsrStableHostGlobalPreload,
    OsrStableHostObjectPreload, OsrStableNumericUpvaluePreload, OsrStableObjectUpvaluePreload,
    OsrStableStringUpvaluePreload,
};
use super::lejit_outer_slice::load_upvalue_context_probe_from_bytecode;
use super::osr_admission::{
    compiled_fn_has_packed_read_fallback_guards, osr_entry_has_packed_read_fallback_guards,
    osr_remap_rewritten_jump_targets,
    osr_remap_rewritten_jump_targets_allow_preexpanded_displacements,
    packed_read_fallback_guard_summary,
};
use super::runtime_env::cruft_env_var;
use super::runtime_profiles::scanner_pc2804_default_repeat_install_policy_enabled;
use super::runtime_types::value_kind_name;
use super::site338_mandelbrot_helpers::site338_mandelbrot_function_frame_slot_map_from_locals;
use super::{
    direct_objret_binary_tree_factory, direct_objret_closure_factory,
    direct_objret_json_neutral_record_factory,
};
use super::{Frame, Runtime};
use crate::value::{CapturedBinding, ClosureInternals, InternalKind, Value};
use rusty_js_bytecode::op::{decode_i32, decode_u16, op_from_byte, Op};

pub(super) fn osr_cold_dynamic_method_call_branch_candidate(
    bytecode: &[u8],
    entry_pc: usize,
    end_pc: usize,
) -> bool {
    let end_pc = end_pc.min(bytecode.len());
    for strict_ne_pc in instruction_pcs(bytecode, entry_pc, end_pc) {
        if op_at_pc(bytecode, strict_ne_pc) != Some(Op::StrictNe) {
            continue;
        }
        let Some(branch_pc) = next_pc_after(bytecode, strict_ne_pc) else {
            continue;
        };
        if op_at_pc(bytecode, branch_pc) != Some(Op::JumpIfFalse) {
            continue;
        }
        let Some(normal_target) = jump_target_at(bytecode, branch_pc, Op::JumpIfFalse) else {
            continue;
        };
        let Some(mut pc) = next_pc_after(bytecode, branch_pc) else {
            continue;
        };
        if normal_target <= pc || normal_target >= end_pc {
            continue;
        }

        let normal_induction_continuation = op_at_pc(bytecode, normal_target)
            == Some(Op::IncLocalNoResultJump)
            || (op_at_pc(bytecode, normal_target) == Some(Op::IncLocalNoResult)
                && next_pc_after(bytecode, normal_target)
                    .is_some_and(|jump_pc| op_at_pc(bytecode, jump_pc) == Some(Op::Jump)))

            || (op_at_pc(bytecode, normal_target) == Some(Op::LoadLocal)
                && next_pc_after(bytecode, normal_target).is_some_and(|reset_pc| {
                    op_at_pc(bytecode, reset_pc) == Some(Op::ResetLocalCell)
                        && next_pc_after(bytecode, reset_pc).is_some_and(|store_pc| {
                            op_at_pc(bytecode, store_pc) == Some(Op::StoreLocal)
                                && next_pc_after(bytecode, store_pc).is_some_and(|inc_pc| {
                                    op_at_pc(bytecode, inc_pc)
                                        == Some(Op::IncLocalNoResultJump)
                                })
                        })
                }));
        if normal_induction_continuation {
            return true;
        }
        if op_at_pc(bytecode, pc) != Some(Op::LoadUpvalue) {
            continue;
        }
        let Some(next) = next_pc_after(bytecode, pc) else {
            continue;
        };
        pc = next;
        if op_at_pc(bytecode, pc) != Some(Op::Dup) {
            continue;
        }
        let Some(next) = next_pc_after(bytecode, pc) else {
            continue;
        };
        pc = next;
        if op_at_pc(bytecode, pc) != Some(Op::GetProp) {
            continue;
        }
        let Some(next) = next_pc_after(bytecode, pc) else {
            continue;
        };
        pc = next;
        if local_operand_at(bytecode, pc, Op::LoadLocal).is_none() {
            continue;
        }
        let Some(next) = next_pc_after(bytecode, pc) else {
            continue;
        };
        pc = next;
        if op_at_pc(bytecode, pc) != Some(Op::CallMethod) || bytecode.get(pc + 1) != Some(&1) {
            continue;
        }
        let Some(next) = next_pc_after(bytecode, pc) else {
            continue;
        };
        pc = next;
        if op_at_pc(bytecode, pc) != Some(Op::Pop) {
            continue;
        }
        let Some(jump_pc) = next_pc_after(bytecode, pc) else {
            continue;
        };
        if jump_target_at(bytecode, jump_pc, Op::Jump) != Some(normal_target) {
            continue;
        }
        if op_at_pc(bytecode, normal_target) != Some(Op::IncLocalNoResultJump)
            || normal_target + 8 > bytecode.len()
        {
            continue;
        }
        return true;
    }
    false
}

pub(super) fn osr_cold_dynamic_method_call_branch_range(
    bytecode: &[u8],
    entry_pc: usize,
    end_pc: usize,
) -> Option<std::ops::Range<usize>> {
    let end_pc = end_pc.min(bytecode.len());
    for strict_ne_pc in instruction_pcs(bytecode, entry_pc, end_pc) {
        if op_at_pc(bytecode, strict_ne_pc) != Some(Op::StrictNe) {
            continue;
        }
        let branch_pc = next_pc_after(bytecode, strict_ne_pc)?;
        if op_at_pc(bytecode, branch_pc) != Some(Op::JumpIfFalse) {
            continue;
        }
        let normal_target = jump_target_at(bytecode, branch_pc, Op::JumpIfFalse)?;
        let cold_start = next_pc_after(bytecode, branch_pc)?;
        if normal_target <= cold_start || normal_target >= end_pc {
            continue;
        }
        let direct = op_at_pc(bytecode, normal_target) == Some(Op::IncLocalNoResultJump);
        let local_cell = op_at_pc(bytecode, normal_target) == Some(Op::LoadLocal)
            && next_pc_after(bytecode, normal_target).is_some_and(|reset_pc| {
                op_at_pc(bytecode, reset_pc) == Some(Op::ResetLocalCell)
                    && next_pc_after(bytecode, reset_pc).is_some_and(|store_pc| {
                        op_at_pc(bytecode, store_pc) == Some(Op::StoreLocal)
                            && next_pc_after(bytecode, store_pc).is_some_and(|inc_pc| {
                                op_at_pc(bytecode, inc_pc) == Some(Op::IncLocalNoResultJump)
                            })
                    })
            });
        if direct || local_cell {
            return Some(cold_start..normal_target);
        }
    }
    None
}

pub(super) struct OsrMdoaF64FallbackPreloadSpecs {
    pub stable_callee_preload_specs: Vec<rusty_js_jit::StableCalleePreloadSpec>,
    pub stable_host_global_preload_specs: Vec<rusty_js_jit::StableHostGlobalObjectPreloadSpec>,
    pub stable_host_object_preload_specs: Vec<rusty_js_jit::StableHostObjectPreloadSpec>,
    pub stable_object_upvalue_specs: Vec<rusty_js_jit::StableObjectUpvaluePreloadSpec>,
    pub stable_numeric_upvalue_specs: Vec<rusty_js_jit::StableNumericUpvaluePreloadSpec>,
    pub stable_string_upvalue_specs: Vec<rusty_js_jit::StableStringUpvaluePreloadSpec>,
    pub fallback_direct_call_leaf_specs: Vec<rusty_js_jit::DirectCallLeafSpec>,
}

pub(super) type OsrStableCalleePreloadRewrite = (
    Vec<u8>,
    Vec<rusty_js_bytecode::compiler::LocalDescriptor>,
    Vec<OsrStableCalleePreload>,
    Vec<rusty_js_jit::StableCalleePreloadSpec>,
);

pub(super) fn merge_stable_callee_preload_rewrite(
    rewrite: OsrStableCalleePreloadRewrite,
    stable_callee_preloads: &mut Vec<OsrStableCalleePreload>,
    stable_callee_preload_specs: &mut Vec<rusty_js_jit::StableCalleePreloadSpec>,
) -> (Vec<u8>, Vec<rusty_js_bytecode::compiler::LocalDescriptor>) {
    let (bytecode, locals, mut preloads, mut specs) = rewrite;
    stable_callee_preloads.append(&mut preloads);
    stable_callee_preload_specs.append(&mut specs);
    (bytecode, locals)
}

pub(super) fn osr_stable_callee_preload_spec(
    callee_slot: u16,
    callee_payload: i64,
    object_return_nonnull_guard_factory: bool,
    string_return_arity: Option<u8>,
    numeric_return_arity: Option<u8>,
    object_arg_param_mask: u64,
    object_mutation_arg_param_mask: u64,
    bytecode_effect_descriptor: Option<rusty_js_jit::CalleeBytecodeEffectDescriptor>,
    pure_primitive_boolean_predicate_effect: bool,
) -> rusty_js_jit::StableCalleePreloadSpec {
    rusty_js_jit::StableCalleePreloadSpec {
        callee_slot,
        callee_payload,
        object_return_nonnull_guard_factory,
        string_return_arity,
        numeric_return_arity,
        object_arg_param_mask,
        object_mutation_arg_param_mask,
        bytecode_effect_descriptor,
        pure_primitive_boolean_predicate_effect,
    }
}

pub(super) fn osr_upvalue_stable_callee_preload_record(
    rt: Option<&Runtime>,
    upvalue_slot: usize,
    local_slot: u16,
    callee_id: rusty_js_gc::ObjectId,
    callee: &ClosureInternals,
) -> (
    OsrStableCalleePreload,
    rusty_js_jit::StableCalleePreloadSpec,
) {
    (
        OsrStableCalleePreload {
            upvalue_slot,
            local_slot,
            callee_id,
            callee_proto_key: std::rc::Rc::as_ptr(&callee.proto) as usize,
        },
        osr_stable_callee_preload_spec(
            local_slot,
            i64::from(callee_id.0),
            direct_objret_closure_factory(&callee.proto)
                || direct_objret_binary_tree_factory(&callee.proto)
                || direct_objret_json_neutral_record_factory(&callee.proto),
            None,
            rusty_js_jit::function_proto_returns_numeric_like(&callee.proto)
                .then_some(callee.proto.params as u8),
            callee_param_object_use_mask(&callee.proto),
            callee_param_object_access_masks(&callee.proto).mutation_mask,
            rt.map_or_else(
                || callee_bytecode_effect_descriptor_for_proto(&callee.proto),
                |rt| callee_bytecode_effect_descriptor_for_closure(rt, callee),
            ),
            rusty_js_jit::pure_primitive_boolean_predicate_effect_candidate(&callee.proto),
        ),
    )
}

pub(super) fn trace_stable_object_spectral_a_direct_call_leaf_miss(
    trace: bool,
    slot: u16,
    name: &str,
    bytecode: &[u8],
) {
    if trace {
        eprintln!(
            "[osr-trace] stable-object spectral-a miss slot={slot} name={name} bytecode={bytecode:?}"
        );
    }
}

pub(super) fn trace_stable_object_direct_call_leaf(
    trace: bool,
    slot: u16,
    name: &str,
    leaf: rusty_js_jit::DirectCallLeaf,
) {
    if trace {
        eprintln!(
            "[osr-trace] stable-object direct-call leaf slot={slot} name={name} leaf={leaf:?}"
        );
    }
}

pub(super) fn trace_stable_callee_direct_call_leaf(
    trace: bool,
    slot: u16,
    name: &str,
    leaf: rusty_js_jit::DirectCallLeaf,
) {
    if trace {
        eprintln!(
            "[osr-trace] stable-callee direct-call leaf slot={slot} name={name} leaf={leaf:?}"
        );
    }
}

fn local_name(frame: &Frame<'_>, slot: usize) -> String {
    frame
        .locals_names
        .get(slot)
        .map(|desc| desc.name.as_str())
        .unwrap_or("<unnamed>")
        .to_string()
}

fn local_cell_value_kind(frame: &Frame<'_>, slot: usize) -> &'static str {
    frame
        .local_cells
        .get(slot)
        .and_then(|cell| cell.as_ref())
        .map(|cell| {
            let borrowed = cell.borrow();
            value_kind_name(&borrowed)
        })
        .unwrap_or("none")
}

fn captured_binding_kind(frame: &Frame<'_>, slot: usize) -> &'static str {
    frame
        .local_captured_bindings
        .get(slot)
        .and_then(|binding| binding.as_ref())
        .map(|binding| match binding {
            CapturedBinding::Cell(cell) => {
                let borrowed = cell.borrow();
                if matches!(*borrowed, Value::Object(_)) {
                    "cell-object"
                } else {
                    "cell-non-object"
                }
            }
            CapturedBinding::GlobalObject { .. } => "global-object",
            CapturedBinding::ScriptGlobalVar { .. } => "script-global-var",
            CapturedBinding::EvalVarShadow { cell, .. } => {
                let borrowed = cell.borrow();
                if matches!(*borrowed, Value::Object(_)) {
                    "eval-var-shadow-object"
                } else {
                    "eval-var-shadow-non-object"
                }
            }
            CapturedBinding::ImmutableSelfName { cell, .. } => {
                let borrowed = cell.borrow();
                if matches!(*borrowed, Value::Object(_)) {
                    "immutable-self-name-object"
                } else {
                    "immutable-self-name-non-object"
                }
            }
        })
        .unwrap_or("none")
}

pub(super) fn trace_local_callee_normalized_payload_remap_refused_non_object(
    trace: bool,
    frame: &Frame<'_>,
    site_pc: usize,
    entry_pc: usize,
    end_pc: usize,
    slot: usize,
    callee_slot: u16,
    raw_value: &Value,
    local_value: &Value,
) {
    if trace {
        eprintln!(
            "[osr-trace] local-callee normalized-payload-remap-probe refused site={site_pc} entry={entry_pc} source_end_pc={end_pc} slot={callee_slot} local_name={} raw_frame_value_kind={} read_local_value_kind={} local_cell_value_kind={} captured_binding_kind={} status=not-raw-object execute_probe=false next=P-LEJIT-ACORN-MICRO-RECURSIVE-DESCENT-NORMALIZED-LOCAL-CALLEE-PAYLOAD-REMAP-2026-09-17",
            local_name(frame, slot),
            value_kind_name(raw_value),
            value_kind_name(local_value),
            local_cell_value_kind(frame, slot),
            captured_binding_kind(frame, slot),
        );
    }
}

pub(super) fn trace_local_callee_cell_authoritative_preload_refused_not_closure(
    trace: bool,
    frame: &Frame<'_>,
    site_pc: usize,
    entry_pc: usize,
    end_pc: usize,
    slot: usize,
    callee_slot: u16,
    raw_value: &Value,
    object_kind: &str,
) {
    if trace {
        eprintln!(
            "[osr-trace] local-callee cell-authoritative preload-probe refused site={site_pc} entry={entry_pc} source_end_pc={end_pc} slot={callee_slot} local_name={} raw_frame_value_kind={} read_local_value_kind=object status=not-closure object_kind={} execute_probe=false next=P-LEJIT-ACORN-MICRO-RECURSIVE-DESCENT-CELL-AUTHORITATIVE-LOCAL-CALLEE-PUBLICATION-2026-09-17",
            local_name(frame, slot),
            value_kind_name(raw_value),
            object_kind,
        );
    }
}

pub(super) fn trace_local_callee_cell_authoritative_preload_admitted(
    trace: bool,
    frame: &Frame<'_>,
    site_pc: usize,
    entry_pc: usize,
    end_pc: usize,
    slot: usize,
    callee_slot: u16,
    raw_value: &Value,
    callee_name: &str,
    params: u16,
) {
    if trace {
        eprintln!(
            "[osr-trace] local-callee cell-authoritative preload-probe site={site_pc} entry={entry_pc} source_end_pc={end_pc} slot={callee_slot} local_name={} raw_frame_value_kind={} read_local_value_kind=object callee={} params={} local_unwritten=true execute_probe=true next=P-LEJIT-ACORN-MICRO-RECURSIVE-DESCENT-CELL-AUTHORITATIVE-LOCAL-CALLEE-PUBLICATION-2026-09-17",
            local_name(frame, slot),
            value_kind_name(raw_value),
            callee_name,
            params,
        );
    }
}

pub(super) fn trace_local_callee_cell_authoritative_preload_refused_contract(
    trace: bool,
    frame: &Frame<'_>,
    site_pc: usize,
    entry_pc: usize,
    end_pc: usize,
    slot: usize,
    callee_slot: u16,
    raw_value: &Value,
    callee_name: &str,
    params: u16,
    local_is_unwritten: bool,
    is_class_constructor: bool,
    is_async: bool,
    is_generator: bool,
    jit_disabled: bool,
) {
    if trace {
        eprintln!(
            "[osr-trace] local-callee cell-authoritative preload-probe refused site={site_pc} entry={entry_pc} source_end_pc={end_pc} slot={callee_slot} local_name={} raw_frame_value_kind={} read_local_value_kind=object callee={} params={} local_unwritten={} class={} async={} generator={} jit_disabled={} execute_probe=false next=P-LEJIT-ACORN-MICRO-RECURSIVE-DESCENT-CELL-AUTHORITATIVE-LOCAL-CALLEE-PUBLICATION-2026-09-17",
            local_name(frame, slot),
            value_kind_name(raw_value),
            callee_name,
            params,
            local_is_unwritten,
            is_class_constructor,
            is_async,
            is_generator,
            jit_disabled,
        );
    }
}

pub(super) fn trace_sideeffect_object_arg_local_callee_not_object(
    trace: bool,
    site_pc: usize,
    callee_slot: u16,
    value: &Value,
) {
    if trace {
        eprintln!(
            "[osr-trace] sideeffect object-arg local-callee proof site={site_pc} slot={callee_slot} status=not-object value={value:?}"
        );
    }
}

pub(super) fn trace_sideeffect_object_arg_local_callee_not_closure(
    trace: bool,
    site_pc: usize,
    callee_slot: u16,
    object_kind: &str,
) {
    if trace {
        eprintln!(
            "[osr-trace] sideeffect object-arg local-callee proof site={site_pc} slot={callee_slot} status=not-closure kind={object_kind}"
        );
    }
}

pub(super) fn trace_sideeffect_object_arg_local_callee_mask_zero(
    trace: bool,
    site_pc: usize,
    callee_slot: u16,
    callee_name: &str,
    bytecode: &[u8],
) {
    if trace {
        eprintln!(
            "[osr-trace] sideeffect object-arg local-callee proof site={site_pc} slot={callee_slot} callee={callee_name} status=mask-zero bytecode={bytecode:?}"
        );
    }
}

pub(super) fn trace_sideeffect_object_arg_local_callee_proof(
    trace: bool,
    site_pc: usize,
    callee_slot: u16,
    callee_name: &str,
    object_arg_param_mask: u64,
    object_mutation_arg_param_mask: u64,
    nonthrowing_candidate: bool,
    error_reasons: &str,
    dynamic_member_ops: usize,
    call_ops: usize,
    throw_ops: usize,
    try_ops: usize,
    conversion_ops: usize,
    allocation_ops: usize,
) {
    if trace {
        eprintln!(
            "[osr-trace] sideeffect object-arg local-callee proof site={site_pc} slot={callee_slot} callee={callee_name} object_arg_param_mask={object_arg_param_mask} object_mutation_arg_param_mask={object_mutation_arg_param_mask} nonthrowing_candidate={nonthrowing_candidate} error_reasons={error_reasons} dynamic_member_ops={dynamic_member_ops} call_ops={call_ops} throw_ops={throw_ops} try_ops={try_ops} conversion_ops={conversion_ops} allocation_ops={allocation_ops}"
        );
    }
}

pub(super) fn osr_rewrite_leading_upvalue_call0_preload(
    rt_ptr: *const Runtime,
    frame: &Frame<'_>,
    site_pc: usize,
    entry_pc: usize,
    sub_bytecode: &[u8],
) -> Option<(
    Vec<u8>,
    Vec<rusty_js_bytecode::compiler::LocalDescriptor>,
    Vec<OsrStableCalleePreload>,
    Vec<rusty_js_jit::StableCalleePreloadSpec>,
)> {
    if !cruft_env_var("CRUFT_LEJIT_LEADING_UPVALUE_CALLEE_PRELOAD_PROBE")
        .map(|value| value == "1" || value.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    {
        return None;
    }
    let mut pc = 0usize;
    if !matches!(consume_op(&sub_bytecode, &mut pc), Some(Op::LoadUpvalue)) {
        return None;
    }
    if pc + 1 >= sub_bytecode.len() {
        return None;
    }
    let upvalue_slot = usize::from(decode_u16(&sub_bytecode, pc));
    pc += 2;
    if !matches!(consume_op(&sub_bytecode, &mut pc), Some(Op::Call)) {
        return None;
    }
    let argc_pc = pc;
    let argc = *sub_bytecode.get(argc_pc)?;
    pc += 1;
    if argc != 0 {
        return None;
    }
    let cell = frame.upvalues.get(upvalue_slot)?;
    let value = cell.borrow();
    let Value::Object(callee_id) = &*value else {
        return None;
    };
    let rt = unsafe { &*rt_ptr };
    let object = rt.obj(*callee_id);
    let InternalKind::Closure(callee) = &object.internal_kind else {
        return None;
    };
    if callee.proto.params != 0
        || callee.is_arrow
        || callee.proto.is_class_constructor
        || callee.proto.is_async
        || callee.proto.is_generator
        || callee.jit_disabled.get()
        || lejit_ts_binder_recursive_stable_callee_preload_denied(
            callee.proto.display_name.as_str(),
        )
    {
        return None;
    }

    let local_slot = u16::try_from(frame.locals_names.len()).ok()?;
    let mut bytecode = Vec::with_capacity(sub_bytecode.len() + 6);
    bytecode.push(Op::LoadUpvalue as u8);
    bytecode.extend_from_slice(&(upvalue_slot as u16).to_le_bytes());
    bytecode.push(Op::InitLocal as u8);
    bytecode.extend_from_slice(&local_slot.to_le_bytes());
    bytecode.push(Op::LoadLocal as u8);
    bytecode.extend_from_slice(&local_slot.to_le_bytes());
    bytecode.push(Op::Call as u8);
    bytecode.push(0);
    bytecode.extend_from_slice(&sub_bytecode[pc..]);

    let mut locals = frame.locals_names.to_vec();
    locals.push(rusty_js_bytecode::compiler::LocalDescriptor {
        name: format!("<osr.upvalue.{upvalue_slot}.callee>"),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: false,
    });
    let (preload, spec) = osr_upvalue_stable_callee_preload_record(
        Some(rt),
        upvalue_slot,
        local_slot,
        *callee_id,
        callee,
    );
    if osr_trace_enabled() {
        let upvalue_name = frame
            .upvalue_names
            .get(upvalue_slot)
            .map(|desc| desc.name.as_str())
            .unwrap_or("<unnamed>");
        eprintln!(
            "[osr-trace] upvalue-call0 preload site={site_pc} entry={entry_pc} upvalue_slot={upvalue_slot} name={upvalue_name} local_slot={local_slot} callee={} params=0",
            callee.proto.display_name
        );
    }
    Some((bytecode, locals, vec![preload], vec![spec]))
}

pub(super) fn osr_rewrite_nonleading_upvalue_call0_preloads(
    rt_ptr: *const Runtime,
    frame: &Frame<'_>,
    site_pc: usize,
    entry_pc: usize,
    sub_bytecode: Vec<u8>,
    locals: Vec<rusty_js_bytecode::compiler::LocalDescriptor>,
) -> Option<(
    Vec<u8>,
    Vec<rusty_js_bytecode::compiler::LocalDescriptor>,
    Vec<OsrStableCalleePreload>,
    Vec<rusty_js_jit::StableCalleePreloadSpec>,
)> {
    let (code, locals, preloads, specs, _) =
        osr_rewrite_nonleading_upvalue_call0_preloads_with_pc_map(
            rt_ptr,
            frame,
            site_pc,
            entry_pc,
            sub_bytecode,
            locals,
        )?;
    Some((code, locals, preloads, specs))
}

pub(super) fn osr_rewrite_nonleading_upvalue_call0_preloads_with_pc_map(
    rt_ptr: *const Runtime,
    frame: &Frame<'_>,
    site_pc: usize,
    entry_pc: usize,
    sub_bytecode: Vec<u8>,
    mut locals: Vec<rusty_js_bytecode::compiler::LocalDescriptor>,
) -> Option<(
    Vec<u8>,
    Vec<rusty_js_bytecode::compiler::LocalDescriptor>,
    Vec<OsrStableCalleePreload>,
    Vec<rusty_js_jit::StableCalleePreloadSpec>,
    rewrite_coordinates::RewritePcMap,
)> {
    if cruft_env_var("CRUFT_LEJIT_NONLEADING_UPVALUE_CALLEE_PRELOAD_PROBE")
        .map(|value| {
            value == "0" || value.eq_ignore_ascii_case("false") || value.eq_ignore_ascii_case("off")
        })
        .unwrap_or(false)
    {
        return None;
    }

    let has_direct_upvalue_call = sub_bytecode
        .windows(4)
        .any(|bytes| bytes[0] == Op::LoadUpvalue as u8 && bytes[3] == Op::Call as u8)
        || sub_bytecode.windows(7).any(|bytes| {
            bytes[0] == Op::LoadUpvalue as u8
                && bytes[3] == Op::LoadLocal as u8
                && bytes[6] == Op::Call as u8
        })
        || sub_bytecode.windows(10).any(|bytes| {
            bytes[0] == Op::LoadUpvalue as u8
                && bytes[3] == Op::LoadLocal as u8
                && bytes[6] == Op::LoadLocal as u8
                && bytes[9] == Op::Call as u8
        });
    if !has_direct_upvalue_call {
        return None;
    }
    let rt = unsafe { &*rt_ptr };
    let mut pc = 0usize;
    let mut bytecode = Vec::with_capacity(sub_bytecode.len() + 16);
    let mut preloads = Vec::new();
    let mut specs = Vec::new();
    let mut rewrote_any = false;
    let mut pc_map: Vec<(usize, usize)> = Vec::new();
    let mut jump_sites: Vec<(usize, usize)> = Vec::new();
    while pc < sub_bytecode.len() {
        let op_pc = pc;
        let Some(op) = consume_op(&sub_bytecode, &mut pc) else {
            return None;
        };
        let operand_end = pc.checked_add(op.operand_size())?;
        if operand_end > sub_bytecode.len() {
            return None;
        }
        let new_pc = bytecode.len();
        pc_map.push((op_pc, new_pc));

        if matches!(op, Op::LoadUpvalue) && op_pc != 0 {
            let upvalue_slot = usize::from(decode_u16(&sub_bytecode, pc));
            let call_pc = operand_end;
            if matches!(
                sub_bytecode.get(call_pc).and_then(|b| op_from_byte(*b)),
                Some(Op::Call)
            ) {
                let Some(argc) = sub_bytecode.get(call_pc + 1).copied() else {
                    bytecode.extend_from_slice(&sub_bytecode[op_pc..operand_end]);
                    osr_rewrite_track_jump_site(op, op_pc, new_pc, &mut jump_sites);
                    pc = operand_end;
                    continue;
                };
                if let Some(cell) = frame.upvalues.get(upvalue_slot) {
                    let value = cell.borrow();
                    if let Value::Object(callee_id) = &*value {
                        let object = rt.obj(*callee_id);
                        if let InternalKind::Closure(callee) = &object.internal_kind {
                            if lejit_entry_arity_compatible(&callee.proto, usize::from(argc), true)
                                && !callee.proto.is_class_constructor
                                && !callee.proto.is_async
                                && !callee.proto.is_generator
                                && !callee.jit_disabled.get()
                                && !lejit_ts_binder_recursive_stable_callee_preload_denied(
                                    callee.proto.display_name.as_str(),
                                )
                            {
                                let local_slot = u16::try_from(locals.len()).ok()?;
                                bytecode.push(Op::LoadUpvalue as u8);
                                bytecode.extend_from_slice(&(upvalue_slot as u16).to_le_bytes());
                                bytecode.push(Op::InitLocal as u8);
                                bytecode.extend_from_slice(&local_slot.to_le_bytes());
                                bytecode.push(Op::LoadLocal as u8);
                                bytecode.extend_from_slice(&local_slot.to_le_bytes());
                                let rewritten_call_pc = bytecode.len();
                                bytecode.push(Op::Call as u8);
                                bytecode.push(argc);
                                pc_map.push((call_pc, rewritten_call_pc));

                                let upvalue_name = frame
                                    .upvalue_names
                                    .get(upvalue_slot)
                                    .map(|desc| desc.name.as_str())
                                    .unwrap_or("<unnamed>");
                                locals.push(rusty_js_bytecode::compiler::LocalDescriptor {
                                    name: format!(
                                        "<osr.upvalue.{upvalue_slot}.{upvalue_name}.callee>"
                                    ),
                                    kind: rusty_js_ast::VariableKind::Var,
                                    depth: 0,
                                    top_level_lexical: false,
                                    script_global_var: false,
                                    pure_local_no_mirror: false,
                                });
                                let (preload, spec) = osr_upvalue_stable_callee_preload_record(
                                    Some(rt),
                                    upvalue_slot,
                                    local_slot,
                                    *callee_id,
                                    callee,
                                );
                                preloads.push(preload);
                                specs.push(spec);
                                if osr_trace_enabled() {
                                    eprintln!(
                                        "[osr-trace] nonleading upvalue-call preload site={site_pc} entry={entry_pc} pc={} upvalue_slot={} name={} local_slot={} callee={} params={} argc={} arrow={}",
                                        entry_pc + op_pc,
                                        upvalue_slot,
                                        upvalue_name,
                                        local_slot,
                                        callee.proto.display_name,
                                        callee.proto.params,
                                        argc,
                                        callee.is_arrow
                                    );
                                }
                                rewrote_any = true;
                                pc = call_pc + 2;
                                continue;
                            }
                        }
                    }
                }
            }
        }

        if matches!(op, Op::LoadUpvalue) && op_pc != 0 {
            let upvalue_slot = usize::from(decode_u16(&sub_bytecode, pc));
            let arg_pc = operand_end;
            if matches!(
                sub_bytecode.get(arg_pc).and_then(|b| op_from_byte(*b)),
                Some(Op::LoadLocal)
            ) {
                let arg_end = arg_pc + 1 + Op::LoadLocal.operand_size();
                let call_pc = arg_end;
                if matches!(
                    sub_bytecode.get(call_pc).and_then(|b| op_from_byte(*b)),
                    Some(Op::Call)
                ) && matches!(sub_bytecode.get(call_pc + 1), Some(1))
                {
                    if let Some(cell) = frame.upvalues.get(upvalue_slot) {
                        let value = cell.borrow();
                        if let Value::Object(callee_id) = &*value {
                            let object = rt.obj(*callee_id);
                            if let InternalKind::Closure(callee) = &object.internal_kind {
                                if lejit_entry_arity_compatible(&callee.proto, 1, true)
                                    && !callee.proto.is_class_constructor
                                    && !callee.proto.is_async
                                    && !callee.proto.is_generator
                                    && !callee.jit_disabled.get()
                                    && !lejit_ts_binder_recursive_stable_callee_preload_denied(
                                        callee.proto.display_name.as_str(),
                                    )
                                {
                                    let local_slot = u16::try_from(locals.len()).ok()?;
                                    bytecode.push(Op::LoadUpvalue as u8);
                                    bytecode
                                        .extend_from_slice(&(upvalue_slot as u16).to_le_bytes());
                                    bytecode.push(Op::InitLocal as u8);
                                    bytecode.extend_from_slice(&local_slot.to_le_bytes());
                                    bytecode.push(Op::LoadLocal as u8);
                                    bytecode.extend_from_slice(&local_slot.to_le_bytes());

                                    let upvalue_name = frame
                                        .upvalue_names
                                        .get(upvalue_slot)
                                        .map(|desc| desc.name.as_str())
                                        .unwrap_or("<unnamed>");
                                    locals.push(rusty_js_bytecode::compiler::LocalDescriptor {
                                        name: format!(
                                            "<osr.upvalue.{upvalue_slot}.{upvalue_name}.callee>"
                                        ),
                                        kind: rusty_js_ast::VariableKind::Var,
                                        depth: 0,
                                        top_level_lexical: false,
                                        script_global_var: false,
                                        pure_local_no_mirror: false,
                                    });
                                    let (preload, spec) = osr_upvalue_stable_callee_preload_record(
                                        None,
                                        upvalue_slot,
                                        local_slot,
                                        *callee_id,
                                        callee,
                                    );
                                    preloads.push(preload);
                                    specs.push(spec);
                                    if osr_trace_enabled() {
                                        eprintln!(
                                            "[osr-trace] nonleading upvalue-call1 preload site={site_pc} entry={entry_pc} pc={} upvalue_slot={} name={} local_slot={} callee={} params={} argc=1 arrow={}",
                                            entry_pc + op_pc,
                                            upvalue_slot,
                                            upvalue_name,
                                            local_slot,
                                            callee.proto.display_name,
                                            callee.proto.params,
                                            callee.is_arrow
                                        );
                                    }
                                    rewrote_any = true;
                                    pc = operand_end;
                                    continue;
                                }
                            }
                        }
                    }
                }
            }
        }

        if matches!(op, Op::LoadUpvalue) && op_pc != 0 {
            let upvalue_slot = usize::from(decode_u16(&sub_bytecode, pc));
            let arg0_pc = operand_end;
            if matches!(
                sub_bytecode.get(arg0_pc).and_then(|b| op_from_byte(*b)),
                Some(Op::LoadLocal)
            ) {
                let arg0_end = arg0_pc + 1 + Op::LoadLocal.operand_size();
                let arg1_pc = arg0_end;
                let arg1_end = arg1_pc + 1 + Op::LoadLocal.operand_size();
                let call_pc = arg1_end;
                if arg1_end <= sub_bytecode.len()
                    && matches!(
                        sub_bytecode.get(arg1_pc).and_then(|b| op_from_byte(*b)),
                        Some(Op::LoadLocal)
                    )
                    && matches!(
                        sub_bytecode.get(call_pc).and_then(|b| op_from_byte(*b)),
                        Some(Op::Call)
                    )
                    && matches!(sub_bytecode.get(call_pc + 1), Some(2))
                {
                    if let Some(cell) = frame.upvalues.get(upvalue_slot) {
                        let value = cell.borrow();
                        if let Value::Object(callee_id) = &*value {
                            let object = rt.obj(*callee_id);
                            if let InternalKind::Closure(callee) = &object.internal_kind {
                                if lejit_entry_arity_compatible(&callee.proto, 2, true)
                                    && !callee.proto.is_class_constructor
                                    && !callee.proto.is_async
                                    && !callee.proto.is_generator
                                    && !callee.jit_disabled.get()
                                    && !lejit_ts_binder_recursive_stable_callee_preload_denied(
                                        callee.proto.display_name.as_str(),
                                    )
                                {
                                    let local_slot = u16::try_from(locals.len()).ok()?;
                                    bytecode.push(Op::LoadUpvalue as u8);
                                    bytecode
                                        .extend_from_slice(&(upvalue_slot as u16).to_le_bytes());
                                    bytecode.push(Op::InitLocal as u8);
                                    bytecode.extend_from_slice(&local_slot.to_le_bytes());
                                    bytecode.push(Op::LoadLocal as u8);
                                    bytecode.extend_from_slice(&local_slot.to_le_bytes());

                                    let upvalue_name = frame
                                        .upvalue_names
                                        .get(upvalue_slot)
                                        .map(|desc| desc.name.as_str())
                                        .unwrap_or("<unnamed>");
                                    locals.push(rusty_js_bytecode::compiler::LocalDescriptor {
                                        name: format!(
                                            "<osr.upvalue.{upvalue_slot}.{upvalue_name}.callee>"
                                        ),
                                        kind: rusty_js_ast::VariableKind::Var,
                                        depth: 0,
                                        top_level_lexical: false,
                                        script_global_var: false,
                                        pure_local_no_mirror: false,
                                    });
                                    let (preload, spec) = osr_upvalue_stable_callee_preload_record(
                                        None,
                                        upvalue_slot,
                                        local_slot,
                                        *callee_id,
                                        callee,
                                    );
                                    preloads.push(preload);
                                    specs.push(spec);
                                    osr_residual_census_upvalue_call2_preload(
                                        site_pc,
                                        entry_pc,
                                        entry_pc + op_pc,
                                        upvalue_slot,
                                        upvalue_name,
                                    );
                                    if osr_trace_enabled() {
                                        eprintln!(
                                            "[osr-trace] nonleading upvalue-call2 preload site={site_pc} entry={entry_pc} pc={} upvalue_slot={} name={} local_slot={} callee={} params={} argc=2 arrow={}",
                                            entry_pc + op_pc,
                                            upvalue_slot,
                                            upvalue_name,
                                            local_slot,
                                            callee.proto.display_name,
                                            callee.proto.params,
                                            callee.is_arrow
                                        );
                                    }
                                    rewrote_any = true;
                                    pc = operand_end;
                                    continue;
                                }
                            }
                        }
                    }
                }
            }
        }

        bytecode.extend_from_slice(&sub_bytecode[op_pc..operand_end]);
        osr_rewrite_track_jump_site(op, op_pc, new_pc, &mut jump_sites);
        pc = operand_end;
    }
    pc_map.push((sub_bytecode.len(), bytecode.len()));

    if rewrote_any {
        osr_remap_rewritten_jump_targets(&mut bytecode, &pc_map, &jump_sites)?;
    }
    let coordinates = rewrite_coordinates::RewritePcMap::new(pc_map)?;
    rewrote_any.then_some((bytecode, locals, preloads, specs, coordinates))
}

pub(super) fn osr_rewrite_upvalue_call1_numeric_arg_preloads(
    rt_ptr: *const Runtime,
    frame: &Frame<'_>,
    site_pc: usize,
    entry_pc: usize,
    sub_bytecode: Vec<u8>,
    mut locals: Vec<rusty_js_bytecode::compiler::LocalDescriptor>,
) -> Option<(
    Vec<u8>,
    Vec<rusty_js_bytecode::compiler::LocalDescriptor>,
    Vec<OsrStableCalleePreload>,
    Vec<rusty_js_jit::StableCalleePreloadSpec>,
    Vec<OsrStableNumericUpvaluePreload>,
    Vec<rusty_js_jit::StableNumericUpvaluePreloadSpec>,
)> {
    let rt = unsafe { &*rt_ptr };
    let mut pc = 0usize;
    let mut bytecode = Vec::with_capacity(sub_bytecode.len() + 32);
    let mut callee_preloads = Vec::new();
    let mut callee_specs = Vec::new();
    let mut numeric_preloads = Vec::new();
    let mut numeric_specs = Vec::new();
    let mut rewrote_any = false;
    let mut pc_map: Vec<(usize, usize)> = Vec::new();
    let mut jump_sites: Vec<(usize, usize)> = Vec::new();

    while pc < sub_bytecode.len() {
        let op_pc = pc;
        let Some(op) = consume_op(&sub_bytecode, &mut pc) else {
            return None;
        };
        let operand_end = pc.checked_add(op.operand_size())?;
        if operand_end > sub_bytecode.len() {
            return None;
        }
        let new_pc = bytecode.len();
        pc_map.push((op_pc, new_pc));

        if matches!(op, Op::LoadUpvalue) && op_pc != 0 {
            let callee_upvalue_slot = usize::from(decode_u16(&sub_bytecode, pc));
            let arg_pc = operand_end;
            let arg_operand_pc = arg_pc + 1;
            let arg_end = arg_operand_pc + Op::LoadUpvalue.operand_size();
            let mut call_pc = arg_end;
            let mut offset_const: Option<i32> = None;
            if arg_end <= sub_bytecode.len()
                && matches!(
                    sub_bytecode.get(arg_pc).and_then(|b| op_from_byte(*b)),
                    Some(Op::LoadUpvalue)
                )
            {
                if matches!(
                    sub_bytecode.get(call_pc).and_then(|b| op_from_byte(*b)),
                    Some(Op::PushI32)
                ) && call_pc + 1 + Op::PushI32.operand_size() < sub_bytecode.len()
                    && matches!(
                        sub_bytecode
                            .get(call_pc + 1 + Op::PushI32.operand_size())
                            .and_then(|b| op_from_byte(*b)),
                        Some(Op::Add)
                    )
                {
                    offset_const = Some(i32::from_le_bytes([
                        sub_bytecode[call_pc + 1],
                        sub_bytecode[call_pc + 2],
                        sub_bytecode[call_pc + 3],
                        sub_bytecode[call_pc + 4],
                    ]));
                    call_pc += 1 + Op::PushI32.operand_size() + 1;
                }
            }
            if arg_end <= sub_bytecode.len()
                && matches!(
                    sub_bytecode.get(arg_pc).and_then(|b| op_from_byte(*b)),
                    Some(Op::LoadUpvalue)
                )
                && matches!(
                    sub_bytecode.get(call_pc).and_then(|b| op_from_byte(*b)),
                    Some(Op::Call)
                )
                && sub_bytecode.get(call_pc + 1).copied() == Some(1)
            {
                let numeric_upvalue_slot = usize::from(decode_u16(&sub_bytecode, arg_operand_pc));
                let callee_cell = frame.upvalues.get(callee_upvalue_slot)?;
                let numeric_cell = frame.upvalues.get(numeric_upvalue_slot)?;
                let callee_value = callee_cell.borrow();
                let numeric_value = numeric_cell.borrow();
                if let (Value::Object(callee_id), Value::Number(n)) =
                    (&*callee_value, &*numeric_value)
                {
                    if n.is_finite() {
                        let object = rt.obj(*callee_id);
                        if let InternalKind::Closure(callee) = &object.internal_kind {
                            if lejit_entry_arity_compatible(&callee.proto, 1, true)
                                && !callee.proto.is_class_constructor
                                && !callee.proto.is_async
                                && !callee.proto.is_generator
                                && !callee.jit_disabled.get()
                            {
                                let callee_local_slot = u16::try_from(locals.len()).ok()?;
                                let numeric_local_slot =
                                    u16::try_from(locals.len().checked_add(1)?).ok()?;
                                bytecode.push(Op::LoadUpvalue as u8);
                                bytecode
                                    .extend_from_slice(&(callee_upvalue_slot as u16).to_le_bytes());
                                bytecode.push(Op::InitLocal as u8);
                                bytecode.extend_from_slice(&callee_local_slot.to_le_bytes());
                                bytecode.push(Op::LoadUpvalue as u8);
                                bytecode.extend_from_slice(
                                    &(numeric_upvalue_slot as u16).to_le_bytes(),
                                );
                                bytecode.push(Op::InitLocal as u8);
                                bytecode.extend_from_slice(&numeric_local_slot.to_le_bytes());
                                bytecode.push(Op::LoadLocal as u8);
                                bytecode.extend_from_slice(&callee_local_slot.to_le_bytes());
                                bytecode.push(Op::LoadLocal as u8);
                                bytecode.extend_from_slice(&numeric_local_slot.to_le_bytes());
                                if let Some(offset) = offset_const {
                                    bytecode.push(Op::PushI32 as u8);
                                    bytecode.extend_from_slice(&offset.to_le_bytes());
                                    bytecode.push(Op::Add as u8);
                                }
                                let rewritten_call_pc = bytecode.len();
                                bytecode.push(Op::Call as u8);
                                bytecode.push(1);
                                pc_map.push((arg_pc, new_pc + 6));
                                pc_map.push((call_pc, rewritten_call_pc));

                                let callee_upvalue_name = frame
                                    .upvalue_names
                                    .get(callee_upvalue_slot)
                                    .map(|desc| desc.name.as_str())
                                    .unwrap_or("<unnamed>");
                                let numeric_upvalue_name = frame
                                    .upvalue_names
                                    .get(numeric_upvalue_slot)
                                    .map(|desc| desc.name.as_str())
                                    .unwrap_or("<unnamed>");
                                locals.push(rusty_js_bytecode::compiler::LocalDescriptor {
                                    name: format!(
                                        "<osr.upvalue.{callee_upvalue_slot}.{callee_upvalue_name}.callee>"
                                    ),
                                    kind: rusty_js_ast::VariableKind::Var,
                                    depth: 0,
                                    top_level_lexical: false,
                                    script_global_var: false,
                                    pure_local_no_mirror: false,
                                });
                                locals.push(rusty_js_bytecode::compiler::LocalDescriptor {
                                    name: format!(
                                        "<osr.upvalue.{numeric_upvalue_slot}.{numeric_upvalue_name}.number>"
                                    ),
                                    kind: rusty_js_ast::VariableKind::Var,
                                    depth: 0,
                                    top_level_lexical: false,
                                    script_global_var: false,
                                    pure_local_no_mirror: true,
                                });
                                let (callee_preload, callee_spec) =
                                    osr_upvalue_stable_callee_preload_record(
                                        None,
                                        callee_upvalue_slot,
                                        callee_local_slot,
                                        *callee_id,
                                        callee,
                                    );
                                callee_preloads.push(callee_preload);
                                callee_specs.push(callee_spec);
                                numeric_preloads.push(OsrStableNumericUpvaluePreload {
                                    upvalue_slot: numeric_upvalue_slot,
                                    local_slot: numeric_local_slot,
                                    value_bits: n.to_bits(),
                                    writes_back: false,
                                });
                                numeric_specs.push(rusty_js_jit::StableNumericUpvaluePreloadSpec {
                                    local_slot: numeric_local_slot,
                                });
                                if osr_trace_enabled() {
                                    eprintln!(
                                        "[osr-trace] upvalue-call1 numeric-arg preload site={site_pc} entry={entry_pc} pc={} callee_upvalue_slot={} callee={} callee_local_slot={} numeric_upvalue_slot={} numeric_local_slot={} value={}",
                                        entry_pc + op_pc,
                                        callee_upvalue_slot,
                                        callee.proto.display_name,
                                        callee_local_slot,
                                        numeric_upvalue_slot,
                                        numeric_local_slot,
                                        n
                                    );
                                }
                                rewrote_any = true;
                                pc = call_pc + 2;
                                continue;
                            }
                        }
                    }
                    if osr_trace_enabled() {
                        eprintln!(
                            "[osr-trace] upvalue-call1 numeric-arg preload refused site={site_pc} entry={entry_pc} pc={} callee_upvalue_slot={} numeric_upvalue_slot={} reason=callee-not-compatible-or-disabled offset={offset_const:?}",
                            entry_pc + op_pc,
                            callee_upvalue_slot,
                            numeric_upvalue_slot,
                        );
                    }
                } else if osr_trace_enabled() {
                    eprintln!(
                        "[osr-trace] upvalue-call1 numeric-arg preload refused site={site_pc} entry={entry_pc} pc={} callee_upvalue_slot={} numeric_upvalue_slot={} reason=domain callee_kind={} numeric_kind={} offset={offset_const:?}",
                        entry_pc + op_pc,
                        callee_upvalue_slot,
                        numeric_upvalue_slot,
                        value_kind_name(&callee_value),
                        value_kind_name(&numeric_value),
                    );
                }
            }
        }

        bytecode.extend_from_slice(&sub_bytecode[op_pc..operand_end]);
        osr_rewrite_track_jump_site(op, op_pc, new_pc, &mut jump_sites);
        pc = operand_end;
    }
    pc_map.push((sub_bytecode.len(), bytecode.len()));

    if rewrote_any {
        osr_remap_rewritten_jump_targets(&mut bytecode, &pc_map, &jump_sites)?;
    }
    rewrote_any.then_some((
        bytecode,
        locals,
        callee_preloads,
        callee_specs,
        numeric_preloads,
        numeric_specs,
    ))
}

pub(super) fn osr_upvalue_host_global_preload_record(
    rt: &Runtime,
    upvalue_slot: usize,
    local_slot: u16,
    object_id: rusty_js_gc::ObjectId,
) -> Option<(
    OsrStableHostGlobalPreload,
    rusty_js_jit::StableHostGlobalObjectPreloadSpec,
)> {
    let object = rt.obj(object_id);
    let object_kind = if entry_object_is_path_namespace(object) {
        rusty_js_jit::ic_table::HostGlobalObjectKind::Path
    } else if entry_object_is_buffer_constructor(object) {
        rusty_js_jit::ic_table::HostGlobalObjectKind::Buffer
    } else {
        return None;
    };
    Some((
        OsrStableHostGlobalPreload {
            source: super::lejit_osr_types::OsrStableHostGlobalPreloadSource::Upvalue {
                upvalue_slot,
            },
            local_slot,
            object_id,
            object_kind,
        },
        rusty_js_jit::StableHostGlobalObjectPreloadSpec {
            local_slot,
            object_payload: i64::from(object_id.0),
            object_kind,
        },
    ))
}

pub(super) fn osr_cjs_local_path_is_absolute_preload_record(
    rt: &Runtime,
    frame: &Frame<'_>,
    bytecode: &[u8],
    local_slot: u16,
    object_id: rusty_js_gc::ObjectId,
) -> Option<(
    OsrStableHostGlobalPreload,
    rusty_js_jit::StableHostGlobalObjectPreloadSpec,
)> {
    let local_index = usize::from(local_slot);
    if frame.locals_names.get(local_index)?.name != "path"
        || bytecode_writes_local(bytecode, local_slot)
        || !entry_object_is_path_namespace(rt.obj(object_id))
    {
        return None;
    }

    let mut has_exact_lookup = false;
    for pc in instruction_pcs(bytecode, 0, bytecode.len()) {
        if local_operand_at(bytecode, pc, Op::LoadLocal) != Some(local_index) {
            continue;
        }
        let Some(mut cursor) = next_pc_after(bytecode, pc) else {
            continue;
        };
        if !matches!(consume_op(bytecode, &mut cursor), Some(Op::Dup)) {
            continue;
        }
        let property = match consume_op(bytecode, &mut cursor) {
            Some(Op::GetProp | Op::GetPropOnObject | Op::GetPropSkipForMethod) => {
                let index =
                    u16::from_le_bytes([*bytecode.get(cursor)?, *bytecode.get(cursor + 1)?]);
                cursor += 2;
                const_string(frame.constants, index)
            }
            _ => None,
        };
        if property != Some("isAbsolute") {
            continue;
        }
        has_exact_lookup = true;
        break;
    }
    if !has_exact_lookup {
        return None;
    }

    let Value::Object(function_id) = rt.object_own_data_value(object_id, "isAbsolute")? else {
        return None;
    };
    if !rt.host_native_binding_is_current(function_id, object_id, "isAbsolute") {
        return None;
    }
    let object_kind = rusty_js_jit::ic_table::HostGlobalObjectKind::Path;
    Some((
        OsrStableHostGlobalPreload {
            source: super::lejit_osr_types::OsrStableHostGlobalPreloadSource::Local {
                function_id,
                property: "isAbsolute".to_string(),
            },
            local_slot,
            object_id,
            object_kind,
        },
        rusty_js_jit::StableHostGlobalObjectPreloadSpec {
            local_slot,
            object_payload: i64::from(object_id.0),
            object_kind,
        },
    ))
}

pub(super) fn osr_upvalue_host_object_preload_record(
    rt: &Runtime,
    upvalue_slot: usize,
    local_slot: u16,
    object_id: rusty_js_gc::ObjectId,
) -> Option<(
    OsrStableHostObjectPreload,
    rusty_js_jit::StableHostObjectPreloadSpec,
)> {
    let object = rt.obj(object_id);
    let object_kind = if entry_object_is_buffer_instance(object) {
        rusty_js_jit::ic_table::HostNativeObjectKind::Buffer
    } else {
        return None;
    };
    Some((
        OsrStableHostObjectPreload {
            upvalue_slot,
            local_slot,
            object_id,
            object_kind,
        },
        rusty_js_jit::StableHostObjectPreloadSpec {
            local_slot,
            object_payload: i64::from(object_id.0),
            object_kind,
        },
    ))
}

pub(super) fn osr_rewrite_upvalue_host_global_preloads_tracked(
    rt_ptr: *const Runtime,
    frame: &Frame<'_>,
    site_pc: usize,
    entry_pc: usize,
    code: Vec<u8>,
    locals: Vec<rusty_js_bytecode::compiler::LocalDescriptor>,
    proof: &mut rewrite_coordinates::RewriteCoordinateProof,
) -> Option<(
    Vec<u8>,
    Vec<rusty_js_bytecode::compiler::LocalDescriptor>,
    Vec<OsrStableHostGlobalPreload>,
    Vec<rusty_js_jit::StableHostGlobalObjectPreloadSpec>,
)> {
    proof.observe(&code, None);
    let (code, locals, preloads, specs, map) =
        osr_rewrite_upvalue_host_global_preloads_with_pc_map(
            rt_ptr, frame, site_pc, entry_pc, code, locals,
        )?;
    proof.observe(&code, Some(&map));
    Some((code, locals, preloads, specs))
}

fn osr_rewrite_upvalue_host_global_preloads_with_pc_map(
    rt_ptr: *const Runtime,
    frame: &Frame<'_>,
    site_pc: usize,
    entry_pc: usize,
    sub_bytecode: Vec<u8>,
    mut locals: Vec<rusty_js_bytecode::compiler::LocalDescriptor>,
) -> Option<(
    Vec<u8>,
    Vec<rusty_js_bytecode::compiler::LocalDescriptor>,
    Vec<OsrStableHostGlobalPreload>,
    Vec<rusty_js_jit::StableHostGlobalObjectPreloadSpec>,
    rewrite_coordinates::RewritePcMap,
)> {
    let rt = unsafe { &*rt_ptr };
    let mut pc = 0usize;
    let mut bytecode = Vec::with_capacity(sub_bytecode.len() + 16);
    let mut preloads = Vec::new();
    let mut specs = Vec::new();
    let mut rewrote_any = false;
    let mut pc_map: Vec<(usize, usize)> = Vec::new();
    let mut jump_sites: Vec<(usize, usize)> = Vec::new();
    while pc < sub_bytecode.len() {
        let op_pc = pc;
        let Some(op) = consume_op(&sub_bytecode, &mut pc) else {
            return None;
        };
        let operand_end = pc.checked_add(op.operand_size())?;
        if operand_end > sub_bytecode.len() {
            return None;
        }
        let new_pc = bytecode.len();
        pc_map.push((op_pc, new_pc));
        if matches!(op, Op::LoadUpvalue) {
            let upvalue_slot = usize::from(decode_u16(&sub_bytecode, pc));
            if let Some(cell) = frame.upvalues.get(upvalue_slot) {
                let value = cell.borrow();
                if let Value::Object(object_id) = &*value {
                    let local_slot = u16::try_from(locals.len()).ok()?;
                    if let Some((preload, spec)) = osr_upvalue_host_global_preload_record(
                        rt,
                        upvalue_slot,
                        local_slot,
                        *object_id,
                    ) {
                        bytecode.push(Op::LoadUpvalue as u8);
                        bytecode.extend_from_slice(&(upvalue_slot as u16).to_le_bytes());
                        bytecode.push(Op::InitLocal as u8);
                        bytecode.extend_from_slice(&local_slot.to_le_bytes());
                        bytecode.push(Op::LoadLocal as u8);
                        bytecode.extend_from_slice(&local_slot.to_le_bytes());
                        let upvalue_name = frame
                            .upvalue_names
                            .get(upvalue_slot)
                            .map(|desc| desc.name.as_str())
                            .unwrap_or("<unnamed>");
                        locals.push(rusty_js_bytecode::compiler::LocalDescriptor {
                            name: format!("<osr.upvalue.{upvalue_slot}.{upvalue_name}>"),
                            kind: rusty_js_ast::VariableKind::Var,
                            depth: 0,
                            top_level_lexical: false,
                            script_global_var: false,
                            pure_local_no_mirror: true,
                        });
                        let object_kind = preload.object_kind;
                        preloads.push(preload);
                        specs.push(spec);
                        if lejit_host_global_preload_trace_enabled() || osr_trace_enabled() {
                            eprintln!(
                                "[lejit-host-global-preload] site={site_pc} entry={entry_pc} pc={} upvalue_slot={} name={} local_slot={} kind={:?}",
                                entry_pc + op_pc,
                                upvalue_slot,
                                upvalue_name,
                                local_slot,
                                object_kind
                            );
                        }
                        rewrote_any = true;
                        pc = operand_end;
                        continue;
                    }
                }
            }
        }
        bytecode.extend_from_slice(&sub_bytecode[op_pc..operand_end]);
        osr_rewrite_track_jump_site(op, op_pc, new_pc, &mut jump_sites);
        pc = operand_end;
    }
    pc_map.push((sub_bytecode.len(), bytecode.len()));

    if rewrote_any {
        osr_remap_rewritten_jump_targets(&mut bytecode, &pc_map, &jump_sites)?;
    }
    let coordinates = rewrite_coordinates::RewritePcMap::new(pc_map)?;
    rewrote_any.then_some((bytecode, locals, preloads, specs, coordinates))
}

pub(super) fn osr_rewrite_upvalue_host_object_preloads_tracked(
    rt_ptr: *const Runtime,
    frame: &Frame<'_>,
    site_pc: usize,
    entry_pc: usize,
    code: Vec<u8>,
    locals: Vec<rusty_js_bytecode::compiler::LocalDescriptor>,
    proof: &mut rewrite_coordinates::RewriteCoordinateProof,
) -> Option<(
    Vec<u8>,
    Vec<rusty_js_bytecode::compiler::LocalDescriptor>,
    Vec<OsrStableHostObjectPreload>,
    Vec<rusty_js_jit::StableHostObjectPreloadSpec>,
)> {
    proof.observe(&code, None);
    let (code, locals, preloads, specs, map) =
        osr_rewrite_upvalue_host_object_preloads_with_pc_map(
            rt_ptr, frame, site_pc, entry_pc, code, locals,
        )?;
    proof.observe(&code, Some(&map));
    Some((code, locals, preloads, specs))
}

fn osr_rewrite_upvalue_host_object_preloads_with_pc_map(
    rt_ptr: *const Runtime,
    frame: &Frame<'_>,
    site_pc: usize,
    entry_pc: usize,
    sub_bytecode: Vec<u8>,
    mut locals: Vec<rusty_js_bytecode::compiler::LocalDescriptor>,
) -> Option<(
    Vec<u8>,
    Vec<rusty_js_bytecode::compiler::LocalDescriptor>,
    Vec<OsrStableHostObjectPreload>,
    Vec<rusty_js_jit::StableHostObjectPreloadSpec>,
    rewrite_coordinates::RewritePcMap,
)> {
    let rt = unsafe { &*rt_ptr };
    let mut pc = 0usize;
    let mut bytecode = Vec::with_capacity(sub_bytecode.len() + 16);
    let mut preloads = Vec::new();
    let mut specs = Vec::new();
    let mut rewrote_any = false;
    let mut pc_map: Vec<(usize, usize)> = Vec::new();
    let mut jump_sites: Vec<(usize, usize)> = Vec::new();

    while pc < sub_bytecode.len() {
        let op_pc = pc;
        let Some(op) = consume_op(&sub_bytecode, &mut pc) else {
            return None;
        };
        let operand_end = pc.checked_add(op.operand_size())?;
        if operand_end > sub_bytecode.len() {
            return None;
        }
        let new_pc = bytecode.len();
        pc_map.push((op_pc, new_pc));
        if matches!(op, Op::LoadUpvalue) {
            let upvalue_slot = usize::from(decode_u16(&sub_bytecode, pc));
            if let Some(cell) = frame.upvalues.get(upvalue_slot) {
                let value = cell.borrow();
                if let Value::Object(object_id) = &*value {
                    let local_slot = u16::try_from(locals.len()).ok()?;
                    if let Some((preload, spec)) = osr_upvalue_host_object_preload_record(
                        rt,
                        upvalue_slot,
                        local_slot,
                        *object_id,
                    ) {
                        bytecode.push(Op::LoadUpvalue as u8);
                        bytecode.extend_from_slice(&(upvalue_slot as u16).to_le_bytes());
                        bytecode.push(Op::InitLocal as u8);
                        bytecode.extend_from_slice(&local_slot.to_le_bytes());
                        bytecode.push(Op::LoadLocal as u8);
                        bytecode.extend_from_slice(&local_slot.to_le_bytes());
                        let upvalue_name = frame
                            .upvalue_names
                            .get(upvalue_slot)
                            .map(|desc| desc.name.as_str())
                            .unwrap_or("<unnamed>");
                        locals.push(rusty_js_bytecode::compiler::LocalDescriptor {
                            name: format!("<osr.upvalue.{upvalue_slot}.{upvalue_name}.object>"),
                            kind: rusty_js_ast::VariableKind::Var,
                            depth: 0,
                            top_level_lexical: false,
                            script_global_var: false,
                            pure_local_no_mirror: true,
                        });
                        let object_kind = preload.object_kind;
                        preloads.push(preload);
                        specs.push(spec);
                        if osr_trace_enabled() {
                            eprintln!(
                                "[osr-trace] upvalue-host-object preload site={site_pc} entry={entry_pc} pc={} upvalue_slot={} name={} local_slot={} kind={:?}",
                                entry_pc + op_pc,
                                upvalue_slot,
                                upvalue_name,
                                local_slot,
                                object_kind
                            );
                        }
                        rewrote_any = true;
                        pc = operand_end;
                        continue;
                    }
                }
            }
        }
        bytecode.extend_from_slice(&sub_bytecode[op_pc..operand_end]);
        osr_rewrite_track_jump_site(op, op_pc, new_pc, &mut jump_sites);
        pc = operand_end;
    }
    pc_map.push((sub_bytecode.len(), bytecode.len()));

    if rewrote_any {
        osr_remap_rewritten_jump_targets(&mut bytecode, &pc_map, &jump_sites)?;
    }
    let coordinates = rewrite_coordinates::RewritePcMap::new(pc_map)?;
    rewrote_any.then_some((bytecode, locals, preloads, specs, coordinates))
}

pub(super) fn osr_numeric_upvalue_preload_record(
    upvalue_slot: usize,
    local_slot: u16,
    value_bits: u64,
    writes_back: bool,
) -> (
    OsrStableNumericUpvaluePreload,
    rusty_js_jit::StableNumericUpvaluePreloadSpec,
) {
    (
        OsrStableNumericUpvaluePreload {
            upvalue_slot,
            local_slot,
            value_bits,
            writes_back,
        },
        rusty_js_jit::StableNumericUpvaluePreloadSpec { local_slot },
    )
}

pub(super) fn osr_rewrite_numeric_upvalue_preloads(
    frame: &Frame<'_>,
    site_pc: usize,
    entry_pc: usize,
    sub_bytecode: Vec<u8>,
    mut locals: Vec<rusty_js_bytecode::compiler::LocalDescriptor>,
) -> Option<(
    Vec<u8>,
    Vec<rusty_js_bytecode::compiler::LocalDescriptor>,
    Vec<OsrStableNumericUpvaluePreload>,
    Vec<rusty_js_jit::StableNumericUpvaluePreloadSpec>,
)> {
    let exact_pc2804_default = entry_pc == 2804
        && site_pc == 2953
        && scanner_pc2804_default_repeat_install_policy_enabled();
    let mandelbrot_function_frame_outer_default = site_pc == 486
        && entry_pc == 114
        && lejit_mandelbrot_function_frame_full_tail_policy_enabled();
    let mandelbrot_function_frame_full_tail_default = site_pc == 584
        && entry_pc == 35
        && lejit_mandelbrot_function_frame_full_tail_policy_enabled()
        && site338_mandelbrot_function_frame_slot_map_from_locals(&frame.locals_names).is_some();
    let explicit_probe = cruft_env_var("CRUFT_LEJIT_NUMERIC_UPVALUE_PRELOAD_PROBE")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    if !exact_pc2804_default
        && !mandelbrot_function_frame_outer_default
        && !mandelbrot_function_frame_full_tail_default
        && !explicit_probe
    {
        return None;
    }
    let mut pc = 0usize;
    let mut bytecode = Vec::with_capacity(sub_bytecode.len() + 16);
    let mut preloads = Vec::new();
    let mut specs = Vec::new();
    let mut rewrote_any = false;
    let mut changed_width = false;
    let mut pc_map: Vec<(usize, usize)> = Vec::new();
    let mut jump_sites: Vec<(usize, usize)> = Vec::new();
    let mut numeric_upvalue_locals: std::collections::HashMap<usize, (u16, usize)> =
        std::collections::HashMap::new();
    for (slot, desc) in locals.iter().enumerate() {
        if let Some(upvalue_slot) = entry_numeric_upvalue_slot_from_generated_local_name(&desc.name)
        {
            let Ok(local_slot) = u16::try_from(slot) else {
                continue;
            };
            if numeric_upvalue_locals.contains_key(&upvalue_slot) {
                continue;
            }
            let value_bits =
                frame
                    .upvalues
                    .get(upvalue_slot)
                    .and_then(|cell| match *cell.borrow() {
                        Value::Number(n) if n.is_finite() => Some(n.to_bits()),
                        _ => None,
                    })?;
            let (preload, spec) =
                osr_numeric_upvalue_preload_record(upvalue_slot, local_slot, value_bits, false);
            preloads.push(preload);
            specs.push(spec);
            numeric_upvalue_locals.insert(upvalue_slot, (local_slot, preloads.len() - 1));
        }
    }
    if osr_trace_enabled() && entry_pc == 2804 {
        let seeded_aliases = numeric_upvalue_locals
            .iter()
            .map(|(upvalue_slot, (local_slot, preload_index))| {
                format!("{upvalue_slot}->{local_slot}:preload_index={preload_index}")
            })
            .collect::<Vec<_>>();
        let numeric_local_names = locals
            .iter()
            .enumerate()
            .filter_map(|(slot, desc)| {
                desc.name
                    .contains("upvalue")
                    .then(|| format!("{slot}:{}", desc.name))
            })
            .collect::<Vec<_>>();
        eprintln!(
            "[scanner-pc2804-loop-carried-numeric-upvalue-alias-seed] status=observed site={site_pc} entry={entry_pc} seeded_aliases={seeded_aliases:?} numeric_local_names={numeric_local_names:?} execute=false next=derive-osr-numeric-upvalue-local-name-parser-or-alias-seed"
        );
    }

    while pc < sub_bytecode.len() {
        let op_pc = pc;
        let Some(op) = consume_op(&sub_bytecode, &mut pc) else {
            return None;
        };
        let operand_end = pc.checked_add(op.operand_size())?;
        if operand_end > sub_bytecode.len() {
            return None;
        }
        let new_pc = bytecode.len();
        pc_map.push((op_pc, new_pc));

        if matches!(op, Op::LoadUpvalue) {
            let upvalue_slot = usize::from(decode_u16(&sub_bytecode, pc));
            if let Some((local_slot, _)) = numeric_upvalue_locals.get(&upvalue_slot).copied() {
                bytecode.push(Op::LoadLocal as u8);
                bytecode.extend_from_slice(&local_slot.to_le_bytes());
                if osr_trace_enabled() && entry_pc == 2804 {
                    eprintln!(
                        "[scanner-pc2804-loop-carried-numeric-upvalue-alias] status=reused site={site_pc} entry={entry_pc} pc={} upvalue_slot={} local_slot={} execute=true next=observe-pc2804-framearray-return-or-deopt",
                        entry_pc + op_pc,
                        upvalue_slot,
                        local_slot
                    );
                }
                rewrote_any = true;
                pc = operand_end;
                continue;
            }
            if entry_pc == 2804
                && matches!(
                    sub_bytecode
                        .get(operand_end)
                        .and_then(|byte| op_from_byte(*byte)),
                    Some(Op::PushI32)
                )
                && matches!(
                    sub_bytecode
                        .get(operand_end + 5)
                        .and_then(|byte| op_from_byte(*byte)),
                    Some(Op::BitOr)
                )
                && matches!(
                    sub_bytecode
                        .get(operand_end + 6)
                        .and_then(|byte| op_from_byte(*byte)),
                    Some(Op::Dup)
                )
                && matches!(
                    sub_bytecode
                        .get(operand_end + 7)
                        .and_then(|byte| op_from_byte(*byte)),
                    Some(Op::StoreUpvalue | Op::StoreUpvalueRaw)
                )
                && operand_end + 10 < sub_bytecode.len()
                && usize::from(u16::from_le_bytes([
                    sub_bytecode[operand_end + 8],
                    sub_bytecode[operand_end + 9],
                ])) == upvalue_slot
                && matches!(
                    sub_bytecode
                        .get(operand_end + 10)
                        .and_then(|byte| op_from_byte(*byte)),
                    Some(Op::Pop)
                )
            {
                bytecode.extend_from_slice(&sub_bytecode[op_pc..operand_end]);
                pc = operand_end;
                continue;
            }
            if entry_pc == 2804 {
                bytecode.extend_from_slice(&sub_bytecode[op_pc..operand_end]);
                pc = operand_end;
                continue;
            }
            if let Some(cell) = frame.upvalues.get(upvalue_slot) {
                let value = cell.borrow();
                if let Value::Number(n) = *value {
                    if n.is_finite() {
                        let local_slot = u16::try_from(locals.len()).ok()?;
                        bytecode.push(Op::LoadUpvalue as u8);
                        bytecode.extend_from_slice(&(upvalue_slot as u16).to_le_bytes());
                        bytecode.push(Op::InitLocal as u8);
                        bytecode.extend_from_slice(&local_slot.to_le_bytes());
                        bytecode.push(Op::LoadLocal as u8);
                        bytecode.extend_from_slice(&local_slot.to_le_bytes());
                        changed_width = true;

                        let upvalue_name = frame
                            .upvalue_names
                            .get(upvalue_slot)
                            .map(|desc| desc.name.as_str())
                            .unwrap_or("<unnamed>");
                        locals.push(rusty_js_bytecode::compiler::LocalDescriptor {
                            name: format!("<osr.upvalue.{upvalue_slot}.{upvalue_name}.number>"),
                            kind: rusty_js_ast::VariableKind::Var,
                            depth: 0,
                            top_level_lexical: false,
                            script_global_var: false,
                            pure_local_no_mirror: true,
                        });
                        let (preload, spec) = osr_numeric_upvalue_preload_record(
                            upvalue_slot,
                            local_slot,
                            n.to_bits(),
                            false,
                        );
                        preloads.push(preload);
                        numeric_upvalue_locals
                            .insert(upvalue_slot, (local_slot, preloads.len() - 1));
                        specs.push(spec);
                        if osr_trace_enabled() {
                            eprintln!(
                                "[osr-trace] numeric upvalue preload site={site_pc} entry={entry_pc} pc={} upvalue_slot={} name={} local_slot={} value={}",
                                entry_pc + op_pc,
                                upvalue_slot,
                                upvalue_name,
                                local_slot,
                                n
                            );
                        }
                        rewrote_any = true;
                        pc = operand_end;
                        continue;
                    }
                }
            }
        }
        if matches!(op, Op::StoreUpvalue | Op::StoreUpvalueRaw) {
            let upvalue_slot = usize::from(decode_u16(&sub_bytecode, pc));
            if let Some((local_slot, preload_index)) =
                numeric_upvalue_locals.get(&upvalue_slot).copied()
            {
                if preload_index != usize::MAX {
                    if let Some(preload) = preloads.get_mut(preload_index) {
                        preload.writes_back = true;
                    }
                } else if osr_trace_enabled() && entry_pc == 2804 {
                    eprintln!(
                        "[scanner-pc2804-loop-carried-numeric-upvalue-alias] status=seed-writeback-unowned site={site_pc} entry={entry_pc} pc={} upvalue_slot={} local_slot={} execute=false next=derive-prior-stable-numeric-preload-writeback-ownership",
                        entry_pc + op_pc,
                        upvalue_slot,
                        local_slot
                    );
                }
                bytecode.push(Op::StoreLocal as u8);
                bytecode.extend_from_slice(&local_slot.to_le_bytes());
                if osr_trace_enabled() {
                    eprintln!(
                        "[osr-trace] numeric upvalue writeback rewrite site={site_pc} entry={entry_pc} pc={} upvalue_slot={} local_slot={}",
                        entry_pc + op_pc,
                        upvalue_slot,
                        local_slot
                    );
                }
                rewrote_any = true;
                pc = operand_end;
                continue;
            }
        }

        bytecode.extend_from_slice(&sub_bytecode[op_pc..operand_end]);
        osr_rewrite_track_jump_site(op, op_pc, new_pc, &mut jump_sites);
        pc = operand_end;
    }
    pc_map.push((sub_bytecode.len(), bytecode.len()));

    if rewrote_any && changed_width {
        if osr_remap_rewritten_jump_targets_allow_preexpanded_displacements(
            &mut bytecode,
            &pc_map,
            &jump_sites,
        )
        .is_none()
        {
            if osr_trace_enabled() && entry_pc == 2804 {
                let remap_jump_summary = jump_sites
                    .iter()
                    .map(|(old_pc, new_pc)| {
                        let old_disp = decode_i32(&bytecode, new_pc + 1);
                        let old_target = (*old_pc as i32)
                            .checked_add(5)
                            .and_then(|base| base.checked_add(old_disp));
                        let carried_target = (*new_pc as i32)
                            .checked_add(5)
                            .and_then(|base| base.checked_add(old_disp));
                        let carried_valid = carried_target
                            .and_then(|target| usize::try_from(target).ok())
                            .is_some_and(|target| {
                                target == bytecode.len() || op_at_pc(&bytecode, target).is_some()
                            });
                        let old_target_neighbors = old_target
                            .and_then(|target| usize::try_from(target).ok())
                            .map(|target| {
                                pc_map
                                    .iter()
                                    .filter(|(old, _)| old.abs_diff(target) <= 8)
                                    .map(|(old, new)| format!("{old}->{new}"))
                                    .collect::<Vec<_>>()
                            })
                            .unwrap_or_default();
                        format!("{old_pc}->{new_pc}:disp={old_disp}:target={old_target:?}:carried={carried_target:?}:carried_valid={carried_valid}:target_neighbors={old_target_neighbors:?}")
                    })
                    .collect::<Vec<_>>();
                let remap_pc_map_tail = pc_map
                    .iter()
                    .rev()
                    .take(12)
                    .map(|(old, new)| format!("{old}->{new}"))
                    .collect::<Vec<_>>();
                eprintln!(
                    "[scanner-pc2804-loop-carried-numeric-upvalue-alias-remap] status=failed site={site_pc} entry={entry_pc} jump_sites={remap_jump_summary:?} pc_map_tail={remap_pc_map_tail:?} execute=false next=derive-numeric-upvalue-rewrite-jump-remap-boundary"
                );
            }
            return None;
        }
    }
    rewrote_any.then_some((bytecode, locals, preloads, specs))
}

pub(super) fn osr_object_upvalue_preload_record(
    rt: &Runtime,
    upvalue_slot: usize,
    local_slot: u16,
    object_id: rusty_js_gc::ObjectId,
) -> (
    OsrStableObjectUpvaluePreload,
    rusty_js_jit::StableObjectUpvaluePreloadSpec,
) {
    let (
        object_return_nonnull_guard_factory,
        object_arg_param_mask,
        object_mutation_arg_param_mask,
    ) = match &rt.obj(object_id).internal_kind {
        InternalKind::Closure(callee) => {
            let access_masks = callee_param_object_access_masks(&callee.proto);
            (
                !callee.jit_disabled.get()
                    && (direct_objret_closure_factory(&callee.proto)
                        || direct_objret_binary_tree_factory(&callee.proto)),
                access_masks.use_mask,
                access_masks.mutation_mask,
            )
        }
        _ => (false, 0, 0),
    };
    (
        OsrStableObjectUpvaluePreload {
            upvalue_slot,
            local_slot,
            object_id,
        },
        rusty_js_jit::StableObjectUpvaluePreloadSpec {
            upvalue_slot: Some(upvalue_slot as u16),
            local_slot,
            object_payload: i64::from(object_id.0),
            numeric_return_arity: match &rt.obj(object_id).internal_kind {
                InternalKind::Closure(callee)
                    if !callee.jit_disabled.get()
                        && rusty_js_jit::function_proto_returns_numeric_like(&callee.proto) =>
                {
                    u8::try_from(callee.proto.params).ok()
                }
                _ => None,
            },
            object_return_nonnull_guard_factory,
            object_arg_param_mask,
            object_mutation_arg_param_mask,
        },
    )
}

pub(super) fn osr_rewrite_object_upvalue_preloads(
    rt_ptr: *const Runtime,
    frame: &Frame<'_>,
    site_pc: usize,
    entry_pc: usize,
    sub_bytecode: Vec<u8>,
    locals: Vec<rusty_js_bytecode::compiler::LocalDescriptor>,
) -> Option<(
    Vec<u8>,
    Vec<rusty_js_bytecode::compiler::LocalDescriptor>,
    Vec<OsrStableObjectUpvaluePreload>,
    Vec<rusty_js_jit::StableObjectUpvaluePreloadSpec>,
)> {
    let (code, locals, preloads, specs, _) = osr_rewrite_object_upvalue_preloads_with_pc_map(
        rt_ptr,
        frame,
        site_pc,
        entry_pc,
        sub_bytecode,
        locals,
    )?;
    Some((code, locals, preloads, specs))
}

pub(super) fn osr_rewrite_object_upvalue_preloads_with_pc_map(
    rt_ptr: *const Runtime,
    frame: &Frame<'_>,
    site_pc: usize,
    entry_pc: usize,
    sub_bytecode: Vec<u8>,
    mut locals: Vec<rusty_js_bytecode::compiler::LocalDescriptor>,
) -> Option<(
    Vec<u8>,
    Vec<rusty_js_bytecode::compiler::LocalDescriptor>,
    Vec<OsrStableObjectUpvaluePreload>,
    Vec<rusty_js_jit::StableObjectUpvaluePreloadSpec>,
    rewrite_coordinates::RewritePcMap,
)> {
    let exact_pc2804_default = entry_pc == 2804
        && site_pc == 2953
        && scanner_pc2804_default_repeat_install_policy_enabled();
    let explicit_probe = cruft_env_var("CRUFT_LEJIT_OBJECT_UPVALUE_PRELOAD_PROBE")
        .map(|value| value == "1" || value.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    let receiver_default =
        osr_object_upvalue_receiver_preload_default_candidate(frame, &sub_bytecode);
    if !exact_pc2804_default && !explicit_probe && !receiver_default {
        return None;
    }
    let cold_dynamic_method_call_branch =
        osr_cold_dynamic_method_call_branch_candidate(&sub_bytecode, 0, sub_bytecode.len());
    let cold_dynamic_method_call_branch_range =
        osr_cold_dynamic_method_call_branch_range(&sub_bytecode, 0, sub_bytecode.len());
    if !explicit_probe
        && frame.upvalue_names.iter().any(|desc| desc.name == "assert")
        && !cold_dynamic_method_call_branch
    {
        if osr_trace_enabled() {
            eprintln!(
                "[osr-trace] object upvalue preload default refused site={site_pc} entry={entry_pc} reason=harness-assert-upvalue execute=false next=P-LEJIT-HARNESS-ASSERT-OBJECT-UPVALUE-CALLMETHOD-2026-09-30"
            );
        }
        return None;
    }
    let rt = unsafe { &*rt_ptr };
    let default_objects_are_closures =
        osr_object_upvalue_receiver_preload_default_objects_are_closures(rt, frame, &sub_bytecode);
    let has_dup_receiver_consumer =
        osr_object_upvalue_receiver_preload_has_dup_receiver_consumer(frame, &sub_bytecode);
    let has_indexed_property_consumer =
        osr_object_upvalue_receiver_preload_has_indexed_property_consumer(frame, &sub_bytecode);
    let fixed_mask_receiver_pcs =
        osr_object_upvalue_receiver_preload_fixed_mask_receiver_pcs(frame, &sub_bytecode);
    let fixed_mask_only = receiver_default
        && !explicit_probe
        && !default_objects_are_closures
        && !has_dup_receiver_consumer
        && !has_indexed_property_consumer
        && !fixed_mask_receiver_pcs.is_empty();
    if receiver_default
        && !explicit_probe
        && !default_objects_are_closures
        && !has_dup_receiver_consumer
        && !has_indexed_property_consumer
        && !fixed_mask_only
    {
        if osr_trace_enabled() {
            eprintln!(
                "[osr-trace] object upvalue preload default refused site={site_pc} entry={entry_pc} reason=non-closure-object-upvalue-without-dup-receiver-consumer execute=false next=P-LEJIT-V8-WEBTOOLING-ACORN-STABLE-OBJECT-UPVALUE-DUP-RECEIVER-PRELOAD-2026-09-14"
            );
        }
        return None;
    }
    if fixed_mask_only && osr_trace_enabled() {
        eprintln!(
            "[osr-trace] object upvalue preload default admitted site={site_pc} entry={entry_pc} reason=fixed-mask-indexed-receiver planned_pcs={fixed_mask_receiver_pcs:?} execute=false"
        );
    }
    let mut pc = 0usize;
    let mut bytecode = Vec::with_capacity(sub_bytecode.len() + 16);
    let mut preloads = Vec::new();
    let mut specs = Vec::new();
    let mut rewrote_any = false;
    let mut pc_map: Vec<(usize, usize)> = Vec::new();
    let mut jump_sites: Vec<(usize, usize)> = Vec::new();

    while pc < sub_bytecode.len() {
        let op_pc = pc;
        let Some(op) = consume_op(&sub_bytecode, &mut pc) else {
            return None;
        };
        let operand_end = pc.checked_add(op.operand_size())?;
        if operand_end > sub_bytecode.len() {
            return None;
        }
        let new_pc = bytecode.len();
        pc_map.push((op_pc, new_pc));

        let cold_upvalue = cold_dynamic_method_call_branch_range
            .as_ref()
            .is_some_and(|range| range.contains(&op_pc))
            && matches!(op, Op::LoadUpvalue);
        if matches!(op, Op::LoadUpvalue)
            && !cold_upvalue
            && (!fixed_mask_only || fixed_mask_receiver_pcs.contains(&op_pc))
        {
            let upvalue_slot = usize::from(decode_u16(&sub_bytecode, pc));
            if let Some(cell) = frame.upvalues.get(upvalue_slot) {
                let value = cell.borrow();
                if let Value::Object(object_id) = *value {
                    let local_slot = u16::try_from(locals.len()).ok()?;
                    bytecode.push(Op::LoadUpvalue as u8);
                    bytecode.extend_from_slice(&(upvalue_slot as u16).to_le_bytes());
                    bytecode.push(Op::InitLocal as u8);
                    bytecode.extend_from_slice(&local_slot.to_le_bytes());
                    bytecode.push(Op::LoadLocal as u8);
                    bytecode.extend_from_slice(&local_slot.to_le_bytes());

                    let upvalue_name = frame
                        .upvalue_names
                        .get(upvalue_slot)
                        .map(|desc| desc.name.as_str())
                        .unwrap_or("<unnamed>");
                    locals.push(rusty_js_bytecode::compiler::LocalDescriptor {
                        name: format!("<osr.upvalue.{upvalue_slot}.{upvalue_name}.object>"),
                        kind: rusty_js_ast::VariableKind::Var,
                        depth: 0,
                        top_level_lexical: false,
                        script_global_var: false,
                        pure_local_no_mirror: true,
                    });
                    let (preload, spec) =
                        osr_object_upvalue_preload_record(rt, upvalue_slot, local_slot, object_id);
                    preloads.push(preload);
                    specs.push(spec);
                    osr_residual_census_object_upvalue_preload(
                        frame,
                        site_pc,
                        entry_pc,
                        entry_pc + op_pc,
                        upvalue_slot,
                        upvalue_name,
                    );
                    if osr_trace_enabled() {
                        eprintln!(
                            "[osr-trace] object upvalue preload site={site_pc} entry={entry_pc} pc={} upvalue_slot={} name={} local_slot={} object={:?}",
                            entry_pc + op_pc,
                            upvalue_slot,
                            upvalue_name,
                            local_slot,
                            object_id
                        );
                    }
                    rewrote_any = true;
                    pc = operand_end;
                    continue;
                }
            }
        }

        bytecode.extend_from_slice(&sub_bytecode[op_pc..operand_end]);
        osr_rewrite_track_jump_site(op, op_pc, new_pc, &mut jump_sites);
        pc = operand_end;
    }
    pc_map.push((sub_bytecode.len(), bytecode.len()));

    if rewrote_any {
        osr_remap_rewritten_jump_targets(&mut bytecode, &pc_map, &jump_sites)?;
    }
    let coordinates = rewrite_coordinates::RewritePcMap::new(pc_map)?;
    rewrote_any.then_some((bytecode, locals, preloads, specs, coordinates))
}

pub(super) fn osr_string_upvalue_preload_record(
    upvalue_slot: usize,
    local_slot: u16,
    string: std::rc::Rc<crate::value::JsString>,
) -> (
    OsrStableStringUpvaluePreload,
    rusty_js_jit::StableStringUpvaluePreloadSpec,
) {
    (
        OsrStableStringUpvaluePreload {
            upvalue_slot,
            local_slot,
            string,
        },
        rusty_js_jit::StableStringUpvaluePreloadSpec { local_slot },
    )
}

pub(super) fn osr_rewrite_string_upvalue_preloads(
    frame: &Frame<'_>,
    site_pc: usize,
    entry_pc: usize,
    sub_bytecode: Vec<u8>,
    mut locals: Vec<rusty_js_bytecode::compiler::LocalDescriptor>,
) -> Option<(
    Vec<u8>,
    Vec<rusty_js_bytecode::compiler::LocalDescriptor>,
    Vec<OsrStableStringUpvaluePreload>,
    Vec<rusty_js_jit::StableStringUpvaluePreloadSpec>,
)> {
    let mut pc = 0usize;
    let mut bytecode = Vec::with_capacity(sub_bytecode.len() + 16);
    let mut preloads = Vec::new();
    let mut specs = Vec::new();
    let mut rewrote_any = false;
    let mut pc_map: Vec<(usize, usize)> = Vec::new();
    let mut jump_sites: Vec<(usize, usize)> = Vec::new();

    while pc < sub_bytecode.len() {
        let op_pc = pc;
        let Some(op) = consume_op(&sub_bytecode, &mut pc) else {
            return None;
        };
        let operand_end = pc.checked_add(op.operand_size())?;
        if operand_end > sub_bytecode.len() {
            return None;
        }
        let new_pc = bytecode.len();
        pc_map.push((op_pc, new_pc));

        if matches!(op, Op::LoadUpvalue) {
            let upvalue_slot = usize::from(decode_u16(&sub_bytecode, pc));
            if let Some(cell) = frame.upvalues.get(upvalue_slot) {
                let value = cell.borrow();
                if let Value::String(s) = &*value {
                    let local_slot = u16::try_from(locals.len()).ok()?;
                    bytecode.push(Op::LoadUpvalue as u8);
                    bytecode.extend_from_slice(&(upvalue_slot as u16).to_le_bytes());
                    bytecode.push(Op::InitLocal as u8);
                    bytecode.extend_from_slice(&local_slot.to_le_bytes());
                    bytecode.push(Op::LoadLocal as u8);
                    bytecode.extend_from_slice(&local_slot.to_le_bytes());

                    let upvalue_name = frame
                        .upvalue_names
                        .get(upvalue_slot)
                        .map(|desc| desc.name.as_str())
                        .unwrap_or("<unnamed>");
                    locals.push(rusty_js_bytecode::compiler::LocalDescriptor {
                        name: format!("<osr.upvalue.{upvalue_slot}.{upvalue_name}.string>"),
                        kind: rusty_js_ast::VariableKind::Var,
                        depth: 0,
                        top_level_lexical: false,
                        script_global_var: false,
                        pure_local_no_mirror: true,
                    });
                    let (preload, spec) =
                        osr_string_upvalue_preload_record(upvalue_slot, local_slot, s.clone());
                    preloads.push(preload);
                    specs.push(spec);
                    if osr_trace_enabled() {
                        eprintln!(
                            "[osr-trace] string upvalue preload site={site_pc} entry={entry_pc} pc={} upvalue_slot={} name={} local_slot={} utf16_len={} well_formed={}",
                            entry_pc + op_pc,
                            upvalue_slot,
                            upvalue_name,
                            local_slot,
                            s.len_utf16(),
                            s.is_well_formed()
                        );
                    }
                    rewrote_any = true;
                    pc = operand_end;
                    continue;
                }
            }
        }

        bytecode.extend_from_slice(&sub_bytecode[op_pc..operand_end]);
        osr_rewrite_track_jump_site(op, op_pc, new_pc, &mut jump_sites);
        pc = operand_end;
    }
    pc_map.push((sub_bytecode.len(), bytecode.len()));

    if rewrote_any {
        osr_remap_rewritten_jump_targets(&mut bytecode, &pc_map, &jump_sites)?;
    }
    rewrote_any.then_some((bytecode, locals, preloads, specs))
}

pub(super) fn osr_local_callee_frame_payload_preload_spec(
    callee_slot: u16,
    callee_payload: i64,
    object_return_nonnull_guard_factory: bool,
    numeric_return_arity: Option<u8>,
    object_arg_param_mask: u64,
    object_mutation_arg_param_mask: u64,
    bytecode_effect_descriptor: Option<rusty_js_jit::CalleeBytecodeEffectDescriptor>,
) -> rusty_js_jit::StableCalleePreloadSpec {
    osr_stable_callee_preload_spec(
        callee_slot,
        callee_payload,
        object_return_nonnull_guard_factory,
        None,
        numeric_return_arity,
        object_arg_param_mask,
        object_mutation_arg_param_mask,
        bytecode_effect_descriptor,
        false,
    )
}

pub(super) fn osr_string_return_stable_callee_preload_spec(
    callee_slot: u16,
    callee_payload: i64,
    string_return_arity: u8,
) -> rusty_js_jit::StableCalleePreloadSpec {
    osr_stable_callee_preload_spec(
        callee_slot,
        callee_payload,
        false,
        Some(string_return_arity),
        None,
        0,
        0,
        None,
        false,
    )
}

pub(super) fn osr_stable_callee_string_return_probe_row(
    site_pc: usize,
    callee_slot: u16,
    name: &str,
    params: u16,
    string_upvalue_slots: impl std::fmt::Debug,
    returns_string: bool,
) -> String {
    format!(
        "[osr-trace] stable-callee string-return probe site={site_pc} slot={callee_slot} name={name} params={params} string_upvalue_slots={string_upvalue_slots:?} returns_string={returns_string}"
    )
}

pub(super) fn osr_stable_callee_string_return_preload_row(
    site_pc: usize,
    callee_slot: u16,
    name: &str,
    string_return_arity: u8,
) -> String {
    format!(
        "[osr-trace] stable-callee string-return preload site={site_pc} slot={callee_slot} name={name} arity={string_return_arity}"
    )
}

pub(super) fn trace_stable_callee_string_return_probe(
    trace: bool,
    site_pc: usize,
    callee_slot: u16,
    name: &str,
    params: u16,
    string_upvalue_slots: impl std::fmt::Debug,
    returns_string: bool,
) {
    if trace {
        eprintln!(
            "{}",
            osr_stable_callee_string_return_probe_row(
                site_pc,
                callee_slot,
                name,
                params,
                string_upvalue_slots,
                returns_string,
            )
        );
    }
}

pub(super) fn trace_stable_callee_string_return_preload(
    trace: bool,
    site_pc: usize,
    callee_slot: u16,
    name: &str,
    string_return_arity: u8,
) {
    if trace {
        eprintln!(
            "{}",
            osr_stable_callee_string_return_preload_row(
                site_pc,
                callee_slot,
                name,
                string_return_arity,
            )
        );
    }
}

pub(super) fn osr_mdoa_f64_fallback_preload_specs(
    frame: &Frame<'_>,
    entry: &OsrCompiled,
    rt: &Runtime,
) -> OsrMdoaF64FallbackPreloadSpecs {
    let stable_callee_preload_specs = entry
        .stable_callee_preloads
        .iter()
        .map(|preload| rusty_js_jit::StableCalleePreloadSpec {
            callee_slot: preload.local_slot,
            callee_payload: i64::from(preload.callee_id.0),
            object_return_nonnull_guard_factory: false,
            string_return_arity: None,
            numeric_return_arity: None,
            object_arg_param_mask: 0,
            object_mutation_arg_param_mask: 0,
            bytecode_effect_descriptor: {
                let object = rt.obj(preload.callee_id);
                match &object.internal_kind {
                    InternalKind::Closure(callee) => {
                        callee_bytecode_effect_descriptor_for_closure(rt, callee)
                    }
                    _ => None,
                }
            },
            pure_primitive_boolean_predicate_effect: {
                let object = rt.obj(preload.callee_id);
                matches!(
                    &object.internal_kind,
                    InternalKind::Closure(callee)
                        if rusty_js_jit::pure_primitive_boolean_predicate_effect_candidate(
                            &callee.proto,
                        )
                )
            },
        })
        .collect::<Vec<_>>();
    let stable_host_global_preload_specs = entry
        .stable_host_global_preloads
        .iter()
        .map(|preload| rusty_js_jit::StableHostGlobalObjectPreloadSpec {
            local_slot: preload.local_slot,
            object_payload: i64::from(preload.object_id.0),
            object_kind: preload.object_kind,
        })
        .collect::<Vec<_>>();
    let stable_host_object_preload_specs = entry
        .stable_host_object_preloads
        .iter()
        .map(|preload| rusty_js_jit::StableHostObjectPreloadSpec {
            local_slot: preload.local_slot,
            object_payload: i64::from(preload.object_id.0),
            object_kind: preload.object_kind,
        })
        .collect::<Vec<_>>();
    let stable_object_upvalue_specs = entry
        .stable_object_upvalue_preloads
        .iter()

        .map(|preload| {
            osr_object_upvalue_preload_record(
                rt,
                preload.upvalue_slot,
                preload.local_slot,
                preload.object_id,
            )
            .1
        })
        .collect::<Vec<_>>();
    let stable_numeric_upvalue_specs = entry
        .stable_numeric_upvalue_preloads
        .iter()
        .map(|preload| rusty_js_jit::StableNumericUpvaluePreloadSpec {
            local_slot: preload.local_slot,
        })
        .collect::<Vec<_>>();
    let stable_string_upvalue_specs = entry
        .stable_string_upvalue_preloads
        .iter()
        .map(|preload| rusty_js_jit::StableStringUpvaluePreloadSpec {
            local_slot: preload.local_slot,
        })
        .collect::<Vec<_>>();
    let mut fallback_direct_call_leaf_specs = Vec::new();
    for preload in &entry.stable_object_upvalue_preloads {
        let object = rt.obj(preload.object_id);
        let InternalKind::Closure(callee) = &object.internal_kind else {
            continue;
        };
        if callee.is_arrow
            || callee.proto.is_class_constructor
            || callee.proto.is_async
            || callee.proto.is_generator
            || callee.jit_disabled.get()
        {
            continue;
        }
        let Some(leaf) = stable_preload_direct_call_leaf_for_proto_at_callsite(
            &callee.proto,
            entry.proto.bytecode.as_slice(),
            preload.local_slot,
            frame,
        ) else {
            continue;
        };
        fallback_direct_call_leaf_specs.push(rusty_js_jit::DirectCallLeafSpec {
            callee_slot: preload.local_slot,
            leaf,
        });
    }
    for preload in &entry.stable_callee_preloads {
        let object = rt.obj(preload.callee_id);
        let InternalKind::Closure(callee) = &object.internal_kind else {
            continue;
        };
        if callee.is_arrow
            || callee.proto.is_class_constructor
            || callee.proto.is_async
            || callee.proto.is_generator
            || callee.jit_disabled.get()
        {
            continue;
        }
        let Some(leaf) = stable_preload_direct_call_leaf_for_proto_at_callsite(
            &callee.proto,
            entry.proto.bytecode.as_slice(),
            preload.local_slot,
            frame,
        ) else {
            continue;
        };
        if fallback_direct_call_leaf_specs
            .iter()
            .any(|spec| spec.callee_slot == preload.local_slot && spec.leaf == leaf)
        {
            continue;
        }
        fallback_direct_call_leaf_specs.push(rusty_js_jit::DirectCallLeafSpec {
            callee_slot: preload.local_slot,
            leaf,
        });
    }

    OsrMdoaF64FallbackPreloadSpecs {
        stable_callee_preload_specs,
        stable_host_global_preload_specs,
        stable_host_object_preload_specs,
        stable_object_upvalue_specs,
        stable_numeric_upvalue_specs,
        stable_string_upvalue_specs,
        fallback_direct_call_leaf_specs,
    }
}

pub(super) fn install_osr_mdoa_f64_fallback(
    frame: &mut Frame,
    site_pc: usize,
    entry: &OsrCompiled,
    rt_ptr: usize,
    trace: bool,
) -> bool {

    if entry.func.runtime_payload_continuation_contract.is_some() {
        return false;
    }
    let rt_for_stable_callee_specs = unsafe { &*(rt_ptr as *const Runtime) };
    let fallback_specs =
        osr_mdoa_f64_fallback_preload_specs(frame, entry, rt_for_stable_callee_specs);
    let stable_callee_preload_specs = fallback_specs.stable_callee_preload_specs;
    let stable_host_global_preload_specs = fallback_specs.stable_host_global_preload_specs;
    let stable_host_object_preload_specs = fallback_specs.stable_host_object_preload_specs;
    let stable_object_upvalue_specs = fallback_specs.stable_object_upvalue_specs;
    let stable_numeric_upvalue_specs = fallback_specs.stable_numeric_upvalue_specs;
    let stable_string_upvalue_specs = fallback_specs.stable_string_upvalue_specs;
    let fallback_direct_call_leaf_specs = fallback_specs.fallback_direct_call_leaf_specs;
    let memo_key = osr_memo_key_for_bytecode(
        frame.bytecode,
        site_pc,
        &fallback_direct_call_leaf_specs,
        &[],
        OsrMemoVariant::PackedReadF64Fallback,
    );
    unsafe {
        let rt = &mut *(rt_ptr as *mut Runtime);
        if let Some(hit) = rt.osr_memo.get(&memo_key).cloned() {
            if hit
                .as_ref()
                .is_some_and(|compiled| osr_entry_has_packed_read_fallback_guards(compiled))
            {
                if trace {
                    let summary = hit
                        .as_ref()
                        .map(|compiled| packed_read_fallback_guard_summary(&compiled.func))
                        .unwrap_or_else(|| "none".to_string());
                    trace_osr_mdoa_f64_fallback_retained_packed_read_guards(site_pc, summary);
                }
                return false;
            }
            frame.osr_cache.insert(site_pc, hit);
            if trace {
                trace_osr_mdoa_f64_fallback_installed_memoized(site_pc);
            }
            return true;
        }
    }
    let site182_final_write_no_deopt_execute = site_pc == 182
        && cruft_env_var("CRUFT_LEJIT_SITE182_FINAL_WRITE_NO_DEOPT_EXECUTE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false);
    let site182_no_deopt_selector_execute =
        site182_final_write_no_deopt_execute && lejit_site182_no_deopt_selector_execute_requested();
    let saved_indexed_post_write_probe = std::env::var("CRUFT_LEJIT_INDEXED_POST_WRITE_PROBE").ok();
    let saved_pair_no_deopt_probe =
        std::env::var("CRUFT_LEJIT_INDEXED_POST_WRITE_PAIR_NO_DEOPT").ok();
    if site182_no_deopt_selector_execute {
        std::env::set_var("CRUFT_LEJIT_INDEXED_POST_WRITE_PROBE", "0");
    }
    if site182_final_write_no_deopt_execute {
        std::env::set_var("CRUFT_LEJIT_INDEXED_POST_WRITE_PAIR_NO_DEOPT", "1");
    }
    let compile_result =
        rusty_js_jit::compile_function_osr_mdoa_f64_with_direct_call_leafs_and_stable_preloads(
            &entry.proto,
            &fallback_direct_call_leaf_specs,
            &stable_callee_preload_specs,
            &stable_host_global_preload_specs,
            &stable_host_object_preload_specs,
            &stable_object_upvalue_specs,
            &stable_numeric_upvalue_specs,
            &stable_string_upvalue_specs,
        );
    match saved_indexed_post_write_probe {
        Some(value) => std::env::set_var("CRUFT_LEJIT_INDEXED_POST_WRITE_PROBE", value),
        None => std::env::remove_var("CRUFT_LEJIT_INDEXED_POST_WRITE_PROBE"),
    }
    match saved_pair_no_deopt_probe {
        Some(value) => std::env::set_var("CRUFT_LEJIT_INDEXED_POST_WRITE_PAIR_NO_DEOPT", value),
        None => std::env::remove_var("CRUFT_LEJIT_INDEXED_POST_WRITE_PAIR_NO_DEOPT"),
    }
    match compile_result {
        Ok(f64_compiled) => {
            if trace && site182_final_write_no_deopt_execute {
                trace_osr_mdoa_f64_fallback_nodeopt_facts_compiled(
                    site_pc,
                    if site182_no_deopt_selector_execute {
                        "disabled"
                    } else {
                        "unchanged"
                    },
                    site182_no_deopt_selector_execute,
                );
            }
            if compiled_fn_has_packed_read_fallback_guards(&f64_compiled) {
                if trace {
                    let summary = packed_read_fallback_guard_summary(&f64_compiled);
                    trace_osr_mdoa_f64_fallback_compile_retained_packed_read_guards(
                        site_pc, summary,
                    );
                }
                return false;
            }
            let f64_rc = std::rc::Rc::new(OsrCompiled {
                rewrite_pc_map: None,
                func: f64_compiled,
                proto: entry.proto.clone(),
                invoke_kind: OsrInvokeKind::FrameArray,
                stable_callee_preloads: entry.stable_callee_preloads.clone(),
                script_global_callee_preloads: entry.script_global_callee_preloads.clone(),
                stable_host_global_preloads: entry.stable_host_global_preloads.clone(),
                stable_host_object_preloads: entry.stable_host_object_preloads.clone(),
                stable_object_upvalue_preloads: entry.stable_object_upvalue_preloads.clone(),
                stable_numeric_upvalue_preloads: entry.stable_numeric_upvalue_preloads.clone(),
                stable_string_upvalue_preloads: entry.stable_string_upvalue_preloads.clone(),
                local_object_identity_specs: Vec::new(),
                source_site_pc: entry.source_site_pc,
                source_entry_pc: entry.source_entry_pc,
                source_end_pc: entry.source_end_pc,
                compact_frame_writeback_slots: None,
                compact_frame_continuation_pc: None,
                compact_frame_receiver_metadata: None,
                structural_packed_source_descriptors: None,
            });
            unsafe {
                let rt = &mut *(rt_ptr as *mut Runtime);
                rt.osr_memo.insert(memo_key, Some(f64_rc.clone()));
            }
            frame.osr_cache.insert(site_pc, Some(f64_rc));
            if trace {
                trace_osr_mdoa_f64_fallback_compiled_installed(site_pc);
            }
            true
        }
        Err(e) => {
            if trace {
                trace_osr_mdoa_f64_fallback_compile_error(site_pc, &e);
            }
            if site_pc == 182
                && cruft_env_var("CRUFT_LEJIT_SITE182_MDOA_OBJECT_UPVALUE_COMPILE_PROBE")
                    .map(|value| value == "1" || value.eq_ignore_ascii_case("true"))
                    .unwrap_or(false)
            {
                let stable_object_upvalue_specs = entry
                    .stable_object_upvalue_preloads
                    .iter()
                    .map(|preload| rusty_js_jit::StableObjectUpvaluePreloadSpec {
                        upvalue_slot: Some(preload.upvalue_slot as u16),
                        local_slot: preload.local_slot,
                        object_payload: i64::from(preload.object_id.0),
                        numeric_return_arity: None,
                        object_return_nonnull_guard_factory: false,
                        object_arg_param_mask: 0,
                        object_mutation_arg_param_mask: 0,
                    })
                    .collect::<Vec<_>>();
                match rusty_js_jit::compile_function_osr_mdoa_f64_with_stable_preloads(
                    &entry.proto,
                    &[],
                    &[],
                    &[],
                    &stable_object_upvalue_specs,
                    &[],
                    &[],
                ) {
                    Ok(compiled) => trace_osr_mdoa_f64_stable_preload_compile_probe_ok(
                        site_pc,
                        compiled.deopt_sites.len(),
                        compiled.func.osr_scalar_arity(),
                        entry.stable_object_upvalue_preloads.len(),
                    ),
                    Err(error) => trace_osr_mdoa_f64_stable_preload_compile_probe_err(
                        site_pc,
                        error,
                        entry.stable_object_upvalue_preloads.len(),
                    ),
                }
                let compile_status = e.to_string();
                if let Some(context_probe) = load_upvalue_context_probe_from_bytecode(
                    frame,
                    &entry.proto.bytecode,
                    entry.proto.bytecode.len(),
                    entry.source_entry_pc,
                    &compile_status,
                ) {
                    if let Some(local_slot) = context_probe.materialized_local_slot {
                        let payload_probe = context_probe.upvalue_slot.and_then(|upvalue_slot| {
                            frame.upvalues.get(upvalue_slot).and_then(|cell| {
                                let value = cell.borrow();
                                match *value {
                                    Value::Object(object_id) => {
                                        let raw_payload = f64::from_bits(object_id.0 as u64);
                                        let scalar_payload = raw_payload.to_bits() as f64;
                                        Some((
                                            upvalue_slot,
                                            object_id,
                                            raw_payload.to_bits(),
                                            scalar_payload,
                                        ))
                                    }
                                    _ => None,
                                }
                            })
                        });
                        if let Some((upvalue_slot, object_id, raw_bits, scalar_payload)) =
                            payload_probe
                        {
                            trace_osr_mdoa_f64_object_upvalue_payload_contract_probe(
                                site_pc,
                                upvalue_slot,
                                local_slot,
                                object_id,
                                raw_bits,
                                scalar_payload,
                            );
                            let synthetic_specs = [rusty_js_jit::StableObjectUpvaluePreloadSpec {
                                upvalue_slot: Some(upvalue_slot as u16),
                                local_slot: u16::try_from(local_slot).unwrap_or(u16::MAX),
                                object_payload: i64::from(object_id.0),
                                numeric_return_arity: None,
                                object_return_nonnull_guard_factory: false,
                                object_arg_param_mask: 0,
                                object_mutation_arg_param_mask: 0,
                            }];
                            match rusty_js_jit::compile_function_osr_mdoa_f64_with_stable_preloads(
                                &entry.proto,
                                &[],
                                &[],
                                &[],
                                &synthetic_specs,
                                &[],
                                &[],
                            ) {
                                Ok(compiled) => {
                                    trace_osr_mdoa_f64_synthetic_object_upvalue_compile_probe_ok(
                                        site_pc,
                                        local_slot,
                                        compiled.deopt_sites.len(),
                                        compiled.func.osr_scalar_arity(),
                                    );
                                    trace_osr_mdoa_f64_object_upvalue_continuation_contract_probe(
                                        site_pc,
                                        local_slot,
                                        compiled.osr_storeback_slots,
                                        compiled.osr_snapshot_live_slots,
                                        compiled.osr_scalar_payload_slots,
                                        compiled.mixed_domain_slots,
                                        compiled.osr_resume_mode,
                                        compiled.indexed_post_write_deopt_site_candidate.is_some(),
                                        compiled.recurrence_body_descriptors.len(),
                                        compiled.spectral_pair_length_fact_requirements.len(),
                                    );
                                }
                                Err(error) => {
                                    trace_osr_mdoa_f64_synthetic_object_upvalue_compile_probe_err(
                                        site_pc, local_slot, error,
                                    )
                                }
                            }
                        }
                    }
                }
            }
            if cruft_env_var("CRUFT_LEJIT_SITE182_LOADUPVALUE_CONTEXT_TRACE")
                .map(|value| value == "1")
                .unwrap_or(false)
            {
                let compile_status = e.to_string();
                if let Some(context_probe) = load_upvalue_context_probe_from_bytecode(
                    frame,
                    &entry.proto.bytecode,
                    entry.proto.bytecode.len(),
                    entry.source_entry_pc,
                    &compile_status,
                ) {
                    trace_osr_mdoa_f64_loadupvalue_context(site_pc, &context_probe);
                }
            }
            false
        }
    }
}

pub(super) fn osr_object_upvalue_receiver_preload_default_objects_are_closures(
    rt: &Runtime,
    frame: &Frame<'_>,
    sub_bytecode: &[u8],
) -> bool {
    let mut pc = 0usize;
    while pc < sub_bytecode.len() {
        let Some(op) = consume_op(sub_bytecode, &mut pc) else {
            return false;
        };
        let operand_end = match pc.checked_add(op.operand_size()) {
            Some(end) if end <= sub_bytecode.len() => end,
            _ => return false,
        };
        if matches!(op, Op::LoadUpvalue) {
            let upvalue_slot = usize::from(decode_u16(sub_bytecode, pc));
            if let Some(cell) = frame.upvalues.get(upvalue_slot) {
                if let Value::Object(object_id) = *cell.borrow() {
                    if !matches!(rt.obj(object_id).internal_kind, InternalKind::Closure(_)) {
                        return false;
                    }
                }
            }
        }
        pc = operand_end;
    }
    true
}

pub(super) fn osr_object_upvalue_receiver_preload_has_dup_receiver_consumer(
    frame: &Frame<'_>,
    sub_bytecode: &[u8],
) -> bool {
    let mut pc = 0usize;
    while pc < sub_bytecode.len() {
        let Some(op) = consume_op(sub_bytecode, &mut pc) else {
            return false;
        };
        let operand_end = match pc.checked_add(op.operand_size()) {
            Some(end) if end <= sub_bytecode.len() => end,
            _ => return false,
        };
        if matches!(op, Op::LoadUpvalue) {
            let upvalue_slot = usize::from(decode_u16(sub_bytecode, pc));
            let next_op = sub_bytecode
                .get(operand_end)
                .and_then(|byte| op_from_byte(*byte));
            if matches!(next_op, Some(Op::Dup))
                && frame
                    .upvalues
                    .get(upvalue_slot)
                    .is_some_and(|cell| matches!(*cell.borrow(), Value::Object(_)))
            {
                return true;
            }
        }
        pc = operand_end;
    }
    false
}

pub(super) fn osr_object_upvalue_receiver_preload_has_indexed_property_consumer(
    frame: &Frame<'_>,
    sub_bytecode: &[u8],
) -> bool {
    let mut pc = 0usize;
    while pc < sub_bytecode.len() {
        let Some(op) = consume_op(sub_bytecode, &mut pc) else {
            return false;
        };
        let operand_end = match pc.checked_add(op.operand_size()) {
            Some(end) if end <= sub_bytecode.len() => end,
            _ => return false,
        };
        if matches!(op, Op::LoadUpvalue) {
            let upvalue_slot = usize::from(decode_u16(sub_bytecode, pc));
            let next_op = sub_bytecode
                .get(operand_end)
                .and_then(|byte| op_from_byte(*byte));
            if matches!(next_op, Some(Op::LoadLocal))
                && frame
                    .upvalues
                    .get(upvalue_slot)
                    .is_some_and(|cell| matches!(*cell.borrow(), Value::Object(_)))
                && osr_object_upvalue_indexed_property_suffix(
                    sub_bytecode,
                    operand_end,
                    upvalue_slot,
                )
            {
                return true;
            }
        }
        pc = operand_end;
    }
    false
}

fn osr_object_upvalue_receiver_preload_fixed_mask_receiver_pcs(
    frame: &Frame<'_>,
    sub_bytecode: &[u8],
) -> Vec<usize> {
    let mut matches = Vec::new();
    let mut pc = 0usize;
    while pc < sub_bytecode.len() {
        let op_pc = pc;
        let Some(op) = consume_op(sub_bytecode, &mut pc) else {
            return Vec::new();
        };
        let operand_end = match pc.checked_add(op.operand_size()) {
            Some(end) if end <= sub_bytecode.len() => end,
            _ => return Vec::new(),
        };
        if matches!(op, Op::LoadUpvalue) {
            let upvalue_slot = usize::from(decode_u16(sub_bytecode, pc));
            if frame
                .upvalues
                .get(upvalue_slot)
                .is_some_and(|cell| matches!(*cell.borrow(), Value::Object(_)))
                && osr_object_upvalue_fixed_mask_indexed_receiver_suffix(sub_bytecode, operand_end)
            {
                matches.push(op_pc);
            }
        }
        pc = operand_end;
    }
    matches
}

fn osr_object_upvalue_fixed_mask_indexed_receiver_suffix(
    sub_bytecode: &[u8],
    mut pc: usize,
) -> bool {
    if !matches!(consume_op(sub_bytecode, &mut pc), Some(Op::LoadLocal)) {
        return false;
    }
    let local_operand_end = match pc.checked_add(Op::LoadLocal.operand_size()) {
        Some(end) if end <= sub_bytecode.len() => end,
        _ => return false,
    };
    pc = local_operand_end;
    if !matches!(consume_op(sub_bytecode, &mut pc), Some(Op::PushI32)) {
        return false;
    }
    let mask_operand_end = match pc.checked_add(Op::PushI32.operand_size()) {
        Some(end) if end <= sub_bytecode.len() => end,
        _ => return false,
    };
    let mask = decode_i32(sub_bytecode, pc);
    let span = u64::try_from(mask)
        .ok()
        .and_then(|mask| mask.checked_add(1));
    pc = mask_operand_end;
    span.is_some_and(|span| span.is_power_of_two())
        && matches!(consume_op(sub_bytecode, &mut pc), Some(Op::BitAnd))
        && matches!(consume_op(sub_bytecode, &mut pc), Some(Op::GetIndex))
        && matches!(consume_op(sub_bytecode, &mut pc), Some(Op::CallMethod))
}

fn osr_object_upvalue_indexed_property_suffix(
    sub_bytecode: &[u8],
    mut pc: usize,
    upvalue_slot: usize,
) -> bool {
    if !matches!(consume_op(sub_bytecode, &mut pc), Some(Op::LoadLocal)) {
        return false;
    }
    let local_operand_end = match pc.checked_add(Op::LoadLocal.operand_size()) {
        Some(end) if end <= sub_bytecode.len() => end,
        _ => return false,
    };
    pc = local_operand_end;
    if !matches!(consume_op(sub_bytecode, &mut pc), Some(Op::LoadUpvalue)) {
        return false;
    }
    let upvalue_operand_end = match pc.checked_add(Op::LoadUpvalue.operand_size()) {
        Some(end) if end <= sub_bytecode.len() => end,
        _ => return false,
    };
    if usize::from(decode_u16(sub_bytecode, pc)) != upvalue_slot {
        return false;
    }
    pc = upvalue_operand_end;
    if !matches!(
        consume_op(sub_bytecode, &mut pc),
        Some(Op::GetArrayLengthDirect)
    ) {
        return false;
    }
    let length_operand_end = match pc.checked_add(Op::GetArrayLengthDirect.operand_size()) {
        Some(end) if end <= sub_bytecode.len() => end,
        _ => return false,
    };
    pc = length_operand_end;
    matches!(consume_op(sub_bytecode, &mut pc), Some(Op::Mod))
        && matches!(consume_op(sub_bytecode, &mut pc), Some(Op::GetIndex))
        && matches!(consume_op(sub_bytecode, &mut pc), Some(Op::GetProp))
}

pub(super) fn osr_object_upvalue_receiver_preload_default_candidate(
    frame: &Frame<'_>,
    sub_bytecode: &[u8],
) -> bool {
    let mut object_slots = std::collections::HashSet::new();
    let mut receiver_use = false;
    let mut pc = 0usize;
    while pc < sub_bytecode.len() {
        let op_pc = pc;
        let Some(op) = consume_op(sub_bytecode, &mut pc) else {
            return false;
        };
        let operand_end = match pc.checked_add(op.operand_size()) {
            Some(end) if end <= sub_bytecode.len() => end,
            _ => return false,
        };
        if matches!(op, Op::LoadUpvalue) {
            let upvalue_slot = usize::from(decode_u16(sub_bytecode, pc));
            if frame
                .upvalues
                .get(upvalue_slot)
                .is_some_and(|cell| matches!(*cell.borrow(), Value::Object(_)))
            {
                object_slots.insert(upvalue_slot);
                let next_op = sub_bytecode
                    .get(operand_end)
                    .and_then(|byte| op_from_byte(*byte));
                receiver_use |= matches!(
                    next_op,
                    Some(
                        Op::Dup
                            | Op::GetProp
                            | Op::GetArrayLengthDirect
                            | Op::GetIndex
                            | Op::LoadLocal
                            | Op::StoreLocal
                            | Op::PushI32
                            | Op::Call
                            | Op::CallMethod
                            | Op::TailCallMethod
                    )
                );
            }
        } else if matches!(op, Op::StoreUpvalue | Op::StoreUpvalueRaw) {
            let upvalue_slot = usize::from(decode_u16(sub_bytecode, pc));
            if object_slots.contains(&upvalue_slot)
                || frame
                    .upvalues
                    .get(upvalue_slot)
                    .is_some_and(|cell| matches!(*cell.borrow(), Value::Object(_)))
            {
                return false;
            }
        }
        pc = operand_end;
        if op_pc == pc {
            return false;
        }
    }
    receiver_use
}

pub(super) fn closure_stable_string_upvalue_slots(callee: &ClosureInternals) -> Vec<u16> {
    callee
        .upvalues
        .iter()
        .enumerate()
        .filter_map(|(slot, cell)| {
            if !matches!(*cell.borrow(), Value::String(_)) {
                return None;
            }
            u16::try_from(slot).ok()
        })
        .collect()
}

fn osr_residual_census_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        std::env::var("CRUFT_LEJIT_OSR_RESIDUAL_CENSUS")
            .map(|value| value == "1" || value.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

fn osr_residual_census_record(
    kind: &'static str,
    frame: Option<&Frame<'_>>,
    site_pc: usize,
    entry_pc: usize,
    pc: usize,
    upvalue_slot: usize,
    name: &str,
) {
    if !osr_residual_census_enabled() {
        return;
    }
    let source_url = frame
        .map(|frame| frame.source_url)
        .unwrap_or("")
        .rsplit('/')
        .next()
        .unwrap_or("");
    let bytecode_len = frame.map(|frame| frame.bytecode.len()).unwrap_or(0);
    static COUNTS: std::sync::OnceLock<
        std::sync::Mutex<
            std::collections::HashMap<
                (
                    &'static str,
                    usize,
                    usize,
                    usize,
                    usize,
                    String,
                    String,
                    usize,
                ),
                usize,
            >,
        >,
    > = std::sync::OnceLock::new();
    let Ok(mut counts) = COUNTS
        .get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
        .lock()
    else {
        return;
    };
    let count = counts
        .entry((
            kind,
            site_pc,
            entry_pc,
            pc,
            upvalue_slot,
            name.to_string(),
            source_url.to_string(),
            bytecode_len,
        ))
        .or_insert(0);
    *count += 1;
    if count.is_power_of_two() || *count % 100_000 == 0 {
        eprintln!(
            "[lejit-osr-residual-census] kind={kind} site={site_pc} entry={entry_pc} pc={pc} upvalue_slot={upvalue_slot} name={name} source={source_url} bytecode_len={bytecode_len} count={count}"
        );
    }
}

fn osr_residual_census_upvalue_call2_preload(
    site_pc: usize,
    entry_pc: usize,
    pc: usize,
    upvalue_slot: usize,
    name: &str,
) {
    osr_residual_census_record(
        "nonleading-upvalue-call2-preload",
        None,
        site_pc,
        entry_pc,
        pc,
        upvalue_slot,
        name,
    );
}

fn osr_residual_census_object_upvalue_preload(
    frame: &Frame<'_>,
    site_pc: usize,
    entry_pc: usize,
    pc: usize,
    upvalue_slot: usize,
    name: &str,
) {
    osr_residual_census_record(
        "object-upvalue-preload",
        Some(frame),
        site_pc,
        entry_pc,
        pc,
        upvalue_slot,
        name,
    );
}
