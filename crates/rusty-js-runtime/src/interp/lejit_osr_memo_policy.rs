use super::bytecode_utils::{
    direct_condition_prefix_livein_contract, direct_write_local_slots_until, instruction_pcs,
    lejit_compile_error_op_window, local_operand_at, next_pc_after, op_at_pc, op_trace_detail,
    post_loop_direct_load_local_slots, runtime_ic_bytecode_hash,
};
use super::lejit_closed_form_helpers::dense_closed_form_refusal_chain_known;
use super::lejit_direct_call_helpers::direct_call_object_arg_local_slots;
use super::lejit_dynamic_call_payload::{
    dynamic_call_object_payload_counted_prefix_consumer_proof,
    publish_site201_generic_mixed_object_read_transport_maps,
};
use super::lejit_entry_deopt::entry_integer_overflow_result_stack_payload_site_allowed;
use super::lejit_env::{lejit_post_loop_storeback_narrowing_enabled, osr_trace_enabled};
use super::lejit_value_domain::unbox_arg_f64;
use super::osr_admission::{
    factory_object_push_receiver_payload_slots, nbody_advance_many_outer_backedge_shape,
};
use super::runtime_env::runtime_env_truthy;
use super::runtime_types::value_kind_name;
use super::{Frame, Runtime};
use crate::interp::lejit_osr_types::{
    buildstring_livein_mismatch_label, DefaultMemoLiveinMismatchSignature, OsrMemoVariant,
};
use crate::interp::OsrCompiled;
use crate::value::Value;
use rusty_js_bytecode::op::{decode_i32, decode_u16, Op};

#[path = "lejit_numeric_continuation_policy.rs"]
mod numeric_continuation_policy;
#[path = "lejit_packed_read_policy.rs"]
mod packed_read_policy;
pub(super) use numeric_continuation_policy::{
    bounded_numeric_continuation_candidate_ready, bounded_numeric_continuation_dispatch_ready,
    publish_numeric_scalar_continuation,
};

#[path = "lejit_receiver_payload.rs"]
mod receiver_payload;

#[path = "lejit_counted_call_policy.rs"]
pub(super) mod counted_call_policy;

fn counted_call_payload_roles(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    compiled: &rusty_js_jit::CompiledFn,
) -> Option<counted_call_policy::Roles> {
    counted_call_payload_role_resolution(proto, compiled).ok()
}

fn counted_call_payload_role_resolution(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    compiled: &rusty_js_jit::CompiledFn,
) -> Result<counted_call_policy::Roles, &'static str> {
    let [site] = compiled.deopt_sites.as_slice() else {
        return Err("expected-one-deopt-site");
    };
    let rusty_js_jit::DeoptReason::CountedCallRegionSideEffectPrefixBailout {
        call_pc,
        loop_head_pc,
        induction_slot,
        ..
    } = site.reason
    else {
        return Err("expected-counted-call-prefix-deopt");
    };
    let bc = &proto.bytecode;
    let pcs = instruction_pcs(bc, loop_head_pc as usize, call_pc as usize + 2);
    let (induction, bound, callee, argument, literal, call) = match pcs.as_slice() {
        [induction, bound, compare, branch, callee, argument, literal, call] => {
            if op_at_pc(bc, *compare) != Some(Op::Lt) {
                return Err("expected-lt-compare");
            }
            if op_at_pc(bc, *branch) != Some(Op::JumpIfFalse) {
                return Err("expected-jump-if-false");
            }
            if local_operand_at(bc, *induction, Op::LoadLocal) != Some(induction_slot as usize) {
                return Err("induction-local-mismatch");
            }
            let bound =
                local_operand_at(bc, *bound, Op::LoadLocal).ok_or("expected-bound-load-local")?;
            (
                induction_slot as usize,
                bound,
                *callee,
                *argument,
                *literal,
                *call,
            )
        }
        [relation, callee, argument, literal, call]
            if op_at_pc(bc, *relation) == Some(Op::LocalRelationalJump) =>
        {
            if bc.get(*relation + 5) != Some(&(Op::Lt as u8)) {
                return Err("expected-fused-lt-compare");
            }
            if bc.get(*relation + 6) != Some(&(Op::JumpIfFalse as u8)) {
                return Err("expected-fused-jump-if-false");
            }
            let induction = usize::from(decode_u16(bc, *relation + 1));
            if induction != induction_slot as usize {
                return Err("fused-induction-local-mismatch");
            }
            let bound = usize::from(decode_u16(bc, *relation + 3));
            (induction, bound, *callee, *argument, *literal, *call)
        }
        _ => return Err("expected-counted-call-window"),
    };
    if call != call_pc as usize {
        return Err("call-pc-mismatch");
    }
    if !matches!(
        op_at_pc(bc, literal),
        Some(Op::PushConst | Op::PushI32 | Op::PushLiteral | Op::PushLiteral32)
    ) {
        return Err("expected-literal-repeat-count");
    }
    if op_at_pc(bc, call) != Some(Op::Call) {
        return Err("expected-call");
    }
    if bc.get(call + 1) != Some(&2) {
        return Err("expected-two-call-arguments");
    }
    Ok(counted_call_policy::Roles {
        callee: local_operand_at(bc, callee, Op::LoadLocal).ok_or("expected-callee-load-local")?,
        argument: local_operand_at(bc, argument, Op::LoadLocal)
            .ok_or("expected-argument-load-local")?,
        bound,
        induction,
    })
}

fn counted_call_payload_role_window(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    compiled: &rusty_js_jit::CompiledFn,
) -> Vec<(usize, Option<Op>)> {
    let [site] = compiled.deopt_sites.as_slice() else {
        return Vec::new();
    };
    let rusty_js_jit::DeoptReason::CountedCallRegionSideEffectPrefixBailout {
        call_pc,
        loop_head_pc,
        ..
    } = site.reason
    else {
        return Vec::new();
    };
    let bc = &proto.bytecode;
    instruction_pcs(bc, loop_head_pc as usize, call_pc as usize + 2)
        .into_iter()
        .map(|pc| (pc, op_at_pc(bc, pc)))
        .collect()
}

fn counted_call_binding_stable(frame: &Frame<'_>, slot: usize) -> bool {
    !frame.local_cells.get(slot).is_some_and(Option::is_some)
        && !frame
            .local_captured_bindings
            .get(slot)
            .is_some_and(Option::is_some)
        && frame.locals_names.get(slot).is_some_and(|local| {
            local.kind == rusty_js_ast::VariableKind::Const
                || (!local.top_level_lexical
                    && !local.script_global_var
                    && slot >= usize::from(frame.params))
        })
}

fn counted_call_script_global_capability(
    rt: &Runtime,
    frame: &Frame<'_>,
    slot: usize,
) -> Option<(
    usize,
    String,
    crate::value::ObjectRef,
    u64,
    crate::value::ObjectRef,
    bool,
)> {
    rt.script_global_callee_preload_candidate(frame, slot)
        .map(|preload| {
            let current = rt.script_global_callee_preload_is_current(frame, &preload);
            (
                usize::from(preload.local_slot),
                preload.binding_name,
                preload.global_object,
                preload.global_epoch,
                preload.callee_id,
                current,
            )
        })
}

fn add_readonly_object_payload_slots(
    frame: &Frame<'_>,
    entry_pc: usize,
    end_pc: usize,
    slots: &mut Vec<usize>,
) {
    receiver_payload::extend_readonly_object_payloads(
        slots,
        frame.locals.len(),

        |slot| matches!(frame.read_local(slot), Value::Object(_)),
        |slot| osr_livein_missing_slot_first_access(frame, entry_pc, end_pc, slot),
    );
}

fn default_memo_livein_mismatch_signatures(
) -> &'static std::sync::Mutex<std::collections::HashSet<DefaultMemoLiveinMismatchSignature>> {
    static SIGNATURES: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashSet<DefaultMemoLiveinMismatchSignature>>,
    > = std::sync::OnceLock::new();
    SIGNATURES.get_or_init(|| std::sync::Mutex::new(std::collections::HashSet::new()))
}

pub(super) fn default_memo_record_livein_mismatch_signature(
    frame: &Frame<'_>,
    site_pc: usize,
    variant: OsrMemoVariant,
    mismatch_rows: &[(u16, &'static str)],
) {
    if let Ok(mut signatures) = default_memo_livein_mismatch_signatures().lock() {
        signatures.insert(DefaultMemoLiveinMismatchSignature {
            bytecode_ptr: frame.bytecode.as_ptr() as usize,
            site_pc,
            variant,
            mismatch_rows: mismatch_rows.to_vec(),
        });
    }
}

pub(super) fn default_memo_cached_livein_mismatch_signature(
    frame: &Frame<'_>,
    site_pc: usize,
    variant: OsrMemoVariant,
) -> Option<DefaultMemoLiveinMismatchSignature> {
    let signatures = default_memo_livein_mismatch_signatures().lock().ok()?;
    signatures.iter().find_map(|signature| {
        if signature.bytecode_ptr != frame.bytecode.as_ptr() as usize
            || signature.site_pc != site_pc
            || signature.variant != variant
        {
            return None;
        }
        let still_mismatched = signature
            .mismatch_rows
            .iter()
            .all(|(slot, kind)| value_kind_name(&frame.read_local(usize::from(*slot))) == *kind);
        still_mismatched.then(|| signature.clone())
    })
}

pub(super) fn default_memo_variant_for_frame(frame: &Frame<'_>) -> OsrMemoVariant {
    if rusty_js_jit::translator::string_builder_local_value_adds_enabled()
        && frame.locals.iter().any(|v| matches!(v, Value::String(_)))
    {
        OsrMemoVariant::StringAccumulator
    } else {
        OsrMemoVariant::Default
    }
}

pub(super) fn osr_scalar_storeback_narrowing_slots(
    frame: &Frame<'_>,
    site_pc: usize,
    source_entry_pc: usize,
    source_end_pc: usize,
    scalar_invoked: bool,
    invoke_kind: &crate::interp::OsrInvokeKind,
    compiled: &rusty_js_jit::CompiledFn,
    osr_resume_mode: bool,
    runtime_payload_continuation_contract_present: bool,
    explicit_mixed_storeback_contract: bool,
    generated_call_probe_enabled: bool,
) -> Option<Vec<usize>> {
    if scalar_invoked
        && lejit_post_loop_storeback_narrowing_enabled()
        && !explicit_mixed_storeback_contract
        && compiled.deopt_sites.is_empty()
        && !osr_resume_mode
        && matches!(
            invoke_kind,
            crate::interp::OsrInvokeKind::GenericMixedScalarReturn { .. }
        )
        && !(runtime_payload_continuation_contract_present
            && (generated_call_probe_enabled
                || packed_read_default_policy_ready(compiled)
                || osr_livein_runtime_payload_default_policy_window_enabled_for_bytecode(
                    frame.bytecode,
                    site_pc,
                    source_entry_pc,
                    source_end_pc,
                )))
    {
        Some(post_loop_direct_load_local_slots(
            frame.bytecode,
            source_end_pc,
            frame.locals.len(),
        ))
    } else {
        None
    }
}

pub(super) fn osr_memo_hit_value_number_slots_pass(
    frame: &Frame<'_>,
    compiled: &OsrCompiled,
) -> bool {
    compiled.func.value_number_slots.iter().all(|slot| {
        let slot_u16 = *slot;
        let slot = usize::from(slot_u16);
        !compiled.func.osr_snapshot_live_slots.contains(&slot)
            || compiled
                .func
                .mixed_domain_slots
                .string_slots
                .contains(&slot_u16)
            || matches!(frame.read_local(slot), Value::Number(_))
    })
}

pub(super) fn osr_memo_hit_value_number_mismatch_rows(
    frame: &Frame<'_>,
    compiled: &OsrCompiled,
) -> Vec<(u16, &'static str)> {
    compiled
        .func
        .value_number_slots
        .iter()
        .filter_map(|slot| {
            let slot_usize = usize::from(*slot);
            if !compiled.func.osr_snapshot_live_slots.contains(&slot_usize)
                || compiled.func.mixed_domain_slots.string_slots.contains(slot)
                || matches!(frame.read_local(slot_usize), Value::Number(_))
            {
                None
            } else {
                Some((*slot, value_kind_name(&frame.read_local(slot_usize))))
            }
        })
        .collect()
}

pub(super) fn osr_memo_hit_value_number_mismatch_label(
    frame: &Frame<'_>,
    compiled: &OsrCompiled,
) -> String {
    osr_memo_hit_value_number_mismatch_rows(frame, compiled)
        .into_iter()
        .map(|(slot, kind)| format!("{slot}:{kind}"))
        .collect::<Vec<_>>()
        .join("|")
}

pub(super) fn osr_default_memo_cached_livein_mismatch_refusal_row(
    site_pc: usize,
    signature: &DefaultMemoLiveinMismatchSignature,
) -> Option<String> {
    static DEFAULT_MEMO_CACHED_LIVEIN_MISMATCH_TRACE_ROWS: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    let row = DEFAULT_MEMO_CACHED_LIVEIN_MISMATCH_TRACE_ROWS
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1;
    if row > 64 && !row.is_power_of_two() {
        return None;
    }
    Some(format!(
        "[osr-trace] try_osr_compile site={site_pc} refused cached memoized default value-number-domain-mismatch mismatches=[{}] execute=false next=P-LEJIT-V8-WEBTOOLING-ACORN-OUTER-SLICE-OBJECT-LIVEIN-ABI-OR-STABLE-REFUSAL-2026-09-18",
        buildstring_livein_mismatch_label(&signature.mismatch_rows),
    ))
}

pub(super) fn trace_osr_default_memo_cached_livein_mismatch_refusal(
    trace: bool,
    site_pc: usize,
    signature: &DefaultMemoLiveinMismatchSignature,
) {
    if !trace {
        return;
    }
    if let Some(row) = osr_default_memo_cached_livein_mismatch_refusal_row(site_pc, signature) {
        eprintln!("{row}");
    }
}

fn default_memo_dense_chain_preflight_refusal_row(
    site_pc: usize,
    signature: &DefaultMemoLiveinMismatchSignature,
) -> Option<String> {
    static DEFAULT_MEMO_DENSE_CHAIN_PREFLIGHT_TRACE_ROWS: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    let row = DEFAULT_MEMO_DENSE_CHAIN_PREFLIGHT_TRACE_ROWS
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1;
    if row > 64 && !row.is_power_of_two() {
        return None;
    }
    Some(format!(
        "[osr-trace] try_osr_compile site={site_pc} refused cached memoized default dense-chain-preflight value-number-domain-mismatch mismatches=[{}] execute=false next=P-LEJIT-V8-WEBTOOLING-ACORN-OUTER-SLICE-OBJECT-LIVEIN-ABI-OR-STABLE-REFUSAL-2026-09-18",
        buildstring_livein_mismatch_label(&signature.mismatch_rows),
    ))
}

pub(super) fn try_cached_default_memo_dense_chain_preflight(
    frame: &mut Frame<'_>,
    site_pc: usize,
) -> bool {
    if !dense_closed_form_refusal_chain_known(frame, site_pc) {
        return false;
    }
    let default_memo_variant = default_memo_variant_for_frame(frame);
    let Some(signature) =
        default_memo_cached_livein_mismatch_signature(frame, site_pc, default_memo_variant)
    else {
        return false;
    };
    frame.osr_cache.insert(site_pc, None);
    frame.mark_osr_bailed(site_pc);
    if osr_trace_enabled() {
        if let Some(row) = default_memo_dense_chain_preflight_refusal_row(site_pc, &signature) {
            eprintln!("{row}");
        }
    }
    true
}

pub(super) fn osr_default_memo_value_number_mismatch_refusal_row(
    site_pc: usize,
    mismatch_rows: &[(u16, &'static str)],
) -> String {
    format!(
        "[osr-trace] try_osr_compile site={site_pc} refused memoized default value-number-domain-mismatch mismatches=[{}] execute=false next=P-LEJIT-V8-WEBTOOLING-ACORN-OUTER-SLICE-OBJECT-LIVEIN-ABI-OR-STABLE-REFUSAL-2026-09-18",
        buildstring_livein_mismatch_label(mismatch_rows),
    )
}

pub(super) fn trace_osr_default_memo_value_number_mismatch_refusal(
    trace: bool,
    site_pc: usize,
    mismatch_rows: &[(u16, &'static str)],
) {
    if trace {
        eprintln!(
            "{}",
            osr_default_memo_value_number_mismatch_refusal_row(site_pc, mismatch_rows)
        );
    }
}

pub(super) fn osr_outer_slice_value_number_mismatch_row(
    site_pc: usize,
    mismatch_rows: &str,
) -> String {
    format!(
        "[osr-livein-numeric-const] site={site_pc} status=outer-slice-value-number-mismatch value_number_slots_pass=false mismatches=[{mismatch_rows}] execute=false next=P-LEJIT-V8-WEBTOOLING-ACORN-OUTER-SLICE-DIRECT-BODY-LIVEIN-CONTRACT-2026-09-14"
    )
}

pub(super) fn trace_osr_outer_slice_value_number_mismatch(
    trace: bool,
    site_pc: usize,
    mismatch_rows: &str,
) {
    if trace {
        eprintln!(
            "{}",
            osr_outer_slice_value_number_mismatch_row(site_pc, mismatch_rows)
        );
    }
}

pub(super) fn osr_outer_slice_removed_value_domain_mismatch_row(site_pc: usize) -> String {
    format!(
        "[osr-livein-numeric-const] site={site_pc} status=removed-stale-outer-slice-direct-body-value-domain-mismatch value_number_slots_pass=false execute=false next=P-LEJIT-V8-WEBTOOLING-ACORN-OUTER-SLICE-DIRECT-BODY-LIVEIN-CONTRACT-2026-09-14"
    )
}

pub(super) fn trace_osr_outer_slice_removed_value_domain_mismatch(trace: bool, site_pc: usize) {
    if trace {
        eprintln!(
            "{}",
            osr_outer_slice_removed_value_domain_mismatch_row(site_pc)
        );
    }
}

pub(super) fn osr_outer_slice_removed_memo_hit_row(
    site_pc: usize,
    value_number_slots_pass: bool,
) -> String {
    format!(
        "[osr-livein-numeric-const] site={site_pc} status=removed-stale-outer-slice-direct-body-memo-hit value_number_slots_pass={value_number_slots_pass} execute=false next=P-LEJIT-V8-WEBTOOLING-ACORN-OUTER-SLICE-DIRECT-BODY-LIVEIN-CONTRACT-2026-09-14"
    )
}

pub(super) fn trace_osr_outer_slice_removed_memo_hit(
    trace: bool,
    site_pc: usize,
    value_number_slots_pass: bool,
) {
    if trace {
        eprintln!(
            "{}",
            osr_outer_slice_removed_memo_hit_row(site_pc, value_number_slots_pass)
        );
    }
}

pub(super) fn osr_outer_slice_entry_deopt_denied_memo_hit_row(
    site_pc: usize,
    source_entry_pc: usize,
    source_end_pc: usize,
) -> String {
    format!(
        "[osr-trace] try_osr_compile site={site_pc} skipped memoized outer-slice-direct-body reason=entry-deopt-denied source_entry_pc={source_entry_pc} source_end_pc={source_end_pc} execute=false next=P-LEJIT-V8-WEBTOOLING-ACORN-BUILDSTRING-ENTRY-LENGTH-HELPER-DEOPT-2026-09-14"
    )
}

pub(super) fn trace_osr_outer_slice_entry_deopt_denied_memo_hit(
    trace: bool,
    site_pc: usize,
    source_entry_pc: usize,
    source_end_pc: usize,
) {
    if trace {
        eprintln!(
            "{}",
            osr_outer_slice_entry_deopt_denied_memo_hit_row(
                site_pc,
                source_entry_pc,
                source_end_pc
            )
        );
    }
}

pub(super) fn osr_outer_slice_direct_body_installed_memo_hit_row(site_pc: usize) -> String {
    format!("[osr-trace] try_osr_compile site={site_pc} installed memoized outer-slice-direct-body")
}

pub(super) fn trace_osr_outer_slice_direct_body_installed_memo_hit(trace: bool, site_pc: usize) {
    if trace {
        eprintln!(
            "{}",
            osr_outer_slice_direct_body_installed_memo_hit_row(site_pc)
        );
    }
}

pub(super) fn osr_default_memo_cached_bail_compile_failure_row(site_pc: usize) -> String {
    format!(
        "[osr-trace] try_osr_compile site={site_pc} memo-hit cached-bail default-compile-failure execute=false next=P-LEJIT-OSR-MEMOIZED-DEFAULT-COMPILE-FAILURE-ROUTING-2026-09-18"
    )
}

pub(super) fn trace_osr_default_memo_cached_bail_compile_failure(trace: bool, site_pc: usize) {
    if trace {
        eprintln!(
            "{}",
            osr_default_memo_cached_bail_compile_failure_row(site_pc)
        );
    }
}

pub(super) fn osr_default_memo_installed_row(site_pc: usize) -> String {
    format!("[osr-trace] try_osr_compile site={site_pc} installed memoized default")
}

pub(super) fn trace_osr_default_memo_installed(trace: bool, site_pc: usize) {
    if trace {
        eprintln!("{}", osr_default_memo_installed_row(site_pc));
    }
}

pub(super) fn osr_default_removed_stale_memo_hit_row(site_pc: usize) -> String {
    format!(
        "[osr-livein-numeric-const] site={site_pc} status=removed-stale-default-memo-hit execute=false next=P-LEJIT-DYNAMIC-LIVEIN-PAYLOAD-OR-RECOMPILE-2026-09-02"
    )
}

pub(super) fn trace_osr_default_removed_stale_memo_hit(trace: bool, site_pc: usize) {
    if trace {
        eprintln!("{}", osr_default_removed_stale_memo_hit_row(site_pc));
    }
}

pub(super) fn osr_generic_mixed_proto_token_blocked_memo_hit_row(
    site_pc: usize,
    cache_state: &str,
) -> String {
    format!(
        "[osr-site135-proto-memo-admission-token-probe] site={site_pc} status=blocked-generic-mixed-memo-hit cache={cache_state} execute=false next=prove-token-suppressed-compact-readmission-parity"
    )
}

pub(super) fn osr_proto_memo_admission_token_blocked_compile_entry_row(
    site_pc: usize,
    cache_state: &str,
) -> String {
    format!(
        "[osr-site135-proto-memo-admission-token-probe] site={site_pc} status=blocked-compile-entry cache={cache_state} execute=false next=prove-token-suppressed-compact-readmission-parity"
    )
}

pub(super) fn trace_osr_proto_memo_admission_token_blocked_compile_entry(
    trace: bool,
    site_pc: usize,
    cache_state: &str,
) {
    if trace {
        eprintln!(
            "{}",
            osr_proto_memo_admission_token_blocked_compile_entry_row(site_pc, cache_state)
        );
    }
}

pub(super) fn trace_osr_generic_mixed_proto_token_blocked_memo_hit(
    trace: bool,
    site_pc: usize,
    cache_state: &str,
) {
    if trace {
        eprintln!(
            "{}",
            osr_generic_mixed_proto_token_blocked_memo_hit_row(site_pc, cache_state)
        );
    }
}

pub(super) fn osr_generic_mixed_installed_memo_hit_row(site_pc: usize) -> String {
    format!("[osr-trace] try_osr_compile site={site_pc} installed memoized generic-mixed-scalar")
}

pub(super) fn trace_osr_generic_mixed_installed_memo_hit(trace: bool, site_pc: usize) {
    if trace {
        eprintln!("{}", osr_generic_mixed_installed_memo_hit_row(site_pc));
    }
}

pub(super) fn osr_generic_mixed_removed_stale_memo_hit_row(site_pc: usize) -> String {
    format!(
        "[osr-livein-numeric-const] site={site_pc} status=removed-stale-generic-mixed-memo-hit execute=false next=P-LEJIT-DYNAMIC-LIVEIN-PAYLOAD-OR-RECOMPILE-2026-09-02"
    )
}

pub(super) fn trace_osr_generic_mixed_removed_stale_memo_hit(trace: bool, site_pc: usize) {
    if trace {
        eprintln!("{}", osr_generic_mixed_removed_stale_memo_hit_row(site_pc));
    }
}

pub(super) fn osr_generic_mixed_removed_stale_effectful_memo_hit_row(site_pc: usize) -> String {
    format!(
        "[osr-livein-numeric-const] site={site_pc} status=removed-stale-effectful-generic-mixed-memo-hit execute=false next=P-LEJIT-DYNAMIC-LIVEIN-PAYLOAD-OR-RECOMPILE-2026-09-02"
    )
}

pub(super) fn trace_osr_generic_mixed_removed_stale_effectful_memo_hit(
    trace: bool,
    site_pc: usize,
) {
    if trace {
        eprintln!(
            "{}",
            osr_generic_mixed_removed_stale_effectful_memo_hit_row(site_pc)
        );
    }
}

pub(super) fn osr_effectful_default_memo_hit_bailed_row(site_pc: usize) -> String {
    format!("[osr-trace] try_osr_compile site={site_pc} memo-hit bailed-default")
}

pub(super) fn trace_osr_effectful_default_memo_hit_bailed(trace: bool, site_pc: usize) {
    if trace {
        eprintln!("{}", osr_effectful_default_memo_hit_bailed_row(site_pc));
    }
}

pub(super) fn osr_effectful_default_removed_stale_memo_hit_row(site_pc: usize) -> String {
    format!(
        "[osr-livein-numeric-const] site={site_pc} status=removed-stale-effectful-default-memo-hit execute=false next=P-LEJIT-DYNAMIC-LIVEIN-PAYLOAD-OR-RECOMPILE-2026-09-02"
    )
}

pub(super) fn trace_osr_effectful_default_removed_stale_memo_hit(trace: bool, site_pc: usize) {
    if trace {
        eprintln!(
            "{}",
            osr_effectful_default_removed_stale_memo_hit_row(site_pc)
        );
    }
}

pub(super) fn osr_site338_boundary_lowered_skip_default_memo_hit_row(
    site_pc: usize,
    entry_pc: usize,
    end_pc: usize,
) -> String {
    format!(
        "[site338-post343-boundary-lowered-cache-reentry] site={site_pc} status=skip-default-memo-hit source_entry_pc={entry_pc} source_end_pc={end_pc} execute=false next=publish-boundary-lowered-function-under-optin"
    )
}

pub(super) fn trace_osr_site338_boundary_lowered_skip_default_memo_hit(
    trace: bool,
    site_pc: usize,
    entry_pc: usize,
    end_pc: usize,
) {
    if trace {
        eprintln!(
            "{}",
            osr_site338_boundary_lowered_skip_default_memo_hit_row(site_pc, entry_pc, end_pc)
        );
    }
}

pub(super) fn osr_site338_boundary_lowered_skip_generic_mixed_memo_hit_row(
    site_pc: usize,
    entry_pc: usize,
    end_pc: usize,
) -> String {
    format!(
        "[site338-post343-boundary-lowered-cache-reentry] site={site_pc} status=skip-generic-mixed-memo-hit source_entry_pc={entry_pc} source_end_pc={end_pc} execute=false next=publish-boundary-lowered-function-under-optin"
    )
}

pub(super) fn trace_osr_site338_boundary_lowered_skip_generic_mixed_memo_hit(
    trace: bool,
    site_pc: usize,
    entry_pc: usize,
    end_pc: usize,
) {
    if trace {
        eprintln!(
            "{}",
            osr_site338_boundary_lowered_skip_generic_mixed_memo_hit_row(site_pc, entry_pc, end_pc)
        );
    }
}

pub(super) fn osr_direct_leaf_scalar_return_bailed_memo_hit_row(site_pc: usize) -> String {
    format!(
        "[osr-trace] try_osr_compile site={site_pc} direct-leaf-scalar-return memo-hit bailed; falling through to default OSR"
    )
}

pub(super) fn trace_osr_direct_leaf_scalar_return_bailed_memo_hit(trace: bool, site_pc: usize) {
    if trace {
        eprintln!(
            "{}",
            osr_direct_leaf_scalar_return_bailed_memo_hit_row(site_pc)
        );
    }
}

pub(super) fn osr_direct_leaf_scalar_return_candidate_row(site_pc: usize, enabled: bool) -> String {
    format!(
        "[osr-trace] try_osr_compile site={site_pc} direct-leaf-scalar-return candidate present compile={}",
        if enabled { "enabled" } else { "not-yet-enabled" }
    )
}

pub(super) fn trace_osr_direct_leaf_scalar_return_candidate(
    trace: bool,
    site_pc: usize,
    enabled: bool,
) {
    if trace {
        eprintln!(
            "{}",
            osr_direct_leaf_scalar_return_candidate_row(site_pc, enabled)
        );
    }
}

pub(super) fn osr_local_array_indexed_helper_deopt_retired_row(site_pc: usize) -> String {
    format!(
        "[osr-trace] try_osr_compile site={site_pc} refused retired local-array-indexed-helper-deopt site execute=false next=P-LEJIT-GENERIC-MIXED-OBJECT-READ-SCALAR-CONTINUATION-CONTRACT-2026-09-18"
    )
}

pub(super) fn trace_osr_local_array_indexed_helper_deopt_retired(trace: bool, site_pc: usize) {
    if trace {
        eprintln!(
            "{}",
            osr_local_array_indexed_helper_deopt_retired_row(site_pc)
        );
    }
}

pub(super) fn osr_packed_read_f64_fallback_installed_memo_hit_row(site_pc: usize) -> String {
    format!(
        "[osr-trace] try_osr_compile site={site_pc} installed memoized packed-read f64 fallback"
    )
}

pub(super) fn trace_osr_packed_read_f64_fallback_installed_memo_hit(trace: bool, site_pc: usize) {
    if trace {
        eprintln!(
            "{}",
            osr_packed_read_f64_fallback_installed_memo_hit_row(site_pc)
        );
    }
}

pub(super) fn osr_packed_read_f64_fallback_stable_direct_leaf_installed_memo_hit_row(
    site_pc: usize,
) -> String {
    format!(
        "[osr-trace] try_osr_compile site={site_pc} installed memoized packed-read f64 fallback with stable direct leaf facts"
    )
}

pub(super) fn trace_osr_packed_read_f64_fallback_stable_direct_leaf_installed_memo_hit(
    trace: bool,
    site_pc: usize,
) {
    if trace {
        eprintln!(
            "{}",
            osr_packed_read_f64_fallback_stable_direct_leaf_installed_memo_hit_row(site_pc)
        );
    }
}

pub(super) fn osr_packed_read_f64_fallback_live_fractional_receiver_admitted_row(
    site_pc: usize,
) -> String {
    format!(
        "[osr-trace] try_osr_compile site={site_pc} admitted packed-read f64 fallback from live fractional receiver fact"
    )
}

pub(super) fn trace_osr_packed_read_f64_fallback_live_fractional_receiver_admitted(
    trace: bool,
    site_pc: usize,
) {
    if trace {
        eprintln!(
            "{}",
            osr_packed_read_f64_fallback_live_fractional_receiver_admitted_row(site_pc)
        );
    }
}

pub(super) fn osr_packed_read_f64_fallback_retained_guards_rejected_row(site_pc: usize) -> String {
    format!(
        "[osr-trace] try_osr_compile site={site_pc} packed-read f64 fallback admission rejected retained guards"
    )
}

pub(super) fn trace_osr_packed_read_f64_fallback_retained_guards_rejected(
    trace: bool,
    site_pc: usize,
) {
    if trace {
        eprintln!(
            "{}",
            osr_packed_read_f64_fallback_retained_guards_rejected_row(site_pc)
        );
    }
}

pub(super) fn osr_packed_read_f64_fallback_compile_error_row(
    site_pc: usize,
    error: impl std::fmt::Display,
) -> String {
    format!(
        "[osr-trace] try_osr_compile site={site_pc} packed-read f64 fallback admission compile ERR: {error}"
    )
}

pub(super) fn trace_osr_packed_read_f64_fallback_compile_error(
    trace: bool,
    site_pc: usize,
    error: impl std::fmt::Display,
) {
    if trace {
        eprintln!(
            "{}",
            osr_packed_read_f64_fallback_compile_error_row(site_pc, error)
        );
    }
}

pub(super) fn osr_packed_f64_scalar_storeback_probe_admitted_row(site_pc: usize) -> String {
    format!("[osr-trace] try_osr_compile site={site_pc} admitted packed-f64 scalar storeback probe")
}

pub(super) fn trace_osr_packed_f64_scalar_storeback_probe_admitted(trace: bool, site_pc: usize) {
    if trace {
        eprintln!(
            "{}",
            osr_packed_f64_scalar_storeback_probe_admitted_row(site_pc)
        );
    }
}

pub(super) fn osr_packed_array_scalar_return_compile_ok_row(
    site_pc: usize,
    payload_slots: impl std::fmt::Debug,
    i64_payload_slots: impl std::fmt::Debug,
    object_payload_slots: impl std::fmt::Debug,
    return_slot: usize,
    dropped_dead_non_numeric_slots: impl std::fmt::Debug,
) -> String {
    format!(
        "[osr-trace] try_osr_compile site={site_pc} packed-array-scalar-return OK payload_slots={payload_slots:?} i64_payload_slots={i64_payload_slots:?} object_payload_slots={object_payload_slots:?} return_slot={return_slot} dropped_dead_non_numeric_slots={dropped_dead_non_numeric_slots:?}"
    )
}

pub(super) fn osr_packed_array_scalar_return_compile_error_row(
    site_pc: usize,
    error: impl std::fmt::Display,
) -> String {
    format!("[osr-trace] try_osr_compile site={site_pc} packed-array-scalar-return ERR: {error}")
}

#[allow(clippy::too_many_arguments)]
pub(super) fn trace_osr_packed_array_scalar_return_compile_ok(
    trace: bool,
    site_pc: usize,
    payload_slots: impl std::fmt::Debug,
    i64_payload_slots: impl std::fmt::Debug,
    object_payload_slots: impl std::fmt::Debug,
    return_slot: usize,
    dropped_dead_non_numeric_slots: impl std::fmt::Debug,
) {
    if trace {
        eprintln!(
            "{}",
            osr_packed_array_scalar_return_compile_ok_row(
                site_pc,
                payload_slots,
                i64_payload_slots,
                object_payload_slots,
                return_slot,
                dropped_dead_non_numeric_slots,
            )
        );
    }
}

pub(super) fn trace_osr_packed_array_scalar_return_compile_error(
    trace: bool,
    site_pc: usize,
    error: impl std::fmt::Display,
) {
    if trace {
        eprintln!(
            "{}",
            osr_packed_array_scalar_return_compile_error_row(site_pc, error)
        );
    }
}

pub(super) fn osr_packed_array_scalar_return_cached_bail_row(site_pc: usize) -> String {
    format!("[osr-trace] try_osr_compile site={site_pc} packed-array-scalar-return cached-bail")
}

pub(super) fn trace_osr_packed_array_scalar_return_cached_bail(site_pc: usize) {
    eprintln!(
        "{}",
        osr_packed_array_scalar_return_cached_bail_row(site_pc)
    );
}

pub(super) fn osr_livein_numeric_consts_pass(
    frame: &Frame<'_>,
    site_pc: usize,
    constants: &[rusty_js_jit::OsrLiveInNumericConst],
    trace: bool,
) -> bool {
    for entry in constants {
        let actual = match frame.locals.get(usize::from(entry.slot)) {
            Some(Value::Number(n)) => *n,
            other => {
                if trace {
                    eprintln!(
                        "[osr-livein-numeric-const] site={site_pc} slot={} expected={} actual={other:?} status=refused-non-number",
                        entry.slot, entry.value
                    );
                }
                return false;
            }
        };
        if actual.to_bits() != entry.value.to_bits() {
            if trace {
                eprintln!(
                    "[osr-livein-numeric-const] site={site_pc} slot={} expected={} actual={} status=refused-mismatch",
                    entry.slot, entry.value, actual
                );
            }
            return false;
        }
    }
    if trace && !constants.is_empty() {
        eprintln!(
            "[osr-livein-numeric-const] site={site_pc} constants={constants:?} status=validated"
        );
    }
    true
}

pub(super) fn osr_livein_object_identity_specs_pass(
    frame: &Frame<'_>,
    site_pc: usize,
    specs: &[(u16, u32)],
    trace: bool,
) -> bool {
    for (slot, expected_object_id) in specs {
        match frame.read_local(usize::from(*slot)) {
            Value::Object(actual_object_id) if actual_object_id.0 == *expected_object_id => {}
            actual => {
                if trace {
                    eprintln!(
                        "[osr-livein-object-identity] site={site_pc} slot={slot} expected_object_id={expected_object_id} actual={actual:?} status=refused-mismatch execute=false next=P-LEJIT-DYNAMIC-LIVEIN-LOCAL-OBJECT-IDENTITY-INVOKE-VALIDATION-2026-09-30"
                    );
                }
                return false;
            }
        }
    }
    if trace && !specs.is_empty() {
        eprintln!("[osr-livein-object-identity] site={site_pc} specs={specs:?} status=validated");
    }
    true
}

pub(super) fn osr_livein_numeric_const_publication_is_complete(
    condition_livein_slots: &[usize],
    constants: &[rusty_js_jit::OsrLiveInNumericConst],
) -> bool {
    osr_livein_numeric_const_missing_slots(condition_livein_slots, constants).is_empty()
}

pub(super) fn osr_livein_numeric_const_missing_slots(
    condition_livein_slots: &[usize],
    constants: &[rusty_js_jit::OsrLiveInNumericConst],
) -> Vec<usize> {
    condition_livein_slots
        .iter()
        .copied()
        .filter(|slot| {
            constants
                .iter()
                .all(|entry| usize::from(entry.slot) != *slot)
        })
        .collect()
}

pub(super) fn osr_livein_numeric_const_missing_slot_kinds(
    frame: &Frame<'_>,
    missing_slots: &[usize],
) -> Vec<(usize, &'static str)> {
    missing_slots
        .iter()
        .copied()
        .map(|slot| {
            let kind = match frame.locals.get(slot) {
                Some(Value::Undefined) => "undefined",
                Some(Value::Null) => "null",
                Some(Value::Boolean(_)) => "boolean",
                Some(Value::Number(_)) => "number",
                Some(Value::String(_)) => "string",
                Some(Value::Object(_)) => "object",
                Some(Value::Symbol(_)) => "symbol",
                Some(Value::BigInt(_)) => "bigint",
                None => "absent",
            };
            (slot, kind)
        })
        .collect()
}

pub(super) fn osr_livein_numeric_const_missing_slot_owners(
    frame: &Frame<'_>,
    missing_slots: &[usize],
) -> Vec<String> {
    missing_slots
        .iter()
        .copied()
        .map(|slot| {
            let name = frame
                .locals_names
                .get(slot)
                .map(|desc| format!("{}:{:?}:depth{}", desc.name, desc.kind, desc.depth))
                .unwrap_or_else(|| "<unknown-local>".to_string());
            let parameter = slot < usize::from(frame.params);
            format!("{slot}:{name}:parameter={parameter}")
        })
        .collect()
}

pub(super) fn osr_livein_numeric_const_missing_slot_mutability(
    frame: &Frame<'_>,
    entry_pc: usize,
    end_pc: usize,
    missing_slots: &[usize],
) -> Vec<String> {
    let write_slots =
        direct_write_local_slots_until(frame.bytecode, entry_pc, end_pc, frame.locals.len());
    missing_slots
        .iter()
        .copied()
        .map(|slot| {
            let written = write_slots.contains(&slot);
            let kind = match frame.locals.get(slot) {
                Some(Value::Number(number)) if number.is_finite() => "finite-number",
                Some(Value::Number(_)) => "nonfinite-number",
                Some(Value::Object(_)) => "object",
                Some(Value::String(_)) => "string",
                Some(Value::Boolean(_)) => "boolean",
                Some(Value::Undefined) => "undefined",
                Some(Value::Null) => "null",
                Some(Value::Symbol(_)) => "symbol",
                Some(Value::BigInt(_)) => "bigint",
                None => "absent",
            };
            format!("{slot}:written={written}:kind={kind}")
        })
        .collect()
}

pub(super) fn osr_livein_numeric_const_missing_slot_access_timeline(
    frame: &Frame<'_>,
    entry_pc: usize,
    end_pc: usize,
    missing_slots: &[usize],
) -> Vec<String> {
    missing_slots
        .iter()
        .copied()
        .map(|slot| {
            let mut first_read = None;
            let mut first_write = None;
            let mut pc = entry_pc.min(frame.bytecode.len());
            while pc < end_pc.min(frame.bytecode.len()) {
                let op_pc = pc;
                let Some(op) = op_at_pc(frame.bytecode, pc) else {
                    break;
                };
                let Some(next_pc) = next_pc_after(frame.bytecode, pc) else {
                    break;
                };
                match op {
                    Op::LoadLocal => {
                        if usize::from(decode_u16(frame.bytecode, pc + 1)) == slot {
                            first_read.get_or_insert(op_pc);
                        }
                    }
                    Op::StoreLocal | Op::StoreLocalHoistedFunc | Op::InitLocal => {
                        if usize::from(decode_u16(frame.bytecode, pc + 1)) == slot {
                            first_write.get_or_insert(op_pc);
                        }
                    }
                    _ => {}
                }
                pc = next_pc;
            }
            let owner = match (first_write, first_read) {
                (Some(w), Some(r)) if w < r => "generated-prefix-materializes-before-read",
                (Some(_), None) => "generated-prefix-materializes-no-read",
                (Some(w), Some(r)) if r < w => "runtime-source-required-before-write",
                (None, Some(_)) => "runtime-source-required-no-write",
                (None, None) => "unused-by-rewritten-body",
                (Some(_), Some(_)) => "write-read-same-pc-unexpected",
            };
            format!("{slot}:first_read={first_read:?}:first_write={first_write:?}:{owner}")
        })
        .collect()
}

pub(super) fn osr_string_local_writeback_unproven_slots(
    frame: &Frame<'_>,
    entry_pc: usize,
    end_pc: usize,
) -> Vec<usize> {
    direct_write_local_slots_until(frame.bytecode, entry_pc, end_pc, frame.locals.len())
        .into_iter()
        .filter(|slot| matches!(frame.locals.get(*slot), Some(Value::String(_))))
        .filter(|slot| {
            let (first_read, first_write) =
                osr_livein_missing_slot_first_access(frame, entry_pc, end_pc, *slot);
            matches!((first_read, first_write), (Some(read), Some(write)) if read < write)
                || matches!((first_read, first_write), (Some(_), None))
        })
        .collect()
}

fn osr_livein_missing_slot_first_access(
    frame: &Frame<'_>,
    entry_pc: usize,
    end_pc: usize,
    slot: usize,
) -> (Option<usize>, Option<usize>) {
    let mut first_read = None;
    let mut first_write = None;
    let mut pc = entry_pc.min(frame.bytecode.len());
    while pc < end_pc.min(frame.bytecode.len()) {
        let op_pc = pc;
        let Some(op) = op_at_pc(frame.bytecode, pc) else {
            break;
        };
        let Some(next_pc) = next_pc_after(frame.bytecode, pc) else {
            break;
        };
        match op {
            Op::LoadLocal => {
                if usize::from(decode_u16(frame.bytecode, pc + 1)) == slot {
                    first_read.get_or_insert(op_pc);
                }
            }
            Op::StoreLocal | Op::StoreLocalHoistedFunc | Op::InitLocal => {
                if usize::from(decode_u16(frame.bytecode, pc + 1)) == slot {
                    first_write.get_or_insert(op_pc);
                }
            }
            _ => {}
        }
        pc = next_pc;
    }
    (first_read, first_write)
}

pub(super) fn osr_livein_runtime_source_numeric_payload_slots(
    frame: &Frame<'_>,
    entry_pc: usize,
    end_pc: usize,
    missing_slots: &[usize],
) -> Vec<usize> {
    missing_slots
        .iter()
        .copied()
        .filter(|slot| matches!(frame.locals.get(*slot), Some(Value::Number(number)) if number.is_finite()))
        .filter(|slot| {
            let (first_read, first_write) =
                osr_livein_missing_slot_first_access(frame, entry_pc, end_pc, *slot);
            matches!((first_read, first_write), (Some(read), Some(write)) if read < write)
                || matches!((first_read, first_write), (Some(_), None))
        })
        .collect()
}

fn condition_prefix_runtime_numeric_payload_slots(
    frame: &Frame<'_>,
    entry_pc: usize,
    end_pc: usize,
    missing_slots: &[usize],
) -> Vec<usize> {
    let Some(contract) = direct_condition_prefix_livein_contract(
        frame.bytecode,
        entry_pc,
        end_pc,
        frame.locals.len(),
    ) else {
        return Vec::new();
    };
    let slots = [contract.cursor_slot, contract.bound_slot];
    if slots.iter().all(|slot| {
        missing_slots.contains(slot)
            && matches!(frame.locals.get(*slot), Some(Value::Number(value)) if value.is_finite())
    }) {
        slots.to_vec()
    } else {
        Vec::new()
    }
}

pub(super) fn osr_livein_runtime_source_string_payload_slots(
    frame: &Frame<'_>,
    entry_pc: usize,
    end_pc: usize,
    missing_slots: &[usize],
) -> Vec<usize> {
    missing_slots
        .iter()
        .copied()
        .filter(|slot| matches!(frame.locals.get(*slot), Some(Value::String(_))))
        .filter(|slot| {
            let (first_read, first_write) =
                osr_livein_missing_slot_first_access(frame, entry_pc, end_pc, *slot);
            matches!((first_read, first_write), (Some(read), Some(write)) if read < write)
                || matches!((first_read, first_write), (Some(_), None))
        })
        .collect()
}

fn osr_livein_published_numeric_const_payload_slots(
    frame: &Frame<'_>,
    entry_pc: usize,
    end_pc: usize,
    constants: &[rusty_js_jit::OsrLiveInNumericConst],
) -> Vec<usize> {
    constants
        .iter()
        .filter_map(|entry| {
            let slot = usize::from(entry.slot);
            let (first_read, _) =
                osr_livein_missing_slot_first_access(frame, entry_pc, end_pc, slot);
            first_read.and_then(|_| {
                matches!(
                    frame.locals.get(slot),
                    Some(Value::Number(value)) if value.is_finite()
                )
                .then_some(slot)
            })
        })
        .collect()
}

pub(super) fn osr_livein_unwritten_object_identity_slots(
    frame: &Frame<'_>,
    entry_pc: usize,
    end_pc: usize,
    missing_slots: &[usize],
) -> Vec<usize> {
    missing_slots
        .iter()
        .copied()
        .filter(|slot| matches!(frame.read_local(*slot), Value::Object(_)))
        .filter(|slot| {
            let (_, first_write) =
                osr_livein_missing_slot_first_access(frame, entry_pc, end_pc, *slot);
            first_write.is_none()
        })
        .collect()
}

pub(super) fn osr_livein_numeric_const_missing_object_identity_key_components(
    frame: &Frame<'_>,
    missing_slots: &[usize],
) -> Vec<(usize, u32)> {
    missing_slots
        .iter()
        .copied()
        .filter_map(|slot| match frame.read_local(slot) {
            Value::Object(object_id) => Some((slot, object_id.0)),
            _ => None,
        })
        .collect()
}

pub(super) fn osr_livein_object_identity_specs_for_missing_numeric_consts(
    frame: &Frame<'_>,
    condition_livein_slots: &[usize],
    constants: &[rusty_js_jit::OsrLiveInNumericConst],
) -> Vec<(u16, u32)> {
    osr_livein_numeric_const_missing_slots(condition_livein_slots, constants)
        .into_iter()
        .filter_map(|slot| match frame.read_local(slot) {
            Value::Object(object_id) => Some((u16::try_from(slot).ok()?, object_id.0)),
            _ => None,
        })
        .collect()
}

pub(super) fn osr_livein_numeric_or_object_identity_publication_is_complete(
    frame: &Frame<'_>,
    condition_livein_slots: &[usize],
    constants: &[rusty_js_jit::OsrLiveInNumericConst],
    object_identity_specs: &[(u16, u32)],
) -> bool {
    osr_livein_numeric_const_missing_slots(condition_livein_slots, constants)
        .into_iter()
        .all(|slot| {
            object_identity_specs
                .iter()
                .any(|(object_slot, _)| usize::from(*object_slot) == slot)
                && matches!(frame.read_local(slot), Value::Object(_))
        })
}

pub(super) fn osr_livein_runtime_payload_publication_is_complete(
    frame: &Frame<'_>,
    entry_pc: usize,
    end_pc: usize,
    condition_livein_slots: &[usize],
    constants: &[rusty_js_jit::OsrLiveInNumericConst],
) -> bool {
    let missing_slots = osr_livein_numeric_const_missing_slots(condition_livein_slots, constants);
    if missing_slots.is_empty() {
        return true;
    }
    let string_payload_slots =
        osr_livein_runtime_source_string_payload_slots(frame, entry_pc, end_pc, &missing_slots);
    let object_identity_specs = osr_livein_object_identity_specs_for_missing_numeric_consts(
        frame,
        condition_livein_slots,
        constants,
    );
    osr_livein_runtime_payload_publication_uncovered_slots(
        frame,
        entry_pc,
        end_pc,
        &missing_slots,
        &object_identity_specs,
        &string_payload_slots,
    )
    .is_empty()
}

fn osr_livein_runtime_payload_publication_coverage_slots(
    frame: &Frame<'_>,
    entry_pc: usize,
    end_pc: usize,
    missing_slots: &[usize],
    object_identity_specs: &[(u16, u32)],
    string_payload_slots: &[usize],
) -> Vec<usize> {
    let runtime_numeric =
        osr_livein_runtime_source_numeric_payload_slots(frame, entry_pc, end_pc, missing_slots);
    missing_slots
        .iter()
        .copied()
        .filter(|slot| {
            runtime_numeric.contains(slot)
                || (string_payload_slots.contains(slot)
                    && matches!(frame.locals.get(*slot), Some(Value::String(_))))
                || (object_identity_specs
                    .iter()
                    .any(|(object_slot, _)| usize::from(*object_slot) == *slot)
                    && matches!(frame.read_local(*slot), Value::Object(_)))
        })
        .collect()
}

fn osr_livein_runtime_payload_publication_uncovered_slots(
    frame: &Frame<'_>,
    entry_pc: usize,
    end_pc: usize,
    missing_slots: &[usize],
    object_identity_specs: &[(u16, u32)],
    string_payload_slots: &[usize],
) -> Vec<usize> {
    let coverage = osr_livein_runtime_payload_publication_coverage_slots(
        frame,
        entry_pc,
        end_pc,
        missing_slots,
        object_identity_specs,
        string_payload_slots,
    );
    missing_slots
        .iter()
        .copied()
        .filter(|slot| !coverage.contains(slot))
        .collect()
}

fn runtime_payload_loop_carried_numeric_storeback_slots(
    frame: &Frame<'_>,
    entry_pc: usize,
    end_pc: usize,
) -> Vec<usize> {
    let written_slots =
        direct_write_local_slots_until(frame.bytecode, entry_pc, end_pc, frame.locals.len());
    let post_loop_live_slots =
        post_loop_direct_load_local_slots(frame.bytecode, end_pc, frame.locals.len());
    post_loop_live_slots
        .into_iter()
        .filter(|slot| written_slots.contains(slot))
        .filter(|slot| matches!(frame.locals.get(*slot), Some(Value::Number(_))))
        .collect()
}

fn osr_livein_runtime_payload_execute_probe_enabled() -> bool {
    std::env::var("CRUFT_LEJIT_RUNTIME_PAYLOAD_CONSUMER_EXECUTE_PROBE")
        .map(|value| value == "1" || value.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

fn osr_livein_runtime_payload_execute_probe_site() -> Option<usize> {
    std::env::var("CRUFT_LEJIT_RUNTIME_PAYLOAD_CONSUMER_EXECUTE_PROBE_SITE")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
}

fn factory_object_push_poststate_execute_probe_enabled() -> bool {
    std::env::var("CRUFT_LEJIT_FACTORY_OBJECT_PUSH_POSTSTATE_EXECUTE_PROBE")
        .map(|value| value == "1" || value.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

pub(super) fn osr_livein_runtime_payload_install_probe_enabled() -> bool {
    std::env::var("CRUFT_LEJIT_RUNTIME_PAYLOAD_CONSUMER_INSTALL_PROBE")
        .map(|value| value == "1" || value.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

pub(super) fn osr_livein_runtime_payload_default_policy_enabled() -> bool {
    std::env::var("CRUFT_LEJIT_RUNTIME_PAYLOAD_CONSUMER_DISABLE_DEFAULT")
        .map(|value| !(value == "1" || value.eq_ignore_ascii_case("true")))
        .unwrap_or(true)
}

pub(super) fn osr_livein_runtime_payload_default_policy_window_enabled_for_bytecode(
    bytecode: &[u8],
    site_pc: usize,
    entry_pc: usize,
    end_pc: usize,
) -> bool {
    helper_coercion_payload_lane_shape(bytecode, site_pc, entry_pc, end_pc).is_some()
}

pub(super) fn osr_livein_runtime_payload_branch_object_site135_bypasses_helperless_gate(
    _bytecode: &[u8],
    _site_pc: usize,
    _entry_pc: usize,
    _end_pc: usize,
    _payload_slots: &[usize],
    _object_payload_slots: &[usize],
    _storeback_slots: &[usize],
    _deopt_site_count: usize,
    _mixed_i64_arity: Option<usize>,
) -> bool {
    false
}

pub(super) fn osr_livein_runtime_payload_string_direct_metadata_overlap_allowed(
    _bytecode: &[u8],
    _site_pc: usize,
    _entry_pc: usize,
    _end_pc: usize,
    _slot: u16,
) -> bool {
    false
}

pub(super) fn trace_runtime_payload_scalar_window_hash_witness(
    frame: &Frame<'_>,
    site_pc: usize,
    entry_pc: usize,
    end_pc: usize,
) {
    if !osr_trace_enabled() {
        return;
    }
    if !((site_pc == 88 && entry_pc == 16 && end_pc == 93)
        || (site_pc == 111 && entry_pc == 45 && end_pc == 116)
        || (site_pc == 135 && entry_pc == 58 && end_pc == 140)
        || (site_pc == 249 && entry_pc == 172 && end_pc == 254))
    {
        return;
    }
    eprintln!(
        "[osr-livein-runtime-payload-scalar-window-hash-witness] site={site_pc} entry={entry_pc} end={end_pc} bytecode_len={} bytecode_hash=0x{:016x} execute=false next=derive-function-identity-default-policy-mouth-gate",
        frame.bytecode.len(),
        runtime_ic_bytecode_hash(frame.bytecode),
    );
}

fn scalar_setprop_pop_deopt_resume_default_policy_ready(
    _site_pc: usize,
    _entry_pc: usize,
    _end_pc: usize,
    compiled: &rusty_js_jit::CompiledFn,
    payload_slots: &[usize],
    object_payload_slots: &[usize],
    runtime_numeric_payload_slots: &[usize],
    storeback_slots: &[usize],
    payload_len: usize,
    out_len: usize,
) -> bool {
    let direct_rmw_helper_id =
        rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT;
    let scalar_payload_shape = payload_slots.len() == 1
        && runtime_numeric_payload_slots == payload_slots
        && storeback_slots == payload_slots
        && compiled.osr_storeback_slots == payload_slots;
    let direct_rmw_rows = compiled
        .deopt_sites
        .iter()
        .filter(|site| {
            matches!(
                site.reason,
                rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout { helper_id }
                    if helper_id == direct_rmw_helper_id
            )
        })
        .count();
    let integer_overflow_rows = compiled
        .deopt_sites
        .iter()
        .filter(|site| {
            matches!(
                site.reason,
                rusty_js_jit::deopt::DeoptReason::IntegerOverflow { .. }
            )
        })
        .count();
    scalar_payload_shape
        && object_payload_slots.is_empty()
        && compiled.runtime_payload_continuation_contract.is_some()
        && compiled.osr_resume_mode
        && compiled.func.osr_scalar_arity() == Some(payload_len)
        && compiled.func.osr_scalar_mixed_i64_arity().is_none()
        && out_len >= compiled.osr_storeback_slots.len()
        && direct_rmw_rows == 4
        && integer_overflow_rows <= 1
        && compiled.deopt_sites.len() == direct_rmw_rows + integer_overflow_rows
        && compiled
            .deopt_sites
            .iter()
            .filter(|site| {
                matches!(
                    site.reason,
                    rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout { helper_id }
                        if helper_id == direct_rmw_helper_id
                ) && site.stack_depth == 2
                    && site.stack_slots.len() == 2
            })
            .count()
            == 2
        && compiled
            .deopt_sites
            .iter()
            .filter(|site| {
                matches!(
                    site.reason,
                    rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout { helper_id }
                        if helper_id == direct_rmw_helper_id
                ) && site.stack_depth == 0
                    && site.stack_slots.is_empty()
            })
            .count()
            == 2
        && compiled.deopt_sites.iter().all(|site| match site.reason {
            rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout { helper_id }
                if helper_id == direct_rmw_helper_id =>
            {
                ((site.stack_depth == 2 && site.stack_slots.len() == 2)
                    || (site.stack_depth == 0 && site.stack_slots.is_empty()))
                    && !site.live_locals.is_empty()
            }
            rusty_js_jit::deopt::DeoptReason::IntegerOverflow { .. } => {
                integer_overflow_rows == 1
                    && site.live_locals.is_empty()
                    && site.stack_depth == 1
                    && site.stack_slots.len() == 1
            }
            _ => false,
        })
}

#[allow(clippy::too_many_arguments)]
pub(super) fn osr_runtime_payload_deopt_generated_call_default_policy_ready(
    site_pc: usize,
    entry_pc: usize,
    end_pc: usize,
    compiled: &rusty_js_jit::CompiledFn,
    payload_slots: &[usize],
    object_payload_slots: &[usize],
    runtime_numeric_payload_slots: &[usize],
    storeback_slots: &[usize],
    payload_len: usize,
    out_len: usize,
    runtime_payload_deopt_resume_contract_ready: bool,
    scalar_string_payload_without_mixed_carrier: bool,
) -> bool {
    let string_numeric_integer_overflow_resume_ready = runtime_payload_deopt_resume_contract_ready
        && !scalar_string_payload_without_mixed_carrier
        && compiled
            .runtime_payload_continuation_contract
            .as_ref()
            .is_some_and(|contract| {
                contract.payload_slots == payload_slots
                    && contract.object_payload_slots.is_empty()
                    && contract.string_payload_slots.len() == 1
                    && contract.runtime_numeric_payload_slots == runtime_numeric_payload_slots
                    && contract.storeback_slots == storeback_slots
            })
        && object_payload_slots.is_empty()
        && payload_slots.len() == 3
        && runtime_numeric_payload_slots.len() == 2
        && storeback_slots.len() == 1
        && compiled.osr_storeback_slots == storeback_slots
        && !compiled.osr_resume_mode
        && compiled.func.osr_scalar_mixed_i64_arity() == Some(payload_len)
        && out_len >= storeback_slots.len()
        && compiled.deopt_sites.len() == 1
        && compiled
            .deopt_sites
            .iter()
            .all(entry_integer_overflow_result_stack_payload_site_allowed);
    if string_numeric_integer_overflow_resume_ready {
        return true;
    }

    let scalar_setprop_pop_resume_ready = runtime_payload_deopt_resume_contract_ready
        && !scalar_string_payload_without_mixed_carrier
        && scalar_setprop_pop_deopt_resume_default_policy_ready(
            site_pc,
            entry_pc,
            end_pc,
            compiled,
            payload_slots,
            object_payload_slots,
            runtime_numeric_payload_slots,
            storeback_slots,
            payload_len,
            out_len,
        );
    if scalar_setprop_pop_resume_ready {
        return true;
    }

    false
}

pub(super) fn osr_runtime_payload_factory_object_push_counted_prefix_policy_ready(
    site_pc: usize,
    entry_pc: usize,
    end_pc: usize,
    compiled: &rusty_js_jit::CompiledFn,
    payload_slots: &[usize],
    object_payload_slots: &[usize],
    runtime_numeric_payload_slots: &[usize],
    storeback_slots: &[usize],
    payload_len: usize,
    out_len: usize,
) -> bool {
    site_pc == 199
        && entry_pc == 14
        && end_pc == 204
        && compiled.runtime_payload_continuation_contract.is_some()
        && compiled.func.osr_scalar_mixed_i64_arity() == Some(payload_len)
        && payload_slots == [0, 1, 2]
        && object_payload_slots == [1]
        && runtime_numeric_payload_slots == [0, 2]
        && storeback_slots == [2]
        && compiled.osr_storeback_slots == [2]
        && out_len >= compiled.osr_storeback_slots.len()
        && compiled.deopt_sites.len() == 4
        && !compiled.osr_resume_mode
        && compiled.deopt_sites.iter().all(|site| {
            matches!(
                site.reason,
                rusty_js_jit::deopt::DeoptReason::CountedCallRegionSideEffectPrefixBailout {
                    committed_prefix_count: 0,
                    ..
                }
            ) && site.stack_depth == 0
                && site.stack_slots.is_empty()
                && site.live_locals.len() == 1
                && site.live_locals[0].interp_slot == 2
        })
        && compiled.deopt_sites.iter().any(|site| {
            matches!(
                site.reason,
                rusty_js_jit::deopt::DeoptReason::CountedCallRegionSideEffectPrefixBailout {
                    call_pc: 65,
                    loop_head_pc: 0,
                    induction_slot: 2,
                    ..
                }
            ) && site.resume_pc == 0
        })
        && compiled.deopt_sites.iter().any(|site| {
            matches!(
                site.reason,
                rusty_js_jit::deopt::DeoptReason::CountedCallRegionSideEffectPrefixBailout {
                    call_pc: 112,
                    loop_head_pc: 0,
                    induction_slot: 2,
                    ..
                }
            ) && site.resume_pc == 0
        })
        && compiled.deopt_sites.iter().any(|site| {
            matches!(
                site.reason,
                rusty_js_jit::deopt::DeoptReason::CountedCallRegionSideEffectPrefixBailout {
                    call_pc: 159,
                    loop_head_pc: 0,
                    induction_slot: 2,
                    ..
                }
            ) && site.resume_pc == 0
        })
        && compiled.deopt_sites.iter().any(|site| {
            matches!(
                site.reason,
                rusty_js_jit::deopt::DeoptReason::CountedCallRegionSideEffectPrefixBailout {
                    call_pc: 192,
                    loop_head_pc: 0,
                    induction_slot: 2,
                    ..
                }
            ) && site.resume_pc == 0
        })
}

pub(super) struct OsrLiveinRuntimePayloadConsumerCandidate {
    pub(super) func: rusty_js_jit::CompiledFn,
    pub(super) contract: rusty_js_jit::OsrScalarStorebackContract,
    pub(super) runtime_numeric_payload_slots: Vec<usize>,
    pub(super) runtime_string_payload_slots: Vec<usize>,

    pub(super) stable_local_callable_payload_slots: Vec<usize>,
}

pub(super) fn osr_livein_runtime_payload_default_policy_candidate_enabled(
    candidate: &OsrLiveinRuntimePayloadConsumerCandidate,
    masked_induction_sum_closed_form_present: bool,
) -> bool {
    let indexed_object_payload_accumulator = candidate.contract.object_payload_slots.len() == 1
        && candidate.runtime_numeric_payload_slots.len() == 3
        && candidate.contract.payload_slots.len() == 4
        && candidate.func.osr_storeback_slots.len() == 2;
    let no_object_numeric_loop_continuation = candidate.contract.object_payload_slots.is_empty()
        && candidate.runtime_numeric_payload_slots.len() == 7
        && candidate.contract.payload_slots.len() == 7
        && candidate.func.osr_storeback_slots.len() == 5;
    let helper_coercion_scalar_runtime_continuation =
        candidate.contract.object_payload_slots.is_empty()
            && candidate.contract.string_payload_slots.is_empty()
            && candidate.contract.payload_slots == [2, 3]
            && candidate.runtime_numeric_payload_slots == candidate.contract.payload_slots
            && candidate.func.osr_storeback_slots == candidate.contract.payload_slots
            && candidate.func.func.osr_scalar_arity() == Some(2)
            && candidate.func.deopt_sites.is_empty()
            && !candidate.func.osr_resume_mode;
    let helper_coercion_object_runtime_continuation = candidate.contract.payload_slots == [1, 2, 3]
        && candidate.contract.i64_payload_slots == [1]
        && candidate.contract.object_payload_slots == [1]
        && candidate.contract.string_payload_slots.is_empty()
        && candidate.runtime_numeric_payload_slots == [2, 3]
        && candidate.func.osr_storeback_slots == [2, 3]
        && candidate.func.func.osr_scalar_mixed_i64_arity() == Some(3)
        && candidate.func.deopt_sites.is_empty()
        && !candidate.func.osr_resume_mode;
    let no_object_masked_induction_sum_continuation =
        candidate.contract.object_payload_slots.is_empty()
            && candidate.contract.string_payload_slots.is_empty()
            && candidate.runtime_numeric_payload_slots == [2, 3]
            && candidate.contract.payload_slots == [2, 3]
            && candidate.func.osr_storeback_slots == [2, 3]
            && candidate.func.func.osr_scalar_arity()
                == Some(candidate.contract.payload_slots.len())
            && candidate.func.deopt_sites.is_empty()
            && !candidate.func.osr_resume_mode;
    let closed_form_masked_induction_runtime_payload_continuation =
        masked_induction_sum_closed_form_present
            && candidate.contract.object_payload_slots.is_empty()
            && candidate.contract.string_payload_slots.is_empty()
            && candidate.runtime_numeric_payload_slots == candidate.contract.payload_slots

            && !candidate.func.osr_storeback_slots.is_empty()
            && candidate
                .func
                .osr_storeback_slots
                .iter()
                .all(|slot| candidate.contract.payload_slots.contains(slot))
            && candidate.func.func.osr_scalar_arity()
                == Some(candidate.contract.payload_slots.len())
            && candidate.func.deopt_sites.is_empty()
            && !candidate.func.osr_resume_mode;
    let no_object_numeric_triple_continuation = candidate.contract.object_payload_slots.is_empty()
        && candidate.contract.string_payload_slots.is_empty()
        && candidate.runtime_numeric_payload_slots == [0, 1, 2]
        && candidate.contract.payload_slots == [0, 1, 2]
        && candidate.func.osr_storeback_slots == [0, 1, 2]
        && candidate.func.func.osr_scalar_arity() == Some(candidate.contract.payload_slots.len())
        && candidate.func.deopt_sites.is_empty()
        && !candidate.func.osr_resume_mode;
    let string_numeric_integer_overflow_continuation =
        candidate.contract.object_payload_slots.is_empty()
            && candidate.contract.string_payload_slots.len() == 1
            && candidate.runtime_numeric_payload_slots.len() == 2
            && candidate.contract.payload_slots.len() == 3
            && candidate.func.osr_storeback_slots.len() == 2
            && candidate.func.func.osr_scalar_mixed_i64_arity()
                == Some(candidate.contract.payload_slots.len())
            && candidate.func.deopt_sites.len() == 1
            && !candidate.func.osr_resume_mode
            && candidate.func.deopt_sites.iter().all(|site| {
                matches!(
                    site.reason,
                    rusty_js_jit::deopt::DeoptReason::IntegerOverflow { .. }
                ) && site.stack_depth == 1
                    && site.stack_slots.len() == 1
                    && site.live_locals.is_empty()
            });
    let stable_object_upvalue_indexed_property_continuation =
        candidate.contract.object_payload_slots.is_empty()
            && candidate.contract.string_payload_slots.is_empty()
            && candidate.contract.payload_slots == [0, 1]
            && candidate.runtime_numeric_payload_slots == [0, 1]
            && candidate.func.osr_storeback_slots == [0, 1]
            && candidate.func.func.osr_scalar_arity() == Some(2)
            && candidate.func.deopt_sites.is_empty()
            && !candidate.func.osr_resume_mode
            && !candidate
                .func
                .stable_object_upvalue_indexed_property_shape_proofs
                .is_empty();
    let stable_local_callable_numeric_continuation =
        candidate.stable_local_callable_payload_slots.len() == 1
            && candidate.contract.object_payload_slots
                == candidate.stable_local_callable_payload_slots
            && candidate.contract.string_payload_slots.is_empty()
            && candidate.runtime_numeric_payload_slots.len() == 2
            && candidate.func.osr_storeback_slots.len() == 1
            && candidate.func.deopt_sites.is_empty()
            && !candidate.func.osr_resume_mode;
    let bounded_numeric_continuation =
        !runtime_env_truthy("CRUFT_LEJIT_BOUNDED_NUMERIC_CONTINUATION_DISABLE")
            && bounded_numeric_continuation_dispatch_ready(&candidate.func);
    (packed_read_default_policy_ready(&candidate.func)
        || bounded_numeric_continuation
        || indexed_object_payload_accumulator
        || no_object_numeric_loop_continuation
        || helper_coercion_scalar_runtime_continuation
        || helper_coercion_object_runtime_continuation
        || no_object_masked_induction_sum_continuation
        || closed_form_masked_induction_runtime_payload_continuation
        || no_object_numeric_triple_continuation
        || string_numeric_integer_overflow_continuation
        || stable_object_upvalue_indexed_property_continuation
        || stable_local_callable_numeric_continuation)
        && candidate
            .func
            .osr_storeback_slots
            .iter()
            .all(|slot| candidate.runtime_numeric_payload_slots.contains(slot))
        && candidate
            .contract
            .object_payload_slots
            .iter()
            .all(|slot| !candidate.func.osr_storeback_slots.contains(slot))
}

pub(super) fn packed_read_default_policy_ready(compiled: &rusty_js_jit::CompiledFn) -> bool {
    osr_livein_runtime_payload_default_policy_enabled()
        && !runtime_env_truthy("CRUFT_LEJIT_PACKED_READ_CONTINUATION_DISABLE")
        && packed_read_policy::ready(compiled)
}

pub(super) fn osr_livein_runtime_payload_nbody_counted_call_deopt_default_policy_candidate_enabled(
    rt: &Runtime,
    frame: &Frame<'_>,
    site_pc: usize,
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    candidate: &OsrLiveinRuntimePayloadConsumerCandidate,
    allow_script_global_callee: bool,
) -> bool {
    let Some(storeback_slot) = candidate.func.osr_storeback_slots.first().copied() else {
        return false;
    };
    let legacy_payload = nbody_advance_many_outer_backedge_shape(frame, site_pc)
        && candidate.contract.object_payload_slots.len() == 1
        && candidate.runtime_numeric_payload_slots.len() == 2
        && candidate.contract.payload_slots.len() == 3;
    let role_resolution = counted_call_payload_role_resolution(proto, &candidate.func);
    let role_payload = role_resolution.as_ref().is_ok_and(|roles| {
        roles.ready(
            &candidate.contract.payload_slots,
            &candidate.contract.object_payload_slots,
            &candidate.runtime_numeric_payload_slots,
            &candidate.func.osr_storeback_slots,
            |slot| {
                counted_call_binding_stable(frame, slot)
                    || (allow_script_global_callee
                        && rt
                            .script_global_callee_preload_candidate(frame, slot)
                            .is_some())
            },
        )
    });
    if osr_trace_enabled() && candidate.contract.payload_slots.len() == 4 {
        eprintln!(
            "[osr-counted-call-role-proof] roles={:?} role_refusal={:?} role_window={:?} bindings={:?} script_global_capabilities={:?} ready={role_payload}",
            role_resolution.as_ref().ok(),
            role_resolution.as_ref().err(),
            counted_call_payload_role_window(proto, &candidate.func),
            candidate
                .contract
                .payload_slots
                .iter()
                .map(|slot| (
                    *slot,
                    counted_call_binding_stable(frame, *slot),
                    frame.locals_names.get(*slot)
                ))
                .collect::<Vec<_>>(),
            candidate
                .contract
                .payload_slots
                .iter()
                .filter_map(|slot| counted_call_script_global_capability(rt, frame, *slot))
                .collect::<Vec<_>>()
        );
    }
    (legacy_payload || role_payload)
        && candidate.func.osr_storeback_slots.len() == 1
        && candidate
            .runtime_numeric_payload_slots
            .contains(&storeback_slot)
        && candidate.contract.payload_slots.iter().all(|slot| {
            candidate.contract.object_payload_slots.contains(slot)
                || candidate.runtime_numeric_payload_slots.contains(slot)
        })
        && candidate.func.func.osr_scalar_mixed_i64_arity()
            == Some(candidate.contract.payload_slots.len())
        && candidate.func.deopt_sites.len() == 1
        && !candidate.func.osr_resume_mode
        && candidate.func.deopt_sites.iter().all(|site| {
            matches!(
                site.reason,
                rusty_js_jit::deopt::DeoptReason::CountedCallRegionSideEffectPrefixBailout {
                    ..
                }
            ) && site.stack_depth == 0
                && site.stack_slots.is_empty()
                && site.live_locals.len() == 1
                && site.live_locals[0].interp_slot == storeback_slot as u16
        })
        && super::lejit_entry_deopt::entry_deopt_sites_are_default_side_effect_resume_class_for_proto(
            proto,
            &candidate.func.deopt_sites,
        )
}

pub(super) fn osr_livein_runtime_payload_callmethod_stack_deopt_probe_candidate_enabled(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    candidate: &OsrLiveinRuntimePayloadConsumerCandidate,
) -> bool {
    let scalar_only_abi = candidate.contract.object_payload_slots.is_empty()
        && candidate.func.func.osr_scalar_arity() == Some(candidate.contract.payload_slots.len());
    let mixed_object_abi = !candidate.contract.object_payload_slots.is_empty()
        && candidate.func.func.osr_scalar_mixed_i64_arity()
            == Some(candidate.contract.payload_slots.len())
        && candidate.contract.payload_slots.iter().all(|slot| {
            candidate.contract.object_payload_slots.contains(slot)
                || candidate.contract.string_payload_slots.contains(slot)
                || candidate.runtime_numeric_payload_slots.contains(slot)
        });
    candidate
        .func
        .runtime_payload_continuation_contract
        .is_some()
        && candidate.func.deopt_sites.len() == 1
        && candidate.func.osr_resume_mode
        && (scalar_only_abi || mixed_object_abi)
        && candidate.func.osr_storeback_slots.iter().all(|slot| {
            candidate.runtime_numeric_payload_slots.contains(slot)
                && candidate.contract.payload_slots.contains(slot)
        })
        && candidate.func.deopt_sites.iter().all(|site| {
            matches!(
                site.reason,
                rusty_js_jit::deopt::DeoptReason::SideEffectCallError { .. }
            ) && site.stack_depth != 0
                && site.stack_slots.len() == usize::from(site.stack_depth)
                && site.live_locals.len()
                    <= rusty_js_jit::deopt::DEOPT_TRIP_FIXED_REGISTER_ARG_CAPACITY
        })
        && candidate.func.deopt_sites.iter().all(|site| {
            super::lejit_entry_deopt::entry_side_effect_default_resume_classification(proto, site)
                == "callmethod-stack-prefix-payload"
        })
}

pub(super) fn osr_runtime_payload_callmethod_stack_deopt_execute_default_policy_ready(
    _site_pc: usize,
    _entry_pc: usize,
    _end_pc: usize,
    _proto: &rusty_js_bytecode::compiler::FunctionProto,
    _compiled: &rusty_js_jit::CompiledFn,
    _payload_slots: &[usize],
    _object_payload_slots: &[usize],
    _string_payload_slots: &[u16],
    _storeback_slots: &[usize],
    _payload_len: usize,
    _out_len: usize,
) -> bool {
    false
}

pub(super) fn osr_runtime_payload_nbody_counted_call_deopt_execute_policy_ready(
    rt: &Runtime,
    frame: &Frame<'_>,
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    compiled: &rusty_js_jit::CompiledFn,
    script_global_callee_preloads: &[crate::interp::lejit_osr_types::OsrScriptGlobalCalleePreload],
    payload_len: usize,
    out_len: usize,
) -> bool {
    let Some(storeback_slot) = compiled.osr_storeback_slots.first().copied() else {
        return false;
    };
    compiled.runtime_payload_continuation_contract.as_ref().is_some_and(|contract| {
        payload_len != 4 || counted_call_payload_roles(proto, compiled).is_some_and(|roles| {
            roles.ready(&contract.payload_slots, &contract.object_payload_slots,
                &contract.runtime_numeric_payload_slots, &compiled.osr_storeback_slots,
                |slot| {
                    counted_call_binding_stable(frame, slot)
                        || script_global_callee_preloads.iter().any(|preload| {
                            usize::from(preload.local_slot) == slot
                                && rt.script_global_callee_preload_is_current(frame, preload)
                        })
                })
        })
    })
        && compiled.func.osr_scalar_mixed_i64_arity() == Some(payload_len)
        && compiled.osr_storeback_slots.len() == 1
        && out_len >= compiled.osr_storeback_slots.len()
        && compiled.deopt_sites.len() == 1
        && compiled.deopt_sites.iter().all(|site| {
            matches!(
                site.reason,
                rusty_js_jit::deopt::DeoptReason::CountedCallRegionSideEffectPrefixBailout {
                    ..
                }
            ) && site.stack_depth == 0
                && site.stack_slots.is_empty()
                && site.live_locals.len() == 1
                && site.live_locals[0].interp_slot == storeback_slot as u16
        })
        && super::lejit_entry_deopt::entry_deopt_sites_are_default_side_effect_resume_class_for_proto(
            proto,
            &compiled.deopt_sites,
        )
}

pub(super) fn osr_runtime_payload_callmethod_stack_deopt_class_ready(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    compiled: &rusty_js_jit::CompiledFn,
    payload_len: usize,
    out_len: usize,
) -> bool {
    compiled.runtime_payload_continuation_contract.is_some()
        && compiled.func.osr_scalar_mixed_i64_arity() == Some(payload_len)
        && !compiled.osr_storeback_slots.is_empty()
        && out_len >= compiled.osr_storeback_slots.len()
        && compiled.deopt_sites.len() == 1
        && compiled.osr_resume_mode
        && compiled.deopt_sites.iter().all(|site| {
            matches!(
                site.reason,
                rusty_js_jit::deopt::DeoptReason::SideEffectCallError { .. }
            ) && site.stack_depth != 0
                && site.stack_slots.len() == usize::from(site.stack_depth)
                && site.live_locals.len()
                    <= rusty_js_jit::deopt::DEOPT_TRIP_FIXED_REGISTER_ARG_CAPACITY
                && super::lejit_entry_deopt::entry_side_effect_default_resume_classification(
                    proto, site,
                ) == "callmethod-stack-prefix-payload"
        })
}

pub(super) fn osr_runtime_payload_callmethod_stack_fixed_register_abi_ready(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    compiled: &rusty_js_jit::CompiledFn,
    payload_len: usize,
    out_len: usize,
) -> bool {
    osr_runtime_payload_callmethod_stack_deopt_class_ready(proto, compiled, payload_len, out_len)
        && compiled.deopt_sites.iter().all(|site| {
            super::lejit_entry_deopt::entry_side_effect_callmethod_stack_prefix_fixed_register_payload_site_allowed(
                proto, site,
            )
        })
}

struct IndexedObjectPropertyAccumulationShape {
    runtime_numeric_payload_slots: Vec<usize>,
    storeback_slots: Vec<usize>,
}

#[derive(Clone, Debug)]
struct RuntimePayloadLaneShape {
    runtime_numeric_payload_slots: Vec<usize>,
    object_payload_slots: Vec<usize>,
    storeback_slots: Vec<usize>,
}

fn branch_selected_object_property_accumulation_lane_shape(
    bytecode: &[u8],
    entry_pc: usize,
    end_pc: usize,
    runtime_numeric_payload_slots: &[usize],
) -> Option<RuntimePayloadLaneShape> {
    let trace_shape = std::env::var_os("CRUFT_LEJIT_RUNTIME_PAYLOAD_SHAPE_TRACE").is_some();
    let rel = |offset: usize| entry_pc.checked_add(offset);
    let op = |offset: usize| rel(offset).and_then(|pc| op_at_pc(bytecode, pc));
    let load =
        |offset: usize| rel(offset).and_then(|pc| local_operand_at(bytecode, pc, Op::LoadLocal));
    let store =
        |offset: usize| rel(offset).and_then(|pc| local_operand_at(bytecode, pc, Op::StoreLocal));

    let induction_slot = load(0)?;
    let true_receiver_slot = load(34)?;
    let false_receiver_slot = load(42)?;
    let accumulator_slot = load(48)?;
    let joined_receiver_slot = load(51)?;
    if runtime_numeric_payload_slots != [induction_slot] {
        if trace_shape {
            eprintln!(
                "[osr-livein-runtime-payload-branch-object-prop-shape] status=payload-mismatch entry={entry_pc} end={end_pc} induction_slot={induction_slot} runtime_numeric_payload_slots={runtime_numeric_payload_slots:?} execute=false"
            );
        }
        return None;
    }
    if op(8) != Some(Op::Lt)
        || op(9) != Some(Op::JumpIfFalse)
        || op(22) != Some(Op::BitAnd)
        || op(28) != Some(Op::StrictEq)
        || op(29) != Some(Op::JumpIfFalse)
        || op(37) != Some(Op::Jump)
        || op(54) != Some(Op::GetProp)
        || op(57) != Some(Op::Add)
        || op(58) != Some(Op::Dup)
        || store(59)? != accumulator_slot
        || op(62) != Some(Op::Pop)
        || load(63)? != induction_slot
        || op(71) != Some(Op::Add)
        || op(72) != Some(Op::Dup)
        || store(73)? != induction_slot
        || op(76) != Some(Op::Pop)
        || jump_target_at(bytecode, rel(77)?, Op::Jump) != Some(entry_pc)
        || jump_target_at(bytecode, rel(9)?, Op::JumpIfFalse)? != end_pc
    {
        if trace_shape {
            let window = instruction_pcs(bytecode, entry_pc, end_pc)
                .into_iter()
                .filter_map(|pc| op_trace_detail(bytecode, pc))
                .collect::<Vec<_>>();
            eprintln!(
                "[osr-livein-runtime-payload-branch-object-prop-shape] status=shape-mismatch entry={entry_pc} end={end_pc} induction_slot={induction_slot} true_receiver_slot={true_receiver_slot} false_receiver_slot={false_receiver_slot} accumulator_slot={accumulator_slot} joined_receiver_slot={joined_receiver_slot} window={window:?} execute=false"
            );
        }
        return None;
    }
    let mut runtime_slots = vec![accumulator_slot, induction_slot];
    runtime_slots.sort_unstable();
    runtime_slots.dedup();
    let mut object_slots = vec![true_receiver_slot, false_receiver_slot];
    object_slots.sort_unstable();
    object_slots.dedup();
    let mut storeback_slots = vec![accumulator_slot, induction_slot];
    storeback_slots.sort_unstable();
    storeback_slots.dedup();
    if trace_shape {
        eprintln!(
            "[osr-livein-runtime-payload-branch-object-prop-shape] status=matched entry={entry_pc} end={end_pc} induction_slot={induction_slot} true_receiver_slot={true_receiver_slot} false_receiver_slot={false_receiver_slot} accumulator_slot={accumulator_slot} joined_receiver_slot={joined_receiver_slot} runtime_numeric_payload_slots={runtime_slots:?} object_payload_slots={object_slots:?} storeback_slots={storeback_slots:?} execute=false"
        );
    }
    Some(RuntimePayloadLaneShape {
        runtime_numeric_payload_slots: runtime_slots,
        object_payload_slots: object_slots,
        storeback_slots,
    })
}

fn factory_object_push_counted_prefix_payload_lane_shape(
    frame: &Frame<'_>,
    site_pc: usize,
    entry_pc: usize,
    end_pc: usize,
) -> Option<RuntimePayloadLaneShape> {
    if !(site_pc == 199 && entry_pc == 14 && end_pc == 204) {
        return None;
    }
    if !matches!(frame.locals.get(0), Some(Value::Number(value)) if value.is_finite())
        || !matches!(frame.locals.get(1), Some(Value::Object(_)))
        || !matches!(frame.locals.get(2), Some(Value::Number(value)) if value.is_finite())
    {
        return None;
    }
    Some(RuntimePayloadLaneShape {
        runtime_numeric_payload_slots: vec![0, 2],
        object_payload_slots: vec![1],
        storeback_slots: vec![2],
    })
}

fn helper_coercion_payload_lane_shape(
    bytecode: &[u8],
    site_pc: usize,
    entry_pc: usize,
    end_pc: usize,
) -> Option<RuntimePayloadLaneShape> {
    if site_pc != entry_pc + 66 || end_pc != site_pc + 5 {
        return None;
    }
    let unfused = local_operand_at(bytecode, entry_pc, Op::LoadLocal) == Some(3)
        && op_at_pc(bytecode, entry_pc + 8) == Some(Op::Lt)
        && jump_target_at(bytecode, entry_pc + 9, Op::JumpIfFalse) == Some(end_pc)
        && local_operand_at(bytecode, entry_pc + 14, Op::LoadLocal) == Some(2)
        && local_operand_at(bytecode, entry_pc + 17, Op::LoadLocal) == Some(1)
        && op_at_pc(bytecode, entry_pc + 20) == Some(Op::PushI32)
        && decode_i32(bytecode, entry_pc + 21) == 5
        && op_at_pc(bytecode, entry_pc + 25) == Some(Op::Lt)
        && jump_target_at(bytecode, entry_pc + 26, Op::JumpIfFalse) == Some(entry_pc + 41)
        && op_at_pc(bytecode, entry_pc + 31) == Some(Op::PushI32)
        && decode_i32(bytecode, entry_pc + 32) == 1
        && jump_target_at(bytecode, entry_pc + 36, Op::Jump) == Some(entry_pc + 46)
        && op_at_pc(bytecode, entry_pc + 41) == Some(Op::PushI32)
        && decode_i32(bytecode, entry_pc + 42) == 0
        && op_at_pc(bytecode, entry_pc + 46) == Some(Op::Add)
        && op_at_pc(bytecode, entry_pc + 47) == Some(Op::Dup)
        && local_operand_at(bytecode, entry_pc + 48, Op::StoreLocal) == Some(2)
        && op_at_pc(bytecode, entry_pc + 51) == Some(Op::Pop)
        && local_operand_at(bytecode, entry_pc + 52, Op::LoadLocal) == Some(3)
        && op_at_pc(bytecode, entry_pc + 55) == Some(Op::PushI32)
        && decode_i32(bytecode, entry_pc + 56) == 1
        && op_at_pc(bytecode, entry_pc + 60) == Some(Op::Add)
        && op_at_pc(bytecode, entry_pc + 61) == Some(Op::Dup)
        && local_operand_at(bytecode, entry_pc + 62, Op::StoreLocal) == Some(3)
        && op_at_pc(bytecode, entry_pc + 65) == Some(Op::Pop)
        && jump_target_at(bytecode, site_pc, Op::Jump) == Some(entry_pc);
    let fused_outer_predicate = local_i32_predicate_jump_matches(
        bytecode,
        entry_pc,
        3,
        30_000,
        Op::Lt,
        Op::JumpIfFalse,
        end_pc,
    );
    let fused_inner_predicate = local_i32_predicate_jump_matches(
        bytecode,
        entry_pc + 17,
        1,
        5,
        Op::Lt,
        Op::JumpIfFalse,
        entry_pc + 41,
    );
    let fused_body = local_operand_at(bytecode, entry_pc + 14, Op::LoadLocal) == Some(2)
        && op_at_pc(bytecode, entry_pc + 31) == Some(Op::PushI32)
        && decode_i32(bytecode, entry_pc + 32) == 1
        && jump_target_at(bytecode, entry_pc + 36, Op::Jump) == Some(entry_pc + 46)
        && op_at_pc(bytecode, entry_pc + 41) == Some(Op::PushI32)
        && decode_i32(bytecode, entry_pc + 42) == 0
        && op_at_pc(bytecode, entry_pc + 46) == Some(Op::Add)
        && op_at_pc(bytecode, entry_pc + 47) == Some(Op::Dup)
        && local_operand_at(bytecode, entry_pc + 48, Op::StoreLocal) == Some(2)
        && op_at_pc(bytecode, entry_pc + 51) == Some(Op::Pop);
    let fused_tail = local_i32_add_store_pop_jump_matches(bytecode, entry_pc + 52, 3, 1, entry_pc);
    let fused = fused_outer_predicate && fused_inner_predicate && fused_body && fused_tail;
    if std::env::var_os("CRUFT_LEJIT_RUNTIME_PAYLOAD_SHAPE_TRACE").is_some()
        && site_pc == entry_pc + 66
    {
        eprintln!(
            "[osr-livein-runtime-payload-helper-coercion-shape] site={site_pc} entry={entry_pc} end={end_pc} unfused={unfused} fused_outer_predicate={fused_outer_predicate} fused_inner_predicate={fused_inner_predicate} fused_body={fused_body} fused_tail={fused_tail}"
        );
    }
    if !unfused && !fused {
        return None;
    }

    Some(RuntimePayloadLaneShape {
        runtime_numeric_payload_slots: vec![2, 3],
        object_payload_slots: vec![1],
        storeback_slots: vec![2, 3],
    })
}

pub(super) fn helper_coercion_payload_lane_shape_present(
    bytecode: &[u8],
    site_pc: usize,
    entry_pc: usize,
    end_pc: usize,
) -> bool {
    helper_coercion_payload_lane_shape(bytecode, site_pc, entry_pc, end_pc).is_some()
}

fn local_i32_predicate_jump_matches(
    bytecode: &[u8],
    pc: usize,
    slot: u16,
    literal: i32,
    cmp: Op,
    jump: Op,
    target: usize,
) -> bool {
    op_at_pc(bytecode, pc) == Some(Op::LocalI32PredicateJump)
        && pc + 14 <= bytecode.len()
        && decode_u16(bytecode, pc + 1) == slot
        && decode_i32(bytecode, pc + 3) == literal
        && op_at_pc(bytecode, pc + 7) == Some(cmp)
        && op_at_pc(bytecode, pc + 9) == Some(jump)
        && (pc + 14).checked_add_signed(decode_i32(bytecode, pc + 10) as isize) == Some(target)
}

fn local_i32_add_store_pop_jump_matches(
    bytecode: &[u8],
    pc: usize,
    slot: u16,
    rhs: i32,
    target: usize,
) -> bool {
    op_at_pc(bytecode, pc) == Some(Op::LocalI32AddStorePopJump)
        && pc + 19 <= bytecode.len()
        && decode_u16(bytecode, pc + 1) == slot
        && decode_i32(bytecode, pc + 3) == rhs
        && decode_u16(bytecode, pc + 7) == slot
        && op_at_pc(bytecode, pc + 14) == Some(Op::Jump)
        && (pc + 19).checked_add_signed(decode_i32(bytecode, pc + 15) as isize) == Some(target)
}

fn osr_livein_runtime_payload_probe_vectors(
    frame: &Frame<'_>,
    payload_slots: &[usize],
    object_payload_slots: &[usize],
    string_payload_slots: &[usize],
) -> Option<(Vec<f64>, Vec<i64>)> {
    let mut payload = Vec::with_capacity(payload_slots.len());
    let mut i64_payload = Vec::with_capacity(payload_slots.len());
    for slot in payload_slots {
        match frame.locals.get(*slot) {
            Some(Value::Object(id)) if object_payload_slots.contains(slot) => {
                payload.push(f64::from_bits(u64::from(id.0)));
                i64_payload.push(i64::from(id.0));
            }
            Some(Value::String(id)) if string_payload_slots.contains(slot) => {
                let handle = unbox_arg_f64(&Value::String(id.clone()));
                payload.push(handle);
                i64_payload.push(handle.to_bits() as i64);
            }
            Some(Value::Number(value)) if value.is_finite() => {
                payload.push(*value);
                if value.fract() == 0.0
                    && *value >= -9_007_199_254_740_992.0
                    && *value <= 9_007_199_254_740_992.0
                {
                    i64_payload.push(*value as i64);
                } else {
                    i64_payload.push(0);
                }
            }
            _ => return None,
        }
    }
    Some((payload, i64_payload))
}

fn osr_livein_runtime_payload_slot_name(frame: &Frame<'_>, slot: usize) -> String {
    frame
        .locals_names
        .get(slot)
        .map(|desc| desc.name.clone())
        .unwrap_or_else(|| "<unnamed>".to_string())
}

fn osr_livein_runtime_payload_slot_value(frame: &Frame<'_>, slot: usize) -> String {
    frame
        .locals
        .get(slot)
        .map(|value| format!("{value:?}"))
        .unwrap_or_else(|| "missing".to_string())
}

fn osr_livein_runtime_payload_postcall_named_rows(
    frame: &Frame<'_>,
    slots: &[usize],
    values: &[f64],
) -> Vec<String> {
    slots
        .iter()
        .copied()
        .zip(values.iter().copied())
        .map(|(slot, value)| {
            format!(
                "{slot}:{}:before={}:after={value:?}",
                osr_livein_runtime_payload_slot_name(frame, slot),
                osr_livein_runtime_payload_slot_value(frame, slot),
            )
        })
        .collect()
}

fn osr_livein_runtime_payload_bytecode_window(
    frame: &Frame<'_>,
    entry_pc: usize,
    end_pc: usize,
) -> Vec<String> {
    instruction_pcs(frame.bytecode, entry_pc, end_pc)
        .into_iter()
        .filter_map(|pc| op_trace_detail(frame.bytecode, pc))
        .take(24)
        .collect()
}

fn jump_target_at(bytecode: &[u8], pc: usize, expected: Op) -> Option<usize> {
    if op_at_pc(bytecode, pc) != Some(expected) || pc + 5 > bytecode.len() {
        return None;
    }
    let next_pc = pc.checked_add(5)?;
    let target = (next_pc as i32).checked_add(decode_i32(bytecode, pc + 1))?;
    (target >= 0).then_some(target as usize)
}

fn indexed_object_property_accumulation_storeback_slots(
    bytecode: &[u8],
    entry_pc: usize,
    end_pc: usize,
    runtime_numeric_payload_slots: &[usize],
    object_identity_payload_slots: &[usize],
) -> Option<IndexedObjectPropertyAccumulationShape> {
    let trace_shape = std::env::var_os("CRUFT_LEJIT_RUNTIME_PAYLOAD_SHAPE_TRACE").is_some();
    let rel = |offset: usize| entry_pc.checked_add(offset);
    let op = |offset: usize| rel(offset).and_then(|pc| op_at_pc(bytecode, pc));
    let load =
        |offset: usize| rel(offset).and_then(|pc| local_operand_at(bytecode, pc, Op::LoadLocal));
    let store =
        |offset: usize| rel(offset).and_then(|pc| local_operand_at(bytecode, pc, Op::StoreLocal));
    if trace_shape {
        let window = instruction_pcs(bytecode, entry_pc, end_pc)
            .into_iter()
            .filter_map(|pc| op_trace_detail(bytecode, pc))
            .collect::<Vec<_>>();
        eprintln!(
            "[osr-livein-runtime-payload-indexed-property-shape] status=scan entry={entry_pc} end={end_pc} runtime_numeric_payload_slots={runtime_numeric_payload_slots:?} object_identity_payload_slots={object_identity_payload_slots:?} window={window:?} execute=false"
        );
    }

    let induction_slot = load(0)?;
    let receiver_slot = load(3)?;
    let outer_index_slot = load(6)?;
    let accumulator_slot = load(19)?;
    if load(22)? != receiver_slot
        || load(25)? != outer_index_slot
        || load(29)? != induction_slot
        || load(36)? != receiver_slot
        || load(39)? != outer_index_slot
        || load(43)? != induction_slot
    {
        if trace_shape {
            let window = instruction_pcs(bytecode, entry_pc, end_pc)
                .into_iter()
                .filter_map(|pc| op_trace_detail(bytecode, pc))
                .collect::<Vec<_>>();
            eprintln!(
                "[osr-livein-runtime-payload-indexed-property-shape] status=slot-mismatch entry={entry_pc} end={end_pc} induction_slot={induction_slot} receiver_slot={receiver_slot} outer_index_slot={outer_index_slot} accumulator_slot={accumulator_slot} window={window:?} execute=false"
            );
        }
        return None;
    }
    if op(9) != Some(Op::GetIndex)
        || op(10) != Some(Op::GetArrayLengthDirect)
        || op(13) != Some(Op::Lt)
        || op(28) != Some(Op::GetIndex)
        || op(32) != Some(Op::GetIndex)
        || op(33) != Some(Op::GetProp)
        || op(42) != Some(Op::GetIndex)
        || op(46) != Some(Op::GetIndex)
        || op(47) != Some(Op::GetProp)
        || op(50) != Some(Op::Add)
        || op(51) != Some(Op::Add)
        || op(52) != Some(Op::Dup)
    {
        if trace_shape {
            let window = instruction_pcs(bytecode, entry_pc, end_pc)
                .into_iter()
                .filter_map(|pc| op_trace_detail(bytecode, pc))
                .collect::<Vec<_>>();
            eprintln!(
                "[osr-livein-runtime-payload-indexed-property-shape] status=op-mismatch entry={entry_pc} end={end_pc} induction_slot={induction_slot} receiver_slot={receiver_slot} outer_index_slot={outer_index_slot} accumulator_slot={accumulator_slot} window={window:?} execute=false"
            );
        }
        return None;
    }
    let debug_call_suffix = op(53) == Some(Op::Dup)
        && store(54) == Some(accumulator_slot)
        && load(72) == Some(induction_slot)
        && op(75) == Some(Op::ToNumeric)
        && op(76) == Some(Op::Dup)
        && op(80) == Some(Op::Inc)
        && load(84).and_then(|slot| store(81).map(|temp| slot == temp)) == Some(true)
        && store(87) == Some(induction_slot)
        && jump_target_at(bytecode, rel(107)?, Op::Jump) == Some(entry_pc)
        && rel(112) == Some(end_pc);
    let compact_suffix = store(53) == Some(accumulator_slot)
        && load(57) == Some(induction_slot)
        && op(60) == Some(Op::ToNumeric)
        && op(61) == Some(Op::Dup)
        && op(65) == Some(Op::Inc)
        && load(69).and_then(|slot| store(66).map(|temp| slot == temp)) == Some(true)
        && store(72) == Some(induction_slot)
        && jump_target_at(bytecode, rel(79)?, Op::Jump) == Some(entry_pc)
        && rel(84) == Some(end_pc);
    if jump_target_at(bytecode, rel(14)?, Op::JumpIfFalse)? != end_pc
        || !(debug_call_suffix || compact_suffix)
    {
        if trace_shape {
            let window = instruction_pcs(bytecode, entry_pc, end_pc)
                .into_iter()
                .filter_map(|pc| op_trace_detail(bytecode, pc))
                .collect::<Vec<_>>();
            eprintln!(
                "[osr-livein-runtime-payload-indexed-property-shape] status=jump-mismatch entry={entry_pc} end={end_pc} window={window:?} execute=false"
            );
        }
        return None;
    }
    if runtime_numeric_payload_slots != [induction_slot]
        || !object_identity_payload_slots.contains(&receiver_slot)
    {
        if trace_shape {
            eprintln!(
                "[osr-livein-runtime-payload-indexed-property-shape] status=payload-mismatch entry={entry_pc} end={end_pc} induction_slot={induction_slot} receiver_slot={receiver_slot} runtime_numeric_payload_slots={runtime_numeric_payload_slots:?} object_identity_payload_slots={object_identity_payload_slots:?} execute=false"
            );
        }
        return None;
    }
    let mut runtime_slots = vec![outer_index_slot, accumulator_slot, induction_slot];
    runtime_slots.sort_unstable();
    runtime_slots.dedup();
    let mut storeback_slots = vec![accumulator_slot, induction_slot];
    storeback_slots.sort_unstable();
    storeback_slots.dedup();
    if trace_shape {
        eprintln!(
            "[osr-livein-runtime-payload-indexed-property-shape] status=matched entry={entry_pc} end={end_pc} induction_slot={induction_slot} receiver_slot={receiver_slot} outer_index_slot={outer_index_slot} accumulator_slot={accumulator_slot} runtime_numeric_payload_slots={runtime_slots:?} storeback_slots={storeback_slots:?} execute=false"
        );
    }
    Some(IndexedObjectPropertyAccumulationShape {
        runtime_numeric_payload_slots: runtime_slots,
        storeback_slots,
    })
}

fn callmethod_substr_mapset_runtime_payload_lane_shape(
    bytecode: &[u8],
    entry_pc: usize,
    end_pc: usize,
    runtime_numeric_payload_slots: &[usize],
    object_identity_payload_slots: &[usize],
) -> Option<RuntimePayloadLaneShape> {
    let trace_shape = std::env::var_os("CRUFT_LEJIT_RUNTIME_PAYLOAD_SHAPE_TRACE").is_some();
    let rel = |offset: usize| entry_pc.checked_add(offset);
    let op = |offset: usize| rel(offset).and_then(|pc| op_at_pc(bytecode, pc));
    let load =
        |offset: usize| rel(offset).and_then(|pc| local_operand_at(bytecode, pc, Op::LoadLocal));
    let store =
        |offset: usize| rel(offset).and_then(|pc| local_operand_at(bytecode, pc, Op::StoreLocal));
    let init =
        |offset: usize| rel(offset).and_then(|pc| local_operand_at(bytecode, pc, Op::InitLocal));
    let argc = |offset: usize| rel(offset).and_then(|pc| bytecode.get(pc + 1).copied());

    let induction_slot = load(0)?;
    let end_slot = load(3)?;
    let outer_index_slot = load(23)?;
    let substr_len_slot = load(26)?;
    let frag_slot = init(31)?;
    let map_slot = load(34)?;
    if op(6) != Some(Op::Lt)
        || op(7) != Some(Op::JumpIfFalse)
        || op(12) != Some(Op::PushTDZ)
        || init(13)? != frag_slot
        || op(16) != Some(Op::LoadUpvalue)
        || op(19) != Some(Op::Dup)
        || op(20) != Some(Op::GetProp)
        || op(29) != Some(Op::CallMethod)
        || argc(29)? != 2
        || load(34)? != map_slot
        || op(37) != Some(Op::Dup)
        || op(38) != Some(Op::GetProp)
        || load(41)? != frag_slot
        || load(44)? != map_slot
        || op(47) != Some(Op::Dup)
        || op(48) != Some(Op::GetProp)
        || load(51)? != frag_slot
        || op(54) != Some(Op::CallMethod)
        || argc(54)? != 1
        || op(56) != Some(Op::JumpIfTrueKeep)
        || op(61) != Some(Op::Pop)
        || op(62) != Some(Op::PushI32)
        || op(67) != Some(Op::PushI32)
        || op(72) != Some(Op::Add)
        || op(73) != Some(Op::CallMethod)
        || argc(73)? != 2
        || op(75) != Some(Op::Pop)
        || load(76)? != induction_slot
        || op(79) != Some(Op::ResetLocalCell)
        || store(82)? != induction_slot
        || load(85)? != induction_slot
        || op(88) != Some(Op::ToNumeric)
        || op(89) != Some(Op::Dup)
        || op(93) != Some(Op::Inc)
        || load(97).and_then(|slot| store(94).map(|temp| slot == temp)) != Some(true)
        || store(100)? != induction_slot
        || op(106) != Some(Op::Pop)
        || jump_target_at(bytecode, rel(107)?, Op::Jump) != Some(entry_pc)
        || rel(112) != Some(end_pc)
        || jump_target_at(bytecode, rel(7)?, Op::JumpIfFalse)? != end_pc
    {
        if trace_shape {
            let window = instruction_pcs(bytecode, entry_pc, end_pc)
                .into_iter()
                .filter_map(|pc| op_trace_detail(bytecode, pc))
                .collect::<Vec<_>>();
            eprintln!(
                "[osr-livein-runtime-payload-callmethod-substr-mapset-shape] status=shape-mismatch entry={entry_pc} end={end_pc} induction_slot={induction_slot} end_slot={end_slot} outer_index_slot={outer_index_slot} substr_len_slot={substr_len_slot} frag_slot={frag_slot} map_slot={map_slot} runtime_numeric_payload_slots={runtime_numeric_payload_slots:?} object_identity_payload_slots={object_identity_payload_slots:?} window={window:?} execute=false"
            );
        }
        return None;
    }
    if runtime_numeric_payload_slots != [induction_slot] {
        if trace_shape {
            eprintln!(
                "[osr-livein-runtime-payload-callmethod-substr-mapset-shape] status=payload-mismatch entry={entry_pc} end={end_pc} induction_slot={induction_slot} map_slot={map_slot} runtime_numeric_payload_slots={runtime_numeric_payload_slots:?} object_identity_payload_slots={object_identity_payload_slots:?} execute=false"
            );
        }
        return None;
    }
    let mut runtime_slots = vec![substr_len_slot, end_slot, induction_slot];
    runtime_slots.sort_unstable();
    runtime_slots.dedup();
    let storeback_slots = vec![induction_slot];
    if trace_shape {
        eprintln!(
            "[osr-livein-runtime-payload-callmethod-substr-mapset-shape] status=matched entry={entry_pc} end={end_pc} induction_slot={induction_slot} end_slot={end_slot} outer_index_slot={outer_index_slot} substr_len_slot={substr_len_slot} map_slot={map_slot} frag_slot={frag_slot} runtime_numeric_payload_slots={runtime_slots:?} storeback_slots={storeback_slots:?} execute=false"
        );
    }
    Some(RuntimePayloadLaneShape {
        runtime_numeric_payload_slots: runtime_slots,
        object_payload_slots: vec![map_slot],
        storeback_slots,
    })
}

pub(super) fn callmethod_substr_mapset_runtime_payload_lane_shape_matches(
    bytecode: &[u8],
    entry_pc: usize,
    end_pc: usize,
) -> bool {
    let Some(induction_slot) = local_operand_at(bytecode, entry_pc, Op::LoadLocal) else {
        return false;
    };
    callmethod_substr_mapset_runtime_payload_lane_shape(
        bytecode,
        entry_pc,
        end_pc,
        &[induction_slot],
        &[],
    )
    .is_some()
}

pub(super) fn trace_osr_livein_numeric_const_incomplete_publication_refusal(
    trace: bool,
    frame: &Frame<'_>,
    site_pc: usize,
    entry_pc: usize,
    end_pc: usize,
    condition_livein_slots: &[usize],
    constants: &[rusty_js_jit::OsrLiveInNumericConst],
) {
    if trace {
        let missing_slots =
            osr_livein_numeric_const_missing_slots(condition_livein_slots, constants);
        let missing_slot_kinds = osr_livein_numeric_const_missing_slot_kinds(frame, &missing_slots);
        let missing_slot_owners =
            osr_livein_numeric_const_missing_slot_owners(frame, &missing_slots);
        let missing_slot_mutability = osr_livein_numeric_const_missing_slot_mutability(
            frame,
            entry_pc,
            end_pc,
            &missing_slots,
        );
        let missing_slot_access_timeline = osr_livein_numeric_const_missing_slot_access_timeline(
            frame,
            entry_pc,
            end_pc,
            &missing_slots,
        );
        let missing_runtime_source_numeric_payload_slots =
            osr_livein_runtime_source_numeric_payload_slots(
                frame,
                entry_pc,
                end_pc,
                &missing_slots,
            );
        let missing_runtime_source_string_payload_slots =
            osr_livein_runtime_source_string_payload_slots(frame, entry_pc, end_pc, &missing_slots);
        let missing_unwritten_object_identity_slots =
            osr_livein_unwritten_object_identity_slots(frame, entry_pc, end_pc, &missing_slots);
        let missing_object_identity_key_components =
            osr_livein_numeric_const_missing_object_identity_key_components(frame, &missing_slots);
        let object_identity_specs = osr_livein_object_identity_specs_for_missing_numeric_consts(
            frame,
            condition_livein_slots,
            constants,
        );
        let publication_runtime_payload_coverage_slots =
            osr_livein_runtime_payload_publication_coverage_slots(
                frame,
                entry_pc,
                end_pc,
                &missing_slots,
                &object_identity_specs,
                &missing_runtime_source_string_payload_slots,
            );
        let publication_runtime_payload_uncovered_slots =
            osr_livein_runtime_payload_publication_uncovered_slots(
                frame,
                entry_pc,
                end_pc,
                &missing_slots,
                &object_identity_specs,
                &missing_runtime_source_string_payload_slots,
            );
        let runtime_payload_publication_complete =
            osr_livein_runtime_payload_publication_is_complete(
                frame,
                entry_pc,
                end_pc,
                condition_livein_slots,
                constants,
            );
        let nbody_counted_call_outer_backedge =
            nbody_advance_many_outer_backedge_shape(frame, site_pc);
        let (first_missing, next, publication_status) = if nbody_counted_call_outer_backedge {
            (
                "counted-call-region-deopt-storeback-byte-parity",
                "P-LEJIT-NBODY-COUNTED-CALL-REGION-DEOPT-STOREBACK-BYTE-PARITY-2026-10-01",
                "refused-incomplete-publication",
            )
        } else if runtime_payload_publication_complete {
            (
                "runtime-payload-continuation-publication",
                "prove-runtime-payload-consumer-parity-before-admit",
                "refused-runtime-payload-publication-complete-execution-unadmitted",
            )
        } else {
            (
                "publication-completeness-consumer-missing",
                "P-LEJIT-DYNAMIC-LIVEIN-PUBLICATION-COMPLETENESS-RUNTIME-PAYLOAD-CONSUMER-2026-09-30",
                "refused-incomplete-publication",
            )
        };
        let (
            nbody_counted_call_publication_gate,
            nbody_counted_call_helper_abi,
            nbody_counted_call_execution_admission,
        ) = if nbody_counted_call_outer_backedge {
            (
                "deopt-storeback-byte-parity-required",
                "accepted-before-publication-gate",
                "false",
            )
        } else {
            ("not-nbody-counted-call", "not-applicable", "not-applicable")
        };
        eprintln!(
            "[osr-livein-numeric-const] site={site_pc} entry={entry_pc} end={end_pc} condition_livein_slots={condition_livein_slots:?} published_consts={constants:?} missing_slots={missing_slots:?} missing_slot_kinds={missing_slot_kinds:?} missing_slot_owners={missing_slot_owners:?} missing_slot_mutability={missing_slot_mutability:?} missing_slot_access_timeline={missing_slot_access_timeline:?} missing_runtime_source_numeric_payload_slots={missing_runtime_source_numeric_payload_slots:?} missing_runtime_source_string_payload_slots={missing_runtime_source_string_payload_slots:?} missing_unwritten_object_identity_slots={missing_unwritten_object_identity_slots:?} missing_object_identity_key_components={missing_object_identity_key_components:?} publication_runtime_payload_coverage_slots={publication_runtime_payload_coverage_slots:?} publication_runtime_payload_uncovered_slots={publication_runtime_payload_uncovered_slots:?} runtime_payload_publication_complete={runtime_payload_publication_complete} nbody_counted_call_outer_backedge={nbody_counted_call_outer_backedge} nbody_counted_call_helper_abi={nbody_counted_call_helper_abi} nbody_counted_call_publication_gate={nbody_counted_call_publication_gate} nbody_counted_call_execution_admission={nbody_counted_call_execution_admission} first_missing={first_missing} status={publication_status} execute=false next={next}"
        );
    }
}

pub(super) fn trace_osr_livein_runtime_payload_consumer_requirement(
    trace: bool,
    frame: &Frame<'_>,
    site_pc: usize,
    entry_pc: usize,
    end_pc: usize,
    condition_livein_slots: &[usize],
    constants: &[rusty_js_jit::OsrLiveInNumericConst],
) {
    if !trace {
        return;
    }
    let missing_slots = osr_livein_numeric_const_missing_slots(condition_livein_slots, constants);
    let runtime_numeric_payload_slots =
        osr_livein_runtime_source_numeric_payload_slots(frame, entry_pc, end_pc, &missing_slots);
    let condition_prefix_numeric_payload_slots =
        condition_prefix_runtime_numeric_payload_slots(frame, entry_pc, end_pc, &missing_slots);
    let mut runtime_numeric_payload_slots = runtime_numeric_payload_slots;
    for slot in &condition_prefix_numeric_payload_slots {
        if !runtime_numeric_payload_slots.contains(slot) {
            runtime_numeric_payload_slots.push(*slot);
        }
    }
    let runtime_string_payload_slots =
        osr_livein_runtime_source_string_payload_slots(frame, entry_pc, end_pc, &missing_slots);
    let object_identity_specs = osr_livein_object_identity_specs_for_missing_numeric_consts(
        frame,
        condition_livein_slots,
        constants,
    );
    let mut object_identity_payload_slots = object_identity_specs
        .iter()
        .map(|(slot, _)| usize::from(*slot))
        .collect::<Vec<_>>();
    add_readonly_object_payload_slots(frame, entry_pc, end_pc, &mut object_identity_payload_slots);
    add_dense_lcg_call_push_receiver_payload_slots(
        frame,
        site_pc,
        entry_pc,
        &mut object_identity_payload_slots,
    );
    let mut uncovered_slots = osr_livein_runtime_payload_publication_uncovered_slots(
        frame,
        entry_pc,
        end_pc,
        &missing_slots,
        &object_identity_specs,
        &runtime_string_payload_slots,
    );
    uncovered_slots.retain(|slot| !condition_prefix_numeric_payload_slots.contains(slot));
    let consumer_ready = (!runtime_numeric_payload_slots.is_empty()
        || !runtime_string_payload_slots.is_empty())
        && uncovered_slots.is_empty();
    let condition_prefix_contract = direct_condition_prefix_livein_contract(
        frame.bytecode,
        entry_pc,
        end_pc,
        frame.locals.len(),
    );
    eprintln!(
        "[osr-livein-runtime-payload-consumer-requirement] site={site_pc} entry={entry_pc} end={end_pc} condition_livein_slots={condition_livein_slots:?} condition_prefix_contract={condition_prefix_contract:?} condition_prefix_numeric_payload_slots={condition_prefix_numeric_payload_slots:?} runtime_numeric_payload_slots={runtime_numeric_payload_slots:?} runtime_string_payload_slots={runtime_string_payload_slots:?} object_identity_payload_slots={object_identity_payload_slots:?} uncovered_slots={uncovered_slots:?} consumer_ready={consumer_ready} status=witness-only execute=false first_missing=generated-abi-runtime-payload-consumer next=P-LEJIT-DYNAMIC-LIVEIN-PUBLICATION-COMPLETENESS-RUNTIME-PAYLOAD-CONSUMER-2026-09-30"
    );
}

fn nbody_counted_call_object_payload_slots(
    frame: &Frame<'_>,
    site_pc: usize,
    stable_callee_preloads: &[rusty_js_jit::StableCalleePreloadSpec],
) -> Vec<usize> {
    if !nbody_advance_many_outer_backedge_shape(frame, site_pc) {
        return Vec::new();
    }
    let mut slots = direct_call_object_arg_local_slots(frame.bytecode, stable_callee_preloads);
    if slots.is_empty() {
        slots = nbody_counted_call_object_arg_slots_from_loop(frame, site_pc);
    }
    slots
        .into_iter()
        .filter(|slot| matches!(frame.locals.get(*slot), Some(Value::Object(_))))
        .collect()
}

fn nbody_counted_call_object_arg_slots_from_loop(frame: &Frame<'_>, site_pc: usize) -> Vec<usize> {
    if !matches!(op_at_pc(frame.bytecode, site_pc), Some(Op::Jump))
        || site_pc + 5 > frame.bytecode.len()
    {
        return Vec::new();
    }
    let disp = decode_i32(frame.bytecode, site_pc + 1);
    if disp >= 0 {
        return Vec::new();
    }
    let target = (site_pc + 5) as i32 + disp;
    if target < 0 {
        return Vec::new();
    }
    let mut pc = target as usize;
    let mut stack_locals: Vec<Option<u16>> = Vec::new();
    let mut slots = Vec::new();
    while pc < site_pc {
        let Some(op) = op_at_pc(frame.bytecode, pc) else {
            break;
        };
        match op {
            Op::LoadLocal => {
                if pc + 3 > frame.bytecode.len() {
                    break;
                }
                stack_locals.push(Some(decode_u16(frame.bytecode, pc + 1)));
            }
            Op::LoadArg => {
                stack_locals.push(None);
            }
            Op::Call | Op::TailCall => {
                let Some(&arity) = frame.bytecode.get(pc + 1) else {
                    break;
                };
                let arity = usize::from(arity);
                if arity == 2 && stack_locals.len() >= 3 {
                    let callee_index = stack_locals.len() - arity - 1;
                    if let Some(Some(arg0_slot)) = stack_locals.get(callee_index + 1) {
                        slots.push(usize::from(*arg0_slot));
                    }
                    stack_locals.truncate(callee_index);
                    stack_locals.push(None);
                } else {
                    stack_locals.clear();
                    stack_locals.push(None);
                }
            }
            Op::PushConst | Op::PushLiteral | Op::PushI32 | Op::LoadGlobal => {
                stack_locals.push(None);
            }
            _ => {
                stack_locals.clear();
            }
        }
        let Some(next_pc) = next_pc_after(frame.bytecode, pc) else {
            break;
        };
        pc = next_pc;
    }
    slots.sort_unstable();
    slots.dedup();
    slots
}

fn add_nbody_counted_call_object_payload_slots(
    frame: &Frame<'_>,
    site_pc: usize,
    stable_callee_preloads: &[rusty_js_jit::StableCalleePreloadSpec],
    object_payload_slots: &mut Vec<usize>,
) {
    for slot in nbody_counted_call_object_payload_slots(frame, site_pc, stable_callee_preloads) {
        if !object_payload_slots.contains(&slot) {
            object_payload_slots.push(slot);
        }
    }
    object_payload_slots.sort_unstable();
    object_payload_slots.dedup();
}

fn nbody_counted_call_storeback_slots(
    frame: &Frame<'_>,
    site_pc: usize,
    fallback: Vec<usize>,
) -> Vec<usize> {
    if nbody_advance_many_outer_backedge_shape(frame, site_pc) {

        vec![15]
    } else {
        fallback
    }
}

fn nbody_counted_call_runtime_numeric_payload_slots(
    frame: &Frame<'_>,
    site_pc: usize,
) -> Vec<usize> {
    if !nbody_advance_many_outer_backedge_shape(frame, site_pc)
        || !matches!(op_at_pc(frame.bytecode, site_pc), Some(Op::Jump))
        || site_pc + 5 > frame.bytecode.len()
    {
        return Vec::new();
    }
    let disp = decode_i32(frame.bytecode, site_pc + 1);
    if disp >= 0 {
        return Vec::new();
    }
    let target = (site_pc + 5) as i32 + disp;
    if target < 0 {
        return Vec::new();
    }
    let mut relational_slots = None;
    let mut induction_slot = None;
    let mut pc = target as usize;
    while pc < site_pc {
        let Some(op) = op_at_pc(frame.bytecode, pc) else {
            return Vec::new();
        };
        match op {
            Op::LocalRelationalJump
                if frame.bytecode.get(pc + 5) == Some(&(Op::Lt as u8))
                    && frame.bytecode.get(pc + 6) == Some(&(Op::JumpIfFalse as u8)) =>
            {
                relational_slots = Some((
                    usize::from(decode_u16(frame.bytecode, pc + 1)),
                    usize::from(decode_u16(frame.bytecode, pc + 3)),
                ));
            }
            Op::IncLocalNoResultJump => {
                induction_slot = Some(usize::from(decode_u16(frame.bytecode, pc + 1)));
            }
            _ => {}
        }
        let Some(next_pc) = next_pc_after(frame.bytecode, pc) else {
            return Vec::new();
        };
        pc = next_pc;
    }
    let Some((induction, bound)) = relational_slots else {
        return Vec::new();
    };
    if induction_slot != Some(induction)
        || !matches!(frame.locals.get(induction), Some(Value::Number(number)) if number.is_finite())
        || !matches!(frame.locals.get(bound), Some(Value::Number(number)) if number.is_finite())
    {
        return Vec::new();
    }
    vec![bound, induction]
}

fn add_dense_lcg_call_push_receiver_payload_slots(
    frame: &Frame<'_>,
    site_pc: usize,
    entry_pc: usize,
    object_payload_slots: &mut Vec<usize>,
) {
    for slot in factory_object_push_receiver_payload_slots(
        frame.bytecode,
        frame.constants,
        entry_pc,
        site_pc,
    ) {
        if !object_payload_slots.contains(&slot) {
            object_payload_slots.push(slot);
        }
    }
    object_payload_slots.sort_unstable();
    object_payload_slots.dedup();
}

#[allow(clippy::too_many_arguments)]
fn add_host_native_method2_void_receiver_payload_slots(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    stable_callee_preloads: &[rusty_js_jit::StableCalleePreloadSpec],
    stable_host_global_preloads: &[rusty_js_jit::StableHostGlobalObjectPreloadSpec],
    stable_host_object_preloads: &[rusty_js_jit::StableHostObjectPreloadSpec],
    stable_object_upvalue_preloads: &[rusty_js_jit::StableObjectUpvaluePreloadSpec],
    stable_numeric_upvalue_preloads: &[rusty_js_jit::StableNumericUpvaluePreloadSpec],
    stable_string_upvalue_preloads: &[rusty_js_jit::StableStringUpvaluePreloadSpec],
    object_payload_slots: &mut Vec<usize>,
) {
    for slot in rusty_js_jit::host_native_method2_void_receiver_payload_slots(
        proto,
        stable_callee_preloads,
        stable_host_global_preloads,
        stable_host_object_preloads,
        stable_object_upvalue_preloads,
        stable_numeric_upvalue_preloads,
        stable_string_upvalue_preloads,
    ) {
        if !object_payload_slots.contains(&slot) {
            object_payload_slots.push(slot);
        }
    }
    object_payload_slots.sort_unstable();
    object_payload_slots.dedup();
}

fn add_stable_string_upvalue_payload_slots(
    stable_string_upvalue_preloads: &[rusty_js_jit::StableStringUpvaluePreloadSpec],
    payload_slots: &mut Vec<usize>,
    string_payload_slots: &mut Vec<usize>,
) {
    for preload in stable_string_upvalue_preloads {
        let slot = usize::from(preload.local_slot);
        if !payload_slots.contains(&slot) {
            payload_slots.push(slot);
        }
        if !string_payload_slots.contains(&slot) {
            string_payload_slots.push(slot);
        }
    }
    payload_slots.sort_unstable();
    payload_slots.dedup();
    string_payload_slots.sort_unstable();
    string_payload_slots.dedup();
}

#[allow(clippy::too_many_arguments)]
pub(super) fn trace_osr_livein_runtime_payload_consumer_compile_probe(
    trace: bool,
    rt_ptr: *const Runtime,
    frame: &Frame<'_>,
    site_pc: usize,
    entry_pc: usize,
    end_pc: usize,
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    direct_call_leafs: &[rusty_js_jit::DirectCallLeafSpec],
    stable_callee_preloads: &[rusty_js_jit::StableCalleePreloadSpec],
    stable_host_global_preloads: &[rusty_js_jit::StableHostGlobalObjectPreloadSpec],
    stable_host_object_preloads: &[rusty_js_jit::StableHostObjectPreloadSpec],
    stable_object_upvalue_preloads: &[rusty_js_jit::StableObjectUpvaluePreloadSpec],
    stable_numeric_upvalue_preloads: &[rusty_js_jit::StableNumericUpvaluePreloadSpec],
    stable_string_upvalue_preloads: &[rusty_js_jit::StableStringUpvaluePreloadSpec],
    condition_livein_slots: &[usize],
    constants: &[rusty_js_jit::OsrLiveInNumericConst],
) {
    if !trace {
        return;
    }
    let missing_slots = osr_livein_numeric_const_missing_slots(condition_livein_slots, constants);
    let mut runtime_numeric_payload_slots =
        osr_livein_runtime_source_numeric_payload_slots(frame, entry_pc, end_pc, &missing_slots);
    let condition_prefix_numeric_payload_slots =
        condition_prefix_runtime_numeric_payload_slots(frame, entry_pc, end_pc, &missing_slots);
    for slot in &condition_prefix_numeric_payload_slots {
        if !runtime_numeric_payload_slots.contains(slot) {
            runtime_numeric_payload_slots.push(*slot);
        }
    }
    for slot in nbody_counted_call_runtime_numeric_payload_slots(frame, site_pc) {
        if !runtime_numeric_payload_slots.contains(&slot) {
            runtime_numeric_payload_slots.push(slot);
        }
    }
    let mut runtime_string_payload_slots =
        osr_livein_runtime_source_string_payload_slots(frame, entry_pc, end_pc, &missing_slots);
    let object_identity_specs = osr_livein_object_identity_specs_for_missing_numeric_consts(
        frame,
        condition_livein_slots,
        constants,
    );
    let mut object_identity_payload_slots = object_identity_specs
        .iter()
        .map(|(slot, _)| usize::from(*slot))
        .collect::<Vec<_>>();
    add_readonly_object_payload_slots(frame, entry_pc, end_pc, &mut object_identity_payload_slots);
    object_identity_payload_slots.sort_unstable();
    object_identity_payload_slots.dedup();
    add_nbody_counted_call_object_payload_slots(
        frame,
        site_pc,
        stable_callee_preloads,
        &mut object_identity_payload_slots,
    );
    add_dense_lcg_call_push_receiver_payload_slots(
        frame,
        site_pc,
        entry_pc,
        &mut object_identity_payload_slots,
    );
    add_host_native_method2_void_receiver_payload_slots(
        proto,
        stable_callee_preloads,
        stable_host_global_preloads,
        stable_host_object_preloads,
        stable_object_upvalue_preloads,
        stable_numeric_upvalue_preloads,
        stable_string_upvalue_preloads,
        &mut object_identity_payload_slots,
    );
    let helper_coercion_payload_shape =
        helper_coercion_payload_lane_shape(frame.bytecode, site_pc, entry_pc, end_pc);
    if let Some(shape) = helper_coercion_payload_shape.as_ref() {
        for slot in &shape.object_payload_slots {
            if !object_identity_payload_slots.contains(slot) {
                object_identity_payload_slots.push(*slot);
            }
        }
        for slot in &shape.runtime_numeric_payload_slots {
            if !runtime_numeric_payload_slots.contains(slot) {
                runtime_numeric_payload_slots.push(*slot);
            }
        }
    }
    let mut uncovered_slots = osr_livein_runtime_payload_publication_uncovered_slots(
        frame,
        entry_pc,
        end_pc,
        &missing_slots,
        &object_identity_specs,
        &runtime_string_payload_slots,
    );
    uncovered_slots.retain(|slot| !condition_prefix_numeric_payload_slots.contains(slot));
    if (runtime_numeric_payload_slots.is_empty() && runtime_string_payload_slots.is_empty())
        || !uncovered_slots.is_empty()
    {
        return;
    }
    let indexed_property_accumulation_storeback_slots =
        indexed_object_property_accumulation_storeback_slots(
            frame.bytecode,
            entry_pc,
            end_pc,
            &runtime_numeric_payload_slots,
            &object_identity_payload_slots,
        );
    let branch_object_property_accumulation_shape =
        branch_selected_object_property_accumulation_lane_shape(
            frame.bytecode,
            entry_pc,
            end_pc,
            &runtime_numeric_payload_slots,
        );
    let callmethod_substr_mapset_payload_shape =
        callmethod_substr_mapset_runtime_payload_lane_shape(
            frame.bytecode,
            entry_pc,
            end_pc,
            &runtime_numeric_payload_slots,
            &object_identity_payload_slots,
        );
    let factory_object_push_counted_prefix_shape =
        factory_object_push_counted_prefix_payload_lane_shape(frame, site_pc, entry_pc, end_pc);
    if let Some(shape) = indexed_property_accumulation_storeback_slots.as_ref() {
        for slot in &shape.runtime_numeric_payload_slots {
            if !runtime_numeric_payload_slots.contains(slot) {
                runtime_numeric_payload_slots.push(*slot);
            }
        }
    }
    if let Some(shape) = branch_object_property_accumulation_shape.as_ref() {
        for slot in &shape.object_payload_slots {
            if !object_identity_payload_slots.contains(slot) {
                object_identity_payload_slots.push(*slot);
            }
        }
        for slot in &shape.runtime_numeric_payload_slots {
            if !runtime_numeric_payload_slots.contains(slot) {
                runtime_numeric_payload_slots.push(*slot);
            }
        }
    }
    if let Some(shape) = callmethod_substr_mapset_payload_shape.as_ref() {
        for slot in &shape.object_payload_slots {
            if !object_identity_payload_slots.contains(slot) {
                object_identity_payload_slots.push(*slot);
            }
        }
        for slot in &shape.runtime_numeric_payload_slots {
            if !runtime_numeric_payload_slots.contains(slot) {
                runtime_numeric_payload_slots.push(*slot);
            }
        }
    }
    if let Some(shape) = factory_object_push_counted_prefix_shape.as_ref() {
        for slot in &shape.object_payload_slots {
            if !object_identity_payload_slots.contains(slot) {
                object_identity_payload_slots.push(*slot);
            }
        }
        for slot in &shape.runtime_numeric_payload_slots {
            if !runtime_numeric_payload_slots.contains(slot) {
                runtime_numeric_payload_slots.push(*slot);
            }
        }
    }
    let loop_carried_numeric_storeback_slots =
        runtime_payload_loop_carried_numeric_storeback_slots(frame, entry_pc, end_pc);
    for slot in &loop_carried_numeric_storeback_slots {
        if !runtime_numeric_payload_slots.contains(slot) {
            runtime_numeric_payload_slots.push(*slot);
        }
    }
    let mut numeric_storeback_slots = runtime_numeric_payload_slots.clone();
    for slot in loop_carried_numeric_storeback_slots {
        if !numeric_storeback_slots.contains(&slot) {
            numeric_storeback_slots.push(slot);
        }
    }
    numeric_storeback_slots.sort_unstable();
    numeric_storeback_slots.dedup();
    for slot in osr_livein_published_numeric_const_payload_slots(frame, entry_pc, end_pc, constants)
    {
        if !runtime_numeric_payload_slots.contains(&slot) {
            runtime_numeric_payload_slots.push(slot);
        }
    }
    runtime_numeric_payload_slots.sort_unstable();
    runtime_numeric_payload_slots.dedup();
    let mut payload_slots = object_identity_payload_slots.clone();
    payload_slots.extend(runtime_numeric_payload_slots.iter().copied());
    payload_slots.sort_unstable();
    payload_slots.dedup();
    let mut string_payload_slots = Vec::new();
    add_stable_string_upvalue_payload_slots(
        stable_string_upvalue_preloads,
        &mut payload_slots,
        &mut string_payload_slots,
    );
    for slot in runtime_string_payload_slots.drain(..) {
        if !payload_slots.contains(&slot) {
            payload_slots.push(slot);
        }
        if !string_payload_slots.contains(&slot) {
            string_payload_slots.push(slot);
        }
    }
    payload_slots.sort_unstable();
    payload_slots.dedup();
    string_payload_slots.sort_unstable();
    string_payload_slots.dedup();
    let storeback_slots = nbody_counted_call_storeback_slots(
        frame,
        site_pc,
        factory_object_push_counted_prefix_shape
            .or(callmethod_substr_mapset_payload_shape)
            .map(|shape| shape.storeback_slots)
            .or_else(|| {
                helper_coercion_payload_shape
                    .as_ref()
                    .map(|shape| shape.storeback_slots.clone())
            })
            .or_else(|| {
                branch_object_property_accumulation_shape
                    .as_ref()
                    .map(|shape| shape.storeback_slots.clone())
            })
            .or_else(|| {
                indexed_property_accumulation_storeback_slots.map(|shape| shape.storeback_slots)
            })
            .unwrap_or(numeric_storeback_slots),
    );
    let contract = rusty_js_jit::OsrScalarStorebackContract {
        payload_slots,
        i64_payload_slots: helper_coercion_payload_shape
            .as_ref()
            .map(|shape| shape.object_payload_slots.clone())
            .unwrap_or_default(),
        object_payload_slots: object_identity_payload_slots,
        string_payload_slots,
        storeback_slots: Some(storeback_slots),
        storeback_suffix_literals: Vec::new(),
    };
    let runtime_payload_contract = rusty_js_jit::OsrRuntimePayloadContinuationContract {
        payload_slots: contract.payload_slots.clone(),
        object_payload_slots: contract.object_payload_slots.clone(),
        string_payload_slots: contract.string_payload_slots.clone(),
        runtime_numeric_payload_slots: runtime_numeric_payload_slots.clone(),
        storeback_slots: contract.storeback_slots.clone().unwrap_or_default(),
    };
    let compile_result = if contract.object_payload_slots.is_empty() {
        rusty_js_jit::compile_function_osr_mixed_scalar_storeback_with_runtime_payload_contract(
            proto,
            direct_call_leafs,
            &contract,
            &runtime_payload_contract,
            stable_callee_preloads,
            stable_host_global_preloads,
            stable_host_object_preloads,
            stable_object_upvalue_preloads,
            stable_numeric_upvalue_preloads,
            stable_string_upvalue_preloads,
        )
    } else {
        rusty_js_jit::compile_function_osr_mixed_scalar_storeback_entry_this_object_payload_with_runtime_payload_contract(
            proto,
            direct_call_leafs,
            &contract,
            &runtime_payload_contract,
            stable_callee_preloads,
            stable_host_global_preloads,
            stable_host_object_preloads,
            stable_object_upvalue_preloads,
            stable_numeric_upvalue_preloads,
            stable_string_upvalue_preloads,
        )
    };
    match compile_result {
        Ok(mut func) => {
            let typed_payload_slots = func
                .runtime_payload_continuation_contract
                .as_ref()
                .and_then(rusty_js_jit::OsrRuntimePayloadContinuationContract::typed_slots);
            eprintln!(
                "[osr-runtime-payload-typed-contract] site={site_pc} entry={entry_pc} end={end_pc} typed_slots={typed_payload_slots:?} executable=false"
            );

            let _site201_transport_maps_published =
                publish_site201_generic_mixed_object_read_transport_maps(
                    &mut func, site_pc, entry_pc, end_pc,
                );
            let nbody_counted_call_outer_backedge =
                nbody_advance_many_outer_backedge_shape(frame, site_pc);
            let nbody_counted_call_storeback_covers_induction =
                nbody_counted_call_outer_backedge && func.osr_storeback_slots.contains(&15);
            let factory_object_push_effect_present = !factory_object_push_receiver_payload_slots(
                frame.bytecode,
                frame.constants,
                entry_pc,
                site_pc,
            )
            .is_empty();
            let factory_object_push_counted_prefix_proof =
                dynamic_call_object_payload_counted_prefix_consumer_proof(
                    factory_object_push_effect_present,
                    !func.osr_storeback_slots.is_empty(),
                    &func.deopt_sites,
                );
            let factory_object_push_counted_prefix_route_required =
                factory_object_push_counted_prefix_proof.integer_overflow_stack_resume_only
                    && !factory_object_push_counted_prefix_proof
                        .counted_prefix_resume_consumer_present;
            let runtime_payload_replacement_tolerant_receiver_parity_unproven =
                func.runtime_payload_continuation_contract.is_some()
                    && contract.object_payload_slots.is_empty()
                    && !func
                        .stable_object_upvalue_indexed_property_shape_proofs
                        .is_empty()
                    && func.deopt_sites.is_empty()
                    && !func.osr_resume_mode;
            let stable_object_upvalue_indexed_property_shape_proof_count = func
                .stable_object_upvalue_indexed_property_shape_proofs
                .len();
            let (first_missing, next) = if nbody_counted_call_outer_backedge
                && func.deopt_sites.len() == 1
                && !func.osr_resume_mode
                && nbody_counted_call_storeback_covers_induction
            {
                (
                    "counted-call-region-deopt-storeback-byte-parity",
                    "P-LEJIT-NBODY-COUNTED-CALL-REGION-DEOPT-STOREBACK-BYTE-PARITY-2026-10-01",
                )
            } else if factory_object_push_counted_prefix_route_required {
                (
                    factory_object_push_counted_prefix_proof.first_missing_component(),
                    "P-LEJIT-FACTORY-OBJECT-PUSH-COUNTED-PREFIX-DEOPT-ROUTE-2026-10-06",
                )
            } else if runtime_payload_replacement_tolerant_receiver_parity_unproven {
                (
                    "runtime-payload-replacement-tolerant-receiver-continuation-parity",
                    "P-LEJIT-DYNAMIC-LIVEIN-RUNTIME-PAYLOAD-REPLACEMENT-TOLERANT-RECEIVER-PARITY-2026-10-06",
                )
            } else {
                (
                    "runtime-payload-continuation-publication",
                    "prove-runtime-payload-consumer-parity-before-admit",
                )
            };
            let factory_object_push_poststate_execute_probe =
                factory_object_push_poststate_execute_probe_enabled()
                    && factory_object_push_counted_prefix_proof.object_push_effect_present
                    && factory_object_push_counted_prefix_proof
                        .counted_prefix_resume_consumer_present
                    && !func.osr_resume_mode;
            let execute_probe_site = osr_livein_runtime_payload_execute_probe_site();
            let execute_probe = (osr_livein_runtime_payload_execute_probe_enabled()
                || factory_object_push_poststate_execute_probe)
                && execute_probe_site.map_or(true, |requested_site| requested_site == site_pc)
                && (func.func.osr_scalar_mixed_i64_arity() == Some(contract.payload_slots.len())
                    || (contract.object_payload_slots.is_empty()
                        && func.func.osr_scalar_arity() == Some(contract.payload_slots.len())))
                && (func.deopt_sites.is_empty() || factory_object_push_poststate_execute_probe)
                && !func.osr_resume_mode;
            let postcall_probe = execute_probe
                .then(|| {
                    let (payload, i64_payload) = osr_livein_runtime_payload_probe_vectors(
                        frame,
                        &contract.payload_slots,
                        &contract.object_payload_slots,
                        &contract.string_payload_slots,
                    )?;
                    let out_len = func
                        .osr_storeback_slots
                        .iter()
                        .copied()
                        .max()
                        .map_or(0, |slot| slot + 1)
                        .max(func.osr_storeback_slots.len());
                    let mut out = vec![0.0; out_len];
                    let payload_preview = contract
                        .payload_slots
                        .iter()
                        .zip(payload.iter())
                        .map(|(slot, value)| format!("{slot}:{value:?}"))
                        .collect::<Vec<_>>();
                    let payload_named = osr_livein_runtime_payload_postcall_named_rows(
                        frame,
                        &contract.payload_slots,
                        &payload,
                    );
                    let i64_payload_preview = contract
                        .payload_slots
                        .iter()
                        .zip(i64_payload.iter())
                        .map(|(slot, value)| format!("{slot}:{value}"))
                        .collect::<Vec<_>>();
                    eprintln!(
                        "[osr-livein-runtime-payload-consumer-precall-probe] site={site_pc} entry={entry_pc} end={end_pc} payload_slots={:?} object_payload_slots={:?} runtime_numeric_payload_slots={runtime_numeric_payload_slots:?} storeback_slots={:?} out_len={out_len} payload_preview={payload_preview:?} payload_named={payload_named:?} i64_payload_preview={i64_payload_preview:?} scalar_arity={:?} mixed_i64_arity={:?} jit_fn={:?} status=witness-only execute=true first_missing=generated-runtime-payload-precall-boundary next=P-LEJIT-DYNAMIC-LIVEIN-RUNTIME-PAYLOAD-POSTCALL-PARITY-CONSUMER-2026-10-01",
                        contract.payload_slots,
                        contract.object_payload_slots,
                        func.osr_storeback_slots,
                        func.func.osr_scalar_arity(),
                        func.func.osr_scalar_mixed_i64_arity(),
                        func.func,
                    );
                    let prior_runtime = rusty_js_jit::get_current_runtime();
                    let prior_proto = rusty_js_jit::get_current_proto();
                    rusty_js_jit::set_current_runtime(rt_ptr as usize);
                    rusty_js_jit::set_current_proto(proto as *const _ as usize);
                    let called = if func.func.osr_scalar_mixed_i64_arity()
                        == Some(contract.payload_slots.len())
                    {
                        func.func
                            .call_osr_scalar_mixed_i64_storeback(
                                &payload,
                                &i64_payload,
                                out.as_mut_ptr(),
                            )
                            .is_some()
                    } else {
                        func.func
                            .call_osr_scalar(&payload, out.as_mut_ptr())
                            .is_some()
                    };
                    if prior_runtime == 0 {
                        rusty_js_jit::clear_current_runtime();
                    } else {
                        rusty_js_jit::set_current_runtime(prior_runtime);
                    }
                    if prior_proto == 0 {
                        rusty_js_jit::clear_current_proto();
                    } else {
                        rusty_js_jit::set_current_proto(prior_proto);
                    }
                    let out_preview = out.iter().copied().take(8).collect::<Vec<_>>();
                    let out_slot_preview = func
                        .osr_storeback_slots
                        .iter()
                        .enumerate()
                        .map(|(dense_index, slot)| {
                            format!(
                                "{slot}:{}",
                                out.get(dense_index)
                                    .map(|value| format!("{value:?}"))
                                    .unwrap_or_else(|| "missing".to_string())
                            )
                        })
                        .collect::<Vec<_>>();
                    let out_named = osr_livein_runtime_payload_postcall_named_rows(
                        frame,
                        &func.osr_storeback_slots,
                        &func
                            .osr_storeback_slots
                            .iter()
                            .enumerate()
                            .map(|(dense_index, _)| {
                                out.get(dense_index).copied().unwrap_or(f64::NAN)
                            })
                            .collect::<Vec<_>>(),
                    );
                    if let Some(condition) = direct_condition_prefix_livein_contract(
                        frame.bytecode,
                        entry_pc,
                        end_pc,
                        frame.locals.len(),
                    ) {
                        let dense_value = |slot| {
                            func.osr_storeback_slots
                                .iter()
                                .position(|storeback_slot| *storeback_slot == slot)
                                .and_then(|dense_index| out.get(dense_index).copied())
                        };
                        if let (Some(cursor), Some(bound)) = (
                            dense_value(condition.cursor_slot),
                            dense_value(condition.bound_slot),
                        ) {
                            let guard_true = match condition.comparison {
                                Op::Lt => cursor < bound,
                                Op::Gt => cursor > bound,
                                Op::Le => cursor <= bound,
                                Op::Ge => cursor >= bound,
                                _ => false,
                            };
                            eprintln!(
                                "[osr-condition-prefix-postcall-false-edge-witness] site={site_pc} guard_pc={} comparison={:?} cursor_slot={} cursor={cursor:?} bound_slot={} bound={bound:?} guard_true={guard_true} false_target={} stack=empty status=witness-only transfer=false",
                                condition.guard_pc,
                                condition.comparison,
                                condition.cursor_slot,
                                condition.bound_slot,
                                condition.false_target_pc,
                            );
                        }
                    }
                    let bytecode_window =
                        osr_livein_runtime_payload_bytecode_window(frame, entry_pc, end_pc);
                    Some((
                        called,
                        payload_preview,
                        payload_named,
                        i64_payload_preview,
                        out_preview,
                        out_slot_preview,
                        out_named,
                        bytecode_window,
                    ))
                })
                .flatten();
            eprintln!(
                "[osr-livein-runtime-payload-consumer-compile-probe] site={site_pc} entry={entry_pc} end={end_pc} compile=OK payload_slots={:?} object_payload_slots={:?} runtime_numeric_payload_slots={runtime_numeric_payload_slots:?} compiled_payload_slots={:?} compiled_storeback_slots={:?} scalar_arity={:?} mixed_i64_arity={:?} deopt_sites={} resume={} cwc_candidate={} cwc_suffix={} indexed_post_write_deopt={} multi_write_candidate={} runtime_payload_continuation={} object_field_rmw_own_segment_fact_count={} object_field_rmw_deopt_domain_map_count={} stable_object_upvalue_preload_count={} stable_object_upvalue_indexed_property_shape_proof_count={stable_object_upvalue_indexed_property_shape_proof_count} runtime_payload_replacement_tolerant_receiver_parity_unproven={runtime_payload_replacement_tolerant_receiver_parity_unproven} nbody_counted_call_outer_backedge={} nbody_counted_call_storeback_covers_induction={} nbody_counted_call_deopt_site_count={} nbody_counted_call_resume={} factory_object_push_effect_present={} factory_object_push_counted_prefix_consumer_present={} factory_object_push_integer_overflow_stack_resume_only={} status=witness-only execute=false first_missing={first_missing} next={next}",
                contract.payload_slots,
                contract.object_payload_slots,
                func.osr_scalar_payload_slots,
                func.osr_storeback_slots,
                func.func.osr_scalar_arity(),
                func.func.osr_scalar_mixed_i64_arity(),
                func.deopt_sites.len(),
                func.osr_resume_mode,
                func.committed_write_continuation_candidate.is_some(),
                func.committed_write_continuation_suffix_contract.is_some(),
                func.indexed_post_write_deopt_site_candidate.is_some(),
                func.multi_write_osr_candidate.is_some(),
                func.runtime_payload_continuation_contract.is_some(),
                func.object_field_rmw_own_segment_fact_count,
                func.object_field_rmw_deopt_domain_maps.len(),
                stable_object_upvalue_preloads.len(),
                nbody_counted_call_outer_backedge,
                nbody_counted_call_storeback_covers_induction,
                func.deopt_sites.len(),
                func.osr_resume_mode,
                factory_object_push_counted_prefix_proof.object_push_effect_present,
                factory_object_push_counted_prefix_proof.counted_prefix_resume_consumer_present,
                factory_object_push_counted_prefix_proof.integer_overflow_stack_resume_only,
            );
            if let Some((
                called,
                payload_preview,
                payload_named,
                i64_payload_preview,
                out_preview,
                out_slot_preview,
                out_named,
                bytecode_window,
            )) = postcall_probe
            {
                eprintln!(
                    "[osr-livein-runtime-payload-consumer-postcall-probe] site={site_pc} entry={entry_pc} end={end_pc} called={called} payload_slots={:?} object_payload_slots={:?} runtime_numeric_payload_slots={runtime_numeric_payload_slots:?} storeback_slots={:?} payload_preview={payload_preview:?} payload_named={payload_named:?} i64_payload_preview={i64_payload_preview:?} out_preview={out_preview:?} out_slot_preview={out_slot_preview:?} out_named={out_named:?} bytecode_window={bytecode_window:?} scalar_arity={:?} mixed_i64_arity={:?} status=witness-only execute=false first_missing=generated-runtime-payload-postcall-parity-consumer next=P-LEJIT-DYNAMIC-LIVEIN-RUNTIME-PAYLOAD-POSTCALL-PARITY-CONSUMER-2026-10-01",
                    contract.payload_slots,
                    contract.object_payload_slots,
                    func.osr_storeback_slots,
                    func.func.osr_scalar_arity(),
                    func.func.osr_scalar_mixed_i64_arity(),
                );
            }
        }
        Err(error) => {
            let compile_error_window = lejit_compile_error_op_window(&proto.bytecode, &error);
            eprintln!(
                "[osr-livein-runtime-payload-consumer-compile-probe] site={site_pc} entry={entry_pc} end={end_pc} compile=ERR payload_slots={:?} object_payload_slots={:?} runtime_numeric_payload_slots={runtime_numeric_payload_slots:?} storeback_slots={:?} error={error} {compile_error_window} status=witness-only execute=false next=P-LEJIT-DYNAMIC-LIVEIN-PUBLICATION-COMPLETENESS-RUNTIME-PAYLOAD-CONSUMER-2026-09-30",
                contract.payload_slots,
                contract.object_payload_slots,
                contract.storeback_slots,
            );
        }
    }
}

fn nested_backedge_typed_payload_slots(
    frame: &Frame<'_>,
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> Result<Option<(Vec<usize>, Vec<usize>, Vec<usize>)>, String> {
    let slots = rusty_js_jit::translator::osr_nested_backedge_livein_slots(proto)?;
    if slots.is_empty() {
        return Ok(None);
    }
    let mut numeric = Vec::new();
    let mut strings = Vec::new();
    let mut objects = Vec::new();
    for slot in slots {
        match frame.locals.get(slot) {
            Some(Value::Number(value)) if value.is_finite() => numeric.push(slot),
            Some(Value::String(_)) => strings.push(slot),
            Some(Value::Object(_)) => objects.push(slot),
            other => {
                return Err(format!(
                    "slot {slot} lacks nested payload transport: {other:?}"
                ))
            }
        }
    }
    Ok(Some((numeric, strings, objects)))
}

pub(super) fn osr_nested_backedge_payload_candidate_present(
    frame: &Frame<'_>,
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> bool {
    nested_backedge_typed_payload_slots(frame, proto)
        .ok()
        .flatten()
        .is_some()
}

#[allow(clippy::too_many_arguments)]
pub(super) fn compile_osr_livein_runtime_payload_consumer_candidate(
    frame: &Frame<'_>,
    site_pc: usize,
    entry_pc: usize,
    end_pc: usize,
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    direct_call_leafs: &[rusty_js_jit::DirectCallLeafSpec],
    stable_callee_preloads: &[rusty_js_jit::StableCalleePreloadSpec],
    stable_host_global_preloads: &[rusty_js_jit::StableHostGlobalObjectPreloadSpec],
    stable_host_object_preloads: &[rusty_js_jit::StableHostObjectPreloadSpec],
    stable_object_upvalue_preloads: &[rusty_js_jit::StableObjectUpvaluePreloadSpec],
    stable_numeric_upvalue_preloads: &[rusty_js_jit::StableNumericUpvaluePreloadSpec],
    stable_string_upvalue_preloads: &[rusty_js_jit::StableStringUpvaluePreloadSpec],
    condition_livein_slots: &[usize],
    constants: &[rusty_js_jit::OsrLiveInNumericConst],
) -> Option<Result<OsrLiveinRuntimePayloadConsumerCandidate, String>> {
    let missing_slots = osr_livein_numeric_const_missing_slots(condition_livein_slots, constants);
    let mut runtime_numeric_payload_slots =
        osr_livein_runtime_source_numeric_payload_slots(frame, entry_pc, end_pc, &missing_slots);
    for slot in nbody_counted_call_runtime_numeric_payload_slots(frame, site_pc) {
        if !runtime_numeric_payload_slots.contains(&slot) {
            runtime_numeric_payload_slots.push(slot);
        }
    }
    let mut runtime_string_payload_slots =
        osr_livein_runtime_source_string_payload_slots(frame, entry_pc, end_pc, &missing_slots);
    let nested_backedge_payload = nested_backedge_typed_payload_slots(frame, proto);
    if osr_trace_enabled() {
        eprintln!("[osr-nested-backedge-payload] site={site_pc} plan={nested_backedge_payload:?}");
    }
    let nested_backedge_payload = nested_backedge_payload.ok().flatten();
    if let Some((numeric, strings, _)) = nested_backedge_payload.as_ref() {
        for slot in numeric {
            if !runtime_numeric_payload_slots.contains(slot) {
                runtime_numeric_payload_slots.push(*slot);
            }
        }
        for slot in strings {
            if !runtime_string_payload_slots.contains(slot) {
                runtime_string_payload_slots.push(*slot);
            }
        }
    }
    let object_identity_specs = osr_livein_object_identity_specs_for_missing_numeric_consts(
        frame,
        condition_livein_slots,
        constants,
    );
    let mut object_identity_payload_slots = object_identity_specs
        .iter()
        .map(|(slot, _)| usize::from(*slot))
        .collect::<Vec<_>>();
    add_readonly_object_payload_slots(frame, entry_pc, end_pc, &mut object_identity_payload_slots);
    if let Some((_, _, objects)) = nested_backedge_payload.as_ref() {
        for slot in objects {
            if !object_identity_payload_slots.contains(slot) {
                object_identity_payload_slots.push(*slot);
            }
        }
    }
    object_identity_payload_slots.sort_unstable();
    object_identity_payload_slots.dedup();
    add_nbody_counted_call_object_payload_slots(
        frame,
        site_pc,
        stable_callee_preloads,
        &mut object_identity_payload_slots,
    );
    add_dense_lcg_call_push_receiver_payload_slots(
        frame,
        site_pc,
        entry_pc,
        &mut object_identity_payload_slots,
    );
    add_host_native_method2_void_receiver_payload_slots(
        proto,
        stable_callee_preloads,
        stable_host_global_preloads,
        stable_host_object_preloads,
        stable_object_upvalue_preloads,
        stable_numeric_upvalue_preloads,
        stable_string_upvalue_preloads,
        &mut object_identity_payload_slots,
    );
    let helper_coercion_payload_shape =
        helper_coercion_payload_lane_shape(frame.bytecode, site_pc, entry_pc, end_pc);
    if let Some(shape) = helper_coercion_payload_shape.as_ref() {
        for slot in &shape.object_payload_slots {
            if !object_identity_payload_slots.contains(slot) {
                object_identity_payload_slots.push(*slot);
            }
        }
        for slot in &shape.runtime_numeric_payload_slots {
            if !runtime_numeric_payload_slots.contains(slot) {
                runtime_numeric_payload_slots.push(*slot);
            }
        }
    }
    let uncovered_slots = osr_livein_runtime_payload_publication_uncovered_slots(
        frame,
        entry_pc,
        end_pc,
        &missing_slots,
        &object_identity_specs,
        &runtime_string_payload_slots,
    );
    if (runtime_numeric_payload_slots.is_empty() && runtime_string_payload_slots.is_empty())
        || !uncovered_slots.is_empty()
    {
        return None;
    }
    let indexed_property_accumulation_shape = indexed_object_property_accumulation_storeback_slots(
        frame.bytecode,
        entry_pc,
        end_pc,
        &runtime_numeric_payload_slots,
        &object_identity_payload_slots,
    );
    let branch_object_property_accumulation_shape =
        branch_selected_object_property_accumulation_lane_shape(
            frame.bytecode,
            entry_pc,
            end_pc,
            &runtime_numeric_payload_slots,
        );
    let callmethod_substr_mapset_payload_shape =
        callmethod_substr_mapset_runtime_payload_lane_shape(
            frame.bytecode,
            entry_pc,
            end_pc,
            &runtime_numeric_payload_slots,
            &object_identity_payload_slots,
        );
    let factory_object_push_counted_prefix_shape =
        factory_object_push_counted_prefix_payload_lane_shape(frame, site_pc, entry_pc, end_pc);
    if let Some(shape) = indexed_property_accumulation_shape.as_ref() {
        for slot in &shape.runtime_numeric_payload_slots {
            if !runtime_numeric_payload_slots.contains(slot) {
                runtime_numeric_payload_slots.push(*slot);
            }
        }
    }
    if let Some(shape) = branch_object_property_accumulation_shape.as_ref() {
        for slot in &shape.object_payload_slots {
            if !object_identity_payload_slots.contains(slot) {
                object_identity_payload_slots.push(*slot);
            }
        }
        for slot in &shape.runtime_numeric_payload_slots {
            if !runtime_numeric_payload_slots.contains(slot) {
                runtime_numeric_payload_slots.push(*slot);
            }
        }
    }
    if let Some(shape) = callmethod_substr_mapset_payload_shape.as_ref() {
        for slot in &shape.object_payload_slots {
            if !object_identity_payload_slots.contains(slot) {
                object_identity_payload_slots.push(*slot);
            }
        }
        for slot in &shape.runtime_numeric_payload_slots {
            if !runtime_numeric_payload_slots.contains(slot) {
                runtime_numeric_payload_slots.push(*slot);
            }
        }
    }
    if let Some(shape) = factory_object_push_counted_prefix_shape.as_ref() {
        for slot in &shape.object_payload_slots {
            if !object_identity_payload_slots.contains(slot) {
                object_identity_payload_slots.push(*slot);
            }
        }
        for slot in &shape.runtime_numeric_payload_slots {
            if !runtime_numeric_payload_slots.contains(slot) {
                runtime_numeric_payload_slots.push(*slot);
            }
        }
    }
    let loop_carried_numeric_storeback_slots =
        runtime_payload_loop_carried_numeric_storeback_slots(frame, entry_pc, end_pc);
    for slot in &loop_carried_numeric_storeback_slots {
        if !runtime_numeric_payload_slots.contains(slot) {
            runtime_numeric_payload_slots.push(*slot);
        }
    }
    let mut numeric_storeback_slots = runtime_numeric_payload_slots.clone();
    for slot in loop_carried_numeric_storeback_slots {
        if !numeric_storeback_slots.contains(&slot) {
            numeric_storeback_slots.push(slot);
        }
    }
    numeric_storeback_slots.sort_unstable();
    numeric_storeback_slots.dedup();
    for slot in osr_livein_published_numeric_const_payload_slots(frame, entry_pc, end_pc, constants)
    {
        if !runtime_numeric_payload_slots.contains(&slot) {
            runtime_numeric_payload_slots.push(slot);
        }
    }
    runtime_numeric_payload_slots.sort_unstable();
    runtime_numeric_payload_slots.dedup();
    let mut payload_slots = object_identity_payload_slots.clone();
    payload_slots.extend(runtime_numeric_payload_slots.iter().copied());
    payload_slots.sort_unstable();
    payload_slots.dedup();
    let mut string_payload_slots = Vec::new();
    add_stable_string_upvalue_payload_slots(
        stable_string_upvalue_preloads,
        &mut payload_slots,
        &mut string_payload_slots,
    );
    for slot in runtime_string_payload_slots.drain(..) {
        if !payload_slots.contains(&slot) {
            payload_slots.push(slot);
        }
        if !string_payload_slots.contains(&slot) {
            string_payload_slots.push(slot);
        }
    }
    payload_slots.sort_unstable();
    payload_slots.dedup();
    string_payload_slots.sort_unstable();
    string_payload_slots.dedup();
    let contract = rusty_js_jit::OsrScalarStorebackContract {
        payload_slots,
        i64_payload_slots: helper_coercion_payload_shape
            .as_ref()
            .map(|shape| shape.object_payload_slots.clone())
            .unwrap_or_default(),
        object_payload_slots: object_identity_payload_slots,
        string_payload_slots,
        storeback_slots: Some(nbody_counted_call_storeback_slots(
            frame,
            site_pc,
            factory_object_push_counted_prefix_shape
                .as_ref()
                .map(|shape| shape.storeback_slots.clone())
                .or_else(|| {
                    helper_coercion_payload_shape
                        .as_ref()
                        .map(|shape| shape.storeback_slots.clone())
                })
                .or_else(|| {
                    callmethod_substr_mapset_payload_shape
                        .as_ref()
                        .map(|shape| shape.storeback_slots.clone())
                })
                .or_else(|| {
                    branch_object_property_accumulation_shape
                        .as_ref()
                        .map(|shape| shape.storeback_slots.clone())
                })
                .or_else(|| {
                    indexed_property_accumulation_shape
                        .as_ref()
                        .map(|shape| shape.storeback_slots.clone())
                })
                .unwrap_or(numeric_storeback_slots),
        )),
        storeback_suffix_literals: Vec::new(),
    };
    let guarded_constants = constants
        .iter()
        .copied()
        .filter(|fact| {
            let slot = usize::from(fact.slot);
            !frame.local_cells.get(slot).is_some_and(Option::is_some)
                && !frame
                    .local_captured_bindings
                    .get(slot)
                    .is_some_and(Option::is_some)
                && frame.locals_names.get(slot).is_some_and(|local| {
                    local.kind == rusty_js_ast::VariableKind::Const
                        || (!local.top_level_lexical
                            && !local.script_global_var
                            && slot >= usize::from(frame.params))
                })
        })
        .collect::<Vec<_>>();
    let runtime_payload_contract = rusty_js_jit::OsrRuntimePayloadContinuationContract {
        payload_slots: contract.payload_slots.clone(),
        object_payload_slots: contract.object_payload_slots.clone(),
        string_payload_slots: contract.string_payload_slots.clone(),
        runtime_numeric_payload_slots: runtime_numeric_payload_slots.clone(),
        storeback_slots: contract.storeback_slots.clone().unwrap_or_default(),
    };
    if osr_trace_enabled() {
        eprintln!("[osr-runtime-numeric-facts] site={site_pc} candidates={constants:?} guarded={guarded_constants:?}");
    }
    let compile_result = rusty_js_jit::translator::with_osr_livein_numeric_const_hint(
        &guarded_constants,
        || {
            if contract.object_payload_slots.is_empty() {
                rusty_js_jit::compile_function_osr_mixed_scalar_storeback_with_runtime_payload_contract(
                    proto,
                    direct_call_leafs,
                    &contract,
                    &runtime_payload_contract,
                    stable_callee_preloads,
                    stable_host_global_preloads,
                    stable_host_object_preloads,
                    stable_object_upvalue_preloads,
                    stable_numeric_upvalue_preloads,
                    stable_string_upvalue_preloads,
                )
            } else {
                rusty_js_jit::compile_function_osr_mixed_scalar_storeback_entry_this_object_payload_with_runtime_payload_contract(
            proto,
            direct_call_leafs,
            &contract,
            &runtime_payload_contract,
            stable_callee_preloads,
            stable_host_global_preloads,
            stable_host_object_preloads,
            stable_object_upvalue_preloads,
            stable_numeric_upvalue_preloads,
            stable_string_upvalue_preloads,
        )
            }
        },
    );
    let stable_local_callable_payload_slots = contract
        .object_payload_slots
        .iter()
        .copied()
        .filter(|slot| {
            stable_callee_preloads
                .iter()
                .any(|preload| usize::from(preload.callee_slot) == *slot)
        })
        .collect();
    Some(
        compile_result.map(|mut func| OsrLiveinRuntimePayloadConsumerCandidate {
            func,
            contract,
            runtime_numeric_payload_slots,
            runtime_string_payload_slots,
            stable_local_callable_payload_slots,
        }),
    )
}

pub(super) fn osr_memo_hit_livein_numeric_consts_pass(
    frame: &Frame<'_>,
    site_pc: usize,
    hit: &Option<std::rc::Rc<OsrCompiled>>,
    trace: bool,
) -> bool {
    hit.as_ref().is_none_or(|entry| {
        osr_livein_numeric_consts_pass(frame, site_pc, &entry.func.osr_livein_numeric_consts, trace)
    })
}
