use super::cruft_env_var;
use super::lejit_env::{
    lejit_interp_op_counter_selector_matches, lejit_interp_op_frame_counter_selector_matches,
};
use super::osr_admission::proto_reads_dynamic_this;
use super::runtime_env::runtime_env_truthy;
use super::{Frame, Runtime};
use crate::value::Value;
use rusty_js_bytecode::op::{op_from_byte, Op};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::sync::{Mutex, OnceLock};

thread_local! {
    static CALLMETHOD_DIRECT_ARG_DOMAIN_PROFILE: RefCell<BTreeMap<String, u64>> =
        RefCell::new(BTreeMap::new());
    static INTERP_OP_FRAME_PROFILE: RefCell<HashMap<(String, String), InterpOpFrameProfileRow>> =
        RefCell::new(HashMap::new());
    static INTERP_MEMBER_OP_FRAME_PROFILE: RefCell<HashMap<(String, String, String), InterpOpFrameProfileRow>> =
        RefCell::new(HashMap::new());
    static LOADLOCAL_FRAME_PROFILE: RefCell<HashMap<(String, u16, String), u64>> =
        RefCell::new(HashMap::new());
    static INTERP_OP_EXCLUSIVE_CHILD_STACK: RefCell<Vec<u128>> = const { RefCell::new(Vec::new()) };
    static INTERP_OP_EXCLUSIVE_FRAME_PROFILE: RefCell<HashMap<(String, String), InterpOpFrameProfileRow>> =
        RefCell::new(HashMap::new());
    static INTERP_OP_EXCLUSIVE_CALLEE_PROFILE: RefCell<HashMap<(String, String), InterpOpFrameProfileRow>> =
        RefCell::new(HashMap::new());
}

static METHOD_STABLE_PRELOAD_DEOPT_POLICY_DENIAL_PROFILE: OnceLock<Mutex<BTreeMap<String, u64>>> =
    OnceLock::new();

pub(super) fn trace_runtime_boot_new(elapsed_ms: f64) {
    eprintln!("[boot-trace] Runtime::new = {:.2} ms", elapsed_ms);
}

pub(super) struct ScannerLoopOpTimingGuard {
    t0: Option<std::time::Instant>,
    pc: usize,
    op: Op,
}

pub(super) fn scanner_loop_op_timing_enabled() -> bool {
    static SCANNER_LOOP_OP_TIMING_ENABLED: OnceLock<bool> = OnceLock::new();
    *SCANNER_LOOP_OP_TIMING_ENABLED
        .get_or_init(|| runtime_env_truthy("CRUFT_LEJIT_SCANNER_LOOP_OP_TIMING"))
}

impl ScannerLoopOpTimingGuard {
    pub(super) fn new(rt: &Runtime, frame: &Frame<'_>, pc: usize, op: Op) -> Self {
        let active = scanner_loop_op_timing_enabled()
            && frame.executing_function.is_some_and(|id| {
                let object = rt.obj(id);
                let crate::value::InternalKind::Closure(c) = &object.internal_kind else {
                    return false;
                };
                c.proto.display_name.is_empty()
                    && c.proto.params == 0
                    && c.proto.bytecode.len() == 445
                    && c.proto.upvalues.len() == 3
                    && c.proto.locals.len() == 16
                    && proto_reads_dynamic_this(c.proto.as_ref())
            });
        Self {
            t0: active.then(std::time::Instant::now),
            pc,
            op,
        }
    }
}

impl Drop for ScannerLoopOpTimingGuard {
    fn drop(&mut self) {
        let Some(t0) = self.t0 else {
            return;
        };
        static OP_TIMING: std::sync::OnceLock<
            std::sync::Mutex<std::collections::HashMap<(usize, u8), (u64, u128)>>,
        > = std::sync::OnceLock::new();
        static ROWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let elapsed = t0.elapsed().as_nanos();
        if let Ok(mut timing) = OP_TIMING
            .get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
            .lock()
        {
            let entry = timing.entry((self.pc, self.op as u8)).or_insert((0, 0));
            entry.0 = entry.0.saturating_add(1);
            entry.1 = entry.1.saturating_add(elapsed);
            let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
            if row == 1 || row.is_power_of_two() {
                let mut top = timing
                    .iter()
                    .map(|((pc, op), (count, ns))| (*ns, *count, *pc, *op))
                    .collect::<Vec<_>>();
                top.sort_by(|a, b| b.0.cmp(&a.0));
                top.truncate(12);
                let summary = top
                    .into_iter()
                    .map(|(ns, count, pc, op)| {
                        let avg = if count == 0 {
                            0
                        } else {
                            ns / u128::from(count)
                        };
                        let op_name = op_from_byte(op)
                            .map(|op| format!("{op:?}"))
                            .unwrap_or_else(|| format!("0x{op:02X}"));
                        format!("{pc}:{op_name}:count={count}:total_ns={ns}:avg_ns={avg}")
                    })
                    .collect::<Vec<_>>()
                    .join("|");
                eprintln!(
                    "[lejit-scanner-loop-op-timing] rows={row} top=\"{summary}\" next=P-LEJIT-V8-WEBTOOLING-ACORN-DYNAMIC-THIS-SCANNER-LOOP-CHARCODE-DRAIN-2026-09-15"
                );
            }
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct LejitCallDispatchTiming {
    pub(super) calls: u64,
    pub(super) ok: u64,
    pub(super) err: u64,
    pub(super) iterations: u64,
    pub(super) roots_ns: u128,
    pub(super) fast_probes_ns: u128,
    pub(super) inner_ns: u128,
    pub(super) total_ns: u128,
}

impl LejitCallDispatchTiming {
    pub(super) const fn new() -> Self {
        Self {
            calls: 0,
            ok: 0,
            err: 0,
            iterations: 0,
            roots_ns: 0,
            fast_probes_ns: 0,
            inner_ns: 0,
            total_ns: 0,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct LejitCallInnerDispatchTiming {
    pub(super) calls: u64,
    pub(super) ok: u64,
    pub(super) err: u64,
    pub(super) classify_ns: u128,
    pub(super) native_ns: u128,
    pub(super) closure_setup_ns: u128,
    pub(super) closure_body_ns: u128,
    pub(super) total_ns: u128,
}

impl LejitCallInnerDispatchTiming {
    pub(super) const fn new() -> Self {
        Self {
            calls: 0,
            ok: 0,
            err: 0,
            classify_ns: 0,
            native_ns: 0,
            closure_setup_ns: 0,
            closure_body_ns: 0,
            total_ns: 0,
        }
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct InterpCallProfileRow {
    pub(super) calls: u64,
    pub(super) ok: u64,
    pub(super) err: u64,
    pub(super) iterations: u64,
    pub(super) roots_ns: u128,
    pub(super) inner_ns: u128,
    pub(super) self_ns: u128,
    pub(super) total_ns: u128,
}

#[derive(Clone, Copy, Default)]
pub(super) struct InterpOpFrameProfileRow {
    pub(super) count: u64,
    pub(super) ns: u128,
}

#[derive(Clone, Copy)]
pub(super) struct LejitOpCallPhaseTiming {
    pub(super) calls: u64,
    pub(super) stable_hits: u64,
    pub(super) generic: u64,
    pub(super) pop_ns: u128,
    pub(super) roots_ns: u128,
    pub(super) direct_probe_ns: u128,
    pub(super) dispatch_ns: u128,
    pub(super) total_ns: u128,
}

impl LejitOpCallPhaseTiming {
    pub(super) const fn new() -> Self {
        Self {
            calls: 0,
            stable_hits: 0,
            generic: 0,
            pop_ns: 0,
            roots_ns: 0,
            direct_probe_ns: 0,
            dispatch_ns: 0,
            total_ns: 0,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct LejitStablePreloadDirectHitPhaseTiming {
    pub(super) calls: u64,
    pub(super) precheck_ns: u128,
    pub(super) lookup_ns: u128,
    pub(super) guard_ns: u128,
    pub(super) invoke_ns: u128,
    pub(super) trace_ns: u128,
    pub(super) total_ns: u128,
}

impl LejitStablePreloadDirectHitPhaseTiming {
    pub(super) const fn new() -> Self {
        Self {
            calls: 0,
            precheck_ns: 0,
            lookup_ns: 0,
            guard_ns: 0,
            invoke_ns: 0,
            trace_ns: 0,
            total_ns: 0,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct LejitEntryCompiledInvokePhaseTiming {
    pub(super) calls: u64,
    pub(super) ok: u64,
    pub(super) deopt: u64,
    pub(super) no_result: u64,
    pub(super) setup_ns: u128,
    pub(super) call_ns: u128,
    pub(super) cleanup_ns: u128,
    pub(super) decode_ns: u128,
    pub(super) deopt_ns: u128,
    pub(super) total_ns: u128,
}

impl LejitEntryCompiledInvokePhaseTiming {
    pub(super) const fn new() -> Self {
        Self {
            calls: 0,
            ok: 0,
            deopt: 0,
            no_result: 0,
            setup_ns: 0,
            call_ns: 0,
            cleanup_ns: 0,
            decode_ns: 0,
            deopt_ns: 0,
            total_ns: 0,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct LejitClosureCallFrameTiming {
    pub(super) calls: u64,
    pub(super) ok: u64,
    pub(super) err: u64,
    pub(super) this_ns: u128,
    pub(super) captured_env_ns: u128,
    pub(super) locals_ns: u128,
    pub(super) arguments_ns: u128,
    pub(super) frame_construct_ns: u128,
    pub(super) frame_aux_ns: u128,
    pub(super) realm_ns: u128,
    pub(super) frame_setup_ns: u128,
    pub(super) body_ns: u128,
    pub(super) total_ns: u128,
}

impl LejitClosureCallFrameTiming {
    pub(super) const fn new() -> Self {
        Self {
            calls: 0,
            ok: 0,
            err: 0,
            this_ns: 0,
            captured_env_ns: 0,
            locals_ns: 0,
            arguments_ns: 0,
            frame_construct_ns: 0,
            frame_aux_ns: 0,
            realm_ns: 0,
            frame_setup_ns: 0,
            body_ns: 0,
            total_ns: 0,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct LejitNativeCallBoundaryTiming {
    pub(super) calls: u64,
    pub(super) ok: u64,
    pub(super) err: u64,
    pub(super) setup_ns: u128,
    pub(super) call_ns: u128,
    pub(super) restore_ns: u128,
    pub(super) total_ns: u128,
}

impl LejitNativeCallBoundaryTiming {
    pub(super) const fn new() -> Self {
        Self {
            calls: 0,
            ok: 0,
            err: 0,
            setup_ns: 0,
            call_ns: 0,
            restore_ns: 0,
            total_ns: 0,
        }
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct LejitDirectCallBoundaryProfileRow {
    pub(super) calls: u64,
    pub(super) ok: u64,
    pub(super) err: u64,
    pub(super) deopt: u64,
    pub(super) classify_ns: u128,
    pub(super) arg_payload_ns: u128,
    pub(super) frame_materialize_ns: u128,
    pub(super) body_ns: u128,
    pub(super) return_transport_ns: u128,
    pub(super) storeback_ns: u128,
    pub(super) deopt_handoff_ns: u128,
    pub(super) total_ns: u128,
}

#[derive(Clone, Copy, Default)]
pub(super) struct LejitGeneratedValueProfileRow {
    pub(super) backedges: u64,
    pub(super) hot_backedges: u64,
    pub(super) compile_attempts: u64,
    pub(super) cache_compiled_before: u64,
    pub(super) cache_missing_before: u64,
    pub(super) cache_bailed_before: u64,
    pub(super) cache_compiled_after: u64,
    pub(super) cache_missing_after: u64,
    pub(super) cache_bailed_after: u64,
    pub(super) fires: u64,
    pub(super) interpreted_backedges: u64,
    pub(super) generated_region_invocations: u64,
    pub(super) last_count: u32,
    pub(super) invoke_splits: u64,
    pub(super) frame_payload_ns: u128,
    pub(super) frame_jit_call_ns: u128,
    pub(super) frame_post_call_ns: u128,
    pub(super) frame_total_ns: u128,
    pub(super) fact_consumers: u64,
    pub(super) fact_fallbacks: u64,
    pub(super) deopt_resumes: u64,
    pub(super) deopt_bails: u64,
    pub(super) normal_completions: u64,
}

#[derive(Clone, Copy)]
pub(super) struct EntryUpvaluePreloadTiming {
    pub(super) calls: u64,
    pub(super) hits: u64,
    pub(super) misses: u64,
    pub(super) deopts: u64,
    pub(super) fact_ns: u128,
    pub(super) cache_ns: u128,
    pub(super) guard_ns: u128,
    pub(super) invoke_ns: u128,
    pub(super) total_ns: u128,
}

impl EntryUpvaluePreloadTiming {
    pub(super) const fn new() -> Self {
        Self {
            calls: 0,
            hits: 0,
            misses: 0,
            deopts: 0,
            fact_ns: 0,
            cache_ns: 0,
            guard_ns: 0,
            invoke_ns: 0,
            total_ns: 0,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct EntryDirectCandidateTiming {
    pub(super) calls: u64,
    pub(super) hits: u64,
    pub(super) misses: u64,
    pub(super) deopts: u64,
    pub(super) candidate_ns: u128,
    pub(super) cache_ns: u128,
    pub(super) invoke_ns: u128,
    pub(super) total_ns: u128,
}

impl EntryDirectCandidateTiming {
    pub(super) const fn new() -> Self {
        Self {
            calls: 0,
            hits: 0,
            misses: 0,
            deopts: 0,
            candidate_ns: 0,
            cache_ns: 0,
            invoke_ns: 0,
            total_ns: 0,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct EntryGcBoundaryTrace {
    pub(super) calls: u64,
    pub(super) allowed: u64,
    pub(super) drained: u64,
    pub(super) blocked: u64,
    pub(super) drain_disabled: u64,
    pub(super) before_requested: u64,
    pub(super) before_owner: u64,
    pub(super) after_requested: u64,
    pub(super) after_owner: u64,
}

impl EntryGcBoundaryTrace {
    pub(super) const fn new() -> Self {
        Self {
            calls: 0,
            allowed: 0,
            drained: 0,
            blocked: 0,
            drain_disabled: 0,
            before_requested: 0,
            before_owner: 0,
            after_requested: 0,
            after_owner: 0,
        }
    }
}

#[derive(Default)]
pub(super) struct RuntimeChurnCounters {
    pub(super) object_allocs: u64,
    pub(super) ordinary_allocs: u64,
    pub(super) array_allocs: u64,
    pub(super) closure_allocs: u64,
    pub(super) function_allocs: u64,
    pub(super) bound_function_allocs: u64,
    pub(super) promise_allocs: u64,
    pub(super) regexp_allocs: u64,
    pub(super) other_internal_allocs: u64,
    pub(super) function_allocations_by_name: BTreeMap<String, u64>,
    pub(super) prepared_call_sites_by_path: BTreeMap<&'static str, u64>,
    pub(super) error_instances_by_constructor: BTreeMap<String, u64>,
    pub(super) error_stack_projections_by_path: BTreeMap<&'static str, u64>,
    pub(super) explicit_null_proto_allocs: u64,
    pub(super) init_props: u64,
    pub(super) property_sets: u64,
    pub(super) ordinary_property_sets: u64,
    pub(super) map_storage_property_sets: u64,
    pub(super) map_storage_increment_sets: u64,
    pub(super) map_storage_add_sets: u64,
    pub(super) shape_existing_sets: u64,
    pub(super) shape_new_sets: u64,
    pub(super) dict_inserts: u64,
    pub(super) packed_appends: u64,
    pub(super) packed_overwrites: u64,
    pub(super) dense_appends: u64,
    pub(super) dense_overwrites: u64,
    pub(super) dense_migrations: u64,
    pub(super) gc_requests: u64,
    pub(super) gc_request_coalesced: u64,
    pub(super) gc_full_cycles: u64,
    pub(super) gc_owner_cycles_started: u64,
    pub(super) gc_owner_mark_slices: u64,
    pub(super) gc_owner_sweep_slices: u64,
    pub(super) gc_owner_cycles_finished: u64,
    pub(super) gc_owner_mark_ns: u128,
    pub(super) gc_owner_sweep_ns: u128,
    pub(super) gc_owner_post_sweep_ns: u128,
    pub(super) gc_owner_mark_profile_slices: u64,
    pub(super) gc_owner_mark_scanned_slots: u64,
    pub(super) gc_owner_mark_selected_objects: u64,
    pub(super) gc_owner_mark_traced_edges: u64,
    pub(super) gc_owner_mark_validated_edges: u64,
    pub(super) gc_owner_mark_trace_ns: u128,
    pub(super) gc_owner_mark_edge_validation_ns: u128,
    pub(super) gc_owner_mark_trace_categories: rusty_js_gc::TraceSliceCategoryProfile,
    pub(super) init_prop_shape_cache_hits: u64,
    pub(super) init_prop_shape_cache_misses: u64,
    pub(super) literal_object_capacity_hints: u64,
    pub(super) literal_object_capacity_slots: u64,
    pub(super) object_literal_template_alloc_hits: u64,
    pub(super) object_literal_template_alloc_misses: u64,
    pub(super) object_literal_template_records: u64,
    pub(super) object_literal_template_ineligible: u64,
    pub(super) object_literal_slot_plan_hits: u64,
    pub(super) object_literal_slot_plan_misses: u64,
    pub(super) object_literal_static_slot_hits: u64,
    pub(super) object_literal_static_slot_misses: u64,
    pub(super) object_literal_static_slot_number_values: u64,
    pub(super) object_literal_static_slot_string_values: u64,
    pub(super) object_literal_static_slot_boolean_values: u64,
    pub(super) object_literal_static_slot_null_values: u64,
    pub(super) object_literal_static_slot_object_values: u64,
    pub(super) object_literal_static_slot_other_values: u64,
    pub(super) many_small_objects_consumer_loop_hits: u64,
    pub(super) many_small_objects_consumer_loop_rows: u64,
    pub(super) many_small_objects_fused_region_hits: u64,
    pub(super) many_small_objects_fused_region_rows: u64,
    pub(super) object_shape_churn_producer_loop_hits: u64,
    pub(super) object_shape_churn_producer_loop_rows: u64,
    pub(super) object_shape_churn_consumer_loop_hits: u64,
    pub(super) object_shape_churn_consumer_loop_rows: u64,
    pub(super) object_shape_churn_fused_region_hits: u64,
    pub(super) object_shape_churn_fused_region_rows: u64,
    pub(super) string_builder_phase_hits: u64,
    pub(super) string_builder_phase_rows: u64,
    pub(super) regexp_scan_phase_hits: u64,
    pub(super) regexp_scan_phase_rows: u64,
    pub(super) url_header_phase_hits: u64,
    pub(super) url_header_phase_rows: u64,
    pub(super) text_encoding_phase_hits: u64,
    pub(super) text_encoding_phase_rows: u64,
    pub(super) direct_loop_bounds_phase_hits: u64,
    pub(super) direct_loop_bounds_phase_rows: u64,
    pub(super) direct_loop_drift_phase_hits: u64,
    pub(super) direct_loop_drift_phase_rows: u64,
    pub(super) array_accessor_phase_hits: u64,
    pub(super) array_accessor_phase_rows: u64,
    pub(super) direct_objret_factory_hits: u64,
    pub(super) direct_objret_factory_misses: u64,
    pub(super) inline_ic_heap_base_refreshes: u64,
    pub(super) inline_ic_heap_base_skips: u64,
    pub(super) proxy_get_dispatches: u64,
    pub(super) proxy_get_trap_lookup_ns: u128,
    pub(super) proxy_get_key_box_ns: u128,
    pub(super) proxy_get_fact_guard_ns: u128,
    pub(super) proxy_get_fast_hits: u64,
    pub(super) proxy_get_fast_misses: u64,
    pub(super) proxy_get_call_ns: u128,
    pub(super) proxy_get_invariant_ns: u128,
    pub(super) script_global_bind_calls: u64,
    pub(super) script_global_bind_fast_hits: u64,
    pub(super) script_global_bind_fallback_hits: u64,
    pub(super) script_global_bind_fast_ns: u128,
    pub(super) script_global_bind_fallback_ns: u128,
}

pub(super) fn report_runtime_churn_counters(c: &RuntimeChurnCounters) {
    eprintln!(
        "[runtime-churn] object_allocs={} ordinary_allocs={} array_allocs={} closure_allocs={} function_allocs={} bound_function_allocs={} promise_allocs={} regexp_allocs={} other_internal_allocs={} explicit_null_proto_allocs={} init_props={} property_sets={} ordinary_property_sets={} map_storage_property_sets={} map_storage_increment_sets={} map_storage_add_sets={} shape_existing_sets={} shape_new_sets={} dict_inserts={} packed_appends={} packed_overwrites={} dense_appends={} dense_overwrites={} dense_migrations={} gc_requests={} gc_request_coalesced={} gc_full_cycles={} gc_owner_cycles_started={} gc_owner_mark_slices={} gc_owner_sweep_slices={} gc_owner_cycles_finished={} gc_owner_mark_ns={} gc_owner_sweep_ns={} gc_owner_post_sweep_ns={} init_prop_shape_cache_hits={} init_prop_shape_cache_misses={} literal_object_capacity_hints={} literal_object_capacity_slots={} object_literal_template_alloc_hits={} object_literal_template_alloc_misses={} object_literal_template_records={} object_literal_template_ineligible={} object_literal_slot_plan_hits={} object_literal_slot_plan_misses={} object_literal_static_slot_hits={} object_literal_static_slot_misses={} object_literal_static_slot_number_values={} object_literal_static_slot_string_values={} object_literal_static_slot_boolean_values={} object_literal_static_slot_null_values={} object_literal_static_slot_object_values={} object_literal_static_slot_other_values={} many_small_objects_consumer_loop_hits={} many_small_objects_consumer_loop_rows={} many_small_objects_fused_region_hits={} many_small_objects_fused_region_rows={} object_shape_churn_producer_loop_hits={} object_shape_churn_producer_loop_rows={} object_shape_churn_consumer_loop_hits={} object_shape_churn_consumer_loop_rows={} object_shape_churn_fused_region_hits={} object_shape_churn_fused_region_rows={} string_builder_phase_hits={} string_builder_phase_rows={} regexp_scan_phase_hits={} regexp_scan_phase_rows={} url_header_phase_hits={} url_header_phase_rows={} text_encoding_phase_hits={} text_encoding_phase_rows={} direct_loop_bounds_phase_hits={} direct_loop_bounds_phase_rows={} direct_loop_drift_phase_hits={} direct_loop_drift_phase_rows={} array_accessor_phase_hits={} array_accessor_phase_rows={} direct_objret_factory_hits={} direct_objret_factory_misses={} inline_ic_heap_base_refreshes={} inline_ic_heap_base_skips={} proxy_get_dispatches={} proxy_get_trap_lookup_ns={} proxy_get_key_box_ns={} proxy_get_fact_guard_ns={} proxy_get_fast_hits={} proxy_get_fast_misses={} proxy_get_call_ns={} proxy_get_invariant_ns={}",
        c.object_allocs,
        c.ordinary_allocs,
        c.array_allocs,
        c.closure_allocs,
        c.function_allocs,
        c.bound_function_allocs,
        c.promise_allocs,
        c.regexp_allocs,
        c.other_internal_allocs,
        c.explicit_null_proto_allocs,
        c.init_props,
        c.property_sets,
        c.ordinary_property_sets,
        c.map_storage_property_sets,
        c.map_storage_increment_sets,
        c.map_storage_add_sets,
        c.shape_existing_sets,
        c.shape_new_sets,
        c.dict_inserts,
        c.packed_appends,
        c.packed_overwrites,
        c.dense_appends,
        c.dense_overwrites,
        c.dense_migrations,
        c.gc_requests,
        c.gc_request_coalesced,
        c.gc_full_cycles,
        c.gc_owner_cycles_started,
        c.gc_owner_mark_slices,
        c.gc_owner_sweep_slices,
        c.gc_owner_cycles_finished,
        c.gc_owner_mark_ns,
        c.gc_owner_sweep_ns,
        c.gc_owner_post_sweep_ns,
        c.init_prop_shape_cache_hits,
        c.init_prop_shape_cache_misses,
        c.literal_object_capacity_hints,
        c.literal_object_capacity_slots,
        c.object_literal_template_alloc_hits,
        c.object_literal_template_alloc_misses,
        c.object_literal_template_records,
        c.object_literal_template_ineligible,
        c.object_literal_slot_plan_hits,
        c.object_literal_slot_plan_misses,
        c.object_literal_static_slot_hits,
        c.object_literal_static_slot_misses,
        c.object_literal_static_slot_number_values,
        c.object_literal_static_slot_string_values,
        c.object_literal_static_slot_boolean_values,
        c.object_literal_static_slot_null_values,
        c.object_literal_static_slot_object_values,
        c.object_literal_static_slot_other_values,
        c.many_small_objects_consumer_loop_hits,
        c.many_small_objects_consumer_loop_rows,
        c.many_small_objects_fused_region_hits,
        c.many_small_objects_fused_region_rows,
        c.object_shape_churn_producer_loop_hits,
        c.object_shape_churn_producer_loop_rows,
        c.object_shape_churn_consumer_loop_hits,
        c.object_shape_churn_consumer_loop_rows,
        c.object_shape_churn_fused_region_hits,
        c.object_shape_churn_fused_region_rows,
        c.string_builder_phase_hits,
        c.string_builder_phase_rows,
        c.regexp_scan_phase_hits,
        c.regexp_scan_phase_rows,
        c.url_header_phase_hits,
        c.url_header_phase_rows,
        c.text_encoding_phase_hits,
        c.text_encoding_phase_rows,
        c.direct_loop_bounds_phase_hits,
        c.direct_loop_bounds_phase_rows,
        c.direct_loop_drift_phase_hits,
        c.direct_loop_drift_phase_rows,
        c.array_accessor_phase_hits,
        c.array_accessor_phase_rows,
        c.direct_objret_factory_hits,
        c.direct_objret_factory_misses,
        c.inline_ic_heap_base_refreshes,
        c.inline_ic_heap_base_skips,
        c.proxy_get_dispatches,
        c.proxy_get_trap_lookup_ns,
        c.proxy_get_key_box_ns,
        c.proxy_get_fact_guard_ns,
        c.proxy_get_fast_hits,
        c.proxy_get_fast_misses,
        c.proxy_get_call_ns,
        c.proxy_get_invariant_ns
    );
    if c.gc_owner_mark_profile_slices > 0 {
        eprintln!(
            "[runtime-owner-mark-profile] slices={} scanned_slots={} selected_objects={} traced_edges={} validated_edges={} trace_ns={} edge_validation_ns={} header_slots={} header_edges={} shape_slots={} shape_edges={} dense_slots={} dense_edges={} property_slots={} property_edges={} private_slots={} private_edges={} internal_edges={} other_edges={}",
            c.gc_owner_mark_profile_slices,
            c.gc_owner_mark_scanned_slots,
            c.gc_owner_mark_selected_objects,
            c.gc_owner_mark_traced_edges,
            c.gc_owner_mark_validated_edges,
            c.gc_owner_mark_trace_ns,
            c.gc_owner_mark_edge_validation_ns,
            c.gc_owner_mark_trace_categories.header_slots,
            c.gc_owner_mark_trace_categories.header_edges,
            c.gc_owner_mark_trace_categories.shape_slots,
            c.gc_owner_mark_trace_categories.shape_edges,
            c.gc_owner_mark_trace_categories.dense_slots,
            c.gc_owner_mark_trace_categories.dense_edges,
            c.gc_owner_mark_trace_categories.property_slots,
            c.gc_owner_mark_trace_categories.property_edges,
            c.gc_owner_mark_trace_categories.private_slots,
            c.gc_owner_mark_trace_categories.private_edges,
            c.gc_owner_mark_trace_categories.internal_edges,
            c.gc_owner_mark_trace_categories.other_edges,
        );
    }
    if !c.function_allocations_by_name.is_empty() {
        let mut rows = c
            .function_allocations_by_name
            .iter()
            .map(|(name, count)| (name, count))
            .collect::<Vec<_>>();
        rows.sort_by(|(left_name, left_count), (right_name, right_count)| {
            right_count
                .cmp(left_count)
                .then_with(|| left_name.cmp(right_name))
        });
        rows.truncate(16);
        let rows = rows
            .into_iter()
            .map(|(name, count)| format!("{name}:{count}"))
            .collect::<Vec<_>>()
            .join(",");
        eprintln!("[runtime-churn-function-provenance] top={rows}");
    }
    if !c.prepared_call_sites_by_path.is_empty() {
        let rows = c
            .prepared_call_sites_by_path
            .iter()
            .map(|(path, count)| format!("{path}:{count}"))
            .collect::<Vec<_>>()
            .join(",");
        eprintln!("[runtime-churn-call-site-provenance] paths={rows}");
    }
    if !c.error_instances_by_constructor.is_empty() {
        let mut rows = c
            .error_instances_by_constructor
            .iter()
            .map(|(constructor, count)| (constructor, count))
            .collect::<Vec<_>>();
        rows.sort_by(
            |(left_constructor, left_count), (right_constructor, right_count)| {
                right_count
                    .cmp(left_count)
                    .then_with(|| left_constructor.cmp(right_constructor))
            },
        );
        rows.truncate(16);
        let rows = rows
            .into_iter()
            .map(|(constructor, count)| format!("{constructor}:{count}"))
            .collect::<Vec<_>>()
            .join(",");
        eprintln!("[runtime-churn-error-provenance] top={rows}");
    }
    if !c.error_stack_projections_by_path.is_empty() {
        let rows = c
            .error_stack_projections_by_path
            .iter()
            .map(|(path, count)| format!("{path}:{count}"))
            .collect::<Vec<_>>()
            .join(",");
        eprintln!("[runtime-churn-error-stack-observation] paths={rows}");
    }
    if c.script_global_bind_calls > 0 {
        eprintln!(
            "[runtime-churn-script-global-bind] calls={} fast_hits={} fallback_hits={} fast_ns={} fallback_ns={}",
            c.script_global_bind_calls,
            c.script_global_bind_fast_hits,
            c.script_global_bind_fallback_hits,
            c.script_global_bind_fast_ns,
            c.script_global_bind_fallback_ns,
        );
    }
}

pub(super) static LAZY_PROMISE_ARROW_FRAME_CALLS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static LAZY_PROMISE_ARROW_FRAME_BUILD_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static LAZY_PROMISE_ARROW_FRAME_RUN_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static LAZY_PROMISE_ARROW_FRAME_DROP_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static LAZY_PROMISE_ARROW_FRAME_TOTAL_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static LAZY_PROMISE_ARROW_TINY_DIRECT_HITS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static LAZY_PROMISE_ARROW_TINY_DIRECT_IDENTITY_HITS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static LAZY_PROMISE_ARROW_TINY_DIRECT_ARITH_HITS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static BUFFER_WRITE_U32BE_JIT_BRIDGE_CALLS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static CAPTURED_SINK_HELPER_CALLS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static CAPTURED_SINK_HELPER_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ASYNC_AWAIT_FRAME_RESUME_CALLS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ASYNC_AWAIT_FRAME_RESUME_BUILD_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ASYNC_AWAIT_FRAME_RESUME_INJECT_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ASYNC_AWAIT_FRAME_RESUME_MODULE_URL_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ASYNC_AWAIT_FRAME_RESUME_RUN_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ASYNC_AWAIT_RESUME_OP_TOTAL: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ASYNC_AWAIT_RESUME_OP_LOAD_LOCAL: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ASYNC_AWAIT_RESUME_OP_VARIABLE: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ASYNC_AWAIT_RESUME_OP_LOAD_ARG: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ASYNC_AWAIT_RESUME_OP_STORE_ARG: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ASYNC_AWAIT_RESUME_OP_STORE_LOCAL: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ASYNC_AWAIT_RESUME_OP_INIT_LOCAL: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ASYNC_AWAIT_RESUME_OP_LOAD_GLOBAL: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ASYNC_AWAIT_RESUME_OP_UPVALUE: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ASYNC_AWAIT_RESUME_OP_WITH: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ASYNC_AWAIT_RESUME_OP_STACK: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ASYNC_AWAIT_RESUME_OP_CONST: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ASYNC_AWAIT_RESUME_OP_ARITH: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ASYNC_AWAIT_RESUME_OP_COMPARE: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ASYNC_AWAIT_RESUME_OP_CONTROL: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ASYNC_AWAIT_RESUME_OP_CALL: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ASYNC_AWAIT_RESUME_OP_MEMBER: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ASYNC_AWAIT_RESUME_OP_OBJECT: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ASYNC_AWAIT_RESUME_OP_CLOSURE: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ASYNC_AWAIT_RESUME_OP_AWAIT: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ASYNC_AWAIT_RESUME_OP_RETURN: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ASYNC_AWAIT_RESUME_OP_OTHER: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ASYNC_AWAIT_RESUME_OP_TIMING_TOTAL: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ASYNC_AWAIT_RESUME_OP_TIMING_TOTAL_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ASYNC_AWAIT_RESUME_OP_TIMING_VARIABLE_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ASYNC_AWAIT_RESUME_OP_TIMING_CALL_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ASYNC_AWAIT_RESUME_OP_TIMING_MEMBER_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ASYNC_AWAIT_RESUME_OP_TIMING_AWAIT_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ASYNC_AWAIT_RESUME_OP_TIMING_RETURN_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ASYNC_AWAIT_RESUME_OP_TIMING_OTHER_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static INTERP_OP_PROFILE_COUNT: [std::sync::atomic::AtomicU64; 256] =
    [const { std::sync::atomic::AtomicU64::new(0) }; 256];
pub(super) static INTERP_OP_PROFILE_NS: [std::sync::atomic::AtomicU64; 256] =
    [const { std::sync::atomic::AtomicU64::new(0) }; 256];
pub(super) static INTERP_OP_EXCLUSIVE_PROFILE_COUNT: [std::sync::atomic::AtomicU64; 256] =
    [const { std::sync::atomic::AtomicU64::new(0) }; 256];
pub(super) static INTERP_OP_EXCLUSIVE_PROFILE_NS: [std::sync::atomic::AtomicU64; 256] =
    [const { std::sync::atomic::AtomicU64::new(0) }; 256];
pub(super) static INTERP_IHI_PROFILE_COUNT: [std::sync::atomic::AtomicU64; 256] =
    [const { std::sync::atomic::AtomicU64::new(0) }; 256];
pub(super) static INTERP_IHI_PROFILE_NS: [std::sync::atomic::AtomicU64; 256] =
    [const { std::sync::atomic::AtomicU64::new(0) }; 256];
pub(super) static INTERP_IHI_PROFILE_POP_NS: [std::sync::atomic::AtomicU64; 256] =
    [const { std::sync::atomic::AtomicU64::new(0) }; 256];
pub(super) static INTERP_IHI_PROFILE_GUARD_NS: [std::sync::atomic::AtomicU64; 256] =
    [const { std::sync::atomic::AtomicU64::new(0) }; 256];
pub(super) static INTERP_IHI_PROFILE_TOTAL_NS: [std::sync::atomic::AtomicU64; 256] =
    [const { std::sync::atomic::AtomicU64::new(0) }; 256];
pub(super) static ARRAY_LENGTH_GETPROP_TOTAL: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ARRAY_LENGTH_GETPROP_ARRAY_DIRECT: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ARRAY_LENGTH_GETPROP_OBJECT_OTHER: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ARRAY_LENGTH_GETPROP_STRING_PRIMITIVE: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ARRAY_LENGTH_GETPROP_PRIMITIVE_OTHER: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ARRAY_LENGTH_GETPROP_NULLISH: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static INDEX_OP_GET_TOTAL: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static INDEX_OP_GET_ARRAY_DENSE: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static INDEX_OP_GET_ARRAY_OTHER: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static INDEX_OP_GET_TYPED_ARRAY: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static INDEX_OP_GET_OBJECT_OTHER: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static INDEX_OP_GET_STRING_PRIMITIVE: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static INDEX_OP_GET_PRIMITIVE_OTHER: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static INDEX_OP_GET_NULLISH: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static INDEX_OP_SET_TOTAL: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static INDEX_OP_SET_ARRAY_DENSE: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static INDEX_OP_SET_ARRAY_OTHER: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static INDEX_OP_SET_TYPED_ARRAY: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static INDEX_OP_SET_OBJECT_OTHER: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static INDEX_OP_SET_PRIMITIVE: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static INDEX_OP_SET_NULLISH: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static SETINDEX_PHASE_TOTAL: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static SETINDEX_PHASE_OBJECT: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static SETINDEX_PHASE_PROXY: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static SETINDEX_PHASE_TYPED_ARRAY: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static SETINDEX_PHASE_MODULE_NAMESPACE: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static SETINDEX_PHASE_CHAIN_PROXY: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static SETINDEX_PHASE_TA_CHAIN: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static SETINDEX_PHASE_SETTER: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static SETINDEX_PHASE_ACCESSOR_NO_SETTER: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static SETINDEX_PHASE_OWN_NONWRITABLE: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static SETINDEX_PHASE_INHERITED_NONWRITABLE: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static SETINDEX_PHASE_OBJECT_SET_EXISTING: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static SETINDEX_PHASE_OBJECT_SET_NEW: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static SETINDEX_PHASE_OBJECT_SET_NEW_SHAPED: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static SETINDEX_PHASE_NON_EXTENSIBLE: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static SETINDEX_PHASE_PRIMITIVE: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static SETINDEX_TIMING_TOTAL: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static SETINDEX_TIMING_TOTAL_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static SETINDEX_TIMING_TO_PROPERTY_KEY_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static SETINDEX_TIMING_PROXY_CHECK_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static SETINDEX_TIMING_CHAIN_PROXY_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static SETINDEX_TIMING_TA_CHAIN_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static SETINDEX_TIMING_SETTER_LOOKUP_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static SETINDEX_TIMING_ACCESSOR_LOOKUP_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static SETINDEX_TIMING_NONWRITABLE_LOOKUP_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static SETINDEX_TIMING_OBJECT_SET_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static SETINDEX_TIMING_OTHER_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ASYNC_AWAIT_RESUME_CALL_TIMING_TOTAL: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static CALLMETHOD_DIRECT_GATE_TOTAL: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static CALLMETHOD_DIRECT_GATE_DISABLED: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static CALLMETHOD_DIRECT_GATE_MONO_REFUSED: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static CALLMETHOD_DIRECT_GATE_ATTEMPT: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static CALLMETHOD_DIRECT_GATE_HIT: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static CALLMETHOD_DIRECT_GATE_MISS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static CALLMETHOD_DIRECT_MISS_REASONS: [std::sync::atomic::AtomicU64; 12] =
    [const { std::sync::atomic::AtomicU64::new(0) }; 12];

static LEJIT_STANDARD_ENTRY_TOTAL: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static LEJIT_STANDARD_ENTRY_CACHE_ABSENT: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static LEJIT_STANDARD_ENTRY_CACHE_NEGATIVE: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static LEJIT_STANDARD_ENTRY_CACHE_STALE: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static LEJIT_STANDARD_ENTRY_COMPILED: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static LEJIT_STANDARD_ENTRY_CANDIDATE: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static LEJIT_STANDARD_ENTRY_REFUSED: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
const CALLMETHOD_DIRECT_MISS_REASON_LABELS: [&str; 12] = [
    "precheck",
    "gc-blocked",
    "method-nonobject",
    "callee-nonclosure",
    "args-or-arity",
    "proto-ineligible",
    "no-stable-preload-probe",
    "cache-missing-or-compile-error",
    "guard-invalid",
    "dictionary-arg0",
    "invoke-deopt",
    "ok",
];

pub fn interp_op_profile_summary(limit: usize) -> Vec<(String, u64, u64)> {
    let mut rows: Vec<(String, u64, u64)> = (0u16..=255)
        .filter_map(|byte| {
            let op = op_from_byte(byte as u8)?;
            let count =
                INTERP_OP_PROFILE_COUNT[byte as usize].load(std::sync::atomic::Ordering::Relaxed);
            if count == 0 {
                return None;
            }
            let ns = INTERP_OP_PROFILE_NS[byte as usize].load(std::sync::atomic::Ordering::Relaxed);
            Some((format!("{op:?}"), count, ns))
        })
        .collect();
    rows.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| b.1.cmp(&a.1)));
    rows.truncate(limit);
    rows
}

pub fn interp_op_frame_profile_summary(limit: usize) -> Vec<(String, String, u64, u64)> {
    INTERP_OP_FRAME_PROFILE.with(|profile| {
        let mut rows: Vec<(String, String, u64, u64)> = profile
            .borrow()
            .iter()
            .map(|((frame, op), row)| {
                (
                    frame.clone(),
                    op.clone(),
                    row.count,
                    row.ns.min(u128::from(u64::MAX)) as u64,
                )
            })
            .collect();
        rows.sort_by(|a, b| b.3.cmp(&a.3).then_with(|| b.2.cmp(&a.2)));
        rows.truncate(limit);
        rows
    })
}

pub fn interp_op_exclusive_profile_summary(limit: usize) -> Vec<(String, u64, u64)> {
    let mut rows: Vec<(String, u64, u64)> = (0u16..=255)
        .filter_map(|byte| {
            let op = op_from_byte(byte as u8)?;
            let count = INTERP_OP_EXCLUSIVE_PROFILE_COUNT[byte as usize]
                .load(std::sync::atomic::Ordering::Relaxed);
            if count == 0 {
                return None;
            }
            let ns = INTERP_OP_EXCLUSIVE_PROFILE_NS[byte as usize]
                .load(std::sync::atomic::Ordering::Relaxed);
            Some((format!("{op:?}"), count, ns))
        })
        .collect();
    rows.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| b.1.cmp(&a.1)));
    rows.truncate(limit);
    rows
}

pub fn interp_op_exclusive_frame_profile_summary(limit: usize) -> Vec<(String, String, u64, u64)> {
    INTERP_OP_EXCLUSIVE_FRAME_PROFILE.with(|profile| {
        let mut rows: Vec<(String, String, u64, u64)> = profile
            .borrow()
            .iter()
            .map(|((frame, op), row)| {
                (
                    frame.clone(),
                    op.clone(),
                    row.count,
                    row.ns.min(u128::from(u64::MAX)) as u64,
                )
            })
            .collect();
        rows.sort_by(|a, b| b.3.cmp(&a.3).then_with(|| b.2.cmp(&a.2)));
        rows.truncate(limit);
        rows
    })
}

pub fn interp_op_exclusive_callee_profile_summary(limit: usize) -> Vec<(String, String, u64, u64)> {
    INTERP_OP_EXCLUSIVE_CALLEE_PROFILE.with(|profile| {
        let mut rows: Vec<(String, String, u64, u64)> = profile
            .borrow()
            .iter()
            .map(|((callee, op), row)| {
                (
                    callee.clone(),
                    op.clone(),
                    row.count,
                    row.ns.min(u128::from(u64::MAX)) as u64,
                )
            })
            .collect();
        rows.sort_by(|a, b| b.3.cmp(&a.3).then_with(|| b.2.cmp(&a.2)));
        rows.truncate(limit);
        rows
    })
}

pub fn interp_member_op_frame_profile_summary(
    limit: usize,
) -> Vec<(String, String, String, u64, u64)> {
    INTERP_MEMBER_OP_FRAME_PROFILE.with(|profile| {
        let mut rows: Vec<(String, String, String, u64, u64)> = profile
            .borrow()
            .iter()
            .map(|((frame, op, key), row)| {
                (
                    frame.clone(),
                    op.clone(),
                    key.clone(),
                    row.count,
                    row.ns.min(u128::from(u64::MAX)) as u64,
                )
            })
            .collect();
        rows.sort_by(|a, b| b.4.cmp(&a.4).then_with(|| b.3.cmp(&a.3)));
        rows.truncate(limit);
        rows
    })
}

pub fn loadlocal_frame_profile_summary(limit: usize) -> Vec<(String, u16, String, u64)> {
    LOADLOCAL_FRAME_PROFILE.with(|profile| {
        let mut rows: Vec<(String, u16, String, u64)> = profile
            .borrow()
            .iter()
            .map(|((frame, slot, kind), count)| (frame.clone(), *slot, kind.clone(), *count))
            .collect();
        rows.sort_by(|a, b| b.3.cmp(&a.3).then_with(|| a.1.cmp(&b.1)));
        rows.truncate(limit);
        rows
    })
}

pub fn interp_ihi_profile_summary(limit: usize) -> Vec<(String, u64, u64, u64, u64, u64)> {
    let mut rows: Vec<(String, u64, u64, u64, u64, u64)> = crate::interp_ic_table::IHI_TABLE
        .iter()
        .enumerate()
        .filter_map(|(index, entry)| {
            let count = INTERP_IHI_PROFILE_COUNT[index].load(std::sync::atomic::Ordering::Relaxed);
            if count == 0 {
                return None;
            }
            let fast_ns = INTERP_IHI_PROFILE_NS[index].load(std::sync::atomic::Ordering::Relaxed);
            let pop_ns =
                INTERP_IHI_PROFILE_POP_NS[index].load(std::sync::atomic::Ordering::Relaxed);
            let guard_ns =
                INTERP_IHI_PROFILE_GUARD_NS[index].load(std::sync::atomic::Ordering::Relaxed);
            let total_ns =
                INTERP_IHI_PROFILE_TOTAL_NS[index].load(std::sync::atomic::Ordering::Relaxed);
            Some((
                format!("{}/{}", entry.key, entry.arity.unwrap_or(0)),
                count,
                pop_ns,
                guard_ns,
                fast_ns,
                total_ns,
            ))
        })
        .collect();
    rows.sort_by(|a, b| b.5.cmp(&a.5).then_with(|| b.1.cmp(&a.1)));
    rows.truncate(limit);
    rows
}

pub fn array_length_getprop_profile_summary() -> Option<(u64, u64, u64, u64, u64, u64)> {
    if !array_length_getprop_profile_enabled() {
        return None;
    }
    use std::sync::atomic::Ordering;
    Some((
        ARRAY_LENGTH_GETPROP_TOTAL.load(Ordering::Relaxed),
        ARRAY_LENGTH_GETPROP_ARRAY_DIRECT.load(Ordering::Relaxed),
        ARRAY_LENGTH_GETPROP_OBJECT_OTHER.load(Ordering::Relaxed),
        ARRAY_LENGTH_GETPROP_STRING_PRIMITIVE.load(Ordering::Relaxed),
        ARRAY_LENGTH_GETPROP_PRIMITIVE_OTHER.load(Ordering::Relaxed),
        ARRAY_LENGTH_GETPROP_NULLISH.load(Ordering::Relaxed),
    ))
}

pub fn index_op_family_profile_summary() -> Option<(
    (u64, u64, u64, u64, u64, u64, u64, u64),
    (u64, u64, u64, u64, u64, u64, u64),
)> {
    if !index_op_family_profile_enabled() {
        return None;
    }
    use std::sync::atomic::Ordering;
    Some((
        (
            INDEX_OP_GET_TOTAL.load(Ordering::Relaxed),
            INDEX_OP_GET_ARRAY_DENSE.load(Ordering::Relaxed),
            INDEX_OP_GET_ARRAY_OTHER.load(Ordering::Relaxed),
            INDEX_OP_GET_TYPED_ARRAY.load(Ordering::Relaxed),
            INDEX_OP_GET_OBJECT_OTHER.load(Ordering::Relaxed),
            INDEX_OP_GET_STRING_PRIMITIVE.load(Ordering::Relaxed),
            INDEX_OP_GET_PRIMITIVE_OTHER.load(Ordering::Relaxed),
            INDEX_OP_GET_NULLISH.load(Ordering::Relaxed),
        ),
        (
            INDEX_OP_SET_TOTAL.load(Ordering::Relaxed),
            INDEX_OP_SET_ARRAY_DENSE.load(Ordering::Relaxed),
            INDEX_OP_SET_ARRAY_OTHER.load(Ordering::Relaxed),
            INDEX_OP_SET_TYPED_ARRAY.load(Ordering::Relaxed),
            INDEX_OP_SET_OBJECT_OTHER.load(Ordering::Relaxed),
            INDEX_OP_SET_PRIMITIVE.load(Ordering::Relaxed),
            INDEX_OP_SET_NULLISH.load(Ordering::Relaxed),
        ),
    ))
}

#[allow(clippy::type_complexity)]
pub fn setindex_phase_profile_summary() -> Option<(
    u64,
    u64,
    u64,
    u64,
    u64,
    u64,
    u64,
    u64,
    u64,
    u64,
    u64,
    u64,
    u64,
    u64,
    u64,
    u64,
)> {
    if !setindex_phase_profile_enabled() {
        return None;
    }
    use std::sync::atomic::Ordering;
    Some((
        SETINDEX_PHASE_TOTAL.load(Ordering::Relaxed),
        SETINDEX_PHASE_OBJECT.load(Ordering::Relaxed),
        SETINDEX_PHASE_PROXY.load(Ordering::Relaxed),
        SETINDEX_PHASE_TYPED_ARRAY.load(Ordering::Relaxed),
        SETINDEX_PHASE_MODULE_NAMESPACE.load(Ordering::Relaxed),
        SETINDEX_PHASE_CHAIN_PROXY.load(Ordering::Relaxed),
        SETINDEX_PHASE_TA_CHAIN.load(Ordering::Relaxed),
        SETINDEX_PHASE_SETTER.load(Ordering::Relaxed),
        SETINDEX_PHASE_ACCESSOR_NO_SETTER.load(Ordering::Relaxed),
        SETINDEX_PHASE_OWN_NONWRITABLE.load(Ordering::Relaxed),
        SETINDEX_PHASE_INHERITED_NONWRITABLE.load(Ordering::Relaxed),
        SETINDEX_PHASE_OBJECT_SET_EXISTING.load(Ordering::Relaxed),
        SETINDEX_PHASE_OBJECT_SET_NEW.load(Ordering::Relaxed),
        SETINDEX_PHASE_OBJECT_SET_NEW_SHAPED.load(Ordering::Relaxed),
        SETINDEX_PHASE_NON_EXTENSIBLE.load(Ordering::Relaxed),
        SETINDEX_PHASE_PRIMITIVE.load(Ordering::Relaxed),
    ))
}

#[allow(clippy::type_complexity)]
pub fn setindex_timing_profile_summary(
) -> Option<(u64, u64, u64, u64, u64, u64, u64, u64, u64, u64, u64)> {
    if !setindex_timing_profile_enabled() {
        return None;
    }
    use std::sync::atomic::Ordering;
    Some((
        SETINDEX_TIMING_TOTAL.load(Ordering::Relaxed),
        SETINDEX_TIMING_TOTAL_NS.load(Ordering::Relaxed),
        SETINDEX_TIMING_TO_PROPERTY_KEY_NS.load(Ordering::Relaxed),
        SETINDEX_TIMING_PROXY_CHECK_NS.load(Ordering::Relaxed),
        SETINDEX_TIMING_CHAIN_PROXY_NS.load(Ordering::Relaxed),
        SETINDEX_TIMING_TA_CHAIN_NS.load(Ordering::Relaxed),
        SETINDEX_TIMING_SETTER_LOOKUP_NS.load(Ordering::Relaxed),
        SETINDEX_TIMING_ACCESSOR_LOOKUP_NS.load(Ordering::Relaxed),
        SETINDEX_TIMING_NONWRITABLE_LOOKUP_NS.load(Ordering::Relaxed),
        SETINDEX_TIMING_OBJECT_SET_NS.load(Ordering::Relaxed),
        SETINDEX_TIMING_OTHER_NS.load(Ordering::Relaxed),
    ))
}

pub(super) fn callmethod_direct_gate_profile_enabled() -> bool {
    static CACHED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_PROFILE_CALLMETHOD_DIRECT_GATE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_standard_entry_profile_enabled() -> bool {
    static CACHED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_PROFILE_LEJIT_STANDARD_ENTRY")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn record_lejit_standard_entry_dispatch(
    cache_present: bool,
    cache_some: bool,
    compiled_for_proto: bool,
    candidate: bool,
    refused: bool,
) {
    if !lejit_standard_entry_profile_enabled() {
        return;
    }
    use std::sync::atomic::Ordering;
    let total = LEJIT_STANDARD_ENTRY_TOTAL.fetch_add(1, Ordering::Relaxed) + 1;
    if !cache_present {
        LEJIT_STANDARD_ENTRY_CACHE_ABSENT.fetch_add(1, Ordering::Relaxed);
    } else if !cache_some {
        LEJIT_STANDARD_ENTRY_CACHE_NEGATIVE.fetch_add(1, Ordering::Relaxed);
    } else if !compiled_for_proto {
        LEJIT_STANDARD_ENTRY_CACHE_STALE.fetch_add(1, Ordering::Relaxed);
    } else {
        LEJIT_STANDARD_ENTRY_COMPILED.fetch_add(1, Ordering::Relaxed);
    }
    if candidate {
        LEJIT_STANDARD_ENTRY_CANDIDATE.fetch_add(1, Ordering::Relaxed);
    }
    if refused {
        LEJIT_STANDARD_ENTRY_REFUSED.fetch_add(1, Ordering::Relaxed);
    }
    if total.is_power_of_two() {
        eprintln!(
            "[lejit-standard-entry-profile] total={total} cache_absent={} cache_negative={} cache_stale={} compiled={} candidate={} refused={}",
            LEJIT_STANDARD_ENTRY_CACHE_ABSENT.load(Ordering::Relaxed),
            LEJIT_STANDARD_ENTRY_CACHE_NEGATIVE.load(Ordering::Relaxed),
            LEJIT_STANDARD_ENTRY_CACHE_STALE.load(Ordering::Relaxed),
            LEJIT_STANDARD_ENTRY_COMPILED.load(Ordering::Relaxed),
            LEJIT_STANDARD_ENTRY_CANDIDATE.load(Ordering::Relaxed),
            LEJIT_STANDARD_ENTRY_REFUSED.load(Ordering::Relaxed),
        );
    }
}

pub(super) fn record_callmethod_direct_gate_total() {
    if callmethod_direct_gate_profile_enabled() {
        CALLMETHOD_DIRECT_GATE_TOTAL.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
}

pub(super) fn record_callmethod_direct_gate_disabled() {
    if callmethod_direct_gate_profile_enabled() {
        CALLMETHOD_DIRECT_GATE_DISABLED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
}

pub(super) fn record_callmethod_direct_gate_mono_refused() {
    if callmethod_direct_gate_profile_enabled() {
        CALLMETHOD_DIRECT_GATE_MONO_REFUSED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
}

pub(super) fn record_callmethod_direct_gate_attempt() {
    if callmethod_direct_gate_profile_enabled() {
        CALLMETHOD_DIRECT_GATE_ATTEMPT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
}

pub(super) fn record_callmethod_direct_gate_hit() {
    if callmethod_direct_gate_profile_enabled() {
        CALLMETHOD_DIRECT_GATE_HIT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
}

pub(super) fn record_callmethod_direct_gate_miss() {
    if callmethod_direct_gate_profile_enabled() {
        CALLMETHOD_DIRECT_GATE_MISS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
}

pub fn callmethod_direct_gate_profile_summary() -> Option<(u64, u64, u64, u64, u64, u64)> {
    if !callmethod_direct_gate_profile_enabled() {
        return None;
    }
    use std::sync::atomic::Ordering;
    Some((
        CALLMETHOD_DIRECT_GATE_TOTAL.load(Ordering::Relaxed),
        CALLMETHOD_DIRECT_GATE_DISABLED.load(Ordering::Relaxed),
        CALLMETHOD_DIRECT_GATE_MONO_REFUSED.load(Ordering::Relaxed),
        CALLMETHOD_DIRECT_GATE_ATTEMPT.load(Ordering::Relaxed),
        CALLMETHOD_DIRECT_GATE_HIT.load(Ordering::Relaxed),
        CALLMETHOD_DIRECT_GATE_MISS.load(Ordering::Relaxed),
    ))
}

pub(super) fn record_callmethod_direct_miss_reason(reason: usize) {
    if callmethod_direct_gate_profile_enabled() {
        if let Some(counter) = CALLMETHOD_DIRECT_MISS_REASONS.get(reason) {
            counter.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    }
}

pub(super) fn callmethod_direct_miss_reason_label(reason: usize) -> &'static str {
    CALLMETHOD_DIRECT_MISS_REASON_LABELS
        .get(reason)
        .copied()
        .unwrap_or("unknown")
}

pub fn callmethod_direct_miss_reason_profile_summary() -> Option<Vec<(&'static str, u64)>> {
    if !callmethod_direct_gate_profile_enabled() {
        return None;
    }
    use std::sync::atomic::Ordering;
    let mut rows: Vec<(&'static str, u64)> = CALLMETHOD_DIRECT_MISS_REASON_LABELS
        .iter()
        .enumerate()
        .filter_map(|(i, label)| {
            let count = CALLMETHOD_DIRECT_MISS_REASONS[i].load(Ordering::Relaxed);
            (count > 0).then_some((*label, count))
        })
        .collect();
    rows.sort_by(|a, b| b.1.cmp(&a.1));
    Some(rows)
}

pub(super) fn method_stable_preload_deopt_policy_profile_enabled() -> bool {
    static CACHED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_PROFILE_METHOD_STABLE_PRELOAD_DEOPT_POLICY")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

fn method_stable_preload_deopt_policy_sample_enabled() -> bool {
    static CACHED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_PROFILE_METHOD_STABLE_PRELOAD_DEOPT_POLICY_SAMPLE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn record_method_stable_preload_deopt_policy_denial(
    display_name: &str,
    params: usize,
    deopt_sites: usize,
    deopt_summary: &str,
) {
    if !method_stable_preload_deopt_policy_profile_enabled()
        && !method_stable_preload_deopt_policy_sample_enabled()
    {
        return;
    }
    let label = format!("{display_name}/{params}/deopt_sites={deopt_sites} {deopt_summary}");
    let profile = METHOD_STABLE_PRELOAD_DEOPT_POLICY_DENIAL_PROFILE
        .get_or_init(|| Mutex::new(BTreeMap::new()));
    if let Ok(mut profile) = profile.lock() {
        let count = profile.entry(label.clone()).or_default();
        *count += 1;
        if method_stable_preload_deopt_policy_sample_enabled()
            && (*count <= 8 || count.is_power_of_two())
        {
            let concise_summary = deopt_summary
                .split(" mixed_default_entry_resume_rejection ")
                .next()
                .unwrap_or(deopt_summary);
            eprintln!(
                "[method-stable-preload-deopt-policy-sample] count={} display={} params={} deopt_sites={} {} next=P-LEJIT-V8-WEBTOOLING-ACORN-PARSER-METHOD-DEOPT-POLICY-CLASSIFICATION-2026-09-12",
                *count, display_name, params, deopt_sites, concise_summary
            );
        }
    }
}

pub fn method_stable_preload_deopt_policy_profile_summary(
    limit: usize,
) -> Option<Vec<(String, u64)>> {
    if !method_stable_preload_deopt_policy_profile_enabled() {
        return None;
    }
    let Some(profile) = METHOD_STABLE_PRELOAD_DEOPT_POLICY_DENIAL_PROFILE.get() else {
        return Some(Vec::new());
    };
    let Ok(profile) = profile.lock() else {
        return Some(Vec::new());
    };
    let mut rows: Vec<(String, u64)> = profile
        .iter()
        .map(|(label, count)| (label.clone(), *count))
        .collect();
    rows.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    rows.truncate(limit);
    Some(rows)
}

pub(super) fn record_callmethod_direct_arg_domain_profile(row: String) {
    if callmethod_direct_gate_profile_enabled() {
        CALLMETHOD_DIRECT_ARG_DOMAIN_PROFILE.with(|profile| {
            let mut profile = profile.borrow_mut();
            *profile.entry(row).or_insert(0) += 1;
        });
    }
}

pub fn callmethod_direct_arg_domain_profile_summary(limit: usize) -> Option<Vec<(String, u64)>> {
    if !callmethod_direct_gate_profile_enabled() {
        return None;
    }
    let mut rows = CALLMETHOD_DIRECT_ARG_DOMAIN_PROFILE.with(|profile| {
        profile
            .borrow()
            .iter()
            .map(|(label, count)| (label.clone(), *count))
            .collect::<Vec<_>>()
    });
    rows.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    rows.truncate(limit);
    Some(rows)
}
pub(super) static ASYNC_AWAIT_RESUME_CALL_TIMING_TOTAL_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ASYNC_AWAIT_RESUME_CALL_TIMING_PRE_ROOT_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ASYNC_AWAIT_RESUME_CALL_TIMING_ROOTS_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ASYNC_AWAIT_RESUME_CALL_TIMING_FAST_PROBES_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ASYNC_AWAIT_RESUME_CALL_TIMING_INNER_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ASYNC_AWAIT_RESUME_INNER_TIMING_TOTAL: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ASYNC_AWAIT_RESUME_INNER_TIMING_TOTAL_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ASYNC_AWAIT_RESUME_INNER_TIMING_CLASSIFY_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ASYNC_AWAIT_RESUME_INNER_TIMING_NATIVE_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ASYNC_AWAIT_RESUME_INNER_TIMING_CLOSURE_SETUP_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ASYNC_AWAIT_RESUME_INNER_TIMING_CLOSURE_BODY_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ASYNC_AWAIT_RESUME_CLOSURE_BODY_PROFILE_TOTAL: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ASYNC_AWAIT_RESUME_SUFFIX_COUNTERS_TOTAL: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ASYNC_AWAIT_RESUME_SUFFIX_COUNTERS_OPS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ASYNC_AWAIT_RESUME_SUFFIX_COUNTERS_AWAIT: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ASYNC_AWAIT_RESUME_SUFFIX_COUNTERS_CALL: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ASYNC_AWAIT_RESUME_SUFFIX_COUNTERS_CONTROL: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ASYNC_AWAIT_RESUME_SUFFIX_COUNTERS_UNSUPPORTED: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ASYNC_AWAIT_TERMINAL_RESUME_SUFFIX_DIRECT_HITS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ASYNC_AWAIT_TERMINAL_RESUME_SUFFIX_DIRECT_MISSES: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ARIA_CALLSITE_DIRECT_ENTRY_CANDIDATES: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ARIA_CALLSITE_DIRECT_ENTRY_EXECUTE_FIRED: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ARIA_CALLSITE_DIRECT_ENTRY_EXECUTE_TOTAL_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ARIA_CALLSITE_DIRECT_ENTRY_EXECUTE_PRECHECK_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ARIA_CALLSITE_DIRECT_ENTRY_EXECUTE_RUNTIME_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ARIA_CALLSITE_RUNTIME_DIRECT_CONTINUATION_FIRED: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ARIA_CALLSITE_RUNTIME_DIRECT_CONTINUATION_TIMING_TOTAL_NS:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub(super) static ARIA_CALLSITE_RUNTIME_DIRECT_CONTINUATION_TIMING_LOOKUP_NS:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub(super) static ARIA_CALLSITE_RUNTIME_DIRECT_CONTINUATION_TIMING_GUARD_NS:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub(super) static ARIA_CALLSITE_RUNTIME_DIRECT_CONTINUATION_TIMING_CONTRACT_NS:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub(super) static ARIA_CALLSITE_RUNTIME_DIRECT_CONTINUATION_TIMING_PAYLOAD_NS:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub(super) static ARIA_CALLSITE_RUNTIME_DIRECT_CONTINUATION_TIMING_RUNTIME_NS:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub(super) static ARIA_ENTRY_FRAME_LOOP_TIMING_CALLS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ARIA_ENTRY_FRAME_LOOP_TIMING_SETUP_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ARIA_ENTRY_FRAME_LOOP_TIMING_CALL_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ARIA_ENTRY_FRAME_LOOP_TIMING_CLEANUP_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ARIA_ENTRY_FRAME_LOOP_TIMING_DECODE_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static ARIA_ENTRY_FRAME_LOOP_TIMING_TOTAL_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

pub(super) fn lazy_promise_arrow_frame_counters_enabled() -> bool {
    static CACHED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_PROMISE_LAZY_ARROW_FRAME_COUNTERS")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lazy_promise_arrow_tiny_direct_counters_enabled() -> bool {
    static CACHED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_PROMISE_LAZY_ARROW_TINY_DIRECT_COUNTERS")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

fn buffer_write_u32be_jit_bridge_counters_enabled() -> bool {
    static CACHED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_BUFFER_WRITE_U32BE_JIT_BRIDGE_COUNTERS")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn record_buffer_write_u32be_jit_bridge(outcome: &'static str) {
    if !buffer_write_u32be_jit_bridge_counters_enabled() {
        return;
    }
    let calls =
        BUFFER_WRITE_U32BE_JIT_BRIDGE_CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    if calls <= 16 || calls.is_power_of_two() {
        eprintln!("[buffer-write-u32be-jit] calls={calls} outcome={outcome}");
    }
}

pub(super) fn captured_sink_helper_counters_enabled() -> bool {
    static CACHED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_CAPTURED_SINK_HELPER_COUNTERS")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn record_captured_sink_helper(elapsed_ns: u64, outcome: &'static str) {
    if !captured_sink_helper_counters_enabled() {
        return;
    }
    let calls = CAPTURED_SINK_HELPER_CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    let total_ns = CAPTURED_SINK_HELPER_NS
        .fetch_add(elapsed_ns, std::sync::atomic::Ordering::Relaxed)
        + elapsed_ns;
    if calls <= 16 || calls.is_power_of_two() {
        let avg_ns = total_ns / calls;
        eprintln!(
            "[captured-sink-helper] calls={calls} total_ns={total_ns} avg_ns={avg_ns} outcome={outcome}"
        );
    }
}

pub(super) fn record_lazy_promise_arrow_tiny_direct(kind: &'static str) {
    if !lazy_promise_arrow_tiny_direct_counters_enabled() {
        return;
    }
    let n =
        LAZY_PROMISE_ARROW_TINY_DIRECT_HITS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    let identity = if kind == "identity" {
        LAZY_PROMISE_ARROW_TINY_DIRECT_IDENTITY_HITS
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            + 1
    } else {
        LAZY_PROMISE_ARROW_TINY_DIRECT_IDENTITY_HITS.load(std::sync::atomic::Ordering::Relaxed)
    };
    let arith = if kind == "arith-upvalue" {
        LAZY_PROMISE_ARROW_TINY_DIRECT_ARITH_HITS.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            + 1
    } else {
        LAZY_PROMISE_ARROW_TINY_DIRECT_ARITH_HITS.load(std::sync::atomic::Ordering::Relaxed)
    };
    if n <= 16 || n % 1024 == 0 {
        eprintln!(
            "[promise-lazy-arrow-tiny-direct-counters] hits={n} identity={identity} arith_upvalue={arith} last={kind}"
        );
    }
}

pub(super) fn record_lazy_promise_arrow_frame(
    build_ns: u64,
    run_ns: u64,
    drop_ns: u64,
    total_ns: u64,
) {
    if !lazy_promise_arrow_frame_counters_enabled() {
        return;
    }
    let n = LAZY_PROMISE_ARROW_FRAME_CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    let build_total = LAZY_PROMISE_ARROW_FRAME_BUILD_NS
        .fetch_add(build_ns, std::sync::atomic::Ordering::Relaxed)
        + build_ns;
    let run_total = LAZY_PROMISE_ARROW_FRAME_RUN_NS
        .fetch_add(run_ns, std::sync::atomic::Ordering::Relaxed)
        + run_ns;
    let drop_total = LAZY_PROMISE_ARROW_FRAME_DROP_NS
        .fetch_add(drop_ns, std::sync::atomic::Ordering::Relaxed)
        + drop_ns;
    let total_total = LAZY_PROMISE_ARROW_FRAME_TOTAL_NS
        .fetch_add(total_ns, std::sync::atomic::Ordering::Relaxed)
        + total_ns;
    if n <= 16 || n % 1024 == 0 {
        eprintln!(
            "[promise-lazy-arrow-frame-counters] calls={n} avg_build_ns={} avg_run_ns={} avg_drop_ns={} avg_total_ns={}",
            build_total / n,
            run_total / n,
            drop_total / n,
            total_total / n
        );
    }
}

pub(super) fn interp_call_profile_source_suffix(source_url: &str) -> &str {
    let mut keep = 0;
    let mut slash_count = 0;
    for (idx, ch) in source_url.char_indices().rev() {
        if ch == '/' {
            slash_count += 1;
            if slash_count == 3 {
                keep = idx + 1;
                break;
            }
        }
    }
    source_url
        .get(keep..)
        .filter(|s| !s.is_empty())
        .unwrap_or("<unknown>")
}

pub(super) fn loadlocal_frame_profile_key(rt: &Runtime, frame: &Frame<'_>) -> Option<String> {
    if !loadlocal_frame_profile_enabled() {
        return None;
    }
    let source_label = interp_call_profile_source_suffix(frame.source_url);
    if let Some(id) = frame.executing_function {
        if let crate::value::InternalKind::Closure(c) = &rt.obj(id).internal_kind {
            let name = c.proto.display_name.as_str();
            if !name.is_empty() {
                return Some(format!("{name}@{source_label}"));
            }
        }
    }
    Some(source_label.to_string())
}

pub(super) fn async_await_frame_resume_counters_enabled() -> bool {
    static CACHED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_ASYNC_AWAIT_FRAME_RESUME_COUNTERS")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn async_await_resume_trace_enabled() -> bool {
    static CACHED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_ASYNC_AWAIT_RESUME_TRACE")
            .or_else(|_| cruft_env_var("CRUFT_PROFILE_ASYNC_AWAIT_RESUME"))
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn async_await_resume_trace_slow_ms() -> f64 {
    static CACHED: std::sync::OnceLock<f64> = std::sync::OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_ASYNC_AWAIT_RESUME_TRACE_SLOW_MS")
            .ok()
            .and_then(|v| v.parse::<f64>().ok())
            .unwrap_or(0.0)
    })
}

pub(super) fn async_result_non_object_fast_path_enabled() -> bool {
    static CACHED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_ASYNC_RESULT_NON_OBJECT_FULFILL_FAST_PATH")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(true)
    })
}

pub(super) fn async_await_settled_structured_job_enabled() -> bool {
    static CACHED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_ASYNC_AWAIT_SETTLED_STRUCTURED_JOB")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(true)
    })
}

pub(super) fn async_await_resume_op_counters_enabled() -> bool {
    static CACHED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_ASYNC_AWAIT_RESUME_OP_COUNTERS")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn async_await_resume_op_timing_enabled() -> bool {
    static CACHED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_ASYNC_AWAIT_RESUME_OP_TIMING")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn interp_op_profile_enabled() -> bool {
    static CACHED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_PROFILE_OPS")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn interp_op_profile_by_frame_enabled() -> bool {
    static CACHED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_PROFILE_OPS_BY_FRAME")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn interp_op_profile_by_pc_enabled() -> bool {
    static CACHED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_PROFILE_OPS_BY_PC")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn interp_op_exclusive_profile_enabled() -> bool {
    static CACHED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_PROFILE_OPS_EXCLUSIVE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

fn interp_op_exclusive_profile_by_callee_enabled() -> bool {
    static CACHED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_PROFILE_OPS_EXCLUSIVE_BY_CALLEE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn interp_member_op_profile_by_frame_enabled() -> bool {
    static CACHED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_PROFILE_MEMBER_OPS_BY_FRAME")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn interp_any_op_profile_enabled() -> bool {
    static CACHED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CACHED.get_or_init(|| {
        interp_op_profile_enabled()
            || interp_op_profile_by_frame_enabled()
            || interp_op_profile_by_pc_enabled()
            || interp_member_op_profile_by_frame_enabled()
            || interp_op_exclusive_profile_enabled()
            || interp_op_exclusive_profile_by_callee_enabled()
    })
}

pub(super) fn loadlocal_frame_profile_enabled() -> bool {
    static CACHED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_PROFILE_LOADLOCAL_FRAME")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

fn interp_op_sample_every() -> u64 {
    static CACHED: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_PROFILE_OP_SAMPLE_EVERY")
            .ok()
            .and_then(|value| value.parse::<u64>().ok())
            .filter(|value| *value > 0)
            .unwrap_or(0)
    })
}

fn interp_op_collection_sample_every() -> u64 {
    static CACHED: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_PROFILE_OP_COLLECTION_SAMPLE_EVERY")
            .ok()
            .and_then(|value| value.parse::<u64>().ok())
            .filter(|value| *value > 0)
            .unwrap_or(1)
    })
}

fn interp_op_profile_collection_selected() -> bool {
    let every = interp_op_collection_sample_every();
    static SEEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    interp_op_profile_collection_selected_at(
        SEEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        every,
    )
}

fn interp_op_profile_collection_selected_at(seen: u64, every: u64) -> bool {
    every == 1 || seen % every == 0
}

fn interp_op_profile_sample_due(count: u64, every: u64) -> bool {
    every > 0 && count > 0 && count % every == 0
}

pub(super) fn scanner_jump_window_profile_enabled() -> bool {
    static CACHED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SCANNER_JUMP_WINDOW_PROFILE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn scanner_pc2804_region_phase_witness_enabled() -> bool {
    static CACHED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SCANNER_PC2804_REGION_PHASE_WITNESS")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn scanner_pc2804_generated_island_compile_probe_enabled() -> bool {
    static CACHED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SCANNER_PC2804_GENERATED_ISLAND_COMPILE_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn scanner_pc2804_framearray_invoke_probe_enabled() -> bool {
    static CACHED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SCANNER_PC2804_FRAMEARRAY_INVOKE_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn scanner_pc2804_helper_abi_witness_enabled() -> bool {
    static CACHED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SCANNER_PC2804_HELPER_ABI_WITNESS")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn scanner_pc2804_installation_snapshot_probe_enabled() -> bool {
    static CACHED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SCANNER_PC2804_INSTALLATION_SNAPSHOT_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn scanner_pc2804_filtered_effect_carrier_install_probe_enabled() -> bool {
    static CACHED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SCANNER_PC2804_FILTERED_EFFECT_CARRIER_INSTALL_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn scanner_pc2804_default_repeat_install_policy_enabled() -> bool {
    static CACHED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SCANNER_PC2804_DEFAULT_REPEAT_INSTALL_POLICY")
            .map(|v| v != "0" && !v.eq_ignore_ascii_case("false"))
            .unwrap_or(true)
    })
}

pub(super) fn interp_ihi_profile_enabled() -> bool {
    static CACHED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_PROFILE_IHI")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn array_length_getprop_profile_enabled() -> bool {
    static CACHED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_PROFILE_ARRAY_LENGTH_GETPROP")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn index_op_family_profile_enabled() -> bool {
    static CACHED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_PROFILE_INDEX_OP_FAMILY")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn setindex_phase_profile_enabled() -> bool {
    static CACHED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_PROFILE_SETINDEX_PHASES")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn setindex_timing_profile_enabled() -> bool {
    static CACHED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_PROFILE_SETINDEX_TIMING")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

#[derive(Clone, Copy)]
pub(super) enum ArrayLengthGetPropClass {
    ArrayDirect,
    ObjectOther,
    StringPrimitive,
    PrimitiveOther,
    Nullish,
}

pub(super) fn record_array_length_getprop_profile(class: ArrayLengthGetPropClass) {
    use std::sync::atomic::Ordering;
    if !array_length_getprop_profile_enabled() {
        return;
    }
    ARRAY_LENGTH_GETPROP_TOTAL.fetch_add(1, Ordering::Relaxed);
    match class {
        ArrayLengthGetPropClass::ArrayDirect => {
            ARRAY_LENGTH_GETPROP_ARRAY_DIRECT.fetch_add(1, Ordering::Relaxed);
        }
        ArrayLengthGetPropClass::ObjectOther => {
            ARRAY_LENGTH_GETPROP_OBJECT_OTHER.fetch_add(1, Ordering::Relaxed);
        }
        ArrayLengthGetPropClass::StringPrimitive => {
            ARRAY_LENGTH_GETPROP_STRING_PRIMITIVE.fetch_add(1, Ordering::Relaxed);
        }
        ArrayLengthGetPropClass::PrimitiveOther => {
            ARRAY_LENGTH_GETPROP_PRIMITIVE_OTHER.fetch_add(1, Ordering::Relaxed);
        }
        ArrayLengthGetPropClass::Nullish => {
            ARRAY_LENGTH_GETPROP_NULLISH.fetch_add(1, Ordering::Relaxed);
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum IndexOpGetClass {
    ArrayDense,
    ArrayOther,
    TypedArray,
    ObjectOther,
    StringPrimitive,
    PrimitiveOther,
    Nullish,
}

#[derive(Clone, Copy)]
pub(super) enum IndexOpSetClass {
    ArrayDense,
    ArrayOther,
    TypedArray,
    ObjectOther,
    Primitive,
    Nullish,
}

pub(super) fn record_index_get_profile(class: IndexOpGetClass) {
    use std::sync::atomic::Ordering;
    if !index_op_family_profile_enabled() {
        return;
    }
    INDEX_OP_GET_TOTAL.fetch_add(1, Ordering::Relaxed);
    match class {
        IndexOpGetClass::ArrayDense => {
            INDEX_OP_GET_ARRAY_DENSE.fetch_add(1, Ordering::Relaxed);
        }
        IndexOpGetClass::ArrayOther => {
            INDEX_OP_GET_ARRAY_OTHER.fetch_add(1, Ordering::Relaxed);
        }
        IndexOpGetClass::TypedArray => {
            INDEX_OP_GET_TYPED_ARRAY.fetch_add(1, Ordering::Relaxed);
        }
        IndexOpGetClass::ObjectOther => {
            INDEX_OP_GET_OBJECT_OTHER.fetch_add(1, Ordering::Relaxed);
        }
        IndexOpGetClass::StringPrimitive => {
            INDEX_OP_GET_STRING_PRIMITIVE.fetch_add(1, Ordering::Relaxed);
        }
        IndexOpGetClass::PrimitiveOther => {
            INDEX_OP_GET_PRIMITIVE_OTHER.fetch_add(1, Ordering::Relaxed);
        }
        IndexOpGetClass::Nullish => {
            INDEX_OP_GET_NULLISH.fetch_add(1, Ordering::Relaxed);
        }
    }
}

pub(super) fn record_index_set_profile(class: IndexOpSetClass) {
    use std::sync::atomic::Ordering;
    if !index_op_family_profile_enabled() {
        return;
    }
    INDEX_OP_SET_TOTAL.fetch_add(1, Ordering::Relaxed);
    match class {
        IndexOpSetClass::ArrayDense => {
            INDEX_OP_SET_ARRAY_DENSE.fetch_add(1, Ordering::Relaxed);
        }
        IndexOpSetClass::ArrayOther => {
            INDEX_OP_SET_ARRAY_OTHER.fetch_add(1, Ordering::Relaxed);
        }
        IndexOpSetClass::TypedArray => {
            INDEX_OP_SET_TYPED_ARRAY.fetch_add(1, Ordering::Relaxed);
        }
        IndexOpSetClass::ObjectOther => {
            INDEX_OP_SET_OBJECT_OTHER.fetch_add(1, Ordering::Relaxed);
        }
        IndexOpSetClass::Primitive => {
            INDEX_OP_SET_PRIMITIVE.fetch_add(1, Ordering::Relaxed);
        }
        IndexOpSetClass::Nullish => {
            INDEX_OP_SET_NULLISH.fetch_add(1, Ordering::Relaxed);
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum SetIndexPhaseClass {
    Object,
    Proxy,
    TypedArray,
    ModuleNamespace,
    ChainProxy,
    TypedArrayChain,
    Setter,
    AccessorNoSetter,
    OwnNonWritable,
    InheritedNonWritable,
    ObjectSetExisting,
    ObjectSetNew { shaped: bool },
    NonExtensible,
    Primitive,
}

pub(super) fn record_setindex_phase_profile(class: SetIndexPhaseClass) {
    use std::sync::atomic::Ordering;
    if !setindex_phase_profile_enabled() {
        return;
    }
    match class {
        SetIndexPhaseClass::Object => {
            SETINDEX_PHASE_TOTAL.fetch_add(1, Ordering::Relaxed);
            SETINDEX_PHASE_OBJECT.fetch_add(1, Ordering::Relaxed);
        }
        SetIndexPhaseClass::Proxy => {
            SETINDEX_PHASE_PROXY.fetch_add(1, Ordering::Relaxed);
        }
        SetIndexPhaseClass::TypedArray => {
            SETINDEX_PHASE_TYPED_ARRAY.fetch_add(1, Ordering::Relaxed);
        }
        SetIndexPhaseClass::ModuleNamespace => {
            SETINDEX_PHASE_MODULE_NAMESPACE.fetch_add(1, Ordering::Relaxed);
        }
        SetIndexPhaseClass::ChainProxy => {
            SETINDEX_PHASE_CHAIN_PROXY.fetch_add(1, Ordering::Relaxed);
        }
        SetIndexPhaseClass::TypedArrayChain => {
            SETINDEX_PHASE_TA_CHAIN.fetch_add(1, Ordering::Relaxed);
        }
        SetIndexPhaseClass::Setter => {
            SETINDEX_PHASE_SETTER.fetch_add(1, Ordering::Relaxed);
        }
        SetIndexPhaseClass::AccessorNoSetter => {
            SETINDEX_PHASE_ACCESSOR_NO_SETTER.fetch_add(1, Ordering::Relaxed);
        }
        SetIndexPhaseClass::OwnNonWritable => {
            SETINDEX_PHASE_OWN_NONWRITABLE.fetch_add(1, Ordering::Relaxed);
        }
        SetIndexPhaseClass::InheritedNonWritable => {
            SETINDEX_PHASE_INHERITED_NONWRITABLE.fetch_add(1, Ordering::Relaxed);
        }
        SetIndexPhaseClass::ObjectSetExisting => {
            SETINDEX_PHASE_OBJECT_SET_EXISTING.fetch_add(1, Ordering::Relaxed);
        }
        SetIndexPhaseClass::ObjectSetNew { shaped } => {
            SETINDEX_PHASE_OBJECT_SET_NEW.fetch_add(1, Ordering::Relaxed);
            if shaped {
                SETINDEX_PHASE_OBJECT_SET_NEW_SHAPED.fetch_add(1, Ordering::Relaxed);
            }
        }
        SetIndexPhaseClass::NonExtensible => {
            SETINDEX_PHASE_NON_EXTENSIBLE.fetch_add(1, Ordering::Relaxed);
        }
        SetIndexPhaseClass::Primitive => {
            SETINDEX_PHASE_TOTAL.fetch_add(1, Ordering::Relaxed);
            SETINDEX_PHASE_PRIMITIVE.fetch_add(1, Ordering::Relaxed);
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum SetIndexTimingClass {
    ToPropertyKey,
    ProxyCheck,
    ChainProxy,
    TypedArrayChain,
    SetterLookup,
    AccessorLookup,
    NonWritableLookup,
    ObjectSet,
    Other,
}

pub(super) fn record_setindex_timing_profile(class: SetIndexTimingClass, ns: u64) {
    use std::sync::atomic::Ordering;
    if !setindex_timing_profile_enabled() {
        return;
    }
    match class {
        SetIndexTimingClass::ToPropertyKey => {
            SETINDEX_TIMING_TO_PROPERTY_KEY_NS.fetch_add(ns, Ordering::Relaxed);
        }
        SetIndexTimingClass::ProxyCheck => {
            SETINDEX_TIMING_PROXY_CHECK_NS.fetch_add(ns, Ordering::Relaxed);
        }
        SetIndexTimingClass::ChainProxy => {
            SETINDEX_TIMING_CHAIN_PROXY_NS.fetch_add(ns, Ordering::Relaxed);
        }
        SetIndexTimingClass::TypedArrayChain => {
            SETINDEX_TIMING_TA_CHAIN_NS.fetch_add(ns, Ordering::Relaxed);
        }
        SetIndexTimingClass::SetterLookup => {
            SETINDEX_TIMING_SETTER_LOOKUP_NS.fetch_add(ns, Ordering::Relaxed);
        }
        SetIndexTimingClass::AccessorLookup => {
            SETINDEX_TIMING_ACCESSOR_LOOKUP_NS.fetch_add(ns, Ordering::Relaxed);
        }
        SetIndexTimingClass::NonWritableLookup => {
            SETINDEX_TIMING_NONWRITABLE_LOOKUP_NS.fetch_add(ns, Ordering::Relaxed);
        }
        SetIndexTimingClass::ObjectSet => {
            SETINDEX_TIMING_OBJECT_SET_NS.fetch_add(ns, Ordering::Relaxed);
        }
        SetIndexTimingClass::Other => {
            SETINDEX_TIMING_OTHER_NS.fetch_add(ns, Ordering::Relaxed);
        }
    }
}

pub(super) struct SetIndexTimingTotalGuard {
    start: std::time::Instant,
}

impl SetIndexTimingTotalGuard {
    pub(super) fn new() -> Option<Self> {
        setindex_timing_profile_enabled().then(|| {
            SETINDEX_TIMING_TOTAL.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            Self {
                start: std::time::Instant::now(),
            }
        })
    }
}

impl Drop for SetIndexTimingTotalGuard {
    fn drop(&mut self) {
        SETINDEX_TIMING_TOTAL_NS.fetch_add(
            self.start.elapsed().as_nanos() as u64,
            std::sync::atomic::Ordering::Relaxed,
        );
    }
}

pub(super) fn record_interp_ihi_profile(
    index: usize,
    pop_ns: u64,
    guard_ns: u64,
    fast_ns: u64,
    total_ns: u64,
) {
    if index < INTERP_IHI_PROFILE_COUNT.len() {
        INTERP_IHI_PROFILE_COUNT[index].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        INTERP_IHI_PROFILE_NS[index].fetch_add(fast_ns, std::sync::atomic::Ordering::Relaxed);
        INTERP_IHI_PROFILE_POP_NS[index].fetch_add(pop_ns, std::sync::atomic::Ordering::Relaxed);
        INTERP_IHI_PROFILE_GUARD_NS[index]
            .fetch_add(guard_ns, std::sync::atomic::Ordering::Relaxed);
        INTERP_IHI_PROFILE_TOTAL_NS[index]
            .fetch_add(total_ns, std::sync::atomic::Ordering::Relaxed);
    }
}

pub(super) struct InterpOpProfileGuard {
    op: Op,
    start: std::time::Instant,
    frame_key: Option<String>,
    exclusive_callee_key: Option<String>,
    member_key: Option<String>,
    exclusive: bool,
    records: bool,
    exclusive_callee_records: bool,
}

pub(super) struct InterpStructuralOpCounter {
    name: String,
    params: u16,
    bytecode_len: usize,
    frame_started: std::time::Instant,
    counts: [u32; 256],
}

fn interp_structural_op_counter_sample_every() -> u64 {
    static CACHED: OnceLock<u64> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_INTERP_OP_COUNTER_SAMPLE_EVERY")
            .ok()
            .and_then(|value| value.parse::<u64>().ok())
            .filter(|value| *value > 0)
            .unwrap_or(4096)
    })
}

fn interp_structural_op_counter_should_sample(matched: u64, every: u64) -> bool {
    matched == 1 || matched % every == 0
}

impl InterpStructuralOpCounter {
    pub(super) fn for_proto(proto: &rusty_js_bytecode::FunctionProto) -> Option<Self> {
        if !lejit_interp_op_counter_selector_matches(proto) {
            return None;
        }
        static MATCHED_FRAMES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let matched = MATCHED_FRAMES.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        if !interp_structural_op_counter_should_sample(
            matched,
            interp_structural_op_counter_sample_every(),
        ) {
            return None;
        }
        Some(Self {
            name: proto.display_name.clone(),
            params: proto.params,
            bytecode_len: proto.bytecode.len(),
            frame_started: std::time::Instant::now(),
            counts: [0; 256],
        })
    }

    pub(super) fn for_frame(params: u16, bytecode: &[u8]) -> Option<Self> {
        let bytecode_hash = super::bytecode_utils::runtime_ic_bytecode_hash(bytecode);
        if !lejit_interp_op_frame_counter_selector_matches(params, bytecode.len(), bytecode_hash) {
            return None;
        }
        static MATCHED_FRAMES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let matched = MATCHED_FRAMES.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        if !interp_structural_op_counter_should_sample(
            matched,
            interp_structural_op_counter_sample_every(),
        ) {
            return None;
        }
        Some(Self {
            name: "<module-frame>".to_owned(),
            params,
            bytecode_len: bytecode.len(),
            frame_started: std::time::Instant::now(),
            counts: [0; 256],
        })
    }

    pub(super) fn record(&mut self, op: Op) {
        self.counts[op as usize] = self.counts[op as usize].saturating_add(1);
    }
}

impl Drop for InterpStructuralOpCounter {
    fn drop(&mut self) {
        let rows = self
            .counts
            .iter()
            .enumerate()
            .filter_map(|(byte, count)| {
                (*count != 0).then(|| {
                    let name = op_from_byte(byte as u8)
                        .map(|op| format!("{op:?}"))
                        .unwrap_or_else(|| format!("0x{byte:02X}"));
                    (name, *count)
                })
            })
            .map(|(name, count)| format!("{name}={count}"))
            .collect::<Vec<_>>()
            .join(",");
        eprintln!(
            "[lejit-interp-structural-op-counter] name={} params={} bytecode_len={} frame_ns={} rows=[{}] next=P-RUNTIME-INTERPRETER-LOOP-DISPATCH-PASSIVE-PHASE-MEASUREMENT-2026-10-16",
            self.name,
            self.params,
            self.bytecode_len,
            self.frame_started.elapsed().as_nanos(),
            rows
        );
    }
}

#[cfg(test)]
mod structural_op_counter_tests {
    use super::{
        interp_op_profile_collection_selected_at, interp_op_profile_sample_due,
        interp_structural_op_counter_should_sample,
    };

    #[test]
    fn samples_first_and_configured_interval() {
        assert!(interp_structural_op_counter_should_sample(1, 64));
        assert!(!interp_structural_op_counter_should_sample(63, 64));
        assert!(interp_structural_op_counter_should_sample(64, 64));
        assert!(interp_structural_op_counter_should_sample(128, 64));
    }

    #[test]
    fn collection_sampler_selects_only_the_configured_opcode_interval() {
        assert!(interp_op_profile_collection_selected_at(0, 1));
        assert!(interp_op_profile_collection_selected_at(0, 1_000));
        assert!(!interp_op_profile_collection_selected_at(1, 1_000));
        assert!(interp_op_profile_collection_selected_at(1_000, 1_000));
    }

    #[test]
    fn sampled_profile_report_respects_its_cadence() {
        assert!(!interp_op_profile_sample_due(1, 0));
        assert!(!interp_op_profile_sample_due(0, 64));
        assert!(!interp_op_profile_sample_due(63, 64));
        assert!(interp_op_profile_sample_due(64, 64));
        assert!(interp_op_profile_sample_due(128, 64));
    }
}

impl InterpOpProfileGuard {
    pub(super) fn new(
        op: Op,
        frame_key: Option<String>,
        exclusive_callee_key: Option<String>,
        records: bool,
        exclusive_callee_records: bool,
    ) -> Option<Self> {
        (interp_op_profile_enabled()
            || frame_key.is_some()
            || interp_member_op_profile_by_frame_enabled()
            || interp_op_exclusive_profile_enabled())
        .then(|| {
            let exclusive = interp_op_exclusive_profile_enabled();
            if exclusive {
                INTERP_OP_EXCLUSIVE_CHILD_STACK.with(|stack| stack.borrow_mut().push(0));
            }
            Self {
                op,
                start: std::time::Instant::now(),
                frame_key,
                exclusive_callee_key,
                member_key: None,
                exclusive,
                records,
                exclusive_callee_records,
            }
        })
    }

    pub(super) fn for_frame_keys(
        op: Op,
        frame_key: impl FnOnce() -> Option<String>,
        exclusive_callee_key: impl FnOnce() -> Option<String>,
    ) -> Option<Self> {
        if !interp_any_op_profile_enabled() {
            return None;
        }
        let exclusive_nested = interp_op_exclusive_profile_enabled()
            && INTERP_OP_EXCLUSIVE_CHILD_STACK.with(|stack| !stack.borrow().is_empty());
        if exclusive_nested {
            let exclusive_callee_key = if interp_op_exclusive_profile_by_callee_enabled()
                && interp_op_profile_collection_selected()
            {
                exclusive_callee_key()
            } else {
                None
            };
            let exclusive_callee_records = exclusive_callee_key.is_some();
            Self::new(
                op,
                None,
                exclusive_callee_key,
                false,
                exclusive_callee_records,
            )
        } else if interp_op_profile_collection_selected() {
            let exclusive_callee_key = interp_op_exclusive_profile_by_callee_enabled()
                .then(exclusive_callee_key)
                .flatten();
            let exclusive_callee_records = exclusive_callee_key.is_some();
            Self::new(
                op,
                frame_key(),
                exclusive_callee_key,
                true,
                exclusive_callee_records,
            )
        } else {
            None
        }
    }

    pub(super) fn set_member_key(&mut self, key: impl Into<String>) {
        if interp_member_op_profile_by_frame_enabled() {
            self.member_key = Some(key.into());
        }
    }
}

pub(super) fn record_interp_member_profile_key(
    profile: &mut Option<InterpOpProfileGuard>,
    key: &str,
) {
    if let Some(profile) = profile.as_mut() {
        profile.set_member_key(interp_member_op_profile_key(key));
    }
}

impl Drop for InterpOpProfileGuard {
    fn drop(&mut self) {
        let ns = self.start.elapsed().as_nanos() as u64;
        let index = self.op as usize;
        let mut op_count = 0;
        let mut op_total_ns = 0;
        if self.records && interp_op_profile_enabled() {
            op_count = INTERP_OP_PROFILE_COUNT[index]
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
                + 1;
            op_total_ns = INTERP_OP_PROFILE_NS[index]
                .fetch_add(ns, std::sync::atomic::Ordering::Relaxed)
                .saturating_add(ns);
        }
        if self.records {
            if let Some(frame_key) = &self.frame_key {
                INTERP_OP_FRAME_PROFILE.with(|profile| {
                    let mut profile = profile.borrow_mut();
                    let row = profile
                        .entry((frame_key.clone(), format!("{:?}", self.op)))
                        .or_default();
                    row.count += 1;
                    row.ns += ns as u128;
                });
            }
        }
        if self.exclusive {
            let exclusive_ns = INTERP_OP_EXCLUSIVE_CHILD_STACK.with(|stack| {
                let mut stack = stack.borrow_mut();
                let child_ns = stack.pop().unwrap_or(0);
                if let Some(parent_child_ns) = stack.last_mut() {
                    *parent_child_ns = parent_child_ns.saturating_add(u128::from(ns));
                }
                u64::try_from(u128::from(ns).saturating_sub(child_ns.min(u128::from(ns))))
                    .unwrap_or(0)
            });
            if self.records {
                let exclusive_count = INTERP_OP_EXCLUSIVE_PROFILE_COUNT[index]
                    .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let exclusive_total_ns = INTERP_OP_EXCLUSIVE_PROFILE_NS[index]
                    .fetch_add(exclusive_ns, std::sync::atomic::Ordering::Relaxed);
                let exclusive_count = exclusive_count + 1;
                let exclusive_total_ns = exclusive_total_ns.saturating_add(exclusive_ns);
                let sample_every = interp_op_sample_every();
                if interp_op_profile_sample_due(exclusive_count, sample_every) {
                    eprintln!(
                        "cruft-profile-op-exclusive-sample: op={:?} count={} last_ns={} total_ns={} avg_ns={}",
                        self.op,
                        exclusive_count,
                        exclusive_ns,
                        exclusive_total_ns,
                        exclusive_total_ns / exclusive_count,
                    );
                }
            }
            if self.records {
                if let Some(frame_key) = &self.frame_key {
                    INTERP_OP_EXCLUSIVE_FRAME_PROFILE.with(|profile| {
                        let mut profile = profile.borrow_mut();
                        let row = profile
                            .entry((frame_key.clone(), format!("{:?}", self.op)))
                            .or_default();
                        row.count += 1;
                        row.ns += u128::from(exclusive_ns);
                    });
                }
            }
            if self.exclusive_callee_records {
                if let Some(callee_key) = &self.exclusive_callee_key {
                    let sample = INTERP_OP_EXCLUSIVE_CALLEE_PROFILE.with(|profile| {
                        let mut profile = profile.borrow_mut();
                        let row = profile
                            .entry((callee_key.clone(), format!("{:?}", self.op)))
                            .or_default();
                        row.count += 1;
                        row.ns += u128::from(exclusive_ns);
                        interp_op_profile_sample_due(row.count, interp_op_sample_every())
                            .then(|| (row.count, row.ns.min(u128::from(u64::MAX)) as u64))
                    });
                    if let Some((count, total_ns)) = sample {
                        eprintln!(
                            "cruft-profile-op-exclusive-callee-sample: callee={} op={:?} count={} last_ns={} total_ns={} avg_ns={}",
                            callee_key,
                            self.op,
                            count,
                            exclusive_ns,
                            total_ns,
                            total_ns / count,
                        );
                    }
                }
            }
        }
        if self.records {
            if let (Some(frame_key), Some(member_key)) = (&self.frame_key, &self.member_key) {
                INTERP_MEMBER_OP_FRAME_PROFILE.with(|profile| {
                    let mut profile = profile.borrow_mut();
                    let row = profile
                        .entry((
                            frame_key.clone(),
                            format!("{:?}", self.op),
                            member_key.clone(),
                        ))
                        .or_default();
                    row.count += 1;
                    row.ns += ns as u128;
                });
            }
        }
        let sample_every = interp_op_sample_every();
        if self.records && interp_op_profile_sample_due(op_count, sample_every) {
            eprintln!(
                "cruft-profile-op-sample: op={:?} count={} last_ns={} total_ns={} avg_ns={} frame={} member={}",
                self.op,
                op_count,
                ns,
                op_total_ns,
                op_total_ns / op_count,
                self.frame_key.as_deref().unwrap_or("<unknown>"),
                self.member_key.as_deref().unwrap_or("<none>")
            );
        }
    }
}

pub(super) fn interp_member_op_profile_key(key: &str) -> String {
    if key.is_empty() {
        return "<empty>".to_string();
    }
    let mut out = String::with_capacity(key.len().min(40));
    for ch in key.chars().take(40) {
        if ch.is_ascii_alphanumeric() || matches!(ch, '_' | '$' | '-' | ':' | '.') {
            out.push(ch);
        } else {
            out.push('?');
        }
    }
    if key.chars().count() > 40 {
        out.push_str("...");
    }
    out
}

pub(super) fn loadlocal_value_profile_kind(value: &Value) -> &'static str {
    match value {
        Value::Undefined => "undefined",
        Value::Null => "null",
        Value::Boolean(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::BigInt(_) => "bigint",
        Value::Symbol(_) => "symbol",
        Value::Object(_) => "object",
    }
}

pub(super) fn record_loadlocal_frame_profile(frame_key: Option<String>, slot: u16, value: &Value) {
    let Some(frame_key) = frame_key else {
        return;
    };
    let kind = loadlocal_value_profile_kind(value).to_string();
    LOADLOCAL_FRAME_PROFILE.with(|profile| {
        let mut profile = profile.borrow_mut();
        *profile.entry((frame_key, slot, kind)).or_default() += 1;
    });
}
