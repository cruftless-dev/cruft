use super::bytecode_utils::{
    instruction_pcs, jump_target_at, local_operand_at, op_at_pc, op_trace_detail,
};
use super::lejit_env::{
    osr_invoke_summary_every, osr_site135_compact_token_lifetime_probe,
    osr_site135_reentry_cadence_summary_every,
    osr_site135_site182_representation_transfer_witness_probe,
    osr_site135_to_site182_handoff_admission_probe,
};
use super::lejit_osr_types::{OsrCompactFrameReceiverMetadata, OsrCompiled, OsrInvokeKind};
use super::lejit_outer_slice::{
    flow_event_outer_slice_contract_candidate, outer_slice_lowering_contract,
    outer_slice_synthetic_proto_normalizer_probe, outer_slice_writeback_resume_plan,
    strict_outer_slice_contract_candidate,
};
use super::lejit_telemetry::OSR_SITE135_TO_SITE182_HANDOFF_ADMISSION_PROBE_PRINTED;
use super::osr_admission::slice_local_flow_event_trace;
use super::runtime_types::value_kind_name;
use super::{
    site338_mandelbrot_helpers::{
        site338_aligned_mandelbrot_coordinate, site338_neutral_top_level_mandelbrot_coordinate,
        site338_neutral_top_level_mandelbrot_full_tail_coordinate,
        site338_neutral_top_level_mandelbrot_x_loop_coordinate,
        site338_stale_coordinate_local_table_refused,
    },
    Frame, Runtime,
};
use crate::value::Value;
use rusty_js_bytecode::compiler::LocalDescriptor;
use rusty_js_bytecode::op::Op;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

static OSR_SITE135_COMPACT_TOKEN_LIFETIME_INSTALL_PRINTED: AtomicBool = AtomicBool::new(false);
static OSR_SITE135_COMPACT_TOKEN_LIFETIME_BLOCK_PRINTED: AtomicBool = AtomicBool::new(false);
static OSR_SITE135_SITE182_REPRESENTATION_TRANSFER_WITNESS_PRINTED: AtomicBool =
    AtomicBool::new(false);
static OSR_SITE135_SITE182_REPRESENTATION_TRANSFER_ROWS: AtomicU64 = AtomicU64::new(0);
static OSR_SITE135_SITE182_REPRESENTATION_TRANSFER_NS: AtomicU64 = AtomicU64::new(0);
static OSR_SITE135_REENTRY_CADENCE_ROWS: AtomicU64 = AtomicU64::new(0);
static OSR_SITE135_REENTRY_CADENCE_SCALAR_COMMITS: AtomicU64 = AtomicU64::new(0);
static OSR_SITE135_REENTRY_CADENCE_TOKEN_CLEARS: AtomicU64 = AtomicU64::new(0);
static OSR_SITE135_REENTRY_CADENCE_GENERATED_CONSUMERS: AtomicU64 = AtomicU64::new(0);
static OSR_SITE135_RUNTIME_COMPOSED_SUMMARY_ROWS: AtomicU64 = AtomicU64::new(0);
static OSR_SITE135_RUNTIME_COMPOSED_SUMMARY_FRAME_CONSTRUCT_NS: AtomicU64 = AtomicU64::new(0);
static OSR_SITE135_RUNTIME_COMPOSED_SUMMARY_STUB_NS: AtomicU64 = AtomicU64::new(0);
static OSR_SITE135_RUNTIME_COMPOSED_SUMMARY_VALIDATION_NS: AtomicU64 = AtomicU64::new(0);
static OSR_SITE135_RUNTIME_COMPOSED_SUMMARY_HEAP_STORE_NS: AtomicU64 = AtomicU64::new(0);
static OSR_SITE135_RUNTIME_COMPOSED_SUMMARY_TEMP_STORE_NS: AtomicU64 = AtomicU64::new(0);
static OSR_SITE135_RUNTIME_COMPOSED_SUMMARY_PUBLISH_NS: AtomicU64 = AtomicU64::new(0);
static OSR_SITE135_RUNTIME_COMPOSED_SUMMARY_TOTAL_NS: AtomicU64 = AtomicU64::new(0);
static OSR_SITE135_RUNTIME_COMPOSED_SUMMARY_PUBLISH_SLOTS: AtomicU64 = AtomicU64::new(0);
static OSR_SITE135_RUNTIME_COMPOSED_SUMMARY_SKIPPED_PUBLISH_SLOTS: AtomicU64 = AtomicU64::new(0);
static OSR_RUNTIME_PAYLOAD_SCALAR_SETPOP_SITE119_ROWS: AtomicU64 = AtomicU64::new(0);
static OSR_RUNTIME_PAYLOAD_SCALAR_SETPOP_SITE119_PAYLOAD_NS: AtomicU64 = AtomicU64::new(0);
static OSR_RUNTIME_PAYLOAD_SCALAR_SETPOP_SITE119_JIT_CALL_NS: AtomicU64 = AtomicU64::new(0);
static OSR_RUNTIME_PAYLOAD_SCALAR_SETPOP_SITE119_TOTAL_NS: AtomicU64 = AtomicU64::new(0);
static OSR_RUNTIME_PAYLOAD_SCALAR_SETPOP_SITE251_ROWS: AtomicU64 = AtomicU64::new(0);
static OSR_RUNTIME_PAYLOAD_SCALAR_SETPOP_SITE251_PAYLOAD_NS: AtomicU64 = AtomicU64::new(0);
static OSR_RUNTIME_PAYLOAD_SCALAR_SETPOP_SITE251_JIT_CALL_NS: AtomicU64 = AtomicU64::new(0);
static OSR_RUNTIME_PAYLOAD_SCALAR_SETPOP_SITE251_TOTAL_NS: AtomicU64 = AtomicU64::new(0);

std::thread_local! {
    static OSR_SITE135_SITE182_REPRESENTATION_TRANSFER_START:
        std::cell::RefCell<Option<std::time::Instant>> = const { std::cell::RefCell::new(None) };
}

pub(super) struct CssRegionFormationProbe {
    pub(super) css_slot: usize,
    pub(super) out_slot: usize,
    pub(super) ident_slot: usize,
    pub(super) hash_slot: usize,
    pub(super) p_slot: usize,
    pub(super) ch_slot: usize,
    pub(super) mapped_slot: usize,
    pub(super) j_slot: usize,
    pub(super) entry_window: Vec<String>,
    pub(super) end_window: Vec<String>,
}

pub(super) fn css_region_formation_probe(
    bytecode: &[u8],
    locals: &[LocalDescriptor],
    site_pc: usize,
    entry_pc: usize,
    end_pc: usize,
) -> Option<CssRegionFormationProbe> {
    if !matches!(site_pc, 279 | 720 | 813) {
        return None;
    }
    let local_slot = |name: &str| locals.iter().position(|local| local.name == name);
    Some(CssRegionFormationProbe {
        css_slot: local_slot("css")?,
        out_slot: local_slot("out")?,
        ident_slot: local_slot("ident")?,
        hash_slot: local_slot("hash")?,
        p_slot: local_slot("p")?,
        ch_slot: local_slot("ch")?,
        mapped_slot: local_slot("mapped")?,
        j_slot: local_slot("j")?,
        entry_window: source_window(bytecode, entry_pc),
        end_window: source_window(bytecode, end_pc),
    })
}

pub(super) fn emit_css_region_formation_probe(
    bytecode: &[u8],
    locals: &[LocalDescriptor],
    site_pc: usize,
    entry_pc: usize,
    end_pc: usize,
) {
    if let Some(probe) = css_region_formation_probe(bytecode, locals, site_pc, entry_pc, end_pc) {
        eprintln!(
            "[css-region-formation-probe] site={site_pc} source_entry_pc={entry_pc} source_end_pc={end_pc} css_slot={} out_slot={} ident_slot={} hash_slot={} p_slot={} ch_slot={} mapped_slot={} j_slot={} entry_window={:?} end_window={:?} execute=false next=P-LEJIT-WEBTOOLING-CSS-BOUNDARY-ALIGNED-SCANNER-SEGMENT-2026-09-05",
            probe.css_slot,
            probe.out_slot,
            probe.ident_slot,
            probe.hash_slot,
            probe.p_slot,
            probe.ch_slot,
            probe.mapped_slot,
            probe.j_slot,
            probe.entry_window,
            probe.end_window,
        );
    }
}

fn source_window(bytecode: &[u8], center: usize) -> Vec<String> {
    instruction_pcs(bytecode, 0, bytecode.len())
        .into_iter()
        .filter(|pc| *pc >= center.saturating_sub(32) && *pc <= center.saturating_add(32))
        .filter_map(|pc| op_trace_detail(bytecode, pc))
        .collect()
}

pub(super) struct MandelbrotStructuralRouteProbe {
    pub(super) inner_coordinate: bool,
    pub(super) x_loop_coordinate: bool,
    pub(super) full_tail_coordinate: bool,
    pub(super) loop_backedge_pc: Option<usize>,
    pub(super) loop_backedge_target: Option<usize>,
    pub(super) end_load_slot: Option<usize>,
    pub(super) first_tail_jump_target: Option<(usize, usize)>,
}

pub(super) fn emit_mandelbrot_structural_route_probe(
    bytecode: &[u8],
    locals: &[LocalDescriptor],
    site_pc: usize,
    entry_pc: usize,
    end_pc: usize,
) {
    if let Some(probe) =
        mandelbrot_structural_route_probe(bytecode, locals, site_pc, entry_pc, end_pc)
    {
        eprintln!(
            "[mandelbrot-structural-route] site={site_pc} entry={entry_pc} end={end_pc} inner_coordinate={inner_coordinate} x_loop_coordinate={x_loop_coordinate} full_tail_coordinate={full_tail_coordinate} locals={} loop_backedge_pc={loop_backedge_pc:?} loop_backedge_target={loop_backedge_target:?} end_load_slot={end_load_slot:?} first_tail_jump_target={first_tail_jump_target:?} execute=false next=P-LEJIT-MANDELBROT-SOURCE-INDEPENDENT-SLOT-INFERENCE-2026-09-02",
            locals.len(),
            inner_coordinate = probe.inner_coordinate,
            x_loop_coordinate = probe.x_loop_coordinate,
            full_tail_coordinate = probe.full_tail_coordinate,
            loop_backedge_pc = probe.loop_backedge_pc,
            loop_backedge_target = probe.loop_backedge_target,
            end_load_slot = probe.end_load_slot,
            first_tail_jump_target = probe.first_tail_jump_target,
        );
    }
}

pub(super) struct Site135Site182BridgeStateClassifier {
    pub(super) invoke_kind: &'static str,
    pub(super) bridge_storeback_slots: Vec<usize>,
    pub(super) bridge_entry_livein_handoff_ready: bool,
    pub(super) bridge_entry_reference_or_handoff_ready: bool,
}

pub(super) struct Site135Site182BridgeEffectWitnessSummary {
    pub(super) before_storeback_locals: Vec<String>,
    pub(super) after_storeback_locals: Vec<String>,
    pub(super) changed_storeback_slots: Vec<usize>,
    pub(super) heap_cell_changed: bool,
    pub(super) bridge_value_oracle_status: &'static str,
}

pub(super) fn site135_site182_bridge_cache_state(
    entry: Option<&Option<std::rc::Rc<OsrCompiled>>>,
) -> &'static str {
    entry.map_or("missing", |entry| {
        if entry.is_some() {
            "installed"
        } else {
            "bail"
        }
    })
}

pub(super) fn site135_site182_bridge_state_classifier(
    bridge: Option<&std::rc::Rc<OsrCompiled>>,
    locals: &[Value],
    effect_witness_probe: bool,
    bridge_entry_reinitialized_slots: &[usize],
    bridge_entry_live_before_reinit_slots: &[usize],
    reference_oracle_ready: bool,
) -> Site135Site182BridgeStateClassifier {
    let invoke_kind = bridge
        .map(|bridge| match &bridge.invoke_kind {
            OsrInvokeKind::FrameArray => "frame-array",
            OsrInvokeKind::ScalarSingleReturn { .. } => "scalar-single-return",
            OsrInvokeKind::PackedArrayScalarReturn { .. } => "packed-array-scalar-return",
            OsrInvokeKind::TypedArrayScalarReturn { .. } => "typed-array-scalar-return",
            OsrInvokeKind::GenericMixedScalarReturn { .. } => "generic-mixed-scalar-return",
        })
        .unwrap_or("none");
    let bridge_storeback_slots = bridge
        .map(|bridge| bridge.func.osr_storeback_slots.clone())
        .unwrap_or_default();
    let bridge_entry_livein_handoff_ready = effect_witness_probe
        && !bridge_entry_live_before_reinit_slots.is_empty()
        && bridge_entry_live_before_reinit_slots.iter().all(|slot| {
            matches!(
                locals.get(*slot),
                Some(Value::Number(value)) if value.is_finite()
            )
        })
        && bridge_entry_reinitialized_slots
            .iter()
            .all(|slot| bridge_storeback_slots.contains(slot));
    let bridge_entry_reference_or_handoff_ready =
        !effect_witness_probe || bridge_entry_livein_handoff_ready || reference_oracle_ready;
    Site135Site182BridgeStateClassifier {
        invoke_kind,
        bridge_storeback_slots,
        bridge_entry_livein_handoff_ready,
        bridge_entry_reference_or_handoff_ready,
    }
}

pub(super) fn site135_site182_bridge_local_values(
    locals: &[Value],
    slots: &[usize],
) -> Vec<String> {
    slots
        .iter()
        .map(|slot| {
            let value = locals
                .get(*slot)
                .map(|value| match value {
                    Value::Number(number) => format!("Number({number:?})"),
                    other => value_kind_name(other).to_string(),
                })
                .unwrap_or_else(|| "<missing>".to_string());
            format!("{slot}:{value}")
        })
        .collect()
}

pub(super) fn site135_site182_bridge_effect_witness_summary(
    before_storeback_locals: Vec<String>,
    after_storeback_locals: Vec<String>,
    bridge_storeback_slots: &[usize],
    before_heap_cell_available: bool,
    heap_cell_changed: bool,
    direct_invoke_ok: bool,
    generated_capture_restored: bool,
    generated_final_write_value: Option<f64>,
    expected_final_write_value: Option<f64>,
) -> Site135Site182BridgeEffectWitnessSummary {
    let mut changed_storeback_slots = bridge_storeback_slots
        .iter()
        .zip(
            before_storeback_locals
                .iter()
                .zip(after_storeback_locals.iter()),
        )
        .filter_map(|(slot, (before, after))| (before != after).then_some(*slot))
        .collect::<Vec<_>>();
    changed_storeback_slots.sort_unstable();
    changed_storeback_slots.dedup();
    let heap_cell_changed = before_heap_cell_available && heap_cell_changed;
    let bridge_value_oracle_status = if !direct_invoke_ok {
        "not-executed"
    } else if generated_capture_restored {
        "generated-captured-live-state-restored"
    } else if generated_final_write_value
        .zip(expected_final_write_value)
        .is_some_and(|(actual, expected)| (actual - expected).abs() <= f64::EPSILON)
    {
        "preentry-accumulator-match"
    } else if generated_final_write_value.is_some() && expected_final_write_value.is_some() {
        "preentry-accumulator-mismatch"
    } else {
        "missing-value"
    };
    Site135Site182BridgeEffectWitnessSummary {
        before_storeback_locals,
        after_storeback_locals,
        changed_storeback_slots,
        heap_cell_changed,
        bridge_value_oracle_status,
    }
}

pub(super) fn trace_osr_site135_to_site182_handoff_admission(
    frame: &Frame<'_>,
    site_pc: usize,
    source_entry_pc: usize,
    source_end_pc: usize,
    metadata: &OsrCompactFrameReceiverMetadata,
    bridge_state: &str,
    owner: &'static str,
) {
    if !compact_frame_outer_bridge_coordinate_matches(
        site_pc,
        source_entry_pc,
        source_end_pc,
        metadata,
    ) || !osr_site135_to_site182_handoff_admission_probe()
        || OSR_SITE135_TO_SITE182_HANDOFF_ADMISSION_PROBE_PRINTED.swap(true, Ordering::Relaxed)
    {
        return;
    }
    let outer_entry_pc = metadata.continuation_pc;
    let outer_exit_pc = metadata.suffix_backedge_pc.saturating_add(5);
    let outer_flow_slots = (0..frame.locals.len()).collect::<Vec<_>>();
    let outer_flow_events = slice_local_flow_event_trace(
        frame.bytecode,
        outer_entry_pc,
        outer_exit_pc,
        &outer_flow_slots,
        64,
    );
    let candidate = strict_outer_slice_contract_candidate(
        frame.bytecode,
        metadata.outer_site_pc,
        outer_entry_pc,
        outer_exit_pc,
    )
    .or_else(|| {
        flow_event_outer_slice_contract_candidate(
            &outer_flow_events,
            metadata.outer_site_pc,
            outer_entry_pc,
            outer_exit_pc,
        )
    });
    let candidate_status = if candidate.is_some() {
        "recognized"
    } else {
        "missing"
    };
    let mut normalizer_status = "not-run".to_string();
    let mut normalized_byte_len = None;
    let mut rewritten_jump_count = None;
    let mut handoff_admission_ready = false;
    if let Some(candidate) = candidate.as_ref() {
        let plan = outer_slice_writeback_resume_plan(
            frame.bytecode,
            frame.locals.len(),
            &[
                candidate.outer_induction_slot,
                candidate.accumulator_slot,
                candidate.inner_induction_slot,
            ],
            candidate,
        );
        let lowering = outer_slice_lowering_contract(candidate, &plan);
        match outer_slice_synthetic_proto_normalizer_probe(frame.bytecode, candidate, &lowering) {
            Ok(normalizer) => {
                normalized_byte_len = Some(normalizer.normalized_byte_len);
                rewritten_jump_count = Some(normalizer.rewritten_jump_count);
                normalizer_status = normalizer.status.to_string();
                handoff_admission_ready = bridge_state != "bail"
                    && lowering.generated_entry_pc == outer_entry_pc
                    && lowering.generated_exit_pc == outer_exit_pc;
            }
            Err(reason) => {
                normalizer_status = format!("err:{reason}");
            }
        }
    }
    eprintln!(
        "[osr-site135-to-site182-handoff-admission] site={site_pc} outer_site_pc={} owner={owner} source_entry_pc={source_entry_pc} source_end_pc={source_end_pc} outer_entry_pc={outer_entry_pc} outer_exit_pc={outer_exit_pc} continuation_pc={} final_write_pc={} suffix_start_pc={} suffix_backedge_pc={} bridge_state={bridge_state} candidate_status={candidate_status} normalizer_status={normalizer_status} normalized_byte_len={normalized_byte_len:?} rewritten_jump_count={rewritten_jump_count:?} handoff_admission_ready={handoff_admission_ready} execute=false next={}",
        metadata.outer_site_pc,
        metadata.continuation_pc,
        metadata.final_write_pc,
        metadata.suffix_start_pc,
        metadata.suffix_backedge_pc,
        if handoff_admission_ready {
            "derive-compact-owner-outer-slice-bridge-publication"
        } else if candidate.is_none() {
            "derive-outer-slice-contract-candidate-from-compact-owner"
        } else if normalizer_status.starts_with("err:") {
            "repair-outer-slice-normalizer-for-compact-owner"
        } else {
            "derive-outer-slice-bridge-cache-publication"
        }
    );
}

pub(super) fn compact_frame_outer_bridge_coordinate_matches(
    site_pc: usize,
    source_entry_pc: usize,
    source_end_pc: usize,
    metadata: &OsrCompactFrameReceiverMetadata,
) -> bool {
    if site_pc == 135 && metadata.outer_site_pc == 182 {
        return true;
    }
    source_entry_pc < source_end_pc
        && metadata.continuation_pc < source_entry_pc
        && source_end_pc <= metadata.final_write_pc
        && metadata.final_write_pc <= metadata.suffix_start_pc
        && metadata.suffix_start_pc <= metadata.suffix_backedge_pc
        && metadata.suffix_backedge_pc == metadata.outer_site_pc
}

pub(super) fn mandelbrot_structural_route_probe(
    bytecode: &[u8],
    locals: &[LocalDescriptor],
    site_pc: usize,
    entry_pc: usize,
    end_pc: usize,
) -> Option<MandelbrotStructuralRouteProbe> {
    let inner_coordinate =
        site338_neutral_top_level_mandelbrot_coordinate(bytecode, entry_pc, end_pc, locals)
            .is_some();
    let x_loop_coordinate =
        site338_neutral_top_level_mandelbrot_x_loop_coordinate(bytecode, entry_pc, end_pc, locals)
            .is_some();
    let full_tail_coordinate = site338_neutral_top_level_mandelbrot_full_tail_coordinate(
        bytecode, entry_pc, end_pc, locals,
    )
    .is_some();
    if !(inner_coordinate
        || x_loop_coordinate
        || full_tail_coordinate
        || matches!(site_pc, 391 | 403 | 555 | 567))
    {
        return None;
    }
    let loop_backedge_pc = end_pc.checked_sub(5);
    let loop_backedge_target =
        loop_backedge_pc.and_then(|pc| jump_target_at(bytecode, pc, Op::JumpIfTrue));
    let end_load_slot = local_operand_at(bytecode, end_pc, Op::LoadLocal);
    let first_tail_jump_target = instruction_pcs(bytecode, end_pc, bytecode.len())
        .into_iter()
        .find_map(|pc| {
            (op_at_pc(bytecode, pc) == Some(Op::Jump))
                .then(|| jump_target_at(bytecode, pc, Op::Jump))
                .flatten()
                .filter(|target| *target < entry_pc)
                .map(|target| (pc, target))
        });
    Some(MandelbrotStructuralRouteProbe {
        inner_coordinate,
        x_loop_coordinate,
        full_tail_coordinate,
        loop_backedge_pc,
        loop_backedge_target,
        end_load_slot,
        first_tail_jump_target,
    })
}

pub(super) fn site338_stale_coordinate_admission_refused(
    bytecode: &[u8],
    locals: &[LocalDescriptor],
    site_pc: usize,
    entry_pc: usize,
    end_pc: usize,
    local_count: usize,
    boundary_lowered_owner_active: bool,
) -> bool {
    let coordinate_independent_candidate = site_pc == 338
        && boundary_lowered_owner_active
        && site338_aligned_mandelbrot_coordinate(bytecode, entry_pc, 605, locals).is_some();
    !coordinate_independent_candidate
        && site338_stale_coordinate_local_table_refused(site_pc, entry_pc, end_pc, local_count)
}

pub(super) fn trace_site338_stale_coordinate_admission_refusal(
    trace: bool,
    site_pc: usize,
    entry_pc: usize,
    end_pc: usize,
    local_count: usize,
) {
    if trace {
        eprintln!(
            "[site338-coordinate-local-table-admission] site={site_pc} status=refused-stale-local-table source_entry_pc={entry_pc} source_end_pc={end_pc} local_count={local_count} required_local_count=26 execute=false next=derive-coordinate-independent-site338-contract"
        );
    }
}

pub(super) fn emit_site135_runtime_admission_token_block_route_probe(
    rt: &Runtime,
    osr_trace_enabled: bool,
    dynamic_call_dispatch_witness_requested: bool,
    site_pc: usize,
    entry_pc: usize,
    end_pc: usize,
    token: &str,
    cache_state: &str,
    status: &'static str,
) {
    trace_site135_runtime_token_lifetime(
        rt,
        "block",
        site_pc,
        entry_pc,
        end_pc,
        token,
        cache_state,
    );
    if osr_trace_enabled {
        eprintln!(
            "[osr-site135-runtime-admission-token-probe] site={site_pc} status={status} token={token} source_entry_pc={entry_pc} source_end_pc={end_pc} cache={cache_state} execute=false next=prove-honest-slice-token-lifetime-and-bridge-contract"
        );
    }
    if dynamic_call_dispatch_witness_requested {
        eprintln!(
            "[dynamic-call-invoke-early-guard] site={site_pc} status=blocked-runtime-admission-token token={token} source_entry_pc={entry_pc} source_end_pc={end_pc} cache={cache_state} execute=false next=P-LEJIT-DYNAMIC-CALL-RUNTIME-ADMISSION-TOKEN-2026-09-04"
        );
    }
}

pub(super) fn mark_osr_site135_site182_representation_transfer_start() {
    if !osr_site135_site182_representation_transfer_witness_probe() {
        return;
    }
    OSR_SITE135_SITE182_REPRESENTATION_TRANSFER_START.with(|start| {
        *start.borrow_mut() = Some(std::time::Instant::now());
    });
}

pub(super) fn record_osr_site135_site182_representation_transfer_end(site_pc: usize) {
    if !osr_site135_site182_representation_transfer_witness_probe() {
        return;
    }
    let Some(elapsed_ns) = OSR_SITE135_SITE182_REPRESENTATION_TRANSFER_START.with(|start| {
        start
            .borrow_mut()
            .take()
            .map(|started| started.elapsed().as_nanos() as u64)
    }) else {
        return;
    };
    let rows = OSR_SITE135_SITE182_REPRESENTATION_TRANSFER_ROWS.fetch_add(1, Ordering::Relaxed) + 1;
    let total_ns = OSR_SITE135_SITE182_REPRESENTATION_TRANSFER_NS
        .fetch_add(elapsed_ns, Ordering::Relaxed)
        + elapsed_ns;
    if rows == 1
        || rows % 3000 == 0
        || !OSR_SITE135_SITE182_REPRESENTATION_TRANSFER_WITNESS_PRINTED
            .swap(true, Ordering::Relaxed)
    {
        let avg_ns = total_ns / rows;
        eprintln!(
            "[osr-site135-site182-representation-transfer-witness] site={site_pc} rows={rows} elapsed_ns={elapsed_ns} total_ns={total_ns} avg_ns={avg_ns} start=site135-published-pc17 end=next-site135-generated-consumer execute=false next={}",
            if avg_ns > 1000 {
                "derive-pc17-interpreter-reentry-elision-or-direct-generated-loop-body"
            } else {
                "route-away-from-pc17-reentry-dominance"
            }
        );
    }
}

pub(super) fn record_osr_site135_reentry_cadence(
    site_pc: usize,
    event: &'static str,
    source_entry_pc: usize,
    source_end_pc: usize,
) {
    if site_pc != 135 {
        return;
    }
    let Some(every) = osr_site135_reentry_cadence_summary_every() else {
        return;
    };
    match event {
        "scalar-commit" => {
            OSR_SITE135_REENTRY_CADENCE_SCALAR_COMMITS.fetch_add(1, Ordering::Relaxed);
        }
        "token-clear" => {
            OSR_SITE135_REENTRY_CADENCE_TOKEN_CLEARS.fetch_add(1, Ordering::Relaxed);
        }
        "generated-consumer" => {
            OSR_SITE135_REENTRY_CADENCE_GENERATED_CONSUMERS.fetch_add(1, Ordering::Relaxed);
        }
        _ => {}
    }
    let row = OSR_SITE135_REENTRY_CADENCE_ROWS.fetch_add(1, Ordering::Relaxed) + 1;
    if row % every != 0 {
        return;
    }
    let scalar_commits = OSR_SITE135_REENTRY_CADENCE_SCALAR_COMMITS.load(Ordering::Relaxed);
    let token_clears = OSR_SITE135_REENTRY_CADENCE_TOKEN_CLEARS.load(Ordering::Relaxed);
    let generated_consumers =
        OSR_SITE135_REENTRY_CADENCE_GENERATED_CONSUMERS.load(Ordering::Relaxed);
    eprintln!(
        "[osr-site135-reentry-cadence-summary] site={site_pc} source_entry_pc={source_entry_pc} source_end_pc={source_end_pc} rows={row} last_event={event} scalar_commits={scalar_commits} token_clears={token_clears} generated_consumers={generated_consumers} execute=false next={}",
        if generated_consumers > 0 && scalar_commits == 0 && token_clears == 0 {
            "route-site135-generated-consumer-cadence-to-tier-f-or-next-hot-receiver"
        } else if generated_consumers >= scalar_commits && scalar_commits > 0 {
            "derive-generated-body-continuation-or-route-boundary-cost"
        } else if scalar_commits > generated_consumers {
            "derive-token-clear-to-generated-consumer-readmission-cadence"
        } else {
            "derive-first-generated-consumer-hit"
        }
    );
}

fn add_u128_summary(counter: &AtomicU64, value: u128) {
    counter.fetch_add(value.min(u128::from(u64::MAX)) as u64, Ordering::Relaxed);
}

fn add_usize_summary(counter: &AtomicU64, value: usize) {
    counter.fetch_add(value as u64, Ordering::Relaxed);
}

#[allow(clippy::too_many_arguments)]
pub(super) fn record_runtime_payload_scalar_setprop_pop_phase_summary(
    site_pc: usize,
    source_entry_pc: usize,
    source_end_pc: usize,
    payload_slots: &[usize],
    storeback_slots: &[usize],
    payload_ns: u128,
    jit_call_ns: u128,
    total_ns_pre_storeback: u128,
) {
    let Some((rows, payload_total, jit_call_total, total_pre_storeback)) = (match site_pc {
        119 => Some((
            &OSR_RUNTIME_PAYLOAD_SCALAR_SETPOP_SITE119_ROWS,
            &OSR_RUNTIME_PAYLOAD_SCALAR_SETPOP_SITE119_PAYLOAD_NS,
            &OSR_RUNTIME_PAYLOAD_SCALAR_SETPOP_SITE119_JIT_CALL_NS,
            &OSR_RUNTIME_PAYLOAD_SCALAR_SETPOP_SITE119_TOTAL_NS,
        )),
        251 => Some((
            &OSR_RUNTIME_PAYLOAD_SCALAR_SETPOP_SITE251_ROWS,
            &OSR_RUNTIME_PAYLOAD_SCALAR_SETPOP_SITE251_PAYLOAD_NS,
            &OSR_RUNTIME_PAYLOAD_SCALAR_SETPOP_SITE251_JIT_CALL_NS,
            &OSR_RUNTIME_PAYLOAD_SCALAR_SETPOP_SITE251_TOTAL_NS,
        )),
        _ => None,
    }) else {
        return;
    };
    let rows_now = rows.fetch_add(1, Ordering::Relaxed) + 1;
    let payload_total_now = payload_total.fetch_add(
        payload_ns.min(u128::from(u64::MAX)) as u64,
        Ordering::Relaxed,
    ) + payload_ns.min(u128::from(u64::MAX)) as u64;
    let jit_call_total_now = jit_call_total.fetch_add(
        jit_call_ns.min(u128::from(u64::MAX)) as u64,
        Ordering::Relaxed,
    ) + jit_call_ns.min(u128::from(u64::MAX)) as u64;
    let total_pre_storeback_now = total_pre_storeback.fetch_add(
        total_ns_pre_storeback.min(u128::from(u64::MAX)) as u64,
        Ordering::Relaxed,
    ) + total_ns_pre_storeback.min(u128::from(u64::MAX)) as u64;
    if rows_now <= 16 || rows_now.is_power_of_two() || rows_now % 4096 == 0 {
        eprintln!(
            "[osr-runtime-payload-scalar-setprop-pop-phase-summary] site={site_pc} source_entry_pc={source_entry_pc} source_end_pc={source_end_pc} rows={rows_now} payload_slots={payload_slots:?} storeback_slots={storeback_slots:?} avg_payload_ns={} avg_jit_call_ns={} avg_total_pre_storeback_ns={} last_payload_ns={payload_ns} last_jit_call_ns={jit_call_ns} last_total_pre_storeback_ns={total_ns_pre_storeback} execute=false next=P-LEJIT-DYNAMIC-CALL-GENERATED-BODY-RETURN-CONTRACT-2026-09-04",
            payload_total_now / rows_now,
            jit_call_total_now / rows_now,
            total_pre_storeback_now / rows_now,
        );
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn record_osr_site135_runtime_composed_summary(
    site_pc: usize,
    frame_construct_ns: u128,
    stub_ns: u128,
    validation_ns: u128,
    heap_store_ns: u128,
    temp_store_ns: u128,
    publish_ns: u128,
    total_ns: u128,
    publish_slots: usize,
    skipped_publish_slots: usize,
) {
    let Some(every) = osr_invoke_summary_every() else {
        return;
    };
    add_u128_summary(
        &OSR_SITE135_RUNTIME_COMPOSED_SUMMARY_FRAME_CONSTRUCT_NS,
        frame_construct_ns,
    );
    add_u128_summary(&OSR_SITE135_RUNTIME_COMPOSED_SUMMARY_STUB_NS, stub_ns);
    add_u128_summary(
        &OSR_SITE135_RUNTIME_COMPOSED_SUMMARY_VALIDATION_NS,
        validation_ns,
    );
    add_u128_summary(
        &OSR_SITE135_RUNTIME_COMPOSED_SUMMARY_HEAP_STORE_NS,
        heap_store_ns,
    );
    add_u128_summary(
        &OSR_SITE135_RUNTIME_COMPOSED_SUMMARY_TEMP_STORE_NS,
        temp_store_ns,
    );
    add_u128_summary(&OSR_SITE135_RUNTIME_COMPOSED_SUMMARY_PUBLISH_NS, publish_ns);
    add_u128_summary(&OSR_SITE135_RUNTIME_COMPOSED_SUMMARY_TOTAL_NS, total_ns);
    add_usize_summary(
        &OSR_SITE135_RUNTIME_COMPOSED_SUMMARY_PUBLISH_SLOTS,
        publish_slots,
    );
    add_usize_summary(
        &OSR_SITE135_RUNTIME_COMPOSED_SUMMARY_SKIPPED_PUBLISH_SLOTS,
        skipped_publish_slots,
    );
    let rows = OSR_SITE135_RUNTIME_COMPOSED_SUMMARY_ROWS.fetch_add(1, Ordering::Relaxed) + 1;
    if rows % every != 0 {
        return;
    }
    let load = |counter: &AtomicU64| counter.load(Ordering::Relaxed);
    let frame_construct_total = load(&OSR_SITE135_RUNTIME_COMPOSED_SUMMARY_FRAME_CONSTRUCT_NS);
    let stub_total = load(&OSR_SITE135_RUNTIME_COMPOSED_SUMMARY_STUB_NS);
    let validation_total = load(&OSR_SITE135_RUNTIME_COMPOSED_SUMMARY_VALIDATION_NS);
    let heap_store_total = load(&OSR_SITE135_RUNTIME_COMPOSED_SUMMARY_HEAP_STORE_NS);
    let temp_store_total = load(&OSR_SITE135_RUNTIME_COMPOSED_SUMMARY_TEMP_STORE_NS);
    let publish_total = load(&OSR_SITE135_RUNTIME_COMPOSED_SUMMARY_PUBLISH_NS);
    let total = load(&OSR_SITE135_RUNTIME_COMPOSED_SUMMARY_TOTAL_NS);
    let publish_slots_total = load(&OSR_SITE135_RUNTIME_COMPOSED_SUMMARY_PUBLISH_SLOTS);
    let skipped_publish_slots_total =
        load(&OSR_SITE135_RUNTIME_COMPOSED_SUMMARY_SKIPPED_PUBLISH_SLOTS);
    let avg = |value: u64| if rows == 0 { 0 } else { value / rows };
    let pct = |value: u64| {
        if total == 0 {
            0
        } else {
            value.saturating_mul(100) / total
        }
    };
    let mut dominant_phase = "frame-construct";
    let mut dominant_ns = frame_construct_total;
    for (name, value) in [
        ("stub", stub_total),
        ("validation", validation_total),
        ("heap-store", heap_store_total),
        ("temp-store", temp_store_total),
        ("publish-writeback", publish_total),
    ] {
        if value > dominant_ns {
            dominant_phase = name;
            dominant_ns = value;
        }
    }
    eprintln!(
        "[osr-site135-runtime-composed-summary] site={site_pc} rows={rows} frame_construct_ns={frame_construct_total} stub_ns={stub_total} validation_ns={validation_total} heap_store_ns={heap_store_total} temp_store_ns={temp_store_total} publish_ns={publish_total} total_ns={total} publish_slots={publish_slots_total} skipped_publish_slots={skipped_publish_slots_total} avg_frame_construct_ns={} avg_stub_ns={} avg_validation_ns={} avg_heap_store_ns={} avg_temp_store_ns={} avg_publish_ns={} avg_total_ns={} frame_construct_pct={} stub_pct={} validation_pct={} heap_store_pct={} temp_store_pct={} publish_pct={} dominant_phase={dominant_phase} dominant_ns={dominant_ns} next={}",
        avg(frame_construct_total),
        avg(stub_total),
        avg(validation_total),
        avg(heap_store_total),
        avg(temp_store_total),
        avg(publish_total),
        avg(total),
        pct(frame_construct_total),
        pct(stub_total),
        pct(validation_total),
        pct(heap_store_total),
        pct(temp_store_total),
        pct(publish_total),
        match dominant_phase {
            "frame-construct" => "derive-compact-frame-array-or-direct-entry",
            "stub" => "derive-generated-direct-continuation-or-stub-specialization",
            "publish-writeback" => "derive-publish-writeback-collapse",
            "heap-store" | "temp-store" => "derive-runtime-boundary-store-collapse",
            _ => "inspect-runtime-boundary-residual",
        },
    );
}

pub(super) fn trace_site135_runtime_token_lifetime(
    rt: &Runtime,
    event: &'static str,
    site_pc: usize,
    source_entry_pc: usize,
    source_end_pc: usize,
    token: &str,
    cache_state: &str,
) {
    if site_pc != 135 || !osr_site135_compact_token_lifetime_probe() {
        return;
    }
    let printed = match event {
        "install" => &OSR_SITE135_COMPACT_TOKEN_LIFETIME_INSTALL_PRINTED,
        _ => &OSR_SITE135_COMPACT_TOKEN_LIFETIME_BLOCK_PRINTED,
    };
    if printed.swap(true, Ordering::Relaxed) {
        return;
    }
    let token_count = rt.osr_site135_admission_tokens.borrow().len();
    let direct_bridge_owner = false;
    let would_clear = direct_bridge_owner && event == "block";
    eprintln!(
        "[osr-site135-runtime-token-lifetime-probe] event={event} site={site_pc} source_entry_pc={source_entry_pc} source_end_pc={source_end_pc} token={token} token_count={token_count} cache={cache_state} direct_bridge_owner={direct_bridge_owner} would_clear={would_clear} execute=false next={}",
        if direct_bridge_owner {
            "prove-one-shot-token-clear-after-owned-bridge"
        } else {
            "derive-direct-bridge-owner-before-token-clear"
        }
    );
}
