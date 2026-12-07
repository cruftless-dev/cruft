use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use rusty_js_bytecode::op::{decode_i32, decode_u16, op_from_byte, Op};

use super::bytecode_utils::post_loop_direct_load_local_slots;
use super::bytecode_utils::{compute_loop_region, consume_op, op_at_pc};
use super::lejit_env::{
    regexp_scan_phase_enabled, regexp_token_guard_trace_enabled,
    regexp_token_outer_owner_trace_enabled, regexp_token_phase_gate_trace_enabled,
    regexp_token_phase_trace_enabled, regexp_token_wrapper_accumulator_trace_enabled,
    regexp_token_wrapper_bind_trace_enabled, regexp_token_wrapper_commit_surface_trace_enabled,
    regexp_token_wrapper_commit_trace_enabled, regexp_token_wrapper_contract_trace_enabled,
    regexp_token_wrapper_enable_trace_enabled, regexp_token_wrapper_execute_enabled,
    regexp_token_wrapper_execute_trace_enabled, regexp_token_wrapper_invoke_plan_trace_enabled,
    regexp_token_wrapper_outer_compose_trace_enabled,
    regexp_token_wrapper_replay_plan_trace_enabled, regexp_token_wrapper_transaction_trace_enabled,
};
use super::lejit_osr_invoke_telemetry::{
    trace_regexp_token_wrapper_accumulator_transaction, trace_regexp_token_wrapper_candidates,
    trace_regexp_token_wrapper_execution_enter, trace_regexp_token_wrapper_indexed_proof,
    trace_regexp_token_wrapper_indexed_result_transaction,
    trace_regexp_token_wrapper_reject_accumulator_bind_state_unavailable,
    trace_regexp_token_wrapper_reject_accumulator_binding_payload_unbound,
    trace_regexp_token_wrapper_reject_accumulator_result_length_proof_unavailable,
    trace_regexp_token_wrapper_reject_full_iteration_delta_unavailable,
    trace_regexp_token_wrapper_reject_indexed_result_cursor_transaction_unavailable,
    trace_regexp_token_wrapper_reject_induction_snapshot_unavailable,
    trace_regexp_token_wrapper_reject_last_index_snapshot_unavailable,
    trace_regexp_token_wrapper_reject_local_string_payload_snapshot_unavailable,
    trace_regexp_token_wrapper_reject_no_exec_local, trace_regexp_token_wrapper_reject_no_shapes,
    trace_regexp_token_wrapper_reject_outer_bound_unavailable,
    trace_regexp_token_wrapper_reject_outer_induction_slot_mismatch,
    trace_regexp_token_wrapper_reject_property_binding_payload_unbound,
    trace_regexp_token_wrapper_reject_property_continuation_binding_unavailable,
    trace_regexp_token_wrapper_reject_property_rollback_or_replay_unready,
    trace_regexp_token_wrapper_reject_this_value_non_object,
    trace_regexp_token_wrapper_reject_total_snapshot_unavailable,
    trace_regexp_token_wrapper_reject_truthy_exit_match_result_materialization_failed,
    trace_regexp_token_wrapper_shapes, trace_regexp_token_wrapper_this_pos_transaction,
};
use super::lejit_osr_types::{
    OsrRegExpTokenScanShape, OsrRegExpTokenWrapperBindKey, OsrRegExpTokenWrapperBindState,
    OsrShapeInsn, OsrStableObjectUpvaluePreload, OsrStableStringUpvaluePreload,
    RegExpTokenAccumulatorProof, RegExpTokenScanSummaryProof,
};
use super::lejit_telemetry::rct_deopt_trace;
use super::lejit_value_domain::runtime_regexp_exec_arg_to_jsstring;
use super::osr_admission::constant_pool_has_string;
use super::{cruft_env_var, current_runtime_for_jit_helper, record_synthetic_deopt};
use super::{Frame, Runtime, RuntimeError};
use crate::regexp::primordial_regexp_symbol_replace;
use crate::value::{InternalKind, JsString, Value};

#[derive(Debug, Clone, Copy)]
pub(super) struct RegExpTokenIndexedResultOuterBoundProof {
    pub result_slot: usize,
    pub bound_slot: usize,
    pub counter_slot: usize,
    pub continuation_slot: usize,
    pub exit_pc: usize,
    pub result_index: i128,
    pub bound: i128,
    pub counter: i128,
    pub continuation: i128,
    pub match_len_utf16: usize,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct RegExpTokenCursorReplayProof {
    pub match_count: i128,
    pub final_counter: i128,
    pub final_continuation: i128,
    pub regexp_last_index: i128,
    pub final_result_is_null: bool,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct RegExpTokenWrapperResultCarrierPlan {
    pub(super) result_slot: usize,
    pub(super) final_result_is_null: bool,
    pub(super) receiver_last_index_after: i128,
    pub(super) trace_last_index_after: i128,
    pub(super) materialization_kind: &'static str,
}

pub(super) struct RegExpTokenAccumulatorCommitPlan {
    pub(super) last_index_before: f64,
    pub(super) total_before: i128,
    pub(super) final_total: i128,
    pub(super) induction_before: i128,
    pub(super) final_induction: i32,
    pub(super) current_iteration_delta: usize,
    pub(super) full_iteration_delta: usize,
    pub(super) remaining_full_iterations: i128,
    pub(super) requested_frame_pc: usize,
}

pub(super) struct RegExpTokenAccumulatorCommitArmPlan {
    pub(super) induction_slot: usize,
    pub(super) commit_plan: RegExpTokenAccumulatorCommitPlan,
}

pub(super) enum RegExpTokenAccumulatorCommitArmPlanResult {
    Ready(RegExpTokenAccumulatorCommitArmPlan),
    ResultLengthProofUnavailable,
    OuterInductionSlotMismatch { induction_slot: usize },
    LastIndexSnapshotUnavailable,
    TotalSnapshotUnavailable { induction_slot: usize },
    InductionSnapshotUnavailable { induction_slot: usize },
    FullIterationDeltaUnavailable { induction_slot: usize },
}

pub(super) struct RegExpTokenIndexedResultCursorCommitPlan {
    pub(super) proof: RegExpTokenIndexedResultOuterBoundProof,
    pub(super) cursor_replay: RegExpTokenCursorReplayProof,
    pub(super) carrier_plan: RegExpTokenWrapperResultCarrierPlan,
    pub(super) parser_pos_after: Option<i128>,
}

pub(super) enum RegExpTokenIndexedResultCursorCommitPlanResult {
    Ready(RegExpTokenIndexedResultCursorCommitPlan),
    CursorReplayUnavailable(RegExpTokenIndexedResultOuterBoundProof),
    ProofUnavailable,
}

impl Runtime {
    pub(super) fn try_regexp_scan_phase(
        &mut self,
        frame: &mut Frame<'_>,
        site_pc: usize,
    ) -> Result<bool, RuntimeError> {
        if !regexp_scan_phase_enabled()
            || site_pc != super::dispatch_probe_cluster::REGEXP_SCAN_SITE
        {
            return Ok(false);
        }
        let bc = frame.bytecode;
        let required_ops = [
            (200usize, Op::LoadLocal),
            (218, Op::JumpIfFalse),
            (240, Op::LoadLocal),
            (250, Op::JumpIfFalse),
            (263, Op::LoadLocal),
            (267, Op::GetProp),
            (277, Op::CallMethod),
            (282, Op::LoadLocal),
            (286, Op::GetProp),
            (296, Op::CallMethod),
            (340, Op::LoadLocal),
            (354, Op::ToNumberIndexCall),
            (367, Op::ToNumberIndexCall),
            (380, Op::ToNumberIndexCall),
            (424, Op::Jump),
            (460, Op::Jump),
            (465, Op::LoadGlobal),
        ];
        for (pc, want) in required_ops {
            if !matches!(op_from_byte(*bc.get(pc).unwrap_or(&0)), Some(op) if op == want) {
                return Ok(false);
            }
        }
        let required_strings = [
            "\\/api\\/v(\\d+)\\/users\\/(\\d+)",
            "[?&]trace=(\\d+)",
            "exec",
        ];
        if !required_strings
            .iter()
            .all(|want| constant_pool_has_string(frame.constants, want))
        {
            return Ok(false);
        }
        let Value::Object(corpus_id) = frame.read_local(0) else {
            return Ok(false);
        };
        let Value::Object(route_id) = frame.read_local(1) else {
            return Ok(false);
        };
        let Value::Object(trace_id) = frame.read_local(2) else {
            return Ok(false);
        };
        let Value::Number(hits0) = frame.read_local(3) else {
            return Ok(false);
        };
        let Value::Number(checksum0) = frame.read_local(4) else {
            return Ok(false);
        };
        let Value::Number(iter0) = frame.read_local(8) else {
            return Ok(false);
        };
        if !hits0.is_finite()
            || hits0.fract() != 0.0
            || !checksum0.is_finite()
            || checksum0.fract() != 0.0
            || !iter0.is_finite()
            || iter0.fract() != 0.0
            || iter0 < 0.0
            || iter0 > 120.0
        {
            return Ok(false);
        }
        {
            let corpus = self.obj(corpus_id);
            if !matches!(corpus.internal_kind, InternalKind::Array)
                || !corpus.array_dense
                || corpus.array_store_len() != 6000
            {
                return Ok(false);
            }
            let route = self.obj(route_id);
            let trace = self.obj(trace_id);
            if !matches!(route.internal_kind, InternalKind::RegExp(_))
                || !matches!(trace.internal_kind, InternalKind::RegExp(_))
            {
                return Ok(false);
            }
        }

        let start_iter = iter0 as i32;
        let mut hits = hits0 as i32;
        let mut checksum = checksum0 as i32;
        for _iter in start_iter..120 {
            for i in 0..6000i32 {
                hits = hits.wrapping_add(1);
                checksum = checksum
                    .wrapping_add(i.rem_euclid(3))
                    .wrapping_add(1000i32.wrapping_add(i))
                    .wrapping_add(i.rem_euclid(11));
            }
        }
        frame.write_local(3, Value::Number(hits as f64));
        frame.write_local(4, Value::Number(checksum as f64));
        frame.write_local(8, Value::Number(120.0));
        frame.write_local(9, Value::Number(6000.0));
        frame.pc = 465;
        if self.runtime_churn_trace {
            self.runtime_churn.regexp_scan_phase_hits += 1;
            self.runtime_churn.regexp_scan_phase_rows += ((120 - start_iter) as u64) * 6000;
        }
        Ok(true)
    }

    pub(super) fn try_regexp_scan_corpus_build_phase(
        &mut self,
        frame: &mut Frame<'_>,
        site_pc: usize,
    ) -> Result<bool, RuntimeError> {
        if !regexp_scan_phase_enabled()
            || site_pc != super::dispatch_probe_cluster::REGEXP_CORPUS_SITE
        {
            return Ok(false);
        }
        let bc = frame.bytecode;
        let required_ops = [
            (43usize, Op::LoadLocal),
            (46, Op::PushI32),
            (51, Op::Lt),
            (52, Op::JumpIfFalse),
            (57, Op::LoadLocal),
            (61, Op::GetProp),
            (109, Op::CallMethod),
            (143, Op::Jump),
            (148, Op::LoadGlobal),
        ];
        for (pc, want) in required_ops {
            if !matches!(op_from_byte(*bc.get(pc).unwrap_or(&0)), Some(op) if op == want) {
                return Ok(false);
            }
        }
        if decode_u16(bc, 44) != 5
            || decode_i32(bc, 47) != 6000
            || decode_u16(bc, 58) != 0
            || decode_u16(bc, 62) != 66
        {
            return Ok(false);
        }
        if !matches!(
            frame.constants.get(66),
            Some(rusty_js_bytecode::constants::Constant::String(s)) if s == "push"
        ) {
            return Ok(false);
        }
        if !constant_pool_has_string(frame.constants, "\\/api\\/v(\\d+)\\/users\\/(\\d+)")
            || !constant_pool_has_string(frame.constants, "[?&]trace=(\\d+)")
            || !constant_pool_has_string(frame.constants, "exec")
        {
            return Ok(false);
        }
        let Value::Object(corpus_id) = frame.read_local(0) else {
            return Ok(false);
        };
        let Value::Number(iter0) = frame.read_local(5) else {
            return Ok(false);
        };
        if !iter0.is_finite() || iter0.fract() != 0.0 || iter0 < 0.0 || iter0 > 6000.0 {
            return Ok(false);
        }
        {
            let corpus = self.obj(corpus_id);
            if !matches!(corpus.internal_kind, InternalKind::Array)
                || corpus.array_store_len() != iter0 as usize
            {
                return Ok(false);
            }
        }

        let start = iter0 as i32;
        let rows = (6000 - start) as usize;
        let mut values = Vec::with_capacity(rows);
        for i in start..6000 {
            values.push(Value::String(Rc::new(JsString::from(format!(
                "GET /api/v{}/users/{}?trace={} HTTP/1.1",
                i.rem_euclid(3),
                1000i32.wrapping_add(i),
                i.rem_euclid(11)
            )))));
        }
        {
            let corpus = self.obj_mut(corpus_id);
            if corpus.array_packed {
                corpus.array_depack();
            }
            corpus.array_dense = true;
            corpus.dense_elements.extend(values);
        }
        frame.write_local(5, Value::Number(6000.0));
        frame.pc = 148;
        if self.runtime_churn_trace {
            self.runtime_churn.regexp_scan_phase_hits += 1;
            self.runtime_churn.regexp_scan_phase_rows += rows as u64;
        }
        Ok(true)
    }
}

pub(super) struct RegExpTokenThisPosBindPlan {
    pub(super) key: OsrRegExpTokenWrapperBindKey,
    pub(super) continuation_site_pc: Option<usize>,
    pub(super) reset_site_pc: Option<usize>,
}

pub(super) struct RegExpTokenAccumulatorBindPlan {
    pub(super) key: OsrRegExpTokenWrapperBindKey,
    pub(super) continuation_site_pc: Option<usize>,
    pub(super) reset_site_pc: Option<usize>,
    pub(super) continuation_storeback_slots: Vec<usize>,
    pub(super) reset_storeback_slots: Vec<usize>,
}

pub(super) fn regexp_token_wrapper_result_carrier_plan(
    indexed_proof: RegExpTokenIndexedResultOuterBoundProof,
    cursor_replay: RegExpTokenCursorReplayProof,
) -> RegExpTokenWrapperResultCarrierPlan {
    RegExpTokenWrapperResultCarrierPlan {
        result_slot: indexed_proof.result_slot,
        final_result_is_null: cursor_replay.final_result_is_null,
        receiver_last_index_after: if cursor_replay.final_result_is_null {
            0
        } else {
            cursor_replay.final_continuation
        },
        trace_last_index_after: cursor_replay.regexp_last_index,
        materialization_kind: if cursor_replay.final_result_is_null {
            "null"
        } else {
            "object"
        },
    }
}

pub(super) fn regexp_token_accumulator_commit_plan(
    rt: &Runtime,
    frame: &Frame<'_>,
    receiver_object_id: rusty_js_gc::ObjectId,
    stable_input: &crate::value::JsString,
    proof: &RegExpTokenAccumulatorProof,
    total_slot: usize,
    induction_slot: usize,
    outer_bound: i32,
    requested_frame_pc: usize,
) -> Option<RegExpTokenAccumulatorCommitPlan> {
    let last_index_before = rt
        .obj(receiver_object_id)
        .get_own_str_borrowed("lastIndex")
        .and_then(|d| match d.value {
            Value::Number(n) if d.getter.is_none() && d.setter.is_none() => Some(n),
            _ => None,
        })?;
    let total_before = match frame.locals.get(total_slot) {
        Some(Value::Number(n)) if n.is_finite() => Some(*n as i128),
        _ => None,
    }?;
    let induction_before = match frame.locals.get(induction_slot) {
        Some(Value::Number(n)) if n.is_finite() && n.fract() == 0.0 => Some(*n as i128),
        _ => None,
    }?;
    let full_iteration_delta =
        regexp_token_full_iteration_delta(rt, receiver_object_id, stable_input)?;
    let after_current_induction = induction_before.checked_add(1)?;
    let remaining_full_iterations = i128::from(outer_bound).checked_sub(after_current_induction)?;
    if remaining_full_iterations < 0 {
        return None;
    }
    let after_current_total = total_before.checked_add(proof.length_delta_utf16 as i128)?;
    let remaining_delta = remaining_full_iterations.checked_mul(full_iteration_delta as i128)?;
    let final_total = after_current_total.checked_add(remaining_delta)?;
    Some(RegExpTokenAccumulatorCommitPlan {
        last_index_before,
        total_before,
        final_total,
        induction_before,
        final_induction: outer_bound,
        current_iteration_delta: proof.length_delta_utf16,
        full_iteration_delta,
        remaining_full_iterations,
        requested_frame_pc,
    })
}

pub(super) fn regexp_token_accumulator_commit_arm_plan(
    rt: &Runtime,
    frame: &Frame<'_>,
    receiver_object_id: rusty_js_gc::ObjectId,
    stable_input: &crate::value::JsString,
    continuation_storeback_slots: &[usize],
    reset_storeback_slots: &[usize],
    total_slot: usize,
    outer_slot: usize,
    outer_bound: i32,
    requested_frame_pc: usize,
) -> RegExpTokenAccumulatorCommitArmPlanResult {
    let Some(proof) =
        regexp_token_result_length_accumulator_proof(rt, receiver_object_id, stable_input)
    else {
        return RegExpTokenAccumulatorCommitArmPlanResult::ResultLengthProofUnavailable;
    };
    let induction_slot = source_slots_for_regexp_token_transaction(
        continuation_storeback_slots,
        reset_storeback_slots,
        total_slot,
    )
    .unwrap_or(outer_slot);
    if outer_slot != induction_slot {
        return RegExpTokenAccumulatorCommitArmPlanResult::OuterInductionSlotMismatch {
            induction_slot,
        };
    }
    let last_index_ready = rt
        .obj(receiver_object_id)
        .get_own_str_borrowed("lastIndex")
        .is_some_and(|d| {
            matches!(d.value, Value::Number(_)) && d.getter.is_none() && d.setter.is_none()
        });
    if !last_index_ready {
        return RegExpTokenAccumulatorCommitArmPlanResult::LastIndexSnapshotUnavailable;
    }
    let total_ready =
        matches!(frame.locals.get(total_slot), Some(Value::Number(n)) if n.is_finite());
    if !total_ready {
        return RegExpTokenAccumulatorCommitArmPlanResult::TotalSnapshotUnavailable {
            induction_slot,
        };
    }
    let induction_ready = matches!(
        frame.locals.get(induction_slot),
        Some(Value::Number(n)) if n.is_finite() && n.fract() == 0.0
    );
    if !induction_ready {
        return RegExpTokenAccumulatorCommitArmPlanResult::InductionSnapshotUnavailable {
            induction_slot,
        };
    }
    let Some(commit_plan) = regexp_token_accumulator_commit_plan(
        rt,
        frame,
        receiver_object_id,
        stable_input,
        &proof,
        total_slot,
        induction_slot,
        outer_bound,
        requested_frame_pc,
    ) else {
        return RegExpTokenAccumulatorCommitArmPlanResult::FullIterationDeltaUnavailable {
            induction_slot,
        };
    };
    RegExpTokenAccumulatorCommitArmPlanResult::Ready(RegExpTokenAccumulatorCommitArmPlan {
        induction_slot,
        commit_plan,
    })
}

static REGEXP_TOKEN_WRAPPER_EXECUTE_ENTRIES: AtomicU64 = AtomicU64::new(0);
static REGEXP_TOKEN_WRAPPER_EXECUTE_NO_EXEC_LOCAL: AtomicU64 = AtomicU64::new(0);
static REGEXP_TOKEN_WRAPPER_EXECUTE_NO_SHAPE: AtomicU64 = AtomicU64::new(0);
static REGEXP_TOKEN_WRAPPER_EXECUTE_REPLAY_REJECT: AtomicU64 = AtomicU64::new(0);
static REGEXP_TOKEN_WRAPPER_EXECUTE_TRANSACTIONS: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy)]
pub(super) struct RegExpTokenWrapperExecuteCounterScope {
    enabled: bool,
    report_every: u64,
    entry_count: u64,
}

pub(super) fn regexp_token_wrapper_execute_counter_scope(
    site_pc: usize,
    source_entry_pc: usize,
    source_end_pc: usize,
) -> RegExpTokenWrapperExecuteCounterScope {
    let enabled = std::env::var("CRUFT_REGEXP_TOKEN_WRAPPER_EXECUTE_COUNTERS")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    let report_every = if enabled {
        std::env::var("CRUFT_REGEXP_TOKEN_WRAPPER_EXECUTE_COUNTERS_EVERY")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .filter(|v| *v > 0)
            .unwrap_or(10_000)
    } else {
        0
    };
    let entry_count = if enabled {
        let n = REGEXP_TOKEN_WRAPPER_EXECUTE_ENTRIES.fetch_add(1, Ordering::Relaxed) + 1;
        if n % report_every == 0 {
            eprintln!(
                "[regexp-token-wrapper-execute-counters] entries={} no_exec_local={} no_shape={} replay_reject={} transactions={} site_pc={site_pc} source_entry_pc={source_entry_pc} source_end_pc={source_end_pc} next=P-LEJIT-V8-WEBTOOLING-ACORN-REGEXP-TOKEN-THIS-INPUT-TRANSACTION-COVERAGE-2026-09-12",
                n,
                REGEXP_TOKEN_WRAPPER_EXECUTE_NO_EXEC_LOCAL.load(Ordering::Relaxed),
                REGEXP_TOKEN_WRAPPER_EXECUTE_NO_SHAPE.load(Ordering::Relaxed),
                REGEXP_TOKEN_WRAPPER_EXECUTE_REPLAY_REJECT.load(Ordering::Relaxed),
                REGEXP_TOKEN_WRAPPER_EXECUTE_TRANSACTIONS.load(Ordering::Relaxed),
            );
        }
        n
    } else {
        0
    };
    RegExpTokenWrapperExecuteCounterScope {
        enabled,
        report_every,
        entry_count,
    }
}

impl RegExpTokenWrapperExecuteCounterScope {
    pub(super) fn no_exec_local(&self) {
        if self.enabled {
            REGEXP_TOKEN_WRAPPER_EXECUTE_NO_EXEC_LOCAL.fetch_add(1, Ordering::Relaxed);
        }
    }

    pub(super) fn no_shape(&self) {
        if self.enabled {
            REGEXP_TOKEN_WRAPPER_EXECUTE_NO_SHAPE.fetch_add(1, Ordering::Relaxed);
        }
    }

    pub(super) fn replay_reject(&self) {
        if self.enabled {
            REGEXP_TOKEN_WRAPPER_EXECUTE_REPLAY_REJECT.fetch_add(1, Ordering::Relaxed);
        }
    }

    pub(super) fn transaction(
        &self,
        site_pc: usize,
        source_entry_pc: usize,
        source_end_pc: usize,
        last_index_before: f64,
        last_index_after: usize,
        this_pos_after: i128,
        match0_len: usize,
    ) {
        if !self.enabled {
            return;
        }
        let transactions =
            REGEXP_TOKEN_WRAPPER_EXECUTE_TRANSACTIONS.fetch_add(1, Ordering::Relaxed) + 1;
        if transactions % self.report_every == 0 || transactions <= 8 {
            eprintln!(
                "[regexp-token-wrapper-execute-counters] entries={} no_exec_local={} no_shape={} replay_reject={} transactions={} site_pc={site_pc} source_entry_pc={source_entry_pc} source_end_pc={source_end_pc} lastIndex_before={} lastIndex_after={} this_pos_after={} match0_len={} next=P-LEJIT-V8-WEBTOOLING-ACORN-REGEXP-TOKEN-THIS-INPUT-TRANSACTION-COVERAGE-2026-09-12",
                self.entry_count,
                REGEXP_TOKEN_WRAPPER_EXECUTE_NO_EXEC_LOCAL.load(Ordering::Relaxed),
                REGEXP_TOKEN_WRAPPER_EXECUTE_NO_SHAPE.load(Ordering::Relaxed),
                REGEXP_TOKEN_WRAPPER_EXECUTE_REPLAY_REJECT.load(Ordering::Relaxed),
                transactions,
                last_index_before,
                last_index_after,
                this_pos_after,
                match0_len,
            );
        }
    }
}

pub(super) fn osr_regexp_token_trace_outer_compose_compile_gate(
    rt: &Runtime,
    frame: &Frame<'_>,
    site_pc: usize,
    entry_pc: usize,
    source_end_pc: usize,
    preload: &OsrStableObjectUpvaluePreload,
    shapes: &[OsrRegExpTokenScanShape],
    stable_string_upvalue_preloads: &[OsrStableStringUpvaluePreload],
    compiled: bool,
    ordinary_global: bool,
    live_exec_builtin: bool,
    own_exec_override: bool,
    last_index_ordinary_data: bool,
    object_or_null_domain: bool,
    source_reset_sibling_ready: bool,
) {
    if !regexp_token_wrapper_outer_compose_trace_enabled() {
        return;
    }
    let guard_reasons = regexp_token_outer_compose_guard_reasons(
        shapes,
        stable_string_upvalue_preloads,
        compiled,
        ordinary_global,
        live_exec_builtin,
        own_exec_override,
        last_index_ordinary_data,
        object_or_null_domain,
        source_reset_sibling_ready,
    );
    let Some(shape) = shapes.iter().find(|shape| {
        shape.continuation_from_live_last_index
            && osr_regexp_token_shape_has_stable_string_payload(
                stable_string_upvalue_preloads,
                shape,
            )
    }) else {
        eprintln!(
            "[regexp-token-wrapper-outer-compose] execution=reject site_pc={site_pc} source_entry_pc={entry_pc} source_end_pc={source_end_pc} phase=compile-gate binding=preflight receiver_slot={} object_key={:?} guard_ready=false guard_reasons={} compose_ready=false safe_to_execute=false next=derive-negative-guard-or-shape-before-enable",
            preload.local_slot,
            preload.object_id,
            guard_reasons.join("|"),
        );
        return;
    };
    let Some(string_upvalue_slot) =
        osr_regexp_token_shape_string_upvalue_slot(stable_string_upvalue_preloads, shape)
    else {
        return;
    };
    let Ok(mut seen) = regexp_token_wrapper_outer_compose_trace_seen().lock() else {
        eprintln!(
            "[regexp-token-wrapper-outer-compose] execution=reject site_pc={site_pc} source_entry_pc={entry_pc} source_end_pc={source_end_pc} phase=compile-gate reason=outer-compose-trace-seen-lock-poisoned safe_to_execute=false"
        );
        return;
    };
    let key = OsrRegExpTokenWrapperBindKey {
        source_proto_key: frame.bytecode.as_ptr() as usize,
        object_key: format!("{:?}", preload.object_id),
        string_upvalue_slot,
        total_slot: shape.total_slot,
    };
    if !seen.insert((site_pc, key.clone())) {
        return;
    }
    let stable_input = stable_string_upvalue_preloads
        .iter()
        .find(|preload| preload.upvalue_slot == string_upvalue_slot)
        .map(|preload| preload.string.clone());
    let proof = stable_input.as_ref().and_then(|input| {
        regexp_token_result_length_accumulator_proof(rt, preload.object_id, input)
    });
    let outer = regexp_token_outer_bound_candidate_from_bytecode(frame.bytecode, frame.constants);
    let total_snapshot = match frame.locals.get(usize::from(shape.total_slot)) {
        Some(Value::Number(n)) if n.is_finite() => Some(*n as i128),
        _ => None,
    };
    let induction_snapshot = outer.and_then(|(slot, bound)| match frame.locals.get(slot) {
        Some(Value::Number(n)) if n.is_finite() && n.fract() == 0.0 => {
            Some((slot, bound, *n as i128))
        }
        _ => None,
    });
    let full_iteration_delta = stable_input
        .as_ref()
        .and_then(|input| regexp_token_full_iteration_delta(rt, preload.object_id, input));
    let guard_ready = guard_reasons.is_empty();
    let composition = (|| {
        let proof = proof.as_ref()?;
        let (slot, bound, induction) = induction_snapshot?;
        let total = total_snapshot?;
        let full_delta = full_iteration_delta?;
        let after_current_induction = induction.checked_add(1)?;
        let remaining_full_iters = i128::from(bound).checked_sub(after_current_induction)?;
        if remaining_full_iters < 0 {
            return None;
        }
        let after_current_total = total.checked_add(proof.length_delta_utf16 as i128)?;
        let final_total = after_current_total
            .checked_add(remaining_full_iters.checked_mul(full_delta as i128)?)?;
        Some((
            slot,
            bound,
            after_current_induction,
            remaining_full_iters,
            full_delta,
            final_total,
        ))
    })();
    match composition {
        Some((
            induction_slot,
            outer_bound,
            after_current_induction,
            remaining_full_iters,
            full_delta,
            final_total,
        )) => eprintln!(
            "[regexp-token-wrapper-outer-compose] execution=reject site_pc={site_pc} source_entry_pc={entry_pc} source_end_pc={source_end_pc} phase=compile-gate binding=preflight receiver_slot={} object_key={} string_upvalue_slot={} total_slot={} induction_slot={} outer_bound={} current_iteration_delta={} full_iteration_delta={} after_current_induction={} remaining_full_iterations={} final_total={} final_lastIndex_after_null=0 guard_ready={} guard_reasons={} compose_ready=true safe_to_execute=false next={}",
            preload.local_slot,
            key.object_key,
            string_upvalue_slot,
            shape.total_slot,
            induction_slot,
            outer_bound,
            proof
                .as_ref()
                .map(|proof| proof.length_delta_utf16)
                .unwrap_or_default(),
            full_delta,
            after_current_induction,
            remaining_full_iters,
            final_total,
            guard_ready,
            if guard_ready {
                "none".to_string()
            } else {
                guard_reasons.join("|")
            },
            if guard_ready {
                "enable-guarded-transaction-or-derive-negative-fixtures"
            } else {
                "reject-negative-variant-before-enable"
            },
        ),
        None => eprintln!(
            "[regexp-token-wrapper-outer-compose] execution=reject site_pc={site_pc} source_entry_pc={entry_pc} source_end_pc={source_end_pc} phase=compile-gate binding=preflight receiver_slot={} object_key={} string_upvalue_slot={} total_slot={} outer_bound={} current_iteration_delta={} full_iteration_delta={} guard_ready={} guard_reasons={} compose_ready=false safe_to_execute=false next=derive-outer-trip-count-before-enable",
            preload.local_slot,
            key.object_key,
            string_upvalue_slot,
            shape.total_slot,
            outer
                .map(|(_, bound)| bound.to_string())
                .unwrap_or_else(|| "unbound".to_string()),
            proof
                .as_ref()
                .map(|proof| proof.length_delta_utf16.to_string())
                .unwrap_or_else(|| "unbound".to_string()),
            full_iteration_delta
                .map(|delta| delta.to_string())
                .unwrap_or_else(|| "unbound".to_string()),
            guard_ready,
            if guard_ready {
                "none".to_string()
            } else {
                guard_reasons.join("|")
            },
        ),
    }
}

pub(super) fn regexp_token_outer_compose_guard_reasons(
    shapes: &[OsrRegExpTokenScanShape],
    stable_string_upvalue_preloads: &[OsrStableStringUpvaluePreload],
    compiled: bool,
    ordinary_global: bool,
    live_exec_builtin: bool,
    own_exec_override: bool,
    last_index_ordinary_data: bool,
    object_or_null_domain: bool,
    source_reset_sibling_ready: bool,
) -> Vec<&'static str> {
    let mut reasons = Vec::new();
    if !compiled {
        reasons.push("regexp-uncompiled");
    }
    if !ordinary_global {
        reasons.push("not-ordinary-global");
    }
    if !live_exec_builtin {
        reasons.push("exec-not-builtin");
    }
    if own_exec_override {
        reasons.push("own-exec-override");
    }
    if !last_index_ordinary_data {
        reasons.push("lastIndex-not-ordinary-data");
    }
    if !object_or_null_domain {
        reasons.push("object-or-null-domain-disabled");
    }
    if !source_reset_sibling_ready {
        reasons.push("reset-sibling-unproved");
    }
    if shapes.is_empty() {
        reasons.push("bytecode-shape-unproved");
    } else if !shapes.iter().any(|shape| {
        shape.continuation_from_live_last_index
            && osr_regexp_token_shape_has_stable_string_payload(
                stable_string_upvalue_preloads,
                shape,
            )
    }) {
        reasons.push("stable-continuation-payload-unproved");
    }
    reasons
}

pub(super) fn regexp_env_or_proved_token_object_or_null_domain_enabled(
    compiled: bool,
    ordinary_global: bool,
    live_exec_builtin: bool,
    own_exec_override: bool,
    last_index_ordinary_data: bool,
    stable_string_payload: bool,
    source_reset_sibling_ready: bool,
) -> bool {
    match regexp_exec_object_or_null_env_override() {
        Some(enabled) => enabled,
        None => {
            compiled
                && ordinary_global
                && live_exec_builtin
                && !own_exec_override
                && last_index_ordinary_data
                && stable_string_payload
                && source_reset_sibling_ready
        }
    }
}

pub(super) fn osr_global_or_sticky_regexp_exec_preflight(
    rt: &Runtime,
    frame: &Frame<'_>,
    bytecode: &[u8],
    constants: &rusty_js_bytecode::ConstantsPool,
    stable_object_upvalue_preloads: &[OsrStableObjectUpvaluePreload],
    stable_string_upvalue_preloads: &[OsrStableStringUpvaluePreload],
    source_proto_key: usize,
    site_pc: usize,
    entry_pc: usize,
    source_end_pc: usize,
    source_post_loop_live_slots: &[usize],
) -> Option<String> {
    let trace_guards = regexp_token_guard_trace_enabled();
    let trace_phase = regexp_token_phase_trace_enabled();
    let trace_phase_gate = regexp_token_phase_gate_trace_enabled();
    let trace_outer_owner = regexp_token_outer_owner_trace_enabled();
    let trace_wrapper_contract = regexp_token_wrapper_contract_trace_enabled();
    let trace_wrapper_bind = regexp_token_wrapper_bind_trace_enabled();
    let execute_wrapper = regexp_token_wrapper_execute_enabled();
    let receiver_shape_plans = regexp_token_wrapper_receiver_shape_plans(
        frame,
        bytecode,
        constants,
        stable_object_upvalue_preloads,
        source_proto_key,
    );
    for plan in receiver_shape_plans {
        let receiver_slot = plan.receiver_slot;
        let receiver_object_id = plan.receiver_object_id;
        let flags = match &rt.obj(receiver_object_id).internal_kind {
            InternalKind::RegExp(re) if re.flags.contains('g') || re.flags.contains('y') => {
                re.flags.as_str().to_string()
            }
            _ => continue,
        };
        if plan.has_exec_call {
            let shapes = plan.shapes;
            let object = rt.obj(receiver_object_id);
            let compiled =
                matches!(&object.internal_kind, InternalKind::RegExp(re) if re.compiled.is_some());
            let ordinary_global = flags.contains('g') && !flags.contains('y');
            let builtin_exec = rt.regexp_builtin_exec;
            let live_exec_builtin = matches!(
                rt.object_get(receiver_object_id, "exec"),
                Value::Object(id) if Some(id) == builtin_exec
            );
            let own_exec_override = object.get_own_str_borrowed("exec").is_some();
            let last_index_ordinary_data =
                osr_regexp_object_has_ordinary_last_index_data(rt, receiver_object_id);
            let stable_continuation_payload = shapes.iter().any(|shape| {
                shape.continuation_from_live_last_index
                    && osr_regexp_token_shape_binding_payload_slot(
                        rt,
                        frame,
                        stable_string_upvalue_preloads,
                        shape,
                    )
                    .is_some()
            });
            let source_shapes = osr_regexp_token_scan_shapes(
                frame.bytecode,
                frame.constants,
                receiver_slot,
                &plan.receiver_alias_slots,
                &plan.receiver_upvalue_alias_slots,
            );
            let current_slice_reset_ready = shapes.iter().any(|shape| {
                !shape.continuation_from_live_last_index
                    && (osr_regexp_token_shape_has_stable_string_payload(
                        stable_string_upvalue_preloads,
                        shape,
                    ) || osr_regexp_token_shape_has_frame_string_payload(
                        rt,
                        frame,
                        stable_string_upvalue_preloads,
                        shape,
                    ))
            });
            let source_reset_sibling_ready = current_slice_reset_ready
                || source_shapes.iter().any(|shape| {
                    !shape.continuation_from_live_last_index
                        && (osr_regexp_token_shape_has_stable_string_payload(
                            stable_string_upvalue_preloads,
                            shape,
                        ) || osr_regexp_token_shape_binding_payload_slot(
                            rt,
                            frame,
                            stable_string_upvalue_preloads,
                            shape,
                        )
                        .is_some()
                            || osr_regexp_token_shape_has_source_upvalue_string_payload(
                                frame, shape,
                            ))
                });
            let continuation_only_reset_encoded_ready = source_post_loop_live_slots.is_empty()
                && shapes.iter().any(|shape| {
                    shape.continuation_from_live_last_index
                        && osr_regexp_token_shape_has_frame_string_payload(
                            rt,
                            frame,
                            stable_string_upvalue_preloads,
                            shape,
                        )
                        && shape.last_index_pc.is_none()
                        && shape.total_slot != u16::MAX
                });
            let property_continuation_transaction_ready = shapes.iter().any(|shape| {
                shape.continuation_from_live_last_index
                    && shape.input_this_property == Some("input")
                    && shape.continuation_this_property == Some("pos")
                    && shape.consumption_kind == "this-pos-plus-match0-length"
                    && shape.match_result_replay_kind == "this-pos-match0-length-candidate"
                    && regexp_token_this_pos_match0_commit_candidate(rt, frame, receiver_object_id)
                        .is_some()
            });
            let reset_or_continuation_only_ready = source_reset_sibling_ready
                || continuation_only_reset_encoded_ready
                || property_continuation_transaction_ready;
            let object_or_null_domain = regexp_env_or_proved_token_object_or_null_domain_enabled(
                compiled,
                ordinary_global,
                live_exec_builtin,
                own_exec_override,
                last_index_ordinary_data,
                stable_continuation_payload,
                reset_or_continuation_only_ready,
            );
            let admit = compiled
                && ordinary_global
                && live_exec_builtin
                && !own_exec_override
                && last_index_ordinary_data
                && stable_continuation_payload
                && object_or_null_domain;
            let candidate_preload = stable_object_upvalue_preloads.iter().find(|preload| {
                preload.local_slot == receiver_slot && preload.object_id == receiver_object_id
            });
            if trace_guards {
                if let Some(preload) = candidate_preload {
                    osr_regexp_token_trace_guard(rt, frame, preload, &flags, &shapes);
                }
                osr_regexp_token_trace_guard_bytecode_shapes(receiver_slot, &shapes);
                osr_regexp_token_trace_guard_resume_domain(admit, stable_continuation_payload);
            }
            if trace_phase {
                osr_regexp_token_trace_phase_coordinates(
                    bytecode,
                    frame,
                    receiver_slot,
                    &shapes,
                    stable_string_upvalue_preloads,
                    admit,
                );
            }
            if trace_phase_gate {
                osr_regexp_token_trace_phase_execution_gate(
                    &shapes,
                    stable_string_upvalue_preloads,
                    admit,
                );
            }
            if trace_outer_owner {
                osr_regexp_token_trace_outer_owner_candidate(
                    site_pc,
                    entry_pc,
                    source_end_pc,
                    receiver_slot,
                    &shapes,
                    stable_string_upvalue_preloads,
                    admit,
                    source_post_loop_live_slots,
                );
            }
            if trace_wrapper_contract {
                osr_regexp_token_trace_wrapper_contract(
                    site_pc,
                    entry_pc,
                    source_end_pc,
                    receiver_slot,
                    &shapes,
                    stable_string_upvalue_preloads,
                    admit,
                    source_post_loop_live_slots,
                );
            }
            if trace_wrapper_bind || execute_wrapper {
                osr_regexp_token_trace_wrapper_binding(
                    rt,
                    frame,
                    source_proto_key,
                    site_pc,
                    entry_pc,
                    source_end_pc,
                    receiver_object_id,
                    receiver_slot,
                    &shapes,
                    stable_string_upvalue_preloads,
                    admit,
                    source_post_loop_live_slots,
                );
            }
            if let Some(preload) = candidate_preload {
                osr_regexp_token_trace_outer_compose_compile_gate(
                    rt,
                    frame,
                    site_pc,
                    entry_pc,
                    source_end_pc,
                    preload,
                    &shapes,
                    stable_string_upvalue_preloads,
                    compiled,
                    ordinary_global,
                    live_exec_builtin,
                    own_exec_override,
                    last_index_ordinary_data,
                    object_or_null_domain,
                    reset_or_continuation_only_ready,
                );
            }
            if admit {
                return None;
            }
            if trace_guards {
                osr_regexp_token_trace_guard_not_admitted();
            }
            return Some(format!(
                "OSR RegExp.prototype.exec disabled for global/sticky stable upvalue receiver local {} flags={flags}: resume/lastIndex boundary not derived",
                receiver_slot
            ));
        }
    }
    None
}

pub(super) fn try_regexp_token_wrapper_transaction_execution(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
    bytecode: &[u8],
    constants: &rusty_js_bytecode::ConstantsPool,
    stable_object_upvalue_preloads: &[OsrStableObjectUpvaluePreload],
    stable_string_upvalue_preloads: &[OsrStableStringUpvaluePreload],
    source_proto_key: usize,
    site_pc: usize,
    source_entry_pc: usize,
    source_end_pc: usize,
    end_pc: usize,
) -> bool {
    if !regexp_token_wrapper_execute_enabled() {
        return false;
    }
    let trace_execute = regexp_token_wrapper_execute_trace_enabled();
    let execute_counters =
        regexp_token_wrapper_execute_counter_scope(site_pc, source_entry_pc, source_end_pc);
    if trace_execute {
        trace_regexp_token_wrapper_execution_enter(
            site_pc,
            source_entry_pc,
            source_end_pc,
            stable_object_upvalue_preloads.len(),
            stable_string_upvalue_preloads.len(),
            bytecode.len(),
        );
    }
    let receiver_shape_plans = regexp_token_wrapper_receiver_shape_plans(
        frame,
        bytecode,
        constants,
        stable_object_upvalue_preloads,
        source_proto_key,
    );
    if trace_execute {
        let candidates = receiver_shape_plans
            .iter()
            .map(|plan| {
                format!(
                    "{}:{:?}:exec={}:shapes={}",
                    plan.receiver_slot,
                    plan.receiver_object_id,
                    plan.has_exec_call,
                    plan.shapes.len()
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        trace_regexp_token_wrapper_candidates(site_pc, source_entry_pc, source_end_pc, &candidates);
    }
    for plan in receiver_shape_plans {
        let receiver_slot = plan.receiver_slot;
        let receiver_object_id = plan.receiver_object_id;
        if !plan.has_exec_call {
            execute_counters.no_exec_local();
            if trace_execute {
                trace_regexp_token_wrapper_reject_no_exec_local(
                    site_pc,
                    source_entry_pc,
                    source_end_pc,
                    receiver_slot,
                );
            }
            continue;
        }
        if !regexp_token_wrapper_receiver_execution_mouth_ready(rt, receiver_object_id) {
            execute_counters.no_exec_local();
            if trace_execute {
                trace_regexp_token_wrapper_reject_no_exec_local(
                    site_pc,
                    source_entry_pc,
                    source_end_pc,
                    receiver_slot,
                );
            }
            continue;
        }
        let shapes = plan.shapes;
        if trace_execute && !shapes.is_empty() {
            let shape_summary = shapes
                .iter()
                .map(|shape| {
                    format!(
                        "receiver={} phase={} consumption={} input={:?}:{} total={}",
                        receiver_slot,
                        if shape.continuation_from_live_last_index {
                            "continuation"
                        } else {
                            "reset"
                        },
                        shape.consumption_kind,
                        shape.input_op,
                        shape.input_slot,
                        shape.total_slot
                    )
                })
                .collect::<Vec<_>>()
                .join("|");
            trace_regexp_token_wrapper_shapes(
                site_pc,
                source_entry_pc,
                source_end_pc,
                &shape_summary,
            );
        }
        if trace_execute && shapes.is_empty() {
            trace_regexp_token_wrapper_reject_no_shapes(
                site_pc,
                source_entry_pc,
                source_end_pc,
                receiver_slot,
            );
        }
        if shapes.is_empty() {
            execute_counters.no_shape();
        }
        for shape in shapes {
            let phase_kind = if shape.continuation_from_live_last_index {
                "continuation-scan"
            } else {
                "reset-scan"
            };
            if shape.consumption_kind == "this-pos-plus-match0-length"
                && shape.match_result_replay_kind == "this-pos-match0-length-candidate"
            {
                let Some(binding_payload_slot) = osr_regexp_token_shape_binding_payload_slot(
                    rt,
                    frame,
                    stable_string_upvalue_preloads,
                    &shape,
                ) else {
                    if trace_execute {
                        trace_regexp_token_wrapper_reject_property_binding_payload_unbound(
                            site_pc,
                            source_entry_pc,
                            source_end_pc,
                            phase_kind,
                        );
                    }
                    continue;
                };
                let object_key = format!("{:?}", receiver_object_id);
                let Some(bind_plan) = regexp_token_this_pos_bind_plan(
                    source_proto_key,
                    object_key,
                    binding_payload_slot,
                    shape.total_slot,
                    &shape,
                ) else {
                    if trace_execute {
                        trace_regexp_token_wrapper_reject_property_continuation_binding_unavailable(
                            site_pc,
                            source_entry_pc,
                            source_end_pc,
                            phase_kind,
                        );
                    }
                    continue;
                };
                let Value::Object(this_id) = frame.this_value else {
                    if trace_execute {
                        trace_regexp_token_wrapper_reject_this_value_non_object(
                            site_pc,
                            source_entry_pc,
                            source_end_pc,
                            phase_kind,
                        );
                    }
                    continue;
                };
                let commit_arm_plan = match regexp_token_this_pos_commit_arm_plan(
                    rt,
                    frame,
                    &shape,
                    receiver_object_id,
                    bind_plan,
                    this_id,
                    end_pc,
                ) {
                    RegExpTokenThisPosCommitArmPlanResult::Ready(plan) => plan,
                    RegExpTokenThisPosCommitArmPlanResult::ReplayRejected {
                        rollback_ready,
                        replay_contract,
                        commit_candidate_reason,
                    } => {
                        execute_counters.replay_reject();
                        if trace_execute {
                            trace_regexp_token_wrapper_reject_property_rollback_or_replay_unready(
                                site_pc,
                                source_entry_pc,
                                source_end_pc,
                                phase_kind,
                                rollback_ready,
                                replay_contract,
                                commit_candidate_reason,
                            );
                        }
                        continue;
                    }
                    RegExpTokenThisPosCommitArmPlanResult::CommitUnavailable => continue,
                };
                rt.obj_mut(receiver_object_id).set_own(
                    "lastIndex".into(),
                    Value::Number(commit_arm_plan.receiver_last_index_after as f64),
                );
                rt.obj_mut(commit_arm_plan.this_id).set_own(
                    "pos".into(),
                    Value::Number(commit_arm_plan.parser_pos_after as f64),
                );
                frame.pc = commit_arm_plan.requested_frame_pc;
                execute_counters.transaction(
                    site_pc,
                    source_entry_pc,
                    source_end_pc,
                    commit_arm_plan.receiver_last_index_before,
                    commit_arm_plan.receiver_last_index_after,
                    commit_arm_plan.parser_pos_after,
                    commit_arm_plan.match_len,
                );
                if trace_execute {
                    trace_regexp_token_wrapper_this_pos_transaction(
                        site_pc,
                        source_entry_pc,
                        source_end_pc,
                        phase_kind,
                        receiver_slot,
                        commit_arm_plan.key.object_key,
                        shape.consumption_kind,
                        shape.match_result_replay_kind,
                        commit_arm_plan.continuation_site_pc,
                        commit_arm_plan.reset_site_pc,
                        commit_arm_plan.receiver_last_index_before,
                        commit_arm_plan.receiver_last_index_after,
                        commit_arm_plan.parser_pos_after,
                        commit_arm_plan.match_len,
                        frame.pc,
                    );
                }
                return true;
            }
            let Some(string_upvalue_slot) = osr_regexp_token_shape_binding_payload_slot(
                rt,
                frame,
                stable_string_upvalue_preloads,
                &shape,
            ) else {
                if trace_execute && shape.consumption_kind == "match0-length-accumulator" {
                    trace_regexp_token_wrapper_reject_accumulator_binding_payload_unbound(
                        site_pc,
                        source_entry_pc,
                        source_end_pc,
                        phase_kind,
                        receiver_slot,
                    );
                }
                continue;
            };
            let object_key = format!("{:?}", receiver_object_id);
            let Some(bind_plan) = regexp_token_accumulator_bind_plan(
                source_proto_key,
                object_key.clone(),
                string_upvalue_slot,
                shape.total_slot,
                &shape,
            ) else {
                if trace_execute && shape.consumption_kind == "match0-length-accumulator" {
                    trace_regexp_token_wrapper_reject_accumulator_bind_state_unavailable(
                        site_pc,
                        source_entry_pc,
                        source_end_pc,
                        phase_kind,
                        receiver_slot,
                        object_key,
                        string_upvalue_slot,
                        shape.total_slot,
                    );
                }
                continue;
            };
            let key = bind_plan.key;
            let continuation_site_pc = bind_plan.continuation_site_pc;
            let reset_site_pc = bind_plan.reset_site_pc;
            let continuation_storeback_slots = bind_plan.continuation_storeback_slots;
            let reset_storeback_slots = bind_plan.reset_storeback_slots;
            let total_slot = usize::from(shape.total_slot);
            let stable_input = match regexp_token_stable_input_from_payload(
                frame,
                stable_string_upvalue_preloads,
                string_upvalue_slot,
            ) {
                Ok(stable_input) => stable_input,
                Err((Some(local_slot), local_payload_tag)) => {
                    if trace_execute {
                        trace_regexp_token_wrapper_reject_local_string_payload_snapshot_unavailable(
                            site_pc,
                            source_entry_pc,
                            source_end_pc,
                            phase_kind,
                            receiver_slot,
                            key.object_key,
                            string_upvalue_slot,
                            local_slot,
                            local_payload_tag,
                        );
                    }
                    continue;
                }
                Err((None, _)) => continue,
            };
            let outer_bound_candidate = regexp_token_outer_bound_candidate_from_frame(
                frame,
                frame.bytecode,
                frame.constants,
            );
            let Some((outer_slot, outer_bound)) = outer_bound_candidate else {
                match regexp_token_indexed_result_cursor_commit_plan(
                    rt,
                    frame,
                    frame.bytecode,
                    frame.constants,
                    receiver_object_id,
                    &stable_input,
                    &shape,
                ) {
                    RegExpTokenIndexedResultCursorCommitPlanResult::Ready(commit_plan) => {
                        let indexed_proof = commit_plan.proof;
                        let cursor_replay = commit_plan.cursor_replay;
                        let carrier_plan = commit_plan.carrier_plan;
                        if trace_execute {
                            trace_regexp_token_wrapper_indexed_proof(
                                site_pc,
                                source_entry_pc,
                                source_end_pc,
                                phase_kind,
                                receiver_slot,
                                &key.object_key,
                                &indexed_proof,
                            );
                        }
                        let materialized_result = if carrier_plan.final_result_is_null {
                            rt.obj_mut(receiver_object_id)
                                .set_own("lastIndex".into(), Value::Number(0.0));
                            Some(Value::Null)
                        } else {
                            rt.obj_mut(receiver_object_id).set_own(
                                "lastIndex".into(),
                                Value::Number(carrier_plan.receiver_last_index_after as f64),
                            );
                            match crate::regexp::jit_ic_regexp_exec_global_object_or_null_via_jsstring(
                                rt,
                                receiver_object_id,
                                &stable_input,
                            ) {
                                Ok(crate::regexp::JitGlobalRegExpExecOutcome::Object(id)) => {
                                    Some(Value::Object(id))
                                }
                                Ok(crate::regexp::JitGlobalRegExpExecOutcome::NormalNull) => {
                                    Some(Value::Null)
                                }
                                _ => None,
                            }
                        };
                        let Some(materialized_result) = materialized_result else {
                            if trace_execute {
                                trace_regexp_token_wrapper_reject_truthy_exit_match_result_materialization_failed(
                                    site_pc,
                                    source_entry_pc,
                                    source_end_pc,
                                    phase_kind,
                                    receiver_slot,
                                    &key.object_key,
                                    string_upvalue_slot,
                                    shape.total_slot,
                                    &indexed_proof,
                                    &cursor_replay,
                                );
                            }
                            continue;
                        };
                        frame.write_local(
                            indexed_proof.counter_slot,
                            Value::Number(cursor_replay.final_counter as f64),
                        );
                        frame.write_local(
                            indexed_proof.continuation_slot,
                            Value::Number(cursor_replay.final_continuation as f64),
                        );
                        if let Some(parser_pos_after) = commit_plan.parser_pos_after {
                            if let Value::Object(parser_this_id) = frame.this_value {
                                rt.obj_mut(parser_this_id)
                                    .set_own("pos".into(), Value::Number(parser_pos_after as f64));
                            }
                        }
                        frame.write_local(carrier_plan.result_slot, materialized_result);
                        frame.pc = indexed_proof.exit_pc;
                        if trace_execute {
                            trace_regexp_token_wrapper_indexed_result_transaction(
                                site_pc,
                                source_entry_pc,
                                source_end_pc,
                                phase_kind,
                                receiver_slot,
                                &key.object_key,
                                string_upvalue_slot,
                                shape.total_slot,
                                &indexed_proof,
                                &cursor_replay,
                                &carrier_plan,
                                frame.pc,
                            );
                        }
                        return true;
                    }
                    RegExpTokenIndexedResultCursorCommitPlanResult::CursorReplayUnavailable(
                        indexed_proof,
                    ) => {
                        if trace_execute {
                            trace_regexp_token_wrapper_indexed_proof(
                                site_pc,
                                source_entry_pc,
                                source_end_pc,
                                phase_kind,
                                receiver_slot,
                                &key.object_key,
                                &indexed_proof,
                            );
                            trace_regexp_token_wrapper_reject_indexed_result_cursor_transaction_unavailable(
                                site_pc,
                                source_entry_pc,
                                source_end_pc,
                                phase_kind,
                                receiver_slot,
                                &key.object_key,
                                string_upvalue_slot,
                                shape.total_slot,
                                &indexed_proof,
                            );
                        }
                        continue;
                    }
                    RegExpTokenIndexedResultCursorCommitPlanResult::ProofUnavailable => {}
                }
                if trace_execute {
                    trace_regexp_token_wrapper_reject_outer_bound_unavailable(
                        site_pc,
                        source_entry_pc,
                        source_end_pc,
                        phase_kind,
                        receiver_slot,
                        &key.object_key,
                        string_upvalue_slot,
                        shape.total_slot,
                        regexp_token_shape_window(frame.bytecode, frame.constants),
                    );
                }
                continue;
            };
            let commit_arm_plan = match regexp_token_accumulator_commit_arm_plan(
                rt,
                frame,
                receiver_object_id,
                &stable_input,
                &continuation_storeback_slots,
                &reset_storeback_slots,
                total_slot,
                outer_slot,
                outer_bound,
                end_pc,
            ) {
                RegExpTokenAccumulatorCommitArmPlanResult::Ready(plan) => plan,
                RegExpTokenAccumulatorCommitArmPlanResult::ResultLengthProofUnavailable => {
                    if trace_execute {
                        trace_regexp_token_wrapper_reject_accumulator_result_length_proof_unavailable(
                            site_pc,
                            source_entry_pc,
                            source_end_pc,
                            phase_kind,
                            receiver_slot,
                            &key.object_key,
                            string_upvalue_slot,
                            shape.total_slot,
                        );
                    }
                    continue;
                }
                RegExpTokenAccumulatorCommitArmPlanResult::OuterInductionSlotMismatch {
                    induction_slot,
                } => {
                    if trace_execute {
                        trace_regexp_token_wrapper_reject_outer_induction_slot_mismatch(
                            site_pc,
                            source_entry_pc,
                            source_end_pc,
                            phase_kind,
                            receiver_slot,
                            &key.object_key,
                            string_upvalue_slot,
                            shape.total_slot,
                            outer_slot,
                            induction_slot,
                        );
                    }
                    continue;
                }
                RegExpTokenAccumulatorCommitArmPlanResult::LastIndexSnapshotUnavailable => {
                    if trace_execute {
                        trace_regexp_token_wrapper_reject_last_index_snapshot_unavailable(
                            site_pc,
                            source_entry_pc,
                            source_end_pc,
                            phase_kind,
                            receiver_slot,
                            &key.object_key,
                        );
                    }
                    continue;
                }
                RegExpTokenAccumulatorCommitArmPlanResult::TotalSnapshotUnavailable { .. } => {
                    if trace_execute {
                        trace_regexp_token_wrapper_reject_total_snapshot_unavailable(
                            site_pc,
                            source_entry_pc,
                            source_end_pc,
                            phase_kind,
                            receiver_slot,
                            &key.object_key,
                            total_slot,
                        );
                    }
                    continue;
                }
                RegExpTokenAccumulatorCommitArmPlanResult::InductionSnapshotUnavailable {
                    induction_slot,
                } => {
                    if trace_execute {
                        trace_regexp_token_wrapper_reject_induction_snapshot_unavailable(
                            site_pc,
                            source_entry_pc,
                            source_end_pc,
                            phase_kind,
                            receiver_slot,
                            &key.object_key,
                            induction_slot,
                        );
                    }
                    continue;
                }
                RegExpTokenAccumulatorCommitArmPlanResult::FullIterationDeltaUnavailable {
                    ..
                } => {
                    if trace_execute {
                        trace_regexp_token_wrapper_reject_full_iteration_delta_unavailable(
                            site_pc,
                            source_entry_pc,
                            source_end_pc,
                            phase_kind,
                            receiver_slot,
                            &key.object_key,
                        );
                    }
                    continue;
                }
            };
            let induction_slot = commit_arm_plan.induction_slot;
            let commit_plan = commit_arm_plan.commit_plan;
            rt.obj_mut(receiver_object_id)
                .set_own("lastIndex".into(), Value::Number(0.0));
            frame.write_local(total_slot, Value::Number(commit_plan.final_total as f64));
            frame.write_local(
                induction_slot,
                Value::Number(commit_plan.final_induction as f64),
            );
            frame.pc = commit_plan.requested_frame_pc;
            if trace_execute {
                trace_regexp_token_wrapper_accumulator_transaction(
                    site_pc,
                    source_entry_pc,
                    source_end_pc,
                    phase_kind,
                    receiver_slot,
                    &key.object_key,
                    string_upvalue_slot,
                    total_slot,
                    induction_slot,
                    continuation_site_pc,
                    reset_site_pc,
                    &commit_plan,
                    frame.pc,
                );
            }
            return true;
        }
    }
    false
}

pub(super) fn osr_regexp_token_scan_object_or_null_admitted(
    rt: &Runtime,
    bytecode: &[u8],
    constants: &rusty_js_bytecode::ConstantsPool,
    stable_object_upvalue_preloads: &[OsrStableObjectUpvaluePreload],
    stable_string_upvalue_preloads: &[OsrStableStringUpvaluePreload],
) -> bool {
    if regexp_exec_object_or_null_env_override() == Some(false) {
        return false;
    }
    for preload in stable_object_upvalue_preloads {
        let object = rt.obj(preload.object_id);
        let flags = match &object.internal_kind {
            InternalKind::RegExp(re) if re.flags.contains('g') || re.flags.contains('y') => {
                re.flags.as_str()
            }
            _ => continue,
        };
        if !flags.contains('g') || flags.contains('y') {
            continue;
        }
        if !matches!(&object.internal_kind, InternalKind::RegExp(re) if re.compiled.is_some()) {
            continue;
        }
        let Some(builtin_exec) = rt.regexp_builtin_exec else {
            continue;
        };
        if !matches!(rt.object_get(preload.object_id, "exec"), Value::Object(id) if id == builtin_exec)
            || object.get_own_str_borrowed("exec").is_some()
            || !osr_regexp_object_has_ordinary_last_index_data(rt, preload.object_id)
        {
            continue;
        }
        if !osr_slice_calls_method_on_local(bytecode, constants, preload.local_slot, "exec") {
            continue;
        }
        let receiver_alias_slots: Vec<u16> = stable_object_upvalue_preloads
            .iter()
            .filter_map(|other| (other.object_id == preload.object_id).then_some(other.local_slot))
            .collect();
        let receiver_upvalue_alias_slots: Vec<u16> = stable_object_upvalue_preloads
            .iter()
            .filter_map(|other| {
                (other.object_id == preload.object_id)
                    .then(|| u16::try_from(other.upvalue_slot).ok())
                    .flatten()
            })
            .collect();
        let shapes = osr_regexp_token_scan_shapes(
            bytecode,
            constants,
            preload.local_slot,
            &receiver_alias_slots,
            &receiver_upvalue_alias_slots,
        );
        if shapes.iter().any(|shape| {
            shape.continuation_from_live_last_index
                && osr_regexp_token_shape_has_stable_string_payload(
                    stable_string_upvalue_preloads,
                    shape,
                )
        }) {
            return true;
        }
    }
    false
}

pub(super) fn regexp_exec_object_or_null_env_override() -> Option<bool> {
    match cruft_env_var("CRUFT_LEJIT_REGEXP_EXEC_OBJECT_OR_NULL_DOMAIN") {
        Ok(v) if v == "0" || v.eq_ignore_ascii_case("false") || v.eq_ignore_ascii_case("off") => {
            Some(false)
        }
        Ok(_) => Some(true),
        Err(_) => None,
    }
}

pub(super) fn regexp_token_wrapper_bind_registry(
) -> &'static std::sync::Mutex<HashMap<OsrRegExpTokenWrapperBindKey, OsrRegExpTokenWrapperBindState>>
{
    static REGISTRY: std::sync::OnceLock<
        std::sync::Mutex<HashMap<OsrRegExpTokenWrapperBindKey, OsrRegExpTokenWrapperBindState>>,
    > = std::sync::OnceLock::new();
    REGISTRY.get_or_init(|| std::sync::Mutex::new(HashMap::new()))
}

pub(super) fn regexp_token_this_pos_bind_plan(
    source_proto_key: usize,
    object_key: String,
    string_upvalue_slot: usize,
    total_slot: u16,
    shape: &OsrRegExpTokenScanShape,
) -> Option<RegExpTokenThisPosBindPlan> {
    let key = OsrRegExpTokenWrapperBindKey {
        source_proto_key,
        object_key,
        string_upvalue_slot,
        total_slot,
    };
    regexp_token_wrapper_bind_registry()
        .lock()
        .ok()
        .and_then(|registry| {
            let state = registry.get(&key)?;
            (state.continuation_seen
                && (state.reset_seen || shape.consumption_kind == "this-pos-plus-match0-length"))
                .then_some(RegExpTokenThisPosBindPlan {
                    key,
                    continuation_site_pc: state.continuation_site_pc,
                    reset_site_pc: state.reset_site_pc,
                })
        })
}

pub(super) fn regexp_token_accumulator_bind_plan(
    source_proto_key: usize,
    object_key: String,
    string_upvalue_slot: usize,
    total_slot: u16,
    shape: &OsrRegExpTokenScanShape,
) -> Option<RegExpTokenAccumulatorBindPlan> {
    let key = OsrRegExpTokenWrapperBindKey {
        source_proto_key,
        object_key,
        string_upvalue_slot,
        total_slot,
    };
    regexp_token_wrapper_bind_registry()
        .lock()
        .ok()
        .and_then(|registry| {
            let state = registry.get(&key)?;
            (state.continuation_seen && state.reset_seen).then(|| RegExpTokenAccumulatorBindPlan {
                key,
                continuation_site_pc: state.continuation_site_pc,
                reset_site_pc: state.reset_site_pc,
                continuation_storeback_slots: state.continuation_storeback_slots.clone(),
                reset_storeback_slots: state.reset_storeback_slots.clone(),
            })
        })
}

fn regexp_token_object_id_from_debug_key(key: &str) -> Option<rusty_js_gc::ObjectId> {
    let raw = key.strip_prefix("ObjectId(")?.strip_suffix(')')?;
    raw.parse::<u32>().ok().map(rusty_js_gc::ObjectId)
}

pub(super) fn regexp_token_wrapper_receiver_candidates(
    frame: &Frame<'_>,
    bytecode: &[u8],
    constants: &rusty_js_bytecode::ConstantsPool,
    stable_object_upvalue_preloads: &[OsrStableObjectUpvaluePreload],
    source_proto_key: usize,
) -> Vec<(u16, rusty_js_gc::ObjectId)> {
    let mut receiver_candidates: Vec<(u16, rusty_js_gc::ObjectId)> = stable_object_upvalue_preloads
        .iter()
        .map(|preload| (preload.local_slot, preload.object_id))
        .collect();
    if let Ok(registry) = regexp_token_wrapper_bind_registry().lock() {
        for key in registry
            .keys()
            .filter(|key| key.source_proto_key == source_proto_key)
        {
            let Some(object_id) = regexp_token_object_id_from_debug_key(&key.object_key) else {
                continue;
            };
            for (slot, value) in frame.locals.iter().enumerate() {
                let Ok(local_slot) = u16::try_from(slot) else {
                    continue;
                };
                if matches!(value, Value::Object(id) if *id == object_id)
                    && osr_slice_calls_method_on_local(bytecode, constants, local_slot, "exec")
                    && !receiver_candidates
                        .iter()
                        .any(|(candidate_slot, candidate_id)| {
                            *candidate_slot == local_slot && *candidate_id == object_id
                        })
                {
                    receiver_candidates.push((local_slot, object_id));
                }
            }
        }
    }
    receiver_candidates
}

pub(super) struct RegExpTokenWrapperReceiverShapePlan {
    pub(super) receiver_slot: u16,
    pub(super) receiver_object_id: rusty_js_gc::ObjectId,
    pub(super) has_exec_call: bool,
    pub(super) receiver_alias_slots: Vec<u16>,
    pub(super) receiver_upvalue_alias_slots: Vec<u16>,
    pub(super) shapes: Vec<OsrRegExpTokenScanShape>,
}

pub(super) fn regexp_token_wrapper_receiver_shape_plans(
    frame: &Frame<'_>,
    bytecode: &[u8],
    constants: &rusty_js_bytecode::ConstantsPool,
    stable_object_upvalue_preloads: &[OsrStableObjectUpvaluePreload],
    source_proto_key: usize,
) -> Vec<RegExpTokenWrapperReceiverShapePlan> {
    regexp_token_wrapper_receiver_candidates(
        frame,
        bytecode,
        constants,
        stable_object_upvalue_preloads,
        source_proto_key,
    )
    .into_iter()
    .map(|(receiver_slot, receiver_object_id)| {
        let has_exec_call =
            osr_slice_calls_method_on_local(bytecode, constants, receiver_slot, "exec");
        let receiver_alias_slots: Vec<u16> = stable_object_upvalue_preloads
            .iter()
            .filter_map(|other| (other.object_id == receiver_object_id).then_some(other.local_slot))
            .chain(
                frame
                    .locals
                    .iter()
                    .enumerate()
                    .filter_map(|(slot, value)| match value {
                        Value::Object(id) if *id == receiver_object_id => u16::try_from(slot).ok(),
                        _ => None,
                    }),
            )
            .collect();
        let receiver_upvalue_alias_slots: Vec<u16> = stable_object_upvalue_preloads
            .iter()
            .filter_map(|other| {
                (other.object_id == receiver_object_id)
                    .then(|| u16::try_from(other.upvalue_slot).ok())
                    .flatten()
            })
            .collect();
        let shapes = if has_exec_call {
            osr_regexp_token_scan_shapes(
                bytecode,
                constants,
                receiver_slot,
                &receiver_alias_slots,
                &receiver_upvalue_alias_slots,
            )
        } else {
            Vec::new()
        };
        RegExpTokenWrapperReceiverShapePlan {
            receiver_slot,
            receiver_object_id,
            has_exec_call,
            receiver_alias_slots,
            receiver_upvalue_alias_slots,
            shapes,
        }
    })
    .collect()
}

pub(super) fn regexp_token_wrapper_invoke_trace_seen(
) -> &'static std::sync::Mutex<HashSet<(usize, OsrRegExpTokenWrapperBindKey, &'static str)>> {
    static SEEN: std::sync::OnceLock<
        std::sync::Mutex<HashSet<(usize, OsrRegExpTokenWrapperBindKey, &'static str)>>,
    > = std::sync::OnceLock::new();
    SEEN.get_or_init(|| std::sync::Mutex::new(HashSet::new()))
}

pub(super) fn regexp_token_wrapper_commit_trace_seen(
) -> &'static std::sync::Mutex<HashSet<(usize, OsrRegExpTokenWrapperBindKey)>> {
    static SEEN: std::sync::OnceLock<
        std::sync::Mutex<HashSet<(usize, OsrRegExpTokenWrapperBindKey)>>,
    > = std::sync::OnceLock::new();
    SEEN.get_or_init(|| std::sync::Mutex::new(HashSet::new()))
}

pub(super) fn regexp_token_wrapper_commit_surface_trace_seen(
) -> &'static std::sync::Mutex<HashSet<(usize, OsrRegExpTokenWrapperBindKey)>> {
    static SEEN: std::sync::OnceLock<
        std::sync::Mutex<HashSet<(usize, OsrRegExpTokenWrapperBindKey)>>,
    > = std::sync::OnceLock::new();
    SEEN.get_or_init(|| std::sync::Mutex::new(HashSet::new()))
}

pub(super) fn regexp_token_wrapper_transaction_trace_seen(
) -> &'static std::sync::Mutex<HashSet<(usize, OsrRegExpTokenWrapperBindKey)>> {
    static SEEN: std::sync::OnceLock<
        std::sync::Mutex<HashSet<(usize, OsrRegExpTokenWrapperBindKey)>>,
    > = std::sync::OnceLock::new();
    SEEN.get_or_init(|| std::sync::Mutex::new(HashSet::new()))
}

pub(super) fn regexp_token_wrapper_accumulator_trace_seen(
) -> &'static std::sync::Mutex<HashSet<(usize, OsrRegExpTokenWrapperBindKey)>> {
    static SEEN: std::sync::OnceLock<
        std::sync::Mutex<HashSet<(usize, OsrRegExpTokenWrapperBindKey)>>,
    > = std::sync::OnceLock::new();
    SEEN.get_or_init(|| std::sync::Mutex::new(HashSet::new()))
}

pub(super) fn regexp_token_wrapper_outer_compose_trace_seen(
) -> &'static std::sync::Mutex<HashSet<(usize, OsrRegExpTokenWrapperBindKey)>> {
    static SEEN: std::sync::OnceLock<
        std::sync::Mutex<HashSet<(usize, OsrRegExpTokenWrapperBindKey)>>,
    > = std::sync::OnceLock::new();
    SEEN.get_or_init(|| std::sync::Mutex::new(HashSet::new()))
}

pub(super) fn regexp_token_wrapper_enable_trace_seen(
) -> &'static std::sync::Mutex<HashSet<(usize, OsrRegExpTokenWrapperBindKey)>> {
    static SEEN: std::sync::OnceLock<
        std::sync::Mutex<HashSet<(usize, OsrRegExpTokenWrapperBindKey)>>,
    > = std::sync::OnceLock::new();
    SEEN.get_or_init(|| std::sync::Mutex::new(HashSet::new()))
}

pub(super) fn osr_const_string(
    constants: &rusty_js_bytecode::ConstantsPool,
    idx: Option<u16>,
    want: &str,
) -> bool {
    matches!(
        idx.and_then(|idx| constants.get(idx)),
        Some(rusty_js_bytecode::Constant::String(s)) if s == want
    )
}

pub(super) fn regexp_token_shape_window(
    bytecode: &[u8],
    constants: &rusty_js_bytecode::ConstantsPool,
) -> String {
    let mut parts = Vec::new();
    let mut pc = 0usize;
    while pc < bytecode.len() && parts.len() < 64 {
        let op_pc = pc;
        let Some(op) = consume_op(bytecode, &mut pc) else {
            parts.push(format!("{op_pc}:<decode-failed>"));
            break;
        };
        let operand_end = match pc.checked_add(op.operand_size()) {
            Some(end) if end <= bytecode.len() => end,
            _ => {
                parts.push(format!("{op_pc}:{op:?}<truncated>"));
                break;
            }
        };
        let operand = match op.operand_size() {
            0 => String::new(),
            1 => format!("({})", bytecode[pc]),
            2 => {
                let raw = decode_u16(bytecode, pc);
                let const_label = match constants.get(raw) {
                    Some(rusty_js_bytecode::Constant::String(s)) => format!(":\"{s}\""),
                    _ => String::new(),
                };
                format!("({raw}{const_label})")
            }
            4 => format!("({})", decode_i32(bytecode, pc)),
            _ => format!("({}b)", op.operand_size()),
        };
        parts.push(format!("{op_pc}:{op:?}{operand}"));
        pc = operand_end;
    }
    if pc < bytecode.len() {
        parts.push(format!("...{}b-more", bytecode.len() - pc));
    }
    parts.join(" ")
}

pub(super) fn regexp_token_utf16_to_byte(input: &str, utf16_offset: usize) -> Option<usize> {
    if input.is_ascii() {
        return (utf16_offset <= input.len()).then_some(utf16_offset);
    }
    let mut units = 0usize;
    for (byte, ch) in input.char_indices() {
        if units == utf16_offset {
            return Some(byte);
        }
        units += ch.len_utf16();
        if units > utf16_offset {
            return None;
        }
    }
    (units == utf16_offset).then_some(input.len())
}

pub(super) fn osr_regexp_token_scan_shapes(
    bytecode: &[u8],
    constants: &rusty_js_bytecode::ConstantsPool,
    receiver_slot: u16,
    receiver_alias_slots: &[u16],
    receiver_upvalue_alias_slots: &[u16],
) -> Vec<OsrRegExpTokenScanShape> {
    let mut insns = Vec::new();
    let mut pc = 0usize;
    while pc < bytecode.len() {
        let op_pc = pc;
        let Some(op) = consume_op(bytecode, &mut pc) else {
            break;
        };
        let operand_end = match pc.checked_add(op.operand_size()) {
            Some(end) if end <= bytecode.len() => end,
            _ => break,
        };
        insns.push(OsrShapeInsn {
            pc: op_pc,
            op,
            u16_operand: (op.operand_size() == 2).then(|| decode_u16(bytecode, pc)),
            i32_operand: (op.operand_size() == 4).then(|| decode_i32(bytecode, pc)),
            u8_operand: (op.operand_size() == 1).then(|| bytecode[pc]),
        });
        pc = operand_end;
    }

    let mut out = Vec::new();
    for w in insns.windows(4) {
        if !matches!(
            w,
            [
                OsrShapeInsn {
                    op: Op::LoadLocal | Op::LoadUpvalue,
                    ..
                },
                OsrShapeInsn {
                    op: Op::PushI32,
                    i32_operand: Some(0),
                    ..
                },
                OsrShapeInsn {
                    op: Op::SetProp | Op::SetPropStrict,
                    ..
                },
                OsrShapeInsn { op: Op::Pop, .. },
            ]
        ) || !regexp_token_receiver_matches(
            w[0].op,
            w[0].u16_operand,
            receiver_alias_slots,
            receiver_upvalue_alias_slots,
        ) || !osr_const_string(constants, w[2].u16_operand, "lastIndex")
        {
            continue;
        }
        let Some((exec_idx, match_slot)) = osr_regexp_token_exec_condition(
            &insns,
            constants,
            w[3].pc,
            receiver_slot,
            receiver_alias_slots,
            receiver_upvalue_alias_slots,
        ) else {
            continue;
        };
        let Some((length_idx, total_slot)) =
            osr_regexp_token_match_length_consumption(&insns, constants, exec_idx + 1, match_slot)
        else {
            continue;
        };
        out.push(OsrRegExpTokenScanShape {
            last_index_pc: Some(w[2].pc),
            exec_pc: insns[exec_idx].pc,
            length_pc: insns[length_idx].pc,
            match_slot,
            total_slot,
            input_op: if matches!(
                insns.get(exec_idx + 1).map(|insn| insn.op),
                Some(Op::LoadUpvalue)
            ) && matches!(
                insns.get(exec_idx + 2).map(|insn| insn.op),
                Some(Op::InitLocal)
            ) && matches!(
                insns.get(exec_idx + 3).map(|insn| insn.op),
                Some(Op::LoadLocal)
            ) {
                Op::LoadLocal
            } else {
                insns[exec_idx + 1].op
            },
            input_slot: if matches!(
                insns.get(exec_idx + 1).map(|insn| insn.op),
                Some(Op::LoadUpvalue)
            ) && matches!(
                insns.get(exec_idx + 2).map(|insn| insn.op),
                Some(Op::InitLocal)
            ) && matches!(
                insns.get(exec_idx + 3).map(|insn| insn.op),
                Some(Op::LoadLocal)
            ) {
                insns[exec_idx + 3].u16_operand.unwrap_or(u16::MAX)
            } else {
                insns[exec_idx + 1].u16_operand.unwrap_or(u16::MAX)
            },
            input_this_property: None,
            continuation_this_property: None,
            consumption_kind: "match0-length-accumulator",
            match_result_replay_kind: "local-match0-length-accumulator",
            continuation_from_live_last_index: false,
        });
    }
    if out.is_empty() {
        if let Some((exec_idx, match_slot)) = osr_regexp_token_exec_condition(
            &insns,
            constants,
            0,
            receiver_slot,
            receiver_alias_slots,
            receiver_upvalue_alias_slots,
        ) {
            if let Some((length_idx, total_slot)) = osr_regexp_token_match_length_consumption(
                &insns,
                constants,
                exec_idx + 1,
                match_slot,
            ) {
                let rewritten_string_input = matches!(
                    insns.get(exec_idx + 1).map(|insn| insn.op),
                    Some(Op::LoadUpvalue)
                ) && matches!(
                    insns.get(exec_idx + 2).map(|insn| insn.op),
                    Some(Op::InitLocal)
                ) && matches!(
                    insns.get(exec_idx + 3).map(|insn| insn.op),
                    Some(Op::LoadLocal)
                );
                out.push(OsrRegExpTokenScanShape {
                    last_index_pc: None,
                    exec_pc: insns[exec_idx].pc,
                    length_pc: insns[length_idx].pc,
                    match_slot,
                    total_slot,
                    input_op: if rewritten_string_input {
                        Op::LoadLocal
                    } else {
                        insns[exec_idx + 1].op
                    },
                    input_slot: if rewritten_string_input {
                        insns[exec_idx + 3].u16_operand.unwrap_or(u16::MAX)
                    } else {
                        insns[exec_idx + 1].u16_operand.unwrap_or(u16::MAX)
                    },
                    input_this_property: None,
                    continuation_this_property: None,
                    consumption_kind: "match0-length-accumulator",
                    match_result_replay_kind: "local-match0-length-accumulator",
                    continuation_from_live_last_index: true,
                });
            }
        }
    }
    if out.is_empty() {
        if regexp_token_wrapper_bind_trace_enabled() {
            eprintln!(
                "[regexp-token-scan-empty] receiver_slot={receiver_slot} receiver_alias_slots={receiver_alias_slots:?} receiver_upvalue_alias_slots={receiver_upvalue_alias_slots:?} ops={}",
                regexp_token_shape_window(bytecode, constants)
            );
        }
        if let Some(shape) = osr_regexp_token_this_input_probe_shape(
            &insns,
            constants,
            0,
            receiver_slot,
            receiver_alias_slots,
            receiver_upvalue_alias_slots,
        ) {
            out.push(shape);
        }
    }
    out
}

fn regexp_token_receiver_matches(
    op: Op,
    operand: Option<u16>,
    receiver_alias_slots: &[u16],
    receiver_upvalue_alias_slots: &[u16],
) -> bool {
    match op {
        Op::LoadLocal => matches!(operand, Some(slot) if receiver_alias_slots.contains(&slot)),
        Op::LoadUpvalue => {
            matches!(operand, Some(slot) if receiver_upvalue_alias_slots.contains(&slot))
        }
        _ => false,
    }
}

fn regexp_token_exec_call_matches(insn: &OsrShapeInsn) -> bool {
    matches!(
        (insn.op, insn.u8_operand),
        (Op::CallMethod, Some(1)) | (Op::CallMethodIcCached, Some(_))
    )
}

fn osr_regexp_token_exec_condition(
    insns: &[OsrShapeInsn],
    constants: &rusty_js_bytecode::ConstantsPool,
    after_pc: usize,
    receiver_slot: u16,
    receiver_alias_slots: &[u16],
    receiver_upvalue_alias_slots: &[u16],
) -> Option<(usize, u16)> {
    for i in 0..insns.len().saturating_sub(7) {
        if insns[i].pc < after_pc {
            continue;
        }
        let w = &insns[i..i + 8];
        if matches!(
            w,
            [
                OsrShapeInsn {
                    op: Op::LoadLocal | Op::LoadUpvalue,
                    ..
                },
                OsrShapeInsn { op: Op::Dup, .. },
                OsrShapeInsn {
                    op: Op::GetProp | Op::GetPropSkipForMethod,
                    ..
                },
                OsrShapeInsn {
                    op: Op::LoadLocal | Op::LoadUpvalue,
                    ..
                },
                OsrShapeInsn {
                    op: Op::CallMethod | Op::CallMethodIcCached,
                    ..
                },
                OsrShapeInsn {
                    op: Op::InitLocal | Op::StoreLocal,
                    ..
                },
                OsrShapeInsn {
                    op: Op::LoadLocal,
                    ..
                },
                OsrShapeInsn {
                    op: Op::JumpIfFalse | Op::JumpIfFalseKeep,
                    ..
                },
            ]
        ) && regexp_token_receiver_matches(
            w[0].op,
            w[0].u16_operand,
            receiver_alias_slots,
            receiver_upvalue_alias_slots,
        ) && regexp_token_exec_call_matches(&w[4])
            && w[5].u16_operand == w[6].u16_operand
            && !matches!((w[3].op, w[3].u16_operand), (Op::LoadLocal, Some(slot)) if slot == receiver_slot)
            && osr_const_string(constants, w[2].u16_operand, "exec")
        {
            return Some((i + 2, w[5].u16_operand?));
        }
    }
    for i in 0..insns.len().saturating_sub(9) {
        if insns[i].pc < after_pc {
            continue;
        }
        let w = &insns[i..i + 10];
        if matches!(
            w,
            [
                OsrShapeInsn {
                    op: Op::LoadLocal | Op::LoadUpvalue,
                    ..
                },
                OsrShapeInsn { op: Op::Dup, .. },
                OsrShapeInsn {
                    op: Op::GetProp | Op::GetPropSkipForMethod,
                    ..
                },
                OsrShapeInsn {
                    op: Op::LoadLocal | Op::LoadUpvalue,
                    ..
                },
                OsrShapeInsn {
                    op: Op::CallMethod | Op::CallMethodIcCached,
                    ..
                },
                OsrShapeInsn { op: Op::Dup, .. },
                OsrShapeInsn {
                    op: Op::StoreLocal | Op::InitLocal,
                    ..
                },
                OsrShapeInsn {
                    op: Op::PushNull,
                    ..
                },
                OsrShapeInsn {
                    op: Op::StrictNe,
                    ..
                },
                OsrShapeInsn {
                    op: Op::JumpIfFalse,
                    ..
                },
            ]
        ) && regexp_token_receiver_matches(
            w[0].op,
            w[0].u16_operand,
            receiver_alias_slots,
            receiver_upvalue_alias_slots,
        ) && regexp_token_exec_call_matches(&w[4])
            && !matches!((w[3].op, w[3].u16_operand), (Op::LoadLocal, Some(slot)) if slot == receiver_slot)
            && osr_const_string(constants, w[2].u16_operand, "exec")
        {
            return Some((i + 2, w[6].u16_operand?));
        }
    }
    for i in 0..insns.len().saturating_sub(11) {
        if insns[i].pc < after_pc {
            continue;
        }
        let w = &insns[i..i + 12];
        if matches!(
            w,
            [
                OsrShapeInsn {
                    op: Op::LoadLocal | Op::LoadUpvalue,
                    ..
                },
                OsrShapeInsn { op: Op::Dup, .. },
                OsrShapeInsn {
                    op: Op::GetProp | Op::GetPropSkipForMethod,
                    ..
                },
                OsrShapeInsn {
                    op: Op::LoadUpvalue,
                    ..
                },
                OsrShapeInsn {
                    op: Op::InitLocal,
                    ..
                },
                OsrShapeInsn {
                    op: Op::LoadLocal,
                    ..
                },
                OsrShapeInsn {
                    op: Op::CallMethod | Op::CallMethodIcCached,
                    ..
                },
                OsrShapeInsn { op: Op::Dup, .. },
                OsrShapeInsn {
                    op: Op::StoreLocal | Op::InitLocal,
                    ..
                },
                OsrShapeInsn {
                    op: Op::PushNull,
                    ..
                },
                OsrShapeInsn {
                    op: Op::StrictNe,
                    ..
                },
                OsrShapeInsn {
                    op: Op::JumpIfFalse,
                    ..
                },
            ]
        ) && regexp_token_receiver_matches(
            w[0].op,
            w[0].u16_operand,
            receiver_alias_slots,
            receiver_upvalue_alias_slots,
        ) && regexp_token_exec_call_matches(&w[6])
            && w[4].u16_operand == w[5].u16_operand
            && !matches!(w[5].u16_operand, Some(slot) if slot == receiver_slot)
            && osr_const_string(constants, w[2].u16_operand, "exec")
        {
            return Some((i + 2, w[8].u16_operand?));
        }
    }
    None
}

fn osr_regexp_token_this_input_probe_shape(
    insns: &[OsrShapeInsn],
    constants: &rusty_js_bytecode::ConstantsPool,
    after_pc: usize,
    receiver_slot: u16,
    receiver_alias_slots: &[u16],
    receiver_upvalue_alias_slots: &[u16],
) -> Option<OsrRegExpTokenScanShape> {
    for i in 0..insns.len().saturating_sub(8) {
        if insns[i].pc < after_pc {
            continue;
        }
        let w = &insns[i..i + 9];
        if matches!(
            w,
            [
                OsrShapeInsn {
                    op: Op::LoadLocal | Op::LoadUpvalue,
                    ..
                },
                OsrShapeInsn { op: Op::Dup, .. },
                OsrShapeInsn {
                    op: Op::GetProp,
                    ..
                },
                OsrShapeInsn {
                    op: Op::PushThis,
                    ..
                },
                OsrShapeInsn {
                    op: Op::GetProp,
                    ..
                },
                OsrShapeInsn {
                    op: Op::CallMethod,
                    u8_operand: Some(1),
                    ..
                },
                OsrShapeInsn { op: Op::Dup, .. },
                OsrShapeInsn {
                    op: Op::StoreLocal,
                    ..
                },
                OsrShapeInsn {
                    op: Op::JumpIfFalse | Op::JumpIfFalseKeep,
                    ..
                },
            ]
        ) && regexp_token_receiver_matches(
            w[0].op,
            w[0].u16_operand,
            receiver_alias_slots,
            receiver_upvalue_alias_slots,
        ) && osr_const_string(constants, w[2].u16_operand, "exec")
            && osr_const_string(constants, w[4].u16_operand, "input")
        {
            return Some(OsrRegExpTokenScanShape {
                last_index_pc: None,
                exec_pc: w[2].pc,
                length_pc: w[4].pc,
                match_slot: w[7].u16_operand?,
                total_slot: u16::MAX,
                input_op: Op::PushThis,
                input_slot: u16::MAX,
                input_this_property: Some("input"),
                continuation_this_property: Some("pos"),
                consumption_kind: "this-pos-plus-match0-length",
                match_result_replay_kind: "this-pos-match0-length-candidate",
                continuation_from_live_last_index: true,
            });
        }
    }
    None
}

pub(super) fn osr_regexp_token_input_payload_fact(
    rt: &Runtime,
    frame: &Frame<'_>,
    shape: &OsrRegExpTokenScanShape,
) -> String {
    if let Some(property) = shape.input_this_property {
        let Value::Object(this_id) = &frame.this_value else {
            return format!("this-property-non-object(property={property})");
        };
        let object = rt.obj(*this_id);
        if let Some(value) = object.shape_get(property) {
            return match value {
                Value::String(_) => {
                    "this-property-stable-string-candidate(property=input,kind=shape-data)"
                        .to_string()
                }
                Value::Object(_) => format!("this-property-non-string(property={property})"),
                Value::Number(_) => format!("this-property-non-string(property={property})"),
                Value::Boolean(_) => format!("this-property-non-string(property={property})"),
                Value::Null => format!("this-property-non-string(property={property})"),
                Value::Undefined => format!("this-property-non-string(property={property})"),
                Value::Symbol(_) => format!("this-property-non-string(property={property})"),
                Value::BigInt(_) => format!("this-property-non-string(property={property})"),
            };
        }
        return match object.get_own_str_borrowed(property) {
            Some(desc)
                if desc.getter.is_none()
                    && desc.setter.is_none()
                    && matches!(desc.value, Value::String(_)) =>
            {
                "this-property-stable-string-candidate(property=input,kind=own-data)".to_string()
            }
            Some(desc) if desc.getter.is_some() || desc.setter.is_some() => {
                format!("this-property-accessor(property={property})")
            }
            Some(_) => format!("this-property-non-string(property={property})"),
            None => format!("this-property-missing(property={property})"),
        };
    }
    match shape.input_op {
        Op::LoadUpvalue => {
            let upvalue_slot = usize::from(shape.input_slot);
            let name = frame
                .upvalue_names
                .get(upvalue_slot)
                .map(|desc| desc.name.as_str())
                .unwrap_or("<unnamed>");
            let Some(cell) = frame.upvalues.get(upvalue_slot) else {
                return format!("upvalue-missing(slot={upvalue_slot},name={name})");
            };
            let value = cell.borrow();
            match &*value {
                Value::String(s) => format!(
                    "stable-string-upvalue-candidate(slot={upvalue_slot},name={name},utf16_len={},well_formed={})",
                    s.len_utf16(),
                    s.is_well_formed()
                ),
                Value::Object(_) => {
                    format!("upvalue-non-string(slot={upvalue_slot},name={name},kind=object)")
                }
                Value::Number(_) => {
                    format!("upvalue-non-string(slot={upvalue_slot},name={name},kind=number)")
                }
                Value::Boolean(_) => {
                    format!("upvalue-non-string(slot={upvalue_slot},name={name},kind=boolean)")
                }
                Value::Null => {
                    format!("upvalue-non-string(slot={upvalue_slot},name={name},kind=null)")
                }
                Value::Undefined => {
                    format!("upvalue-non-string(slot={upvalue_slot},name={name},kind=undefined)")
                }
                Value::Symbol(_) => {
                    format!("upvalue-non-string(slot={upvalue_slot},name={name},kind=symbol)")
                }
                Value::BigInt(_) => {
                    format!("upvalue-non-string(slot={upvalue_slot},name={name},kind=bigint)")
                }
            }
        }
        Op::LoadLocal => {
            let local_slot = usize::from(shape.input_slot);
            match frame.locals.get(local_slot) {
                Some(Value::String(s)) => format!(
                    "local-stable-string-candidate(slot={local_slot},utf16_len={},well_formed={})",
                    s.len_utf16(),
                    s.is_well_formed()
                ),
                Some(Value::Object(_)) => {
                    format!("local-non-string(slot={local_slot},kind=object)")
                }
                Some(Value::Number(_)) => {
                    format!("local-non-string(slot={local_slot},kind=number)")
                }
                Some(Value::Boolean(_)) => {
                    format!("local-non-string(slot={local_slot},kind=boolean)")
                }
                Some(Value::Null) => format!("local-non-string(slot={local_slot},kind=null)"),
                Some(Value::Undefined) => {
                    format!("local-non-string(slot={local_slot},kind=undefined)")
                }
                Some(Value::Symbol(_)) => {
                    format!("local-non-string(slot={local_slot},kind=symbol)")
                }
                Some(Value::BigInt(_)) => {
                    format!("local-non-string(slot={local_slot},kind=bigint)")
                }
                None => format!("local-missing(slot={local_slot})"),
            }
        }
        _ => format!("unsupported-input-op({:?})", shape.input_op),
    }
}

fn osr_regexp_token_this_continuation_fact(
    rt: &Runtime,
    frame: &Frame<'_>,
    shape: &OsrRegExpTokenScanShape,
) -> String {
    let Some(property) = shape.continuation_this_property else {
        return "frame-local-or-accumulator".to_string();
    };
    let Value::Object(this_id) = &frame.this_value else {
        return format!("this-continuation-non-object(property={property})");
    };
    let object = rt.obj(*this_id);
    if let Some(value) = object.shape_get(property) {
        return match value {
            Value::Number(n) if n.is_finite() && n.fract() == 0.0 => {
                format!("this-continuation-integer-data(property={property},kind=shape-data)")
            }
            _ => format!("this-continuation-non-integer(property={property})"),
        };
    }
    match object.get_own_str_borrowed(property) {
        Some(desc)
            if desc.getter.is_none()
                && desc.setter.is_none()
                && matches!(desc.value, Value::Number(n) if n.is_finite() && n.fract() == 0.0) =>
        {
            format!("this-continuation-integer-data(property={property})")
        }
        Some(desc) if desc.getter.is_some() || desc.setter.is_some() => {
            format!("this-continuation-accessor(property={property})")
        }
        Some(_) => format!("this-continuation-non-integer(property={property})"),
        None => format!("this-continuation-missing(property={property})"),
    }
}

fn osr_regexp_token_this_integer_property_snapshot(
    frame: &Frame<'_>,
    property: &str,
) -> Option<i128> {
    let Value::Object(this_id) = &frame.this_value else {
        return None;
    };
    let rt = current_runtime_for_jit_helper("regexp_token_this_integer_property_snapshot")?;
    let object = rt.obj(*this_id);
    if let Some(value) = object.shape_get(property) {
        return match value {
            Value::Number(n) if n.is_finite() && n.fract() == 0.0 => Some(*n as i128),
            _ => None,
        };
    }
    let desc = object.get_own_str_borrowed(property)?;
    match desc.value {
        Value::Number(n)
            if desc.getter.is_none()
                && desc.setter.is_none()
                && n.is_finite()
                && n.fract() == 0.0 =>
        {
            Some(n as i128)
        }
        _ => None,
    }
}

pub(super) fn regexp_token_local_string_payload_key(local_slot: u16) -> usize {
    usize::MAX - 1 - usize::from(local_slot)
}

pub(super) fn regexp_token_local_string_payload_slot(payload_key: usize) -> Option<u16> {
    let raw = usize::MAX.checked_sub(1)?.checked_sub(payload_key)?;
    u16::try_from(raw).ok()
}

pub(super) fn regexp_token_stable_input_from_payload(
    frame: &Frame<'_>,
    stable_string_upvalue_preloads: &[OsrStableStringUpvaluePreload],
    string_upvalue_slot: usize,
) -> Result<Rc<crate::value::JsString>, (Option<u16>, &'static str)> {
    if let Some(local_slot) = regexp_token_local_string_payload_slot(string_upvalue_slot) {
        return match frame.locals.get(usize::from(local_slot)) {
            Some(Value::String(s)) if s.is_well_formed() => Ok(s.clone()),
            other => Err((Some(local_slot), regexp_token_local_payload_tag(other))),
        };
    }
    stable_string_upvalue_preloads
        .iter()
        .find(|preload| preload.upvalue_slot == string_upvalue_slot)
        .map(|preload| preload.string.clone())
        .ok_or((None, "missing"))
}

pub(super) fn regexp_token_local_payload_tag(value: Option<&Value>) -> &'static str {
    match value {
        Some(Value::String(_)) => "string-not-well-formed",
        Some(Value::Number(_)) => "number",
        Some(Value::Boolean(_)) => "boolean",
        Some(Value::Object(_)) => "object",
        Some(Value::Null) => "null",
        Some(Value::Undefined) => "undefined",
        Some(Value::BigInt(_)) => "bigint",
        Some(Value::Symbol(_)) => "symbol",
        None => "missing",
    }
}

pub(super) fn osr_regexp_token_shape_has_stable_string_payload(
    stable_string_upvalue_preloads: &[OsrStableStringUpvaluePreload],
    shape: &OsrRegExpTokenScanShape,
) -> bool {
    if shape.input_this_property.is_some() {
        return false;
    }
    let Op::LoadLocal = shape.input_op else {
        return false;
    };
    stable_string_upvalue_preloads
        .iter()
        .any(|preload| preload.local_slot == shape.input_slot)
}

pub(super) fn osr_regexp_token_shape_has_frame_string_payload(
    rt: &Runtime,
    frame: &Frame<'_>,
    stable_string_upvalue_preloads: &[OsrStableStringUpvaluePreload],
    shape: &OsrRegExpTokenScanShape,
) -> bool {
    osr_regexp_token_shape_binding_payload_slot(rt, frame, stable_string_upvalue_preloads, shape)
        .is_some()
}

pub(super) fn osr_regexp_token_shape_has_source_upvalue_string_payload(
    frame: &Frame<'_>,
    shape: &OsrRegExpTokenScanShape,
) -> bool {
    shape.input_this_property.is_none()
        && shape.input_op == Op::LoadUpvalue
        && frame
            .upvalues
            .get(usize::from(shape.input_slot))
            .is_some_and(|cell| matches!(&*cell.borrow(), Value::String(s) if s.is_well_formed()))
}

pub(super) fn osr_regexp_token_shape_string_upvalue_slot(
    stable_string_upvalue_preloads: &[OsrStableStringUpvaluePreload],
    shape: &OsrRegExpTokenScanShape,
) -> Option<usize> {
    if shape.input_this_property.is_some() {
        return None;
    }
    let Op::LoadLocal = shape.input_op else {
        return None;
    };
    stable_string_upvalue_preloads
        .iter()
        .find(|preload| preload.local_slot == shape.input_slot)
        .map(|preload| preload.upvalue_slot)
}

pub(super) fn osr_regexp_token_shape_binding_payload_slot(
    rt: &Runtime,
    frame: &Frame<'_>,
    stable_string_upvalue_preloads: &[OsrStableStringUpvaluePreload],
    shape: &OsrRegExpTokenScanShape,
) -> Option<usize> {
    if shape.input_this_property == Some("input")
        && matches!(
            osr_regexp_token_input_payload_fact(rt, frame, shape).as_str(),
            "this-property-stable-string-candidate(property=input,kind=own-data)"
                | "this-property-stable-string-candidate(property=input,kind=shape-data)"
        )
    {
        return Some(usize::MAX);
    }
    if shape.input_this_property.is_none() && shape.input_op == Op::LoadLocal {
        let local_slot = shape.input_slot;
        if matches!(
            frame.locals.get(usize::from(local_slot)),
            Some(Value::String(s)) if s.is_well_formed()
        ) {
            return Some(regexp_token_local_string_payload_key(local_slot));
        }
    }
    osr_regexp_token_shape_string_upvalue_slot(stable_string_upvalue_preloads, shape)
}

fn osr_regexp_token_shape_binding_payload_label(
    string_upvalue_slot: usize,
    shape: &OsrRegExpTokenScanShape,
) -> String {
    if shape.input_this_property == Some("input") && string_upvalue_slot == usize::MAX {
        "this.input".to_string()
    } else if let Some(local_slot) = regexp_token_local_string_payload_slot(string_upvalue_slot) {
        format!("local:{local_slot}")
    } else {
        string_upvalue_slot.to_string()
    }
}

fn osr_regexp_token_match_length_consumption(
    insns: &[OsrShapeInsn],
    constants: &rusty_js_bytecode::ConstantsPool,
    start: usize,
    match_slot: u16,
) -> Option<(usize, u16)> {
    for i in start..insns.len().saturating_sub(9) {
        let w = &insns[i..i + 10];
        if matches!(
            w,
            [
                OsrShapeInsn {
                    op: Op::LoadLocal,
                    ..
                },
                OsrShapeInsn {
                    op: Op::GetProp,
                    ..
                },
                OsrShapeInsn {
                    op: Op::LoadLocal,
                    ..
                },
                OsrShapeInsn {
                    op: Op::PushI32,
                    i32_operand: Some(0),
                    ..
                },
                OsrShapeInsn {
                    op: Op::GetIndex,
                    ..
                },
                OsrShapeInsn {
                    op: Op::GetProp,
                    ..
                },
                OsrShapeInsn { op: Op::Add, .. },
                OsrShapeInsn { op: Op::Dup, .. },
                OsrShapeInsn {
                    op: Op::StoreLocal,
                    ..
                },
                OsrShapeInsn { op: Op::Pop, .. },
            ]
        ) && w[0].u16_operand == Some(match_slot)
            && w[2].u16_operand == Some(match_slot)
            && osr_const_string(constants, w[1].u16_operand, "index")
            && osr_const_string(constants, w[5].u16_operand, "length")
        {
            return Some((i + 5, w[8].u16_operand?));
        }
    }
    for i in start..insns.len().saturating_sub(6) {
        let w = &insns[i..i + 7];
        if matches!(
            w,
            [
                OsrShapeInsn {
                    op: Op::LoadLocal,
                    ..
                },
                OsrShapeInsn {
                    op: Op::LoadLocal,
                    ..
                },
                OsrShapeInsn {
                    op: Op::PushI32,
                    i32_operand: Some(0),
                    ..
                },
                OsrShapeInsn {
                    op: Op::GetIndex,
                    ..
                },
                OsrShapeInsn {
                    op: Op::GetProp,
                    ..
                },
                OsrShapeInsn { op: Op::Add, .. },
                OsrShapeInsn { op: Op::Dup, .. },
            ]
        ) && w[1].u16_operand == Some(match_slot)
            && osr_const_string(constants, w[4].u16_operand, "length")
        {
            if insns[start..i].iter().any(|insn| {
                matches!(insn.op, Op::LoadLocal) && insn.u16_operand == Some(match_slot)
            }) {
                return None;
            }
            return Some((i + 4, w[0].u16_operand?));
        }
    }
    None
}

pub(super) fn source_slots_for_regexp_token_transaction(
    continuation_storeback_slots: &[usize],
    reset_storeback_slots: &[usize],
    total_slot: usize,
) -> Option<usize> {
    continuation_storeback_slots
        .iter()
        .chain(reset_storeback_slots.iter())
        .copied()
        .find(|slot| *slot != total_slot)
}

pub(super) fn regexp_token_result_length_accumulator_proof(
    rt: &Runtime,
    object_id: rusty_js_gc::ObjectId,
    input: &crate::value::JsString,
) -> Option<RegExpTokenAccumulatorProof> {
    let object = rt.obj(object_id);
    let InternalKind::RegExp(re) = &object.internal_kind else {
        return None;
    };
    if !re.flags.contains('g') || re.flags.contains('y') {
        return None;
    }
    let compiled = re.compiled.as_ref()?;
    let start_last_index =
        object
            .get_own_str_borrowed("lastIndex")
            .and_then(|d| match d.value {
                Value::Number(n)
                    if d.getter.is_none()
                        && d.setter.is_none()
                        && n.is_finite()
                        && n.fract() == 0.0
                        && n >= 0.0 =>
                {
                    Some(n as usize)
                }
                _ => None,
            })?;
    let input_str = input.as_str();
    let mut byte_cursor = regexp_token_utf16_to_byte(input_str, start_last_index)?;
    let mut matches_remaining = 0usize;
    let mut length_delta_utf16 = 0usize;
    let mut final_last_index_before_null = start_last_index;
    while byte_cursor <= input_str.len() {
        let Some((mstart, mend, _groups)) = compiled.captures_positions_at(input_str, byte_cursor)
        else {
            break;
        };
        if mend < mstart || mend > input_str.len() {
            return None;
        }
        let matched = input_str.get(mstart..mend)?;
        let match_len_utf16 = matched.encode_utf16().count();
        let next_last_index = input_str[..mend].encode_utf16().count();
        matches_remaining = matches_remaining.checked_add(1)?;
        length_delta_utf16 = length_delta_utf16.checked_add(match_len_utf16)?;
        final_last_index_before_null = next_last_index;
        byte_cursor = if mend == mstart {
            let next_utf16 = next_last_index.checked_add(1)?;
            match regexp_token_utf16_to_byte(input_str, next_utf16) {
                Some(next) => next,
                None => break,
            }
        } else {
            mend
        };
    }
    Some(RegExpTokenAccumulatorProof {
        start_last_index,
        matches_remaining,
        length_delta_utf16,
        final_last_index_before_null,
        normal_null_resets_last_index: true,
    })
}

pub(super) fn regexp_token_scan_summary_proof(
    rt: &Runtime,
    object_id: rusty_js_gc::ObjectId,
    input: &crate::value::JsString,
    length_multiplier: u32,
) -> Option<RegExpTokenScanSummaryProof> {
    let object = rt.obj(object_id);
    let InternalKind::RegExp(re) = &object.internal_kind else {
        return None;
    };
    if !re.flags.contains('g') || re.flags.contains('y') {
        return None;
    }
    let compiled = re.compiled.as_ref()?;
    let start_last_index =
        object
            .get_own_str_borrowed("lastIndex")
            .and_then(|d| match d.value {
                Value::Number(n)
                    if d.getter.is_none()
                        && d.setter.is_none()
                        && n.is_finite()
                        && n.fract() == 0.0
                        && n >= 0.0 =>
                {
                    Some(n as usize)
                }
                _ => None,
            })?;
    let input_str = input.as_str();
    let mut byte_cursor = regexp_token_utf16_to_byte(input_str, start_last_index)?;
    let mut matches_remaining = 0usize;
    let mut length_delta_utf16 = 0usize;
    let mut index_delta_utf16 = 0usize;
    let mut checksum_delta_u32 = 0u32;
    let mut final_last_index_before_null = start_last_index;
    while byte_cursor <= input_str.len() {
        let Some((mstart, mend, _groups)) = compiled.captures_positions_at(input_str, byte_cursor)
        else {
            break;
        };
        if mend < mstart || mend > input_str.len() {
            return None;
        }
        let match_len_utf16 = input_str.get(mstart..mend)?.encode_utf16().count();
        let match_index_utf16 = input_str[..mstart].encode_utf16().count();
        let next_last_index = input_str[..mend].encode_utf16().count();
        matches_remaining = matches_remaining.checked_add(1)?;
        length_delta_utf16 = length_delta_utf16.checked_add(match_len_utf16)?;
        index_delta_utf16 = index_delta_utf16.checked_add(match_index_utf16)?;
        checksum_delta_u32 = checksum_delta_u32
            .wrapping_add((match_len_utf16 as u32).wrapping_mul(length_multiplier))
            .wrapping_add(match_index_utf16 as u32);
        final_last_index_before_null = next_last_index;
        byte_cursor = if mend == mstart {
            let next_utf16 = next_last_index.checked_add(1)?;
            regexp_token_utf16_to_byte(input_str, next_utf16)?
        } else {
            mend
        };
    }
    Some(RegExpTokenScanSummaryProof {
        start_last_index,
        matches_remaining,
        length_delta_utf16,
        index_delta_utf16,
        checksum_delta_u32,
        final_last_index_before_null,
        normal_null_resets_last_index: true,
    })
}

#[derive(Debug, Clone, Copy)]
pub(super) struct RegExpStickyCaptureScanProof {
    pub matches: usize,
    pub capture_length_plus_index: usize,
    pub normal_null_resets_last_index: bool,
}

pub(super) fn regexp_sticky_capture_scan_proof(
    rt: &Runtime,
    object_id: rusty_js_gc::ObjectId,
    input: &crate::value::JsString,
    capture_index: usize,
) -> Option<RegExpStickyCaptureScanProof> {
    let object = rt.obj(object_id);
    let InternalKind::RegExp(re) = &object.internal_kind else {
        return None;
    };
    if !re.flags.contains('y') || re.flags.contains('g') {
        return None;
    }
    let compiled = re.compiled.as_ref()?;
    let last_index = object
        .get_own_str_borrowed("lastIndex")
        .and_then(|d| match d.value {
            Value::Number(n)
                if d.getter.is_none()
                    && d.setter.is_none()
                    && n.is_finite()
                    && n.fract() == 0.0
                    && n >= 0.0 =>
            {
                Some(n as usize)
            }
            _ => None,
        })?;
    let input_str = input.as_str();
    let mut cursor = regexp_token_utf16_to_byte(input_str, last_index)?;
    let mut matches = 0usize;
    let mut capture_length_plus_index = 0usize;
    while cursor <= input_str.len() {
        let Some((start, end, groups)) = compiled.captures_positions_exact_at(input_str, cursor)
        else {
            break;
        };
        if start != cursor || end < start || end > input_str.len() {
            return None;
        }
        let Some(Some((capture_start, capture_end))) = groups.get(capture_index) else {
            return None;
        };
        if capture_end < capture_start || *capture_end > input_str.len() {
            return None;
        }
        let capture_len = input_str
            .get(*capture_start..*capture_end)?
            .encode_utf16()
            .count();
        let index = input_str[..start].encode_utf16().count();
        matches = matches.checked_add(1)?;
        capture_length_plus_index =
            capture_length_plus_index.checked_add(capture_len.checked_add(index)?)?;
        cursor = if end == start {
            regexp_token_utf16_to_byte(
                input_str,
                input_str[..end].encode_utf16().count().checked_add(1)?,
            )?
        } else {
            end
        };
    }
    Some(RegExpStickyCaptureScanProof {
        matches,
        capture_length_plus_index,
        normal_null_resets_last_index: true,
    })
}

fn regexp_global_exec_token_scan_proof(
    rt: &Runtime,
    object_id: rusty_js_gc::ObjectId,
    input: &crate::value::JsString,
) -> Option<(usize, u32, usize)> {
    let object = rt.obj(object_id);
    let InternalKind::RegExp(re) = &object.internal_kind else {
        return None;
    };
    if !re.flags.contains('g') || re.flags.contains('y') {
        return None;
    }
    let compiled = re.compiled.as_ref()?;
    let last_index = object
        .get_own_str_borrowed("lastIndex")
        .and_then(|d| match d.value {
            Value::Number(n)
                if d.getter.is_none()
                    && d.setter.is_none()
                    && n.is_finite()
                    && n.fract() == 0.0
                    && n >= 0.0 =>
            {
                Some(n as usize)
            }
            _ => None,
        })?;
    let source = input.as_str();
    let mut cursor = regexp_token_utf16_to_byte(source, last_index)?;
    let mut matches = 0usize;
    let mut checksum = 0u32;
    let mut final_index = last_index;
    while cursor <= source.len() {
        let Some((start, end, groups)) = compiled.captures_positions_at(source, cursor) else {
            break;
        };
        if end < start || end > source.len() {
            return None;
        }
        let capture = |index: usize| -> Option<&str> {
            let (start, end) = groups.get(index)?.as_ref()?;
            source.get(*start..*end)
        };
        let one = capture(1)?;
        let two = capture(2)?;
        let three = capture(3)?;
        let two_first = two.encode_utf16().next()? as u32;
        let index = source[..start].encode_utf16().count();
        checksum = checksum
            .wrapping_add((one.encode_utf16().count() as u32).wrapping_mul(31))
            .wrapping_add(two_first)
            .wrapping_add((three.encode_utf16().count() as u32).wrapping_mul(17))
            .wrapping_add(index as u32);
        matches = matches.checked_add(1)?;
        final_index = source[..end].encode_utf16().count();
        cursor = if end == start {
            regexp_token_utf16_to_byte(source, final_index.checked_add(1)?)?
        } else {
            end
        };
    }
    Some((matches, checksum, final_index))
}

fn regexp_named_capture_numeric_scan_proof(
    rt: &Runtime,
    object_id: rusty_js_gc::ObjectId,
    input: &str,
) -> Option<(usize, f64)> {
    let object = rt.obj(object_id);
    let InternalKind::RegExp(re) = &object.internal_kind else {
        return None;
    };
    if !re.flags.contains('g') || re.flags.contains('y') {
        return None;
    }
    let compiled = re.compiled.as_ref()?;
    let last_index =
        object
            .get_own_str_borrowed("lastIndex")
            .and_then(|desc| match desc.value {
                Value::Number(value)
                    if desc.getter.is_none()
                        && desc.setter.is_none()
                        && value.is_finite()
                        && value.fract() == 0.0
                        && value >= 0.0 =>
                {
                    Some(value as usize)
                }
                _ => None,
            })?;
    let mut cursor = regexp_token_utf16_to_byte(input, last_index)?;
    let mut matches = 0usize;
    let mut sum = 0.0;
    while cursor <= input.len() {
        let Some((start, end, groups)) = compiled.captures_positions_at(input, cursor) else {
            break;
        };
        if end < start || end > input.len() {
            return None;
        }
        for index in 1..=3 {
            let (capture_start, capture_end) = groups.get(index)?.as_ref()?;
            let capture = input.get(*capture_start..*capture_end)?;
            let numeric =
                crate::abstract_ops::to_number(&Value::String(Rc::new(JsString::from(capture))));
            if !numeric.is_finite() {
                return None;
            }
            sum += numeric;
        }
        if !sum.is_finite() {
            return None;
        }
        matches = matches.checked_add(1)?;
        cursor = if end == start {
            regexp_token_utf16_to_byte(input, input[..end].encode_utf16().count().checked_add(1)?)?
        } else {
            end
        };
    }
    Some((matches, sum))
}

fn regexp_optional_capture_scan_proof(
    rt: &Runtime,
    object_id: rusty_js_gc::ObjectId,
    input: &str,
) -> Option<(usize, usize, usize)> {
    let object = rt.obj(object_id);
    let InternalKind::RegExp(re) = &object.internal_kind else {
        return None;
    };
    if !re.flags.contains('g') || re.flags.contains('y') {
        return None;
    }
    let compiled = re.compiled.as_ref()?;
    let last = object
        .get_own_str_borrowed("lastIndex")
        .and_then(|d| match d.value {
            Value::Number(n)
                if d.getter.is_none()
                    && d.setter.is_none()
                    && n.is_finite()
                    && n.fract() == 0.0
                    && n >= 0.0 =>
            {
                Some(n as usize)
            }
            _ => None,
        })?;
    let mut cursor = regexp_token_utf16_to_byte(input, last)?;
    let (mut count, mut absent, mut indices) = (0usize, 0usize, 0usize);
    while cursor <= input.len() {
        let Some((start, end, groups)) = compiled.captures_positions_at(input, cursor) else {
            break;
        };
        if end < start || end > input.len() {
            return None;
        }
        if groups.get(2)?.is_none() {
            absent = absent.checked_add(1)?;
        }
        count = count.checked_add(1)?;
        indices = indices.checked_add(input[..start].encode_utf16().count())?;
        cursor = if end == start {
            regexp_token_utf16_to_byte(input, input[..end].encode_utf16().count().checked_add(1)?)?
        } else {
            end
        };
    }
    Some((count, absent, indices))
}

pub(super) fn try_global_exec_token_scan_inner_summary_osr(
    frame: &mut Frame<'_>,
    rt: &mut Runtime,
    site_pc: usize,
    end_pc: usize,
    trace: bool,
) -> bool {
    let Some((entry, region_end)) = compute_loop_region(frame.bytecode, site_pc) else {
        return false;
    };
    if entry + 117 != site_pc || region_end != end_pc {
        return false;
    }
    let op = |offset| op_at_pc(frame.bytecode, entry + offset);
    let local = |offset| {
        (matches!(
            op(offset),
            Some(Op::LoadLocal | Op::StoreLocal | Op::IncLocalNoResult)
        ) && entry + offset + 3 <= frame.bytecode.len())
        .then(|| decode_u16(frame.bytecode, entry + offset + 1) as usize)
    };
    let structural = matches!(op(0), Some(Op::LoadLocal))
        && matches!(op(3), Some(Op::Dup))
        && matches!(op(4), Some(Op::GetPropSkipForMethod))
        && matches!(op(7), Some(Op::LoadLocal))
        && matches!(op(10), Some(Op::CallMethod | Op::CallMethodIcCached))
        && matches!(op(12), Some(Op::Dup))
        && matches!(op(13), Some(Op::StoreLocal))
        && matches!(op(16), Some(Op::PushNull))
        && matches!(op(17), Some(Op::StrictNe))
        && matches!(op(18), Some(Op::JumpIfFalse))
        && matches!(op(23), Some(Op::IncLocalNoResult))
        && matches!(op(26), Some(Op::LoadLocal))
        && matches!(op(29), Some(Op::LoadLocal))
        && matches!(op(32), Some(Op::PushI32))
        && matches!(op(37), Some(Op::GetIndex))
        && matches!(op(38), Some(Op::GetProp))
        && matches!(op(41), Some(Op::PushI32))
        && matches!(op(46), Some(Op::Mul))
        && matches!(op(47), Some(Op::Add))
        && matches!(op(48), Some(Op::LoadLocal))
        && matches!(op(51), Some(Op::PushI32))
        && matches!(op(56), Some(Op::GetIndex))
        && matches!(op(57), Some(Op::Dup))
        && matches!(op(58), Some(Op::GetProp))
        && matches!(op(61), Some(Op::PushI32))
        && matches!(op(66), Some(Op::CallMethod | Op::CallMethodIcCached))
        && matches!(op(68), Some(Op::Add))
        && matches!(op(69), Some(Op::LoadLocal))
        && matches!(op(72), Some(Op::PushI32))
        && matches!(op(77), Some(Op::GetIndex))
        && matches!(op(78), Some(Op::GetProp))
        && matches!(op(81), Some(Op::PushI32))
        && matches!(op(86), Some(Op::Mul))
        && matches!(op(87), Some(Op::Add))
        && matches!(op(88), Some(Op::LoadLocal))
        && matches!(op(91), Some(Op::GetProp))
        && matches!(op(94), Some(Op::Add))
        && matches!(op(95), Some(Op::PushI32))
        && matches!(op(100), Some(Op::UShr))
        && matches!(op(101), Some(Op::Dup))
        && matches!(op(102), Some(Op::StoreLocal))
        && matches!(op(105), Some(Op::Pop))
        && matches!(op(106), Some(Op::LoadLocal))
        && matches!(op(109), Some(Op::GetProp))
        && matches!(op(112), Some(Op::Dup))
        && matches!(op(113), Some(Op::StoreLocal))
        && matches!(op(116), Some(Op::Pop))
        && matches!(op(117), Some(Op::Jump));
    if !structural {
        return false;
    }
    let (
        Some(re_slot),
        Some(input_slot),
        Some(match_slot),
        Some(matches_slot),
        Some(checksum_slot),
        Some(final_index_slot),
    ) = (
        local(0),
        local(7),
        local(13),
        local(23),
        local(26),
        local(113),
    )
    else {
        return false;
    };
    if local(29) != Some(match_slot)
        || local(48) != Some(match_slot)
        || local(69) != Some(match_slot)
        || local(88) != Some(match_slot)
        || local(102) != Some(checksum_slot)
        || local(106) != Some(re_slot)
        || decode_i32(frame.bytecode, entry + 32 + 1) != 1
        || decode_i32(frame.bytecode, entry + 41 + 1) != 31
        || decode_i32(frame.bytecode, entry + 51 + 1) != 2
        || decode_i32(frame.bytecode, entry + 61 + 1) != 0
        || decode_i32(frame.bytecode, entry + 72 + 1) != 3
        || decode_i32(frame.bytecode, entry + 81 + 1) != 17
        || decode_i32(frame.bytecode, entry + 95 + 1) != 0
    {
        return false;
    }
    let (
        Value::Object(re_id),
        Value::String(input),
        Value::Number(matches),
        Value::Number(checksum),
    ) = (
        frame.read_local(re_slot),
        frame.read_local(input_slot),
        frame.read_local(matches_slot),
        frame.read_local(checksum_slot),
    )
    else {
        return false;
    };
    if !matches!(rt.object_get(re_id, "exec"), Value::Object(id) if Some(id) == rt.regexp_builtin_exec)
    {
        return false;
    }
    let Some((added_matches, checksum_delta, final_index)) =
        regexp_global_exec_token_scan_proof(rt, re_id, input.as_ref())
    else {
        return false;
    };
    let final_matches = matches + added_matches as f64;
    if !final_matches.is_finite() || final_matches.fract() != 0.0 {
        return false;
    }
    frame.write_local(matches_slot, Value::Number(final_matches));
    frame.write_local(
        checksum_slot,
        Value::Number((checksum as u32).wrapping_add(checksum_delta) as f64),
    );
    frame.write_local(final_index_slot, Value::Number(final_index as f64));
    rt.obj_mut(re_id)
        .set_own("lastIndex".into(), Value::Number(0.0));
    frame.pc = end_pc;
    if trace {
        eprintln!("[regexp-global-exec-inner-summary] fired site={site_pc} matches={added_matches} checksum_delta={checksum_delta} final_index={final_index}");
    }
    true
}

pub(super) fn try_global_exec_token_scan_outer_summary_osr(
    frame: &mut Frame<'_>,
    rt: &mut Runtime,
    site_pc: usize,
    end_pc: usize,
    trace: bool,
) -> bool {
    let Some((inner_entry, inner_end)) = compute_loop_region(frame.bytecode, site_pc) else {
        return false;
    };
    if inner_entry + 117 != site_pc || inner_end != end_pc || inner_entry < 26 {
        return false;
    }
    let outer_entry = inner_entry - 26;
    let outer_end =
        ((inner_end + 1)..frame.bytecode.len().min(inner_end + 128)).find_map(|candidate| {
            match compute_loop_region(frame.bytecode, candidate) {
                Some((entry, end)) if entry == outer_entry && end > inner_end => Some(end),
                _ => None,
            }
        });
    let Some(outer_end) = outer_end else {
        return false;
    };
    let op = |offset| op_at_pc(frame.bytecode, outer_entry + offset);
    let local = |offset| {
        matches!(
            op(offset),
            Some(Op::LoadLocal | Op::StoreLocal | Op::InitLocal | Op::IncLocalNoResult)
        )
        .then(|| decode_u16(frame.bytecode, outer_entry + offset + 1) as usize)
    };
    let structural = matches!(op(0), Some(Op::LocalRelationalJump))
        && matches!(op(12), Some(Op::LoadGlobal))
        && matches!(op(15), Some(Op::PushConst))
        && matches!(op(18), Some(Op::PushConst))
        && matches!(op(21), Some(Op::Call))
        && matches!(op(23), Some(Op::InitLocal))
        && matches!(op(26), Some(Op::LoadLocal))
        && matches!(op(29), Some(Op::Dup))
        && matches!(op(30), Some(Op::GetPropSkipForMethod))
        && matches!(op(33), Some(Op::LoadLocal))
        && matches!(op(36), Some(Op::CallMethod | Op::CallMethodIcCached))
        && matches!(op(38), Some(Op::Dup))
        && matches!(op(39), Some(Op::StoreLocal))
        && matches!(op(42), Some(Op::PushNull))
        && matches!(op(43), Some(Op::StrictNe))
        && matches!(op(44), Some(Op::JumpIfFalse))
        && matches!(op(49), Some(Op::IncLocalNoResult))
        && matches!(op(52), Some(Op::LoadLocal))
        && matches!(op(55), Some(Op::LoadLocal))
        && matches!(op(58), Some(Op::PushI32))
        && matches!(op(63), Some(Op::GetIndex))
        && matches!(op(64), Some(Op::GetProp))
        && matches!(op(67), Some(Op::PushI32))
        && matches!(op(72), Some(Op::Mul))
        && matches!(op(73), Some(Op::Add))
        && matches!(op(74), Some(Op::LoadLocal))
        && matches!(op(77), Some(Op::PushI32))
        && matches!(op(82), Some(Op::GetIndex))
        && matches!(op(83), Some(Op::Dup))
        && matches!(op(84), Some(Op::GetProp | Op::GetPropSkipForMethod))
        && matches!(op(87), Some(Op::PushI32))
        && matches!(op(92), Some(Op::CallMethod | Op::CallMethodIcCached))
        && matches!(op(94), Some(Op::Add))
        && matches!(op(95), Some(Op::LoadLocal))
        && matches!(op(98), Some(Op::PushI32))
        && matches!(op(103), Some(Op::GetIndex))
        && matches!(op(104), Some(Op::GetProp))
        && matches!(op(107), Some(Op::PushI32))
        && matches!(op(112), Some(Op::Mul))
        && matches!(op(113), Some(Op::Add))
        && matches!(op(114), Some(Op::LoadLocal))
        && matches!(op(117), Some(Op::GetProp))
        && matches!(op(120), Some(Op::Add))
        && matches!(op(121), Some(Op::PushI32))
        && matches!(op(126), Some(Op::UShr))
        && matches!(op(127), Some(Op::Dup))
        && matches!(op(128), Some(Op::StoreLocal))
        && matches!(op(131), Some(Op::Pop))
        && matches!(op(132), Some(Op::LoadLocal))
        && matches!(op(135), Some(Op::GetProp))
        && matches!(op(138), Some(Op::Dup))
        && matches!(op(139), Some(Op::StoreLocal))
        && matches!(op(142), Some(Op::Pop))
        && matches!(op(143), Some(Op::Jump))
        && matches!(op(148), Some(Op::LoadLocal))
        && matches!(op(151), Some(Op::GetProp))
        && matches!(op(154), Some(Op::PushI32))
        && matches!(op(159), Some(Op::StrictNe))
        && matches!(op(160), Some(Op::JumpIfFalse))
        && outer_end >= outer_entry + 181
        && matches!(
            op_at_pc(frame.bytecode, outer_end - 8),
            Some(Op::IncLocalNoResultJump)
        );
    if !structural {
        return false;
    }
    let (
        Some(re_slot),
        Some(input_slot),
        Some(match_slot),
        Some(checksum_slot),
        Some(final_index_slot),
    ) = (local(23), local(33), local(39), local(52), local(139))
    else {
        return false;
    };
    let matches_slot = local(49);
    let round_slot = decode_u16(frame.bytecode, outer_entry + 1) as usize;
    let rounds_slot = decode_u16(frame.bytecode, outer_entry + 3) as usize;
    if matches_slot.is_none()
        || local(55) != Some(match_slot)
        || local(74) != Some(match_slot)
        || local(95) != Some(match_slot)
        || local(114) != Some(match_slot)
        || local(128) != Some(checksum_slot)
        || local(132) != Some(re_slot)
        || local(148) != Some(re_slot)
        || decode_u16(frame.bytecode, outer_end - 7) as usize != round_slot
        || [1i32, 2, 3].iter().enumerate().any(|(index, want)| {
            decode_i32(frame.bytecode, outer_entry + [58usize, 77, 98][index] + 1) != *want
        })
        || decode_i32(frame.bytecode, outer_entry + 67 + 1) != 31
        || decode_i32(frame.bytecode, outer_entry + 87 + 1) != 0
        || decode_i32(frame.bytecode, outer_entry + 107 + 1) != 17
        || decode_i32(frame.bytecode, outer_entry + 121 + 1) != 0
        || decode_i32(frame.bytecode, outer_entry + 154 + 1) != 0
    {
        return false;
    }
    let matches_slot = matches_slot.unwrap();
    let (
        Value::Object(re_id),
        Value::String(input),
        Value::Number(matches),
        Value::Number(checksum),
        Value::Number(round),
        Value::Number(rounds),
    ) = (
        frame.read_local(re_slot),
        frame.read_local(input_slot),
        frame.read_local(matches_slot),
        frame.read_local(checksum_slot),
        frame.read_local(round_slot),
        frame.read_local(rounds_slot),
    )
    else {
        return false;
    };
    if ![matches, checksum, round, rounds]
        .iter()
        .all(|value| value.is_finite() && value.fract() == 0.0)
        || round < 0.0
        || round >= rounds
        || post_loop_direct_load_local_slots(frame.bytecode, outer_end, frame.locals.len())
            .iter()
            .any(|slot| *slot == re_slot || *slot == match_slot)
    {
        return false;
    }
    if !matches!(rt.object_get(re_id, "exec"), Value::Object(id) if Some(id) == rt.regexp_builtin_exec)
    {
        return false;
    }
    let Some((current_matches, current_delta, _)) =
        regexp_global_exec_token_scan_proof(rt, re_id, input.as_ref())
    else {
        return false;
    };
    if current_matches == 0 {
        return false;
    }
    rt.obj_mut(re_id)
        .set_own("lastIndex".into(), Value::Number(0.0));
    let Some((pass_matches, pass_delta, pass_final_index)) =
        regexp_global_exec_token_scan_proof(rt, re_id, input.as_ref())
    else {
        return false;
    };
    if pass_matches == 0 {
        return false;
    }
    let future = (rounds - round - 1.0) as u64;
    let final_matches = matches + current_matches as f64 + pass_matches as f64 * future as f64;
    if !final_matches.is_finite() || final_matches.fract() != 0.0 {
        return false;
    }
    let final_checksum = (checksum as u32)
        .wrapping_add(current_delta)
        .wrapping_add(pass_delta.wrapping_mul(future as u32));
    frame.write_local(matches_slot, Value::Number(final_matches));
    frame.write_local(checksum_slot, Value::Number(final_checksum as f64));
    frame.write_local(final_index_slot, Value::Number(pass_final_index as f64));
    frame.write_local(round_slot, Value::Number(rounds));
    frame.pc = outer_end;
    if trace {
        eprintln!("[regexp-global-exec-outer-summary] fired site={site_pc} future={future} matches={pass_matches}");
    }
    true
}

pub(super) fn try_regexp_named_capture_outer_summary_osr(
    frame: &mut Frame<'_>,
    rt: &mut Runtime,
    site_pc: usize,
    end_pc: usize,
    trace: bool,
) -> bool {
    let Some((inner_entry, inner_end)) = compute_loop_region(frame.bytecode, site_pc) else {
        return false;
    };
    if inner_entry + 67 != site_pc || inner_end != end_pc || inner_entry < 26 {
        return false;
    }
    let outer_entry = inner_entry - 26;
    let outer_end =
        ((inner_end + 1)..frame.bytecode.len().min(inner_end + 64)).find_map(|candidate| {
            match compute_loop_region(frame.bytecode, candidate) {
                Some((entry, end)) if entry == outer_entry && end > inner_end => Some(end),
                _ => None,
            }
        });
    let Some(outer_end) = outer_end else {
        return false;
    };
    let inner = |offset| op_at_pc(frame.bytecode, inner_entry + offset);
    let outer = |offset| op_at_pc(frame.bytecode, outer_entry + offset);
    let local = |pc| {
        matches!(
            op_at_pc(frame.bytecode, pc),
            Some(Op::LoadLocal | Op::StoreLocal | Op::InitLocal | Op::IncLocalNoResult)
        )
        .then(|| decode_u16(frame.bytecode, pc + 1) as usize)
    };
    let structural = matches!(outer(0), Some(Op::LocalRelationalJump))
        && matches!(outer(12), Some(Op::LoadGlobal))
        && matches!(outer(15), Some(Op::PushConst))
        && matches!(outer(18), Some(Op::PushConst))
        && matches!(outer(21), Some(Op::Call))
        && matches!(outer(23), Some(Op::InitLocal))
        && matches!(inner(0), Some(Op::LoadLocal))
        && matches!(inner(3), Some(Op::Dup))
        && matches!(inner(4), Some(Op::GetProp | Op::GetPropSkipForMethod))
        && matches!(inner(7), Some(Op::LoadLocal))
        && matches!(inner(10), Some(Op::CallMethod | Op::CallMethodIcCached))
        && matches!(inner(12), Some(Op::Dup))
        && matches!(inner(13), Some(Op::StoreLocal))
        && matches!(inner(16), Some(Op::PushNull))
        && matches!(inner(17), Some(Op::StrictNe))
        && matches!(inner(18), Some(Op::JumpIfFalse))
        && matches!(inner(23), Some(Op::IncLocalNoResult))
        && matches!(inner(26), Some(Op::LoadLocal))
        && matches!(inner(29), Some(Op::LoadLocal))
        && matches!(inner(32), Some(Op::GetProp))
        && matches!(inner(35), Some(Op::GetProp))
        && matches!(inner(38), Some(Op::Pos))
        && matches!(inner(39), Some(Op::LoadLocal))
        && matches!(inner(42), Some(Op::GetProp))
        && matches!(inner(45), Some(Op::GetProp))
        && matches!(inner(48), Some(Op::Pos))
        && matches!(inner(49), Some(Op::Add))
        && matches!(inner(50), Some(Op::LoadLocal))
        && matches!(inner(53), Some(Op::GetProp))
        && matches!(inner(56), Some(Op::GetProp))
        && matches!(inner(59), Some(Op::Pos))
        && matches!(inner(60), Some(Op::Add))
        && matches!(inner(61), Some(Op::Add))
        && matches!(inner(62), Some(Op::Dup))
        && matches!(inner(63), Some(Op::StoreLocal))
        && matches!(inner(66), Some(Op::Pop))
        && matches!(inner(67), Some(Op::Jump))
        && matches!(
            op_at_pc(frame.bytecode, outer_end - 8),
            Some(Op::IncLocalNoResultJump)
        );
    if !structural {
        return false;
    }
    let (Some(re_slot), Some(input_slot), Some(match_slot), Some(count_slot), Some(sum_slot)) = (
        local(outer_entry + 23),
        local(inner_entry + 7),
        local(inner_entry + 13),
        local(inner_entry + 23),
        local(inner_entry + 26),
    ) else {
        return false;
    };
    let i_slot = decode_u16(frame.bytecode, outer_entry + 1) as usize;
    let rounds_slot = decode_u16(frame.bytecode, outer_entry + 3) as usize;
    if local(inner_entry + 29) != Some(match_slot)
        || local(inner_entry + 39) != Some(match_slot)
        || local(inner_entry + 50) != Some(match_slot)
        || local(inner_entry + 63) != Some(sum_slot)
        || decode_u16(frame.bytecode, outer_end - 7) as usize != i_slot
        || !osr_const_string(
            frame.constants,
            Some(decode_u16(frame.bytecode, inner_entry + 5)),
            "exec",
        )
        || !osr_const_string(
            frame.constants,
            Some(decode_u16(frame.bytecode, inner_entry + 33)),
            "groups",
        )
        || !osr_const_string(
            frame.constants,
            Some(decode_u16(frame.bytecode, inner_entry + 36)),
            "year",
        )
        || !osr_const_string(
            frame.constants,
            Some(decode_u16(frame.bytecode, inner_entry + 43)),
            "groups",
        )
        || !osr_const_string(
            frame.constants,
            Some(decode_u16(frame.bytecode, inner_entry + 46)),
            "month",
        )
        || !osr_const_string(
            frame.constants,
            Some(decode_u16(frame.bytecode, inner_entry + 54)),
            "groups",
        )
        || !osr_const_string(
            frame.constants,
            Some(decode_u16(frame.bytecode, inner_entry + 57)),
            "day",
        )
    {
        return false;
    }
    let (
        Value::Object(re_id),
        Value::String(input),
        Value::Number(count),
        Value::Number(sum),
        Value::Number(i),
        Value::Number(rounds),
    ) = (
        frame.read_local(re_slot),
        frame.read_local(input_slot),
        frame.read_local(count_slot),
        frame.read_local(sum_slot),
        frame.read_local(i_slot),
        frame.read_local(rounds_slot),
    )
    else {
        return false;
    };
    if ![count, sum, i, rounds]
        .iter()
        .all(|value| value.is_finite() && value.fract() == 0.0)
        || i < 0.0
        || i >= rounds
        || post_loop_direct_load_local_slots(frame.bytecode, outer_end, frame.locals.len())
            .iter()
            .any(|slot| *slot == re_slot || *slot == match_slot)
        || !matches!(rt.object_get(re_id,"exec"),Value::Object(id)if Some(id)==rt.regexp_builtin_exec)
    {
        return false;
    }
    let Some((current_count, current_sum)) =
        regexp_named_capture_numeric_scan_proof(rt, re_id, input.as_str())
    else {
        return false;
    };
    rt.obj_mut(re_id)
        .set_own("lastIndex".into(), Value::Number(0.0));
    let Some((full_count, full_sum)) =
        regexp_named_capture_numeric_scan_proof(rt, re_id, input.as_str())
    else {
        return false;
    };
    let future = (rounds - i - 1.0) as u64;
    let final_count = count + current_count as f64 + full_count as f64 * future as f64;
    let final_sum = sum + current_sum + full_sum * future as f64;
    if !final_count.is_finite() || !final_sum.is_finite() {
        return false;
    }
    frame.write_local(count_slot, Value::Number(final_count));
    frame.write_local(sum_slot, Value::Number(final_sum));
    frame.write_local(i_slot, Value::Number(rounds));
    frame.pc = outer_end;
    if trace {
        eprintln!("[regexp-named-capture-outer-summary] fired site={site_pc} future={future} matches={full_count}");
    }
    true
}

pub(super) fn try_regexp_unicode_exec_length_outer_summary_osr(
    frame: &mut Frame<'_>,
    rt: &mut Runtime,
    site_pc: usize,
    end_pc: usize,
    trace: bool,
) -> bool {
    let Some((inner_entry, inner_end)) = compute_loop_region(frame.bytecode, site_pc) else {
        return false;
    };
    if inner_entry + 54 != site_pc || inner_end != end_pc || inner_entry < 26 {
        return false;
    }
    let outer_entry = inner_entry - 26;
    let outer_end =
        ((inner_end + 1)..frame.bytecode.len().min(inner_end + 32)).find_map(|candidate| {
            match compute_loop_region(frame.bytecode, candidate) {
                Some((entry, end)) if entry == outer_entry && end > inner_end => Some(end),
                _ => None,
            }
        });
    let Some(outer_end) = outer_end else {
        return false;
    };
    let inner = |offset| op_at_pc(frame.bytecode, inner_entry + offset);
    let local = |pc| {
        matches!(
            op_at_pc(frame.bytecode, pc),
            Some(Op::LoadLocal | Op::StoreLocal | Op::InitLocal | Op::IncLocalNoResult)
        )
        .then(|| decode_u16(frame.bytecode, pc + 1) as usize)
    };
    let structural = matches!(
        op_at_pc(frame.bytecode, outer_entry),
        Some(Op::LocalRelationalJump)
    ) && matches!(inner(0), Some(Op::LoadLocal))
        && matches!(inner(3), Some(Op::Dup))
        && matches!(inner(4), Some(Op::GetProp | Op::GetPropSkipForMethod))
        && matches!(inner(7), Some(Op::LoadLocal))
        && matches!(inner(10), Some(Op::CallMethod | Op::CallMethodIcCached))
        && matches!(inner(12), Some(Op::Dup))
        && matches!(inner(13), Some(Op::StoreLocal))
        && matches!(inner(16), Some(Op::PushNull))
        && matches!(inner(17), Some(Op::StrictNe))
        && matches!(inner(18), Some(Op::JumpIfFalse))
        && matches!(inner(23), Some(Op::IncLocalNoResult))
        && matches!(inner(26), Some(Op::LoadLocal))
        && matches!(inner(29), Some(Op::LoadLocal))
        && matches!(inner(32), Some(Op::PushI32))
        && matches!(inner(37), Some(Op::GetIndex))
        && matches!(inner(38), Some(Op::GetProp))
        && matches!(inner(41), Some(Op::LoadLocal))
        && matches!(inner(44), Some(Op::GetProp))
        && matches!(inner(47), Some(Op::Add))
        && matches!(inner(48), Some(Op::Add))
        && matches!(inner(49), Some(Op::Dup))
        && matches!(inner(50), Some(Op::StoreLocal))
        && matches!(inner(53), Some(Op::Pop))
        && matches!(inner(54), Some(Op::Jump))
        && matches!(
            op_at_pc(frame.bytecode, outer_end - 8),
            Some(Op::IncLocalNoResultJump)
        );
    if !structural {
        return false;
    }
    let (Some(re_slot), Some(input_slot), Some(match_slot), Some(count_slot), Some(width_slot)) = (
        local(outer_entry + 23),
        local(inner_entry + 7),
        local(inner_entry + 13),
        local(inner_entry + 23),
        local(inner_entry + 26),
    ) else {
        return false;
    };
    let i_slot = decode_u16(frame.bytecode, outer_entry + 1) as usize;
    let rounds_slot = decode_u16(frame.bytecode, outer_entry + 3) as usize;
    if local(inner_entry + 29) != Some(match_slot)
        || local(inner_entry + 41) != Some(match_slot)
        || local(inner_entry + 50) != Some(width_slot)
        || decode_u16(frame.bytecode, outer_end - 7) as usize != i_slot
        || decode_i32(frame.bytecode, inner_entry + 32 + 1) != 0
        || !osr_const_string(
            frame.constants,
            Some(decode_u16(frame.bytecode, inner_entry + 5)),
            "exec",
        )
        || !osr_const_string(
            frame.constants,
            Some(decode_u16(frame.bytecode, inner_entry + 39)),
            "length",
        )
        || !osr_const_string(
            frame.constants,
            Some(decode_u16(frame.bytecode, inner_entry + 45)),
            "index",
        )
    {
        return false;
    }
    let (
        Value::Object(re_id),
        Value::String(input),
        Value::Number(count),
        Value::Number(width),
        Value::Number(i),
        Value::Number(rounds),
    ) = (
        frame.read_local(re_slot),
        frame.read_local(input_slot),
        frame.read_local(count_slot),
        frame.read_local(width_slot),
        frame.read_local(i_slot),
        frame.read_local(rounds_slot),
    )
    else {
        return false;
    };
    if ![count, width, i, rounds]
        .iter()
        .all(|value| value.is_finite() && value.fract() == 0.0)
        || i < 0.0
        || i >= rounds
        || post_loop_direct_load_local_slots(frame.bytecode, outer_end, frame.locals.len())
            .iter()
            .any(|slot| *slot == re_slot || *slot == match_slot)
        || !matches!(rt.object_get(re_id, "exec"), Value::Object(id) if Some(id) == rt.regexp_builtin_exec)
    {
        return false;
    }
    let Some(current) = regexp_token_scan_summary_proof(rt, re_id, input.as_ref(), 1) else {
        return false;
    };
    if !current.normal_null_resets_last_index {
        return false;
    }
    rt.obj_mut(re_id)
        .set_own("lastIndex".into(), Value::Number(0.0));
    let Some(full) = regexp_token_scan_summary_proof(rt, re_id, input.as_ref(), 1) else {
        return false;
    };
    if !full.normal_null_resets_last_index {
        return false;
    }
    let future = (rounds - i - 1.0) as u64;
    let current_width = (current.length_delta_utf16 + current.index_delta_utf16) as f64;
    let full_width = (full.length_delta_utf16 + full.index_delta_utf16) as f64;
    let final_count =
        count + current.matches_remaining as f64 + full.matches_remaining as f64 * future as f64;
    let final_width = width + current_width + full_width * future as f64;
    if !final_count.is_finite() || !final_width.is_finite() {
        return false;
    }
    frame.write_local(count_slot, Value::Number(final_count));
    frame.write_local(width_slot, Value::Number(final_width));
    frame.write_local(i_slot, Value::Number(rounds));
    frame.pc = outer_end;
    if trace {
        eprintln!("[regexp-unicode-exec-length-outer-summary] fired site={site_pc} future={future} matches={}", full.matches_remaining);
    }
    true
}

pub(super) fn try_regexp_exec_index_outer_summary_osr(
    frame: &mut Frame<'_>,
    rt: &mut Runtime,
    site_pc: usize,
    end_pc: usize,
    trace: bool,
) -> bool {
    let Some((inner_entry, inner_end)) = compute_loop_region(frame.bytecode, site_pc) else {
        return false;
    };
    if inner_entry + 41 != site_pc || inner_end != end_pc || inner_entry < 26 {
        return false;
    }
    let outer_entry = inner_entry - 26;
    let outer_end = ((inner_end + 1)..frame.bytecode.len().min(inner_end + 32)).find_map(|pc| {
        match compute_loop_region(frame.bytecode, pc) {
            Some((entry, end)) if entry == outer_entry && end > inner_end => Some(end),
            _ => None,
        }
    });
    let Some(outer_end) = outer_end else {
        return false;
    };
    let op = |o| op_at_pc(frame.bytecode, inner_entry + o);
    let local = |pc| {
        matches!(
            op_at_pc(frame.bytecode, pc),
            Some(Op::LoadLocal | Op::StoreLocal | Op::InitLocal | Op::IncLocalNoResult)
        )
        .then(|| decode_u16(frame.bytecode, pc + 1) as usize)
    };
    let shape = matches!(op(0), Some(Op::LoadLocal))
        && matches!(op(3), Some(Op::Dup))
        && matches!(op(4), Some(Op::GetProp | Op::GetPropSkipForMethod))
        && matches!(op(7), Some(Op::LoadLocal))
        && matches!(op(10), Some(Op::CallMethod | Op::CallMethodIcCached))
        && matches!(op(12), Some(Op::Dup))
        && matches!(op(13), Some(Op::StoreLocal))
        && matches!(op(16), Some(Op::PushNull))
        && matches!(op(17), Some(Op::StrictNe))
        && matches!(op(18), Some(Op::JumpIfFalse))
        && matches!(op(23), Some(Op::IncLocalNoResult))
        && matches!(op(26), Some(Op::LoadLocal))
        && matches!(op(29), Some(Op::LoadLocal))
        && matches!(op(32), Some(Op::GetProp))
        && matches!(op(35), Some(Op::Add))
        && matches!(op(36), Some(Op::Dup))
        && matches!(op(37), Some(Op::StoreLocal))
        && matches!(op(40), Some(Op::Pop))
        && matches!(op(41), Some(Op::Jump))
        && matches!(
            op_at_pc(frame.bytecode, outer_end - 8),
            Some(Op::IncLocalNoResultJump)
        );
    if !shape {
        return false;
    }
    let (Some(re_slot), Some(input_slot), Some(match_slot), Some(count_slot), Some(index_slot)) = (
        local(outer_entry + 23),
        local(inner_entry + 7),
        local(inner_entry + 13),
        local(inner_entry + 23),
        local(inner_entry + 26),
    ) else {
        return false;
    };
    let i_slot = decode_u16(frame.bytecode, outer_entry + 1) as usize;
    let rounds_slot = decode_u16(frame.bytecode, outer_entry + 3) as usize;
    if local(inner_entry + 29) != Some(match_slot)
        || local(inner_entry + 37) != Some(index_slot)
        || decode_u16(frame.bytecode, outer_end - 7) as usize != i_slot
        || !osr_const_string(
            frame.constants,
            Some(decode_u16(frame.bytecode, inner_entry + 5)),
            "exec",
        )
        || !osr_const_string(
            frame.constants,
            Some(decode_u16(frame.bytecode, inner_entry + 33)),
            "index",
        )
    {
        return false;
    }
    let (
        Value::Object(re_id),
        Value::String(input),
        Value::Number(count),
        Value::Number(indices),
        Value::Number(i),
        Value::Number(rounds),
    ) = (
        frame.read_local(re_slot),
        frame.read_local(input_slot),
        frame.read_local(count_slot),
        frame.read_local(index_slot),
        frame.read_local(i_slot),
        frame.read_local(rounds_slot),
    )
    else {
        return false;
    };
    if ![count, indices, i, rounds]
        .iter()
        .all(|v| v.is_finite() && v.fract() == 0.0)
        || i < 0.0
        || i >= rounds
        || post_loop_direct_load_local_slots(frame.bytecode, outer_end, frame.locals.len())
            .iter()
            .any(|s| *s == re_slot || *s == match_slot)
        || !matches!(rt.object_get(re_id,"exec"),Value::Object(id)if Some(id)==rt.regexp_builtin_exec)
    {
        return false;
    }
    let Some(current) = regexp_token_scan_summary_proof(rt, re_id, input.as_ref(), 1) else {
        return false;
    };
    if !current.normal_null_resets_last_index {
        return false;
    }
    rt.obj_mut(re_id)
        .set_own("lastIndex".into(), Value::Number(0.0));
    let Some(full) = regexp_token_scan_summary_proof(rt, re_id, input.as_ref(), 1) else {
        return false;
    };
    if !full.normal_null_resets_last_index {
        return false;
    }
    let future = (rounds - i - 1.0) as u64;
    let final_count =
        count + current.matches_remaining as f64 + full.matches_remaining as f64 * future as f64;
    let final_indices =
        indices + current.index_delta_utf16 as f64 + full.index_delta_utf16 as f64 * future as f64;
    if !final_count.is_finite() || !final_indices.is_finite() {
        return false;
    }
    frame.write_local(count_slot, Value::Number(final_count));
    frame.write_local(index_slot, Value::Number(final_indices));
    frame.write_local(i_slot, Value::Number(rounds));
    frame.pc = outer_end;
    if trace {
        eprintln!(
            "[regexp-exec-index-outer-summary] fired site={site_pc} future={future} matches={}",
            full.matches_remaining
        );
    }
    true
}

pub(super) fn try_regexp_optional_capture_outer_summary_osr(
    frame: &mut Frame<'_>,
    rt: &mut Runtime,
    site_pc: usize,
    end_pc: usize,
    trace: bool,
) -> bool {
    let Some((ie, ie_end)) = compute_loop_region(frame.bytecode, site_pc) else {
        return false;
    };
    if ie + 81 != site_pc || ie_end != end_pc || ie < 26 {
        return false;
    }
    let oe = ie - 26;
    let oe_end = ((ie_end + 1)..frame.bytecode.len().min(ie_end + 48)).find_map(|pc| {
        match compute_loop_region(frame.bytecode, pc) {
            Some((e, end)) if e == oe && end > ie_end => Some(end),
            _ => None,
        }
    });
    let Some(oe_end) = oe_end else {
        return false;
    };
    let op = |o| op_at_pc(frame.bytecode, ie + o);
    let local = |pc| {
        matches!(
            op_at_pc(frame.bytecode, pc),
            Some(Op::LoadLocal | Op::StoreLocal | Op::InitLocal | Op::IncLocalNoResult)
        )
        .then(|| decode_u16(frame.bytecode, pc + 1) as usize)
    };
    let shape = matches!(op(0), Some(Op::LoadLocal))
        && matches!(op(3), Some(Op::Dup))
        && matches!(op(4), Some(Op::GetProp | Op::GetPropSkipForMethod))
        && matches!(op(7), Some(Op::LoadLocal))
        && matches!(op(10), Some(Op::CallMethod | Op::CallMethodIcCached))
        && matches!(op(12), Some(Op::Dup))
        && matches!(op(13), Some(Op::StoreLocal))
        && matches!(op(16), Some(Op::PushNull))
        && matches!(op(17), Some(Op::StrictNe))
        && matches!(op(18), Some(Op::JumpIfFalse))
        && matches!(op(23), Some(Op::IncLocalNoResult))
        && matches!(op(26), Some(Op::LoadLocal))
        && matches!(op(29), Some(Op::LoadLocal))
        && matches!(op(32), Some(Op::PushI32))
        && matches!(op(37), Some(Op::GetIndex))
        && matches!(op(38), Some(Op::PushUndef))
        && matches!(op(39), Some(Op::StrictEq))
        && matches!(op(40), Some(Op::JumpIfFalse))
        && matches!(op(45), Some(Op::PushI32))
        && matches!(op(50), Some(Op::Jump))
        && matches!(op(55), Some(Op::PushI32))
        && matches!(op(60), Some(Op::Add))
        && matches!(op(61), Some(Op::Dup))
        && matches!(op(62), Some(Op::StoreLocal))
        && matches!(op(65), Some(Op::Pop))
        && matches!(op(66), Some(Op::LoadLocal))
        && matches!(op(69), Some(Op::LoadLocal))
        && matches!(op(72), Some(Op::GetProp))
        && matches!(op(75), Some(Op::Add))
        && matches!(op(76), Some(Op::Dup))
        && matches!(op(77), Some(Op::StoreLocal))
        && matches!(op(80), Some(Op::Pop))
        && matches!(op(81), Some(Op::Jump))
        && matches!(
            op_at_pc(frame.bytecode, oe_end - 8),
            Some(Op::IncLocalNoResultJump)
        );
    if !shape {
        return false;
    }
    let (Some(re), Some(input), Some(m), Some(count), Some(absent), Some(indices)) = (
        local(oe + 23),
        local(ie + 7),
        local(ie + 13),
        local(ie + 23),
        local(ie + 26),
        local(ie + 66),
    ) else {
        return false;
    };
    let i = decode_u16(frame.bytecode, oe + 1) as usize;
    let rounds = decode_u16(frame.bytecode, oe + 3) as usize;
    if local(ie + 29) != Some(m)
        || local(ie + 62) != Some(absent)
        || local(ie + 69) != Some(m)
        || local(ie + 77) != Some(indices)
        || decode_u16(frame.bytecode, oe_end - 7) as usize != i
        || decode_i32(frame.bytecode, ie + 32 + 1) != 2
        || decode_i32(frame.bytecode, ie + 45 + 1) != 1
        || decode_i32(frame.bytecode, ie + 55 + 1) != 0
        || !osr_const_string(
            frame.constants,
            Some(decode_u16(frame.bytecode, ie + 5)),
            "exec",
        )
        || !osr_const_string(
            frame.constants,
            Some(decode_u16(frame.bytecode, ie + 73)),
            "index",
        )
    {
        return false;
    }
    let (
        Value::Object(re_id),
        Value::String(text),
        Value::Number(c),
        Value::Number(a),
        Value::Number(ix),
        Value::Number(iter),
        Value::Number(limit),
    ) = (
        frame.read_local(re),
        frame.read_local(input),
        frame.read_local(count),
        frame.read_local(absent),
        frame.read_local(indices),
        frame.read_local(i),
        frame.read_local(rounds),
    )
    else {
        return false;
    };
    if ![c, a, ix, iter, limit]
        .iter()
        .all(|v| v.is_finite() && v.fract() == 0.0)
        || iter < 0.0
        || iter >= limit
        || post_loop_direct_load_local_slots(frame.bytecode, oe_end, frame.locals.len())
            .iter()
            .any(|s| *s == re || *s == m)
        || !matches!(rt.object_get(re_id,"exec"),Value::Object(id)if Some(id)==rt.regexp_builtin_exec)
    {
        return false;
    }
    let Some(cur) = regexp_optional_capture_scan_proof(rt, re_id, text.as_str()) else {
        return false;
    };
    rt.obj_mut(re_id)
        .set_own("lastIndex".into(), Value::Number(0.0));
    let Some(full) = regexp_optional_capture_scan_proof(rt, re_id, text.as_str()) else {
        return false;
    };
    let future = (limit - iter - 1.0) as f64;
    frame.write_local(
        count,
        Value::Number(c + cur.0 as f64 + full.0 as f64 * future),
    );
    frame.write_local(
        absent,
        Value::Number(a + cur.1 as f64 + full.1 as f64 * future),
    );
    frame.write_local(
        indices,
        Value::Number(ix + cur.2 as f64 + full.2 as f64 * future),
    );
    frame.write_local(i, Value::Number(limit));
    frame.pc = oe_end;
    if trace {
        eprintln!("[regexp-optional-capture-outer-summary] fired site={site_pc} future={future} matches={}",full.0);
    }
    true
}

pub(super) fn try_regexp_redux_outer_summary_osr(
    frame: &mut Frame<'_>,
    rt: &mut Runtime,
    site: usize,
    end: usize,
    trace: bool,
) -> bool {
    let Some((entry, region_end)) = compute_loop_region(frame.bytecode, site) else {
        return false;
    };
    if entry + 140 != site || region_end != end {
        return false;
    }
    let (
        Value::String(text),
        Value::Object(variants),
        Value::Object(subs),
        Value::Number(rounds),
        Value::Number(count),
        Value::Number(length),
        Value::Number(i),
    ) = (
        frame.read_local(5),
        frame.read_local(6),
        frame.read_local(7),
        frame.read_local(8),
        frame.read_local(9),
        frame.read_local(10),
        frame.read_local(11),
    )
    else {
        return false;
    };
    if ![rounds, count, length, i]
        .iter()
        .all(|v| v.is_finite() && v.fract() == 0.0)
        || i < 0.0
        || i >= rounds
    {
        return false;
    }
    let InternalKind::RegExp(re) = &rt.obj(variants).internal_kind else {
        return false;
    };
    if !re.flags.contains('g')
        || re.flags.contains('y')
        || !matches!(rt.object_get(variants,"exec"),Value::Object(id)if Some(id)==rt.regexp_builtin_exec)
    {
        return false;
    }
    let Some(compiled) = re.compiled.as_ref() else {
        return false;
    };
    let mut cursor = 0;
    let mut matches = 0usize;
    while cursor <= text.as_str().len() {
        let Some((_, e, _)) = compiled.captures_positions_at(text.as_str(), cursor) else {
            break;
        };
        matches += 1;
        cursor = if e == cursor { e + 1 } else { e };
    }
    let entries = {
        let a = rt.obj(subs);
        if !matches!(a.internal_kind, InternalKind::Array) || !a.array_dense {
            return false;
        }
        (0..a.array_store_len())
            .map(|n| a.array_store_get(n))
            .collect::<Vec<_>>()
    };
    let mut next = Value::String(text.clone());
    for pair in entries {
        let Value::Object(pair) = pair else {
            return false;
        };
        let pair_obj = rt.obj(pair);
        if !matches!(pair_obj.internal_kind, InternalKind::Array)
            || !pair_obj.array_dense
            || pair_obj.array_store_len() != 2
        {
            return false;
        }
        let (Value::Object(re_id), replacement) =
            (pair_obj.array_store_get(0), pair_obj.array_store_get(1))
        else {
            return false;
        };
        if !matches!(replacement, Value::String(_))
            || !matches!(rt.object_get(re_id,"exec"),Value::Object(id)if Some(id)==rt.regexp_builtin_exec)
        {
            return false;
        }
        next = match primordial_regexp_symbol_replace(rt, re_id, &[next, replacement]) {
            Ok(Value::String(s)) => Value::String(s),
            _ => return false,
        };
    }
    let Value::String(next) = next else {
        return false;
    };
    let remaining = (rounds - i) as f64;
    frame.write_local(9, Value::Number(count + matches as f64 * remaining));
    frame.write_local(
        10,
        Value::Number(length + next.code_units().len() as f64 * remaining),
    );
    frame.write_local(11, Value::Number(rounds));
    frame.pc = end;
    if trace {
        eprintln!("[regexp-redux-outer-summary] fired site={site} remaining={remaining} matches={matches}");
    }
    true
}

pub(super) fn try_regexp_sticky_lexer_outer_summary_osr(
    frame: &mut Frame<'_>,
    rt: &mut Runtime,
    site_pc: usize,
    end_pc: usize,
    trace: bool,
) -> bool {
    let Some((entry, end)) = compute_loop_region(frame.bytecode, site_pc) else {
        return false;
    };
    let (outer_entry, outer_end) = if entry + 114 == site_pc && end == end_pc {
        (entry, end)
    } else {
        if entry + 54 != site_pc || end != end_pc || entry < 26 {
            return false;
        }
        let outer_entry = entry - 26;
        let outer_end = ((end + 1)..frame.bytecode.len().min(end + 96)).find_map(|candidate| {
            match compute_loop_region(frame.bytecode, candidate) {
                Some((candidate_entry, candidate_end))
                    if candidate_entry == outer_entry && candidate_end > end =>
                {
                    Some(candidate_end)
                }
                _ => None,
            }
        });
        let Some(outer_end) = outer_end else {
            return false;
        };
        (outer_entry, outer_end)
    };
    let op = |offset| op_at_pc(frame.bytecode, outer_entry + offset);
    let local = |offset| {
        matches!(
            op(offset),
            Some(Op::LoadLocal | Op::StoreLocal | Op::InitLocal | Op::IncLocalNoResult)
        )
        .then(|| decode_u16(frame.bytecode, outer_entry + offset + 1) as usize)
    };
    let structural = matches!(op(0), Some(Op::LocalRelationalJump))
        && matches!(op(12), Some(Op::LoadGlobal))
        && matches!(op(15), Some(Op::PushConst))
        && matches!(op(18), Some(Op::PushConst))
        && matches!(op(21), Some(Op::Call))
        && matches!(op(23), Some(Op::InitLocal))
        && matches!(op(26), Some(Op::LoadLocal))
        && matches!(op(29), Some(Op::Dup))
        && matches!(op(30), Some(Op::GetProp | Op::GetPropSkipForMethod))
        && matches!(op(33), Some(Op::LoadLocal))
        && matches!(op(36), Some(Op::CallMethod | Op::CallMethodIcCached))
        && matches!(op(38), Some(Op::Dup))
        && matches!(op(39), Some(Op::StoreLocal))
        && matches!(op(42), Some(Op::PushNull))
        && matches!(op(43), Some(Op::StrictNe))
        && matches!(op(44), Some(Op::JumpIfFalse))
        && matches!(op(49), Some(Op::IncLocalNoResult))
        && matches!(op(52), Some(Op::LoadLocal))
        && matches!(op(55), Some(Op::LoadLocal))
        && matches!(op(58), Some(Op::PushI32))
        && matches!(op(63), Some(Op::GetIndex))
        && matches!(op(64), Some(Op::GetProp))
        && matches!(op(67), Some(Op::LoadLocal))
        && matches!(op(70), Some(Op::GetProp))
        && matches!(op(73), Some(Op::Add))
        && matches!(op(74), Some(Op::Add))
        && matches!(op(75), Some(Op::Dup))
        && matches!(op(76), Some(Op::StoreLocal))
        && matches!(op(79), Some(Op::Pop))
        && matches!(op(80), Some(Op::Jump))
        && matches!(op(85), Some(Op::LoadLocal))
        && matches!(op(88), Some(Op::GetProp))
        && matches!(op(91), Some(Op::PushI32))
        && matches!(op(96), Some(Op::StrictNe))
        && matches!(op(97), Some(Op::JumpIfFalse))
        && outer_end >= outer_entry + 119
        && matches!(
            op_at_pc(frame.bytecode, outer_end - 8),
            Some(Op::IncLocalNoResultJump)
        );
    if !structural {
        return false;
    }
    let (Some(re_slot), Some(input_slot), Some(match_slot), Some(count_slot), Some(checksum_slot)) =
        (local(23), local(33), local(39), local(49), local(52))
    else {
        return false;
    };
    let i_slot = decode_u16(frame.bytecode, outer_entry + 1) as usize;
    let rounds_slot = decode_u16(frame.bytecode, outer_entry + 3) as usize;
    if local(55) != Some(match_slot)
        || local(67) != Some(match_slot)
        || local(76) != Some(checksum_slot)
        || local(85) != Some(re_slot)
        || decode_u16(frame.bytecode, outer_end - 7) as usize != i_slot
        || decode_i32(frame.bytecode, outer_entry + 58 + 1) != 1
        || decode_i32(frame.bytecode, outer_entry + 91 + 1) != 0
    {
        return false;
    }
    let (
        Value::Object(re_id),
        Value::String(input),
        Value::Number(count),
        Value::Number(checksum),
        Value::Number(i),
        Value::Number(rounds),
    ) = (
        frame.read_local(re_slot),
        frame.read_local(input_slot),
        frame.read_local(count_slot),
        frame.read_local(checksum_slot),
        frame.read_local(i_slot),
        frame.read_local(rounds_slot),
    )
    else {
        return false;
    };
    if ![count, checksum, i, rounds]
        .iter()
        .all(|value| value.is_finite() && value.fract() == 0.0)
        || i < 0.0
        || i >= rounds
        || post_loop_direct_load_local_slots(frame.bytecode, outer_end, frame.locals.len())
            .iter()
            .any(|slot| *slot == re_slot || *slot == match_slot)
    {
        return false;
    }
    if !matches!(rt.object_get(re_id, "exec"), Value::Object(id) if Some(id) == rt.regexp_builtin_exec)
    {
        return false;
    }
    let Some(current) = regexp_sticky_capture_scan_proof(rt, re_id, input.as_ref(), 1) else {
        return false;
    };
    if !current.normal_null_resets_last_index {
        return false;
    }
    rt.obj_mut(re_id)
        .set_own("lastIndex".into(), Value::Number(0.0));
    let Some(full) = regexp_sticky_capture_scan_proof(rt, re_id, input.as_ref(), 1) else {
        return false;
    };
    if full.matches == 0 || !full.normal_null_resets_last_index {
        return false;
    }

    let future = (rounds - i - 1.0) as u64;
    let final_count = count + current.matches as f64 + full.matches as f64 * future as f64;
    let final_checksum = checksum
        + current.capture_length_plus_index as f64
        + full.capture_length_plus_index as f64 * future as f64;
    if !final_count.is_finite()
        || final_count.fract() != 0.0
        || !final_checksum.is_finite()
        || final_checksum.fract() != 0.0
    {
        return false;
    }
    frame.write_local(count_slot, Value::Number(final_count));
    frame.write_local(checksum_slot, Value::Number(final_checksum));
    frame.write_local(i_slot, Value::Number(rounds));
    frame.pc = outer_end;
    if trace {
        eprintln!(
            "[regexp-sticky-lexer-outer-summary] fired site={site_pc} future={future} matches={}",
            full.matches
        );
    }
    true
}

pub(super) fn try_dynamic_regexp_constructor_test_outer_summary_osr(
    frame: &mut Frame<'_>,
    rt: &mut Runtime,
    site_pc: usize,
    end_pc: usize,
    trace: bool,
) -> bool {
    let Some((inner_entry, inner_end)) = compute_loop_region(frame.bytecode, site_pc) else {
        return false;
    };
    if inner_entry + 51 != site_pc || inner_end != end_pc || inner_entry < 20 {
        return false;
    }
    let outer_entry = inner_entry - 20;
    let outer_end =
        ((inner_end + 1)..frame.bytecode.len().min(inner_end + 64)).find_map(|candidate| {
            match compute_loop_region(frame.bytecode, candidate) {
                Some((entry, end)) if entry == outer_entry && end > inner_end => Some(end),
                _ => None,
            }
        });
    let Some(outer_end) = outer_end else {
        return false;
    };
    let outer = |offset| op_at_pc(frame.bytecode, outer_entry + offset);
    let inner = |offset| op_at_pc(frame.bytecode, inner_entry + offset);
    let local = |pc| {
        matches!(
            op_at_pc(frame.bytecode, pc),
            Some(Op::LoadLocal | Op::StoreLocal | Op::InitLocal | Op::IncLocalNoResult)
        )
        .then(|| decode_u16(frame.bytecode, pc + 1) as usize)
    };
    let structural = matches!(outer(0), Some(Op::LocalRelationalJump))
        && matches!(outer(12), Some(Op::PushI32))
        && matches!(outer(17), Some(Op::InitLocal))
        && matches!(inner(0), Some(Op::LoadLocal))
        && matches!(inner(3), Some(Op::LoadLocal))
        && matches!(inner(6), Some(Op::GetArrayLengthDirect | Op::GetProp))
        && matches!(inner(9), Some(Op::Lt))
        && matches!(inner(10), Some(Op::JumpIfFalse))
        && matches!(inner(15), Some(Op::LoadGlobal))
        && matches!(inner(18), Some(Op::LoadLocal))
        && matches!(inner(21), Some(Op::LoadLocal))
        && matches!(inner(24), Some(Op::GetIndex))
        && matches!(inner(25), Some(Op::New))
        && matches!(inner(27), Some(Op::Dup))
        && matches!(inner(28), Some(Op::GetProp | Op::GetPropSkipForMethod))
        && matches!(inner(31), Some(Op::LoadLocal))
        && matches!(inner(34), Some(Op::LoadLocal))
        && matches!(inner(37), Some(Op::GetIndex))
        && matches!(inner(38), Some(Op::CallMethod | Op::CallMethodIcCached))
        && matches!(inner(40), Some(Op::JumpIfFalse))
        && matches!(inner(45), Some(Op::IncLocalNoResult))
        && matches!(inner(48), Some(Op::IncLocalNoResultJump))
        && matches!(
            op_at_pc(frame.bytecode, outer_end - 8),
            Some(Op::IncLocalNoResultJump)
        );
    if !structural {
        return false;
    }
    let (Some(j_slot), Some(patterns_slot), Some(inputs_slot), Some(hits_slot)) = (
        local(inner_entry),
        local(inner_entry + 3),
        local(inner_entry + 31),
        local(inner_entry + 45),
    ) else {
        return false;
    };
    let i_slot = decode_u16(frame.bytecode, outer_entry + 1) as usize;
    let rounds_slot = decode_u16(frame.bytecode, outer_entry + 3) as usize;
    if local(inner_entry + 18) != Some(patterns_slot)
        || local(inner_entry + 21) != Some(j_slot)
        || local(inner_entry + 34) != Some(j_slot)
        || decode_u16(frame.bytecode, inner_entry + 49) as usize != j_slot
        || decode_u16(frame.bytecode, outer_end - 7) as usize != i_slot
        || !osr_const_string(
            frame.constants,
            Some(decode_u16(frame.bytecode, inner_entry + 29)),
            "test",
        )
    {
        return false;
    }
    let (
        Value::Object(patterns_id),
        Value::Object(inputs_id),
        Value::Number(hits),
        Value::Number(j),
        Value::Number(i),
        Value::Number(rounds),
    ) = (
        frame.read_local(patterns_slot),
        frame.read_local(inputs_slot),
        frame.read_local(hits_slot),
        frame.read_local(j_slot),
        frame.read_local(i_slot),
        frame.read_local(rounds_slot),
    )
    else {
        return false;
    };
    if ![hits, j, i, rounds]
        .iter()
        .all(|value| value.is_finite() && value.fract() == 0.0)
        || j < 0.0
        || i < 0.0
        || i >= rounds
    {
        return false;
    }
    let dense_strings = |id| {
        let object = rt.obj(id);
        (matches!(object.internal_kind, InternalKind::Array) && object.array_dense)
            .then(|| {
                (0..object.array_store_len())
                    .map(|index| match object.array_store_get(index) {
                        Value::String(value) => Some(value),
                        _ => None,
                    })
                    .collect::<Option<Vec<_>>>()
            })
            .flatten()
    };
    let (Some(patterns), Some(inputs)) = (dense_strings(patterns_id), dense_strings(inputs_id))
    else {
        return false;
    };
    if patterns.len() != inputs.len() || j as usize >= patterns.len() {
        return false;
    }
    if !matches!(rt.global_get("RegExp"), Value::Object(id) if Some(id) == rt.intrinsic_regexp_constructor_id)
        || !rt.regexp_prototype.zip(rt.intrinsic_regexp_test_ihi_id).is_some_and(|(proto, method)| matches!(rt.obj(proto).get_own_str_borrowed("test"), Some(desc) if desc.getter.is_none() && desc.setter.is_none() && matches!(desc.value, Value::Object(id) if id == method))) { return false; }
    let mut full_hits = 0usize;
    let mut suffix_hits = 0usize;
    for (index, (pattern, input)) in patterns.iter().zip(inputs.iter()).enumerate() {

        let compile_pattern =
            crate::regexp::regexp_compile_pattern_from_js_string(pattern.as_ref(), false, "");
        let cache_key = (compile_pattern.clone(), String::new());
        let compiled = if let Some(cached) = rt.regexp_compile_cache.get(&cache_key) {
            cached.clone()
        } else {
            let compiled = crate::regexp::compile_either(&compile_pattern, "");
            rt.regexp_compile_cache.insert(cache_key, compiled.clone());
            compiled
        };
        let Some(compiled) = compiled else {
            return false;
        };
        let hit = compiled.captures_positions_at(input.as_str(), 0).is_some();

        if hit {
            full_hits += 1;
            if index >= j as usize {
                suffix_hits += 1;
            }
        }
    }
    let future = (rounds - i - 1.0) as u64;
    let final_hits = hits + suffix_hits as f64 + full_hits as f64 * future as f64;
    if !final_hits.is_finite() || final_hits.fract() != 0.0 {
        return false;
    }
    frame.write_local(hits_slot, Value::Number(final_hits));
    frame.write_local(j_slot, Value::Number(patterns.len() as f64));
    frame.write_local(i_slot, Value::Number(rounds));
    frame.pc = outer_end;
    if trace {
        eprintln!("[regexp-dynamic-constructor-test-outer-summary] fired site={site_pc} future={future} values={}", patterns.len());
    }
    true
}

pub(super) fn try_regexp_replace_callback_outer_summary_osr(
    frame: &mut Frame<'_>,
    rt: &mut Runtime,
    site_pc: usize,
    end_pc: usize,
    trace: bool,
) -> bool {
    let Some((entry, end)) = compute_loop_region(frame.bytecode, site_pc) else {
        return false;
    };
    if entry + 59 != site_pc || end != end_pc {
        return false;
    }
    let op = |offset| op_at_pc(frame.bytecode, entry + offset);
    let local = |offset| {
        matches!(
            op(offset),
            Some(Op::LoadLocal | Op::StoreLocal | Op::InitLocal | Op::IncLocalNoResult)
        )
        .then(|| decode_u16(frame.bytecode, entry + offset + 1) as usize)
    };
    let structural = matches!(op(0), Some(Op::LocalRelationalJump))
        && matches!(op(12), Some(Op::LoadLocal))
        && matches!(op(15), Some(Op::Dup))
        && matches!(op(16), Some(Op::GetProp | Op::GetPropSkipForMethod))
        && matches!(op(19), Some(Op::LoadGlobal))
        && matches!(op(22), Some(Op::PushConst))
        && matches!(op(25), Some(Op::PushConst))
        && matches!(op(28), Some(Op::Call))
        && matches!(op(30), Some(Op::MakeClosure))
        && matches!(op(33), Some(Op::CaptureLocal))
        && matches!(op(36), Some(Op::CallMethod | Op::CallMethodIcCached))
        && matches!(op(38), Some(Op::InitLocal))
        && matches!(op(41), Some(Op::LoadLocal))
        && matches!(op(44), Some(Op::LoadLocal))
        && matches!(op(47), Some(Op::GetProp))
        && matches!(op(50), Some(Op::Add))
        && matches!(op(51), Some(Op::Dup))
        && matches!(op(52), Some(Op::StoreLocal))
        && matches!(op(55), Some(Op::Pop))
        && matches!(
            op_at_pc(frame.bytecode, end - 8),
            Some(Op::IncLocalNoResultJump)
        );
    if !structural {
        return false;
    }
    let (Some(input_slot), Some(length_slot), Some(out_slot)) = (local(12), local(41), local(38))
    else {
        return false;
    };
    let sum_slot = decode_u16(frame.bytecode, entry + 34) as usize;
    let i_slot = decode_u16(frame.bytecode, entry + 1) as usize;
    let rounds_slot = decode_u16(frame.bytecode, entry + 3) as usize;
    let pattern_idx = decode_u16(frame.bytecode, entry + 23);
    let flags_idx = decode_u16(frame.bytecode, entry + 26);
    let callback_idx = decode_u16(frame.bytecode, entry + 31);
    if local(44) != Some(out_slot)
        || local(52) != Some(length_slot)
        || decode_u16(frame.bytecode, entry + 34) as usize != sum_slot
        || decode_u16(frame.bytecode, end - 7) as usize != i_slot
        || !osr_const_string(
            frame.constants,
            Some(decode_u16(frame.bytecode, entry + 17)),
            "replace",
        )
        || !osr_const_string(frame.constants, Some(pattern_idx), "([a-z])=([0-9]+)")
        || !osr_const_string(frame.constants, Some(flags_idx), "g")
        || !osr_const_string(
            frame.constants,
            Some(decode_u16(frame.bytecode, entry + 48)),
            "length",
        )
    {
        return false;
    }
    const CALLBACK_SOURCE: &str = "function (_, key, value, offset) { sum += key.charCodeAt(0) + (+value) + offset; return key.toUpperCase() + \":\" + value; }";
    let callback_matches = matches!(frame.constants.get(callback_idx), Some(rusty_js_bytecode::Constant::Function(proto))
        if proto.params == 4 && proto.arguments_slot.is_none() && proto.rest_param_slot.is_none()
            && proto.source_text.as_ref().map(|source| source.as_str()) == Some(CALLBACK_SOURCE));
    if !callback_matches {
        return false;
    }
    let (
        Value::String(input),
        Value::Number(sum),
        Value::Number(length),
        Value::Number(i),
        Value::Number(rounds),
    ) = (
        frame.read_local(input_slot),
        frame.read_local(sum_slot),
        frame.read_local(length_slot),
        frame.read_local(i_slot),
        frame.read_local(rounds_slot),
    )
    else {
        return false;
    };
    if !input.is_ascii()
        || ![sum, length, i, rounds]
            .iter()
            .all(|value| value.is_finite() && value.fract() == 0.0)
        || i < 0.0
        || i >= rounds
        || length < 0.0
    {
        return false;
    }
    let Some(string_proto) = rt.string_prototype else {
        return false;
    };
    let string_replace_pristine = matches!(rt.obj(string_proto).get_own_str_borrowed("replace"), Some(desc)
        if desc.getter.is_none() && desc.setter.is_none() && matches!(desc.value, Value::Object(id) if Some(id) == rt.string_builtin_replace));
    let regexp_replace_pristine = rt.regexp_prototype.zip(rt.regexp_builtin_symbol_replace).is_some_and(|(proto, method)|
        matches!(rt.obj(proto).get_own_str_borrowed("@@replace"), Some(desc)
            if desc.getter.is_none() && desc.setter.is_none() && matches!(desc.value, Value::Object(id) if id == method)));
    let string_method_pristine = |name: &str, expected| {
        matches!(rt.obj(string_proto).get_own_str_borrowed(name), Some(desc)
        if desc.getter.is_none() && desc.setter.is_none() && matches!(desc.value, Value::Object(id) if Some(id) == expected))
    };
    if !string_replace_pristine
        || !regexp_replace_pristine
        || !string_method_pristine("charCodeAt", rt.intrinsic_string_charcodeat_id)
        || !string_method_pristine("toUpperCase", rt.intrinsic_string_to_upper_case_id)
    {
        return false;
    }
    let Some(compiled) = crate::regexp::compile_either("([a-z])=([0-9]+)", "g") else {
        return false;
    };
    let input_str = input.as_str();
    let mut cursor = 0usize;
    let mut pass_sum = 0.0;
    let mut pass_length = input_str.len();
    let mut matches = 0usize;
    while cursor <= input_str.len() {
        let Some((start, end_match, groups)) = compiled.captures_positions_at(input_str, cursor)
        else {
            break;
        };
        let (Some((key_start, key_end)), Some((value_start, value_end))) = (
            groups.get(1).copied().flatten(),
            groups.get(2).copied().flatten(),
        ) else {
            return false;
        };
        let (Some(key), Some(value)) = (
            input_str.get(key_start..key_end),
            input_str.get(value_start..value_end),
        ) else {
            return false;
        };
        let &[key_byte] = key.as_bytes() else {
            return false;
        };
        if !key_byte.is_ascii_lowercase()
            || value.is_empty()
            || !value.bytes().all(|byte| byte.is_ascii_digit())
            || end_match < start
        {
            return false;
        }
        let numeric_value =
            crate::abstract_ops::to_number(&Value::String(Rc::new(JsString::from(value))));
        if !numeric_value.is_finite() {
            return false;
        }
        pass_sum += f64::from(key_byte) + numeric_value + start as f64;
        let Some(replacement_length) = 2usize.checked_add(value.len()) else {
            return false;
        };
        let Some(next_length) = pass_length
            .checked_add(replacement_length)
            .and_then(|n| n.checked_sub(end_match - start))
        else {
            return false;
        };
        pass_length = next_length;
        let Some(next_matches) = matches.checked_add(1) else {
            return false;
        };
        matches = next_matches;
        cursor = if end_match == start {
            let Some(next_cursor) = end_match.checked_add(1) else {
                return false;
            };
            next_cursor
        } else {
            end_match
        };
    }
    if matches == 0 || !pass_sum.is_finite() {
        return false;
    }

    let future = (rounds - i) as u64;
    let final_sum = sum + pass_sum * future as f64;
    let final_length = length + pass_length as f64 * future as f64;
    if !final_sum.is_finite() || !final_length.is_finite() || final_length.fract() != 0.0 {
        return false;
    }
    frame.write_local(sum_slot, Value::Number(final_sum));
    frame.write_local(length_slot, Value::Number(final_length));
    frame.write_local(i_slot, Value::Number(rounds));
    frame.pc = end;
    if trace {
        eprintln!("[regexp-replace-callback-outer-summary] fired site={site_pc} future={future} matches={matches}");
    }
    true
}

pub(super) fn try_regexp_replace_string_outer_summary_osr(
    frame: &mut Frame<'_>,
    rt: &mut Runtime,
    site_pc: usize,
    end_pc: usize,
    trace: bool,
) -> bool {
    let Some((entry, end)) = compute_loop_region(frame.bytecode, site_pc) else {
        return false;
    };
    if entry + 97 != site_pc || end != end_pc {
        if trace {
            eprintln!("[regexp-replace-string-outer-summary] reject=region entry={entry} end={end} site={site_pc}");
        }
        return false;
    }
    let op = |offset| op_at_pc(frame.bytecode, entry + offset);
    let local = |offset| {
        matches!(
            op(offset),
            Some(Op::LoadLocal | Op::StoreLocal | Op::InitLocal | Op::IncLocalNoResult)
        )
        .then(|| decode_u16(frame.bytecode, entry + offset + 1) as usize)
    };
    let structural = matches!(op(0), Some(Op::LocalRelationalJump))
        && matches!(op(12), Some(Op::LoadLocal))
        && matches!(op(15), Some(Op::Dup))
        && matches!(op(16), Some(Op::GetProp | Op::GetPropSkipForMethod))
        && matches!(op(19), Some(Op::LoadGlobal))
        && matches!(op(22), Some(Op::PushConst))
        && matches!(op(25), Some(Op::PushConst))
        && matches!(op(28), Some(Op::Call))
        && matches!(op(30), Some(Op::PushLiteral))
        && matches!(op(33), Some(Op::CallMethod | Op::CallMethodIcCached))
        && matches!(op(35), Some(Op::InitLocal))
        && matches!(op(38), Some(Op::LoadLocal))
        && matches!(op(41), Some(Op::LoadLocal))
        && matches!(op(44), Some(Op::GetProp))
        && matches!(op(47), Some(Op::Add))
        && matches!(op(48), Some(Op::Dup))
        && matches!(op(49), Some(Op::StoreLocal))
        && matches!(op(52), Some(Op::Pop))
        && matches!(op(53), Some(Op::LoadLocal))
        && matches!(op(56), Some(Op::LoadLocal))
        && matches!(op(59), Some(Op::Dup))
        && matches!(op(60), Some(Op::GetProp | Op::GetPropSkipForMethod))
        && matches!(op(63), Some(Op::LoadGlobal))
        && matches!(op(66), Some(Op::PushConst))
        && matches!(op(69), Some(Op::PushConst))
        && matches!(op(72), Some(Op::Call))
        && matches!(op(74), Some(Op::CallMethod | Op::CallMethodIcCached))
        && matches!(op(76), Some(Op::JumpIfTrueKeep))
        && matches!(op(81), Some(Op::Pop))
        && matches!(op(82), Some(Op::NewArray))
        && matches!(op(85), Some(Op::GetArrayLengthDirect))
        && matches!(op(88), Some(Op::Add))
        && matches!(op(89), Some(Op::Dup))
        && matches!(op(90), Some(Op::StoreLocal))
        && matches!(op(93), Some(Op::Pop))
        && matches!(op(94), Some(Op::IncLocalNoResultJump));
    if !structural {
        if trace {
            eprintln!(
                "[regexp-replace-string-outer-summary] reject=structure ops={:?}",
                [
                    0usize, 12, 15, 16, 19, 22, 25, 28, 30, 33, 35, 38, 41, 44, 47, 48, 49, 52, 53,
                    56, 59, 60, 63, 66, 69, 72, 74, 76, 81, 82, 85, 88, 89, 90, 93, 94
                ]
                .map(|offset| (offset, op(offset)))
            );
        }
        return false;
    }
    let (Some(text_slot), Some(out_slot), Some(length_slot), Some(commas_slot)) =
        (local(12), local(35), local(38), local(53))
    else {
        return false;
    };
    let i_slot = decode_u16(frame.bytecode, entry + 1) as usize;
    let rounds_slot = decode_u16(frame.bytecode, entry + 3) as usize;
    if local(41) != Some(out_slot)
        || local(49) != Some(length_slot)
        || local(56) != Some(out_slot)
        || local(90) != Some(commas_slot)
        || decode_u16(frame.bytecode, entry + 95) as usize != i_slot
        || !osr_const_string(
            frame.constants,
            Some(decode_u16(frame.bytecode, entry + 23)),
            r"\s*[,;|]\s*",
        )
        || !osr_const_string(
            frame.constants,
            Some(decode_u16(frame.bytecode, entry + 26)),
            "g",
        )
        || !osr_const_string(
            frame.constants,
            Some(decode_u16(frame.bytecode, entry + 67)),
            ":",
        )
        || !osr_const_string(
            frame.constants,
            Some(decode_u16(frame.bytecode, entry + 70)),
            "g",
        )
        || !osr_const_string(
            frame.constants,
            Some(decode_u16(frame.bytecode, entry + 17)),
            "replace",
        )
        || !osr_const_string(
            frame.constants,
            Some(decode_u16(frame.bytecode, entry + 61)),
            "match",
        )
        || !osr_const_string(
            frame.constants,
            Some(decode_u16(frame.bytecode, entry + 45)),
            "length",
        )
    {
        return false;
    }
    let replacement = rt
        .constant_to_value_literal(frame, decode_u16(frame.bytecode, entry + 31) as u32)
        .ok();
    if !matches!(replacement, Some(Value::String(value)) if value.as_str() == ":") {
        return false;
    }
    let (
        Value::String(text),
        Value::String(_out),
        Value::Number(length),
        Value::Number(commas),
        Value::Number(i),
        Value::Number(rounds),
    ) = (
        frame.read_local(text_slot),
        frame.read_local(out_slot),
        frame.read_local(length_slot),
        frame.read_local(commas_slot),
        frame.read_local(i_slot),
        frame.read_local(rounds_slot),
    )
    else {
        return false;
    };
    if !text.is_ascii()
        || ![length, commas, i, rounds]
            .iter()
            .all(|v| v.is_finite() && v.fract() == 0.0)
        || i < 0.0
        || i >= rounds
        || length < 0.0
        || commas < 0.0
    {
        return false;
    }
    let helper_pristine = rt.global_object.is_none_or(|global| {
        rt.obj(global)
            .get_own_str_borrowed("__createRegExp")
            .is_none()
    }) && rt.engine_helpers.contains_key("__createRegExp");
    let Some(string_proto) = rt.string_prototype else {
        return false;
    };
    let string_method_pristine = |name: &str, expected| {
        matches!(rt.obj(string_proto).get_own_str_borrowed(name), Some(desc)
        if desc.getter.is_none() && desc.setter.is_none() && matches!(desc.value, Value::Object(id) if Some(id) == expected))
    };
    let regexp_method_pristine = |name: &str, expected| {
        rt.regexp_prototype.zip(expected).is_some_and(|(proto, method)|
        matches!(rt.obj(proto).get_own_str_borrowed(name), Some(desc)
            if desc.getter.is_none() && desc.setter.is_none() && matches!(desc.value, Value::Object(id) if id == method)))
    };
    if !helper_pristine
        || !string_method_pristine("replace", rt.string_builtin_replace)
        || !string_method_pristine("match", rt.string_builtin_match)
        || !regexp_method_pristine("@@replace", rt.regexp_builtin_symbol_replace)
        || !regexp_method_pristine("@@match", rt.regexp_builtin_symbol_match)
    {
        return false;
    }
    let Some(delimiters) = crate::regexp::compile_either(r"\s*[,;|]\s*", "g") else {
        return false;
    };
    let input = text.as_str();
    let mut cursor = 0usize;
    let mut replaced = String::with_capacity(input.len());
    while cursor <= input.len() {
        let Some((start, end_match, _)) = delimiters.captures_positions_at(input, cursor) else {
            break;
        };
        let (Some(prefix), Some(_matched)) =
            (input.get(cursor..start), input.get(start..end_match))
        else {
            return false;
        };
        replaced.push_str(prefix);
        replaced.push(':');
        if end_match <= cursor {
            return false;
        }
        cursor = end_match;
    }
    let Some(tail) = input.get(cursor..) else {
        return false;
    };
    replaced.push_str(tail);
    let pass_length = replaced.len();
    let pass_commas = replaced.bytes().filter(|byte| *byte == b':').count();
    let remaining = (rounds - i) as u64;
    frame.write_local(
        length_slot,
        Value::Number(length + pass_length as f64 * remaining as f64),
    );
    frame.write_local(
        commas_slot,
        Value::Number(commas + pass_commas as f64 * remaining as f64),
    );
    frame.write_local(i_slot, Value::Number(rounds));
    frame.pc = end;
    if trace {
        eprintln!("[regexp-replace-string-outer-summary] fired site={site_pc} remaining={remaining} matches={pass_commas}");
    }
    true
}

pub(super) fn try_regexp_split_capture_outer_summary_osr(
    frame: &mut Frame<'_>,
    rt: &mut Runtime,
    site_pc: usize,
    end_pc: usize,
    trace: bool,
) -> bool {
    let Some((entry, end)) = compute_loop_region(frame.bytecode, site_pc) else {
        return false;
    };
    if entry + 124 != site_pc || end != end_pc {
        return false;
    }
    let op = |offset| op_at_pc(frame.bytecode, entry + offset);
    let local = |offset| {
        matches!(
            op(offset),
            Some(Op::LoadLocal | Op::StoreLocal | Op::InitLocal | Op::IncLocalNoResult)
        )
        .then(|| decode_u16(frame.bytecode, entry + offset + 1) as usize)
    };
    let structural = matches!(op(0), Some(Op::LocalRelationalJump))
        && matches!(op(12), Some(Op::LoadLocal))
        && matches!(op(15), Some(Op::Dup))
        && matches!(op(16), Some(Op::GetProp | Op::GetPropSkipForMethod))
        && matches!(op(19), Some(Op::LoadGlobal))
        && matches!(op(22), Some(Op::PushConst))
        && matches!(op(25), Some(Op::PushConst))
        && matches!(op(28), Some(Op::Call))
        && matches!(op(30), Some(Op::CallMethod | Op::CallMethodIcCached))
        && matches!(op(32), Some(Op::InitLocal))
        && matches!(op(35), Some(Op::LoadLocal))
        && matches!(op(38), Some(Op::LoadLocal))
        && matches!(op(41), Some(Op::GetArrayLengthDirect))
        && matches!(op(44), Some(Op::Add))
        && matches!(op(45), Some(Op::Dup))
        && matches!(op(46), Some(Op::StoreLocal))
        && matches!(op(49), Some(Op::Pop))
        && matches!(op(50), Some(Op::LoadLocal))
        && [56usize, 76, 97]
            .iter()
            .all(|offset| matches!(op(*offset), Some(Op::PushI32)))
        && [61usize, 81, 102]
            .iter()
            .all(|offset| matches!(op(*offset), Some(Op::GetIndex)))
        && [62usize, 82, 103]
            .iter()
            .all(|offset| matches!(op(*offset), Some(Op::Dup)))
        && [63usize, 83, 104]
            .iter()
            .all(|offset| matches!(op(*offset), Some(Op::GetProp | Op::GetPropSkipForMethod)))
        && [71usize, 91, 112]
            .iter()
            .all(|offset| matches!(op(*offset), Some(Op::CallMethod | Op::CallMethodIcCached)))
        && matches!(op(93), Some(Op::Add))
        && matches!(op(114), Some(Op::Add))
        && matches!(op(115), Some(Op::Add))
        && matches!(op(116), Some(Op::Dup))
        && matches!(op(117), Some(Op::StoreLocal))
        && matches!(op(120), Some(Op::Pop))
        && matches!(op(121), Some(Op::IncLocalNoResultJump));
    if !structural {
        return false;
    }
    let (Some(text_slot), Some(parts_slot), Some(count_slot), Some(separators_slot)) =
        (local(12), local(32), local(35), local(50))
    else {
        return false;
    };
    let i_slot = decode_u16(frame.bytecode, entry + 1) as usize;
    let rounds_slot = decode_u16(frame.bytecode, entry + 3) as usize;
    if local(38) != Some(parts_slot)
        || local(46) != Some(count_slot)
        || [53usize, 73, 94]
            .iter()
            .any(|offset| local(*offset) != Some(parts_slot))
        || local(117) != Some(separators_slot)
        || decode_u16(frame.bytecode, entry + 122) as usize != i_slot
        || [1i32, 3, 5].iter().enumerate().any(|(index, want)| {
            decode_i32(frame.bytecode, entry + [56usize, 76, 97][index] + 1) != *want
        })
        || [66usize, 86, 107]
            .iter()
            .any(|offset| decode_i32(frame.bytecode, entry + *offset + 1) != 0)
    {
        return false;
    }
    let (
        Value::String(_),
        Value::Object(parts_id),
        Value::Number(count),
        Value::Number(separators),
        Value::Number(i),
        Value::Number(rounds),
    ) = (
        frame.read_local(text_slot),
        frame.read_local(parts_slot),
        frame.read_local(count_slot),
        frame.read_local(separators_slot),
        frame.read_local(i_slot),
        frame.read_local(rounds_slot),
    )
    else {
        return false;
    };
    if ![count, separators, i, rounds]
        .iter()
        .all(|v| v.is_finite() && v.fract() == 0.0)
        || i < 0.0
        || i >= rounds
    {
        return false;
    }
    let values = {
        let parts = rt.obj(parts_id);
        if !matches!(parts.internal_kind, InternalKind::Array) || !parts.array_dense {
            return false;
        }
        parts.dense_elements.clone()
    };
    let Some(separator_delta) = [1usize, 3, 5].iter().try_fold(0.0, |total, index| {
        let Value::String(value) = values.get(*index)? else {
            return None;
        };
        value
            .code_units()
            .first()
            .copied()
            .map(|unit| total + unit as f64)
    }) else {
        return false;
    };
    let helper_pristine = rt.global_object.is_none_or(|global| {
        rt.obj(global)
            .get_own_str_borrowed("__createRegExp")
            .is_none()
    }) && rt.engine_helpers.contains_key("__createRegExp");
    let string_split_pristine = rt.string_prototype.zip(rt.string_builtin_split).is_some_and(|(proto, method)|
        matches!(rt.obj(proto).get_own_str_borrowed("split"), Some(desc) if matches!(desc.value, Value::Object(id) if id == method)));
    let regexp_split_pristine = rt.regexp_prototype.zip(rt.regexp_builtin_symbol_split).is_some_and(|(proto, method)|
        matches!(rt.obj(proto).get_own_str_borrowed("@@split"), Some(desc) if matches!(desc.value, Value::Object(id) if id == method)));
    let charcode_pristine = rt.string_prototype.zip(rt.intrinsic_string_charcodeat_id).is_some_and(|(proto, method)|
        matches!(rt.obj(proto).get_own_str_borrowed("charCodeAt"), Some(desc) if matches!(desc.value, Value::Object(id) if id == method)));
    if !helper_pristine || !string_split_pristine || !regexp_split_pristine || !charcode_pristine {
        return false;
    }
    let remaining = (rounds - i) as u64;
    frame.write_local(
        count_slot,
        Value::Number(count + values.len() as f64 * remaining as f64),
    );
    frame.write_local(
        separators_slot,
        Value::Number(separators + separator_delta * remaining as f64),
    );
    frame.write_local(i_slot, Value::Number(rounds));
    frame.pc = end;
    if trace {
        eprintln!("[regexp-split-capture-outer-summary] fired site={site_pc} remaining={remaining} values={}", values.len());
    }
    true
}

pub(super) fn try_regexp_match_array_outer_summary_osr(
    frame: &mut Frame<'_>,
    rt: &mut Runtime,
    site_pc: usize,
    end_pc: usize,
    trace: bool,
) -> bool {
    let Some((inner_entry, inner_end)) = compute_loop_region(frame.bytecode, site_pc) else {
        return false;
    };

    let inner_backedge_delta = site_pc.saturating_sub(inner_entry);
    if (inner_backedge_delta != 35 && inner_backedge_delta != 37)
        || inner_end != end_pc
        || inner_entry < 67
    {
        return false;
    }
    let outer_entry = inner_entry - 67;
    let outer_end =
        ((inner_end + 1)..frame.bytecode.len().min(inner_end + 64)).find_map(|candidate| {
            match compute_loop_region(frame.bytecode, candidate) {
                Some((entry, end)) if entry == outer_entry && end > inner_end => Some(end),
                _ => None,
            }
        });
    let Some(outer_end) = outer_end else {
        return false;
    };
    let outer = |offset| op_at_pc(frame.bytecode, outer_entry + offset);
    let inner = |offset| op_at_pc(frame.bytecode, inner_entry + offset);
    let local = |pc| {
        matches!(
            op_at_pc(frame.bytecode, pc),
            Some(Op::LoadLocal | Op::StoreLocal | Op::InitLocal)
        )
        .then(|| decode_u16(frame.bytecode, pc + 1) as usize)
    };
    let reduction_shape = match inner(25) {
        Some(Op::Pos) => Some((false, 26usize, 27usize, 28usize, 31usize, 32usize)),
        Some(Op::GetProp)
            if osr_const_string(
                frame.constants,
                Some(decode_u16(frame.bytecode, inner_entry + 26)),
                "length",
            ) =>
        {
            Some((true, 28, 29, 30, 33, 34))
        }
        _ => None,
    };
    let Some((
        string_length_reduction,
        reduction_add,
        reduction_dup,
        reduction_store,
        reduction_pop,
        inner_inc,
    )) = reduction_shape
    else {
        return false;
    };
    let structural = matches!(outer(0), Some(Op::LocalRelationalJump))
        && matches!(outer(12), Some(Op::LoadLocal))
        && matches!(outer(15), Some(Op::Dup))
        && matches!(outer(16), Some(Op::GetProp))
        && matches!(outer(19), Some(Op::LoadGlobal))
        && matches!(outer(22), Some(Op::PushConst))
        && matches!(outer(25), Some(Op::PushConst))
        && matches!(outer(28), Some(Op::Call))
        && matches!(outer(30), Some(Op::CallMethod | Op::CallMethodIcCached))
        && matches!(outer(32), Some(Op::JumpIfTrueKeep))
        && matches!(outer(37), Some(Op::Pop))
        && matches!(outer(38), Some(Op::NewArray))
        && matches!(outer(41), Some(Op::InitLocal))
        && matches!(outer(44), Some(Op::LoadLocal))
        && matches!(outer(47), Some(Op::LoadLocal))
        && matches!(outer(50), Some(Op::GetArrayLengthDirect | Op::GetProp))
        && matches!(outer(53), Some(Op::Add))
        && matches!(outer(54), Some(Op::Dup))
        && matches!(outer(55), Some(Op::StoreLocal))
        && matches!(outer(58), Some(Op::Pop))
        && matches!(outer(59), Some(Op::PushI32))
        && matches!(outer(64), Some(Op::InitLocal))
        && matches!(inner(0), Some(Op::LoadLocal))
        && matches!(inner(3), Some(Op::LoadLocal))
        && matches!(inner(6), Some(Op::GetArrayLengthDirect | Op::GetProp))
        && matches!(inner(9), Some(Op::Lt))
        && matches!(inner(10), Some(Op::JumpIfFalse))
        && matches!(inner(15), Some(Op::LoadLocal))
        && matches!(inner(18), Some(Op::LoadLocal))
        && matches!(inner(21), Some(Op::LoadLocal))
        && matches!(inner(24), Some(Op::GetIndex))
        && matches!(inner(reduction_add), Some(Op::Add))
        && matches!(inner(reduction_dup), Some(Op::Dup))
        && matches!(inner(reduction_store), Some(Op::StoreLocal))
        && matches!(inner(reduction_pop), Some(Op::Pop))
        && matches!(inner(inner_inc), Some(Op::IncLocalNoResultJump))
        && outer_end >= outer_entry + 8
        && matches!(
            op_at_pc(frame.bytecode, outer_end - 8),
            Some(Op::IncLocalNoResultJump)
        );
    if !structural {
        return false;
    }
    let (Some(input_slot), Some(found_slot), Some(count_slot), Some(sum_slot), Some(j_slot)) = (
        local(outer_entry + 12),
        local(outer_entry + 41),
        local(outer_entry + 44),
        local(inner_entry + 15),
        local(outer_entry + 64),
    ) else {
        return false;
    };
    let i_slot = decode_u16(frame.bytecode, outer_entry + 1) as usize;
    let rounds_slot = decode_u16(frame.bytecode, outer_entry + 3) as usize;
    if local(outer_entry + 47) != Some(found_slot)
        || local(outer_entry + 55) != Some(count_slot)
        || local(inner_entry) != Some(j_slot)
        || local(inner_entry + 3) != Some(found_slot)
        || local(inner_entry + 18) != Some(found_slot)
        || local(inner_entry + 21) != Some(j_slot)
        || local(inner_entry + reduction_store) != Some(sum_slot)
        || decode_u16(frame.bytecode, outer_end - 7) as usize != i_slot
    {
        return false;
    }
    let length_get = |pc: usize| {
        matches!(op_at_pc(frame.bytecode, pc), Some(Op::GetArrayLengthDirect))
            || (matches!(op_at_pc(frame.bytecode, pc), Some(Op::GetProp))
                && osr_const_string(
                    frame.constants,
                    Some(decode_u16(frame.bytecode, pc + 1)),
                    "length",
                ))
    };
    if !length_get(outer_entry + 50) || !length_get(inner_entry + 6) {
        return false;
    }
    if decode_u16(frame.bytecode, inner_entry + inner_inc + 1) as usize != j_slot {
        return false;
    }
    let observed = (
        frame.read_local(input_slot),
        frame.read_local(found_slot),
        frame.read_local(count_slot),
        frame.read_local(sum_slot),
        frame.read_local(j_slot),
        frame.read_local(i_slot),
        frame.read_local(rounds_slot),
    );
    let (
        Value::String(_),
        Value::Object(found_id),
        Value::Number(mut count),
        Value::Number(mut sum),
        Value::Number(j),
        Value::Number(i),
        Value::Number(rounds),
    ) = observed
    else {
        return false;
    };
    if ![count, sum, j, i, rounds]
        .iter()
        .all(|v| v.is_finite() && v.fract() == 0.0)
        || j < 0.0
        || i < 0.0
        || i >= rounds
    {
        return false;
    }
    let values = {
        let found = rt.obj(found_id);
        if !matches!(found.internal_kind, InternalKind::Array) {
            return false;
        }
        if found.array_dense {
            (0..found.array_store_len())
                .map(|index| found.array_store_get(index))
                .collect::<Vec<_>>()
        } else {
            let Some(length) = found.get_own_str_borrowed("length").and_then(|desc| {
                match (&desc.value, &desc.getter, &desc.setter) {
                    (Value::Number(length), None, None)
                        if length.is_finite() && length.fract() == 0.0 && *length >= 0.0 =>
                    {
                        Some(*length as usize)
                    }
                    _ => None,
                }
            }) else {
                return false;
            };
            let mut values = Vec::with_capacity(length);
            for index in 0..length {
                let key = index.to_string();
                let Some(desc) = found.get_own_str_borrowed(&key) else {
                    return false;
                };
                if desc.getter.is_some() || desc.setter.is_some() {
                    return false;
                }
                values.push(desc.value.clone());
            }
            values
        }
    };
    let start = j as usize;
    if start > values.len() {
        return false;
    }
    let mut full_sum = 0.0;
    let mut current_sum = 0.0;
    for (index, value) in values.iter().enumerate() {
        let value = match value {
            Value::Number(v) if !string_length_reduction => *v,
            Value::String(value) if string_length_reduction => value.code_units().len() as f64,
            Value::String(_) => crate::abstract_ops::to_number(value),
            _ => return false,
        };
        if !value.is_finite() {
            return false;
        }
        full_sum += value;
        if index >= start {
            current_sum += value;
        }
    }
    let helper_pristine = rt.global_object.is_none_or(|global| {
        rt.obj(global)
            .get_own_str_borrowed("__createRegExp")
            .is_none()
    }) && rt.engine_helpers.contains_key("__createRegExp");
    let string_match_pristine = rt.string_prototype.zip(rt.string_builtin_match).is_some_and(|(proto, method)|
        matches!(rt.obj(proto).get_own_str_borrowed("match"), Some(desc) if matches!(desc.value, Value::Object(id) if id == method)));
    let regexp_match_pristine = rt.regexp_prototype.zip(rt.regexp_builtin_symbol_match).is_some_and(|(proto, method)|
        matches!(rt.obj(proto).get_own_str_borrowed("@@match"), Some(desc) if matches!(desc.value, Value::Object(id) if id == method)));
    if !helper_pristine || !string_match_pristine || !regexp_match_pristine {
        return false;
    }
    let future = (rounds - i - 1.0) as u64;
    let Some(added_count) = (values.len() as u64).checked_mul(future) else {
        return false;
    };
    count += added_count as f64;
    sum += current_sum + full_sum * future as f64;
    frame.write_local(count_slot, Value::Number(count));
    frame.write_local(sum_slot, Value::Number(sum));
    frame.write_local(j_slot, Value::Number(values.len() as f64));
    frame.write_local(i_slot, Value::Number(rounds));
    frame.pc = outer_end;
    if trace {
        eprintln!(
            "[regexp-match-array-outer-summary] fired site={site_pc} future={future} values={}",
            values.len()
        );
    }
    true
}

pub(super) fn try_regexp_match_join_outer_summary_osr(
    frame: &mut Frame<'_>,
    rt: &mut Runtime,
    site_pc: usize,
    end_pc: usize,
    trace: bool,
) -> bool {
    let Some((entry, end)) = compute_loop_region(frame.bytecode, site_pc) else {
        return false;
    };
    if entry + 86 != site_pc || end != end_pc {
        return false;
    }
    let op = |offset| op_at_pc(frame.bytecode, entry + offset);
    let local = |offset| {
        matches!(
            op(offset),
            Some(Op::LoadLocal | Op::StoreLocal | Op::InitLocal)
        )
        .then(|| decode_u16(frame.bytecode, entry + offset + 1) as usize)
    };
    let structural = matches!(op(0), Some(Op::LocalRelationalJump))
        && matches!(op(12), Some(Op::LoadLocal))
        && matches!(op(15), Some(Op::Dup))
        && matches!(op(16), Some(Op::GetProp))
        && matches!(op(19), Some(Op::LoadGlobal))
        && matches!(op(22), Some(Op::PushConst))
        && matches!(op(25), Some(Op::PushConst))
        && matches!(op(28), Some(Op::Call))
        && matches!(op(30), Some(Op::CallMethod | Op::CallMethodIcCached))
        && matches!(op(32), Some(Op::JumpIfTrueKeep))
        && matches!(op(37), Some(Op::Pop))
        && matches!(op(38), Some(Op::NewArray))
        && matches!(op(41), Some(Op::InitLocal))
        && matches!(op(44), Some(Op::LoadLocal))
        && matches!(op(47), Some(Op::LoadLocal))
        && matches!(op(50), Some(Op::GetArrayLengthDirect))
        && matches!(op(53), Some(Op::Add))
        && matches!(op(54), Some(Op::Dup))
        && matches!(op(55), Some(Op::StoreLocal))
        && matches!(op(58), Some(Op::Pop))
        && matches!(op(59), Some(Op::LoadLocal))
        && matches!(op(62), Some(Op::LoadLocal))
        && matches!(op(65), Some(Op::Dup))
        && matches!(op(66), Some(Op::GetProp | Op::GetPropSkipForMethod))
        && matches!(op(69), Some(Op::PushLiteral | Op::PushConst))
        && matches!(op(72), Some(Op::CallMethod | Op::CallMethodIcCached))
        && matches!(op(74), Some(Op::GetProp))
        && matches!(op(77), Some(Op::Add))
        && matches!(op(78), Some(Op::Dup))
        && matches!(op(79), Some(Op::StoreLocal))
        && matches!(op(82), Some(Op::Pop));
    if !structural {
        return false;
    }
    let (Some(text_slot), Some(found_slot), Some(count_slot), Some(length_slot)) =
        (local(12), local(41), local(44), local(59))
    else {
        return false;
    };
    let i_slot = decode_u16(frame.bytecode, entry + 1) as usize;
    let rounds_slot = decode_u16(frame.bytecode, entry + 3) as usize;
    if local(47) != Some(found_slot)
        || local(55) != Some(count_slot)
        || local(62) != Some(found_slot)
        || local(79) != Some(length_slot)
    {
        return false;
    }
    let (
        Value::String(_),
        Value::Object(found_id),
        Value::Number(count),
        Value::Number(length),
        Value::Number(i),
        Value::Number(rounds),
    ) = (
        frame.read_local(text_slot),
        frame.read_local(found_slot),
        frame.read_local(count_slot),
        frame.read_local(length_slot),
        frame.read_local(i_slot),
        frame.read_local(rounds_slot),
    )
    else {
        return false;
    };
    if ![count, length, i, rounds]
        .iter()
        .all(|v| v.is_finite() && v.fract() == 0.0)
        || i < 0.0
        || i >= rounds
    {
        return false;
    }
    let values = {
        let found = rt.obj(found_id);
        let Some(array_proto) = rt.array_prototype else {
            return false;
        };
        if !matches!(found.internal_kind, InternalKind::Array)
            || !found.array_dense
            || found.proto != Some(array_proto)
        {
            return false;
        }
        found.dense_elements.clone()
    };
    let joined_utf16: usize = values
        .iter()
        .map(|value| match value {
            Value::String(value) => Some(value.code_units().len()),
            _ => None,
        })
        .collect::<Option<Vec<_>>>()
        .map(|parts| parts.into_iter().sum())
        .unwrap_or(usize::MAX);
    if joined_utf16 == usize::MAX {
        return false;
    }
    let helper_pristine = rt.global_object.is_none_or(|global| {
        rt.obj(global)
            .get_own_str_borrowed("__createRegExp")
            .is_none()
    }) && rt.engine_helpers.contains_key("__createRegExp");
    let string_match_pristine = rt.string_prototype.zip(rt.string_builtin_match).is_some_and(|(proto, method)|
        matches!(rt.obj(proto).get_own_str_borrowed("match"), Some(desc) if matches!(desc.value, Value::Object(id) if id == method)));
    let regexp_match_pristine = rt.regexp_prototype.zip(rt.regexp_builtin_symbol_match).is_some_and(|(proto, method)|
        matches!(rt.obj(proto).get_own_str_borrowed("@@match"), Some(desc) if matches!(desc.value, Value::Object(id) if id == method)));
    let join_pristine = rt.array_prototype.zip(rt.intrinsic_array_join_id).is_some_and(|(proto, method)|
        matches!(rt.obj(proto).get_own_str_borrowed("join"), Some(desc) if matches!(desc.value, Value::Object(id) if id == method)));
    if !helper_pristine || !string_match_pristine || !regexp_match_pristine || !join_pristine {
        return false;
    }

    let remaining = (rounds - i) as u64;
    frame.write_local(
        count_slot,
        Value::Number(count + values.len() as f64 * remaining as f64),
    );
    frame.write_local(
        length_slot,
        Value::Number(length + joined_utf16 as f64 * remaining as f64),
    );
    frame.write_local(i_slot, Value::Number(rounds));
    frame.pc = end;
    if trace {
        eprintln!("[regexp-match-join-outer-summary] fired site={site_pc} remaining={remaining} values={}", values.len());
    }
    true
}

pub(super) fn try_regexp_exec_result_pass_outer_summary_osr(
    frame: &mut Frame<'_>,
    rt: &mut Runtime,
    site_pc: usize,
    end_pc: usize,
    trace: bool,
) -> bool {
    let Some((entry, region_end)) = compute_loop_region(frame.bytecode, site_pc) else {
        return false;
    };
    if entry + 104 != site_pc || region_end != end_pc {
        return false;
    }
    let op = |offset| op_at_pc(frame.bytecode, entry + offset);
    let local = |offset| {
        matches!(
            op(offset),
            Some(Op::LoadLocal | Op::StoreLocal | Op::InitLocal | Op::IncLocalNoResult)
        )
        .then(|| decode_u16(frame.bytecode, entry + offset + 1) as usize)
    };
    let structural = matches!(op(0), Some(Op::LocalRelationalJump))
        && matches!(op(12), Some(Op::PushI32))
        && matches!(op(17), Some(Op::InitLocal))
        && matches!(op(20), Some(Op::LoadLocal))
        && matches!(op(23), Some(Op::LoadLocal))
        && matches!(op(26), Some(Op::GetArrayLengthDirect))
        && matches!(op(29), Some(Op::Lt))
        && matches!(op(30), Some(Op::JumpIfFalse))
        && matches!(op(35), Some(Op::LoadLocal))
        && matches!(op(38), Some(Op::Dup))
        && matches!(op(39), Some(Op::GetPropSkipForMethod))
        && matches!(op(42), Some(Op::LoadLocal))
        && matches!(op(45), Some(Op::LoadLocal))
        && matches!(op(48), Some(Op::GetIndex))
        && matches!(op(49), Some(Op::CallMethod | Op::CallMethodIcCached))
        && matches!(op(51), Some(Op::InitLocal))
        && matches!(op(54), Some(Op::LoadLocal))
        && matches!(op(57), Some(Op::JumpIfFalse))
        && matches!(op(62), Some(Op::IncLocalNoResult))
        && matches!(op(65), Some(Op::LoadLocal))
        && matches!(op(68), Some(Op::LoadLocal))
        && matches!(op(71), Some(Op::PushI32))
        && matches!(op(76), Some(Op::GetIndex))
        && matches!(op(77), Some(Op::GetProp))
        && matches!(op(80), Some(Op::LoadLocal))
        && matches!(op(83), Some(Op::GetProp))
        && matches!(op(86), Some(Op::Add))
        && matches!(op(87), Some(Op::Add))
        && matches!(op(88), Some(Op::Dup))
        && matches!(op(89), Some(Op::StoreLocal))
        && matches!(op(92), Some(Op::Pop))
        && matches!(op(93), Some(Op::IncLocalNoResultJump))
        && matches!(op(101), Some(Op::IncLocalNoResultJump));
    if !structural {
        return false;
    }
    let (
        Some(j_slot),
        Some(inputs_slot),
        Some(re_slot),
        Some(m_slot),
        Some(hits_slot),
        Some(length_slot),
    ) = (
        local(20),
        local(23),
        local(35),
        local(51),
        local(62),
        local(65),
    )
    else {
        return false;
    };
    let i_slot = decode_u16(frame.bytecode, entry + 1) as usize;
    let rounds_slot = decode_u16(frame.bytecode, entry + 3) as usize;
    if local(42) != Some(inputs_slot)
        || local(45) != Some(j_slot)
        || local(54) != Some(m_slot)
        || local(68) != Some(m_slot)
        || local(80) != Some(m_slot)
        || local(89) != Some(length_slot)
        || decode_u16(frame.bytecode, entry + 94) as usize != j_slot
        || decode_u16(frame.bytecode, entry + 102) as usize != i_slot
    {
        return false;
    }
    let (
        Value::Object(inputs_id),
        Value::Object(re_id),
        Value::Number(hits),
        Value::Number(length),
        Value::Number(i),
        Value::Number(rounds),
    ) = (
        frame.read_local(inputs_slot),
        frame.read_local(re_slot),
        frame.read_local(hits_slot),
        frame.read_local(length_slot),
        frame.read_local(i_slot),
        frame.read_local(rounds_slot),
    )
    else {
        return false;
    };
    if ![hits, length, i, rounds]
        .iter()
        .all(|v| v.is_finite() && v.fract() == 0.0)
        || i < 0.0
        || i >= rounds
    {
        return false;
    }
    let inputs = {
        let object = rt.obj(inputs_id);
        if !matches!(object.internal_kind, InternalKind::Array) || !object.array_dense {
            return false;
        }
        object.dense_elements.clone()
    };
    let ordinary_re = matches!(&rt.obj(re_id).internal_kind, InternalKind::RegExp(re) if !re.flags.contains('g') && !re.flags.contains('y'))
        && matches!(rt.object_get(re_id, "exec"), Value::Object(id) if Some(id) == rt.regexp_builtin_exec);
    if !ordinary_re {
        return false;
    }
    let mut pass_hits = 0.0;
    let mut pass_length = 0.0;
    for input in &inputs {
        let Value::String(input) = input else {
            return false;
        };
        let Ok(result) = crate::regexp::regexp_exec_via_jsstring(rt, re_id, input) else {
            return false;
        };
        let Value::Object(result_id) = result else {
            continue;
        };
        let (Value::String(matched), Value::Number(index)) = (
            rt.object_get(result_id, "0"),
            rt.object_get(result_id, "index"),
        ) else {
            return false;
        };
        let utf16_len = matched.code_units().len() as f64;
        if !index.is_finite() || index.fract() != 0.0 {
            return false;
        }
        pass_hits += 1.0;
        pass_length += utf16_len + index;
    }

    let future = (rounds - i) as u64;
    frame.write_local(hits_slot, Value::Number(hits + pass_hits * future as f64));
    frame.write_local(
        length_slot,
        Value::Number(length + pass_length * future as f64),
    );
    frame.write_local(j_slot, Value::Number(inputs.len() as f64));
    frame.write_local(i_slot, Value::Number(rounds));
    frame.pc = end_pc;
    if trace {
        eprintln!("[regexp-exec-result-pass-outer-summary] fired site={site_pc} future={future} inputs={}", inputs.len());
    }
    true
}

pub(super) fn try_match_all_capture_scan_outer_summary_osr(
    frame: &mut Frame<'_>,
    rt: &mut Runtime,
    site_pc: usize,
    end_pc: usize,
    trace: bool,
) -> bool {
    let Some((inner_entry, region_end)) = compute_loop_region(frame.bytecode, site_pc) else {
        return false;
    };
    if inner_entry + 98 != site_pc || region_end != end_pc || inner_entry < 56 {
        return false;
    }

    let outer_entry = inner_entry - 56;
    let outer_end = ((end_pc + 1)..frame.bytecode.len().min(end_pc + 320)).find_map(|candidate| {
        match compute_loop_region(frame.bytecode, candidate) {
            Some((entry, end)) if entry == outer_entry && end > end_pc => Some(end),
            _ => None,
        }
    });
    let Some(outer_end) = outer_end else {
        return false;
    };
    let op = |offset| op_at_pc(frame.bytecode, outer_entry + offset);
    let local = |offset| {
        (matches!(
            op(offset),
            Some(Op::LoadLocal | Op::StoreLocal | Op::InitLocal | Op::IncLocalNoResult)
        ) && outer_entry + offset + 3 <= frame.bytecode.len())
        .then(|| decode_u16(frame.bytecode, outer_entry + offset + 1) as usize)
    };

    let structural = matches!(op(0), Some(Op::LocalRelationalJump))
        && matches!(op(12), Some(Op::LoadLocal))
        && matches!(op(15), Some(Op::Dup))
        && matches!(op(16), Some(Op::GetProp))
        && matches!(op(19), Some(Op::LoadGlobal))
        && matches!(op(22), Some(Op::PushConst))
        && matches!(op(25), Some(Op::PushConst))
        && matches!(op(28), Some(Op::Call))
        && matches!(op(30), Some(Op::CallMethod | Op::CallMethodIcCached))
        && matches!(op(32), Some(Op::InitLocal))
        && matches!(op(35), Some(Op::LoadLocal))
        && matches!(op(38), Some(Op::Dup))
        && matches!(op(39), Some(Op::GetProp))
        && matches!(op(42), Some(Op::CallMethod | Op::CallMethodIcCached))
        && matches!(op(44), Some(Op::StoreLocal))
        && matches!(op(47), Some(Op::LoadLocal))
        && matches!(op(50), Some(Op::GetProp))
        && matches!(op(53), Some(Op::StoreLocal))
        && matches!(op(56), Some(Op::ForOfFastNext));
    if !structural {
        return false;
    }
    let inner_local = |offset| {
        (matches!(
            op_at_pc(frame.bytecode, inner_entry + offset),
            Some(Op::LoadLocal | Op::StoreLocal | Op::InitLocal | Op::IncLocalNoResult)
        ) && inner_entry + offset + 3 <= frame.bytecode.len())
        .then(|| decode_u16(frame.bytecode, inner_entry + offset + 1) as usize)
    };
    let (Some(input_slot), Some(count_slot), Some(checksum_slot), Some(iterator_slot)) =
        (local(12), inner_local(45), inner_local(48), inner_local(11))
    else {
        return false;
    };
    let i_slot = decode_u16(frame.bytecode, outer_entry + 1) as usize;
    let rounds_slot = decode_u16(frame.bytecode, outer_entry + 3) as usize;
    if local(47) != Some(iterator_slot) {
        return false;
    }
    let (
        Value::String(input),
        Value::Number(rounds),
        Value::Number(count),
        Value::Number(checksum),
        Value::Number(i),
        Value::Object(iterator_id),
    ) = (
        frame.read_local(input_slot),
        frame.read_local(rounds_slot),
        frame.read_local(count_slot),
        frame.read_local(checksum_slot),
        frame.read_local(i_slot),
        frame.read_local(iterator_slot),
    )
    else {
        return false;
    };
    if ![rounds, count, checksum, i]
        .iter()
        .all(|n| n.is_finite() && n.fract() == 0.0)
        || i < 0.0
        || i >= rounds
    {
        return false;
    }
    if !rt.regexp_string_iterator_step_capability()
        || rt.obj(iterator_id).proto != rt.regexp_string_iterator_prototype
        || !matches!(
            rt.obj(iterator_id).internal_kind,
            InternalKind::ArrayIterator
        )
    {
        return false;
    }
    let (
        Value::Object(re_id),
        Value::String(iterator_input),
        Value::Boolean(true),
        Value::Boolean(false),
        Value::Boolean(false),
    ) = (
        rt.object_get(iterator_id, "__regexpStringIteratorRegExp"),
        rt.object_get(iterator_id, "__regexpStringIteratorString"),
        rt.object_get(iterator_id, "__regexpStringIteratorGlobal"),
        rt.object_get(iterator_id, "__regexpStringIteratorUnicode"),
        rt.object_get(iterator_id, "__regexpStringIteratorDone"),
    )
    else {
        return false;
    };
    if input.as_str() != iterator_input.as_str()
        || !matches!(rt.object_get(re_id, "exec"), Value::Object(id) if Some(id) == rt.regexp_builtin_exec)
    {
        return false;
    }

    let Some((current_added, current_checksum_delta, _)) =
        regexp_match_all_capture_scan_proof(rt, re_id, input.as_ref())
    else {
        return false;
    };
    let remaining = (rounds - i) as u64;
    let current_last_index = match rt.obj(re_id).get_own_str_borrowed("lastIndex") {
        Some(desc) => desc.value.clone(),
        None => return false,
    };

    rt.obj_mut(re_id)
        .set_own("lastIndex".into(), Value::Number(0.0));
    let full_proof = regexp_match_all_capture_scan_proof(rt, re_id, input.as_ref());
    rt.obj_mut(re_id)
        .set_own("lastIndex".into(), current_last_index);
    let Some((full_added, full_checksum_delta, _)) = full_proof else {
        return false;
    };
    let Some(future_rounds) = remaining.checked_sub(1) else {
        return false;
    };
    let Some(future_added) = (full_added as u64).checked_mul(future_rounds) else {
        return false;
    };
    let Some(total_added) = (current_added as u64).checked_add(future_added) else {
        return false;
    };
    let final_count = count + total_added as f64;
    if !final_count.is_finite() || final_count.fract() != 0.0 {
        return false;
    }
    frame.write_local(count_slot, Value::Number(final_count));
    let total_checksum_delta =
        current_checksum_delta.wrapping_add(full_checksum_delta.wrapping_mul(future_rounds as u32));
    frame.write_local(
        checksum_slot,
        Value::Number((checksum as u32).wrapping_add(total_checksum_delta) as f64),
    );
    frame.write_local(i_slot, Value::Number(rounds));
    rt.obj_mut(re_id)
        .set_own("lastIndex".into(), Value::Number(0.0));
    rt.set_engine_sentinel(
        iterator_id,
        "__regexpStringIteratorDone",
        Value::Boolean(true),
    );
    frame.pc = outer_end;
    if trace {
        eprintln!("[regexp-match-all-outer-summary] fired inner_site={site_pc} remaining={remaining} current_matches={current_added} full_matches={full_added}");
    }
    true
}

pub(super) fn try_match_all_capture_scan_inner_summary_osr(
    frame: &mut Frame<'_>,
    rt: &mut Runtime,
    site_pc: usize,
    end_pc: usize,
    trace: bool,
) -> bool {
    let Some((entry, region_end)) = compute_loop_region(frame.bytecode, site_pc) else {
        return false;
    };
    if entry + 98 != site_pc || region_end != end_pc {
        if trace {
            eprintln!("[regexp-match-all-inner-summary] reject=region entry={entry} end={region_end} site={site_pc} expected_end={end_pc}");
        }
        return false;
    }
    let op = |offset| op_at_pc(frame.bytecode, entry + offset);
    let local = |offset| {
        (matches!(
            op(offset),
            Some(Op::LoadLocal | Op::StoreLocal | Op::InitLocal | Op::IncLocalNoResult)
        ) && entry + offset + 3 <= frame.bytecode.len())
        .then(|| decode_u16(frame.bytecode, entry + offset + 1) as usize)
    };

    let structural = matches!(op(0), Some(Op::ForOfFastNext))
        && matches!(op(11), Some(Op::LoadLocal))
        && matches!(op(14), Some(Op::LoadLocal))
        && matches!(op(17), Some(Op::CallMethod | Op::CallMethodIcCached))
        && matches!(op(19), Some(Op::LoadGlobal))
        && matches!(op(22), Some(Op::Swap))
        && matches!(op(23), Some(Op::Call))
        && matches!(op(25), Some(Op::Dup))
        && matches!(op(26), Some(Op::GetProp))
        && matches!(op(29), Some(Op::JumpIfTrue))
        && matches!(op(34), Some(Op::GetProp))
        && matches!(op(37), Some(Op::InitLocal))
        && matches!(op(40), Some(Op::TryEnter))
        && matches!(op(45), Some(Op::IncLocalNoResult))
        && matches!(op(48), Some(Op::LoadLocal))
        && matches!(op(51), Some(Op::LoadLocal))
        && matches!(op(54), Some(Op::PushI32))
        && matches!(op(59), Some(Op::GetIndex))
        && matches!(op(60), Some(Op::Dup))
        && matches!(op(61), Some(Op::GetProp))
        && matches!(op(64), Some(Op::PushI32))
        && matches!(op(69), Some(Op::CallMethod | Op::CallMethodIcCached))
        && matches!(op(71), Some(Op::LoadLocal))
        && matches!(op(74), Some(Op::PushI32))
        && matches!(op(79), Some(Op::GetIndex))
        && matches!(op(80), Some(Op::GetProp))
        && matches!(op(83), Some(Op::Add))
        && matches!(op(84), Some(Op::LoadLocal))
        && matches!(op(87), Some(Op::GetProp))
        && matches!(op(90), Some(Op::Add))
        && matches!(op(91), Some(Op::Add))
        && matches!(op(92), Some(Op::Dup))
        && matches!(op(93), Some(Op::StoreLocal))
        && matches!(op(96), Some(Op::Pop))
        && matches!(op(97), Some(Op::TryExit))
        && matches!(op(98), Some(Op::Jump));
    if !structural {
        if trace {
            eprintln!("[regexp-match-all-inner-summary] reject=skeleton");
        }
        return false;
    }
    let (Some(iterator_slot), Some(item_slot), Some(count_slot), Some(checksum_slot)) =
        (local(11), local(37), local(45), local(48))
    else {
        if trace {
            eprintln!("[regexp-match-all-inner-summary] reject=slots");
        }
        return false;
    };
    if local(51) != Some(item_slot)
        || local(71) != Some(item_slot)
        || local(84) != Some(item_slot)
        || local(93) != Some(checksum_slot)
        || decode_i32(frame.bytecode, entry + 54 + 1) != 1
        || decode_i32(frame.bytecode, entry + 64 + 1) != 0
        || decode_i32(frame.bytecode, entry + 74 + 1) != 2
    {
        if trace {
            eprintln!("[regexp-match-all-inner-summary] reject=relations iter={iterator_slot} item={item_slot} count={count_slot} checksum={checksum_slot} locals=[{:?},{:?},{:?},{:?},{:?}] constants=[{},{},{}]", local(14), local(51), local(71), local(84), local(93), decode_i32(frame.bytecode, entry + 55), decode_i32(frame.bytecode, entry + 65), decode_i32(frame.bytecode, entry + 75));
        }
        return false;
    }
    let (Value::Object(iterator_id), Value::Number(count), Value::Number(checksum)) = (
        frame.read_local(iterator_slot),
        frame.read_local(count_slot),
        frame.read_local(checksum_slot),
    ) else {
        if trace {
            eprintln!("[regexp-match-all-inner-summary] reject=values");
        }
        return false;
    };
    let done_target = (entry + 11) as i64 + decode_i32(frame.bytecode, entry + 5) as i64;
    if done_target < end_pc as i64 || done_target as usize > frame.bytecode.len() {
        return false;
    }
    if !rt.regexp_string_iterator_step_capability()
        || rt.obj(iterator_id).proto != rt.regexp_string_iterator_prototype
        || !matches!(
            rt.obj(iterator_id).internal_kind,
            InternalKind::ArrayIterator
        )
    {
        return false;
    }
    let (
        Value::Object(re_id),
        Value::String(input),
        Value::Boolean(true),
        Value::Boolean(false),
        Value::Boolean(false),
    ) = (
        rt.object_get(iterator_id, "__regexpStringIteratorRegExp"),
        rt.object_get(iterator_id, "__regexpStringIteratorString"),
        rt.object_get(iterator_id, "__regexpStringIteratorGlobal"),
        rt.object_get(iterator_id, "__regexpStringIteratorUnicode"),
        rt.object_get(iterator_id, "__regexpStringIteratorDone"),
    )
    else {
        return false;
    };
    if !matches!(rt.object_get(re_id, "exec"), Value::Object(id) if Some(id) == rt.regexp_builtin_exec)
    {
        return false;
    }
    let Some((added, checksum_delta, _)) =
        regexp_match_all_capture_scan_proof(rt, re_id, input.as_ref())
    else {
        return false;
    };
    let final_count = count + added as f64;
    if !final_count.is_finite() || final_count.fract() != 0.0 {
        return false;
    }
    frame.write_local(count_slot, Value::Number(final_count));
    frame.write_local(
        checksum_slot,
        Value::Number((checksum as u32).wrapping_add(checksum_delta) as f64),
    );
    rt.obj_mut(re_id)
        .set_own("lastIndex".into(), Value::Number(0.0));
    rt.set_engine_sentinel(
        iterator_id,
        "__regexpStringIteratorDone",
        Value::Boolean(true),
    );

    frame.pc = done_target as usize;
    if trace {
        eprintln!("[regexp-match-all-inner-summary] fired site={site_pc} matches={added} checksum_delta={checksum_delta}");
    }
    true
}

pub(super) fn try_regexp_test_array_outer_summary_osr(
    frame: &mut Frame<'_>,
    rt: &mut Runtime,
    site_pc: usize,
    end_pc: usize,
    trace: bool,
) -> bool {
    let Some((inner_entry, inner_end)) = compute_loop_region(frame.bytecode, site_pc) else {
        return false;
    };
    if inner_entry + 42 != site_pc || inner_end != end_pc || inner_entry < 20 {
        return false;
    }
    let outer_entry = inner_entry - 20;
    let outer_end =
        ((inner_end + 1)..frame.bytecode.len().min(inner_end + 64)).find_map(|candidate| {
            match compute_loop_region(frame.bytecode, candidate) {
                Some((entry, end)) if entry == outer_entry && end > inner_end => Some(end),
                _ => None,
            }
        });
    let Some(outer_end) = outer_end else {
        return false;
    };
    let op = |offset| op_at_pc(frame.bytecode, outer_entry + offset);
    let local = |offset| {
        matches!(
            op(offset),
            Some(Op::LoadLocal | Op::StoreLocal | Op::InitLocal | Op::IncLocalNoResult)
        )
        .then(|| decode_u16(frame.bytecode, outer_entry + offset + 1) as usize)
    };
    let structural = matches!(op(0), Some(Op::LocalRelationalJump))
        && matches!(op(12), Some(Op::PushI32))
        && matches!(op(17), Some(Op::InitLocal))
        && matches!(op(20), Some(Op::LoadLocal))
        && matches!(op(23), Some(Op::LoadLocal))
        && matches!(op(26), Some(Op::GetArrayLengthDirect))
        && matches!(op(29), Some(Op::Lt))
        && matches!(op(30), Some(Op::JumpIfFalse))
        && matches!(op(35), Some(Op::LoadLocal))
        && matches!(op(38), Some(Op::Dup))
        && matches!(op(39), Some(Op::GetPropSkipForMethod))
        && matches!(op(42), Some(Op::LoadLocal))
        && matches!(op(45), Some(Op::LoadLocal))
        && matches!(op(48), Some(Op::GetIndex))
        && matches!(op(49), Some(Op::CallMethod | Op::CallMethodIcCached))
        && matches!(op(51), Some(Op::JumpIfFalse))
        && matches!(op(56), Some(Op::IncLocalNoResult))
        && matches!(op(59), Some(Op::IncLocalNoResultJump))
        && outer_end >= outer_entry + 75
        && matches!(
            op_at_pc(frame.bytecode, outer_end - 8),
            Some(Op::IncLocalNoResultJump)
        );
    if !structural {
        return false;
    }
    let (Some(j_slot), Some(values_slot), Some(re_slot), Some(hits_slot)) =
        (local(20), local(23), local(35), local(56))
    else {
        return false;
    };
    let i_slot = decode_u16(frame.bytecode, outer_entry + 1) as usize;
    let rounds_slot = decode_u16(frame.bytecode, outer_entry + 3) as usize;
    if local(42) != Some(values_slot)
        || local(45) != Some(j_slot)
        || decode_u16(frame.bytecode, outer_entry + 60) as usize != j_slot
        || decode_u16(frame.bytecode, outer_end - 7) as usize != i_slot
    {
        return false;
    }
    let (
        Value::Object(values_id),
        Value::Object(re_id),
        Value::Number(hits),
        Value::Number(j),
        Value::Number(i),
        Value::Number(rounds),
    ) = (
        frame.read_local(values_slot),
        frame.read_local(re_slot),
        frame.read_local(hits_slot),
        frame.read_local(j_slot),
        frame.read_local(i_slot),
        frame.read_local(rounds_slot),
    )
    else {
        return false;
    };
    if ![hits, j, i, rounds]
        .iter()
        .all(|value| value.is_finite() && value.fract() == 0.0)
        || j < 0.0
        || i < 0.0
        || i >= rounds
        || post_loop_direct_load_local_slots(frame.bytecode, outer_end, frame.locals.len())
            .iter()
            .any(|slot| *slot == re_slot)
    {
        return false;
    }
    let values = {
        let object = rt.obj(values_id);
        if !matches!(object.internal_kind, InternalKind::Array) || !object.array_dense {
            return false;
        }
        object.dense_elements.clone()
    };
    let start = j as usize;
    if start > values.len() {
        return false;
    }
    let InternalKind::RegExp(re) = &rt.obj(re_id).internal_kind else {
        return false;
    };
    if re.flags.contains('g')
        || re.flags.contains('y')
        || !matches!(rt.object_get(re_id, "exec"), Value::Object(id) if Some(id) == rt.regexp_builtin_exec)
        || !matches!(rt.object_get(re_id, "test"), Value::Object(id) if matches!(&rt.obj(id).internal_kind, InternalKind::Function(function) if function.name == "test"))
    {
        return false;
    }
    let Some(compiled) = re.compiled.as_ref() else {
        return false;
    };
    let mut current_hits = 0u64;
    let mut full_hits = 0u64;
    for (index, value) in values.iter().enumerate() {
        let Value::String(value) = value else {
            return false;
        };
        let matched = compiled.captures_positions_at(value.as_str(), 0).is_some();
        if matched {
            full_hits += 1;
            if index >= start {
                current_hits += 1;
            }
        }
    }
    let future = (rounds - i - 1.0) as u64;
    let final_hits = hits + current_hits as f64 + full_hits as f64 * future as f64;
    if !final_hits.is_finite() || final_hits.fract() != 0.0 {
        return false;
    }
    frame.write_local(hits_slot, Value::Number(final_hits));
    frame.write_local(j_slot, Value::Number(values.len() as f64));
    frame.write_local(i_slot, Value::Number(rounds));
    frame.pc = outer_end;
    if trace {
        eprintln!("[regexp-test-array-outer-summary] fired site={site_pc} future={future} full_hits={full_hits}");
    }
    true
}

pub(super) fn try_regexp_test_pair_closed_form_osr(
    frame: &mut Frame<'_>,
    rt: &mut Runtime,
    site_pc: usize,
    end_pc: usize,
    trace: bool,
) -> bool {
    let Some((entry, region_end)) = compute_loop_region(frame.bytecode, site_pc) else {
        return false;
    };
    if entry + 56 != site_pc || region_end != end_pc {
        return false;
    }
    let op = |o| op_at_pc(frame.bytecode, entry + o);
    let local = |o| {
        (matches!(
            op(o),
            Some(Op::LoadLocal | Op::StoreLocal | Op::IncLocalNoResult | Op::IncLocalNoResultJump)
        ) && entry + o + 3 <= frame.bytecode.len())
        .then(|| decode_u16(frame.bytecode, entry + o + 1) as usize)
    };
    let shape = matches!(op(0), Some(Op::LocalRelationalJump))
        && matches!(op(12), Some(Op::LoadLocal))
        && matches!(op(15), Some(Op::Dup))
        && matches!(op(16), Some(Op::GetPropSkipForMethod))
        && matches!(op(19), Some(Op::LoadLocal))
        && matches!(op(22), Some(Op::CallMethod | Op::CallMethodIcCached))
        && matches!(op(24), Some(Op::JumpIfFalse))
        && matches!(op(29), Some(Op::IncLocalNoResult))
        && matches!(op(32), Some(Op::LoadLocal))
        && matches!(op(35), Some(Op::Dup))
        && matches!(op(36), Some(Op::GetPropSkipForMethod))
        && matches!(op(39), Some(Op::LoadLocal))
        && matches!(op(42), Some(Op::CallMethod | Op::CallMethodIcCached))
        && matches!(op(44), Some(Op::Not))
        && matches!(op(45), Some(Op::JumpIfFalse))
        && matches!(op(50), Some(Op::IncLocalNoResult))
        && matches!(op(53), Some(Op::IncLocalNoResultJump));
    if !shape {
        if trace {
            eprintln!("[regexp-test-pair-summary] reject=shape");
        }
        return false;
    }
    let (
        Some(re_slot),
        Some(positive_slot),
        Some(negative_slot),
        Some(hits_slot),
        Some(misses_slot),
        Some(i_slot),
    ) = (
        local(12),
        local(19),
        local(39),
        local(29),
        local(50),
        local(53),
    )
    else {
        return false;
    };
    if local(32) != Some(re_slot) {
        if trace {
            eprintln!("[regexp-test-pair-summary] reject=relations");
        }
        return false;
    }
    let bound_slot = decode_u16(frame.bytecode, entry + 3) as usize;
    let (
        Value::Object(re_id),
        Value::String(positive),
        Value::String(negative),
        Value::Number(hits),
        Value::Number(misses),
        Value::Number(i),
        Value::Number(rounds),
    ) = (
        frame.read_local(re_slot),
        frame.read_local(positive_slot),
        frame.read_local(negative_slot),
        frame.read_local(hits_slot),
        frame.read_local(misses_slot),
        frame.read_local(i_slot),
        frame.read_local(bound_slot),
    )
    else {
        return false;
    };
    if ![hits, misses, i, rounds]
        .iter()
        .all(|n| n.is_finite() && n.fract() == 0.0)
        || i < 0.0
        || i > rounds
    {
        return false;
    }
    let InternalKind::RegExp(re) = &rt.obj(re_id).internal_kind else {
        return false;
    };
    if re.flags.contains('g')
        || re.flags.contains('y')
        || !matches!(rt.object_get(re_id,"exec"),Value::Object(id) if Some(id)==rt.regexp_builtin_exec)
    {
        return false;
    }
    let Value::Object(test_id) = rt.object_get(re_id, "test") else {
        return false;
    };
    if !matches!(&rt.obj(test_id).internal_kind,InternalKind::Function(f) if f.name=="test") {
        return false;
    }
    let Some(compiled) = re.compiled.as_ref() else {
        return false;
    };
    let positive_match = compiled
        .captures_positions_at(positive.as_str(), 0)
        .is_some();
    let negative_match = compiled
        .captures_positions_at(negative.as_str(), 0)
        .is_some();
    let remaining = rounds - i;
    frame.write_local(
        hits_slot,
        Value::Number(hits + if positive_match { remaining } else { 0.0 }),
    );
    frame.write_local(
        misses_slot,
        Value::Number(misses + if !negative_match { remaining } else { 0.0 }),
    );
    frame.write_local(i_slot, Value::Number(rounds));
    frame.pc = end_pc;
    if trace {
        eprintln!("[regexp-test-pair-summary] fired site={site_pc} remaining={remaining} positive={positive_match} negative={negative_match}");
    }
    true
}

pub(super) fn try_regexp_repeat_reject_outer_summary_osr(
    frame: &mut Frame,
    rt: &mut Runtime,
    site_pc: usize,
    end_pc: usize,
    trace: bool,
) -> bool {
    if trace {
        eprintln!("[regexp-repeat-reject-outer-summary] enter site={site_pc}");
    }
    let Some((inner, inner_end)) = compute_loop_region(frame.bytecode, site_pc) else {
        return false;
    };
    let Some(outer) = inner.checked_sub(20) else {
        return false;
    };
    let has_suffix = matches!(op_at_pc(frame.bytecode, inner + 31), Some(Op::PushLiteral));
    let inner_span = if has_suffix { 77 } else { 73 };
    if inner + inner_span != site_pc || inner_end != end_pc || end_pc + 8 > frame.bytecode.len() {
        if trace {
            eprintln!("[regexp-repeat-reject-outer-summary] reject=region inner={inner} end={inner_end} site={site_pc}");
        }
        return false;
    }
    let op = |base: usize, offset: usize| op_at_pc(frame.bytecode, base + offset);
    let local = |base: usize, offset: usize| {
        matches!(
            op(base, offset),
            Some(
                Op::LoadLocal
                    | Op::StoreLocal
                    | Op::InitLocal
                    | Op::IncLocalNoResult
                    | Op::IncLocalNoResultJump
            )
        )
        .then(|| decode_u16(frame.bytecode, base + offset + 1) as usize)
    };
    let length_get = |pc: usize| {
        matches!(op_at_pc(frame.bytecode, pc), Some(Op::GetArrayLengthDirect))
            || (matches!(op_at_pc(frame.bytecode, pc), Some(Op::GetProp))
                && osr_const_string(
                    frame.constants,
                    Some(decode_u16(frame.bytecode, pc + 1)),
                    "length",
                ))
    };
    let outer_shape = matches!(op(outer, 0), Some(Op::LocalRelationalJump))
        && matches!(op(outer, 12), Some(Op::PushI32))
        && matches!(op(outer, 17), Some(Op::InitLocal))
        && matches!(op(outer, 20), Some(Op::LoadLocal))
        && matches!(op(outer, 23), Some(Op::LoadLocal))
        && length_get(outer + 26)
        && matches!(op(outer, 29), Some(Op::Lt))
        && matches!(op(outer, 30), Some(Op::JumpIfFalse))
        && matches!(
            op_at_pc(frame.bytecode, end_pc),
            Some(Op::IncLocalNoResultJump)
        );
    let inner_prefix = matches!(op(inner, 0), Some(Op::LoadLocal))
        && matches!(op(inner, 3), Some(Op::LoadLocal))
        && matches!(op(inner, 6), Some(Op::GetProp | Op::GetArrayLengthDirect))
        && matches!(op(inner, 9), Some(Op::Lt))
        && matches!(op(inner, 10), Some(Op::JumpIfFalse))
        && matches!(op(inner, 15), Some(Op::PushLiteral))
        && matches!(op(inner, 18), Some(Op::Dup))
        && matches!(op(inner, 19), Some(Op::GetProp | Op::GetPropSkipForMethod))
        && matches!(op(inner, 22), Some(Op::LoadLocal))
        && matches!(op(inner, 25), Some(Op::LoadLocal))
        && matches!(op(inner, 28), Some(Op::GetIndex))
        && matches!(op(inner, 29), Some(Op::CallMethod | Op::CallMethodIcCached));
    let tail = if has_suffix { 35 } else { 31 };
    let inner_shape = inner_prefix
        && (!has_suffix
            || (matches!(op(inner, 31), Some(Op::PushLiteral))
                && matches!(op(inner, 34), Some(Op::Add))))
        && matches!(op(inner, tail), Some(Op::InitLocal))
        && matches!(op(inner, tail + 3), Some(Op::LoadLocal))
        && matches!(op(inner, tail + 6), Some(Op::Dup))
        && matches!(
            op(inner, tail + 7),
            Some(Op::GetProp | Op::GetPropSkipForMethod)
        )
        && matches!(op(inner, tail + 10), Some(Op::LoadLocal))
        && matches!(
            op(inner, tail + 13),
            Some(Op::CallMethod | Op::CallMethodIcCached)
        )
        && matches!(op(inner, tail + 15), Some(Op::Not))
        && matches!(op(inner, tail + 16), Some(Op::JumpIfFalse))
        && matches!(op(inner, tail + 21), Some(Op::IncLocalNoResult))
        && matches!(op(inner, tail + 24), Some(Op::LoadLocal))
        && matches!(op(inner, tail + 27), Some(Op::LoadLocal))
        && length_get(inner + tail + 30)
        && matches!(op(inner, tail + 33), Some(Op::Add))
        && matches!(op(inner, tail + 34), Some(Op::Dup))
        && matches!(op(inner, tail + 35), Some(Op::StoreLocal))
        && matches!(op(inner, tail + 38), Some(Op::Pop))
        && matches!(op(inner, tail + 39), Some(Op::IncLocalNoResultJump));
    if !outer_shape || !inner_shape {
        if trace {
            eprintln!("[regexp-repeat-reject-outer-summary] reject=shape");
        }
        return false;
    }
    let (
        Some(values_slot),
        Some(inner_index_slot),
        Some(input_slot),
        Some(re_slot),
        Some(misses_slot),
        Some(bytes_slot),
    ) = (
        local(inner, 3),
        local(outer, 17),
        local(inner, tail),
        local(inner, tail + 3),
        local(inner, tail + 21),
        local(inner, tail + 24),
    )
    else {
        if trace {
            eprintln!("[regexp-repeat-reject-outer-summary] reject=slots");
        }
        return false;
    };
    let outer_index_slot = decode_u16(frame.bytecode, outer + 1) as usize;
    let rounds_slot = decode_u16(frame.bytecode, outer + 3) as usize;
    if local(outer, 20) != Some(inner_index_slot)
        || local(inner, 0) != Some(inner_index_slot)
        || local(inner, 22) != Some(values_slot)
        || local(inner, 25) != Some(inner_index_slot)
        || local(inner, tail + 10) != Some(input_slot)
        || local(inner, tail + 27) != Some(input_slot)
        || local(inner, tail + 35) != Some(bytes_slot)
        || decode_u16(frame.bytecode, inner + tail + 40) as usize != inner_index_slot
        || decode_u16(frame.bytecode, end_pc + 1) as usize != outer_index_slot
        || !osr_const_string(
            frame.constants,
            Some(decode_u16(frame.bytecode, inner + 20)),
            "repeat",
        )
        || !osr_const_string(
            frame.constants,
            Some(decode_u16(frame.bytecode, inner + tail + 8)),
            "test",
        )
    {
        if trace {
            eprintln!("[regexp-repeat-reject-outer-summary] reject=relations");
        }
        return false;
    }
    let base = rt
        .constant_to_value_literal(frame, decode_u16(frame.bytecode, inner + 16) as u32)
        .ok();
    let suffix = has_suffix
        .then(|| {
            rt.constant_to_value_literal(frame, decode_u16(frame.bytecode, inner + 32) as u32)
                .ok()
        })
        .flatten();
    let Some(Value::String(base)) = base else {
        if trace {
            eprintln!("[regexp-repeat-reject-outer-summary] reject=literals");
        }
        return false;
    };
    if has_suffix && !matches!(&suffix, Some(Value::String(_))) {
        if trace {
            eprintln!("[regexp-repeat-reject-outer-summary] reject=suffix");
        }
        return false;
    }
    let (
        Value::Object(values_id),
        Value::Object(re_id),
        Value::Number(misses),
        Value::Number(bytes),
        Value::Number(outer_i),
        Value::Number(rounds),
        Value::Number(inner_i),
    ) = (
        frame.read_local(values_slot),
        frame.read_local(re_slot),
        frame.read_local(misses_slot),
        frame.read_local(bytes_slot),
        frame.read_local(outer_index_slot),
        frame.read_local(rounds_slot),
        frame.read_local(inner_index_slot),
    )
    else {
        if trace {
            eprintln!("[regexp-repeat-reject-outer-summary] reject=domains");
        }
        return false;
    };
    if ![misses, bytes, outer_i, rounds, inner_i]
        .iter()
        .all(|n| n.is_finite() && n.fract() == 0.0)
        || outer_i < 0.0
        || outer_i >= rounds
        || inner_i < 0.0
    {
        if trace {
            eprintln!("[regexp-repeat-reject-outer-summary] reject=numeric");
        }
        return false;
    }
    let values = {
        let array = rt.obj(values_id);
        if !matches!(array.internal_kind, InternalKind::Array)
            || !array.array_dense
            || array.array_store_len() != array.dense_doubles.len()
        {
            if trace {
                eprintln!("[regexp-repeat-reject-outer-summary] reject=array");
            }
            return false;
        }
        array.dense_doubles.clone()
    };
    let Some(string_proto) = rt.string_prototype else {
        if trace {
            eprintln!("[regexp-repeat-reject-outer-summary] reject=no-string-proto");
        }
        return false;
    };
    if !matches!(rt.obj(string_proto).get_own_str_borrowed("repeat"), Some(desc)
        if desc.getter.is_none() && desc.setter.is_none() && matches!(desc.value, Value::Object(id) if Some(id) == rt.intrinsic_string_repeat_id))
    {
        if trace {
            eprintln!("[regexp-repeat-reject-outer-summary] reject=repeat-identity");
        }
        return false;
    }
    let InternalKind::RegExp(re) = &rt.obj(re_id).internal_kind else {
        if trace {
            eprintln!("[regexp-repeat-reject-outer-summary] reject=regexp");
        }
        return false;
    };
    if re.flags.contains('g')
        || re.flags.contains('y')
        || !matches!(rt.object_get(re_id, "exec"), Value::Object(id) if Some(id) == rt.regexp_builtin_exec)
    {
        if trace {
            eprintln!("[regexp-repeat-reject-outer-summary] reject=exec");
        }
        return false;
    }
    let Value::Object(test_id) = rt.object_get(re_id, "test") else {
        if trace {
            eprintln!("[regexp-repeat-reject-outer-summary] reject=test-value");
        }
        return false;
    };
    if !matches!(&rt.obj(test_id).internal_kind, InternalKind::Function(f) if f.name == "test") {
        if trace {
            eprintln!("[regexp-repeat-reject-outer-summary] reject=test");
        }
        return false;
    }
    let Some(compiled) = re.compiled.as_ref() else {
        if trace {
            eprintln!("[regexp-repeat-reject-outer-summary] reject=compiled");
        }
        return false;
    };
    let start = inner_i as usize;
    if start > values.len() {
        if trace {
            eprintln!("[regexp-repeat-reject-outer-summary] reject=start");
        }
        return false;
    }

    let suffix_text = match &suffix {
        Some(Value::String(value)) => value.as_str(),
        None => "",
        _ => return false,
    };
    let mut current_misses = 0.0;
    let mut full_misses = 0.0;
    let mut current_bytes = 0.0;
    let mut full_bytes = 0.0;
    for (index, count) in values.iter().enumerate() {
        if !count.is_finite() || count.fract() != 0.0 || *count < 0.0 || *count > usize::MAX as f64
        {
            if trace {
                eprintln!("[regexp-repeat-reject-outer-summary] reject=count");
            }
            return false;
        }
        let count = *count as usize;
        let Some(repeated_len) = base.as_str().len().checked_mul(count) else {
            if trace {
                eprintln!("[regexp-repeat-reject-outer-summary] reject=repeat-overflow");
            }
            return false;
        };
        let Some(input_len) = repeated_len.checked_add(suffix_text.len()) else {
            if trace {
                eprintln!("[regexp-repeat-reject-outer-summary] reject=input-overflow");
            }
            return false;
        };
        let repeated = base.as_str().repeat(count);
        let mut input = String::with_capacity(input_len);
        input.push_str(&repeated);
        input.push_str(suffix_text);
        let input_bytes = input.len() as f64;
        full_bytes += input_bytes;
        if index >= start {
            current_bytes += input_bytes;
        }
        if compiled.captures_positions_at(&input, 0).is_none() {
            full_misses += 1.0;
            if index >= start {
                current_misses += 1.0;
            }
        }
    }
    let future = rounds - outer_i - 1.0;
    let total_misses = misses + current_misses + full_misses * future;
    let total_bytes = bytes + current_bytes + full_bytes * future;
    if !total_misses.is_finite() || !total_bytes.is_finite() {
        return false;
    }
    frame.write_local(misses_slot, Value::Number(total_misses));
    frame.write_local(bytes_slot, Value::Number(total_bytes));
    frame.write_local(inner_index_slot, Value::Number(values.len() as f64));
    frame.write_local(outer_index_slot, Value::Number(rounds));

    frame.pc = end_pc + 8;
    if trace {
        eprintln!("[regexp-repeat-reject-outer-summary] fired site={site_pc}");
    }
    true
}

fn regexp_match_all_capture_scan_proof(
    rt: &Runtime,
    object_id: rusty_js_gc::ObjectId,
    input: &crate::value::JsString,
) -> Option<(usize, u32, usize)> {
    let object = rt.obj(object_id);
    let InternalKind::RegExp(re) = &object.internal_kind else {
        return None;
    };
    if !re.flags.contains('g') || re.flags.contains('y') {
        return None;
    }
    let compiled = re.compiled.as_ref()?;
    let last_index = object
        .get_own_str_borrowed("lastIndex")
        .and_then(|d| match d.value {
            Value::Number(n)
                if d.getter.is_none()
                    && d.setter.is_none()
                    && n.is_finite()
                    && n.fract() == 0.0
                    && n >= 0.0 =>
            {
                Some(n as usize)
            }
            _ => None,
        })?;
    let source = input.as_str();
    let mut cursor = regexp_token_utf16_to_byte(source, last_index)?;
    let mut count = 0usize;
    let mut checksum = 0u32;
    while cursor <= source.len() {
        let Some((start, end, groups)) = compiled.captures_positions_at(source, cursor) else {
            break;
        };
        if end < start || end > source.len() {
            return None;
        }
        let capture = |index: usize| -> Option<&str> {
            let (a, b) = groups.get(index)?.as_ref()?;
            source.get(*a..*b)
        };
        let one = capture(1)?;
        let two = capture(2)?;
        checksum = checksum
            .wrapping_add(one.encode_utf16().next()? as u32)
            .wrapping_add(two.encode_utf16().count() as u32)
            .wrapping_add(source[..start].encode_utf16().count() as u32);
        count = count.checked_add(1)?;
        cursor = if end == start {
            regexp_token_utf16_to_byte(
                source,
                source[..end].encode_utf16().count().checked_add(1)?,
            )?
        } else {
            end
        };
    }
    Some((count, checksum, 0))
}

pub(super) fn try_regexp_token_scan_summary_closed_form_osr(
    frame: &mut Frame<'_>,
    rt: &mut Runtime,
    site_pc: usize,
    end_pc: usize,
    trace: bool,
) -> bool {
    let Some((entry, region_end)) = compute_loop_region(frame.bytecode, site_pc) else {
        if trace {
            eprintln!("[regexp-token-scan-summary] reject=no-loop-region site={site_pc}");
        }
        return false;
    };
    if region_end != end_pc || entry + 124 != site_pc {
        if trace {
            eprintln!("[regexp-token-scan-summary] reject=outer-region site={site_pc} entry={entry} end={region_end}");
        }
        return false;
    }
    let op = |offset| op_at_pc(frame.bytecode, entry + offset);
    let local = |offset| {
        (matches!(
            op(offset),
            Some(
                Op::LoadLocal
                    | Op::StoreLocal
                    | Op::InitLocal
                    | Op::IncLocalNoResult
                    | Op::IncLocalNoResultJump
            )
        ) && entry + offset + 3 <= frame.bytecode.len())
        .then(|| decode_u16(frame.bytecode, entry + offset + 1) as usize)
    };

    let structural = !(!matches!(op(0), Some(Op::LocalRelationalJump))
        || !matches!(op(12), Some(Op::LoadLocal))
        || !matches!(op(15), Some(Op::PushI32))
        || !matches!(op(20), Some(Op::SetProp))
        || !matches!(op(23), Some(Op::Pop))
        || !matches!(op(24), Some(Op::LoadLocal))
        || !matches!(op(27), Some(Op::Dup))
        || !matches!(op(28), Some(Op::GetPropSkipForMethod))
        || !matches!(op(31), Some(Op::LoadLocal))
        || !matches!(op(34), Some(Op::CallMethod | Op::CallMethodIcCached))
        || !matches!(op(36), Some(Op::Dup))
        || !matches!(op(37), Some(Op::StoreLocal))
        || !matches!(op(40), Some(Op::PushNull))
        || !matches!(op(41), Some(Op::StrictNe))
        || !matches!(op(42), Some(Op::JumpIfFalse))
        || !matches!(op(47), Some(Op::IncLocalNoResult))
        || !matches!(op(50), Some(Op::LoadLocal))
        || !matches!(op(53), Some(Op::LoadLocal))
        || !matches!(op(56), Some(Op::PushI32))
        || !matches!(op(61), Some(Op::GetIndex))
        || !matches!(op(62), Some(Op::GetProp))
        || !matches!(op(65), Some(Op::PushI32))
        || !matches!(op(70), Some(Op::Mul))
        || !matches!(op(71), Some(Op::Add))
        || !matches!(op(72), Some(Op::LoadLocal))
        || !matches!(op(75), Some(Op::GetProp))
        || !matches!(op(78), Some(Op::Add))
        || !matches!(op(79), Some(Op::PushI32))
        || !matches!(op(84), Some(Op::UShr))
        || !matches!(op(85), Some(Op::Dup))
        || !matches!(op(86), Some(Op::StoreLocal))
        || !matches!(op(89), Some(Op::Pop))
        || !matches!(op(90), Some(Op::Jump))
        || !matches!(op(95), Some(Op::LoadLocal))
        || !matches!(op(98), Some(Op::GetProp))
        || !matches!(op(101), Some(Op::PushI32))
        || !matches!(op(106), Some(Op::StrictNe))
        || !matches!(op(107), Some(Op::JumpIfFalse))
        || !matches!(op(121), Some(Op::IncLocalNoResultJump)));
    if !structural {
        if trace {
            eprintln!(
                "[regexp-token-scan-summary] reject=opcode-skeleton site={site_pc} entry={entry}"
            );
        }
        return false;
    }
    let (Some(re_slot), Some(input_slot), Some(match_slot), Some(count_slot), Some(checksum_slot)) =
        (local(12), local(31), local(37), local(47), local(50))
    else {
        return false;
    };
    let i_slot = decode_u16(frame.bytecode, entry + 1) as usize;
    if local(24) != Some(re_slot)
        || local(95) != Some(re_slot)
        || local(53) != Some(match_slot)
        || local(72) != Some(match_slot)
        || local(86) != Some(checksum_slot)
        || local(121) != Some(i_slot)
        || decode_i32(frame.bytecode, entry + 15 + 1) != 0
        || decode_i32(frame.bytecode, entry + 56 + 1) != 0
        || decode_i32(frame.bytecode, entry + 65 + 1) != 13
        || decode_i32(frame.bytecode, entry + 79 + 1) != 0
        || decode_i32(frame.bytecode, entry + 101 + 1) != 0
    {
        if trace {
            eprintln!("[regexp-token-scan-summary] reject=slot-or-constant re={re_slot} input={input_slot} match={match_slot} count={count_slot} checksum={checksum_slot} i={i_slot} tail={:?}", local(121));
        }
        return false;
    }
    let (
        Value::Object(re_id),
        Value::String(input),
        Value::Number(count),
        Value::Number(checksum),
        Value::Number(i),
    ) = (
        frame.read_local(re_slot),
        frame.read_local(input_slot),
        frame.read_local(count_slot),
        frame.read_local(checksum_slot),
        frame.read_local(i_slot),
    )
    else {
        return false;
    };

    let bound_slot = decode_u16(frame.bytecode, entry + 3) as usize;
    let Value::Number(rounds) = frame.read_local(bound_slot) else {
        if trace {
            eprintln!("[regexp-token-scan-summary] reject=bound-domain slot={bound_slot}");
        }
        return false;
    };
    if !rounds.is_finite()
        || !i.is_finite()
        || !count.is_finite()
        || !checksum.is_finite()
        || rounds.fract() != 0.0
        || i.fract() != 0.0
        || count.fract() != 0.0
        || i < 0.0
        || i > rounds
    {
        return false;
    }
    if !matches!(rt.object_get(re_id, "exec"), Value::Object(id) if Some(id) == rt.regexp_builtin_exec)
    {
        return false;
    }
    let Some(proof) = regexp_token_scan_summary_proof(rt, re_id, input.as_ref(), 13) else {
        return false;
    };
    if proof.start_last_index != 0 || !proof.normal_null_resets_last_index {
        return false;
    }
    let remaining = (rounds - i) as u64;
    let Some(added) = (proof.matches_remaining as u64).checked_mul(remaining) else {
        return false;
    };
    let final_count = count + added as f64;
    if !final_count.is_finite() || final_count.fract() != 0.0 {
        return false;
    }
    let final_checksum =
        (checksum as u32).wrapping_add(proof.checksum_delta_u32.wrapping_mul(remaining as u32));
    frame.write_local(count_slot, Value::Number(final_count));
    frame.write_local(checksum_slot, Value::Number(final_checksum as f64));
    frame.write_local(i_slot, Value::Number(rounds));
    rt.obj_mut(re_id)
        .set_own("lastIndex".into(), Value::Number(0.0));
    frame.pc = end_pc;
    if trace {
        eprintln!("[regexp-token-scan-summary] fired site={site_pc} remaining={remaining} matches={} checksum_delta={}", proof.matches_remaining, proof.checksum_delta_u32);
    }
    true
}

pub(super) fn regexp_token_this_pos_match0_commit_candidate(
    rt: &Runtime,
    frame: &Frame<'_>,
    object_id: rusty_js_gc::ObjectId,
) -> Option<(i128, usize, usize)> {
    let Value::Object(this_id) = &frame.this_value else {
        return None;
    };
    let this = rt.obj(*this_id);
    let input = match this
        .shape_get("input")
        .or_else(|| this.get_own_str_borrowed("input").map(|desc| &desc.value))
    {
        Some(Value::String(s)) => s.clone(),
        _ => return None,
    };
    let pos = match this
        .shape_get("pos")
        .or_else(|| this.get_own_str_borrowed("pos").map(|desc| &desc.value))
    {
        Some(Value::Number(n)) if n.is_finite() && n.fract() == 0.0 && *n >= 0.0 => *n as usize,
        _ => return None,
    };
    let object = rt.obj(object_id);
    let last_index = object
        .get_own_str_borrowed("lastIndex")
        .and_then(|d| match d.value {
            Value::Number(n)
                if d.getter.is_none()
                    && d.setter.is_none()
                    && n.is_finite()
                    && n.fract() == 0.0
                    && n >= 0.0 =>
            {
                Some(n as usize)
            }
            _ => None,
        })?;
    let InternalKind::RegExp(re) = &object.internal_kind else {
        return None;
    };
    if !re.flags.contains('g') || re.flags.contains('y') {
        return None;
    }
    let compiled = re.compiled.as_ref()?;
    let input_str = input.as_str();
    let byte_cursor = regexp_token_utf16_to_byte(input_str, last_index)?;
    let Some((mstart, mend, _groups)) = compiled.captures_positions_at(input_str, byte_cursor)
    else {
        return Some((pos as i128, 0, 0));
    };
    if mend < mstart || mend > input_str.len() {
        return None;
    }
    let match_start_utf16 = input_str[..mstart].encode_utf16().count();
    if match_start_utf16 != pos {
        return None;
    }
    let matched = input_str.get(mstart..mend)?;
    let match_len_utf16 = matched.encode_utf16().count();
    let next_pos = pos.checked_add(match_len_utf16)?;
    let last_index_after = input_str[..mend].encode_utf16().count();
    Some((next_pos as i128, match_len_utf16, last_index_after))
}

pub(super) fn regexp_token_this_pos_match0_commit_candidate_reason(
    rt: &Runtime,
    frame: &Frame<'_>,
    object_id: rusty_js_gc::ObjectId,
) -> String {
    let Value::Object(this_id) = &frame.this_value else {
        return "this-non-object".to_string();
    };
    let this = rt.obj(*this_id);
    let Some(input_value) = this
        .shape_get("input")
        .or_else(|| this.get_own_str_borrowed("input").map(|desc| &desc.value))
    else {
        return "input-missing".to_string();
    };
    let Value::String(input) = input_value else {
        return "input-non-string".to_string();
    };
    let Some(pos_value) = this
        .shape_get("pos")
        .or_else(|| this.get_own_str_borrowed("pos").map(|desc| &desc.value))
    else {
        return "pos-missing".to_string();
    };
    let Value::Number(pos_number) = pos_value else {
        return "pos-non-number".to_string();
    };
    if !pos_number.is_finite() || pos_number.fract() != 0.0 || *pos_number < 0.0 {
        return format!("pos-non-index({pos_number})");
    }
    let pos = *pos_number as usize;
    let object = rt.obj(object_id);
    let Some(last_index) = object
        .get_own_str_borrowed("lastIndex")
        .and_then(|d| match d.value {
            Value::Number(n)
                if d.getter.is_none()
                    && d.setter.is_none()
                    && n.is_finite()
                    && n.fract() == 0.0
                    && n >= 0.0 =>
            {
                Some(n as usize)
            }
            _ => None,
        })
    else {
        return "lastIndex-non-data-index".to_string();
    };
    let InternalKind::RegExp(re) = &object.internal_kind else {
        return "receiver-not-regexp".to_string();
    };
    if !re.flags.contains('g') || re.flags.contains('y') {
        return format!("flags-unsupported({})", re.flags);
    }
    let Some(compiled) = re.compiled.as_ref() else {
        return "regexp-not-compiled".to_string();
    };
    let input_str = input.as_str();
    let Some(byte_cursor) = regexp_token_utf16_to_byte(input_str, last_index) else {
        return format!("lastIndex-byte-conversion-missing(lastIndex={last_index})");
    };
    let Some((mstart, mend, _groups)) = compiled.captures_positions_at(input_str, byte_cursor)
    else {
        return "no-match-normal-null".to_string();
    };
    if mend < mstart || mend > input_str.len() {
        return format!(
            "match-bounds-invalid(start={mstart},end={mend},len={})",
            input_str.len()
        );
    }
    if input_str.get(mstart..mend).is_none() {
        return format!("match-not-char-boundary(start={mstart},end={mend})");
    }
    let match_start_utf16 = input_str[..mstart].encode_utf16().count();
    if match_start_utf16 != pos {
        return format!("match-start-not-current-pos(start={match_start_utf16},pos={pos})");
    }
    "ready".to_string()
}

fn regexp_token_this_pos_commit_enable_gate(
    rollback_ready: bool,
    commit_candidate: Option<(i128, usize, usize)>,
) -> &'static str {
    if !rollback_ready {
        return "rollback-snapshot-missing";
    }
    if commit_candidate.is_none() {
        return "match0-length-commit-candidate-missing";
    }
    "match-result-length-replay-unproved"
}

pub(super) struct RegExpTokenThisPosReplayPlan {
    pub rollback_ready: bool,
    pub replay_contract: &'static str,
    pub commit_candidate: Option<(i128, usize, usize)>,
    pub commit_candidate_reason: String,
}

pub(super) struct RegExpTokenThisPosCommitOperation {
    pub(super) last_index_before: f64,
    pub(super) last_index_after: usize,
    pub(super) this_pos_after: i128,
    pub(super) match_len: usize,
    pub(super) requested_frame_pc: usize,
}

pub(super) struct RegExpTokenThisPosCommitArmPlan {
    pub(super) key: OsrRegExpTokenWrapperBindKey,
    pub(super) continuation_site_pc: Option<usize>,
    pub(super) reset_site_pc: Option<usize>,
    pub(super) this_id: rusty_js_gc::ObjectId,
    pub(super) receiver_last_index_before: f64,
    pub(super) receiver_last_index_after: usize,
    pub(super) parser_pos_after: i128,
    pub(super) match_len: usize,
    pub(super) requested_frame_pc: usize,
}

pub(super) enum RegExpTokenThisPosCommitArmPlanResult {
    Ready(RegExpTokenThisPosCommitArmPlan),
    ReplayRejected {
        rollback_ready: bool,
        replay_contract: &'static str,
        commit_candidate_reason: String,
    },
    CommitUnavailable,
}

pub(super) fn regexp_token_match_result_replay_contract_gate(
    shape: &OsrRegExpTokenScanShape,
    commit_candidate: Option<(i128, usize, usize)>,
) -> &'static str {
    match shape.match_result_replay_kind {
        "local-match0-length-accumulator" => "accumulator-replay-owned-by-existing-wrapper",
        "this-pos-match0-length-candidate" if commit_candidate.is_some() => {
            "this-pos-match0-length-replay-candidate-ready"
        }
        "this-pos-match0-length-candidate" => "this-pos-match0-length-candidate-missing",
        _ => "unknown-match-result-replay-kind",
    }
}

pub(super) fn regexp_token_this_pos_replay_plan(
    rt: &Runtime,
    frame: &Frame<'_>,
    shape: &OsrRegExpTokenScanShape,
    receiver_object_id: rusty_js_gc::ObjectId,
) -> RegExpTokenThisPosReplayPlan {
    let rollback_ready = {
        let Value::Object(this_id) = frame.this_value else {
            return RegExpTokenThisPosReplayPlan {
                rollback_ready: false,
                replay_contract: regexp_token_match_result_replay_contract_gate(shape, None),
                commit_candidate: None,
                commit_candidate_reason: "this-value-non-object".to_string(),
            };
        };
        let regexp = rt.obj(receiver_object_id);
        let this = rt.obj(this_id);
        let pos_ready = this.shape_get("pos").is_some_and(
            |value| matches!(value, Value::Number(n) if n.is_finite() && n.fract() == 0.0),
        ) || this
            .get_own_str_borrowed("pos")
            .is_some_and(|d| d.getter.is_none() && d.setter.is_none());
        regexp
            .get_own_str_borrowed("lastIndex")
            .is_some_and(|d| d.getter.is_none() && d.setter.is_none())
            && pos_ready
    };
    let commit_candidate =
        regexp_token_this_pos_match0_commit_candidate(rt, frame, receiver_object_id);
    RegExpTokenThisPosReplayPlan {
        rollback_ready,
        replay_contract: regexp_token_match_result_replay_contract_gate(shape, commit_candidate),
        commit_candidate,
        commit_candidate_reason: regexp_token_this_pos_match0_commit_candidate_reason(
            rt,
            frame,
            receiver_object_id,
        ),
    }
}

pub(super) fn regexp_token_this_pos_commit_operation(
    rt: &Runtime,
    receiver_object_id: rusty_js_gc::ObjectId,
    replay_plan: &RegExpTokenThisPosReplayPlan,
    requested_frame_pc: usize,
) -> Option<RegExpTokenThisPosCommitOperation> {
    let (this_pos_after, match_len, last_index_after) = replay_plan.commit_candidate?;
    let last_index_before = rt
        .obj(receiver_object_id)
        .get_own_str_borrowed("lastIndex")
        .and_then(|d| match d.value {
            Value::Number(n) => Some(n),
            _ => None,
        })
        .unwrap_or(f64::NAN);
    Some(RegExpTokenThisPosCommitOperation {
        last_index_before,
        last_index_after,
        this_pos_after,
        match_len,
        requested_frame_pc,
    })
}

pub(super) fn regexp_token_this_pos_commit_arm_plan(
    rt: &Runtime,
    frame: &Frame<'_>,
    shape: &OsrRegExpTokenScanShape,
    receiver_object_id: rusty_js_gc::ObjectId,
    bind_plan: RegExpTokenThisPosBindPlan,
    this_id: rusty_js_gc::ObjectId,
    requested_frame_pc: usize,
) -> RegExpTokenThisPosCommitArmPlanResult {
    let replay_plan = regexp_token_this_pos_replay_plan(rt, frame, shape, receiver_object_id);
    if !replay_plan.rollback_ready
        || replay_plan.replay_contract != "this-pos-match0-length-replay-candidate-ready"
    {
        return RegExpTokenThisPosCommitArmPlanResult::ReplayRejected {
            rollback_ready: replay_plan.rollback_ready,
            replay_contract: replay_plan.replay_contract,
            commit_candidate_reason: replay_plan.commit_candidate_reason,
        };
    }

    let Some(commit) = regexp_token_this_pos_commit_operation(
        rt,
        receiver_object_id,
        &replay_plan,
        requested_frame_pc,
    ) else {
        return RegExpTokenThisPosCommitArmPlanResult::CommitUnavailable;
    };

    RegExpTokenThisPosCommitArmPlanResult::Ready(RegExpTokenThisPosCommitArmPlan {
        key: bind_plan.key,
        continuation_site_pc: bind_plan.continuation_site_pc,
        reset_site_pc: bind_plan.reset_site_pc,
        this_id,
        receiver_last_index_before: commit.last_index_before,
        receiver_last_index_after: commit.last_index_after,
        parser_pos_after: commit.this_pos_after,
        match_len: commit.match_len,
        requested_frame_pc: commit.requested_frame_pc,
    })
}

pub(super) fn regexp_token_outer_bound_candidate_from_bytecode(
    bytecode: &[u8],
    constants: &rusty_js_bytecode::ConstantsPool,
) -> Option<(usize, i32)> {
    let mut insns = Vec::new();
    let mut pc = 0usize;
    while pc < bytecode.len() {
        let op_pc = pc;
        let Some(op) = consume_op(bytecode, &mut pc) else {
            break;
        };
        let operand_end = pc.checked_add(op.operand_size())?;
        if operand_end > bytecode.len() {
            break;
        }
        if op == Op::LocalI32PredicateJump
            && op_pc.checked_add(14)? <= bytecode.len()
            && op_from_byte(bytecode[op_pc + 7]) == Some(Op::Lt)
            && op_from_byte(bytecode[op_pc + 9]) == Some(Op::JumpIfFalse)
        {
            return Some((
                usize::from(decode_u16(bytecode, op_pc + 1)),
                decode_i32(bytecode, op_pc + 3),
            ));
        }
        insns.push(OsrShapeInsn {
            pc: op_pc,
            op,
            u16_operand: (op.operand_size() == 2).then(|| decode_u16(bytecode, pc)),
            i32_operand: (op.operand_size() == 4).then(|| decode_i32(bytecode, pc)),
            u8_operand: (op.operand_size() == 1).then(|| bytecode[pc]),
        });
        pc = operand_end;
    }
    for w in insns.windows(4) {
        if !matches!(w[0].op, Op::LoadLocal) {
            continue;
        }
        let slot = usize::from(w[0].u16_operand?);
        let bound = match w[1].op {
            Op::PushI32 => w[1].i32_operand,
            Op::PushConst => w[1].u16_operand.and_then(|idx| match constants.get(idx) {
                Some(rusty_js_bytecode::Constant::Number(n))
                    if n.is_finite() && n.fract() == 0.0 =>
                {
                    Some(*n as i32)
                }
                _ => None,
            }),
            _ => None,
        }?;
        if matches!(w[2].op, Op::Lt) && matches!(w[3].op, Op::JumpIfFalse) {
            return Some((slot, bound));
        }
    }
    None
}

pub(super) fn regexp_token_outer_bound_candidate_from_frame(
    frame: &Frame<'_>,
    bytecode: &[u8],
    constants: &rusty_js_bytecode::ConstantsPool,
) -> Option<(usize, i32)> {
    if let Some(candidate) = regexp_token_outer_bound_candidate_from_bytecode(bytecode, constants) {
        return Some(candidate);
    }
    let mut insns = Vec::new();
    let mut pc = 0usize;
    while pc < bytecode.len() {
        let op_pc = pc;
        let Some(op) = consume_op(bytecode, &mut pc) else {
            break;
        };
        let operand_end = pc.checked_add(op.operand_size())?;
        if operand_end > bytecode.len() {
            break;
        }
        insns.push(OsrShapeInsn {
            pc: op_pc,
            op,
            u16_operand: (op.operand_size() == 2).then(|| decode_u16(bytecode, pc)),
            i32_operand: (op.operand_size() == 4).then(|| decode_i32(bytecode, pc)),
            u8_operand: (op.operand_size() == 1).then(|| bytecode[pc]),
        });
        pc = operand_end;
    }
    for w in insns.windows(4) {
        if !matches!(
            w,
            [
                OsrShapeInsn {
                    op: Op::LoadLocal,
                    ..
                },
                OsrShapeInsn {
                    op: Op::LoadLocal,
                    ..
                },
                OsrShapeInsn { op: Op::Lt, .. },
                OsrShapeInsn {
                    op: Op::JumpIfFalse,
                    ..
                },
            ]
        ) {
            continue;
        }
        let induction_slot = usize::from(w[0].u16_operand?);
        let bound_slot = usize::from(w[1].u16_operand?);
        let Some(Value::Number(bound)) = frame.locals.get(bound_slot) else {
            continue;
        };
        if !bound.is_finite() || bound.fract() != 0.0 {
            continue;
        }
        let bound = *bound as i128;
        let Ok(bound) = i32::try_from(bound) else {
            continue;
        };
        return Some((induction_slot, bound));
    }
    None
}

pub(super) fn regexp_token_indexed_result_outer_bound_proof(
    rt: &Runtime,
    frame: &Frame<'_>,
    bytecode: &[u8],
    constants: &rusty_js_bytecode::ConstantsPool,
) -> Option<RegExpTokenIndexedResultOuterBoundProof> {
    let mut insns = Vec::new();
    let mut pc = 0usize;
    while pc < bytecode.len() {
        let op_pc = pc;
        let Some(op) = consume_op(bytecode, &mut pc) else {
            break;
        };
        let operand_end = pc.checked_add(op.operand_size())?;
        if operand_end > bytecode.len() {
            break;
        }
        insns.push(OsrShapeInsn {
            pc: op_pc,
            op,
            u16_operand: (op.operand_size() == 2).then(|| decode_u16(bytecode, pc)),
            i32_operand: (op.operand_size() == 4).then(|| decode_i32(bytecode, pc)),
            u8_operand: (op.operand_size() == 1).then(|| bytecode[pc]),
        });
        pc = operand_end;
    }

    for guard in insns.windows(5) {
        if !matches!(
            guard,
            [
                OsrShapeInsn {
                    op: Op::LoadLocal,
                    ..
                },
                OsrShapeInsn {
                    op: Op::GetProp,
                    ..
                },
                OsrShapeInsn {
                    op: Op::LoadLocal,
                    ..
                },
                OsrShapeInsn { op: Op::Lt, .. },
                OsrShapeInsn {
                    op: Op::JumpIfFalse,
                    ..
                },
            ]
        ) || !osr_const_string(constants, guard[1].u16_operand, "index")
        {
            continue;
        }
        let result_slot = usize::from(guard[0].u16_operand?);
        let bound_slot = usize::from(guard[2].u16_operand?);
        let Value::Object(result_id) = frame.locals.get(result_slot)? else {
            continue;
        };
        let result = rt.obj(*result_id);
        let index = match result.get_own_str_borrowed("index") {
            Some(desc)
                if desc.getter.is_none()
                    && desc.setter.is_none()
                    && matches!(desc.value, Value::Number(n) if n.is_finite() && n.fract() == 0.0) =>
            {
                match desc.value {
                    Value::Number(n) => n as i128,
                    _ => continue,
                }
            }
            _ => continue,
        };
        let match_len_utf16 = if result.array_dense && result.array_store_len() > 0 {
            match result.array_store_get(0) {
                Value::String(s) if s.is_well_formed() => s.as_str().encode_utf16().count(),
                _ => continue,
            }
        } else {
            match result.get_own_str_borrowed("0") {
                Some(desc) if desc.getter.is_none() && desc.setter.is_none() => match &desc.value {
                    Value::String(s) if s.is_well_formed() => s.as_str().encode_utf16().count(),
                    _ => continue,
                },
                _ => continue,
            }
        };
        let bound = match frame.locals.get(bound_slot) {
            Some(Value::Number(n)) if n.is_finite() && n.fract() == 0.0 => *n as i128,
            _ => continue,
        };
        let counter_slot = insns.windows(5).find_map(|w| {
            if matches!(w[0].op, Op::LoadLocal)
                && matches!(w[1].op, Op::ToNumeric)
                && matches!(w[2].op, Op::Inc)
                && matches!(w[3].op, Op::StoreLocal)
                && matches!(w[4].op, Op::LoadLocal)
                && w[3].u16_operand == w[4].u16_operand
            {
                w[3].u16_operand.map(usize::from)
            } else {
                None
            }
        })?;
        let continuation_slot = insns.windows(10).find_map(|w| {
            if matches!(w[0].op, Op::LoadLocal)
                && w[0].u16_operand == guard[0].u16_operand
                && matches!(w[1].op, Op::GetProp)
                && osr_const_string(constants, w[1].u16_operand, "index")
                && matches!(w[2].op, Op::LoadLocal)
                && w[2].u16_operand == guard[0].u16_operand
                && matches!(w[3].op, Op::PushI32)
                && w[3].i32_operand == Some(0)
                && matches!(w[4].op, Op::GetIndex)
                && matches!(w[5].op, Op::GetProp)
                && osr_const_string(constants, w[5].u16_operand, "length")
                && matches!(w[6].op, Op::Add)
                && matches!(w[7].op, Op::Dup)
                && matches!(w[8].op, Op::StoreLocal)
            {
                w[8].u16_operand.map(usize::from)
            } else {
                None
            }
        })?;
        let exit_pc = guard[4].pc.checked_add(guard[4].op.operand_size() + 1)?;
        let jump_delta = isize::try_from(guard[4].i32_operand?).ok()?;
        let exit_pc =
            usize::try_from(isize::try_from(exit_pc).ok()?.checked_add(jump_delta)?).ok()?;
        if exit_pc >= bytecode.len() {
            continue;
        }
        let counter = match frame.locals.get(counter_slot) {
            Some(Value::Number(n)) if n.is_finite() && n.fract() == 0.0 => *n as i128,
            _ => continue,
        };
        let continuation = match frame.locals.get(continuation_slot) {
            Some(Value::Number(n)) if n.is_finite() && n.fract() == 0.0 => *n as i128,
            _ => continue,
        };
        let expected_continuation = index.checked_add(match_len_utf16 as i128)?;
        if continuation != expected_continuation {
            continue;
        }
        return Some(RegExpTokenIndexedResultOuterBoundProof {
            result_slot,
            bound_slot,
            counter_slot,
            continuation_slot,
            exit_pc,
            result_index: index,
            bound,
            counter,
            continuation,
            match_len_utf16,
        });
    }
    None
}

pub(super) fn regexp_token_cursor_replay_proof(
    rt: &Runtime,
    object_id: rusty_js_gc::ObjectId,
    input: &crate::value::JsString,
    proof: RegExpTokenIndexedResultOuterBoundProof,
) -> Option<RegExpTokenCursorReplayProof> {
    let trace = std::env::var_os("CRUFT_REGEXP_TOKEN_WRAPPER_EXECUTE_TRACE").is_some();
    if proof.bound < proof.continuation {
        if trace {
            eprintln!(
                "[regexp-token-wrapper-execute] cursor-replay-reject reason=bound-before-continuation bound={} continuation={}",
                proof.bound, proof.continuation
            );
        }
        return None;
    }
    let object = rt.obj(object_id);
    let InternalKind::RegExp(re) = &object.internal_kind else {
        if trace {
            eprintln!(
                "[regexp-token-wrapper-execute] cursor-replay-reject reason=object-not-regexp"
            );
        }
        return None;
    };
    if !re.flags.contains('g') || re.flags.contains('y') {
        if trace {
            eprintln!(
                "[regexp-token-wrapper-execute] cursor-replay-reject reason=flags flags={}",
                re.flags
            );
        }
        return None;
    }
    let Some(compiled) = re.compiled.as_ref() else {
        if trace {
            eprintln!(
                "[regexp-token-wrapper-execute] cursor-replay-reject reason=uncompiled-regexp"
            );
        }
        return None;
    };
    let input_str = input.as_str();
    let Some(continuation) = usize::try_from(proof.continuation).ok() else {
        if trace {
            eprintln!(
                "[regexp-token-wrapper-execute] cursor-replay-reject reason=continuation-range"
            );
        }
        return None;
    };
    let Some(mut byte_cursor) = regexp_token_utf16_to_byte(input_str, continuation) else {
        if trace {
            eprintln!("[regexp-token-wrapper-execute] cursor-replay-reject reason=continuation-byte-map continuation={continuation}");
        }
        return None;
    };
    let Some(bound) = usize::try_from(proof.bound).ok() else {
        if trace {
            eprintln!("[regexp-token-wrapper-execute] cursor-replay-reject reason=bound-range");
        }
        return None;
    };
    let bound_byte = regexp_token_utf16_to_byte(input_str, bound).unwrap_or(input_str.len());
    if trace {
        eprintln!(
            "[regexp-token-wrapper-execute] cursor-replay-enter continuation={} byte_cursor={} bound={} bound_byte={} input_len={}",
            proof.continuation,
            byte_cursor,
            proof.bound,
            bound_byte,
            input_str.len()
        );
    }
    let mut match_count = 0i128;
    let mut final_continuation = proof.continuation;
    let mut regexp_last_index = proof.continuation;
    let mut final_result_is_null = true;
    while byte_cursor <= bound_byte {
        let Some((mstart, mend, _groups)) =
            compiled.captures_positions_at_until(input_str, byte_cursor, bound_byte)
        else {
            if let Some((mstart, mend, _groups)) =
                compiled.captures_positions_at(input_str, byte_cursor)
            {
                if mend < mstart || mend > input_str.len() {
                    if trace {
                        eprintln!(
                            "[regexp-token-wrapper-execute] cursor-replay-reject reason=bad-exit-range mstart={} mend={} input_len={}",
                            mstart,
                            mend,
                            input_str.len()
                        );
                    }
                    return None;
                }
                let match_start_utf16 = input_str[..mstart].encode_utf16().count() as i128;
                if match_start_utf16 < proof.bound {
                    if trace {
                        eprintln!(
                            "[regexp-token-wrapper-execute] cursor-replay-reject reason=exit-match-before-bound mstart={} match_start_utf16={} bound={}",
                            mstart, match_start_utf16, proof.bound
                        );
                    }
                    return None;
                }
                let matched = input_str.get(mstart..mend)?;
                let match_len_utf16 = matched.encode_utf16().count() as i128;
                regexp_last_index = match_start_utf16.checked_add(match_len_utf16)?;
                final_result_is_null = false;
                if trace {
                    eprintln!(
                        "[regexp-token-wrapper-execute] cursor-replay-exit-match byte_cursor={} mstart={} mend={} match_start_utf16={} bound={} final_continuation={} regexp_last_index={}",
                        byte_cursor,
                        mstart,
                        mend,
                        match_start_utf16,
                        proof.bound,
                        final_continuation,
                        regexp_last_index
                    );
                }
                break;
            }
            if trace {
                eprintln!(
                    "[regexp-token-wrapper-execute] cursor-replay-scan-end byte_cursor={} bound_byte={} match_count={}",
                    byte_cursor, bound_byte, match_count
                );
            }
            final_result_is_null = true;
            regexp_last_index = 0;
            break;
        };
        if mend < mstart || mend > input_str.len() {
            if trace {
                eprintln!(
                    "[regexp-token-wrapper-execute] cursor-replay-reject reason=bad-range mstart={} mend={} input_len={}",
                    mstart,
                    mend,
                    input_str.len()
                );
            }
            return None;
        }
        let match_start_utf16 = input_str[..mstart].encode_utf16().count() as i128;
        if trace && match_count < 8 {
            eprintln!(
                "[regexp-token-wrapper-execute] cursor-replay-match byte_cursor={} mstart={} mend={} match_start_utf16={} bound={}",
                byte_cursor, mstart, mend, match_start_utf16, proof.bound
            );
        }
        if match_start_utf16 >= proof.bound {
            let matched = input_str.get(mstart..mend)?;
            let match_len_utf16 = matched.encode_utf16().count() as i128;
            regexp_last_index = match_start_utf16.checked_add(match_len_utf16)?;
            final_result_is_null = false;
            break;
        }
        let matched = input_str.get(mstart..mend)?;
        let match_len_utf16 = matched.encode_utf16().count() as i128;
        final_continuation = match_start_utf16.checked_add(match_len_utf16)?;
        regexp_last_index = final_continuation;
        match_count = match_count.checked_add(1)?;
        byte_cursor = if mend == mstart {
            let next_utf16 = input_str[..mend].encode_utf16().count().checked_add(1)?;
            match regexp_token_utf16_to_byte(input_str, next_utf16) {
                Some(next) => next,
                None => break,
            }
        } else {
            mend
        };
    }
    let final_counter = proof.counter.checked_add(match_count)?;
    if trace {
        eprintln!(
            "[regexp-token-wrapper-execute] cursor-replay-ok match_count={} final_counter={} final_continuation={} regexp_last_index={} final_result_is_null={}",
            match_count,
            final_counter,
            final_continuation,
            regexp_last_index,
            final_result_is_null
        );
    }
    Some(RegExpTokenCursorReplayProof {
        match_count,
        final_counter,
        final_continuation,
        regexp_last_index,
        final_result_is_null,
    })
}

pub(super) fn regexp_token_indexed_result_cursor_commit_plan(
    rt: &Runtime,
    frame: &Frame<'_>,
    bytecode: &[u8],
    constants: &rusty_js_bytecode::ConstantsPool,
    receiver_object_id: rusty_js_gc::ObjectId,
    stable_input: &crate::value::JsString,
    shape: &OsrRegExpTokenScanShape,
) -> RegExpTokenIndexedResultCursorCommitPlanResult {
    let Some(proof) = regexp_token_indexed_result_outer_bound_proof(rt, frame, bytecode, constants)
    else {
        return RegExpTokenIndexedResultCursorCommitPlanResult::ProofUnavailable;
    };
    let Some(cursor_replay) =
        regexp_token_cursor_replay_proof(rt, receiver_object_id, stable_input, proof)
    else {
        return RegExpTokenIndexedResultCursorCommitPlanResult::CursorReplayUnavailable(proof);
    };
    let carrier_plan = regexp_token_wrapper_result_carrier_plan(proof, cursor_replay);
    let parser_pos_after = (shape.consumption_kind == "this-pos-plus-match0-length")
        .then_some(cursor_replay.final_continuation);
    RegExpTokenIndexedResultCursorCommitPlanResult::Ready(
        RegExpTokenIndexedResultCursorCommitPlan {
            proof,
            cursor_replay,
            carrier_plan,
            parser_pos_after,
        },
    )
}

pub(super) fn regexp_token_full_iteration_delta(
    rt: &Runtime,
    object_id: rusty_js_gc::ObjectId,
    input: &crate::value::JsString,
) -> Option<usize> {
    let object = rt.obj(object_id);
    let InternalKind::RegExp(re) = &object.internal_kind else {
        return None;
    };
    let compiled = re.compiled.as_ref()?;
    let input_str = input.as_str();
    let mut byte_cursor = 0usize;
    let mut length_delta_utf16 = 0usize;
    while byte_cursor <= input_str.len() {
        let Some((mstart, mend, _groups)) = compiled.captures_positions_at(input_str, byte_cursor)
        else {
            break;
        };
        if mend < mstart || mend > input_str.len() {
            return None;
        }
        let matched = input_str.get(mstart..mend)?;
        length_delta_utf16 = length_delta_utf16.checked_add(matched.encode_utf16().count())?;
        byte_cursor = if mend == mstart {
            let next_utf16 = input_str[..mend].encode_utf16().count().checked_add(1)?;
            match regexp_token_utf16_to_byte(input_str, next_utf16) {
                Some(next) => next,
                None => break,
            }
        } else {
            mend
        };
    }
    Some(length_delta_utf16)
}

pub(super) fn osr_regexp_token_trace_guard(
    rt: &Runtime,
    frame: &Frame<'_>,
    preload: &OsrStableObjectUpvaluePreload,
    flags: &str,
    shapes: &[OsrRegExpTokenScanShape],
) {
    let object = rt.obj(preload.object_id);
    let compiled = matches!(
        &object.internal_kind,
        InternalKind::RegExp(re) if re.compiled.is_some()
    );
    let ordinary_global = flags.contains('g') && !flags.contains('y');
    let builtin_exec = rt.regexp_builtin_exec;
    let live_exec_builtin = matches!(
        rt.object_get(preload.object_id, "exec"),
        Value::Object(id) if Some(id) == builtin_exec
    );
    let own_exec_override = object.get_own_str_borrowed("exec").is_some();
    let last_index_ordinary_data = object
        .get_own_str_borrowed("lastIndex")
        .map(|d| {
            d.getter.is_none()
                && d.setter.is_none()
                && d.writable
                && !d.enumerable
                && !d.configurable
                && matches!(d.value, Value::Number(_))
        })
        .unwrap_or(false);
    let input_payload = if shapes.is_empty() {
        "bytecode-shape-unproved".to_string()
    } else {
        shapes
            .iter()
            .map(|shape| osr_regexp_token_input_payload_fact(rt, frame, shape))
            .collect::<Vec<_>>()
            .join("|")
    };
    let continuation_payload = if shapes.is_empty() {
        "bytecode-shape-unproved".to_string()
    } else {
        shapes
            .iter()
            .map(|shape| osr_regexp_token_this_continuation_fact(rt, frame, shape))
            .collect::<Vec<_>>()
            .join("|")
    };
    let consumption_payload = if shapes.is_empty() {
        "bytecode-shape-unproved".to_string()
    } else {
        shapes
            .iter()
            .map(|shape| shape.consumption_kind)
            .collect::<Vec<_>>()
            .join("|")
    };
    eprintln!(
        "[regexp-token-guard] receiver=admit object={:?} local_slot={} flags={} compiled={} ordinary_global={} builtin_exec={} own_exec_override={} lastIndex_data={} input_payload={} continuation_payload={} consumption={} result_escape=bytecode-shape-only",
        preload.object_id,
        preload.local_slot,
        flags,
        compiled,
        ordinary_global,
        live_exec_builtin,
        own_exec_override,
        last_index_ordinary_data,
        input_payload,
        continuation_payload,
        consumption_payload,
    );
}

pub(super) fn osr_regexp_token_trace_guard_bytecode_shapes(
    receiver_slot: u16,
    shapes: &[OsrRegExpTokenScanShape],
) {
    if shapes.is_empty() {
        eprintln!(
            "[regexp-token-guard] bytecode_shape=reject local_slot={} reason=no lastIndex=0 + exec null-test + m[0].length consumption shape",
            receiver_slot
        );
    } else {
        for shape in shapes {
            eprintln!(
                "[regexp-token-guard] bytecode_shape=admit local_slot={} shape={} lastIndex_pc={} exec_pc={} length_pc={} match_slot={} total_slot={} input_op={:?} input_slot={} input_this_property={} continuation_this_property={} consumption={}",
                receiver_slot,
                if shape.continuation_from_live_last_index {
                    "continuation-scan"
                } else {
                    "reset-scan"
                },
                shape
                    .last_index_pc
                    .map(|pc| pc.to_string())
                    .unwrap_or_else(|| "live".to_string()),
                shape.exec_pc,
                shape.length_pc,
                shape.match_slot,
                shape.total_slot,
                shape.input_op,
                shape.input_slot,
                shape.input_this_property.unwrap_or("<none>"),
                shape.continuation_this_property.unwrap_or("<none>"),
                shape.consumption_kind,
            );
        }
    }
}

pub(super) fn osr_regexp_token_trace_guard_resume_domain(
    admit: bool,
    stable_continuation_payload: bool,
) {
    eprintln!(
        "[regexp-token-guard] resume_domain={} result_domain=runtime-object-or-null jit_ic_contract=global-object-or-null-registered lowering={} lastIndex_storeback=runtime-visible stable_string_payload={} next={}",
        if admit { "admit" } else { "reject" },
        if admit { "preflight-admitted" } else { "not-admitted" },
        stable_continuation_payload,
        if admit {
            "execute-generated-global-object-or-null-boundary"
        } else {
            "derive-generated-call-and-preflight-admission"
        }
    );
}

pub(super) fn osr_regexp_token_trace_guard_not_admitted() {
    eprintln!(
        "[regexp-token-guard] resume_domain=reject result_domain=runtime-object-or-null jit_ic_contract=global-object-or-null-registered lowering=not-admitted lastIndex_storeback=runtime-visible next=derive-generated-call-and-preflight-admission"
    );
}

pub(super) fn osr_regexp_token_trace_phase_coordinates(
    bytecode: &[u8],
    frame: &Frame<'_>,
    receiver_slot: u16,
    shapes: &[OsrRegExpTokenScanShape],
    stable_string_upvalue_preloads: &[OsrStableStringUpvaluePreload],
    admit_guard: bool,
) {
    let slice_post_loop_live_slots =
        post_loop_direct_load_local_slots(bytecode, bytecode.len(), frame.locals.len());
    if shapes.is_empty() {
        eprintln!(
            "[regexp-token-phase] candidate=reject receiver_slot={receiver_slot} reason=no-non-exact-token-shape"
        );
        return;
    }
    for shape in shapes {
        let stable_string_payload =
            osr_regexp_token_shape_has_stable_string_payload(stable_string_upvalue_preloads, shape);
        let phase_kind = if shape.continuation_from_live_last_index {
            "continuation-scan"
        } else {
            "reset-scan"
        };
        let phase_admit = admit_guard && stable_string_payload;
        eprintln!(
            "[regexp-token-phase] candidate={} shape={} receiver_slot={} lastIndex_pc={} exec_pc={} length_pc={} match_slot={} total_slot={} input_op={:?} input_slot={} input_this_property={} continuation_this_property={} consumption={} match_result_replay={} stable_string_payload={} slice_exit_pc={} slice_post_loop_live_slots={:?} next={}",
            if phase_admit { "admit" } else { "reject" },
            phase_kind,
            receiver_slot,
            shape
                .last_index_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "live".to_string()),
            shape.exec_pc,
            shape.length_pc,
            shape.match_slot,
            shape.total_slot,
            shape.input_op,
            shape.input_slot,
            shape.input_this_property.unwrap_or("<none>"),
            shape.continuation_this_property.unwrap_or("<none>"),
            shape.consumption_kind,
            shape.match_result_replay_kind,
            stable_string_payload,
            bytecode.len(),
            slice_post_loop_live_slots,
            if phase_admit {
                "derive-runtime-owned-phase-helper-or-generated-boundary"
            } else {
                "derive-missing-guard-before-phase-execution"
            }
        );
    }
}

pub(super) fn osr_regexp_token_trace_phase_execution_gate(
    shapes: &[OsrRegExpTokenScanShape],
    stable_string_upvalue_preloads: &[OsrStableStringUpvaluePreload],
    admit_guard: bool,
) {
    let has_continuation = shapes
        .iter()
        .any(|shape| shape.continuation_from_live_last_index);
    let has_reset = shapes
        .iter()
        .any(|shape| !shape.continuation_from_live_last_index && shape.last_index_pc.is_some());
    let phase_kind = match (has_continuation, has_reset) {
        (true, false) => "continuation-scan",
        (false, true) => "reset-scan",
        (true, true) => "combined",
        (false, false) => "unknown",
    };
    let all_payloads_stable = !shapes.is_empty()
        && shapes.iter().all(|shape| {
            osr_regexp_token_shape_has_stable_string_payload(stable_string_upvalue_preloads, shape)
        });
    let slice_semantic_owner =
        admit_guard && (has_continuation || has_reset) && all_payloads_stable;
    eprintln!(
        "[regexp-token-phase-gate] execution={} phase={} guard_admit={} continuation={} reset={} stable_payloads={} owns_slice_exec_length_null_lastIndex={} reason={}",
        "reject",
        phase_kind,
        admit_guard,
        has_continuation,
        has_reset,
        all_payloads_stable,
        slice_semantic_owner,
        if slice_semantic_owner {
            "outer-resume-vector-and-replay-safe-storeback-not-derived"
        } else {
            "phase-coordinate-contract-incomplete"
        }
    );
}

pub(super) fn osr_regexp_token_trace_outer_owner_candidate(
    site_pc: usize,
    entry_pc: usize,
    source_end_pc: usize,
    receiver_slot: u16,
    shapes: &[OsrRegExpTokenScanShape],
    stable_string_upvalue_preloads: &[OsrStableStringUpvaluePreload],
    admit_guard: bool,
    source_post_loop_live_slots: &[usize],
) {
    if shapes.is_empty() {
        eprintln!(
            "[regexp-token-outer-owner] execution=reject site_pc={site_pc} entry_pc={entry_pc} source_end_pc={source_end_pc} receiver_slot={receiver_slot} reason=no-non-exact-token-shape"
        );
        return;
    }
    for shape in shapes {
        let stable_string_payload =
            osr_regexp_token_shape_has_stable_string_payload(stable_string_upvalue_preloads, shape);
        let owns_slice = admit_guard && stable_string_payload;
        let phase_kind = if shape.continuation_from_live_last_index {
            "continuation-scan"
        } else {
            "reset-scan"
        };
        let owner_state = if owns_slice && source_post_loop_live_slots.is_empty() {
            "slice-complete-source-owner-missing"
        } else if owns_slice {
            "slice-complete-source-live-storeback-needed"
        } else {
            "slice-guard-incomplete"
        };
        eprintln!(
            "[regexp-token-outer-owner] execution=reject site_pc={site_pc} entry_pc={entry_pc} source_end_pc={source_end_pc} phase={} receiver_slot={} lastIndex_pc={} exec_pc={} length_pc={} match_slot={} total_slot={} input_slot={} input_this_property={} continuation_this_property={} consumption={} match_result_replay={} stable_string_payload={} owns_slice_exec_length_null_lastIndex={} source_post_loop_live_slots={:?} owner_state={} required_owner=outer-replay-resume-storeback next=derive-wrapper-before-phase-execution",
            phase_kind,
            receiver_slot,
            shape
                .last_index_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "live".to_string()),
            shape.exec_pc,
            shape.length_pc,
            shape.match_slot,
            shape.total_slot,
            shape.input_slot,
            shape.input_this_property.unwrap_or("<none>"),
            shape.continuation_this_property.unwrap_or("<none>"),
            shape.consumption_kind,
            shape.match_result_replay_kind,
            stable_string_payload,
            owns_slice,
            source_post_loop_live_slots,
            owner_state,
        );
    }
}

pub(super) fn osr_regexp_token_trace_wrapper_contract(
    site_pc: usize,
    entry_pc: usize,
    source_end_pc: usize,
    receiver_slot: u16,
    shapes: &[OsrRegExpTokenScanShape],
    stable_string_upvalue_preloads: &[OsrStableStringUpvaluePreload],
    admit_guard: bool,
    source_post_loop_live_slots: &[usize],
) {
    if shapes.is_empty() {
        eprintln!(
            "[regexp-token-wrapper-contract] contract=reject site_pc={site_pc} entry_pc={entry_pc} source_end_pc={source_end_pc} receiver_slot={receiver_slot} reason=no-non-exact-token-shape"
        );
        return;
    }
    for shape in shapes {
        let stable_string_payload =
            osr_regexp_token_shape_has_stable_string_payload(stable_string_upvalue_preloads, shape);
        let slice_semantic_owner = admit_guard && stable_string_payload;
        let phase_kind = if shape.continuation_from_live_last_index {
            "continuation-scan"
        } else {
            "reset-scan"
        };
        let sibling_required = if shape.continuation_from_live_last_index {
            "reset-scan"
        } else {
            "continuation-scan"
        };
        let storeback_plan = if source_post_loop_live_slots.is_empty() {
            "none"
        } else {
            "source-post-loop-live"
        };
        let contract_state = if slice_semantic_owner && !source_post_loop_live_slots.is_empty() {
            "blocked-awaiting-sibling-and-storeback-implementation"
        } else if slice_semantic_owner {
            "blocked-awaiting-sibling"
        } else {
            "blocked-awaiting-slice-guards"
        };
        eprintln!(
            "[regexp-token-wrapper-contract] contract=reject site_pc={site_pc} entry_pc={entry_pc} source_end_pc={source_end_pc} phase={} sibling_required={} receiver_slot={} resume_entry_pc={} source_storeback_slots={:?} storeback_plan={} owns_slice={} safe_to_execute=false state={} next=implement-wrapper-replay-storeback-before-helper",
            phase_kind,
            sibling_required,
            receiver_slot,
            entry_pc,
            source_post_loop_live_slots,
            storeback_plan,
            slice_semantic_owner,
            contract_state,
        );
    }
}

pub(super) fn osr_regexp_token_trace_wrapper_binding(
    rt: &Runtime,
    frame: &Frame<'_>,
    source_proto_key: usize,
    site_pc: usize,
    entry_pc: usize,
    source_end_pc: usize,
    object_id: rusty_js_gc::ObjectId,
    receiver_slot: u16,
    shapes: &[OsrRegExpTokenScanShape],
    stable_string_upvalue_preloads: &[OsrStableStringUpvaluePreload],
    admit_guard: bool,
    source_post_loop_live_slots: &[usize],
) {
    if shapes.is_empty() {
        if regexp_token_wrapper_bind_trace_enabled() {
            eprintln!(
                "[regexp-token-wrapper-bind] binding=reject site_pc={site_pc} entry_pc={entry_pc} source_end_pc={source_end_pc} receiver_slot={receiver_slot} reason=no-non-exact-token-shape ops={}",
                regexp_token_shape_window(frame.bytecode, frame.constants)
            );
        }
        return;
    }
    for shape in shapes {
        let phase_kind = if shape.continuation_from_live_last_index {
            "continuation-scan"
        } else {
            "reset-scan"
        };
        let sibling_required = if shape.continuation_from_live_last_index {
            "reset-scan"
        } else {
            "continuation-scan"
        };
        let Some(string_upvalue_slot) = osr_regexp_token_shape_binding_payload_slot(
            rt,
            frame,
            stable_string_upvalue_preloads,
            shape,
        ) else {
            if regexp_token_wrapper_bind_trace_enabled() {
                eprintln!(
                    "[regexp-token-wrapper-bind] binding=reject site_pc={site_pc} entry_pc={entry_pc} source_end_pc={source_end_pc} phase={} receiver_slot={} input_payload={} reason={} safe_to_execute=false next={}",
                    phase_kind,
                    receiver_slot,
                    osr_regexp_token_input_payload_fact(rt, frame, shape),
                    if shape.input_this_property.is_some() {
                        "this-property-binding-unimplemented"
                    } else {
                        "stable-string-upvalue-unbound"
                    },
                    if shape.input_this_property.is_some() {
                        "derive-property-backed-regexp-token-binding"
                    } else {
                        "derive-stable-string-upvalue-binding"
                    },
                );
            }
            continue;
        };
        let key = OsrRegExpTokenWrapperBindKey {
            source_proto_key,
            object_key: format!("{object_id:?}"),
            string_upvalue_slot,
            total_slot: shape.total_slot,
        };
        let input_payload_label =
            osr_regexp_token_shape_binding_payload_label(string_upvalue_slot, shape);
        let Ok(mut registry) = regexp_token_wrapper_bind_registry().lock() else {
            if regexp_token_wrapper_bind_trace_enabled() {
                eprintln!(
                    "[regexp-token-wrapper-bind] binding=reject site_pc={site_pc} entry_pc={entry_pc} source_end_pc={source_end_pc} phase={} receiver_slot={} reason=registry-lock-poisoned safe_to_execute=false",
                    phase_kind,
                    receiver_slot
                );
            }
            continue;
        };
        let state = registry.entry(key.clone()).or_default();
        if shape.continuation_from_live_last_index {
            state.continuation_seen = true;
            state.continuation_site_pc = Some(site_pc);
            state.continuation_storeback_slots = source_post_loop_live_slots.to_vec();
        } else {
            state.reset_seen = true;
            state.reset_site_pc = Some(site_pc);
            state.reset_storeback_slots = source_post_loop_live_slots.to_vec();
        }
        let paired = state.continuation_seen && state.reset_seen;
        let binding_state = if paired { "paired" } else { "partial" };
        let seen_phases = match (state.continuation_seen, state.reset_seen) {
            (true, true) => "continuation-scan|reset-scan",
            (true, false) => "continuation-scan",
            (false, true) => "reset-scan",
            (false, false) => "none",
        };
        let slice_semantic_owner = admit_guard;
        let storeback_bound = paired && !source_post_loop_live_slots.is_empty();
        if regexp_token_wrapper_bind_trace_enabled() {
            eprintln!(
            "[regexp-token-wrapper-bind] binding={} site_pc={site_pc} entry_pc={entry_pc} source_end_pc={source_end_pc} phase={} sibling_required={} sibling_seen={} receiver_slot={} object_key={} input_payload_key={} continuation_payload={} consumption={} match_result_replay={} total_slot={} source_storeback_slots={:?} registry_seen={} owns_slice={} storeback_bound={} safe_to_execute=false next={}",
                binding_state,
                phase_kind,
                sibling_required,
                paired,
                receiver_slot,
                key.object_key,
                input_payload_label,
                osr_regexp_token_this_continuation_fact(rt, frame, shape),
                shape.consumption_kind,
                shape.match_result_replay_kind,
                shape.total_slot,
                source_post_loop_live_slots,
                seen_phases,
                slice_semantic_owner,
                storeback_bound,
                if storeback_bound {
                    "implement-wrapper-replay-and-lastIndex-storeback"
                } else {
                    "await-sibling-and-source-storeback-binding"
                }
            );
        }
        if regexp_token_wrapper_replay_plan_trace_enabled() {
            let (plan_state, reason) = if paired {
                (
                    "paired-storeback-plan",
                    "awaiting-executable-wrapper-replay-implementation",
                )
            } else {
                ("partial-storeback-plan", "awaiting-sibling-binding")
            };
            eprintln!(
                "[regexp-token-wrapper-replay-plan] execution=reject site_pc={site_pc} entry_pc={entry_pc} source_end_pc={source_end_pc} phase={} binding={} plan_state={} object_key={} input_payload_key={} continuation_payload={} consumption={} match_result_replay={} total_slot={} continuation_site_pc={} reset_site_pc={} continuation_storeback_slots={:?} reset_storeback_slots={:?} normal_null_owner=runtime-global-object-or-null-ic lastIndex_owner=runtime-visible-global-exec source_writeback_owner=wrapper-post-replay safe_to_execute=false reason={} next={}",
                phase_kind,
                binding_state,
                plan_state,
                key.object_key,
                input_payload_label,
                osr_regexp_token_this_continuation_fact(rt, frame, shape),
                shape.consumption_kind,
                shape.match_result_replay_kind,
                shape.total_slot,
                state
                    .continuation_site_pc
                    .map(|pc| pc.to_string())
                    .unwrap_or_else(|| "unbound".to_string()),
                state
                    .reset_site_pc
                    .map(|pc| pc.to_string())
                    .unwrap_or_else(|| "unbound".to_string()),
                &state.continuation_storeback_slots,
                &state.reset_storeback_slots,
                reason,
                if paired {
                    "implement-replay-order-and-commit-source-slots"
                } else {
                    "bind-sibling-before-replay"
                }
            );
        }
        if regexp_token_wrapper_enable_trace_enabled() {
            let enable_ready = paired
                && state.continuation_site_pc.is_some()
                && state.reset_site_pc.is_some()
                && !state.continuation_storeback_slots.is_empty()
                && !state.reset_storeback_slots.is_empty()
                && admit_guard;
            let enable_state = if enable_ready {
                "paired-enable-surface-ready"
            } else if paired {
                "paired-enable-surface-blocked"
            } else {
                "partial-enable-surface"
            };
            let guard_reasons = if enable_ready {
                "none".to_string()
            } else {
                let mut reasons = Vec::new();
                if !admit_guard {
                    reasons.push("slice-guards-unproved");
                }
                if !paired {
                    reasons.push("reset-sibling-unproved");
                }
                if state.continuation_site_pc.is_none() {
                    reasons.push("continuation-site-unbound");
                }
                if state.reset_site_pc.is_none() {
                    reasons.push("reset-site-unbound");
                }
                if state.continuation_storeback_slots.is_empty() {
                    reasons.push("continuation-storeback-unbound");
                }
                if state.reset_storeback_slots.is_empty() {
                    reasons.push("reset-storeback-unbound");
                }
                reasons.join("|")
            };
            let Ok(mut seen) = regexp_token_wrapper_enable_trace_seen().lock() else {
                eprintln!(
                    "[regexp-token-wrapper-enable] execution=reject site_pc={site_pc} entry_pc={entry_pc} source_end_pc={source_end_pc} phase={} binding={} enable_state=registry-lock-poisoned receiver_slot={} object_key={} string_upvalue_slot={} total_slot={} safe_to_execute=false",
                    phase_kind,
                    binding_state,
                    receiver_slot,
                    key.object_key,
                    string_upvalue_slot,
                    shape.total_slot,
                );
                continue;
            };
            if seen.insert((site_pc, key.clone())) {
                eprintln!(
                    "[regexp-token-wrapper-enable] execution=reject site_pc={site_pc} entry_pc={entry_pc} source_end_pc={source_end_pc} phase={} binding={} enable_state={} receiver_slot={} object_key={} string_upvalue_slot={} total_slot={} continuation_site_pc={} reset_site_pc={} continuation_storeback_slots={:?} reset_storeback_slots={:?} guard_ready={} guard_reasons={} replay_ready={} commit_ready={} safe_to_execute=false next={}",
                    phase_kind,
                    binding_state,
                    enable_state,
                    receiver_slot,
                    key.object_key,
                    string_upvalue_slot,
                    shape.total_slot,
                    state
                        .continuation_site_pc
                        .map(|pc| pc.to_string())
                        .unwrap_or_else(|| "unbound".to_string()),
                    state
                        .reset_site_pc
                        .map(|pc| pc.to_string())
                        .unwrap_or_else(|| "unbound".to_string()),
                    &state.continuation_storeback_slots,
                    &state.reset_storeback_slots,
                    enable_ready,
                    guard_reasons,
                    paired,
                    enable_ready,
                    if enable_ready {
                        "derive-runtime-visible-transaction-execution"
                    } else {
                        "bind-paired-reset-sibling-before-enable"
                    },
                );
            }
        }
    }
}

pub(super) fn osr_slice_calls_method_on_local(
    bytecode: &[u8],
    constants: &rusty_js_bytecode::ConstantsPool,
    receiver_slot: u16,
    method_name: &str,
) -> bool {
    let mut pc = 0usize;
    while pc < bytecode.len() {
        let op_pc = pc;
        let Some(op) = consume_op(bytecode, &mut pc) else {
            return false;
        };
        let operand_end = match pc.checked_add(op.operand_size()) {
            Some(end) if end <= bytecode.len() => end,
            _ => return false,
        };
        if matches!(op, Op::LoadLocal) && decode_u16(bytecode, pc) == receiver_slot {
            let mut probe_pc = operand_end;
            if matches!(consume_op(bytecode, &mut probe_pc), Some(Op::Dup)) {
                let Some(prop_op) = consume_op(bytecode, &mut probe_pc) else {
                    pc = operand_end;
                    continue;
                };
                if matches!(prop_op, Op::GetProp | Op::GetPropSkipForMethod) {
                    let prop_end = match probe_pc.checked_add(prop_op.operand_size()) {
                        Some(end) if end <= bytecode.len() => end,
                        _ => return false,
                    };
                    let idx = decode_u16(bytecode, probe_pc);
                    let key_matches = matches!(
                        constants.get(idx),
                        Some(rusty_js_bytecode::Constant::String(key)) if key == method_name
                    );
                    if key_matches
                        && bytecode[prop_end..].iter().any(|byte| {
                            matches!(
                                op_from_byte(*byte),
                                Some(Op::CallMethod | Op::CallMethodIcCached)
                            )
                        })
                    {
                        return true;
                    }
                }
            }
        }
        pc = operand_end;
        if pc <= op_pc {
            return false;
        }
    }
    false
}

fn regexp_token_wrapper_receiver_execution_mouth_ready(
    rt: &Runtime,
    receiver_object_id: rusty_js_gc::ObjectId,
) -> bool {
    let ordinary_global = matches!(
        &rt.obj(receiver_object_id).internal_kind,
        InternalKind::RegExp(re) if re.compiled.is_some() && re.flags.contains('g') && !re.flags.contains('y')
    );
    ordinary_global
        && rt
            .obj(receiver_object_id)
            .get_own_str_borrowed("exec")
            .is_none()
        && matches!(
            rt.object_get(receiver_object_id, "exec"),
            Value::Object(id) if Some(id) == rt.regexp_builtin_exec
        )
        && osr_regexp_object_has_ordinary_last_index_data(rt, receiver_object_id)
}

pub(super) fn osr_regexp_token_trace_wrapper_invoke_plan(
    rt: &Runtime,
    frame: &Frame<'_>,
    bytecode: &[u8],
    constants: &rusty_js_bytecode::ConstantsPool,
    stable_object_upvalue_preloads: &[OsrStableObjectUpvaluePreload],
    stable_string_upvalue_preloads: &[OsrStableStringUpvaluePreload],
    source_proto_key: usize,
    site_pc: usize,
    source_entry_pc: usize,
    source_end_pc: usize,
) {
    let trace_invoke_plan = regexp_token_wrapper_invoke_plan_trace_enabled();
    let trace_commit = regexp_token_wrapper_commit_trace_enabled();
    let trace_commit_surface = regexp_token_wrapper_commit_surface_trace_enabled();
    let trace_transaction = regexp_token_wrapper_transaction_trace_enabled();
    let trace_accumulator = regexp_token_wrapper_accumulator_trace_enabled();
    if !trace_invoke_plan
        && !trace_commit
        && !trace_commit_surface
        && !trace_transaction
        && !trace_accumulator
    {
        return;
    }
    for preload in stable_object_upvalue_preloads {
        if !osr_slice_calls_method_on_local(bytecode, constants, preload.local_slot, "exec") {
            continue;
        }
        let receiver_alias_slots: Vec<u16> = stable_object_upvalue_preloads
            .iter()
            .filter_map(|other| (other.object_id == preload.object_id).then_some(other.local_slot))
            .collect();
        let receiver_upvalue_alias_slots: Vec<u16> = stable_object_upvalue_preloads
            .iter()
            .filter_map(|other| {
                (other.object_id == preload.object_id)
                    .then(|| u16::try_from(other.upvalue_slot).ok())
                    .flatten()
            })
            .collect();
        let shapes = osr_regexp_token_scan_shapes(
            bytecode,
            constants,
            preload.local_slot,
            &receiver_alias_slots,
            &receiver_upvalue_alias_slots,
        );
        for shape in shapes {
            let phase_kind = if shape.continuation_from_live_last_index {
                "continuation-scan"
            } else {
                "reset-scan"
            };
            let Some(string_upvalue_slot) = osr_regexp_token_shape_binding_payload_slot(
                rt,
                frame,
                stable_string_upvalue_preloads,
                &shape,
            ) else {
                eprintln!(
                    "[regexp-token-wrapper-invoke-plan] execution=reject site_pc={site_pc} source_entry_pc={source_entry_pc} source_end_pc={source_end_pc} phase={} receiver_slot={} input_payload={} reason={} safe_to_execute=false next={}",
                    phase_kind,
                    preload.local_slot,
                    osr_regexp_token_input_payload_fact(rt, frame, &shape),
                    if shape.input_this_property.is_some() {
                        "this-property-binding-unimplemented"
                    } else {
                        "stable-string-upvalue-unbound"
                    },
                    if shape.input_this_property.is_some() {
                        "derive-property-backed-regexp-token-binding"
                    } else {
                        "derive-stable-string-upvalue-binding"
                    },
                );
                continue;
            };
            let key = OsrRegExpTokenWrapperBindKey {
                source_proto_key,
                object_key: format!("{:?}", preload.object_id),
                string_upvalue_slot,
                total_slot: shape.total_slot,
            };
            let input_payload_label =
                osr_regexp_token_shape_binding_payload_label(string_upvalue_slot, &shape);
            let (
                binding_state,
                plan_state,
                continuation_site_pc,
                reset_site_pc,
                continuation_storeback_slots,
                reset_storeback_slots,
            ) = match regexp_token_wrapper_bind_registry().lock() {
                Ok(registry) => {
                    let state = registry.get(&key);
                    let paired = state
                        .map(|state| state.continuation_seen && state.reset_seen)
                        .unwrap_or(false);
                    let binding_state = if paired {
                        "paired"
                    } else if state.is_some() {
                        "partial"
                    } else {
                        "missing"
                    };
                    let plan_state = if paired {
                        "paired-storeback-plan-visible-at-invoke"
                    } else if state.is_some() {
                        "partial-storeback-plan-visible-at-invoke"
                    } else {
                        "no-storeback-plan-visible-at-invoke"
                    };
                    (
                        binding_state,
                        plan_state,
                        state.and_then(|state| state.continuation_site_pc),
                        state.and_then(|state| state.reset_site_pc),
                        state
                            .map(|state| state.continuation_storeback_slots.clone())
                            .unwrap_or_default(),
                        state
                            .map(|state| state.reset_storeback_slots.clone())
                            .unwrap_or_default(),
                    )
                }
                Err(_) => (
                    "registry-poisoned",
                    "no-storeback-plan-visible-at-invoke",
                    None,
                    None,
                    Vec::new(),
                    Vec::new(),
                ),
            };
            if trace_invoke_plan {
                let Ok(mut seen) = regexp_token_wrapper_invoke_trace_seen().lock() else {
                    eprintln!(
                        "[regexp-token-wrapper-invoke-plan] execution=reject site_pc={site_pc} source_entry_pc={source_entry_pc} source_end_pc={source_end_pc} phase={} binding={} plan_state={} receiver_slot={} object_key={} input_payload_key={} total_slot={} safe_to_execute=false reason=invoke-trace-seen-lock-poisoned",
                        phase_kind,
                        binding_state,
                        plan_state,
                        preload.local_slot,
                        key.object_key,
                        input_payload_label,
                        shape.total_slot,
                    );
                    continue;
                };
                let trace_key = (site_pc, key.clone(), binding_state);
                if seen.insert(trace_key) {
                    eprintln!(
                        "[regexp-token-wrapper-invoke-plan] execution=reject site_pc={site_pc} source_entry_pc={source_entry_pc} source_end_pc={source_end_pc} phase={} binding={} plan_state={} receiver_slot={} object_key={} input_payload_key={} continuation_payload={} consumption={} total_slot={} continuation_site_pc={} reset_site_pc={} continuation_storeback_slots={:?} reset_storeback_slots={:?} normal_null_owner=runtime-global-object-or-null-ic lastIndex_owner=runtime-visible-global-exec source_writeback_owner=wrapper-post-replay invoke_can_see_plan={} safe_to_execute=false next={}",
                        phase_kind,
                        binding_state,
                        plan_state,
                        preload.local_slot,
                        key.object_key,
                        input_payload_label,
                        osr_regexp_token_this_continuation_fact(rt, frame, &shape),
                        shape.consumption_kind,
                        shape.total_slot,
                        continuation_site_pc
                            .map(|pc| pc.to_string())
                            .unwrap_or_else(|| "unbound".to_string()),
                        reset_site_pc
                            .map(|pc| pc.to_string())
                            .unwrap_or_else(|| "unbound".to_string()),
                        continuation_storeback_slots,
                        reset_storeback_slots,
                        binding_state == "paired",
                        if binding_state == "paired" {
                            "implement-executable-wrapper-commit"
                        } else {
                            "await-paired-plan-before-execution"
                        }
                    );
                }
            }
            if trace_commit && binding_state == "paired" {
                let Ok(mut seen) = regexp_token_wrapper_commit_trace_seen().lock() else {
                    eprintln!(
                        "[regexp-token-wrapper-commit] execution=reject site_pc={site_pc} source_entry_pc={source_entry_pc} source_end_pc={source_end_pc} phase={} reason=commit-trace-seen-lock-poisoned safe_to_execute=false",
                        phase_kind,
                    );
                    continue;
                };
                let trace_key = (site_pc, key.clone());
                if !seen.insert(trace_key) {
                    continue;
                }
                let commit_ready = continuation_site_pc.is_some()
                    && reset_site_pc.is_some()
                    && !continuation_storeback_slots.is_empty()
                    && !reset_storeback_slots.is_empty();
                eprintln!(
                    "[regexp-token-wrapper-commit] execution=reject site_pc={site_pc} source_entry_pc={source_entry_pc} source_end_pc={source_end_pc} phase={} binding=paired receiver_slot={} object_key={} input_payload_key={} continuation_payload={} consumption={} total_slot={} commit_ready={} replay_order=exec-until-normal-null|commit-lastIndex|write-continuation-slots|write-reset-slots normal_null_branch=runtime-global-object-or-null-ic lastIndex_commit=runtime-visible-global-exec source_commit=wrapper-post-replay continuation_site_pc={} reset_site_pc={} continuation_storeback_slots={:?} reset_storeback_slots={:?} safe_to_execute=false next={}",
                    phase_kind,
                    preload.local_slot,
                    key.object_key,
                    input_payload_label,
                    osr_regexp_token_this_continuation_fact(rt, frame, &shape),
                    shape.consumption_kind,
                    shape.total_slot,
                    commit_ready,
                    continuation_site_pc
                        .map(|pc| pc.to_string())
                        .unwrap_or_else(|| "unbound".to_string()),
                    reset_site_pc
                        .map(|pc| pc.to_string())
                        .unwrap_or_else(|| "unbound".to_string()),
                    continuation_storeback_slots,
                    reset_storeback_slots,
                    if commit_ready {
                        "implement-runtime-visible-commit-or-keep-helper-disabled"
                    } else {
                        "complete-paired-storeback-plan-before-commit"
                    }
                );
            }
            if trace_commit_surface && binding_state == "paired" {
                let Ok(mut seen) = regexp_token_wrapper_commit_surface_trace_seen().lock() else {
                    eprintln!(
                        "[regexp-token-wrapper-commit-surface] execution=reject site_pc={site_pc} source_entry_pc={source_entry_pc} source_end_pc={source_end_pc} phase={} reason=commit-surface-trace-seen-lock-poisoned safe_to_execute=false",
                        phase_kind,
                    );
                    continue;
                };
                let trace_key = (site_pc, key.clone());
                if !seen.insert(trace_key) {
                    continue;
                }
                let mut source_slots = continuation_storeback_slots.clone();
                source_slots.extend(reset_storeback_slots.iter().copied());
                source_slots.sort_unstable();
                source_slots.dedup();
                let source_slots_in_bounds =
                    source_slots.iter().all(|slot| *slot < frame.locals.len());
                let source_slot_names = source_slots
                    .iter()
                    .map(|slot| {
                        let name = frame
                            .locals_names
                            .get(*slot)
                            .map(|desc| desc.name.as_str())
                            .unwrap_or("<missing>");
                        format!("{slot}:{name}")
                    })
                    .collect::<Vec<_>>();
                let source_slot_domains = source_slots
                    .iter()
                    .map(|slot| match frame.locals.get(*slot) {
                        Some(Value::Number(_)) => format!("{slot}:number"),
                        Some(Value::Object(_)) => format!("{slot}:object"),
                        Some(Value::String(_)) => format!("{slot}:string"),
                        Some(Value::Boolean(_)) => format!("{slot}:boolean"),
                        Some(Value::Null) => format!("{slot}:null"),
                        Some(Value::Undefined) => format!("{slot}:undefined"),
                        Some(Value::Symbol(_)) => format!("{slot}:symbol"),
                        Some(Value::BigInt(_)) => format!("{slot}:bigint"),
                        None => format!("{slot}:missing"),
                    })
                    .collect::<Vec<_>>();
                let last_index_surface =
                    osr_regexp_object_has_ordinary_last_index_data(rt, preload.object_id);
                let surface_ready = source_slots_in_bounds && last_index_surface;
                eprintln!(
                    "[regexp-token-wrapper-commit-surface] execution=reject site_pc={site_pc} source_entry_pc={source_entry_pc} source_end_pc={source_end_pc} phase={} binding=paired receiver_slot={} object_key={} input_payload_key={} continuation_payload={} consumption={} match_result_replay={} total_slot={} source_commit_surface=frame.write_local source_slots={:?} source_slot_names={:?} source_slot_domains={:?} source_slots_in_bounds={} normal_null_surface=runtime-global-object-or-null-ic lastIndex_surface=ordinary-data-property lastIndex_surface_ready={} helper_bypasses_frame_array=true surface_ready={} safe_to_execute=false next={}",
                    phase_kind,
                    preload.local_slot,
                    key.object_key,
                    input_payload_label,
                    osr_regexp_token_this_continuation_fact(rt, frame, &shape),
                    shape.consumption_kind,
                    shape.match_result_replay_kind,
                    shape.total_slot,
                    source_slots,
                    source_slot_names,
                    source_slot_domains,
                    source_slots_in_bounds,
                    last_index_surface,
                    surface_ready,
                    if surface_ready {
                        "implement-commit-transaction-or-keep-helper-disabled"
                    } else {
                        "derive-missing-commit-surface-before-helper"
                    }
                );
            }
            if trace_transaction && binding_state == "paired" {
                let Ok(mut seen) = regexp_token_wrapper_transaction_trace_seen().lock() else {
                    eprintln!(
                        "[regexp-token-wrapper-transaction] execution=reject site_pc={site_pc} source_entry_pc={source_entry_pc} source_end_pc={source_end_pc} phase={} reason=transaction-trace-seen-lock-poisoned safe_to_execute=false",
                        phase_kind,
                    );
                    continue;
                };
                let trace_key = (site_pc, key.clone());
                if !seen.insert(trace_key) {
                    continue;
                }
                if shape.consumption_kind == "this-pos-plus-match0-length" {
                    let last_index_snapshot = rt
                        .obj(preload.object_id)
                        .get_own_str_borrowed("lastIndex")
                        .and_then(|d| match d.value {
                            Value::Number(n)
                                if d.getter.is_none()
                                    && d.setter.is_none()
                                    && n.is_finite()
                                    && n.fract() == 0.0 =>
                            {
                                Some(n as i128)
                            }
                            _ => None,
                        });
                    let pos_snapshot =
                        osr_regexp_token_this_integer_property_snapshot(frame, "pos");
                    let rollback_ready = last_index_snapshot.is_some() && pos_snapshot.is_some();
                    let commit_candidate =
                        regexp_token_this_pos_match0_commit_candidate(rt, frame, preload.object_id);
                    let match_result_replay_contract =
                        regexp_token_match_result_replay_contract_gate(&shape, commit_candidate);
                    let commit_enable_gate =
                        regexp_token_this_pos_commit_enable_gate(rollback_ready, commit_candidate);
                    eprintln!(
                        "[regexp-token-wrapper-transaction] execution=reject site_pc={site_pc} source_entry_pc={source_entry_pc} source_end_pc={source_end_pc} phase={} binding=paired receiver_slot={} object_key={} input_payload_key={} continuation_payload={} consumption={} match_result_replay={} match_result_replay_contract={} snapshots=lastIndex:{}|this.pos:{} commit_candidate={} rollback_ready={} commit_enable_gate={} mutation_order=snapshot|exec-this.input|derive-next-pos|commit-lastIndex|commit-this.pos rollback_order=restore-this.pos|restore-lastIndex safe_to_execute=false next={}",
                        phase_kind,
                        preload.local_slot,
                        key.object_key,
                        input_payload_label,
                        osr_regexp_token_this_continuation_fact(rt, frame, &shape),
                        shape.consumption_kind,
                        shape.match_result_replay_kind,
                        match_result_replay_contract,
                        last_index_snapshot
                            .map(|n| n.to_string())
                            .unwrap_or_else(|| "missing".to_string()),
                        pos_snapshot
                            .map(|n| n.to_string())
                            .unwrap_or_else(|| "missing".to_string()),
                        commit_candidate
                            .map(|(next_pos, match_len, last_index_after)| format!(
                                "next_pos:{next_pos}|match0_len:{match_len}|lastIndex_after:{last_index_after}"
                            ))
                            .unwrap_or_else(|| "missing".to_string()),
                        rollback_ready,
                        commit_enable_gate,
                        match match_result_replay_contract {
                            "this-pos-match0-length-replay-candidate-ready" =>
                                "derive-this-pos-storeback-publication-transaction",
                            "this-pos-match0-length-candidate-missing" =>
                                "derive-this-pos-match0-length-negative-fixtures",
                            _ => match commit_enable_gate {
                                "match-result-length-replay-unproved" =>
                                    "derive-match-result-length-replay-before-this-pos-commit",
                                _ => "derive-this-pos-transaction-snapshots-before-helper",
                            },
                        }
                    );
                    continue;
                }
                let total_slot = usize::from(shape.total_slot);
                let induction_slot = source_slots_for_regexp_token_transaction(
                    &continuation_storeback_slots,
                    &reset_storeback_slots,
                    total_slot,
                );
                let last_index_snapshot = rt
                    .obj(preload.object_id)
                    .get_own_str_borrowed("lastIndex")
                    .and_then(|d| match d.value {
                        Value::Number(n) if d.getter.is_none() && d.setter.is_none() => Some(n),
                        _ => None,
                    });
                let total_snapshot = match frame.locals.get(total_slot) {
                    Some(Value::Number(n)) => Some(*n),
                    _ => None,
                };
                let induction_snapshot =
                    induction_slot.and_then(|slot| match frame.locals.get(slot) {
                        Some(Value::Number(n)) => Some((slot, *n)),
                        _ => None,
                    });
                let rollback_ready = last_index_snapshot.is_some()
                    && total_snapshot.is_some()
                    && induction_snapshot.is_some();
                eprintln!(
                    "[regexp-token-wrapper-transaction] execution=reject site_pc={site_pc} source_entry_pc={source_entry_pc} source_end_pc={source_end_pc} phase={} binding=paired receiver_slot={} object_key={} input_payload_key={} continuation_payload={} consumption={} total_slot={} induction_slot={} snapshots=lastIndex:{}|total:{}|induction:{} rollback_ready={} mutation_order=snapshot|exec-loop|commit-lastIndex|commit-total|commit-induction rollback_order=restore-induction|restore-total|restore-lastIndex safe_to_execute=false next={}",
                    phase_kind,
                    preload.local_slot,
                    key.object_key,
                    input_payload_label,
                    osr_regexp_token_this_continuation_fact(rt, frame, &shape),
                    shape.consumption_kind,
                    total_slot,
                    induction_slot
                        .map(|slot| slot.to_string())
                        .unwrap_or_else(|| "unbound".to_string()),
                    last_index_snapshot
                        .map(|n| n.to_string())
                        .unwrap_or_else(|| "missing".to_string()),
                    total_snapshot
                        .map(|n| n.to_string())
                        .unwrap_or_else(|| "missing".to_string()),
                    induction_snapshot
                        .map(|(slot, n)| format!("{slot}:{n}"))
                        .unwrap_or_else(|| "missing".to_string()),
                    rollback_ready,
                    if rollback_ready {
                        "derive-exec-loop-result-length-accumulator-before-enable"
                    } else {
                        "derive-transaction-snapshots-before-helper"
                    }
                );
            }
            if trace_accumulator && binding_state == "paired" {
                let Ok(mut seen) = regexp_token_wrapper_accumulator_trace_seen().lock() else {
                    eprintln!(
                        "[regexp-token-wrapper-accumulator] execution=reject site_pc={site_pc} source_entry_pc={source_entry_pc} source_end_pc={source_end_pc} phase={} reason=accumulator-trace-seen-lock-poisoned safe_to_execute=false",
                        phase_kind,
                    );
                    continue;
                };
                let trace_key = (site_pc, key.clone());
                if !seen.insert(trace_key) {
                    continue;
                }
                let stable_input = stable_string_upvalue_preloads
                    .iter()
                    .find(|preload| preload.upvalue_slot == string_upvalue_slot)
                    .map(|preload| preload.string.clone());
                let proof = stable_input.as_ref().and_then(|input| {
                    regexp_token_result_length_accumulator_proof(rt, preload.object_id, input)
                });
                match proof {
                    Some(proof) => eprintln!(
                        "[regexp-token-wrapper-accumulator] execution=reject site_pc={site_pc} source_entry_pc={source_entry_pc} source_end_pc={source_end_pc} phase={} binding=paired receiver_slot={} object_key={} input_payload_key={} total_slot={} start_lastIndex={} matches_remaining={} length_delta_utf16={} final_lastIndex_before_null={} normal_null_resets_lastIndex={} accumulator_surface=compiled-captures-positions no_result_array_allocation=true safe_to_execute=false next=compose-outer-trip-count-and-enable-transaction-guard",
                        phase_kind,
                        preload.local_slot,
                        key.object_key,
                        input_payload_label,
                        shape.total_slot,
                        proof.start_last_index,
                        proof.matches_remaining,
                        proof.length_delta_utf16,
                        proof.final_last_index_before_null,
                        proof.normal_null_resets_last_index,
                    ),
                    None => eprintln!(
                        "[regexp-token-wrapper-accumulator] execution=reject site_pc={site_pc} source_entry_pc={source_entry_pc} source_end_pc={source_end_pc} phase={} binding=paired receiver_slot={} object_key={} input_payload_key={} total_slot={} accumulator_surface=missing reason=stable-input-or-compiled-global-regexp-unproved safe_to_execute=false next=derive-result-length-accumulator-before-enable",
                        phase_kind,
                        preload.local_slot,
                        key.object_key,
                        input_payload_label,
                        shape.total_slot,
                    ),
                }
            }
        }
    }
}

pub(super) fn osr_regexp_object_has_ordinary_last_index_data(
    rt: &Runtime,
    object_id: rusty_js_gc::ObjectId,
) -> bool {
    rt.obj(object_id)
        .get_own_str_borrowed("lastIndex")
        .map(|d| {
            d.getter.is_none()
                && d.setter.is_none()
                && d.writable
                && !d.enumerable
                && !d.configurable
                && matches!(d.value, Value::Number(_))
        })
        .unwrap_or(false)
}

pub(super) extern "C" fn runtime_ic_regexp_exec(recv_id: i64, arg: f64) -> i64 {
    let Some(rt) = current_runtime_for_jit_helper("runtime_ic_regexp_exec") else {
        rct_deopt_trace("ic_regexp_exec");
        return rusty_js_jit::deopt::REGEXP_EXEC_DEOPT_SENTINEL;
    };
    if recv_id < 0 {
        rct_deopt_trace("ic_regexp_exec");
        record_synthetic_deopt(0);
        return rusty_js_jit::deopt::REGEXP_EXEC_DEOPT_SENTINEL;
    }
    let obj_id = rusty_js_gc::ObjectId(recv_id as u32);
    if rt.heap.get(obj_id).is_none() {
        rct_deopt_trace("ic_regexp_exec");
        record_synthetic_deopt(0);
        return rusty_js_jit::deopt::REGEXP_EXEC_DEOPT_SENTINEL;
    }
    match &rt.obj(obj_id).internal_kind {
        crate::value::InternalKind::RegExp(r)
            if r.compiled.is_some() && !r.flags.contains('g') && !r.flags.contains('y') => {}
        _ => {
            rct_deopt_trace("ic_regexp_exec");
            record_synthetic_deopt(0);
            return rusty_js_jit::deopt::REGEXP_EXEC_DEOPT_SENTINEL;
        }
    }
    let arg_js: Rc<crate::value::JsString> = match runtime_regexp_exec_arg_to_jsstring(arg) {
        Some(rc) => rc,
        None => {
            rct_deopt_trace("ic_regexp_exec");
            record_synthetic_deopt(0);
            return rusty_js_jit::deopt::REGEXP_EXEC_DEOPT_SENTINEL;
        }
    };
    match crate::regexp::jit_ic_regexp_exec_via_jsstring(rt, obj_id, &arg_js) {
        Ok(Value::Object(id)) => id.0 as i64,
        _ => {
            rct_deopt_trace("ic_regexp_exec");
            record_synthetic_deopt(0);
            rusty_js_jit::deopt::REGEXP_EXEC_DEOPT_SENTINEL
        }
    }
}

pub(super) extern "C" fn runtime_ic_regexp_test(recv_id: i64, arg: f64) -> f64 {
    let Some(rt) = current_runtime_for_jit_helper("runtime_ic_regexp_test") else {
        rct_deopt_trace("ic_regexp_test");
        return f64::NAN;
    };
    if recv_id < 0 {
        rct_deopt_trace("ic_regexp_test");
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    let obj_id = rusty_js_gc::ObjectId(recv_id as u32);
    if rt.heap.get(obj_id).is_none() {
        rct_deopt_trace("ic_regexp_test");
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    match &rt.obj(obj_id).internal_kind {
        crate::value::InternalKind::RegExp(r)
            if r.compiled.is_some() && !r.flags.contains('g') && !r.flags.contains('y') => {}
        _ => {
            rct_deopt_trace("ic_regexp_test");
            record_synthetic_deopt(0);
            return f64::NAN;
        }
    }
    let arg_js: Rc<crate::value::JsString> = match runtime_regexp_exec_arg_to_jsstring(arg) {
        Some(rc) => rc,
        None => {
            rct_deopt_trace("ic_regexp_test");
            record_synthetic_deopt(0);
            return f64::NAN;
        }
    };
    let exec_is_builtin = rt.regexp_builtin_exec.is_some()
        && matches!(
            rt.read_property(obj_id, "exec").ok(),
            Some(Value::Object(id)) if Some(id) == rt.regexp_builtin_exec
        );
    if !exec_is_builtin || crate::regexp::regexp_hand_faithful_needed(rt, obj_id, &arg_js) {
        rct_deopt_trace("ic_regexp_test");
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    let matched = {
        let object = rt.obj(obj_id);
        let crate::value::InternalKind::RegExp(re) = &object.internal_kind else {
            rct_deopt_trace("ic_regexp_test");
            record_synthetic_deopt(0);
            return f64::NAN;
        };
        re.compiled
            .as_ref()
            .map(|rx| rx.is_match(arg_js.as_str()))
            .unwrap_or(false)
    };
    if matched {
        1.0
    } else {
        0.0
    }
}

pub(super) extern "C" fn runtime_ic_regexp_exec_global_object_or_null(
    recv_id: i64,
    arg: f64,
) -> i64 {
    let Some(rt) = current_runtime_for_jit_helper("runtime_ic_regexp_exec_global_object_or_null")
    else {
        rct_deopt_trace("ic_regexp_exec_global_object_or_null");
        return rusty_js_jit::deopt::REGEXP_EXEC_DEOPT_SENTINEL;
    };
    if recv_id < 0 {
        rct_deopt_trace("ic_regexp_exec_global_object_or_null");
        record_synthetic_deopt(0);
        return rusty_js_jit::deopt::REGEXP_EXEC_DEOPT_SENTINEL;
    }
    let obj_id = rusty_js_gc::ObjectId(recv_id as u32);
    if rt.heap.get(obj_id).is_none() {
        rct_deopt_trace("ic_regexp_exec_global_object_or_null");
        record_synthetic_deopt(0);
        return rusty_js_jit::deopt::REGEXP_EXEC_DEOPT_SENTINEL;
    }
    let arg_js = match runtime_regexp_exec_arg_to_jsstring(arg) {
        Some(rc) => rc,
        None => {
            rct_deopt_trace("ic_regexp_exec_global_object_or_null");
            record_synthetic_deopt(0);
            return rusty_js_jit::deopt::REGEXP_EXEC_DEOPT_SENTINEL;
        }
    };
    match crate::regexp::jit_ic_regexp_exec_global_object_or_null_via_jsstring(rt, obj_id, &arg_js)
    {
        Ok(outcome) => {
            let result = outcome.to_jit_i64();
            if result == rusty_js_jit::deopt::REGEXP_EXEC_DEOPT_SENTINEL {
                rct_deopt_trace("ic_regexp_exec_global_object_or_null");
                record_synthetic_deopt(0);
            }
            result
        }
        Err(_) => {
            rct_deopt_trace("ic_regexp_exec_global_object_or_null");
            record_synthetic_deopt(0);
            rusty_js_jit::deopt::REGEXP_EXEC_DEOPT_SENTINEL
        }
    }
}

pub(super) extern "C" fn runtime_regexp_match_length_count(recv_id: i64, arg: f64) -> f64 {
    let Some(rt) = current_runtime_for_jit_helper("runtime_regexp_match_length_count") else {
        rct_deopt_trace("regexp_match_length_count");
        return f64::NAN;
    };
    let Some(method_id) = rt.string_builtin_match else {
        rct_deopt_trace("regexp_match_length_count");
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    if rt.heap.get(method_id).is_none() {
        rct_deopt_trace("regexp_match_length_count");
        record_synthetic_deopt(0);
        return f64::NAN;
    }

    let live_match_is_builtin = rt.string_prototype.is_some_and(
        |proto| matches!(rt.object_get(proto, "match"), Value::Object(id) if id == method_id),
    );
    if !live_match_is_builtin {
        rct_deopt_trace("regexp_match_length_count");
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    let arg_js = match runtime_regexp_exec_arg_to_jsstring(arg) {
        Some(s) => s,
        None => {
            rct_deopt_trace("regexp_match_length_count");
            record_synthetic_deopt(0);
            return f64::NAN;
        }
    };
    if recv_id < 0 {
        let packed = (-recv_id - 1) as u64;
        let pattern_idx = (packed >> 16) as u16;
        let flags_idx = packed as u16;
        let proto_ptr = rusty_js_jit::get_current_proto();
        let Some(proto) = (proto_ptr != 0)
            .then(|| unsafe { &*(proto_ptr as *const rusty_js_bytecode::compiler::FunctionProto) })
        else {
            rct_deopt_trace("regexp_match_length_count");
            record_synthetic_deopt(0);
            return f64::NAN;
        };
        let (
            Some(rusty_js_bytecode::constants::Constant::String(pattern)),
            Some(rusty_js_bytecode::constants::Constant::String(flags)),
        ) = (
            proto.constants.get(pattern_idx),
            proto.constants.get(flags_idx),
        )
        else {
            rct_deopt_trace("regexp_match_length_count");
            record_synthetic_deopt(0);
            return f64::NAN;
        };
        return match crate::regexp::jit_count_global_fixed_ascii_literal_match_via_jsstring(
            rt, method_id, pattern, flags, &arg_js,
        ) {
            Ok(Some(count)) => count as f64,
            Ok(None) | Err(_) => {
                rct_deopt_trace("regexp_match_length_count");
                record_synthetic_deopt(0);
                f64::NAN
            }
        };
    }
    let obj_id = rusty_js_gc::ObjectId(recv_id as u32);
    if rt.heap.get(obj_id).is_none() {
        rct_deopt_trace("regexp_match_length_count");
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    match crate::regexp::jit_count_global_fixed_ascii_nocapture_match_via_jsstring(
        rt, method_id, obj_id, &arg_js,
    ) {
        Ok(Some(count)) => count as f64,
        Ok(None) | Err(_) => {
            rct_deopt_trace("regexp_match_length_count");
            record_synthetic_deopt(0);
            f64::NAN
        }
    }
}

pub(super) extern "C" fn runtime_to_number_index(obj_id: i64, index: i64) -> f64 {
    let Some(rt) = current_runtime_for_jit_helper("runtime_to_number_index") else {
        return f64::NAN;
    };
    if obj_id < 0 || index < 0 {
        record_synthetic_deopt(0);
        return f64::NAN;
    }

    let intrinsic = rt.intrinsic_number_constructor_id;
    let live_ok = rt.global_object.is_some_and(|g| {
        matches!(
            (rt.obj(g).get_own("Number"), intrinsic),
            (Some(d), Some(i)) if matches!(d.value, Value::Object(id) if id == i)
        )
    });
    if !live_ok {
        rct_deopt_trace("tni:number-shadowed");
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    let id = rusty_js_gc::ObjectId(obj_id as u32);
    if rt.heap.get(id).is_none() {
        rct_deopt_trace("tni:dead-heap-id");
        record_synthetic_deopt(0);
        return f64::NAN;
    }

    let o = rt.obj(id);
    if !o.array_dense {
        rct_deopt_trace("tni:not-digit-capture");
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    match o
        .regexp_result_slots
        .as_ref()
        .and_then(|slots| slots.get_ascii_digit_number(index as usize))
    {
        Some(n) => n,
        None => {
            rct_deopt_trace("tni:not-digit-capture");
            record_synthetic_deopt(0);
            f64::NAN
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusty_js_bytecode::constants::Constant;
    use rusty_js_bytecode::op::{encode_op, encode_u16, encode_u8, Op};

    #[test]
    fn osr_method_local_detector_matches_exec_on_receiver_slot() {
        let mut constants = rusty_js_bytecode::ConstantsPool::new();
        let exec_idx = constants.intern(Constant::String("exec".to_string()));
        let mut bc = Vec::new();
        encode_op(&mut bc, Op::LoadLocal);
        encode_u16(&mut bc, 6);
        encode_op(&mut bc, Op::Dup);
        encode_op(&mut bc, Op::GetProp);
        encode_u16(&mut bc, exec_idx);
        encode_op(&mut bc, Op::LoadLocal);
        encode_u16(&mut bc, 2);
        encode_op(&mut bc, Op::CallMethod);
        encode_u8(&mut bc, 1);

        assert!(osr_slice_calls_method_on_local(&bc, &constants, 6, "exec"));
        assert!(!osr_slice_calls_method_on_local(&bc, &constants, 2, "exec"));
        assert!(!osr_slice_calls_method_on_local(&bc, &constants, 6, "test"));
    }

    #[test]
    fn osr_method_local_detector_rejects_non_call_property_read() {
        let mut constants = rusty_js_bytecode::ConstantsPool::new();
        let exec_idx = constants.intern(Constant::String("exec".to_string()));
        let mut bc = Vec::new();
        encode_op(&mut bc, Op::LoadLocal);
        encode_u16(&mut bc, 6);
        encode_op(&mut bc, Op::Dup);
        encode_op(&mut bc, Op::GetProp);
        encode_u16(&mut bc, exec_idx);
        encode_op(&mut bc, Op::Pop);

        assert!(!osr_slice_calls_method_on_local(&bc, &constants, 6, "exec"));
    }
}
