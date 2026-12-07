use super::gc_config::{
    gc_between_jobs_trace_enabled, trace_gc_between_jobs_begin, trace_gc_between_jobs_end,
    GC_STRESS_AUTO_COLLECTION_ALLOC_INTERVAL,
};
use super::lejit_env::{
    jit_globally_disabled, lejit_entry_drain_gc_enabled, lejit_entry_gc_boundary_trace_enabled,
    lejit_entry_trace_enabled, safepoint_gc_phase_counters_enabled,
};
use super::lejit_osr_invoke_telemetry::{trace_entry_jit_gc_drain, trace_lejit_inline_helper_gate};
use super::lejit_telemetry::{record_entry_gc_boundary, record_safepoint_gc_phase_ns};
use super::runtime_env::runtime_env_truthy;
use super::{
    trace_realm_gc_debug_edge, RealmCollectionError, RealmRecord, Runtime, WeakCollectionSymbolKey,
    GC_INCREMENTAL_GLOBAL_EPHEMERON_SLICE_BUDGET, GC_INCREMENTAL_GLOBAL_MARK_SLICE_BUDGET,
    GC_INCREMENTAL_GLOBAL_SWEEP_SLICE_BUDGET, GC_INCREMENTAL_OWNER_MARK_SLICE_BUDGET,
    GC_INCREMENTAL_OWNER_SWEEP_SLICE_BUDGET, GC_INCREMENTAL_YOUNG_MARK_SLICE_BUDGET,
    GC_INCREMENTAL_YOUNG_SWEEP_SLICE_BUDGET,
};
use super::{AsyncResourceDestroyCell, FinalizationCell, FinalizationTarget};
use crate::value::{InternalKind, UpvalueCell, Value};
use crate::RuntimeError;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GlobalIncrementalGcPhase {
    Idle,
    Mark,
    Ephemeron,
    Sweep,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum YoungIncrementalGcPhase {
    Idle,
    Mark,
    Ephemeron,
    Sweep,
}

fn entry_execute_disabled() -> bool {
    if cfg!(test) {
        return runtime_env_truthy("CRUFT_LEJIT_ENTRY_EXECUTE_DISABLE");
    }
    static VALUE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *VALUE.get_or_init(|| runtime_env_truthy("CRUFT_LEJIT_ENTRY_EXECUTE_DISABLE"))
}

fn shared_entry_admission_census_enabled() -> bool {
    if cfg!(test) {
        return runtime_env_truthy("CRUFT_LEJIT_SHARED_ENTRY_ADMISSION_CENSUS");
    }
    static VALUE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *VALUE.get_or_init(|| runtime_env_truthy("CRUFT_LEJIT_SHARED_ENTRY_ADMISSION_CENSUS"))
}

fn record_shared_entry_admission_census(
    caller: &'static std::panic::Location<'static>,
    allowed: bool,
) {
    if !shared_entry_admission_census_enabled() {
        return;
    }
    static CENSUS: std::sync::OnceLock<
        std::sync::Mutex<std::collections::BTreeMap<(&'static str, u32, bool), u64>>,
    > = std::sync::OnceLock::new();
    static ROWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    if let Ok(mut census) = CENSUS
        .get_or_init(|| std::sync::Mutex::new(std::collections::BTreeMap::new()))
        .lock()
    {
        *census
            .entry((caller.file(), caller.line(), allowed))
            .or_default() += 1;
        if row == 1 || row.is_power_of_two() {
            let mut top = census
                .iter()
                .map(|(&(file, line, allowed), &count)| (count, file, line, allowed))
                .collect::<Vec<_>>();
            top.sort_by(|a, b| b.cmp(a));
            let detail = top
                .into_iter()
                .take(16)
                .map(|(count, file, line, allowed)| {
                    format!(
                        "{file}:{line}:{}={count}",
                        if allowed { "allow" } else { "deny" }
                    )
                })
                .collect::<Vec<_>>()
                .join(" ");
            eprintln!("[lejit-shared-entry-admission-census] rows={row} {detail}");
        }
    }
}

fn inline_helper_gate_trace_enabled() -> bool {
    if cfg!(test) {
        return runtime_env_truthy("CRUFT_LEJIT_INLINE_HELPER_GATE_TRACE");
    }
    static VALUE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *VALUE.get_or_init(|| runtime_env_truthy("CRUFT_LEJIT_INLINE_HELPER_GATE_TRACE"))
}

fn global_gc_cycle_trace_enabled() -> bool {
    if cfg!(test) {
        return runtime_env_truthy("CRUFT_GC_GLOBAL_CYCLE_TRACE");
    }
    static VALUE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *VALUE.get_or_init(|| runtime_env_truthy("CRUFT_GC_GLOBAL_CYCLE_TRACE"))
}

fn trace_global_gc_cycle(freed: usize, live: usize) {
    if !global_gc_cycle_trace_enabled() {
        return;
    }
    static CYCLES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let cycle = CYCLES.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    if cycle == 1 || cycle.is_power_of_two() {
        eprintln!("[gc-global-cycle] cycles={cycle} freed={freed} live={live}");
    }
}

fn trace_global_gc_start(live: usize, slots: usize, free: usize, roots: usize, ephemerons: usize) {
    if global_gc_cycle_trace_enabled() {
        eprintln!("[gc-global-cycle] phase=start live={live} slots={slots} free={free} roots={roots} ephemerons={ephemerons}");
    }
}

fn trace_global_gc_slice(phase: GlobalIncrementalGcPhase, processed: usize) {
    if !global_gc_cycle_trace_enabled() {
        return;
    }
    static SLICES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let slice = SLICES.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    if slice == 1 || slice.is_power_of_two() {
        eprintln!("[gc-global-cycle] phase={phase:?} slices={slice} processed={processed}");
    }
}

#[derive(Clone, Copy)]
struct EntryGcHookConfig {
    drain_enabled: bool,
    inline_trace_enabled: bool,
    boundary_trace_enabled: bool,
}

fn entry_gc_hook_config() -> EntryGcHookConfig {
    if cfg!(test) {
        return EntryGcHookConfig {
            drain_enabled: lejit_entry_drain_gc_enabled(),
            inline_trace_enabled: inline_helper_gate_trace_enabled(),
            boundary_trace_enabled: lejit_entry_gc_boundary_trace_enabled(),
        };
    }
    static CONFIG: std::sync::OnceLock<EntryGcHookConfig> = std::sync::OnceLock::new();
    *CONFIG.get_or_init(|| EntryGcHookConfig {
        drain_enabled: lejit_entry_drain_gc_enabled(),
        inline_trace_enabled: inline_helper_gate_trace_enabled(),
        boundary_trace_enabled: lejit_entry_gc_boundary_trace_enabled(),
    })
}
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

impl Runtime {

    pub(crate) fn register_upvalue_cell_owner(
        &mut self,
        owner: rusty_js_gc::ObjectId,
        cell: &UpvalueCell,
    ) {
        let key = std::rc::Rc::as_ptr(cell) as usize;
        let owners = self.upvalue_cell_owners.entry(key).or_default();
        if !owners.contains(&owner) {
            owners.push(owner);
        }
    }

    pub(crate) fn remember_upvalue_cell_write(&mut self, cell: &UpvalueCell, new: &Value) {
        self.remember_upvalue_cell_ptr_write(std::rc::Rc::as_ptr(cell) as usize, new);
    }

    pub(crate) fn remember_upvalue_cell_ptr_write(&mut self, key: usize, new: &Value) {
        let owners = self
            .upvalue_cell_owners
            .get(&key)
            .cloned()
            .unwrap_or_default();
        for owner in owners {
            self.remember_new_value_edge(owner, new);
        }
    }

    pub fn collect(&mut self) -> usize {
        self.gc_major_cycles = self.gc_major_cycles.wrapping_add(1);
        if self.runtime_churn_trace {
            self.runtime_churn.gc_full_cycles += 1;
        }
        self.collect_requested = false;
        self.active_owner_mark = None;
        self.active_global_mark = false;
        self.incremental_global_phase = GlobalIncrementalGcPhase::Idle;
        self.incremental_global_mark_edge_cursor = rusty_js_gc::RealmMarkCursor::default();
        self.incremental_global_ephemerons.clear();
        self.incremental_global_ephemeron_cursor = 0;
        self.incremental_global_ephemeron_changed = false;
        self.incremental_global_sweep = None;
        self.gc_pressure_requested = false;
        self.gc_explicit_collect_requested = false;
        self.incremental_mark_edge_cursor = rusty_js_gc::RealmMarkCursor::default();
        self.incremental_owner_sweep = None;
        self.end_young_cohort_at_safepoint();
        let mut roots = self.enumerate_roots();
        roots.extend(self.weak_symbol_key_value_roots());
        let mut ephemerons = self.weak_collection_ephemerons();
        ephemerons.extend(self.finalization_ephemerons());
        if gc_verify_mark_enabled() {
            self.dump_unreachable_live_objects("full-collect", None);
        }
        let freed = self.heap.collect_with_ephemerons(roots, ephemerons);
        self.run_post_sweep_hooks();
        freed
    }

    pub fn collect_realm(
        &mut self,
        owner: usize,
        roots: impl IntoIterator<Item = rusty_js_gc::ObjectId>,
    ) -> Result<usize, RealmCollectionError> {
        if let Some(global) = self.realms.get(owner).and_then(|realm| realm.global) {
            if let Some(global_owner) = self.heap.owner(global) {
                if global_owner != owner {
                    return Err(RealmCollectionError::CrossOwnerEdge(
                        rusty_js_gc::CrossOwnerEdge {
                            from: global,
                            from_owner: owner,
                            to: global,
                            to_owner: global_owner,
                        },
                    ));
                }
            }
        }

        if let Some(context) = self.realms.get(owner).and_then(|realm| realm.vm_context) {
            if let Some(context_owner) = self.heap.owner(context) {
                if context_owner != owner {
                    return Err(RealmCollectionError::CrossOwnerEdge(
                        rusty_js_gc::CrossOwnerEdge {
                            from: context,
                            from_owner: owner,
                            to: context,
                            to_owner: context_owner,
                        },
                    ));
                }
            }
        }

        if let Some(realm) = self.realms.get(owner) {
            for value in realm.globals_overrides.values() {
                if let Value::Object(object) = value {
                    if let Some(object_owner) = self.heap.owner(*object) {
                        if object_owner != owner {
                            return Err(RealmCollectionError::CrossOwnerEdge(
                                rusty_js_gc::CrossOwnerEdge {
                                    from: *object,
                                    from_owner: owner,
                                    to: *object,
                                    to_owner: object_owner,
                                },
                            ));
                        }
                    }
                }
            }
        }

        if let Some(modules) = self.compartment_module_routing.modules_for_realm(owner) {
            if let Some(modules_owner) = self.heap.owner(modules) {
                if modules_owner != owner {
                    return Err(RealmCollectionError::CrossOwnerEdge(
                        rusty_js_gc::CrossOwnerEdge {
                            from: modules,
                            from_owner: owner,
                            to: modules,
                            to_owner: modules_owner,
                        },
                    ));
                }
            }
        }

        if !self
            .realms
            .get(owner)
            .is_some_and(|realm| realm.independent_gc_allowed)
        {
            return Err(RealmCollectionError::RealmNotIndependentlyCollectable { owner });
        }

        let mut roots: Vec<_> = roots.into_iter().collect();
        roots.extend(self.weak_symbol_key_value_roots());
        let mut ephemerons = self.weak_collection_ephemerons();
        ephemerons.extend(self.finalization_ephemerons());
        let freed =
            self.heap
                .try_collect_realm_with_ephemerons(owner, roots, ephemerons)
                .map_err(|err| {
                    let edge = err.edges.into_iter().next().expect(
                        "checked realm collection returned an empty cross-owner edge report",
                    );
                    self.debug_realm_collection_edge(owner, &edge);
                    RealmCollectionError::CrossOwnerEdge(edge)
                })?;
        self.run_post_sweep_hooks();
        Ok(freed)
    }

    fn debug_realm_collection_edge(&self, owner: usize, edge: &rusty_js_gc::CrossOwnerEdge) {
        if std::env::var_os("CRUFT_REALM_GC_DEBUG").is_none() {
            return;
        }
        trace_realm_gc_debug_edge(
            owner,
            edge.from,
            edge.from_owner,
            self.obj(edge.from).internal_kind.kind_name(),
            &self.debug_object_name(edge.from),
            edge.to,
            edge.to_owner,
            self.obj(edge.to).internal_kind.kind_name(),
            &self.debug_object_name(edge.to),
            &self.describe_object_edge(edge.from, edge.to),
        );
    }

    fn debug_object_name(&self, id: rusty_js_gc::ObjectId) -> String {
        match &self.obj(id).internal_kind {
            InternalKind::Closure(c) if !c.proto.display_name.is_empty() => {
                format!(" name={}", c.proto.display_name)
            }
            InternalKind::Function(f) if !f.name.is_empty() => {
                format!(" name={}", f.name)
            }
            _ => String::new(),
        }
    }

    fn describe_object_edge(
        &self,
        from: rusty_js_gc::ObjectId,
        to: rusty_js_gc::ObjectId,
    ) -> String {
        let obj = self.obj(from);
        if obj.proto == Some(to) {
            return "[[Prototype]]".to_string();
        }
        if obj.viewed_buffer == Some(to) {
            return "[[ViewedArrayBuffer]]".to_string();
        }
        if obj.private_home == Some(to) {
            return "[[PrivateHome]]".to_string();
        }
        if obj.private_outer_homes.contains(&to) {
            return "[[PrivateOuterHome]]".to_string();
        }
        if obj.private_pending_homes.contains(&to) {
            return "[[PrivatePendingHome]]".to_string();
        }
        for (index, value) in obj.shape_values.iter().enumerate() {
            if matches!(value, Value::Object(id) if *id == to) {
                return format!("shape_values[{index}]");
            }
        }
        for (index, value) in obj.dense_elements.iter().enumerate() {
            if matches!(value, Value::Object(id) if *id == to) {
                return format!("dense_elements[{index}]");
            }
        }
        for (key, desc) in &obj.properties {
            if matches!(&desc.value, Value::Object(id) if *id == to) {
                return format!("property {}", key.as_str());
            }
            if matches!(&desc.getter, Some(Value::Object(id)) if *id == to) {
                return format!("getter {}", key.as_str());
            }
            if matches!(&desc.setter, Some(Value::Object(id)) if *id == to) {
                return format!("setter {}", key.as_str());
            }
        }
        format!("internal {}", obj.internal_kind.kind_name())
    }

    pub fn close_compartment_realm(&mut self, owner: usize) -> Result<usize, RealmCollectionError> {
        if owner == 0 || owner >= self.realms.len() {
            return Ok(0);
        }
        if self.current_realm == owner {
            return Err(RealmCollectionError::RealmNotIndependentlyCollectable { owner });
        }

        self.compartment_module_routing.remove_realm(owner);
        self.realm_module_registries.remove(&owner);
        self.scrub_foreign_callable_prototypes_pointing_to_realm(owner);

        let mut tombstone = RealmRecord::default();
        tombstone.independent_gc_allowed = true;
        self.realms[owner] = tombstone;

        let roots = self.enumerate_roots();
        self.collect_realm(owner, roots)
    }

    fn scrub_foreign_callable_prototypes_pointing_to_realm(&mut self, owner: usize) {
        let ids: Vec<_> = self.heap.live_object_ids().collect();
        for id in ids {
            let Some(from_owner) = self.heap.owner(id) else {
                continue;
            };
            if from_owner == owner {
                continue;
            }

            let kept_function_roots = match &self.obj(id).internal_kind {
                InternalKind::Function(function) => Some(
                    function
                        .roots
                        .iter()
                        .filter(|value| self.heap.owner(**value) != Some(owner))
                        .cloned()
                        .collect::<Vec<_>>(),
                ),
                _ => None,
            };
            if let Some(roots) = kept_function_roots {
                if let InternalKind::Function(function) = &mut self.obj_mut(id).internal_kind {
                    function.roots = roots;
                }
            }
            let is_callable = matches!(
                self.obj(id).internal_kind,
                InternalKind::Function(_)
                    | InternalKind::Closure(_)
                    | InternalKind::BoundFunction(_)
            );
            if !is_callable {
                continue;
            }
            let Some(proto) = self.obj(id).proto else {
                continue;
            };
            if self.heap.owner(proto) != Some(owner) {
                continue;
            }
            let replacement = self
                .realms
                .get(from_owner)
                .and_then(|realm| realm.function_prototype)
                .filter(|candidate| self.heap.owner(*candidate) == Some(from_owner));
            self.obj_mut(id).proto = replacement;
        }
    }

    pub(super) fn begin_owner_mark_for_collection(
        &mut self,
        owner: usize,
        roots: impl IntoIterator<Item = rusty_js_gc::ObjectId>,
    ) {
        self.heap.begin_mark_realm(owner, roots);
        if gc_verify_mark_enabled() {
            eprintln!(
                "[gc-verify-mark] phase=begin owner={owner} heap_len={} job_queue_len={}",
                self.heap.len(),
                self.job_queue.microtask_count() + self.job_queue.macrotask_count()
            );
        }
        self.active_owner_mark = Some(owner);
        self.incremental_mark_edge_cursor = rusty_js_gc::RealmMarkCursor::default();
        self.incremental_owner_sweep = None;
    }

    pub(super) fn drain_owner_mark_for_collection(&mut self, owner: usize) {

        let mut cursor = std::mem::take(&mut self.incremental_mark_edge_cursor);
        self.heap.drain_mark_realm_with_cursor(owner, &mut cursor);
        self.incremental_mark_edge_cursor = cursor;
    }

    pub(super) fn step_owner_mark_for_collection(&mut self, owner: usize, budget: usize) -> usize {
        if self.runtime_churn_trace {
            let mut profile = rusty_js_gc::RealmMarkSliceProfile::default();
            let processed = self.heap.mark_owner_slice_with_cursor_profiled(
                owner,
                budget,
                &mut self.incremental_mark_edge_cursor,
                &mut profile,
            );
            self.runtime_churn.gc_owner_mark_profile_slices += 1;
            self.runtime_churn.gc_owner_mark_scanned_slots += profile.scanned_slots;
            self.runtime_churn.gc_owner_mark_selected_objects += profile.selected_objects;
            self.runtime_churn.gc_owner_mark_traced_edges += profile.traced_edges;
            self.runtime_churn.gc_owner_mark_validated_edges += profile.validated_edges;
            self.runtime_churn.gc_owner_mark_trace_ns += profile.trace_ns;
            self.runtime_churn.gc_owner_mark_edge_validation_ns += profile.edge_validation_ns;
            self.runtime_churn.gc_owner_mark_trace_categories += profile.trace_categories;
            processed
        } else {
            self.heap.mark_owner_slice_with_cursor(
                owner,
                budget,
                &mut self.incremental_mark_edge_cursor,
            )
        }
    }

    pub(super) fn finish_owner_mark_for_collection(&mut self, owner: usize) -> usize {
        self.drain_owner_mark_for_collection(owner);
        self.verify_owner_mark_completeness(owner, "finish-drain");
        let freed = self.heap.sweep_marked_realm(owner);
        if self.runtime_churn_trace {
            self.runtime_churn.gc_owner_cycles_finished += 1;
        }
        if self.active_owner_mark == Some(owner) {
            self.active_owner_mark = None;
        }
        self.incremental_mark_edge_cursor = rusty_js_gc::RealmMarkCursor::default();
        self.incremental_owner_sweep = None;
        self.run_post_sweep_hooks();
        self.gc_stress_last_alloc_count = self.heap.alloc_count();
        freed
    }

    fn run_post_sweep_hooks(&mut self) {
        self.prune_dead_composite_registry();

        {
            let heap = &self.heap;
            self.napi_state
                .clear_dead_weak_refs(|id| heap.get(id).is_none());
        }
        let dead_napi_wraps = self
            .napi_state
            .dead_wrapped_object_ids(|id| self.heap.get(id).is_none());
        self.napi_state
            .finalize_dead_wrapped_object_ids(&dead_napi_wraps);
        self.clear_dead_buffer_side_tables();
        if self.has_weak_refs {
            self.clear_dead_weak_refs();
        }
        if self.has_weak_collections {
            self.clear_dead_weak_collections();
        }
        if !self.finalization_cells.is_empty() {
            self.enqueue_dead_finalization_cells();
        }
        if !self.async_resource_destroy_cells.is_empty() {
            self.enqueue_dead_async_resource_destroy_cells();
        }
    }

    fn prune_dead_composite_registry(&mut self) {
        self.composite_registry.retain(|_, id| {
            self.heap
                .get(*id)
                .is_some_and(|object| matches!(object.internal_kind, InternalKind::Composite))
        });
    }

    fn clear_dead_buffer_side_tables(&mut self) {
        self.clear_dead_array_buffer_side_tables();
    }

    fn finish_owner_mark_incremental_at_safepoint(&mut self, owner: usize) -> Option<usize> {
        if self.runtime_churn_trace {
            self.runtime_churn.gc_owner_sweep_slices += 1;
        }
        let state = self
            .incremental_owner_sweep
            .get_or_insert_with(rusty_js_gc::RealmSweepState::default);
        let sweep_t0 = self.runtime_churn_trace.then(std::time::Instant::now);
        let complete = self.heap.sweep_marked_realm_slice(
            owner,
            GC_INCREMENTAL_OWNER_SWEEP_SLICE_BUDGET,
            state,
        );
        if let Some(sweep_t0) = sweep_t0 {
            self.runtime_churn.gc_owner_sweep_ns += sweep_t0.elapsed().as_nanos();
        }
        if !complete {
            return None;
        }
        let freed = self
            .incremental_owner_sweep
            .take()
            .map(|state| state.freed)
            .unwrap_or(0);
        if self.active_owner_mark == Some(owner) {
            self.active_owner_mark = None;
        }
        if self.runtime_churn_trace {
            self.runtime_churn.gc_owner_cycles_finished += 1;
        }
        self.incremental_mark_edge_cursor = rusty_js_gc::RealmMarkCursor::default();
        let post_sweep_t0 = self.runtime_churn_trace.then(std::time::Instant::now);
        self.run_post_sweep_hooks();
        if let Some(post_sweep_t0) = post_sweep_t0 {
            self.runtime_churn.gc_owner_post_sweep_ns += post_sweep_t0.elapsed().as_nanos();
        }
        self.gc_stress_last_alloc_count = self.heap.alloc_count();
        Some(freed)
    }

    pub(super) fn advance_owner_mark_at_safepoint(&mut self, owner: usize) -> Option<usize> {
        if self.incremental_owner_sweep.is_some() {
            return self.finish_owner_mark_incremental_at_safepoint(owner);
        }
        let mark_t0 = self.runtime_churn_trace.then(std::time::Instant::now);
        let processed =
            self.step_owner_mark_for_collection(owner, GC_INCREMENTAL_OWNER_MARK_SLICE_BUDGET);
        if let Some(mark_t0) = mark_t0 {
            self.runtime_churn.gc_owner_mark_ns += mark_t0.elapsed().as_nanos();
        }
        if processed == 0 {
            self.verify_owner_mark_completeness(owner, "incremental-fixpoint");
            return self.finish_owner_mark_incremental_at_safepoint(owner);
        }
        if self.runtime_churn_trace {
            self.runtime_churn.gc_owner_mark_slices += 1;
        }
        None
    }

    pub(super) fn start_owner_mark_at_safepoint(&mut self, owner: usize) -> bool {
        if self.has_weak_collections || !self.finalization_cells.is_empty() {
            return false;
        }
        if !self
            .realms
            .get(owner)
            .is_some_and(|realm| realm.independent_gc_allowed)
        {
            return false;
        }
        let mut roots = self.enumerate_roots();
        if roots.iter().any(|root| {
            self.heap
                .owner(*root)
                .is_some_and(|root_owner| root_owner != owner)
        }) {
            return false;
        }
        roots.extend(self.weak_symbol_key_value_roots());
        self.begin_owner_mark_for_collection(owner, roots);
        if self.runtime_churn_trace {
            self.runtime_churn.gc_owner_cycles_started += 1;
        }
        true
    }

    pub(super) fn satb_barrier_old_value(&mut self, holder: rusty_js_gc::ObjectId, old: &Value) {
        if self.active_global_mark {
            if let Value::Object(old_id) = old {
                self.heap.enqueue_mark_global(*old_id);
            }
            return;
        }
        let Some(owner) = self.active_owner_mark else {
            return;
        };
        if self.heap.owner(holder) != Some(owner) {
            return;
        }
        let Value::Object(old_id) = old else {
            return;
        };
        if self.heap.owner(*old_id) == Some(owner) {
            self.heap.enqueue_mark_owner(owner, *old_id);
        }
    }

    pub(super) fn remember_new_value_edge(&mut self, holder: rusty_js_gc::ObjectId, new: &Value) {
        let (Some(ceiling), Value::Object(target)) = (self.young_cohort_ceiling, new) else {
            return;
        };
        self.heap
            .remember_old_to_cohort_edge(holder, *target, ceiling);
    }

    pub(super) fn record_global_ephemeron_mutation(
        &mut self,
        collection: rusty_js_gc::ObjectId,
        key: &Value,
        value: &Value,
    ) {
        if !self.active_global_mark
            || !matches!(
                self.object_get(collection, "__is_weakmap"),
                Value::Boolean(true)
            )
        {
            return;
        }
        let (Value::Object(key), Value::Object(value)) = (key, value) else {
            return;
        };
        self.incremental_global_ephemerons.push((*key, *value));
    }

    fn object_id_from_weak_storage_key(key: &str) -> Option<rusty_js_gc::ObjectId> {
        key.strip_prefix("__objkey@")?
            .parse::<u32>()
            .ok()
            .map(rusty_js_gc::ObjectId)
    }

    pub fn register_weak_ref_object(&mut self, id: rusty_js_gc::ObjectId) {
        self.has_weak_refs = true;
        self.weak_ref_objects.push(id);
    }

    pub fn unregister_weak_ref_object(&mut self, id: rusty_js_gc::ObjectId) {
        self.weak_ref_objects.retain(|registered| *registered != id);
        self.has_weak_refs = !self.weak_ref_objects.is_empty();
    }

    pub(crate) fn register_weak_collection_object(&mut self, id: rusty_js_gc::ObjectId) {
        self.has_weak_collections = true;
        self.weak_collection_objects.push(id);
    }

    pub(crate) fn register_weak_collection_symbol_key(
        &mut self,
        collection: rusty_js_gc::ObjectId,
        storage: rusty_js_gc::ObjectId,
        key: String,
        symbol: &Rc<String>,
    ) {
        self.weak_collection_symbol_keys.retain(|entry| {
            !(entry.collection == collection && entry.storage == storage && entry.key == key)
        });
        self.weak_collection_symbol_keys
            .push(WeakCollectionSymbolKey {
                collection,
                storage,
                key,
                symbol: Rc::downgrade(symbol),
            });
    }

    pub(super) fn unregister_weak_collection_symbol_key(
        &mut self,
        collection: rusty_js_gc::ObjectId,
        storage: rusty_js_gc::ObjectId,
        key: &str,
    ) {
        self.weak_collection_symbol_keys.retain(|entry| {
            !(entry.collection == collection && entry.storage == storage && entry.key == key)
        });
    }

    fn weak_symbol_key_value_roots(&self) -> Vec<rusty_js_gc::ObjectId> {
        let mut roots = Vec::new();
        for entry in &self.weak_collection_symbol_keys {
            if entry.symbol.upgrade().is_none() {
                continue;
            }
            if self.heap.get(entry.collection).is_none() || self.heap.get(entry.storage).is_none() {
                continue;
            }
            if !matches!(
                self.object_get(entry.collection, "__is_weakmap"),
                Value::Boolean(true)
            ) {
                continue;
            }
            if let Value::Object(value_id) = self.object_get(entry.storage, &entry.key) {
                roots.push(value_id);
            }
        }
        roots
    }

    fn weak_collection_ephemerons(&self) -> Vec<(rusty_js_gc::ObjectId, rusty_js_gc::ObjectId)> {
        let mut ephemerons = Vec::new();
        for collection in self.weak_collection_objects.iter().copied() {
            if self.heap.get(collection).is_none() {
                continue;
            }
            if !matches!(
                self.object_get(collection, "__is_weakmap"),
                Value::Boolean(true)
            ) {
                continue;
            }
            let storage = match self.object_get(collection, "__map_data") {
                Value::Object(id) => id,
                _ => continue,
            };
            let Some(storage_obj) = self.heap.get(storage) else {
                continue;
            };
            for (key, desc) in &storage_obj.properties {
                let key_s = key.to_string_content();
                let Some(key_id) = Self::object_id_from_weak_storage_key(&key_s) else {
                    continue;
                };
                if let Value::Object(value_id) = desc.value {
                    ephemerons.push((key_id, value_id));
                }
            }
        }
        ephemerons
    }

    fn finalization_ephemerons(&self) -> Vec<(rusty_js_gc::ObjectId, rusty_js_gc::ObjectId)> {
        let mut ephemerons = Vec::new();
        for cell in &self.finalization_cells {
            if let Value::Object(held) = cell.held_value {
                ephemerons.push((cell.registry, held));
            }
        }
        ephemerons
    }

    pub(super) fn clear_dead_weak_refs(&mut self) {
        self.weak_ref_objects = self
            .weak_ref_objects
            .iter()
            .copied()
            .filter(|id| self.heap.get(*id).is_some())
            .collect();
        self.has_weak_refs = !self.weak_ref_objects.is_empty();
        for weak_ref in self.weak_ref_objects.clone() {
            let target = match self.heap.get(weak_ref) {
                Some(obj) if obj.has_own_str("__weakref_target") => obj
                    .get_own("__weakref_target")
                    .map(|desc| desc.value.clone()),
                _ => None,
            };
            let Some(Value::Object(target)) = target else {
                continue;
            };
            if self.heap.get(target).is_none() {
                if let Some(obj) = self.try_obj_mut(weak_ref) {
                    if let Some(desc) = obj.get_own_mut("__weakref_target") {
                        desc.value = Value::Undefined;
                    }
                }
            }
        }
    }

    pub(super) fn clear_dead_weak_collections(&mut self) {
        self.weak_collection_objects = self
            .weak_collection_objects
            .iter()
            .copied()
            .filter(|id| self.heap.get(*id).is_some())
            .collect();
        self.has_weak_collections = !self.weak_collection_objects.is_empty();
        let collections = self.weak_collection_objects.clone();
        let mut storage_removals: HashMap<rusty_js_gc::ObjectId, HashSet<String>> = HashMap::new();
        let mut orig_key_removals: HashMap<rusty_js_gc::ObjectId, HashSet<String>> = HashMap::new();

        for collection in collections {
            let is_weak_map = matches!(
                self.object_get(collection, "__is_weakmap"),
                Value::Boolean(true)
            );
            let is_weak_set = matches!(
                self.object_get(collection, "__is_weakset"),
                Value::Boolean(true)
            );
            if !is_weak_map && !is_weak_set {
                continue;
            }
            let storage = match if is_weak_map {
                self.object_get(collection, "__map_data")
            } else {
                self.object_get(collection, "__set_data")
            } {
                Value::Object(id) => id,
                _ => continue,
            };
            let orig_keys = if is_weak_map {
                match self.object_get(collection, "__map_orig_keys") {
                    Value::Object(id) => Some(id),
                    _ => None,
                }
            } else {
                None
            };
            let Some(storage_obj) = self.heap.get(storage) else {
                continue;
            };
            for key in storage_obj.properties.keys() {
                let key_s = key.to_string_content();
                let Some(key_id) = Self::object_id_from_weak_storage_key(&key_s) else {
                    continue;
                };
                if self.heap.get(key_id).is_none() {
                    storage_removals
                        .entry(storage)
                        .or_default()
                        .insert(key_s.clone());
                    if let Some(orig_keys) = orig_keys {
                        orig_key_removals
                            .entry(orig_keys)
                            .or_default()
                            .insert(key_s);
                    }
                }
            }
        }

        for (storage, keys) in storage_removals {
            if let Some(obj) = self.try_obj_mut(storage) {
                obj.properties
                    .retain(|key, _| !keys.contains(&key.to_string_content()));
            }
        }
        for (storage, keys) in orig_key_removals {
            if let Some(obj) = self.try_obj_mut(storage) {
                obj.properties
                    .retain(|key, _| !keys.contains(&key.to_string_content()));
            }
        }

        let mut symbol_storage_removals: HashMap<rusty_js_gc::ObjectId, HashSet<String>> =
            HashMap::new();
        self.weak_collection_symbol_keys.retain(|entry| {
            let collection_live = self.heap.get(entry.collection).is_some();
            let storage_live = self.heap.get(entry.storage).is_some();
            let symbol_live = entry.symbol.upgrade().is_some();
            if collection_live && storage_live && !symbol_live {
                symbol_storage_removals
                    .entry(entry.storage)
                    .or_default()
                    .insert(entry.key.clone());
            }
            collection_live && storage_live && symbol_live
        });
        for (storage, keys) in symbol_storage_removals {
            if let Some(obj) = self.try_obj_mut(storage) {
                obj.properties
                    .retain(|key, _| !keys.contains(&key.to_string_content()));
            }
        }
    }

    pub fn register_finalization_cell(
        &mut self,
        registry: rusty_js_gc::ObjectId,
        target: Value,
        held_value: Value,
        unregister_token: Option<Value>,
    ) {
        let target = match target {
            Value::Object(id) => FinalizationTarget::Object(id),
            Value::Symbol(symbol) => FinalizationTarget::Symbol(Rc::downgrade(&symbol)),
            _ => return,
        };
        let id = self.next_finalization_cell_id;
        self.next_finalization_cell_id = self.next_finalization_cell_id.saturating_add(1);
        self.finalization_cells.push(FinalizationCell {
            id,
            registry,
            target,
            held_value,
            unregister_token,
            enqueued: false,
        });
    }

    pub fn unregister_finalization_cells(&mut self, token: &Value) -> bool {
        let before = self.finalization_cells.len();
        self.finalization_cells.retain(|cell| {
            !cell
                .unregister_token
                .as_ref()
                .is_some_and(|candidate| crate::abstract_ops::same_value(candidate, token))
        });
        self.finalization_cells.len() != before
    }

    pub fn register_async_resource_destroy_cell(
        &mut self,
        target: rusty_js_gc::ObjectId,
        async_id: f64,
    ) {
        if !async_id.is_finite() || async_id < 0.0 {
            return;
        }
        self.async_resource_destroy_cells
            .retain(|cell| cell.target != target && cell.async_id != async_id);
        self.async_resource_destroy_cells
            .push(AsyncResourceDestroyCell {
                target,
                async_id,
                enqueued: false,
            });
    }

    pub fn unregister_async_resource_destroy_cell(&mut self, async_id: f64) {
        self.async_resource_destroy_cells
            .retain(|cell| cell.async_id != async_id);
    }

    pub fn record_async_hook_fatal_exception(&mut self, error: RuntimeError) {
        if self.pending_async_hook_fatal.is_some() {
            return;
        }
        let value = match error {
            RuntimeError::Thrown(value) => value,
            other => Value::String(std::rc::Rc::new(crate::value::JsString::from(format!(
                "{other:?}"
            )))),
        };
        self.pending_async_hook_fatal = Some(value);
    }

    pub fn take_async_hook_fatal_exception(&mut self) -> Option<Value> {
        self.pending_async_hook_fatal.take()
    }

    fn enqueue_dead_async_resource_destroy_cells(&mut self) {
        let mut enqueue_ids = Vec::new();
        self.async_resource_destroy_cells.retain_mut(|cell| {
            if cell.enqueued {
                return true;
            }
            if self.heap.get(cell.target).is_some() {
                return true;
            }
            cell.enqueued = true;
            enqueue_ids.push(cell.async_id);
            true
        });
        for async_id in enqueue_ids {
            self.enqueue_nexttick_rooted(
                "AsyncResourceDestroyFinalizationJob",
                Vec::new(),
                move |rt| {
                    if let Some(callback) = rt.async_resource_destroy_callback {
                        callback(rt, async_id)?;
                    }
                    rt.unregister_async_resource_destroy_cell(async_id);
                    Ok(())
                },
            );
        }
    }

    pub(super) fn enqueue_dead_finalization_cells(&mut self) {
        let mut enqueue_ids = Vec::new();
        self.finalization_cells
            .retain(|cell| cell.enqueued || self.heap.get(cell.registry).is_some());
        for cell in &mut self.finalization_cells {
            if cell.enqueued {
                continue;
            }
            let target_dead = match &cell.target {
                FinalizationTarget::Object(target) => self.heap.get(*target).is_none(),
                FinalizationTarget::Symbol(target) => target.upgrade().is_none(),
            };
            if target_dead {
                cell.enqueued = true;
                enqueue_ids.push(cell.id);
            }
        }
        for cell_id in enqueue_ids {

            self.enqueue_microtask_rooted(
                "FinalizationRegistryCleanupJob",
                Vec::new(),
                move |rt| rt.run_finalization_cleanup_job(cell_id),
            );
        }
    }

    fn run_finalization_cleanup_job(&mut self, cell_id: u64) -> Result<(), RuntimeError> {
        let Some(cell) = self
            .finalization_cells
            .iter()
            .find(|cell| cell.id == cell_id)
            .cloned()
        else {
            return Ok(());
        };
        let cleanup = self.object_get(cell.registry, "__finalization_cleanup");
        let result = self.call_function(cleanup, Value::Undefined, vec![cell.held_value]);
        self.finalization_cells.retain(|cell| cell.id != cell_id);
        result.map(|_| ())
    }
    pub(crate) fn maybe_collect_between_jobs(&mut self) {
        if (self.collect_requested || self.active_global_mark) && self.active_job_roots.is_empty() {
            let trace = gc_between_jobs_trace_enabled();
            let t0 = trace.then(std::time::Instant::now);
            if trace {
                trace_gc_between_jobs_begin(self.collect_requested, self.active_job_roots.len());
            }

            if self.active_global_mark || self.gc_pressure_requested {
                let _ = self.collect_at_safepoint_if_requested();
            } else {
                self.collect();
            }
            if let Some(t0) = t0 {
                trace_gc_between_jobs_end(
                    t0.elapsed().as_secs_f64() * 1000.0,
                    self.collect_requested,
                    self.active_job_roots.len(),
                );
            }
        }
    }

    pub fn request_collect(&mut self) {
        if self.runtime_churn_trace {
            self.runtime_churn.gc_requests += 1;
            if self.collect_requested {
                self.runtime_churn.gc_request_coalesced += 1;
            }
        }
        self.gc_request_epoch = self.gc_request_epoch.wrapping_add(1);
        self.collect_requested = true;
        self.gc_explicit_collect_requested = true;
    }

    pub(crate) fn request_collect_from_allocation_pressure(&mut self) {
        self.gc_pressure_requested = true;
        if self.runtime_churn_trace {
            self.runtime_churn.gc_requests += 1;
            if self.collect_requested {
                self.runtime_churn.gc_request_coalesced += 1;
            }
        }
        self.gc_request_epoch = self.gc_request_epoch.wrapping_add(1);
        self.collect_requested = true;
    }

    fn begin_global_mark_at_safepoint(&mut self) {
        debug_assert!(!self.active_global_mark);
        self.end_young_cohort_at_safepoint();
        let mut roots = self.enumerate_roots();
        roots.extend(self.weak_symbol_key_value_roots());
        let mut ephemerons = self.weak_collection_ephemerons();
        ephemerons.extend(self.finalization_ephemerons());
        trace_global_gc_start(
            self.heap.live_count(),
            self.heap.len(),
            self.heap.free_len(),
            roots.len(),
            ephemerons.len(),
        );
        self.heap.begin_mark_global(roots);
        self.active_global_mark = true;
        self.incremental_global_phase = GlobalIncrementalGcPhase::Mark;
        self.incremental_global_mark_edge_cursor = rusty_js_gc::RealmMarkCursor::default();
        self.incremental_global_ephemerons = ephemerons;
        self.incremental_global_ephemeron_cursor = 0;
        self.incremental_global_ephemeron_changed = false;
        self.incremental_global_sweep = None;
        self.collect_requested = false;
        self.gc_pressure_requested = false;
        self.gc_explicit_collect_requested = false;
    }

    pub(super) fn begin_young_cohort_at_safepoint(&mut self) -> bool {
        if self.active_global_mark
            || self.active_owner_mark.is_some()
            || self.young_cohort_ceiling.is_some()
            || self.young_incremental_phase != YoungIncrementalGcPhase::Idle
        {
            return false;
        }
        let ceiling = self.heap.allocation_serial_ceiling();
        if !self.heap.begin_allocation_cohort(ceiling) {
            return false;
        }
        self.young_cohort_ceiling = Some(ceiling);
        true
    }

    pub(super) fn end_young_cohort_at_safepoint(&mut self) {
        self.young_cohort_ceiling = None;
        self.young_incremental_phase = YoungIncrementalGcPhase::Idle;
        self.young_cohort_mark_epoch = None;
        self.young_cohort_collection_ceiling = None;
        self.young_cohort_sweep = None;
        self.young_cohort_ephemerons.clear();
        self.young_cohort_ephemeron_cursor = 0;
        self.young_cohort_ephemeron_changed = false;
        let _ = self.heap.end_allocation_cohort();
        let _ = self.heap.take_remembered_cohort_edges();
    }

    pub(super) fn begin_young_cohort_mark_at_safepoint(&mut self) -> bool {
        if self.active_global_mark
            || self.active_owner_mark.is_some()
            || self.young_incremental_phase != YoungIncrementalGcPhase::Idle
        {
            return false;
        }
        let Some(ceiling) = self.young_cohort_ceiling.take() else {
            return false;
        };
        let Some((recorded_ceiling, members)) = self.heap.end_allocation_cohort() else {
            return false;
        };
        debug_assert_eq!(recorded_ceiling, ceiling);
        let mut roots = self.enumerate_roots();
        roots.extend(
            self.heap
                .take_remembered_cohort_edges()
                .into_iter()
                .map(|(_, target)| target),
        );
        let epoch = self.heap.begin_allocation_cohort_mark(ceiling, roots);
        let mut ephemerons = self.weak_collection_ephemerons();
        ephemerons.extend(self.finalization_ephemerons());
        self.young_cohort_mark_epoch = Some(epoch);
        self.young_cohort_ephemerons = ephemerons;
        self.young_cohort_ephemeron_cursor = 0;
        self.young_cohort_ephemeron_changed = false;
        self.young_cohort_collection_ceiling = Some(ceiling);
        self.young_cohort_sweep = Some(rusty_js_gc::AllocationCohortSweepState {
            members,
            ..Default::default()
        });
        self.young_incremental_phase = YoungIncrementalGcPhase::Mark;
        true
    }

    pub(super) fn advance_young_cohort_at_safepoint(&mut self) -> Option<usize> {
        let epoch = self.young_cohort_mark_epoch?;
        let ceiling = self.young_cohort_collection_ceiling?;
        match self.young_incremental_phase {
            YoungIncrementalGcPhase::Idle => None,
            YoungIncrementalGcPhase::Mark => {
                if self.heap.mark_allocation_cohort_slice(
                    ceiling,
                    epoch,
                    GC_INCREMENTAL_YOUNG_MARK_SLICE_BUDGET,
                ) == 0
                {
                    debug_assert!(self.heap.allocation_cohort_mark_complete());
                    self.young_incremental_phase = YoungIncrementalGcPhase::Ephemeron;
                }
                None
            }
            YoungIncrementalGcPhase::Ephemeron => {
                let end = (self.young_cohort_ephemeron_cursor
                    + GC_INCREMENTAL_GLOBAL_EPHEMERON_SLICE_BUDGET)
                    .min(self.young_cohort_ephemerons.len());
                for &(key, value) in
                    &self.young_cohort_ephemerons[self.young_cohort_ephemeron_cursor..end]
                {
                    self.young_cohort_ephemeron_changed |= self
                        .heap
                        .mark_allocation_cohort_ephemeron(key, value, ceiling, epoch);
                }
                self.young_cohort_ephemeron_cursor = end;
                if end == self.young_cohort_ephemerons.len() {
                    if self.young_cohort_ephemeron_changed {
                        self.young_incremental_phase = YoungIncrementalGcPhase::Mark;
                    } else {
                        self.young_incremental_phase = YoungIncrementalGcPhase::Sweep;
                    }
                    self.young_cohort_ephemeron_cursor = 0;
                    self.young_cohort_ephemeron_changed = false;
                }
                None
            }
            YoungIncrementalGcPhase::Sweep => {
                let complete = self.heap.sweep_allocation_cohort_slice(
                    ceiling,
                    epoch,
                    GC_INCREMENTAL_YOUNG_SWEEP_SLICE_BUDGET,
                    self.young_cohort_sweep.as_mut()?,
                );
                if !complete {
                    return None;
                }
                let freed = self
                    .young_cohort_sweep
                    .take()
                    .map(|state| state.freed)
                    .unwrap_or(0);
                self.young_incremental_phase = YoungIncrementalGcPhase::Idle;
                self.young_cohort_mark_epoch = None;
                self.young_cohort_collection_ceiling = None;
                self.run_post_sweep_hooks();
                Some(freed)
            }
        }
    }

    #[cfg(test)]
    pub(super) fn collect_young_cohort_at_safepoint_for_test(&mut self) -> Option<usize> {
        if !self.begin_young_cohort_mark_at_safepoint() {
            return None;
        }
        loop {
            if let Some(freed) = self.advance_young_cohort_at_safepoint() {
                return Some(freed);
            }
        }
    }

    fn finish_global_mark_at_safepoint(&mut self) -> Option<usize> {
        let state = self
            .incremental_global_sweep
            .get_or_insert_with(rusty_js_gc::RealmSweepState::default);
        if !self
            .heap
            .sweep_global_slice(GC_INCREMENTAL_GLOBAL_SWEEP_SLICE_BUDGET, state)
        {
            return None;
        }
        let freed = self
            .incremental_global_sweep
            .take()
            .map(|state| state.freed)
            .unwrap_or(0);
        self.active_global_mark = false;
        self.incremental_global_phase = GlobalIncrementalGcPhase::Idle;
        self.incremental_global_mark_edge_cursor = rusty_js_gc::RealmMarkCursor::default();
        self.incremental_global_ephemerons.clear();
        self.incremental_global_ephemeron_cursor = 0;
        self.incremental_global_ephemeron_changed = false;
        self.run_post_sweep_hooks();
        if !self.gc_explicit_collect_requested {
            self.collect_requested = false;
            self.gc_pressure_requested = false;
        }
        self.gc_explicit_collect_requested = false;
        self.gc_stress_last_alloc_count = self.heap.alloc_count();
        trace_global_gc_cycle(freed, self.heap.live_count());
        Some(freed)
    }

    fn advance_global_mark_at_safepoint(&mut self) -> Option<usize> {
        debug_assert!(self.active_global_mark);
        match self.incremental_global_phase {
            GlobalIncrementalGcPhase::Mark => {
                let processed = self.heap.mark_global_slice_with_cursor(
                    GC_INCREMENTAL_GLOBAL_MARK_SLICE_BUDGET,
                    &mut self.incremental_global_mark_edge_cursor,
                );
                trace_global_gc_slice(GlobalIncrementalGcPhase::Mark, processed);
                if processed == 0 {
                    self.incremental_global_phase = GlobalIncrementalGcPhase::Ephemeron;
                    self.incremental_global_ephemeron_cursor = 0;
                    self.incremental_global_ephemeron_changed = false;
                }
                None
            }
            GlobalIncrementalGcPhase::Ephemeron => {
                let end = (self.incremental_global_ephemeron_cursor
                    + GC_INCREMENTAL_GLOBAL_EPHEMERON_SLICE_BUDGET)
                    .min(self.incremental_global_ephemerons.len());
                for &(key, value) in &self.incremental_global_ephemerons
                    [self.incremental_global_ephemeron_cursor..end]
                {
                    self.incremental_global_ephemeron_changed |=
                        self.heap.mark_global_ephemeron(key, value);
                }
                self.incremental_global_ephemeron_cursor = end;
                trace_global_gc_slice(GlobalIncrementalGcPhase::Ephemeron, end);
                if end == self.incremental_global_ephemerons.len() {
                    if self.incremental_global_ephemeron_changed {
                        self.incremental_global_phase = GlobalIncrementalGcPhase::Mark;
                    } else {
                        self.incremental_global_phase = GlobalIncrementalGcPhase::Sweep;
                    }
                    self.incremental_global_ephemeron_cursor = 0;
                    self.incremental_global_ephemeron_changed = false;
                }
                None
            }
            GlobalIncrementalGcPhase::Sweep => {
                trace_global_gc_slice(GlobalIncrementalGcPhase::Sweep, 0);
                self.finish_global_mark_at_safepoint()
            }
            GlobalIncrementalGcPhase::Idle => unreachable!("active global cycle has an idle phase"),
        }
    }

    pub fn request_collect_after_script_return(&mut self) {
        self.request_collect();
        self.collect_after_script_return_requested = true;
    }

    pub(crate) fn collect_after_script_return_if_requested(&mut self, live_values: &[Value]) {
        if !std::mem::take(&mut self.collect_after_script_return_requested) {
            return;
        }
        let _live_value_roots = self.push_temporary_value_roots(live_values);
        self.collect();
    }

    pub(super) fn collect_at_safepoint_if_requested(&mut self) -> Option<usize> {
        let counters = safepoint_gc_phase_counters_enabled();
        let before_requested = self.collect_requested;
        let before_owner = self.active_owner_mark;
        let start = counters.then(std::time::Instant::now);
        let result = self.collect_at_safepoint_if_requested_inner();
        if let Some(start) = start {
            record_safepoint_gc_phase_ns(
                start.elapsed().as_nanos(),
                before_requested,
                before_owner,
                result,
                self.collect_requested,
                self.active_owner_mark,
            );
        }
        result
    }

    fn collect_at_safepoint_if_requested_inner(&mut self) -> Option<usize> {

        if !self.active_job_roots.is_empty() {
            return None;
        }
        if self.active_global_mark {
            return self.advance_global_mark_at_safepoint();
        }
        if let Some(owner) = self.active_owner_mark {
            return self.advance_owner_mark_at_safepoint(owner);
        }

        if self.gc_stress
            && self
                .heap
                .alloc_count()
                .saturating_sub(self.gc_stress_last_alloc_count)
                >= GC_STRESS_AUTO_COLLECTION_ALLOC_INTERVAL
        {
            self.collect_requested = true;
            self.gc_pressure_requested = true;
        }
        if !self.collect_requested {
            return None;
        }
        if self.gc_pressure_requested {

            return Some(self.collect());
        }
        let owner = self.current_realm;
        if self.start_owner_mark_at_safepoint(owner) {
            self.collect_requested = false;
            return self.advance_owner_mark_at_safepoint(owner);
        }
        let freed = self.collect();
        self.gc_stress_last_alloc_count = self.heap.alloc_count();
        Some(freed)
    }

    #[track_caller]
    pub(super) fn jit_entry_allowed_during_gc(&self) -> bool {

        let allowed = self.jit_entry_disallowed_reason().is_none();
        record_shared_entry_admission_census(std::panic::Location::caller(), allowed);
        allowed
    }

    pub(super) fn jit_entry_disallowed_reason(&self) -> Option<&'static str> {
        if jit_globally_disabled() {
            Some("jit-globally-disabled")
        } else if entry_execute_disabled() {
            Some("entry-execution-disabled")
        } else if self.fuel_enabled() {
            Some("fuel-enabled")
        } else if self.step_budget.is_armed() {
            Some("step-budget-armed")
        } else if self.collect_requested {
            Some("collection-requested")
        } else if self.active_owner_mark.is_some() {
            Some("active-owner-mark")
        } else if self.active_global_mark {
            Some("active-global-mark")
        } else {
            None
        }
    }

    pub(super) fn lejit_drain_gc_for_entry_if_enabled(&mut self, label: &str) {

        let config = entry_gc_hook_config();
        if !config.drain_enabled && !config.inline_trace_enabled && !config.boundary_trace_enabled {
            return;
        }
        let before_requested = self.collect_requested;
        let before_owner = self.active_owner_mark;
        if config.inline_trace_enabled {

            trace_lejit_inline_helper_gate(
                true,
                label,
                self.jit_entry_allowed_during_gc(),
                before_requested,
                before_owner,
            );
        }
        if !config.drain_enabled {
            record_entry_gc_boundary(
                label,
                before_requested,
                before_owner,
                self.collect_requested,
                self.active_owner_mark,
                "drain-disabled",
            );
            return;
        }
        if self.jit_entry_allowed_during_gc() {
            record_entry_gc_boundary(
                label,
                before_requested,
                before_owner,
                self.collect_requested,
                self.active_owner_mark,
                "allowed",
            );
            return;
        }
        for step in 0..64 {
            let before_requested = self.collect_requested;
            let before_owner = self.active_owner_mark;
            let result = self.collect_at_safepoint_if_requested();
            trace_entry_jit_gc_drain(
                lejit_entry_trace_enabled(),
                label,
                step,
                before_requested,
                before_owner,
                result,
                self.collect_requested,
                self.active_owner_mark,
            );
            if self.jit_entry_allowed_during_gc() {
                break;
            }
            if result.is_none()
                && before_requested == self.collect_requested
                && before_owner == self.active_owner_mark
                && self.active_owner_mark.is_none()
            {
                break;
            }
        }
        record_entry_gc_boundary(
            label,
            before_requested,
            before_owner,
            self.collect_requested,
            self.active_owner_mark,
            if self.jit_entry_allowed_during_gc() {
                "drained"
            } else {
                "blocked"
            },
        );
    }
}

fn gc_verify_mark_enabled() -> bool {
    static FLAG: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *FLAG.get_or_init(|| {
        std::env::var("CRUFT_GC_VERIFY_MARK").is_ok_and(|v| !v.is_empty() && v != "0")
    })
}

impl Runtime {

    pub(super) fn verify_owner_mark_completeness(&mut self, owner: usize, phase: &str) {
        if !gc_verify_mark_enabled() {
            return;
        }
        let mut roots = self.enumerate_roots();
        roots.extend(self.weak_symbol_key_value_roots());
        let mut parent: std::collections::HashMap<
            rusty_js_gc::ObjectId,
            Option<rusty_js_gc::ObjectId>,
        > = std::collections::HashMap::new();
        let mut queue = std::collections::VecDeque::new();
        for root in roots {
            if self.heap.owner(root) == Some(owner) && !parent.contains_key(&root) {
                parent.insert(root, None);
                queue.push_back(root);
            }
        }
        let mut lost = Vec::new();
        let mut edges = Vec::new();
        while let Some(id) = queue.pop_front() {
            if self.heap.color_of(id) == Some(rusty_js_gc::Color::White) {
                lost.push(id);
            }
            edges.clear();
            if let Some(object) = self.heap.get(id) {
                rusty_js_gc::Trace::trace(object, &mut edges);
            }
            for child in edges.drain(..) {
                if self.heap.owner(child) != Some(owner) || parent.contains_key(&child) {
                    continue;
                }
                parent.insert(child, Some(id));
                queue.push_back(child);
            }
        }
        if std::env::var("CRUFT_GC_VERIFY_MARK_DUMP_DOOMED").is_ok() {

            let total = self.heap.len();
            for i in 0..total {
                let Some(id) = self.heap.live_id_at_index(i) else {
                    continue;
                };
                if self.heap.owner(id) != Some(owner)
                    || self.heap.color_of(id) != Some(rusty_js_gc::Color::White)
                {
                    continue;
                }
                let kind = self
                    .heap
                    .get(id)
                    .map(|object| format!("{:?}", object.internal_kind))
                    .unwrap_or_else(|| "<external>".to_string());
                eprintln!("[gc-verify-mark]   doomed {id:?} kind={kind}");
            }
        }
        if lost.is_empty() {
            eprintln!(
                "[gc-verify-mark] phase={phase} owner={owner} reachable={} lost=0",
                parent.len()
            );
            return;
        }
        eprintln!(
            "[gc-verify-mark] phase={phase} owner={owner} reachable={} lost={} job_queue_len={} active_job_roots={}",
            parent.len(),
            lost.len(),
            self.job_queue.microtask_count() + self.job_queue.macrotask_count(),
            self.active_job_roots.len()
        );
        for id in lost.iter().take(16) {
            let mut path = Vec::new();
            let mut cursor = Some(*id);
            while let Some(node) = cursor {
                let kind = self
                    .heap
                    .get(node)
                    .map(|object| format!("{:?}", object.internal_kind))
                    .unwrap_or_else(|| "<free>".to_string());
                let color = self.heap.color_of(node);
                path.push(format!("{node:?}:{kind}:{color:?}"));
                cursor = parent.get(&node).copied().flatten();
                if path.len() > 12 {
                    path.push("...".to_string());
                    break;
                }
            }
            eprintln!(
                "[gc-verify-mark]   lost {:?} path(from-object-to-root)={}",
                id,
                path.join(" <- ")
            );
        }
    }
}

impl Runtime {

    pub(super) fn dump_unreachable_live_objects(&mut self, phase: &str, owner: Option<usize>) {
        let mut roots = self.enumerate_roots();
        roots.extend(self.weak_symbol_key_value_roots());
        let mut seen: std::collections::HashSet<rusty_js_gc::ObjectId> =
            std::collections::HashSet::new();
        let mut queue: std::collections::VecDeque<rusty_js_gc::ObjectId> =
            std::collections::VecDeque::new();
        let admit = |rt: &Runtime, id: rusty_js_gc::ObjectId| match owner {
            Some(owner) => rt.heap.owner(id) == Some(owner),
            None => rt.heap.owner(id).is_some(),
        };
        for root in roots {
            if admit(self, root) && seen.insert(root) {
                queue.push_back(root);
            }
        }
        let mut edges = Vec::new();
        while let Some(id) = queue.pop_front() {
            edges.clear();
            if let Some(object) = self.heap.get(id) {
                rusty_js_gc::Trace::trace(object, &mut edges);
            }
            for child in edges.drain(..) {
                if admit(self, child) && seen.insert(child) {
                    queue.push_back(child);
                }
            }
        }
        let mut doomed = 0usize;
        let dump = std::env::var("CRUFT_GC_VERIFY_MARK_DUMP_DOOMED").is_ok();
        for i in 0..self.heap.len() {
            let Some(id) = self.heap.live_id_at_index(i) else {
                continue;
            };
            if !admit(self, id) || seen.contains(&id) {
                continue;
            }
            doomed += 1;
            if dump {
                let kind = self
                    .heap
                    .get(id)
                    .map(|object| format!("{:?}", object.internal_kind))
                    .unwrap_or_else(|| "<external>".to_string());
                eprintln!("[gc-verify-mark]   doomed {id:?} kind={kind}");
            }
        }
        eprintln!(
            "[gc-verify-mark] phase={phase} owner={owner:?} heap_len={} reachable={} doomed={doomed} job_queue_len={} active_job_roots={}",
            self.heap.len(),
            seen.len(),
            self.job_queue.microtask_count() + self.job_queue.macrotask_count(),
            self.active_job_roots.len()
        );
    }
}
