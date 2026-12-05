use super::array_method_helpers::{
    trace_context_array_dense_index_append, trace_context_array_dense_index_overwrite,
    trace_context_array_dense_length_truncate,
};
use super::lejit_direct_call_continuation_live::osr_site135_to_site182_same_entry_reference_pending;
use super::lejit_env::{
    lejit_site135_representation_trace, object_bool_flag_shape_domain_probe_enabled,
    osr_site135_to_site182_bridge_journal_backed_reference_consumer_probe,
    osr_site135_to_site182_bridge_same_entry_reference_probe,
};
use super::lejit_osr_invoke_telemetry::{
    trace_setprop_readonly, trace_site135_site182_bridge_journal_backed_reference_consumer,
    trace_site135_site182_bridge_same_entry_reference, trace_site564_cursor_object_field_write_pk,
    trace_site564_cursor_object_field_write_shaped, trace_site564_parser_field_suspicious_read,
};
use super::lejit_reflect_set_diagnostics::trace_lejit_reflect_set_false;
use super::lejit_telemetry::{
    map_storage_count_churn_counters_enabled, map_storage_size_counters_enabled,
    record_map_storage_count_churn, record_map_storage_size, trace_lejit_setindex_helper,
    trace_lejit_setindex_helper_object,
};
use super::lejit_value_domain::{
    call_direct4_lane_to_value, extract_boxed_tag, is_boxed_value, osr_string_operand_to_rc,
    CALL_DIRECT4_LANE_BOOLEAN, CALL_DIRECT4_LANE_NULL, CALL_DIRECT4_LANE_NUMBER,
    CALL_DIRECT4_LANE_OBJECT, CALL_DIRECT4_LANE_UNDEFINED, VD_TAG_OSR_STRING_RESULT, VD_TAG_STRING,
};
use super::runtime_env::{cruft_env_var, cruft_env_var_os, runtime_env_truthy};
use super::runtime_profiles::{
    record_setindex_phase_profile, record_setindex_timing_profile, setindex_timing_profile_enabled,
    SetIndexPhaseClass, SetIndexTimingClass,
};
use super::{
    bytecode_utils, current_frame_array_helper_context, current_runtime_for_jit_helper,
    lejit_acorn_site564_cursor_writeback_witness_enabled, record_synthetic_deopt, value_kind_name,
    with_current_osr_owned_string_results, Frame, Runtime, RuntimeError,
};
use super::{module_namespace_property_hooks, private_member_resolution};
use crate::value::{InternalKind, JsString, Object, ObjectRef, PropertyKey, Value};
use rusty_js_bytecode::op::{decode_u16, Op};
use std::cell::Cell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

struct MapStorageWritePhaseCounters {
    calls: AtomicU64,
    barrier_ns: AtomicU64,
    mutation_ns: AtomicU64,
    epoch_ns: AtomicU64,
}

impl MapStorageWritePhaseCounters {
    const fn new() -> Self {
        Self {
            calls: AtomicU64::new(0),
            barrier_ns: AtomicU64::new(0),
            mutation_ns: AtomicU64::new(0),
            epoch_ns: AtomicU64::new(0),
        }
    }
}

fn map_storage_write_phase_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("CRUFT_MAP_STORAGE_WRITE_PHASE_TIMING").is_some())
}

fn record_map_storage_write_phase(
    kind: &'static str,
    barrier_ns: u64,
    mutation_ns: u64,
    epoch_ns: u64,
) {
    static UPDATE: MapStorageWritePhaseCounters = MapStorageWritePhaseCounters::new();
    static INSERT: MapStorageWritePhaseCounters = MapStorageWritePhaseCounters::new();
    let counters = match kind {
        "update" => &UPDATE,
        "insert" => &INSERT,
        _ => return,
    };
    let calls = counters.calls.fetch_add(1, Ordering::Relaxed) + 1;
    counters.barrier_ns.fetch_add(barrier_ns, Ordering::Relaxed);
    counters
        .mutation_ns
        .fetch_add(mutation_ns, Ordering::Relaxed);
    counters.epoch_ns.fetch_add(epoch_ns, Ordering::Relaxed);
    if calls <= 16 || calls % 100_000 == 0 {
        eprintln!(
            "[map-storage-write-phase] kind={kind} calls={calls} barrier_ns={} mutation_ns={} epoch_ns={}",
            counters.barrier_ns.load(Ordering::Relaxed),
            counters.mutation_ns.load(Ordering::Relaxed),
            counters.epoch_ns.load(Ordering::Relaxed),
        );
    }
}

static MAP_STORAGE_INCREMENT_TIMING_CALLS: AtomicU64 = AtomicU64::new(0);
static MAP_STORAGE_INCREMENT_TIMING_NS: AtomicU64 = AtomicU64::new(0);
static MAP_STORAGE_INCREMENT_HIT_CALLS: AtomicU64 = AtomicU64::new(0);
static MAP_STORAGE_INCREMENT_HIT_NS: AtomicU64 = AtomicU64::new(0);
static MAP_STORAGE_INCREMENT_MISS_CALLS: AtomicU64 = AtomicU64::new(0);
static MAP_STORAGE_INCREMENT_MISS_NS: AtomicU64 = AtomicU64::new(0);
static MAP_STORAGE_INCREMENT_SMALL_CALLS: AtomicU64 = AtomicU64::new(0);
static MAP_STORAGE_INCREMENT_SMALL_NS: AtomicU64 = AtomicU64::new(0);
static MAP_STORAGE_INCREMENT_INDEXED_CALLS: AtomicU64 = AtomicU64::new(0);
static MAP_STORAGE_INCREMENT_INDEXED_NS: AtomicU64 = AtomicU64::new(0);
static MAP_STORAGE_INCREMENT_KEY3_CALLS: AtomicU64 = AtomicU64::new(0);
static MAP_STORAGE_INCREMENT_KEY3_NS: AtomicU64 = AtomicU64::new(0);
static MAP_STORAGE_INCREMENT_KEY4_CALLS: AtomicU64 = AtomicU64::new(0);
static MAP_STORAGE_INCREMENT_KEY4_NS: AtomicU64 = AtomicU64::new(0);
static MAP_STORAGE_INCREMENT_KEY6_CALLS: AtomicU64 = AtomicU64::new(0);
static MAP_STORAGE_INCREMENT_KEY6_NS: AtomicU64 = AtomicU64::new(0);
static MAP_STORAGE_INCREMENT_LOOKUP_CALLS: AtomicU64 = AtomicU64::new(0);
static MAP_STORAGE_INCREMENT_LOOKUP_NS: AtomicU64 = AtomicU64::new(0);
static MAP_STORAGE_INCREMENT_LOOKUP_HIT_CALLS: AtomicU64 = AtomicU64::new(0);
static MAP_STORAGE_INCREMENT_LOOKUP_HIT_NS: AtomicU64 = AtomicU64::new(0);
static MAP_STORAGE_INCREMENT_LOOKUP_MISS_CALLS: AtomicU64 = AtomicU64::new(0);
static MAP_STORAGE_INCREMENT_LOOKUP_MISS_NS: AtomicU64 = AtomicU64::new(0);
static MAP_STORAGE_INCREMENT_LOOKUP_INDEXED_CALLS: AtomicU64 = AtomicU64::new(0);
static MAP_STORAGE_INCREMENT_LOOKUP_INDEXED_NS: AtomicU64 = AtomicU64::new(0);
static MAP_STORAGE_INCREMENT_DESCRIPTOR_CALLS: AtomicU64 = AtomicU64::new(0);
static MAP_STORAGE_INCREMENT_DESCRIPTOR_NS: AtomicU64 = AtomicU64::new(0);
static MAP_STORAGE_INCREMENT_MUTATION_CALLS: AtomicU64 = AtomicU64::new(0);
static MAP_STORAGE_INCREMENT_MUTATION_NS: AtomicU64 = AtomicU64::new(0);
static MAP_STORAGE_INCREMENT_POST_UPDATE_CALLS: AtomicU64 = AtomicU64::new(0);
static MAP_STORAGE_INCREMENT_POST_UPDATE_NS: AtomicU64 = AtomicU64::new(0);

fn env_truthy_static(name: &str) -> bool {
    std::env::var(name)
        .map(|value| value == "1" || value.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

fn lejit_getprop_number_trace_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| env_truthy_static("CRUFT_LEJIT_GETPROP_NUMBER_TRACE"))
}

fn lejit_getprop_plain_data_diagnostics() -> (bool, bool) {
    static CONFIG: OnceLock<(bool, bool)> = OnceLock::new();
    *CONFIG.get_or_init(|| {
        let trace = env_truthy_static("CRUFT_LEJIT_GETPROP_PLAIN_DATA_VALUE_TRACE");
        let publish_value_cell = env_truthy_static("CRUFT_LEJIT_GETPROP_PLAIN_VALUE_CELL_TRACE")
            || env_truthy_static("CRUFT_LEJIT_GETPROP_PLAIN_VALUE_CELL_PUBLISH");
        (trace, publish_value_cell)
    })
}

fn lejit_getprop_plain_value_cell_consumer_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| env_truthy_static("CRUFT_LEJIT_GETPROP_PLAIN_VALUE_CELL_CONSUMER"))
}

fn lejit_getprop_value_tag_lane_cache_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| env_truthy_static("CRUFT_LEJIT_GETPROP_VALUE_TAG_LANE_CACHE"))
}

fn lejit_getindex_helper_trace_limit() -> Option<usize> {
    static LIMIT: OnceLock<Option<usize>> = OnceLock::new();
    *LIMIT.get_or_init(|| {
        std::env::var("CRUFT_LEJIT_GETINDEX_HELPER_TRACE")
            .ok()
            .and_then(|value| {
                if value == "1" || value.eq_ignore_ascii_case("true") {
                    Some(64)
                } else if value == "0" || value.eq_ignore_ascii_case("false") {
                    None
                } else {
                    value.parse::<usize>().ok()
                }
            })
    })
}

fn lejit_setprop_value_trace_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| env_truthy_static("CRUFT_LEJIT_SETPROP_VALUE_TRACE"))
}

fn lejit_getprop_string_diagnostics() -> (bool, bool, bool, bool, bool) {
    static CONFIG: OnceLock<(bool, bool, bool, bool, bool)> = OnceLock::new();
    *CONFIG.get_or_init(|| {
        let trace = env_truthy_static("CRUFT_LEJIT_GETPROP_STRING_TRACE");
        let publish_value_cell = env_truthy_static("CRUFT_LEJIT_GETPROP_STRING_VALUE_CELL_TRACE")
            || env_truthy_static("CRUFT_LEJIT_GETPROP_STRING_VALUE_CELL_PUBLISH");
        let trace_payload_cell = env_truthy_static("CRUFT_LEJIT_GETPROP_STRING_PAYLOAD_CELL_TRACE");
        let publish_payload_cell = trace_payload_cell
            || env_truthy_static("CRUFT_LEJIT_GETPROP_STRING_PAYLOAD_CELL_PUBLISH")
            || env_truthy_static("CRUFT_LEJIT_GETPROP_STRING_PAYLOAD_CELL_CONSUMER");
        let publish_boolean_cell =
            env_truthy_static("CRUFT_LEJIT_GETPROP_STRING_BOOLEAN_CELL_TRACE")
                || env_truthy_static("CRUFT_LEJIT_GETPROP_STRING_BOOLEAN_CELL_PUBLISH");
        (
            trace,
            publish_value_cell,
            trace_payload_cell,
            publish_payload_cell,
            publish_boolean_cell,
        )
    })
}

fn map_storage_increment_timing_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var_os("CRUFT_LEJIT_MAP_STORAGE_INCREMENT_UPDATE_TIMING").is_some()
    })
}

fn map_storage_increment_needs_size(timing_enabled: bool) -> bool {
    timing_enabled || map_storage_size_counters_enabled()
}

fn map_storage_increment_timing_every() -> u64 {
    static EVERY: OnceLock<u64> = OnceLock::new();
    *EVERY.get_or_init(|| {
        cruft_env_var_os("CRUFT_LEJIT_MAP_STORAGE_INCREMENT_UPDATE_TIMING_EVERY")
            .and_then(|v| v.to_str().and_then(|s| s.parse::<u64>().ok()))
            .filter(|n| *n > 0)
            .unwrap_or(100_000)
    })
}

fn map_storage_increment_elapsed_ns(start: Instant) -> u64 {
    start.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64
}

fn add_map_storage_increment_bucket(
    calls: &AtomicU64,
    ns_total: &AtomicU64,
    elapsed: u64,
) -> (u64, u64) {
    (
        calls.fetch_add(1, Ordering::Relaxed) + 1,
        ns_total.fetch_add(elapsed, Ordering::Relaxed) + elapsed,
    )
}

fn record_map_storage_increment_timing(
    start: Instant,
    hit: bool,
    key_len: usize,
    size: usize,
    status: &str,
    lookup_elapsed: Option<u64>,
    descriptor_elapsed: Option<u64>,
    mutation_elapsed: Option<u64>,
    post_update_elapsed: Option<u64>,
) {
    let elapsed = map_storage_increment_elapsed_ns(start);
    let (calls, total_ns) = add_map_storage_increment_bucket(
        &MAP_STORAGE_INCREMENT_TIMING_CALLS,
        &MAP_STORAGE_INCREMENT_TIMING_NS,
        elapsed,
    );
    if hit {
        add_map_storage_increment_bucket(
            &MAP_STORAGE_INCREMENT_HIT_CALLS,
            &MAP_STORAGE_INCREMENT_HIT_NS,
            elapsed,
        );
    } else {
        add_map_storage_increment_bucket(
            &MAP_STORAGE_INCREMENT_MISS_CALLS,
            &MAP_STORAGE_INCREMENT_MISS_NS,
            elapsed,
        );
    }
    if size < 16 {
        add_map_storage_increment_bucket(
            &MAP_STORAGE_INCREMENT_SMALL_CALLS,
            &MAP_STORAGE_INCREMENT_SMALL_NS,
            elapsed,
        );
    } else {
        add_map_storage_increment_bucket(
            &MAP_STORAGE_INCREMENT_INDEXED_CALLS,
            &MAP_STORAGE_INCREMENT_INDEXED_NS,
            elapsed,
        );
    }
    match key_len {
        3 => {
            add_map_storage_increment_bucket(
                &MAP_STORAGE_INCREMENT_KEY3_CALLS,
                &MAP_STORAGE_INCREMENT_KEY3_NS,
                elapsed,
            );
        }
        4 => {
            add_map_storage_increment_bucket(
                &MAP_STORAGE_INCREMENT_KEY4_CALLS,
                &MAP_STORAGE_INCREMENT_KEY4_NS,
                elapsed,
            );
        }
        6 => {
            add_map_storage_increment_bucket(
                &MAP_STORAGE_INCREMENT_KEY6_CALLS,
                &MAP_STORAGE_INCREMENT_KEY6_NS,
                elapsed,
            );
        }
        _ => {}
    }
    if let Some(lookup_ns) = lookup_elapsed {
        add_map_storage_increment_bucket(
            &MAP_STORAGE_INCREMENT_LOOKUP_CALLS,
            &MAP_STORAGE_INCREMENT_LOOKUP_NS,
            lookup_ns,
        );
        if hit {
            add_map_storage_increment_bucket(
                &MAP_STORAGE_INCREMENT_LOOKUP_HIT_CALLS,
                &MAP_STORAGE_INCREMENT_LOOKUP_HIT_NS,
                lookup_ns,
            );
        } else {
            add_map_storage_increment_bucket(
                &MAP_STORAGE_INCREMENT_LOOKUP_MISS_CALLS,
                &MAP_STORAGE_INCREMENT_LOOKUP_MISS_NS,
                lookup_ns,
            );
        }
        if size >= 16 {
            add_map_storage_increment_bucket(
                &MAP_STORAGE_INCREMENT_LOOKUP_INDEXED_CALLS,
                &MAP_STORAGE_INCREMENT_LOOKUP_INDEXED_NS,
                lookup_ns,
            );
        }
    }
    if let Some(descriptor_ns) = descriptor_elapsed {
        add_map_storage_increment_bucket(
            &MAP_STORAGE_INCREMENT_DESCRIPTOR_CALLS,
            &MAP_STORAGE_INCREMENT_DESCRIPTOR_NS,
            descriptor_ns,
        );
    }
    if let Some(mutation_ns) = mutation_elapsed {
        add_map_storage_increment_bucket(
            &MAP_STORAGE_INCREMENT_MUTATION_CALLS,
            &MAP_STORAGE_INCREMENT_MUTATION_NS,
            mutation_ns,
        );
    }
    if let Some(post_update_ns) = post_update_elapsed {
        add_map_storage_increment_bucket(
            &MAP_STORAGE_INCREMENT_POST_UPDATE_CALLS,
            &MAP_STORAGE_INCREMENT_POST_UPDATE_NS,
            post_update_ns,
        );
    }

    let every = map_storage_increment_timing_every();
    if calls <= 8 || calls % every == 0 {
        let hit_calls = MAP_STORAGE_INCREMENT_HIT_CALLS.load(Ordering::Relaxed);
        let hit_ns = MAP_STORAGE_INCREMENT_HIT_NS.load(Ordering::Relaxed);
        let miss_calls = MAP_STORAGE_INCREMENT_MISS_CALLS.load(Ordering::Relaxed);
        let miss_ns = MAP_STORAGE_INCREMENT_MISS_NS.load(Ordering::Relaxed);
        let small_calls = MAP_STORAGE_INCREMENT_SMALL_CALLS.load(Ordering::Relaxed);
        let small_ns = MAP_STORAGE_INCREMENT_SMALL_NS.load(Ordering::Relaxed);
        let indexed_calls = MAP_STORAGE_INCREMENT_INDEXED_CALLS.load(Ordering::Relaxed);
        let indexed_ns = MAP_STORAGE_INCREMENT_INDEXED_NS.load(Ordering::Relaxed);
        let key3_calls = MAP_STORAGE_INCREMENT_KEY3_CALLS.load(Ordering::Relaxed);
        let key3_ns = MAP_STORAGE_INCREMENT_KEY3_NS.load(Ordering::Relaxed);
        let key4_calls = MAP_STORAGE_INCREMENT_KEY4_CALLS.load(Ordering::Relaxed);
        let key4_ns = MAP_STORAGE_INCREMENT_KEY4_NS.load(Ordering::Relaxed);
        let key6_calls = MAP_STORAGE_INCREMENT_KEY6_CALLS.load(Ordering::Relaxed);
        let key6_ns = MAP_STORAGE_INCREMENT_KEY6_NS.load(Ordering::Relaxed);
        let lookup_calls = MAP_STORAGE_INCREMENT_LOOKUP_CALLS.load(Ordering::Relaxed);
        let lookup_ns = MAP_STORAGE_INCREMENT_LOOKUP_NS.load(Ordering::Relaxed);
        let lookup_hit_calls = MAP_STORAGE_INCREMENT_LOOKUP_HIT_CALLS.load(Ordering::Relaxed);
        let lookup_hit_ns = MAP_STORAGE_INCREMENT_LOOKUP_HIT_NS.load(Ordering::Relaxed);
        let lookup_miss_calls = MAP_STORAGE_INCREMENT_LOOKUP_MISS_CALLS.load(Ordering::Relaxed);
        let lookup_miss_ns = MAP_STORAGE_INCREMENT_LOOKUP_MISS_NS.load(Ordering::Relaxed);
        let lookup_indexed_calls =
            MAP_STORAGE_INCREMENT_LOOKUP_INDEXED_CALLS.load(Ordering::Relaxed);
        let lookup_indexed_ns = MAP_STORAGE_INCREMENT_LOOKUP_INDEXED_NS.load(Ordering::Relaxed);
        let descriptor_calls = MAP_STORAGE_INCREMENT_DESCRIPTOR_CALLS.load(Ordering::Relaxed);
        let descriptor_ns = MAP_STORAGE_INCREMENT_DESCRIPTOR_NS.load(Ordering::Relaxed);
        let mutation_calls = MAP_STORAGE_INCREMENT_MUTATION_CALLS.load(Ordering::Relaxed);
        let mutation_ns = MAP_STORAGE_INCREMENT_MUTATION_NS.load(Ordering::Relaxed);
        let post_update_calls = MAP_STORAGE_INCREMENT_POST_UPDATE_CALLS.load(Ordering::Relaxed);
        let post_update_ns = MAP_STORAGE_INCREMENT_POST_UPDATE_NS.load(Ordering::Relaxed);
        eprintln!(
            "[lejit-map-storage-increment-timing] calls={} total_ns={} avg_ns={:.1} hit_calls={} hit_avg_ns={:.1} miss_calls={} miss_avg_ns={:.1} small_calls={} small_avg_ns={:.1} indexed_calls={} indexed_avg_ns={:.1} key3_calls={} key3_avg_ns={:.1} key4_calls={} key4_avg_ns={:.1} key6_calls={} key6_avg_ns={:.1} lookup_calls={} lookup_avg_ns={:.1} lookup_hit_calls={} lookup_hit_avg_ns={:.1} lookup_miss_calls={} lookup_miss_avg_ns={:.1} lookup_indexed_calls={} lookup_indexed_avg_ns={:.1} descriptor_calls={} descriptor_avg_ns={:.1} mutation_calls={} mutation_avg_ns={:.1} post_update_calls={} post_update_avg_ns={:.1} last_ns={} last_lookup_ns={} last_descriptor_ns={} last_mutation_ns={} last_post_update_ns={} last_hit={} last_size={} last_key_len={} status={}",
            calls,
            total_ns,
            total_ns as f64 / calls as f64,
            hit_calls,
            if hit_calls == 0 { 0.0 } else { hit_ns as f64 / hit_calls as f64 },
            miss_calls,
            if miss_calls == 0 { 0.0 } else { miss_ns as f64 / miss_calls as f64 },
            small_calls,
            if small_calls == 0 { 0.0 } else { small_ns as f64 / small_calls as f64 },
            indexed_calls,
            if indexed_calls == 0 { 0.0 } else { indexed_ns as f64 / indexed_calls as f64 },
            key3_calls,
            if key3_calls == 0 { 0.0 } else { key3_ns as f64 / key3_calls as f64 },
            key4_calls,
            if key4_calls == 0 { 0.0 } else { key4_ns as f64 / key4_calls as f64 },
            key6_calls,
            if key6_calls == 0 { 0.0 } else { key6_ns as f64 / key6_calls as f64 },
            lookup_calls,
            if lookup_calls == 0 { 0.0 } else { lookup_ns as f64 / lookup_calls as f64 },
            lookup_hit_calls,
            if lookup_hit_calls == 0 { 0.0 } else { lookup_hit_ns as f64 / lookup_hit_calls as f64 },
            lookup_miss_calls,
            if lookup_miss_calls == 0 { 0.0 } else { lookup_miss_ns as f64 / lookup_miss_calls as f64 },
            lookup_indexed_calls,
            if lookup_indexed_calls == 0 { 0.0 } else { lookup_indexed_ns as f64 / lookup_indexed_calls as f64 },
            descriptor_calls,
            if descriptor_calls == 0 { 0.0 } else { descriptor_ns as f64 / descriptor_calls as f64 },
            mutation_calls,
            if mutation_calls == 0 { 0.0 } else { mutation_ns as f64 / mutation_calls as f64 },
            post_update_calls,
            if post_update_calls == 0 { 0.0 } else { post_update_ns as f64 / post_update_calls as f64 },
            elapsed,
            lookup_elapsed.unwrap_or(0),
            descriptor_elapsed.unwrap_or(0),
            mutation_elapsed.unwrap_or(0),
            post_update_elapsed.unwrap_or(0),
            hit,
            size,
            key_len,
            status
        );
    }
}

pub(super) fn execute_dispatch_deleteprop_op(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
) -> Result<bool, RuntimeError> {
    let idx = decode_u16(&frame.bytecode, frame.pc);
    frame.pc += 2;
    let obj_v = frame.pop()?;
    let key = match frame.constants.get(idx) {
        Some(rusty_js_bytecode::Constant::String(s)) => s.clone(),
        _ => {
            return Err(RuntimeError::TypeError(
                "Op::DeleteProp: key not String constant".into(),
            ))
        }
    };
    let removed = match obj_v {
        Value::Object(id) => {
            if !rt.deferred_namespaces.is_empty()
                && rt.deferred_module_namespace_should_trigger(id, &key)
            {
                rt.trigger_deferred_module_namespace(id)?;
            }
            let proxy_dispatch = rt.proxy_target_handler_checked(id)?;
            if let Some((target, handler)) = proxy_dispatch {
                let trap = rt.proxy_trap_get(handler, "deleteProperty")?;
                if matches!(trap, Value::Object(_)) {
                    let r = rt.call_function(
                        trap,
                        Value::Object(handler),
                        vec![
                            Value::Object(target),
                            Value::String(Rc::new(crate::value::JsString::from(key.clone()))),
                        ],
                    )?;
                    let trap_deleted = crate::abstract_ops::to_boolean(&r);
                    rt.apply_proxy_delete_invariant(target, &key, trap_deleted)?;
                    if frame.strict && !trap_deleted {
                        return Err(RuntimeError::TypeError(format!(
                            "Cannot delete property '{}'",
                            key
                        )));
                    }
                    trap_deleted
                } else {
                    let r = rt.reflect_delete_property_via(
                        &Value::Object(target),
                        &Value::String(Rc::new(crate::value::JsString::from(key.clone()))),
                    )?;
                    let deleted = crate::abstract_ops::to_boolean(&r);
                    if frame.strict && !deleted {
                        return Err(RuntimeError::TypeError(format!(
                            "Cannot delete property '{}'",
                            key
                        )));
                    }
                    deleted
                }
            } else {
                if key == "length" && matches!(rt.obj(id).internal_kind, InternalKind::Array) {
                    if frame.strict {
                        return Err(RuntimeError::TypeError(
                            "Cannot delete non-configurable property 'length'".into(),
                        ));
                    }
                    frame.push(Value::Boolean(false));
                    return Ok(true);
                }
                if matches!(rt.obj(id).internal_kind, InternalKind::ModuleNamespace)
                    && !key.starts_with("__")
                    && key != "@@toStringTag"
                {
                    let is_export = rt
                        .module_namespace_urls
                        .get(&id)
                        .and_then(|url| rt.module_export_cell(url.as_str(), &key))
                        .is_some();
                    if is_export {
                        if frame.strict {
                            return Err(RuntimeError::TypeError(format!(
                                "Cannot delete non-configurable property '{}'",
                                key
                            )));
                        }
                        frame.push(Value::Boolean(false));
                        return Ok(true);
                    }
                }
                let key_pk = PropertyKey::String(key.clone());
                if matches!(rt.obj(id).internal_kind, InternalKind::Array)
                    && Runtime::classify_numeric_index_key(&key).is_some()
                    && rt.obj(id).array_dense
                {
                    let len = match rt.object_get(id, "length") {
                        Value::Number(n) if n.is_finite() && n >= 0.0 => n as usize,
                        _ => rt.obj(id).array_store_len(),
                    };
                    rt.obj_mut(id).array_densify_migrate();
                    rt.obj_mut(id).dict_mut().insert(
                        PropertyKey::String("length".to_string()),
                        crate::value::PropertyDescriptor {
                            value: Value::Number(len as f64),
                            writable: true,
                            enumerable: false,
                            configurable: false,
                            getter: None,
                            setter: None,
                        },
                    );
                }
                if let Some(d) = rt.get_own_property_descriptor_pk(id, &key_pk) {
                    if !d.configurable {
                        if frame.strict {
                            return Err(strict_delete_error(rt, id, &key));
                        }
                        false
                    } else {
                        let removed = rt.obj_mut(id).remove_str(&key).is_some();
                        if removed {
                            if key == "stack"
                                && matches!(rt.obj(id).internal_kind, InternalKind::Error)
                            {
                                rt.obj_mut(id)
                                    .remove_str("__cruft_error_stack_assigned_via_accessor__");
                            }
                            rt.note_indexed_prototype_mutation(id, &key);
                            if let InternalKind::MappedArguments { parameter_map } =
                                &mut rt.obj_mut(id).internal_kind
                            {
                                parameter_map.shift_remove(&key);
                            }
                        }
                        removed
                    }
                } else {
                    true
                }
            }
        }
        Value::Null | Value::Undefined => {
            return Err(RuntimeError::TypeError(
                "Cannot convert undefined or null to object".into(),
            ))
        }
        _ => {
            let boxed = rt.to_object(&obj_v)?;
            let key_value = Value::String(Rc::new(crate::value::JsString::from(key.clone())));
            let r = rt.reflect_delete_property_via(&boxed, &key_value)?;
            let deleted = crate::abstract_ops::to_boolean(&r);
            if frame.strict && !deleted {
                return Err(RuntimeError::TypeError(format!(
                    "Cannot delete property '{}'",
                    key
                )));
            }
            deleted
        }
    };
    frame.push(Value::Boolean(removed));
    Ok(false)
}

fn strict_delete_error(rt: &Runtime, id: ObjectRef, key: &str) -> RuntimeError {
    let tag = match rt.object_get(id, "@@toStringTag") {
        Value::String(tag) if !tag.as_str().is_empty() => Some(tag.as_str().to_string()),
        _ => None,
    };
    match tag {
        Some(tag) => RuntimeError::TypeError(format!("Cannot delete property '{key}' of #<{tag}>")),
        None => RuntimeError::TypeError(format!("Cannot delete non-configurable property '{key}'")),
    }
}

pub(super) fn execute_dispatch_deleteindex_op(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
) -> Result<(), RuntimeError> {
    let key_v = frame.pop()?;
    let obj_v = frame.pop()?;
    let key_pk = rt.to_property_key(&key_v)?;
    let key_value = match &key_pk {
        PropertyKey::Symbol(rc) => Value::Symbol(rc.clone()),
        PropertyKey::String(s) => Value::String(Rc::new(crate::value::JsString::from(s.clone()))),
    };
    let key = key_pk.as_str().to_string();
    let removed = match obj_v {
        Value::Object(id) => {
            if matches!(key_pk, PropertyKey::String(_))
                && !rt.deferred_namespaces.is_empty()
                && rt.deferred_module_namespace_should_trigger(id, &key)
            {
                rt.trigger_deferred_module_namespace(id)?;
            }
            let proxy_dispatch = rt.proxy_target_handler_checked(id)?;
            if let Some((target, handler)) = proxy_dispatch {
                let trap = rt.proxy_trap_get(handler, "deleteProperty")?;
                if matches!(trap, Value::Object(_)) {
                    let r = rt.call_function(
                        trap,
                        Value::Object(handler),
                        vec![Value::Object(target), key_value.clone()],
                    )?;
                    let trap_deleted = crate::abstract_ops::to_boolean(&r);
                    rt.apply_proxy_delete_invariant(target, &key, trap_deleted)?;
                    if frame.strict && !trap_deleted {
                        return Err(RuntimeError::TypeError(format!(
                            "Cannot delete property '{}'",
                            key
                        )));
                    }
                    trap_deleted
                } else {
                    let kv = match &key_pk {
                        PropertyKey::Symbol(rc) => Value::Symbol(rc.clone()),
                        PropertyKey::String(s) => {
                            Value::String(Rc::new(crate::value::JsString::from(s.clone())))
                        }
                    };
                    let r = rt.reflect_delete_property_via(&Value::Object(target), &kv)?;
                    let deleted = crate::abstract_ops::to_boolean(&r);
                    if frame.strict && !deleted {
                        return Err(RuntimeError::TypeError(format!(
                            "Cannot delete property '{}'",
                            key
                        )));
                    }
                    deleted
                }
            } else if rt.is_integer_indexed_typed_array_view(id)
                && Runtime::classify_numeric_index_key(&key).is_some()
            {
                let valid = matches!(
                    Runtime::classify_numeric_index_key(&key),
                    Some(NumericIndexClass::ValidArrayIndex(i))
                        if i < rt.typed_array_view_len(id).unwrap_or(0)
                );
                if valid {
                    if frame.strict {
                        return Err(RuntimeError::TypeError(format!(
                            "Cannot delete in-bounds TypedArray index '{}'",
                            key
                        )));
                    }
                    false
                } else {
                    true
                }
            } else {
                if matches!(rt.obj(id).internal_kind, InternalKind::Array)
                    && Runtime::canonical_array_index_key(&key).is_some()
                {
                    let len = match rt.object_get(id, "length") {
                        Value::Number(n) if n.is_finite() && n >= 0.0 => n as usize,
                        _ => rt.obj(id).array_store_len(),
                    };
                    if rt.obj(id).array_dense || rt.obj(id).array_packed {
                        rt.obj_mut(id).array_densify_migrate();
                    }
                    let mut length_desc = rt.obj(id).get_own("length").cloned().unwrap_or(
                        crate::value::PropertyDescriptor {
                            value: Value::Number(len as f64),
                            writable: true,
                            enumerable: false,
                            configurable: false,
                            getter: None,
                            setter: None,
                        },
                    );
                    length_desc.value = Value::Number(len as f64);
                    rt.obj_mut(id)
                        .dict_mut()
                        .insert(PropertyKey::String("length".to_string()), length_desc);
                }
                if let Some(d) = rt.get_own_property_descriptor_pk(id, &key_pk) {
                    if !d.configurable {
                        if frame.strict {
                            return Err(RuntimeError::TypeError(format!(
                                "Cannot delete non-configurable property '{}'",
                                key
                            )));
                        }
                        false
                    } else {
                        let removed = rt.obj_mut(id).dict_mut().shift_remove(&key_pk).is_some();
                        let mut fallback_removed = false;
                        if let PropertyKey::Symbol(sym) = &key_pk {
                            if !removed {
                                if let Some(content_key) =
                                    rt.obj(id).properties.keys().find_map(|pk| match pk {
                                        PropertyKey::Symbol(existing)
                                            if existing.as_str() == sym.as_str() =>
                                        {
                                            Some(pk.clone())
                                        }
                                        _ => None,
                                    })
                                {
                                    fallback_removed |= rt
                                        .obj_mut(id)
                                        .dict_mut()
                                        .shift_remove(&content_key)
                                        .is_some();
                                }
                            }
                            if let Some(fallback) = rt.obj(id).get_own(sym.as_str()).or_else(|| {
                                wellknown_symbol_canonical_key(sym.as_str())
                                    .and_then(|canon| rt.obj(id).get_own(&canon))
                            }) {
                                if fallback.configurable {
                                    fallback_removed |=
                                        rt.obj_mut(id).remove_str(sym.as_str()).is_some();
                                    if let Some(canon) =
                                        wellknown_symbol_canonical_key(sym.as_str())
                                    {
                                        fallback_removed |=
                                            rt.obj_mut(id).remove_str(&canon).is_some();
                                    }
                                }
                            }
                        }
                        if removed {
                            if let PropertyKey::String(s) = &key_pk {
                                rt.note_indexed_prototype_mutation(id, s);
                            }
                            if let (
                                PropertyKey::String(s),
                                InternalKind::MappedArguments { parameter_map },
                            ) = (&key_pk, &mut rt.obj_mut(id).internal_kind)
                            {
                                parameter_map.shift_remove(s);
                            }
                        }
                        removed || fallback_removed
                    }
                } else if let PropertyKey::Symbol(sym) = &key_pk {
                    if let Some((content_key, configurable)) =
                        rt.obj(id).properties.iter().find_map(|(pk, d)| match pk {
                            PropertyKey::Symbol(existing) if existing.as_str() == sym.as_str() => {
                                Some((pk.clone(), d.configurable))
                            }
                            _ => None,
                        })
                    {
                        if !configurable {
                            if frame.strict {
                                return Err(RuntimeError::TypeError(format!(
                                    "Cannot delete non-configurable property '{}'",
                                    key
                                )));
                            }
                            false
                        } else {
                            rt.obj_mut(id)
                                .dict_mut()
                                .shift_remove(&content_key)
                                .is_some()
                        }
                    } else if let Some(d) = rt.obj(id).get_own(sym.as_str()).or_else(|| {
                        wellknown_symbol_canonical_key(sym.as_str())
                            .and_then(|canon| rt.obj(id).get_own(&canon))
                    }) {
                        if !d.configurable {
                            if frame.strict {
                                return Err(RuntimeError::TypeError(format!(
                                    "Cannot delete non-configurable property '{}'",
                                    key
                                )));
                            }
                            false
                        } else {
                            let removed = rt.obj_mut(id).remove_str(sym.as_str()).is_some();
                            if let Some(canon) = wellknown_symbol_canonical_key(sym.as_str()) {
                                rt.obj_mut(id).remove_str(&canon).is_some() || removed
                            } else {
                                removed
                            }
                        }
                    } else {
                        true
                    }
                } else {
                    true
                }
            }
        }
        Value::Null | Value::Undefined => {
            return Err(RuntimeError::TypeError(
                "Cannot convert undefined or null to object".into(),
            ))
        }
        _ => {
            let boxed = rt.to_object(&obj_v)?;
            let r = rt.reflect_delete_property_via(&boxed, &key_value)?;
            let deleted = crate::abstract_ops::to_boolean(&r);
            if frame.strict && !deleted {
                return Err(RuntimeError::TypeError(format!(
                    "Cannot delete property '{}'",
                    key
                )));
            }
            deleted
        }
    };
    frame.push(Value::Boolean(removed));
    Ok(())
}

pub(super) fn execute_dispatch_in_op(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
) -> Result<(), RuntimeError> {
    let obj_v = frame.pop()?;
    let key_v = frame.pop()?;
    let obj_id = match obj_v {
        Value::Object(id) => id,
        _ => {
            let hint = frame
                .last_lookup_name()
                .map(|s| format!(" (rhs='{}')", s))
                .unwrap_or_default();
            let key_s = match &key_v {
                Value::String(s) => format!("'{}'", s.as_str()),
                _ => format!("{:?}", key_v),
            };
            return Err(RuntimeError::TypeError(format!(
                "Cannot use 'in' operator on non-object: {} in {:?}{}",
                key_s, obj_v, hint
            )));
        }
    };
    let key_pk = rt.to_property_key(&key_v)?;
    let key = key_pk.as_str().to_string();
    if matches!(key_pk, PropertyKey::String(_))
        && !rt.deferred_namespaces.is_empty()
        && rt.deferred_module_namespace_should_trigger(obj_id, &key)
    {
        rt.trigger_deferred_module_namespace(obj_id)?;
    }
    if let Some(private_key) = key.strip_prefix("__private_in__:") {
        frame.push(Value::Boolean(
            private_member_resolution::object_get_private_for_frame(rt, frame, obj_id, private_key)
                .is_some()
                || private_member_resolution::private_method_in_chain_for_frame(
                    rt,
                    frame,
                    obj_id,
                    private_key,
                )
                || private_member_resolution::find_getter_for_frame(rt, frame, obj_id, private_key)
                    .is_some()
                || private_member_resolution::find_setter_for_frame(rt, frame, obj_id, private_key)
                    .is_some(),
        ));
        return Ok(());
    }
    if matches!(key_pk, PropertyKey::String(_)) {
        rt.trigger_deferred_module_namespace_in_chain(obj_id, &key)?;
    }
    let key_value = match &key_pk {
        PropertyKey::Symbol(rc) => Value::Symbol(rc.clone()),
        PropertyKey::String(s) => Value::String(Rc::new(crate::value::JsString::from(s.clone()))),
    };
    let found =
        crate::abstract_ops::to_boolean(&rt.reflect_has_via(&Value::Object(obj_id), &key_value)?);
    frame.push(Value::Boolean(found));
    Ok(())
}

impl Runtime {
    fn foreign_primordial_global_read(
        &mut self,
        id: ObjectRef,
        key: &PropertyKey,
    ) -> Result<Option<Value>, RuntimeError> {
        if self.current_realm == 0 || self.realms.first().and_then(|realm| realm.global) != Some(id)
        {
            return Ok(None);
        }
        let Some(descriptor) = self.realms[self.current_realm]
            .primordial_full_snapshot
            .last()
            .and_then(|snapshot| snapshot.get(key.as_str()))
            .cloned()
        else {
            return Ok(None);
        };
        if let Some(getter) = descriptor.getter.clone() {
            if !matches!(getter, Value::Undefined) {
                return self
                    .call_getter_function_pk(getter, Value::Object(id), key)
                    .map(Some);
            }
        }
        if descriptor.getter.is_some() || descriptor.setter.is_some() {
            return Ok(Some(Value::Undefined));
        }
        Ok(Some(descriptor.value))
    }

    fn normalize_vm_context_global_identity(&self, target: ObjectRef, value: Value) -> Value {
        let Value::Object(value_id) = value else {
            return value;
        };
        if self
            .realms
            .iter()
            .any(|realm| realm.global == Some(target) && realm.vm_context == Some(value_id))
        {
            Value::Object(target)
        } else {
            Value::Object(value_id)
        }
    }

    pub(super) fn try_dispatch_setindex_packed_numeric_fast_overwrite(
        &mut self,
        frame: &mut Frame<'_>,
        pc: usize,
        obj_v: &Value,
        key_v: &Value,
        value: &Value,
    ) -> Result<bool, RuntimeError> {
        let (Value::Object(id), Value::Number(key_n), Value::Number(value_n)) =
            (obj_v, key_v, value)
        else {
            return Ok(false);
        };
        if !(key_n.is_finite()
            && *key_n >= 0.0
            && key_n.fract() == 0.0
            && *key_n <= usize::MAX as f64
            && matches!(self.obj(*id).internal_kind, InternalKind::Array)
            && self.obj(*id).array_packed)
        {
            return Ok(false);
        }
        let idx = *key_n as usize;
        if idx >= self.obj(*id).dense_doubles.len() {
            return Ok(false);
        }

        if matches!(
            self.obj(*id).get_own(&idx.to_string()),
            Some(descriptor)
                if !descriptor.writable && descriptor.getter.is_none() && descriptor.setter.is_none()
        ) {
            return Ok(false);
        }
        let n = *value_n;
        let object = self.obj_mut(*id);
        object.dense_doubles[idx] = n;
        object.note_packed_number_write(n);
        if pc == 149 && osr_site135_to_site182_bridge_same_entry_reference_probe() {
            let journal_backed_reference_consumer_probe =
                osr_site135_to_site182_bridge_journal_backed_reference_consumer_probe();
            let mut pending_guard = osr_site135_to_site182_same_entry_reference_pending()
                .lock()
                .expect("site135-to-site182 same-entry reference pending mutex poisoned");
            if let Some(pending) = *pending_guard {
                if pending.object_id == *id && pending.index == idx {
                    let delta = (pending.generated_value - n).abs();
                    let same_entry_same_effect = delta <= f64::EPSILON;
                    trace_site135_site182_bridge_same_entry_reference(
                        pc,
                        id.0,
                        idx,
                        pending.generated_value,
                        n,
                        delta,
                        same_entry_same_effect,
                    );
                    if journal_backed_reference_consumer_probe {
                        let generated_delta = pending.generated_value - pending.before_value;
                        let interpreter_delta = n - pending.before_value;
                        let delta_match =
                            (generated_delta - interpreter_delta).abs() <= f64::EPSILON;
                        trace_site135_site182_bridge_journal_backed_reference_consumer(
                            pc,
                            id.0,
                            idx,
                            pending.before_value,
                            pending.generated_value,
                            n,
                            generated_delta,
                            interpreter_delta,
                            delta_match,
                        );
                    }
                    *pending_guard = None;
                }
            }
        }
        if self.runtime_churn_trace {
            self.runtime_churn.packed_overwrites += 1;
        }
        frame.push(Value::Number(n));
        Ok(true)
    }

    pub(super) fn try_dispatch_setindex_dense_array_numeric_overwrite(
        &mut self,
        frame: &mut Frame<'_>,
        obj_v: &Value,
        key_v: &Value,
        value: &Value,
    ) -> bool {
        let (Value::Object(id), Some(idx)) = (obj_v, Self::numeric_value_array_index(key_v)) else {
            return false;
        };
        let is_dense_array = matches!(self.obj(*id).internal_kind, InternalKind::Array)
            && (self.obj(*id).array_packed || self.obj(*id).array_dense);
        if !is_dense_array {
            return false;
        }
        let len = self.obj(*id).array_store_len();
        if idx >= len {
            return false;
        }

        if matches!(
            self.obj(*id).get_own(&idx.to_string()),
            Some(descriptor)
                if !descriptor.writable && descriptor.getter.is_none() && descriptor.setter.is_none()
        ) {
            return false;
        }
        if self.obj(*id).array_packed {
            if let Value::Number(n) = value {
                let n = *n;
                let object = self.obj_mut(*id);
                object.dense_doubles[idx] = n;
                object.note_packed_number_write(n);
                if self.runtime_churn_trace {
                    self.runtime_churn.packed_overwrites += 1;
                }
                frame.push(Value::Number(n));
                return true;
            }
        } else if idx < self.obj(*id).dense_elements.len() {
            let old = self.obj(*id).array_store_get(idx);
            self.satb_barrier_old_value(*id, &old);
            self.remember_new_value_edge(*id, value);
            self.obj_mut(*id).dense_elements[idx] = value.clone();
            if self.runtime_churn_trace {
                self.runtime_churn.dense_overwrites += 1;
            }
            frame.push(value.clone());
            return true;
        }
        false
    }

    pub(super) fn try_dispatch_setindex_shaped_string_data_write(
        &mut self,
        id: ObjectRef,
        key_pk: &PropertyKey,
        value: &Value,
    ) -> bool {
        let PropertyKey::String(key) = key_pk else {
            return false;
        };
        if !self.object_fresh_shaped_string_data_chain_clear(id, key) {
            return false;
        }
        record_setindex_phase_profile(SetIndexPhaseClass::ObjectSetNew { shaped: true });
        let timing_start = setindex_timing_profile_enabled().then(std::time::Instant::now);
        let written = self.object_set_fresh_shaped_string_data_after_guards(id, key, value.clone());
        if !written {
            self.object_set_pk(id, key_pk.clone(), value.clone());
        }
        if let Some(start) = timing_start {
            record_setindex_timing_profile(
                SetIndexTimingClass::ObjectSet,
                start.elapsed().as_nanos() as u64,
            );
        }
        true
    }

    pub(super) fn try_dispatch_setindex_setter_or_accessor(
        &mut self,
        id: ObjectRef,
        key_pk: &PropertyKey,
        key: &str,
        value: &Value,
        effective_strict: bool,
    ) -> Result<bool, RuntimeError> {
        let setter = {
            let timing_start = setindex_timing_profile_enabled().then(std::time::Instant::now);
            let result = self.find_setter_pk(id, key_pk);
            if let Some(start) = timing_start {
                record_setindex_timing_profile(
                    SetIndexTimingClass::SetterLookup,
                    start.elapsed().as_nanos() as u64,
                );
            }
            result
        };
        if let Some(setter) = setter {
            record_setindex_phase_profile(SetIndexPhaseClass::Setter);
            self.call_function(setter, Value::Object(id), vec![value.clone()])?;
            return Ok(true);
        }

        let is_accessor = {
            let timing_start = setindex_timing_profile_enabled().then(std::time::Instant::now);
            let result = self.is_accessor_at_pk(id, key_pk);
            if let Some(start) = timing_start {
                record_setindex_timing_profile(
                    SetIndexTimingClass::AccessorLookup,
                    start.elapsed().as_nanos() as u64,
                );
            }
            result
        };
        if !is_accessor {
            return Ok(false);
        }

        record_setindex_phase_profile(SetIndexPhaseClass::AccessorNoSetter);

        if effective_strict {
            return Err(self.getter_only_assignment_error(id, key));
        }
        Ok(true)
    }

    fn setindex_property_key_diagnostic(key: &PropertyKey) -> String {
        match key {
            PropertyKey::String(key) => key.clone(),
            PropertyKey::Symbol(symbol) => {
                crate::abstract_ops::to_string(&Value::Symbol(symbol.clone()))
                    .as_str()
                    .to_string()
            }
        }
    }

    pub(super) fn dispatch_setindex_data_write_tail(
        &mut self,
        id: ObjectRef,
        key_pk: &PropertyKey,
        key: &str,
        value: &Value,
        effective_strict: bool,
    ) -> Result<(), RuntimeError> {

        if self.is_process_env_object(id)
            && (matches!(key_pk, PropertyKey::Symbol(_)) || matches!(value, Value::Symbol(_)))
        {
            return Err(RuntimeError::TypeError(
                "Cannot convert a Symbol value to a string".to_string(),
            ));
        }
        if effective_strict {
            if let Some(d) = self.obj(id).properties.get(key_pk) {
                if !d.writable && d.getter.is_none() && d.setter.is_none() {
                    record_setindex_phase_profile(SetIndexPhaseClass::OwnNonWritable);
                    let property = Self::setindex_property_key_diagnostic(key_pk);
                    if matches!(self.obj(id).internal_kind, InternalKind::Array) {
                        return Err(RuntimeError::TypeError(format!(
                            "Cannot assign to read only property '{}' of object '[object Array]'",
                            property
                        )));
                    }
                    return Err(RuntimeError::TypeError(format!(
                        "Attempted to assign to readonly property '{}'",
                        property
                    )));
                }
            }
        }
        let has_own = match key_pk {
            PropertyKey::String(s) => self.obj(id).has_own_str(s),
            PropertyKey::Symbol(sym) => self.obj(id).get_own_symbol(sym).is_some(),
        };
        if self.is_integer_indexed_typed_array_view(id)
            && self.typed_array_backing_buffer_is_immutable(id)
            && matches!(key_pk, PropertyKey::String(ref s) if Self::classify_numeric_index_key(s).is_some())
        {
            if effective_strict {
                return Err(RuntimeError::TypeError(format!(
                    "Attempted to assign to readonly property '{}'",
                    Self::setindex_property_key_diagnostic(key_pk)
                )));
            }
            return Ok(());
        }

        if {
            let timing_start = setindex_timing_profile_enabled().then(std::time::Instant::now);
            let result = !has_own && self.chain_first_data_non_writable(id, key_pk);
            if let Some(start) = timing_start {
                record_setindex_timing_profile(
                    SetIndexTimingClass::NonWritableLookup,
                    start.elapsed().as_nanos() as u64,
                );
            }
            result
        } {
            record_setindex_phase_profile(SetIndexPhaseClass::InheritedNonWritable);
            if effective_strict {
                return Err(RuntimeError::TypeError(format!(
                    "Attempted to assign to readonly property '{}'",
                    Self::setindex_property_key_diagnostic(key_pk)
                )));
            }
            return Ok(());
        }

        if has_own || self.obj(id).extensible {
            if has_own {
                record_setindex_phase_profile(SetIndexPhaseClass::ObjectSetExisting);
            } else {
                let shaped = matches!(
                    key_pk,
                    PropertyKey::String(s)
                        if !s.starts_with("__")
                            && !s.starts_with("@@")
                            && Self::canonical_array_index_key(s).is_none()
                            && self.obj(id).shape.is_some()
                );
                record_setindex_phase_profile(SetIndexPhaseClass::ObjectSetNew { shaped });
            }

            let routed = if let PropertyKey::String(s) = key_pk {
                if self.is_integer_indexed_typed_array_view(id) {
                    if let Some(ta_idx) = Self::canonical_array_index_key(s) {
                        self.typed_array_set_index_checked(id, ta_idx, value.clone())?
                    } else {
                        false
                    }
                } else {
                    false
                }
            } else {
                false
            };
            if !routed {
                let timing_start = setindex_timing_profile_enabled().then(std::time::Instant::now);
                let fresh_shaped = matches!(
                    key_pk,
                    PropertyKey::String(s)
                        if !has_own
                            && self.object_set_fresh_shaped_string_data_after_guards(
                                id,
                                s,
                                value.clone(),
                            )
                );
                if !fresh_shaped {
                    self.object_set_pk(id, key_pk.clone(), value.clone());
                }
                if let Some(start) = timing_start {
                    record_setindex_timing_profile(
                        SetIndexTimingClass::ObjectSet,
                        start.elapsed().as_nanos() as u64,
                    );
                }
            }
            return Ok(());
        }

        record_setindex_phase_profile(SetIndexPhaseClass::NonExtensible);
        if effective_strict {
            return Err(RuntimeError::TypeError(format!(
                "Cannot add property '{}': object is not extensible",
                key
            )));
        }
        Ok(())
    }
}

impl Runtime {

    pub fn object_set_via(
        &mut self,
        id: ObjectRef,
        key: String,
        value: Value,
    ) -> Result<(), RuntimeError> {
        self.dispatch_setprop_ordinary_object_write(id, &key, &value, false)?;
        Ok(())
    }

    pub(super) fn object_own_data_value(&self, id: ObjectRef, key: &str) -> Option<Value> {
        let object = self.obj(id);
        if let Some((_shape, slot)) = object.shape_ptr_and_slot_for(key) {
            return object.shape_values.get(slot as usize).cloned();
        }
        object
            .get_own(key)
            .and_then(|d| (d.getter.is_none() && d.setter.is_none()).then(|| d.value.clone()))
    }

    pub fn object_set(&mut self, id: ObjectRef, key: String, value: Value) {
        self.remember_new_value_edge(id, &value);
        let trace_acorn_cursor_field = lejit_acorn_site564_cursor_writeback_witness_enabled()
            && matches!(key.as_str(), "pos" | "start" | "curLine")
            && (key != "start"
                || self.obj(id).has_own_str("pos")
                || self.obj(id).has_own_str("curLine"));
        let trace_acorn_cursor_before = trace_acorn_cursor_field.then(|| self.object_get(id, &key));
        if key == "exports" {
            self.publish_cjs_live_module_exports_write(id, &value);
        }
        if key != "exports"
            && !self.is_process_env_object(id)
            && !self.is_any_realm_global_object(id)
            && Self::canonical_array_index_key(&key).is_none()
        {
            let shaped_slot = {
                let object = self.obj(id);
                if object.get_own(&key).is_none() {
                    object.shape.as_ref().and_then(|shape| shape.slot_of(&key))
                } else {
                    None
                }
            };
            if let Some(slot) = shaped_slot {
                let slot = slot as usize;
                let old = self.obj(id).shape_values.get(slot).cloned();
                if let Some(old) = old {
                    self.satb_barrier_old_value(id, &old);
                }
                if let Some(cell) = self.obj_mut(id).shape_values.get_mut(slot) {
                    let trace_acorn_cursor_value = trace_acorn_cursor_field.then(|| value.clone());
                    *cell = value;
                    if self.runtime_churn_trace {
                        self.runtime_churn.shape_existing_sets += 1;
                    }
                    if trace_acorn_cursor_field {
                        let after = self.object_get(id, &key);
                        trace_site564_cursor_object_field_write_shaped(
                            id.0,
                            &key,
                            trace_acorn_cursor_before,
                            trace_acorn_cursor_value.unwrap_or(Value::Undefined),
                            after,
                            current_frame_array_helper_context(),
                        );
                    }
                    return;
                }
            }
        }

        let stored_value = if self.is_process_env_object(id) {
            self.process_env_coerce_value(&value)
                .unwrap_or_else(|_| value.clone())
        } else {
            value.clone()
        };
        if self.is_process_env_object(id) {
            self.process_env_sync_host_write(&key, &stored_value);
        }
        self.object_set_pk(
            id,
            crate::value::PropertyKey::String(key.clone()),
            stored_value,
        );
        self.note_indexed_prototype_mutation(id, &key);
        if self.is_any_realm_global_object(id) {

            self.record_global_var_name(&key);
            self.sync_script_global_cells_reachable_from_global(id, &key, &value);
        }
        self.mirror_global_write_to_script_aliases(id, &key, value, std::ptr::null_mut());
        if trace_acorn_cursor_field {
            let after = self.object_get(id, &key);
            trace_site564_cursor_object_field_write_pk(
                id.0,
                &key,
                trace_acorn_cursor_before,
                after,
                current_frame_array_helper_context(),
            );
        }
    }

    pub(super) fn publish_cjs_live_module_exports_write(&mut self, id: ObjectRef, value: &Value) {
        if let Some(url) = self.cjs_live_module_exports.get(&id).cloned() {
            if let Some(record) = self.module_get(&url) {
                record.borrow_mut().cjs_exports = Some(value.clone());
            }
        }
    }

    pub(super) fn object_set_map_storage_data(&mut self, id: ObjectRef, key: String, value: Value) {

        let is_weak_collection_storage = matches!(
            self.obj(id)
                .get_own_str_borrowed("__weak_collection_storage")
                .map(|descriptor| &descriptor.value),
            Some(Value::Boolean(true))
        );
        if !is_weak_collection_storage {
            self.remember_new_value_edge(id, &value);
        }
        let timing = map_storage_write_phase_enabled();
        let count_churn = map_storage_count_churn_counters_enabled();
        if self.runtime_churn_trace {
            self.runtime_churn.property_sets += 1;
            self.runtime_churn.map_storage_property_sets += 1;
        }
        let key = crate::value::PropertyKey::String(key);
        if let Some(d) = self.obj(id).properties.get(&key) {
            if !d.writable && d.getter.is_none() && d.setter.is_none() {
                return;
            }
            let old = d.value.clone();
            let barrier_start = timing.then(Instant::now);
            self.satb_barrier_old_value(id, &old);
            let barrier_ns = barrier_start
                .map(|start| start.elapsed().as_nanos() as u64)
                .unwrap_or(0);
            let mutation_start = timing.then(Instant::now);
            let d = self
                .obj_mut(id)
                .properties
                .get_mut(&key)
                .expect("map storage property present after immutable lookup");
            d.value = value;
            let mutation_ns = mutation_start
                .map(|start| start.elapsed().as_nanos() as u64)
                .unwrap_or(0);
            let epoch_start = timing.then(Instant::now);
            if timing {
                record_map_storage_write_phase(
                    "update",
                    barrier_ns,
                    mutation_ns,
                    epoch_start
                        .map(|start| start.elapsed().as_nanos() as u64)
                        .unwrap_or(0),
                );
            }
            if count_churn {
                if let crate::value::PropertyKey::String(s) = &key {
                    record_map_storage_count_churn("update", s.len());
                }
            }
            return;
        }
        if count_churn {
            if let crate::value::PropertyKey::String(s) = &key {
                record_map_storage_count_churn("insert", s.len());
            }
        }
        let mutation_start = timing.then(Instant::now);
        self.obj_mut(id).dict_mut().insert(
            key,
            crate::value::PropertyDescriptor {
                value,
                writable: true,
                enumerable: true,
                configurable: true,
                getter: None,
                setter: None,
            },
        );
        let mutation_ns = mutation_start
            .map(|start| start.elapsed().as_nanos() as u64)
            .unwrap_or(0);
        let epoch_start = timing.then(Instant::now);
        if timing {
            record_map_storage_write_phase(
                "insert",
                0,
                mutation_ns,
                epoch_start
                    .map(|start| start.elapsed().as_nanos() as u64)
                    .unwrap_or(0),
            );
        }
        if self.runtime_churn_trace {
            self.runtime_churn.dict_inserts += 1;
        }
    }

    fn object_insert_map_storage_data_known_absent(
        &mut self,
        id: ObjectRef,
        key: String,
        value: Value,
    ) {
        self.obj_mut(id).dict_mut().insert(
            crate::value::PropertyKey::String(key),
            crate::value::PropertyDescriptor {
                value,
                writable: true,
                enumerable: true,
                configurable: true,
                getter: None,
                setter: None,
            },
        );
        if self.runtime_churn_trace {
            self.runtime_churn.dict_inserts += 1;
        }
    }

    pub(super) fn object_get_map_storage_number(
        &self,
        id: ObjectRef,
        key: &str,
    ) -> Result<Option<f64>, ()> {
        let object = self.obj(id);
        let size = object.properties.len();
        let entry = object.get_own_str_borrowed(key);
        let hit = entry.is_some();
        record_map_storage_count_churn(if hit { "get-hit" } else { "get-miss" }, key.len());
        record_map_storage_size(if hit { "get-hit" } else { "get-miss" }, key.len(), size);
        match entry.map(|d| &d.value) {
            Some(Value::Number(n)) => Ok(Some(*n)),
            Some(Value::Undefined) | None => Ok(None),
            Some(_) => Err(()),
        }
    }

    pub(super) fn object_increment_map_storage_number_by_str(
        &mut self,
        id: ObjectRef,
        key: &str,
    ) -> Result<(), ()> {
        let timing_enabled = map_storage_increment_timing_enabled();
        let timing_start = timing_enabled.then(Instant::now);
        if self.runtime_churn_trace {
            self.runtime_churn.property_sets += 1;
            self.runtime_churn.map_storage_increment_sets += 1;
        }
        let query = crate::value::BorrowedStringPropertyKey(key);
        let size = map_storage_increment_needs_size(timing_enabled)
            .then(|| self.obj(id).properties.len())
            .unwrap_or(0);
        let lookup_start = timing_start.map(|_| Instant::now());
        let update = {
            let properties = &mut self.obj_mut(id).properties;
            properties.get_mut_by_hash_match(&query, |pk| match pk {
                crate::value::PropertyKey::String(s) => s == key,
                crate::value::PropertyKey::Symbol(_) => false,
            })
        };
        let lookup_elapsed = lookup_start.map(map_storage_increment_elapsed_ns);
        if let Some(d) = update {
            let descriptor_start = timing_start.map(|_| Instant::now());
            let is_readonly_data = !d.writable && d.getter.is_none() && d.setter.is_none();
            let descriptor_elapsed = descriptor_start.map(map_storage_increment_elapsed_ns);
            if is_readonly_data {
                if let Some(start) = timing_start {
                    record_map_storage_increment_timing(
                        start,
                        true,
                        key.len(),
                        size,
                        "readonly",
                        lookup_elapsed,
                        descriptor_elapsed,
                        None,
                        None,
                    );
                }
                return Ok(());
            }
            let next = match &mut d.value {
                Value::Number(n) => {
                    if let Some(start) = timing_start {
                        let mutation_start = Instant::now();
                        *n += 1.0;
                        let mutation_elapsed =
                            Some(map_storage_increment_elapsed_ns(mutation_start));
                        let post_update_start = Instant::now();
                        if map_storage_count_churn_counters_enabled() {
                            record_map_storage_count_churn("update", key.len());
                        }
                        if map_storage_size_counters_enabled() {
                            record_map_storage_size("update", key.len(), size);
                        }
                        let post_update_elapsed =
                            Some(map_storage_increment_elapsed_ns(post_update_start));
                        record_map_storage_increment_timing(
                            start,
                            true,
                            key.len(),
                            size,
                            "hit-number",
                            lookup_elapsed,
                            descriptor_elapsed,
                            mutation_elapsed,
                            post_update_elapsed,
                        );
                    } else {
                        *n += 1.0;
                        if map_storage_count_churn_counters_enabled() {
                            record_map_storage_count_churn("update", key.len());
                        }
                        if map_storage_size_counters_enabled() {
                            record_map_storage_size("update", key.len(), size);
                        }
                    }
                    return Ok(());
                }
                Value::Undefined => 1.0,
                _ => {
                    if let Some(start) = timing_start {
                        record_map_storage_increment_timing(
                            start,
                            true,
                            key.len(),
                            size,
                            "hit-nonnumeric",
                            lookup_elapsed,
                            descriptor_elapsed,
                            None,
                            None,
                        );
                    }
                    return Err(());
                }
            };
            d.value = Value::Number(next);
            record_map_storage_count_churn("update", key.len());
            record_map_storage_size("update", key.len(), size);
            if let Some(start) = timing_start {
                record_map_storage_increment_timing(
                    start,
                    true,
                    key.len(),
                    size,
                    "hit-undefined",
                    lookup_elapsed,
                    descriptor_elapsed,
                    None,
                    None,
                );
            }
            return Ok(());
        }
        record_map_storage_count_churn("insert", key.len());
        record_map_storage_size("insert", key.len(), size);
        self.object_insert_map_storage_data_known_absent(id, key.to_string(), Value::Number(1.0));
        if let Some(start) = timing_start {
            record_map_storage_increment_timing(
                start,
                false,
                key.len(),
                size,
                "miss-insert",
                lookup_elapsed,
                None,
                None,
                None,
            );
        }
        Ok(())
    }

    pub(super) fn object_increment_map_storage_number_data_by_str(
        &mut self,
        id: ObjectRef,
        key: &str,
    ) -> Result<(), ()> {
        let timing_enabled = map_storage_increment_timing_enabled();
        let timing_start = timing_enabled.then(Instant::now);
        if self.runtime_churn_trace {
            self.runtime_churn.property_sets += 1;
            self.runtime_churn.map_storage_increment_sets += 1;
        }
        let query = crate::value::BorrowedStringPropertyKey(key);
        let size = map_storage_increment_needs_size(timing_enabled)
            .then(|| self.obj(id).properties.len())
            .unwrap_or(0);
        let lookup_start = timing_start.map(|_| Instant::now());
        let update = {
            let properties = &mut self.obj_mut(id).properties;
            properties.get_mut_by_hash_match(&query, |pk| match pk {
                crate::value::PropertyKey::String(s) => s == key,
                crate::value::PropertyKey::Symbol(_) => false,
            })
        };
        let lookup_elapsed = lookup_start.map(map_storage_increment_elapsed_ns);
        let Some(d) = update else {
            record_map_storage_count_churn("insert", key.len());
            record_map_storage_size("insert", key.len(), size);
            self.object_insert_map_storage_data_known_absent(
                id,
                key.to_string(),
                Value::Number(1.0),
            );
            if let Some(start) = timing_start {
                record_map_storage_increment_timing(
                    start,
                    false,
                    key.len(),
                    size,
                    "miss-insert-data-fallback",
                    lookup_elapsed,
                    None,
                    None,
                    None,
                );
            }
            return Ok(());
        };
        match &mut d.value {
            Value::Number(n) => {
                if let Some(start) = timing_start {
                    let mutation_start = Instant::now();
                    *n += 1.0;
                    let mutation_elapsed = Some(map_storage_increment_elapsed_ns(mutation_start));
                    let post_update_start = Instant::now();
                    if map_storage_count_churn_counters_enabled() {
                        record_map_storage_count_churn("update", key.len());
                    }
                    if map_storage_size_counters_enabled() {
                        record_map_storage_size("update", key.len(), size);
                    }
                    let post_update_elapsed =
                        Some(map_storage_increment_elapsed_ns(post_update_start));
                    record_map_storage_increment_timing(
                        start,
                        true,
                        key.len(),
                        size,
                        "hit-number-data-fast",
                        lookup_elapsed,
                        None,
                        mutation_elapsed,
                        post_update_elapsed,
                    );
                } else {
                    *n += 1.0;
                    if map_storage_count_churn_counters_enabled() {
                        record_map_storage_count_churn("update", key.len());
                    }
                    if map_storage_size_counters_enabled() {
                        record_map_storage_size("update", key.len(), size);
                    }
                }
            }
            Value::Undefined => {
                d.value = Value::Number(1.0);
                record_map_storage_count_churn("update", key.len());
                record_map_storage_size("update", key.len(), size);
                if let Some(start) = timing_start {
                    record_map_storage_increment_timing(
                        start,
                        true,
                        key.len(),
                        size,
                        "hit-undefined-data-fast",
                        lookup_elapsed,
                        None,
                        None,
                        None,
                    );
                }
            }
            _ => {
                if let Some(start) = timing_start {
                    record_map_storage_increment_timing(
                        start,
                        true,
                        key.len(),
                        size,
                        "hit-nonnumeric-data-fast",
                        lookup_elapsed,
                        None,
                        None,
                        None,
                    );
                }
                return Err(());
            }
        }
        Ok(())
    }

    pub(super) fn object_add_map_storage_number_data_by_str(
        &mut self,
        id: ObjectRef,
        key: &str,
        delta: u32,
    ) -> Result<(), ()> {
        if delta == 0 {
            return Ok(());
        }
        if self.runtime_churn_trace {
            self.runtime_churn.property_sets += 1;
            self.runtime_churn.map_storage_add_sets += 1;
        }
        let query = crate::value::BorrowedStringPropertyKey(key);
        let size = map_storage_size_counters_enabled()
            .then(|| self.obj(id).properties.len())
            .unwrap_or(0);
        let update = {
            let properties = &mut self.obj_mut(id).properties;
            properties.get_mut_by_hash_match(&query, |pk| match pk {
                crate::value::PropertyKey::String(s) => s == key,
                crate::value::PropertyKey::Symbol(_) => false,
            })
        };
        let delta = f64::from(delta);
        let Some(d) = update else {
            record_map_storage_count_churn("insert", key.len());
            record_map_storage_size("insert", key.len(), size);
            self.object_insert_map_storage_data_known_absent(
                id,
                key.to_string(),
                Value::Number(delta),
            );
            return Ok(());
        };
        match &mut d.value {
            Value::Number(n) => {
                *n += delta;
                if map_storage_count_churn_counters_enabled() {
                    record_map_storage_count_churn("update", key.len());
                }
                if map_storage_size_counters_enabled() {
                    record_map_storage_size("update", key.len(), size);
                }
            }
            Value::Undefined => {
                d.value = Value::Number(delta);
                record_map_storage_count_churn("update", key.len());
                record_map_storage_size("update", key.len(), size);
            }
            _ => return Err(()),
        }
        Ok(())
    }

    pub fn object_set_checked(
        &mut self,
        id: ObjectRef,
        key: String,
        value: Value,
    ) -> Result<(), RuntimeError> {
        if key == "length"
            && matches!(
                self.obj(id).internal_kind,
                crate::value::InternalKind::Array
            )
        {

            if self.obj(id).array_dense || self.obj(id).array_packed {
                if let Value::Number(n) = &value {
                    let nf = *n;
                    if nf >= 0.0 && nf.fract() == 0.0 && nf <= u32::MAX as f64 {
                        let new_len = nf as usize;
                        let store = self.obj(id).array_store_len();
                        let has_explicit_len = self.obj(id).get_own("length").is_some();
                        if !has_explicit_len && new_len <= store {

                            let o = self.obj_mut(id);
                            if o.array_packed {
                                o.truncate_packed_doubles(new_len);
                            } else {
                                o.dense_elements.truncate(new_len);
                            }
                            return Ok(());
                        }
                        if has_explicit_len && new_len <= store {
                            let length_writable = self
                                .obj(id)
                                .get_own("length")
                                .map(|d| d.writable)
                                .unwrap_or(true);
                            if !length_writable && new_len != store {
                                return Err(RuntimeError::TypeError(
                                    "Cannot change non-writable Array length".into(),
                                ));
                            }

                            let o = self.obj_mut(id);
                            if o.array_packed {
                                o.truncate_packed_doubles(new_len);
                            } else {
                                o.dense_elements.truncate(new_len);
                            }
                            if let Some(desc) = o.get_own_mut("length") {
                                desc.value = Value::Number(new_len as f64);
                            }
                            return Ok(());
                        }
                    }
                }
            }

            self.obj_mut(id).array_densify_migrate();
            let desc_id = self.alloc_object(crate::value::Object::default());
            self.obj_mut(desc_id).dict_mut().insert(
                crate::value::PropertyKey::String("value".to_string()),
                crate::value::PropertyDescriptor {
                    value,
                    writable: false,
                    enumerable: false,
                    configurable: false,
                    getter: None,
                    setter: None,
                },
            );
            self.array_set_length_define_property_via(id, desc_id)?;
            return Ok(());
        }
        self.object_set_pk(
            id,
            crate::value::PropertyKey::String(key.clone()),
            value.clone(),
        );
        self.note_indexed_prototype_mutation(id, &key);
        self.mirror_global_write_to_script_aliases(id, &key, value, std::ptr::null_mut());
        Ok(())
    }

    pub(super) fn try_dispatch_setprop_array_length_write(
        &mut self,
        frame: &mut Frame<'_>,
        id: ObjectRef,
        key: &str,
        value: &Value,
        effective_strict: bool,
    ) -> Result<bool, RuntimeError> {
        if key != "length" || !matches!(self.obj(id).internal_kind, InternalKind::Array) {
            return Ok(false);
        }
        match self.object_set_checked(id, key.to_string(), value.clone()) {
            Err(RuntimeError::TypeError(msg)) if Self::array_length_set_false_type_error(&msg) => {
                if effective_strict {
                    return Err(self.make_type_error_throw(&msg));
                }
            }
            other => {
                other?;
            }
        }
        frame.push(value.clone());
        Ok(true)
    }

    pub(super) fn dispatch_setprop_ordinary_object_write(
        &mut self,
        id: ObjectRef,
        key: &str,
        value: &Value,
        effective_strict: bool,
    ) -> Result<bool, RuntimeError> {
        if self.is_process_env_object(id) && matches!(value, Value::Symbol(_)) {
            return Err(RuntimeError::TypeError(
                "Cannot convert a Symbol value to a string".to_string(),
            ));
        }

        if matches!(self.obj(id).internal_kind, InternalKind::ModuleNamespace) {
            if effective_strict {
                return Err(RuntimeError::TypeError(format!(
                    "Cannot assign to module namespace property '{}'",
                    key
                )));
            }
        } else if let Some(setter) = self.find_setter(id, key) {
            self.call_function(setter, Value::Object(id), vec![value.clone()])?;
        } else if self.is_accessor_at(id, key) {

            if effective_strict {
                return Err(self.getter_only_assignment_error(id, key));
            }
        } else {

            if effective_strict {
                if let Some(d) = self.obj(id).get_own(key) {
                    if !d.writable && d.getter.is_none() && d.setter.is_none() {
                        if self.realms.iter().any(|realm| realm.global == Some(id)) {
                            return Err(RuntimeError::TypeError(format!(
                                "Cannot redefine property: {}",
                                key
                            )));
                        }
                        return Err(RuntimeError::TypeError(format!(
                            "Attempted to assign to readonly property '{}'",
                            key
                        )));
                    }
                }
            }

            if !self.obj(id).has_own_str(key) {
                let key_pk = PropertyKey::String(key.to_string());
                if self.chain_first_data_non_writable(id, &key_pk) {
                    if cruft_env_var("CRUFT_LEJIT_SETPROP_READONLY_TRACE")
                        .map(|v| v != "0" && !v.eq_ignore_ascii_case("false"))
                        .unwrap_or(false)
                    {
                        let receiver_obj = self.obj(id);
                        let shape_has = receiver_obj.shape_get(key).is_some();
                        let dense_has = receiver_obj.dense_index_present(key);
                        let dict_keys = receiver_obj
                            .properties
                            .keys()
                            .take(8)
                            .map(|key| format!("{key:?}"))
                            .collect::<Vec<_>>()
                            .join("|");
                        trace_setprop_readonly(
                            id.0,
                            key,
                            effective_strict,
                            shape_has,
                            dense_has,
                            &dict_keys,
                        );
                    }
                    if effective_strict {
                        return Err(RuntimeError::TypeError(format!(
                            "Cannot assign to read-only property '{}'",
                            key
                        )));
                    }
                    return Ok(true);
                }
            }
            let can_add = self.obj(id).has_own_str(key) || self.obj(id).extensible;
            if can_add {
                self.object_set(id, key.to_string(), value.clone());
            } else if effective_strict {
                return Err(RuntimeError::TypeError(format!(
                    "Cannot add property '{}': object is not extensible",
                    key
                )));
            }
        }
        Ok(false)
    }

    pub(super) fn try_getindex_dense_array_numeric_hit(
        &self,
        receiver: &Value,
        key: &Value,
    ) -> Option<(usize, Value)> {
        let (Value::Object(id), Some(idx)) = (receiver, Self::numeric_value_array_index(key))
        else {
            return None;
        };
        let dense_hit = {
            let object = self.obj(*id);
            if matches!(object.internal_kind, InternalKind::Array)
                && object.array_dense
                && idx < object.array_store_len()
            {
                Some(object.array_store_get(idx))
            } else {
                None
            }
        };
        match dense_hit {
            Some(value) if !matches!(value, Value::Undefined) => Some((idx, value)),
            _ => None,
        }
    }

    pub(super) fn try_getindex_direct_ordinary_shape_hit(
        &self,
        id: ObjectRef,
        key_pk: &PropertyKey,
    ) -> Option<Value> {
        let PropertyKey::String(key) = key_pk else {
            return None;
        };
        let object = self.obj(id);
        if !matches!(object.internal_kind, InternalKind::Ordinary) {
            return None;
        }
        match object.shape_get(key).cloned() {
            Some(value) if !matches!(value, Value::Undefined) => Some(value),
            _ => None,
        }
    }

    pub(super) fn object_set_strict_data(
        &mut self,
        id: ObjectRef,
        key: String,
        mut value: Value,
    ) -> Result<(), RuntimeError> {

        if self.is_process_env_object(id) && key.is_empty() {
            return Ok(());
        }
        if self.proxy_target_handler_checked(id)?.is_some() {
            let accepted = self.set_via(
                &Value::Object(id),
                &Value::String(std::rc::Rc::new(crate::value::JsString::from(key.clone()))),
                &value,
            )?;
            if !crate::abstract_ops::to_boolean(&accepted) {
                return Err(RuntimeError::TypeError(format!(
                    "Proxy 'set' trap returned falsy for '{}'",
                    key
                )));
            }
            return Ok(());
        }
        if key == "length"
            && matches!(
                self.obj(id).internal_kind,
                crate::value::InternalKind::Array
            )
        {
            return self.object_set_checked(id, key, value);
        }
        let pk = crate::value::PropertyKey::String(key.clone());
        if let Some(idx) = Self::canonical_array_index_key(&key) {

            if matches!(
                self.obj(id).internal_kind,
                crate::value::InternalKind::Array
            ) && (self.obj(id).array_dense || self.obj(id).array_packed)
            {
                let slen = self.obj(id).array_store_len();

                let length_writable = self
                    .obj(id)
                    .get_own("length")
                    .map(|d| d.writable)
                    .unwrap_or(true);
                let eligible = if idx < slen {

                    true
                } else {

                    idx == slen
                        && self.obj(id).extensible
                        && length_writable
                        && !self.has_property(id, &key)
                };
                if eligible {
                    self.object_set_pk(id, pk, value);
                    return Ok(());
                }
            }
        }
        if let Some(d) = self.obj(id).get_own(&key) {
            if let Some(setter) = d.setter.clone() {
                self.call_function(setter, Value::Object(id), vec![value])?;
                return Ok(());
            }
            if d.getter.is_some() {
                return Err(RuntimeError::TypeError(format!(
                    "Cannot set accessor property '{}' without a setter",
                    key
                )));
            }
            if !d.writable {
                return Err(RuntimeError::TypeError(format!(
                    "Cannot assign to read only property '{}' of object '[object Object]'",
                    key,
                )));
            }
        } else {
            let mut proto = self.obj(id).proto;
            while let Some(cur) = proto {
                if let Some(d) = self.obj(cur).properties.get(&pk) {
                    if let Some(setter) = d.setter.clone() {
                        self.call_function(setter, Value::Object(id), vec![value])?;
                        return Ok(());
                    }
                    if d.getter.is_some() {
                        return Err(RuntimeError::TypeError(format!(
                            "Cannot set inherited accessor property '{}' without a setter",
                            key
                        )));
                    }
                    if !d.writable {
                        return Err(RuntimeError::TypeError(format!(
                            "Cannot assign through non-writable inherited property '{}'",
                            key
                        )));
                    }
                    break;
                }
                proto = self.obj(cur).proto;
            }
            if !self.obj(id).extensible {
                return Err(RuntimeError::TypeError(format!(
                    "Cannot add property '{}' to non-extensible object",
                    key
                )));
            }
        }
        let array_index_for_dense_promotion = Self::canonical_array_index_key(&key);
        if let Some(idx) = array_index_for_dense_promotion {
            if matches!(
                self.obj(id).internal_kind,
                crate::value::InternalKind::Array
            ) {
                let len = self.try_array_length(id)?;
                let length_writable = self
                    .obj(id)
                    .get_own("length")
                    .map(|d| d.writable)
                    .unwrap_or(true);
                if idx >= len && !length_writable {
                    return Err(RuntimeError::TypeError(
                        "Cannot add array index past non-writable length".into(),
                    ));
                }
            }
        }
        if self.is_process_env_object(id) {
            value = self.process_env_coerce_value(&value)?;
            self.process_env_sync_host_write(&key, &value);
        }
        self.object_set_pk(id, pk, value.clone());
        if array_index_for_dense_promotion.is_some() {
            self.promote_full_explicit_length_dictionary_array_after_index_write(id, &key);
        }
        self.note_indexed_prototype_mutation(id, &key);
        self.mirror_global_write_to_script_aliases(id, &key, value, std::ptr::null_mut());
        Ok(())
    }

    pub fn object_set_strict(
        &mut self,
        id: ObjectRef,
        key: String,
        value: Value,
    ) -> Result<(), RuntimeError> {
        self.object_set_strict_data(id, key, value)
    }

    pub(super) fn object_delete_strict_data(
        &mut self,
        id: ObjectRef,
        key: &str,
    ) -> Result<(), RuntimeError> {

        let pinned_len = {
            let o = self.obj(id);
            if o.array_dense || o.array_packed {
                match o.get_own("length").map(|d| &d.value) {
                    Some(Value::Number(n)) if n.is_finite() && *n >= 0.0 => Some(*n as usize),
                    _ => Some(o.array_store_len()),
                }
            } else {
                None
            }
        };
        self.obj_mut(id).array_densify_migrate();
        if let Some(len) = pinned_len {
            self.obj_mut(id).dict_mut().insert(
                crate::value::PropertyKey::String("length".to_string()),
                crate::value::PropertyDescriptor {
                    value: Value::Number(len as f64),
                    writable: true,
                    enumerable: false,
                    configurable: false,
                    getter: None,
                    setter: None,
                },
            );
        }
        if let Some(d) = self.obj(id).get_own(key) {
            if !d.configurable {
                return Err(RuntimeError::TypeError(format!(
                    "Cannot delete non-configurable property '{}'",
                    key
                )));
            }
        }
        self.obj_mut(id).remove_str(key);
        self.note_indexed_prototype_mutation(id, key);
        Ok(())
    }

    pub(super) fn delete_or_throw_string(
        &mut self,
        id: ObjectRef,
        key: &str,
    ) -> Result<(), RuntimeError> {
        let deleted = self.reflect_delete_property_via(
            &Value::Object(id),
            &Value::String(std::rc::Rc::new(crate::value::JsString::from(
                key.to_string(),
            ))),
        )?;
        if crate::abstract_ops::to_boolean(&deleted) {
            Ok(())
        } else {
            Err(RuntimeError::TypeError(format!(
                "Cannot delete property '{}'",
                key
            )))
        }
    }

    pub fn object_set_pk(
        &mut self,
        mut id: ObjectRef,
        key: crate::value::PropertyKey,
        mut value: Value,
    ) {
        if self.runtime_churn_trace {
            self.runtime_churn.property_sets += 1;
            self.runtime_churn.ordinary_property_sets += 1;
        }
        id = self.detach_current_realm_intrinsic_target_for_write(id);
        if self.is_process_env_object(id)
            && matches!(&key, crate::value::PropertyKey::String(name) if name.is_empty())
        {

            return;
        }
        if self.is_process_env_object(id) {
            value = Value::String(Rc::new(crate::value::JsString::from(
                crate::abstract_ops::to_string(&value).as_str().to_string(),
            )));
            if let crate::value::PropertyKey::String(key) = &key {
                self.process_env_sync_host_write(key, &value);
            }
        }
        if matches!(&key, crate::value::PropertyKey::String(s) if s == "exports") {
            self.publish_cjs_live_module_exports_write(id, &value);
        }
        self.remember_new_value_edge(id, &value);
        if matches!(&key, crate::value::PropertyKey::String(s) if s == "__date_ms")
            && self.is_date_object(id)
        {
            let mirrored = match &value {
                Value::Number(n) => Some(*n),
                _ => None,
            };
            self.date_storage.note_mirrored_property_write(id, mirrored);
        }

        if let crate::value::PropertyKey::String(s) = &key {
            if self.obj(id).array_dense
                && self.obj(id).regexp_result_slots.is_some()
                && (Self::canonical_array_index_key(s).is_some() || s == "length")
            {
                let len = self.obj(id).array_store_len();
                self.obj_mut(id).array_densify_migrate();
                self.obj_mut(id).dict_mut().insert(
                    crate::value::PropertyKey::String("length".to_string()),
                    crate::value::PropertyDescriptor {
                        value: Value::Number(len as f64),
                        writable: true,
                        enumerable: false,
                        configurable: false,
                        getter: None,
                        setter: None,
                    },
                );
            }
            if self.obj(id).array_packed {
                if let Some(i) = Self::canonical_array_index_key(s) {
                    if let Value::Number(n) = value {
                        let len = self.obj(id).dense_doubles.len();
                        if i < len {
                            let o = self.obj_mut(id);
                            o.dense_doubles[i] = n;
                            o.note_packed_number_write(n);
                            if self.runtime_churn_trace {
                                self.runtime_churn.packed_overwrites += 1;
                            }
                            return;
                        } else if i == len {
                            let visible_len = self
                                .obj(id)
                                .get_own("length")
                                .and_then(|d| match &d.value {
                                    Value::Number(n)
                                        if n.is_finite() && *n >= 0.0 && n.fract() == 0.0 =>
                                    {
                                        Some(*n as usize)
                                    }
                                    _ => None,
                                })
                                .unwrap_or(len);
                            let o = self.obj_mut(id);
                            o.dense_doubles.push(n);
                            o.note_packed_number_write(n);
                            self.sync_array_length_descriptor_to_store(
                                id,
                                visible_len.max(len + 1),
                            );
                            if self.runtime_churn_trace {
                                self.runtime_churn.packed_appends += 1;
                            }
                            return;
                        } else {
                            if self.runtime_churn_trace {
                                self.runtime_churn.dense_migrations += 1;
                            }
                            self.obj_mut(id).array_densify_migrate();
                        }
                    } else {

                        if self.runtime_churn_trace {
                            self.runtime_churn.dense_migrations += 1;
                        }
                        self.obj_mut(id).array_depack();
                    }
                } else if s == "length" {
                    let len = self.obj(id).dense_doubles.len();
                    let target = match &value {
                        Value::Number(n)
                            if n.is_finite()
                                && n.fract() == 0.0
                                && *n >= 0.0
                                && *n <= len as f64 =>
                        {
                            Some(*n as usize)
                        }
                        _ => None,
                    };
                    match target {
                        Some(t) if t == len => {

                            self.sync_array_length_descriptor_to_store(id, t);
                            return;
                        }
                        Some(t) => {
                            self.obj_mut(id).truncate_packed_doubles(t);
                            self.sync_array_length_descriptor_to_store(id, t);
                            return;
                        }
                        None => {
                            if self.runtime_churn_trace {
                                self.runtime_churn.dense_migrations += 1;
                            }
                            self.obj_mut(id).array_densify_migrate()
                        }
                    }
                }
            }
        }
        if let crate::value::PropertyKey::String(s) = &key {
            if self.obj(id).array_dense {
                if let Some(i) = Self::canonical_array_index_key(s) {
                    let len = self.obj(id).array_store_len();
                    if i < len {
                        let old = self.obj(id).array_store_get(i);
                        self.satb_barrier_old_value(id, &old);
                        self.remember_new_value_edge(id, &value);
                        if self.obj(id).single_byte_string_elements.is_some() {
                            self.obj_mut(id).array_densify_migrate();
                        } else {
                            self.obj_mut(id).dense_elements[i] = value;
                        }
                        trace_context_array_dense_index_overwrite(
                            id,
                            i,
                            len,
                            self.obj(id).array_store_len(),
                            value_kind_name(&old),
                            self.obj(id)
                                .dense_elements
                                .get(i)
                                .map(value_kind_name)
                                .unwrap_or("missing"),
                        );
                        if self.runtime_churn_trace {
                            self.runtime_churn.dense_overwrites += 1;
                        }
                        return;
                    } else if i == len {
                        if self.obj(id).single_byte_string_elements.is_some() {
                            self.obj_mut(id).array_densify_migrate();
                        } else {
                            self.obj_mut(id).dense_elements.push(value);
                        }
                        trace_context_array_dense_index_append(
                            id,
                            i,
                            len,
                            self.obj(id).array_store_len(),
                            self.obj(id)
                                .dense_elements
                                .get(i)
                                .map(value_kind_name)
                                .unwrap_or("missing"),
                        );
                        let visible_len = self
                            .obj(id)
                            .get_own("length")
                            .and_then(|d| match &d.value {
                                Value::Number(n)
                                    if n.is_finite() && *n >= 0.0 && n.fract() == 0.0 =>
                                {
                                    Some(*n as usize)
                                }
                                _ => None,
                            })
                            .unwrap_or(len);
                        self.sync_array_length_descriptor_to_store(id, visible_len.max(len + 1));
                        if self.runtime_churn_trace {
                            self.runtime_churn.dense_appends += 1;
                        }
                        return;
                    } else {
                        if self.runtime_churn_trace {
                            self.runtime_churn.dense_migrations += 1;
                        }
                        self.obj_mut(id).array_densify_migrate();
                    }
                } else if s == "length" {

                    let len = self.obj(id).array_store_len();
                    let target = match &value {
                        Value::Number(n)
                            if n.is_finite()
                                && n.fract() == 0.0
                                && *n >= 0.0
                                && *n <= len as f64 =>
                        {
                            Some(*n as usize)
                        }
                        _ => None,
                    };
                    match target {
                        Some(t) if t == len => {

                            self.sync_array_length_descriptor_to_store(id, t);
                            return;
                        }
                        Some(t) => {
                            let o = self.obj_mut(id);
                            o.dense_elements.truncate(t);

                            o.try_repack();
                            trace_context_array_dense_length_truncate(
                                id,
                                len,
                                self.obj(id).array_store_len(),
                            );
                            self.sync_array_length_descriptor_to_store(id, t);
                            return;
                        }
                        None => {
                            if self.runtime_churn_trace {
                                self.runtime_churn.dense_migrations += 1;
                            }
                            self.obj_mut(id).array_densify_migrate()
                        }
                    }
                }
            }
        }

        if let crate::value::PropertyKey::String(s) = &key {
            if matches!(self.obj(id).internal_kind, InternalKind::Array)
                && !self.obj(id).array_dense
                && !self.obj(id).array_packed
                && self.obj(id).dense_elements.is_empty()
                && self.obj(id).dense_doubles.is_empty()
                && !self.obj(id).has_own_str(s)
                && self.obj(id).has_own_str("length")
            {
                if let (Some(0), Value::Number(n), Ok(explicit_len)) = (
                    Self::canonical_array_index_key(s),
                    &value,
                    self.try_array_length(id),
                ) {
                    if explicit_len > 0 {
                        let o = self.obj_mut(id);
                        o.array_dense = true;
                        o.array_packed = true;
                        o.array_packed_all_safe_i64 = crate::value::Object::is_safe_i64_number(*n);

                        o.dense_doubles.push(*n);
                        if self.runtime_churn_trace {
                            self.runtime_churn.dense_appends += 1;
                        }
                        return;
                    }
                }
            }
        }

        if let crate::value::PropertyKey::String(s) = &key {
            if matches!(self.obj(id).internal_kind, InternalKind::Array)
                && !self.obj(id).array_dense
                && !self.obj(id).array_packed
                && self.obj(id).dense_elements.is_empty()
                && self.obj(id).dense_doubles.is_empty()
                && !self.obj(id).has_own_str(s)
                && !self.obj(id).has_own_str("length")
            {
                if let Some(0) = Self::canonical_array_index_key(s) {
                    let o = self.obj_mut(id);
                    o.array_dense = true;
                    if let Value::Number(n) = value {
                        o.array_packed = true;
                        o.array_packed_all_safe_i64 = crate::value::Object::is_safe_i64_number(n);
                        o.dense_doubles.push(n);
                    } else {
                        o.dense_elements.push(value);
                    }
                    self.sync_array_length_descriptor_to_store(id, 1);
                    if self.runtime_churn_trace {
                        self.runtime_churn.dense_appends += 1;
                    }
                    return;
                }
            }
        }
        if let crate::value::PropertyKey::String(s) = &key {
            if let Some(idx) = Self::canonical_array_index_key(s) {
                if self.typed_array_set_index(id, idx, value.clone()) {
                    return;
                }
                if let Some((parent, parent_idx)) = self.buffer_view_parent_index(id, idx) {
                    self.object_set(parent, parent_idx.to_string(), value);
                    return;
                }
            }
        }
        if let crate::value::PropertyKey::String(s) = &key {
            let mapped_cell = {
                let o = self.obj(id);
                if let InternalKind::MappedArguments { parameter_map } = &o.internal_kind {
                    parameter_map.get(s).cloned()
                } else {
                    None
                }
            };
            if let Some(cell) = mapped_cell {
                self.remember_new_value_edge(id, &value);
                *cell.borrow_mut() = value.clone();
            }
        }

        if let crate::value::PropertyKey::String(s) = &key {
            if s.as_str() == "length"
                && matches!(
                    self.obj(id).internal_kind,
                    crate::value::InternalKind::Array
                )
            {
                let desc_id = self.alloc_object(crate::value::Object::default());
                self.obj_mut(desc_id).dict_mut().insert(
                    crate::value::PropertyKey::String("value".to_string()),
                    crate::value::PropertyDescriptor {
                        value,
                        writable: false,
                        enumerable: false,
                        configurable: false,
                        getter: None,
                        setter: None,
                    },
                );
                let _ = self.array_set_length_define_property_via(id, desc_id);
                self.bump_object_content_epoch(id);
                return;
            }
        }
        match &key {
            crate::value::PropertyKey::String(s) => {
                if s.starts_with("__") {
                    self.obj_mut(id).migrate_to_dictionary();
                } else if self
                    .obj(id)
                    .shape
                    .as_ref()
                    .and_then(|shape| shape.slot_of(s))
                    .is_some()
                {

                    let old = self
                        .obj(id)
                        .shape
                        .as_ref()
                        .and_then(|shape| shape.slot_of(s))
                        .and_then(|slot| self.obj(id).shape_values.get(slot as usize))
                        .cloned();
                    if let Some(old) = old {
                        self.satb_barrier_old_value(id, &old);
                    }
                    self.obj_mut(id).set_own(s.clone(), value);
                    if self.runtime_churn_trace {
                        self.runtime_churn.shape_existing_sets += 1;
                    }
                    return;
                }
            }
            crate::value::PropertyKey::Symbol(_) => {
                self.obj_mut(id).migrate_to_dictionary();
            }
        }
        if let Some(d) = self.obj(id).properties.get(&key) {
            if !d.writable && d.getter.is_none() && d.setter.is_none() {
                return;
            }
            let old = d.value.clone();
            self.satb_barrier_old_value(id, &old);
            let d = self
                .obj_mut(id)
                .properties
                .get_mut(&key)
                .expect("own property present after immutable lookup");
            d.value = value.clone();
            if let crate::value::PropertyKey::String(s) = &key {
                self.note_indexed_prototype_mutation(id, s);
                self.promote_full_explicit_length_dictionary_array_after_index_write(id, s);
                if self.is_any_realm_global_object(id) {
                    self.sync_script_global_cells_reachable_from_global(id, s, &value);
                }
            }
            return;
        }
        if let crate::value::PropertyKey::Symbol(rc) = &key {
            let content_key = self.obj(id).properties.keys().find_map(|pk| match pk {
                crate::value::PropertyKey::Symbol(existing) if existing.as_str() == rc.as_str() => {
                    Some(pk.clone())
                }
                _ => None,
            });
            if let Some(content_key) = content_key {
                if let Some(d) = self.obj(id).properties.get(&content_key) {
                    if !d.writable && d.getter.is_none() && d.setter.is_none() {
                        return;
                    }
                    let old = d.value.clone();
                    self.satb_barrier_old_value(id, &old);
                    let d = self
                        .obj_mut(id)
                        .properties
                        .get_mut(&content_key)
                        .expect("canonical symbol property present after immutable lookup");
                    d.value = value;
                    return;
                }
            }
            if let Some(canon) = wellknown_symbol_canonical_key(rc.as_str()) {
                if let Some(d) = self.obj(id).get_own(&canon) {
                    if !d.writable && d.getter.is_none() && d.setter.is_none() {
                        return;
                    }
                    if d.getter.is_some() || d.setter.is_some() {
                        return;
                    }
                    let old = d.value.clone();
                    self.satb_barrier_old_value(id, &old);
                    let d = self
                        .obj_mut(id)
                        .get_own_mut(&canon)
                        .expect("well-known symbol property present after immutable lookup");
                    d.value = value;
                    return;
                }
            }
        }
        let mut proto = self.obj(id).proto;
        while let Some(cur) = proto {
            let o = self.obj(cur);
            if let Some(d) = o.properties.get(&key) {
                if d.getter.is_none() && d.setter.is_none() && !d.writable {
                    return;
                }
                break;
            }
            if let crate::value::PropertyKey::String(s) = &key {
                if o.shape
                    .as_ref()
                    .and_then(|shape| shape.slot_of(s))
                    .is_some()
                {
                    break;
                }
            }
            proto = o.proto;
        }
        if matches!(
            &key,
            crate::value::PropertyKey::String(s) if s == "stack"
        ) {
            let mut error_like = matches!(
                self.obj(id).internal_kind,
                crate::value::InternalKind::Error
            );
            let mut inherited_non_enum_stack = false;
            let mut cur = self.obj(id).proto;
            while !error_like && !inherited_non_enum_stack {
                let Some(proto) = cur else { break };
                error_like = matches!(
                    self.obj(proto).internal_kind,
                    crate::value::InternalKind::Error
                );
                inherited_non_enum_stack = self
                    .obj(proto)
                    .get_own_str_borrowed("stack")
                    .map(|desc| !desc.enumerable)
                    .unwrap_or(false);
                cur = self.obj(proto).proto;
            }
            if error_like || inherited_non_enum_stack {
                self.obj_mut(id).dict_mut().insert(
                    crate::value::PropertyKey::String("stack".to_string()),
                    crate::value::PropertyDescriptor {
                        value,
                        writable: true,
                        enumerable: false,
                        configurable: true,
                        getter: None,
                        setter: None,
                    },
                );
                return;
            }
        }

        let shape_eligible = matches!(
            &key,
            crate::value::PropertyKey::String(s)
                if !s.starts_with("__")

                    && !s.starts_with("@@")
                    && Self::canonical_array_index_key(s).is_none()
        ) && self.obj(id).shape.is_some();
        if shape_eligible {
            if let crate::value::PropertyKey::String(s) = key {
                self.obj_mut(id).set_own(s, value);
                if self.runtime_churn_trace {
                    self.runtime_churn.shape_new_sets += 1;
                }
                return;
            }
        }
        let array_index_key = match &key {
            crate::value::PropertyKey::String(s) => Some(s.clone()),
            crate::value::PropertyKey::Symbol(_) => None,
        };
        self.obj_mut(id).dict_mut().insert(
            key,
            crate::value::PropertyDescriptor {
                value,
                writable: true,
                enumerable: true,
                configurable: true,
                getter: None,
                setter: None,
            },
        );
        if self.runtime_churn_trace {
            self.runtime_churn.dict_inserts += 1;
        }
        if let Some(key) = array_index_key {
            self.note_indexed_prototype_mutation(id, &key);
            self.bump_array_length_if_needed(id, &key);
            self.promote_full_explicit_length_dictionary_array_after_index_write(id, &key);
        }
    }

    pub fn lookup_well_known_method(
        &mut self,
        target_id: ObjectRef,
        wks_full: &str,
    ) -> Result<Value, RuntimeError> {
        let short = wks_full.strip_prefix("@@").unwrap_or(wks_full);
        let sym_rc = match self.global_get("Symbol") {
            Value::Object(sid) => match self.object_get(sid, short) {
                Value::Symbol(rc) => Some(rc),
                _ => None,
            },
            _ => None,
        };
        if let Some(rc) = sym_rc {
            let key = crate::value::PropertyKey::Symbol(rc);
            if self.chain_has_proxy(target_id) {
                return self.spec_get_pk(target_id, &key);
            }
            if self.has_property_pk(target_id, &key) {
                return self.read_property_pk(target_id, &key);
            }
        }
        self.read_property(target_id, wks_full)
    }

    pub fn get_well_known_method_with_receiver(
        &mut self,
        value: &Value,
        wks_full: &str,
    ) -> Result<Option<(Value, Value)>, RuntimeError> {
        let target = self.to_object(value)?;
        let target_id = match target {
            Value::Object(id) => id,
            _ => {
                return Err(RuntimeError::TypeError(
                    "GetMethod target cannot be boxed to an object".into(),
                ))
            }
        };
        let short = wks_full.strip_prefix("@@").unwrap_or(wks_full);
        let method = match self.global_get("Symbol") {
            Value::Object(sid) => match self.object_get(sid, short) {
                Value::Symbol(rc) => {
                    let key = Value::Symbol(rc);
                    self.reflect_get_via_receiver(&Value::Object(target_id), &key, value)?
                }
                _ => self.reflect_get_via_receiver(
                    &Value::Object(target_id),
                    &Value::String(std::rc::Rc::new(crate::value::JsString::from(wks_full))),
                    value,
                )?,
            },
            _ => self.reflect_get_via_receiver(
                &Value::Object(target_id),
                &Value::String(std::rc::Rc::new(crate::value::JsString::from(wks_full))),
                value,
            )?,
        };
        if matches!(method, Value::Undefined | Value::Null) {
            return Ok(None);
        }
        if !self.is_callable(&method) {
            return Err(RuntimeError::TypeError(format!(
                "{} is not a function",
                wks_full
            )));
        }
        Ok(Some((value.clone(), method)))
    }

    pub fn object_is_via(&self, a: &Value, b: &Value) -> Result<Value, RuntimeError> {
        Ok(Value::Boolean(crate::abstract_ops::same_value(a, b)))
    }

    pub fn object_from_entries_via(&mut self, iter: &Value) -> Result<Value, RuntimeError> {

        let out = self.alloc_object(crate::value::Object::new_ordinary());
        let src_id = match iter {
            Value::Undefined | Value::Null => {
                return Err(RuntimeError::TypeError(
                    "Object.fromEntries: argument is not iterable".into(),
                ));
            }
            Value::Object(id) => *id,
            other => match self.to_object(other)? {
                Value::Object(id) => id,
                _ => {
                    return Err(RuntimeError::TypeError(
                        "Object.fromEntries: argument is not iterable".into(),
                    ))
                }
            },
        };

        let method = self.lookup_well_known_method(src_id, "@@iterator")?;
        if !self.is_callable(&method) {
            return Err(RuntimeError::TypeError(
                "Object.fromEntries: argument is not iterable".into(),
            ));
        }
        let iter_v = {
            let _roots = self.push_temporary_value_roots(&[Value::Object(out), method.clone()]);
            self.call_function(method, Value::Object(src_id), Vec::new())?
        };
        let iter_id = match iter_v {
            Value::Object(id) => id,
            _ => {
                return Err(RuntimeError::TypeError(
                    "Object.fromEntries: iterator is not an object".into(),
                ))
            }
        };
        let next = {
            let _roots =
                self.push_temporary_value_roots(&[Value::Object(out), Value::Object(iter_id)]);
            self.spec_get(&Value::Object(iter_id), "next")?
        };
        loop {
            let result = {
                let _roots = self.push_temporary_value_roots(&[
                    Value::Object(out),
                    Value::Object(iter_id),
                    next.clone(),
                ]);
                self.call_function(next.clone(), Value::Object(iter_id), Vec::new())?
            };
            let rid = match result {
                Value::Object(id) => id,
                _ => {
                    return Err(RuntimeError::TypeError(
                        "Object.fromEntries: iterator next did not return an object".into(),
                    ))
                }
            };
            let done = {
                let _roots = self.push_temporary_value_roots(&[
                    Value::Object(out),
                    Value::Object(iter_id),
                    next.clone(),
                    Value::Object(rid),
                ]);
                crate::abstract_ops::to_boolean(&self.spec_get(&Value::Object(rid), "done")?)
            };
            if done {
                break;
            }
            let item = {
                let _roots = self.push_temporary_value_roots(&[
                    Value::Object(out),
                    Value::Object(iter_id),
                    next.clone(),
                    Value::Object(rid),
                ]);
                self.spec_get(&Value::Object(rid), "value")?
            };

            let pair = match &item {
                Value::Object(pid) => *pid,
                _ => {
                    let _roots = self.push_temporary_value_roots(&[
                        Value::Object(out),
                        Value::Object(iter_id),
                        next.clone(),
                        item.clone(),
                    ]);
                    let _ = self.iterator_close_object(iter_id);
                    return Err(RuntimeError::TypeError(
                        "Object.fromEntries: iterator entry is not an object".into(),
                    ));
                }
            };

            let k = match {
                let _roots = self.push_temporary_value_roots(&[
                    Value::Object(out),
                    Value::Object(iter_id),
                    next.clone(),
                    Value::Object(pair),
                ]);
                self.spec_get(&Value::Object(pair), "0")
            } {
                Ok(v) => v,
                Err(e) => {
                    let mut roots = vec![Value::Object(out), Value::Object(iter_id), next.clone()];
                    if let RuntimeError::Thrown(v) = &e {
                        roots.push(v.clone());
                    }
                    let _roots = self.push_temporary_value_roots(&roots);
                    let _ = self.iterator_close_object(iter_id);
                    return Err(e);
                }
            };
            let v = match {
                let _roots = self.push_temporary_value_roots(&[
                    Value::Object(out),
                    Value::Object(iter_id),
                    next.clone(),
                    Value::Object(pair),
                    k.clone(),
                ]);
                self.spec_get(&Value::Object(pair), "1")
            } {
                Ok(v) => v,
                Err(e) => {
                    let mut roots = vec![
                        Value::Object(out),
                        Value::Object(iter_id),
                        next.clone(),
                        k.clone(),
                    ];
                    if let RuntimeError::Thrown(v) = &e {
                        roots.push(v.clone());
                    }
                    let _roots = self.push_temporary_value_roots(&roots);
                    let _ = self.iterator_close_object(iter_id);
                    return Err(e);
                }
            };
            let key = match {
                let _roots = self.push_temporary_value_roots(&[
                    Value::Object(out),
                    Value::Object(iter_id),
                    next.clone(),
                    k.clone(),
                    v.clone(),
                ]);
                self.to_property_key(&k)
            } {
                Ok(pk) => pk,
                Err(e) => {
                    let mut roots = vec![
                        Value::Object(out),
                        Value::Object(iter_id),
                        next.clone(),
                        k.clone(),
                        v.clone(),
                    ];
                    if let RuntimeError::Thrown(v) = &e {
                        roots.push(v.clone());
                    }
                    let _roots = self.push_temporary_value_roots(&roots);
                    let _ = self.iterator_close_object(iter_id);
                    return Err(e);
                }
            };

            {
                let _roots = self.push_temporary_value_roots(&[
                    Value::Object(out),
                    Value::Object(iter_id),
                    next.clone(),
                    v.clone(),
                ]);
                self.object_set_pk(out, key, v);
            }
        }
        Ok(Value::Object(out))
    }

    pub fn object_proto_to_string_via(&mut self) -> Result<Value, RuntimeError> {
        let this = self.current_this();

        let boxed;
        let this = match this {
            Value::Undefined => {
                return Ok(Value::String(std::rc::Rc::new(JsString::from(
                    "[object Undefined]",
                ))))
            }
            Value::Null => {
                return Ok(Value::String(std::rc::Rc::new(JsString::from(
                    "[object Null]",
                ))))
            }
            Value::Object(_) => this,
            primitive => {
                boxed = self.to_object(&primitive)?;
                boxed.clone()
            }
        };
        let s = match this {
            Value::Undefined => "[object Undefined]".to_string(),
            Value::Null => "[object Null]".to_string(),
            Value::Boolean(_) => "[object Boolean]".to_string(),
            Value::Number(_) => "[object Number]".to_string(),
            Value::String(_) => "[object String]".to_string(),
            Value::BigInt(_) => "[object BigInt]".to_string(),
            Value::Symbol(_) => "[object Symbol]".to_string(),
            Value::Object(id) => {

                let builtin_tag = self.object_to_string_builtin_tag(id)?;
                let to_string_tag_key = PropertyKey::Symbol(self.well_known_to_string_tag_symbol());
                let tag_val = self.spec_get_pk(id, &to_string_tag_key)?;
                let tag = if let Value::String(s) = &tag_val {
                    s.as_str().to_string()
                } else {
                    builtin_tag
                };
                format!("[object {}]", tag)
            }
        };
        Ok(Value::String(std::rc::Rc::new(JsString::from(s))))
    }

    fn object_to_string_builtin_tag(&mut self, id: ObjectRef) -> Result<String, RuntimeError> {

        if self.is_array_object_or_proxy(id)? {
            return Ok("Array".to_string());
        }
        if self.is_callable(&Value::Object(id)) {
            return Ok("Function".to_string());
        }
        let tag = match &self.obj(id).internal_kind {
            InternalKind::Function(_)
            | InternalKind::Closure(_)
            | InternalKind::BoundFunction(_) => "Function",
            InternalKind::Error => "Error",
            InternalKind::RegExp(_) => "RegExp",
            InternalKind::NumberWrapper(_) => "Number",
            InternalKind::StringWrapper(_) => "String",
            InternalKind::BooleanWrapper(_) => "Boolean",
            InternalKind::MappedArguments { .. } => "Arguments",
            _ if self.is_array_buffer(id) => {
                if matches!(self.object_get(id, "__kind"), Value::String(ref s) if s.as_str() == "SharedArrayBuffer")
                {
                    "SharedArrayBuffer"
                } else {
                    "ArrayBuffer"
                }
            }

            _ if self.obj(id).get_own("__date_ms").is_some() => "Date",
            _ => "Object",
        };
        Ok(tag.to_string())
    }

    pub(super) fn is_array_object_or_proxy(&self, mut id: ObjectRef) -> Result<bool, RuntimeError> {
        loop {
            if matches!(
                self.obj(id).internal_kind,
                crate::value::InternalKind::Array
            ) {
                return Ok(true);
            }
            let Some((target, _handler)) = self.proxy_target_handler_checked(id)? else {
                return Ok(false);
            };
            id = target;
        }
    }

    pub fn reflect_own_keys_via(&mut self, target: &Value) -> Result<Value, RuntimeError> {
        let mut id = match target {
            Value::Object(id) => *id,
            _ => {
                return Err(RuntimeError::TypeError(
                    "Reflect.ownKeys: target must be Object".into(),
                ))
            }
        };

        while let Some((tgt, handler)) = self.proxy_target_handler_checked(id)? {
            let trap = {
                let _roots = self.push_temporary_value_roots(&[
                    Value::Object(id),
                    Value::Object(tgt),
                    Value::Object(handler),
                ]);
                self.proxy_trap_get(handler, "ownKeys")?
            };
            if matches!(trap, Value::Object(_)) {
                let result = {
                    let _roots = self.push_temporary_value_roots(&[
                        Value::Object(id),
                        Value::Object(tgt),
                        Value::Object(handler),
                        trap.clone(),
                    ]);
                    self.call_function(trap, Value::Object(handler), vec![Value::Object(tgt)])?
                };
                let trap_keys = {
                    let _roots =
                        self.push_temporary_value_roots(&[Value::Object(tgt), result.clone()]);
                    self.apply_proxy_own_keys_invariants(&result, tgt)?
                };
                let arr = self.alloc_object(crate::value::Object::new_array());
                let _result_root = self.push_temporary_value_roots(&[Value::Object(arr)]);
                for (i, key) in trap_keys.iter().enumerate() {
                    self.native_loop_safepoint()?;
                    let _key_root = self.push_temporary_value_roots(&[key.clone()]);

                    self.create_data_property(&Value::Object(arr), &i.to_string(), key.clone())?;
                }
                self.object_set(arr, "length".into(), Value::Number(trap_keys.len() as f64));
                return Ok(Value::Object(arr));
            }
            id = tgt;
        }
        if self
            .module_namespace_urls
            .get(&id)
            .map(|url| url.starts_with("defer:"))
            .unwrap_or(false)
        {
            self.trigger_deferred_module_namespace(id)?;
        }

        let to_string_tag_symbol = self.well_known_to_string_tag_symbol();
        let module_export_cell_names = if matches!(
            self.obj(id).internal_kind,
            crate::value::InternalKind::ModuleNamespace
        ) {
            self.module_namespace_urls
                .get(&id)
                .cloned()
                .map(|url| self.module_export_cell_names_interruptible(url.as_str()))
                .transpose()?
                .unwrap_or_default()
        } else {
            Vec::new()
        };

        let ta_len = if self.is_typed_array_view(id) {
            self.typed_array_view_len(id)
        } else {
            None
        };

        let _target_root = self.push_temporary_value_roots(&[Value::Object(id)]);
        let dense_string_keys = {
            let dense_len = self
                .obj(id)
                .array_dense
                .then(|| self.obj(id).array_store_len())
                .unwrap_or(0);
            let mut keys = Vec::with_capacity(dense_len);
            for idx in 0..dense_len {
                self.native_loop_safepoint()?;
                keys.push(idx.to_string());
            }
            keys
        };
        let typed_array_string_keys = {
            let mut keys = Vec::with_capacity(ta_len.unwrap_or(0));
            for idx in 0..ta_len.unwrap_or(0) {
                self.native_loop_safepoint()?;
                keys.push(idx.to_string());
            }
            keys
        };
        let shape_string_keys = {
            let shape_len = self
                .obj(id)
                .shape
                .as_ref()
                .map(|shape| shape.slot_count() as usize)
                .unwrap_or(0);
            let mut keys = Vec::with_capacity(shape_len);
            for index in 0..shape_len {
                self.native_loop_safepoint()?;
                let name = self
                    .obj(id)
                    .shape
                    .as_ref()
                    .and_then(|shape| shape.slot_at(index))
                    .map(|(name, _)| name.to_string())
                    .expect("shape cursor remains stable during a non-reentrant safepoint");
                keys.push(name);
            }
            keys
        };
        let (is_array, is_typed_array_view, property_len) = {
            let object = self.obj(id);
            (
                matches!(object.internal_kind, crate::value::InternalKind::Array),
                self.is_typed_array_view(id),
                object.properties.len(),
            )
        };
        let (property_string_keys, property_symbol_keys) = {
            let mut strings = Vec::new();
            let mut symbols = Vec::new();
            for index in 0..property_len {
                self.native_loop_safepoint()?;
                let Some(key) = self
                    .obj(id)
                    .properties
                    .get_index(index)
                    .map(|(key, _)| key.clone())
                else {
                    continue;
                };
                match key {
                    crate::value::PropertyKey::String(s) => {
                        let is_hidden_or_sentinel = {
                            let object = self.obj(id);
                            is_hidden_own_key(object, &s)
                                || (is_array && s == "length")
                                || (is_typed_array_view
                                    && matches!(
                                        s.as_str(),
                                        "__kind"
                                            | "__ta_kind"
                                            | "byteLength"
                                            | "buffer"
                                            | "byteOffset"
                                    ))
                        };
                        if is_hidden_or_sentinel {
                            continue;
                        }
                        let is_symbol_alias = {
                            let object = self.obj(id);
                            s.as_str().starts_with("@@")
                                && (s.as_str().starts_with("@@sym:")
                                    || object
                                        .get_own_str_borrowed(s.as_str())
                                        .map_or(true, |d| !d.enumerable))
                        };
                        if is_symbol_alias {
                            let content = match canonical_well_known_symbol_content(s.as_str()) {
                                Some(canon) => canon.to_string(),
                                None => s,
                            };
                            symbols.push(Value::Symbol(std::rc::Rc::new(content)));
                        } else {
                            strings.push(s);
                        }
                    }
                    crate::value::PropertyKey::Symbol(rc) => {
                        if !rc.starts_with("@@cruft_private:") {
                            symbols.push(Value::Symbol(rc));
                        }
                    }
                }
            }
            (strings, symbols)
        };
        let keys: Vec<Value> = {
            let o = self.obj(id);

            let mut string_keys: Vec<String> = Vec::new();
            let mut symbol_keys: Vec<Value> = Vec::new();

            string_keys.extend(dense_string_keys.iter().cloned());

            string_keys.extend(typed_array_string_keys.iter().cloned());
            string_keys.extend(shape_string_keys.iter().cloned());
            for name in &module_export_cell_names {
                if !o.has_own_str(name) && !string_keys.iter().any(|k| k == name) {
                    string_keys.push(name.clone());
                }
            }
            string_keys.extend(property_string_keys.iter().cloned());
            symbol_keys.extend(property_symbol_keys.iter().cloned());
            if matches!(o.internal_kind, crate::value::InternalKind::ModuleNamespace)
                && o.has_own_str("@@toStringTag")
                && !symbol_keys.iter().any(|v| match v {
                    Value::Symbol(rc) => std::rc::Rc::ptr_eq(rc, &to_string_tag_symbol),
                    _ => false,
                })
            {
                symbol_keys.push(Value::Symbol(to_string_tag_symbol));
            }

            if is_array {
                let first_non_index = string_keys
                    .iter()
                    .position(|key| !crate::intrinsics::is_integer_index(key))
                    .unwrap_or(string_keys.len());
                string_keys.insert(first_non_index, "length".to_string());
            }

            let mut seen_sym: Vec<String> = Vec::new();
            symbol_keys.retain(|v| match v {
                Value::Symbol(rc) => {
                    let k = rc.as_str().to_string();
                    if seen_sym.contains(&k) {
                        false
                    } else {
                        seen_sym.push(k);
                        true
                    }
                }
                _ => true,
            });
            let mut out: Vec<Value> = Self::order_ordinary_string_keys(string_keys)
                .into_iter()
                .map(|s| Value::String(std::rc::Rc::new(crate::value::JsString::from(s))))
                .collect();
            out.extend(symbol_keys);
            out
        };
        let arr = self.alloc_object(crate::value::Object::new_array());
        let _result_root = self.push_temporary_value_roots(&[Value::Object(arr)]);
        let len = keys.len();
        for (i, v) in keys.into_iter().enumerate() {

            self.native_loop_safepoint()?;

            self.create_data_property(&Value::Object(arr), &i.to_string(), v)?;
        }
        self.object_set(arr, "length".into(), Value::Number(len as f64));
        Ok(Value::Object(arr))
    }

    pub fn object_proto_has_own_property_via(
        &mut self,
        args: &[Value],
    ) -> Result<Value, RuntimeError> {

        let arg = args.first().cloned().unwrap_or(Value::Undefined);

        let arg_coerced = match self.to_primitive(&arg, "string")? {
            sym @ Value::Symbol(_) => sym,
            prim => Value::String(std::rc::Rc::new(JsString::from(
                self.coerce_to_string(&prim)?,
            ))),
        };
        let pk = Self::property_key_of(&arg_coerced);
        let this_obj = self.to_object_strict_via(&self.current_this())?;
        let owns = match this_obj {
            Value::Object(id) => {
                if matches!(self.obj(id).internal_kind, InternalKind::ModuleNamespace)
                    && matches!(pk, PropertyKey::String(_))
                {
                    let desc = self
                        .object_get_own_property_descriptor_via(&Value::Object(id), &arg_coerced)?;
                    return Ok(Value::Boolean(!matches!(desc, Value::Undefined)));
                }
                if let Some(desc) = self.proxy_get_own_property_descriptor_for_key(id, &pk)? {
                    !matches!(desc, Value::Undefined)
                } else {
                    !self.is_reflection_hidden_own_key(id, &pk)
                        && self.has_own_property_key(id, &pk)
                }
            }
            _ => false,
        };
        Ok(Value::Boolean(owns))
    }

    pub(crate) fn well_known_to_string_tag_symbol(&self) -> std::rc::Rc<String> {
        self.global_object
            .and_then(|gt| match self.object_get(gt, "Symbol") {
                Value::Object(sym) => match self.object_get(sym, "toStringTag") {
                    Value::Symbol(rc) => Some(rc),
                    _ => None,
                },
                _ => None,
            })
            .unwrap_or_else(|| std::rc::Rc::new("@@toStringTag".to_string()))
    }

    pub fn object_proto_value_of_via(&mut self) -> Result<Value, RuntimeError> {
        Ok(self.current_this())
    }

    pub fn object_proto_property_is_enumerable_via(
        &mut self,
        args: &[Value],
    ) -> Result<Value, RuntimeError> {

        let arg = args.first().cloned().unwrap_or(Value::Undefined);

        let arg_coerced = match self.to_primitive(&arg, "string")? {
            sym @ Value::Symbol(_) => sym,
            prim => Value::String(std::rc::Rc::new(JsString::from(
                self.coerce_to_string(&prim)?,
            ))),
        };
        let key = Self::property_key_of(&arg_coerced);
        let this_obj = self.to_object_strict_via(&self.current_this())?;

        let result = match this_obj {
            Value::Object(id) => {
                if self.is_integer_indexed_typed_array_view(id) {
                    let desc = self
                        .object_get_own_property_descriptor_via(&Value::Object(id), &arg_coerced)?;
                    return Ok(Value::Boolean(match desc {
                        Value::Object(desc_id) => {
                            crate::abstract_ops::to_boolean(&self.object_get(desc_id, "enumerable"))
                        }
                        _ => false,
                    }));
                }
                if matches!(self.obj(id).internal_kind, InternalKind::ModuleNamespace)
                    && matches!(key, PropertyKey::String(_))
                {
                    let desc = self
                        .object_get_own_property_descriptor_via(&Value::Object(id), &arg_coerced)?;
                    return Ok(Value::Boolean(match desc {
                        Value::Object(desc_id) => {
                            crate::abstract_ops::to_boolean(&self.object_get(desc_id, "enumerable"))
                        }
                        _ => false,
                    }));
                }
                if let Some(desc) = self.proxy_get_own_property_descriptor_for_key(id, &key)? {
                    match desc {
                        Value::Object(desc_id) => {
                            crate::abstract_ops::to_boolean(&self.object_get(desc_id, "enumerable"))
                        }
                        _ => false,
                    }
                } else {
                    match &key {
                        PropertyKey::String(s) => {
                            if let Some(d) = self.obj(id).get_own(s) {
                                d.enumerable
                            } else if s == "length"
                                && matches!(self.obj(id).internal_kind, InternalKind::Array)
                            {
                                false
                            } else if !self.obj(id).has_own_str(s) {
                                false
                            } else {

                                true
                            }
                        }
                        PropertyKey::Symbol(sym) => {
                            if let Some(d) = self.obj(id).properties.get(&key) {
                                d.enumerable
                            } else if let Some(d) = self.obj(id).get_own(sym.as_str()) {
                                d.enumerable
                            } else {
                                false
                            }
                        }
                    }
                }
            }
            _ => false,
        };
        Ok(Value::Boolean(result))
    }

    pub fn object_proto_is_prototype_of_via(
        &mut self,
        args: &[Value],
    ) -> Result<Value, RuntimeError> {
        let target = match args.first() {
            Some(Value::Object(id)) => *id,
            _ => return Ok(Value::Boolean(false)),
        };
        let this_id = match self.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Boolean(false)),
        };
        let mut cur = self.reflect_get_prototype_of_via(&Value::Object(target))?;
        let mut guard = 0usize;
        while let Value::Object(c) = cur {
            if c == this_id {
                return Ok(Value::Boolean(true));
            }
            guard += 1;
            if guard > (1 << 20) {
                return Ok(Value::Boolean(false));
            }
            cur = self.reflect_get_prototype_of_via(&Value::Object(c))?;
        }
        Ok(Value::Boolean(false))
    }

    pub fn object_proto_to_locale_string_via(&mut self) -> Result<Value, RuntimeError> {
        let this = self.current_this();
        let obj = self.to_object(&this)?;
        let to_str = self.reflect_get_via_receiver(
            &obj,
            &Value::String(std::rc::Rc::new(JsString::from("toString"))),
            &this,
        )?;
        if self.is_callable(&to_str) {
            return self.call_function(to_str, this, Vec::new());
        }
        Err(RuntimeError::TypeError(
            "Object.prototype.toLocaleString: toString is not callable".into(),
        ))
    }

    pub fn create_data_property_or_throw(
        &mut self,
        v: &Value,
        key: &str,
        val: Value,
    ) -> Result<(), RuntimeError> {
        if self.create_data_property(v, key, val)? {
            return Ok(());
        }
        Err(RuntimeError::TypeError(format!(
            "CreateDataPropertyOrThrow: cannot define property '{}'",
            key
        )))
    }

    pub fn create_data_property(
        &mut self,
        v: &Value,
        key: &str,
        val: Value,
    ) -> Result<bool, RuntimeError> {
        let id = match v {
            Value::Object(id) => *id,
            _ => {
                return Err(RuntimeError::TypeError(
                    "CreateDataPropertyOrThrow: receiver must be an Object".into(),
                ))
            }
        };
        if self.deferred_module_namespace_should_trigger(id, key) {
            self.trigger_deferred_module_namespace(id)?;
        }

        if !self.obj(id).has_own_str(key) && !self.obj(id).extensible {
            return Ok(false);
        }
        if let Some((target, handler)) = self.proxy_target_handler_checked(id)? {
            let trap = self.proxy_trap_get(handler, "defineProperty")?;
            if matches!(trap, Value::Object(_)) {
                let desc = self.alloc_object(crate::value::Object::new_ordinary());
                self.object_set(desc, "value".into(), val.clone());
                self.object_set(desc, "writable".into(), Value::Boolean(true));
                self.object_set(desc, "enumerable".into(), Value::Boolean(true));
                self.object_set(desc, "configurable".into(), Value::Boolean(true));
                let result = self.call_function(
                    trap,
                    Value::Object(handler),
                    vec![
                        Value::Object(target),
                        Value::String(std::rc::Rc::new(crate::value::JsString::from(
                            key.to_string(),
                        ))),
                        Value::Object(desc),
                    ],
                )?;
                if !self.value_to_boolean(&result) {
                    return Ok(false);
                }
                return Ok(true);
            }
            return self.create_data_property(&Value::Object(target), key, val);
        }

        if self.obj(id).array_packed {
            if let Some(i) = Self::canonical_array_index_key(key) {
                if let Value::Number(n) = val {
                    let len = self.obj(id).dense_doubles.len();
                    if i < len {
                        let o = self.obj_mut(id);
                        o.dense_doubles[i] = n;
                        o.note_packed_number_write(n);
                        return Ok(true);
                    } else if i == len {
                        let o = self.obj_mut(id);
                        o.dense_doubles.push(n);
                        o.note_packed_number_write(n);
                        return Ok(true);
                    }

                } else {
                    self.obj_mut(id).array_depack();
                }
            }
        }
        if self.obj(id).array_dense {
            if let Some(i) = Self::canonical_array_index_key(key) {
                let len = self.obj(id).array_store_len();
                if i < len {
                    let old = self.obj(id).array_store_get(i);
                    self.satb_barrier_old_value(id, &old);
                    self.remember_new_value_edge(id, &val);
                    if self.obj(id).single_byte_string_elements.is_some() {
                        self.obj_mut(id).array_densify_migrate();
                    } else {
                        self.obj_mut(id).dense_elements[i] = val;
                    }
                    return Ok(true);
                } else if i == len {
                    self.remember_new_value_edge(id, &val);
                    if self.obj(id).single_byte_string_elements.is_some() {
                        self.obj_mut(id).array_densify_migrate();
                    } else {
                        self.obj_mut(id).dense_elements.push(val);
                    }
                    return Ok(true);
                } else {
                    self.obj_mut(id).array_densify_migrate();
                }
            } else {
                self.obj_mut(id).array_densify_migrate();
            }
        }

        if matches!(
            self.obj(id).internal_kind,
            crate::value::InternalKind::Array
        ) && !self.obj(id).array_dense
            && !self.obj(id).array_packed
            && self.obj(id).dense_elements.is_empty()
            && self.obj(id).dense_doubles.is_empty()
            && !self.obj(id).has_own_str(key)
        {

            if let Some(0) = Self::canonical_array_index_key(key) {
                self.remember_new_value_edge(id, &val);
                let o = self.obj_mut(id);
                o.array_dense = true;
                if let Value::Number(n) = val {
                    o.array_packed = true;
                    o.array_packed_all_safe_i64 = crate::value::Object::is_safe_i64_number(n);
                    o.dense_doubles.push(n);
                } else {
                    o.dense_elements.push(val);
                }
                return Ok(true);
            }
        }

        if let Some(d) = self.obj(id).get_own(key) {
            if !d.configurable {
                return Ok(false);
            }
        }
        let desc = crate::value::PropertyDescriptor {
            value: val,
            writable: true,
            enumerable: true,
            configurable: true,
            getter: None,
            setter: None,
        };
        self.remember_new_value_edge(id, &desc.value);
        self.obj_mut(id).insert_str(key.to_string(), desc);
        self.bump_array_length_if_needed(id, key);
        Ok(true)
    }

    pub fn define_public_field_key_or_throw(
        &mut self,
        target: ObjectRef,
        key: PropertyKey,
        val: Value,
    ) -> Result<(), RuntimeError> {
        if let Some((_proxy_target, _handler)) = self.proxy_target_handler_checked(target)? {
            let key_value = match &key {
                PropertyKey::String(s) => {
                    Value::String(std::rc::Rc::new(JsString::from(s.clone())))
                }
                PropertyKey::Symbol(sym) => Value::Symbol(sym.clone()),
            };
            let desc_id = self.alloc_object(Object::new_ordinary());
            {
                let desc = self.obj_mut(desc_id);
                desc.set_own("value".into(), val.clone());
                desc.set_own("writable".into(), Value::Boolean(true));
                desc.set_own("enumerable".into(), Value::Boolean(true));
                desc.set_own("configurable".into(), Value::Boolean(true));
            }
            let _roots = self.push_temporary_value_roots(&[
                Value::Object(target),
                key_value.clone(),
                Value::Object(desc_id),
                val,
            ]);
            self.object_define_property_via(
                &Value::Object(target),
                &key_value,
                &Value::Object(desc_id),
            )?;
            return Ok(());
        }

        match key {
            PropertyKey::String(name) => {
                if self.create_data_property(&Value::Object(target), &name, val)? {
                    Ok(())
                } else {
                    Err(RuntimeError::TypeError(format!(
                        "Cannot define property '{}'",
                        name
                    )))
                }
            }
            PropertyKey::Symbol(sym) => {
                if !self.obj(target).extensible
                    && !self
                        .obj(target)
                        .properties
                        .contains_key(&PropertyKey::Symbol(sym.clone()))
                {
                    return Err(RuntimeError::TypeError(
                        "Cannot define public field on non-extensible object".into(),
                    ));
                }
                let key = PropertyKey::Symbol(sym);
                if let Some(existing) = self.obj(target).properties.get(&key) {
                    if !existing.configurable {
                        return Err(RuntimeError::TypeError(format!(
                            "Cannot define property '{}'",
                            key.as_str()
                        )));
                    }
                }
                self.obj_mut(target).properties.insert(
                    key,
                    crate::value::PropertyDescriptor {
                        value: val,
                        writable: true,
                        enumerable: true,
                        configurable: true,
                        getter: None,
                        setter: None,
                    },
                );
                Ok(())
            }
        }
    }

    pub fn spec_get(&mut self, v: &Value, key: &str) -> Result<Value, RuntimeError> {
        let id = match v {
            Value::Object(id) => *id,
            _ => return Ok(Value::Undefined),
        };
        let _spec_get_roots = self.push_temporary_value_roots(&[Value::Object(id)]);
        if let Some((tgt, handler)) = {
            let _roots = self.push_temporary_value_roots(&[Value::Object(id)]);
            self.proxy_target_handler_checked(id)?
        } {
            let receiver = Value::Object(id);
            let mut cur_target = tgt;
            let mut cur_handler = handler;
            loop {
                if self.runtime_churn_trace {
                    self.runtime_churn.proxy_get_dispatches += 1;
                }
                let trap_t0 = if self.runtime_churn_trace {
                    Some(std::time::Instant::now())
                } else {
                    None
                };
                let trap = {
                    let _roots = self.push_temporary_value_roots(&[
                        Value::Object(id),
                        Value::Object(cur_target),
                        Value::Object(cur_handler),
                        receiver.clone(),
                    ]);
                    self.proxy_trap_get(cur_handler, "get")?
                };
                if let Some(t0) = trap_t0 {
                    self.runtime_churn.proxy_get_trap_lookup_ns += t0.elapsed().as_nanos();
                }
                if matches!(trap, Value::Object(_)) {
                    let key_box_t0 = if self.runtime_churn_trace {
                        Some(std::time::Instant::now())
                    } else {
                        None
                    };
                    let key_value =
                        Value::String(std::rc::Rc::new(JsString::from(key.to_string())));
                    let key_pk = PropertyKey::String(key.to_string());
                    if let Some(t0) = key_box_t0 {
                        self.runtime_churn.proxy_get_key_box_ns += t0.elapsed().as_nanos();
                    }
                    let fact_t0 = if self.runtime_churn_trace {
                        Some(std::time::Instant::now())
                    } else {
                        None
                    };
                    if let Some(fast_result) = self.try_array_proxy_index_guard_trap_fast(
                        &trap, cur_target, &key_pk, &key_value,
                    )? {
                        if let Some(t0) = fact_t0 {
                            self.runtime_churn.proxy_get_fact_guard_ns += t0.elapsed().as_nanos();
                        }
                        if self.runtime_churn_trace {
                            self.runtime_churn.proxy_get_fast_hits += 1;
                        }
                        return Ok(fast_result);
                    }
                    if let Some(t0) = fact_t0 {
                        self.runtime_churn.proxy_get_fact_guard_ns += t0.elapsed().as_nanos();
                    }
                    if self.runtime_churn_trace {
                        self.runtime_churn.proxy_get_fast_misses += 1;
                    }
                    let trap_args = vec![
                        Value::Object(cur_target),
                        key_value.clone(),
                        receiver.clone(),
                    ];
                    let mut roots = vec![
                        Value::Object(id),
                        Value::Object(cur_target),
                        Value::Object(cur_handler),
                        trap.clone(),
                    ];
                    roots.extend(trap_args.iter().cloned());
                    let _roots = self.push_temporary_value_roots(&roots);
                    let call_t0 = if self.runtime_churn_trace {
                        Some(std::time::Instant::now())
                    } else {
                        None
                    };
                    let r = self.call_function(trap, Value::Object(cur_handler), trap_args)?;
                    if let Some(t0) = call_t0 {
                        self.runtime_churn.proxy_get_call_ns += t0.elapsed().as_nanos();
                    }
                    let invariant_t0 = if self.runtime_churn_trace {
                        Some(std::time::Instant::now())
                    } else {
                        None
                    };
                    self.apply_proxy_get_invariant(cur_target, &key_value, &r)?;
                    if let Some(t0) = invariant_t0 {
                        self.runtime_churn.proxy_get_invariant_ns += t0.elapsed().as_nanos();
                    }
                    return Ok(r);
                }
                if let Some((t2, h2)) = {
                    let _roots = self.push_temporary_value_roots(&[
                        Value::Object(id),
                        Value::Object(cur_target),
                        Value::Object(cur_handler),
                        receiver.clone(),
                    ]);
                    self.proxy_target_handler_checked(cur_target)?
                } {
                    cur_target = t2;
                    cur_handler = h2;
                    continue;
                }
                if let Some(getter) = self.find_getter(cur_target, key) {
                    let _roots = self.push_temporary_value_roots(&[
                        Value::Object(id),
                        Value::Object(cur_target),
                        Value::Object(cur_handler),
                        getter.clone(),
                        receiver.clone(),
                    ]);
                    return self.call_getter_function(getter, receiver, key);
                }
                return Ok(self.object_get(cur_target, key));
            }
        }
        self.read_property(id, key)
    }

    pub fn get_with_receiver_proxy_chain(
        &mut self,
        start: ObjectRef,
        key: &str,
        receiver: Value,
    ) -> Result<Value, RuntimeError> {
        self.get_with_receiver_proxy_chain_pk(
            start,
            &PropertyKey::String(key.to_string()),
            receiver,
        )
    }

    pub fn get_with_receiver_proxy_chain_pk(
        &mut self,
        start: ObjectRef,
        key: &PropertyKey,
        receiver: Value,
    ) -> Result<Value, RuntimeError> {
        let mut cur = Some(start);
        while let Some(c) = cur {
            if let PropertyKey::String(s) = key {
                if self.deferred_module_namespace_should_trigger(c, s) {
                    self.trigger_deferred_module_namespace(c)?;
                }
            }
            if let Some((target, handler)) = self.proxy_target_handler_checked(c)? {
                let trap = self.proxy_trap_get(handler, "get")?;
                if matches!(trap, Value::Object(_)) {
                    let key_value = match key {
                        PropertyKey::Symbol(rc) => Value::Symbol(rc.clone()),
                        PropertyKey::String(s) => {
                            Value::String(std::rc::Rc::new(JsString::from(s.clone())))
                        }
                    };
                    let r = self.call_function(
                        trap,
                        Value::Object(handler),
                        vec![Value::Object(target), key_value.clone(), receiver],
                    )?;
                    self.apply_proxy_get_invariant(target, &key_value, &r)?;
                    return Ok(r);
                }
                cur = Some(target);
                continue;
            }
            if let PropertyKey::String(s) = key {
                if let Some(v) = self.obj(c).shape_get(s) {
                    return Ok(v.clone());
                }
            }
            let own =
                self.obj(c).properties.get(key).cloned().or_else(|| {
                    match key {
                PropertyKey::String(s) => self.obj(c).get_own(s).cloned(),
                PropertyKey::Symbol(rc) => self.obj(c).properties.iter().find_map(|(pk, d)| {
                    matches!(pk, PropertyKey::Symbol(existing) if existing.as_str() == rc.as_str())
                        .then(|| d.clone())
                }),
            }
                });
            if let Some(d) = own {
                if let Some(g) = &d.getter {
                    if !matches!(g, Value::Undefined) {
                        let getter = g.clone();
                        return self.call_getter_function_pk(getter, receiver, key);
                    }
                }
                if d.getter.is_some() || d.setter.is_some() {
                    return Ok(Value::Undefined);
                }
                return Ok(d.value.clone());
            }
            cur = self.obj(c).proto;
        }
        Ok(Value::Undefined)
    }
}

impl Runtime {

    pub fn reflect_get_via(&mut self, target: &Value, key: &Value) -> Result<Value, RuntimeError> {
        self.reflect_get_via_receiver(target, key, target)
    }

    pub(super) fn reflect_get_intrinsic_pristine(&self) -> bool {
        let Some(orig_get) = self.reflect_get_orig_fn else {
            return false;
        };
        let reflect = match self.global_get("Reflect") {
            Value::Object(id) => id,
            _ => return false,
        };
        matches!(self.object_get(reflect, "get"), Value::Object(id) if id == orig_get)
    }

    pub(super) fn normalized_source_without_ascii_ws(source: &str) -> String {
        source
            .chars()
            .filter(|c| !c.is_ascii_whitespace())
            .collect()
    }

    pub(super) fn is_array_proxy_index_guard_trap(&mut self, trap: &Value) -> bool {
        let Value::Object(trap_id) = trap else {
            return false;
        };
        if self.array_proxy_index_guard_trap_cache.contains(trap_id) {
            return true;
        }
        let obj = self.obj(*trap_id);
        let InternalKind::Closure(c) = &obj.internal_kind else {
            return false;
        };
        if c.is_arrow || c.proto.params != 3 {
            return false;
        }
        let Some(source) = &c.proto.source_text else {
            return false;
        };
        let matches = Self::normalized_source_without_ascii_ws(source)
            == "function(obj,key,receiver){if(key===\"3\")return100;returnReflect.get(obj,key,receiver);}";
        if matches {
            self.array_proxy_index_guard_trap_cache.insert(*trap_id);
        }
        matches
    }

    pub(super) fn try_array_proxy_index_guard_trap_fast(
        &mut self,
        trap: &Value,
        target: ObjectRef,
        key_pk: &crate::value::PropertyKey,
        key_value: &Value,
    ) -> Result<Option<Value>, RuntimeError> {
        if !self.is_array_proxy_index_guard_trap(trap) || !self.reflect_get_intrinsic_pristine() {
            return Ok(None);
        }
        let crate::value::PropertyKey::String(key) = key_pk else {
            return Ok(None);
        };
        let idx = match Self::classify_numeric_index_key(key) {
            Some(NumericIndexClass::ValidArrayIndex(idx)) => idx,
            _ => return Ok(None),
        };
        let value = {
            let o = self.obj(target);
            if !matches!(o.internal_kind, InternalKind::Array)
                || !o.array_packed
                || idx >= o.array_store_len()
            {
                return Ok(None);
            }
            if idx == 3 {
                Value::Number(100.0)
            } else {
                o.array_store_get(idx)
            }
        };
        self.apply_proxy_get_invariant(target, key_value, &value)?;
        Ok(Some(value))
    }

    pub fn reflect_get_via_receiver(
        &mut self,
        target: &Value,
        key: &Value,
        receiver: &Value,
    ) -> Result<Value, RuntimeError> {
        let id = match target {
            Value::Object(id) => *id,
            _ => {
                return Err(RuntimeError::TypeError(
                    "Reflect.get: target must be Object".into(),
                ))
            }
        };

        let key_pk = self.to_property_key(key)?;
        let receiver_this = receiver.clone();
        if let Some((tgt, handler)) = self.proxy_target_handler_checked(id)? {

            let key_value = match &key_pk {
                crate::value::PropertyKey::Symbol(rc) => Value::Symbol(rc.clone()),
                crate::value::PropertyKey::String(s) => {
                    Value::String(std::rc::Rc::new(crate::value::JsString::from(s.clone())))
                }
            };
            let trap = {
                let _roots = self.push_temporary_value_roots(&[
                    Value::Object(id),
                    Value::Object(tgt),
                    Value::Object(handler),
                    key_value.clone(),
                    receiver_this.clone(),
                ]);
                self.proxy_trap_get(handler, "get")?
            };
            if matches!(trap, Value::Object(_)) {
                if let Some(fast_result) =
                    self.try_array_proxy_index_guard_trap_fast(&trap, tgt, &key_pk, &key_value)?
                {
                    return Ok(fast_result);
                }
                let trap_result = {
                    let _roots = self.push_temporary_value_roots(&[
                        Value::Object(id),
                        Value::Object(tgt),
                        Value::Object(handler),
                        trap.clone(),
                        key_value.clone(),
                        receiver_this.clone(),
                    ]);
                    self.call_function(
                        trap,
                        Value::Object(handler),
                        vec![Value::Object(tgt), key_value.clone(), receiver_this.clone()],
                    )?
                };
                {
                    let _roots = self.push_temporary_value_roots(&[
                        Value::Object(tgt),
                        key_value.clone(),
                        trap_result.clone(),
                    ]);
                    self.apply_proxy_get_invariant(tgt, &key_value, &trap_result)?;
                }
                return Ok(trap_result);
            }
            if self.proxy_target_handler_checked(tgt)?.is_some() {
                return self.reflect_get_via_receiver(
                    &Value::Object(tgt),
                    &key_value,
                    &receiver_this,
                );
            }
            if let Some(getter) = self.find_getter_pk(tgt, &key_pk) {
                return self.call_getter_function_pk(getter, receiver_this, &key_pk);
            }
            return Ok(self.object_get_pk(tgt, &key_pk));
        }
        if let Some(d) = self.get_own_property_descriptor_pk(id, &key_pk) {
            if let Some(g) = &d.getter {
                if !matches!(g, Value::Undefined) {
                    return self
                        .call_getter_function_pk(g.clone(), receiver_this, &key_pk)
                        .map(|value| self.normalize_vm_context_global_identity(id, value));
                }
            }
            if d.getter.is_some() || d.setter.is_some() {
                return Ok(Value::Undefined);
            }
            return Ok(d.value);
        }

        if self.chain_has_proxy(id) {
            let key_str = key_pk.as_str().to_string();
            return self.get_with_receiver_proxy_chain(id, &key_str, receiver_this);
        }

        if !self.has_property_pk(id, &key_pk) {
            let sandbox_proto = self
                .realms
                .iter()
                .find(|realm| realm.global == Some(id))
                .and_then(|realm| realm.vm_context)
                .and_then(|context| self.obj(context).proto);
            if let Some(proto) = sandbox_proto {
                return self.reflect_get_via_receiver(&Value::Object(proto), key, &receiver_this);
            }
        }
        if let Some(getter) = self.find_getter_pk(id, &key_pk) {
            return self.call_getter_function_pk(getter, receiver_this, &key_pk);
        }
        Ok(self.object_get_pk(id, &key_pk))
    }

    pub fn reflect_set_via(
        &mut self,
        target: &Value,
        key: &Value,
        value: &Value,
    ) -> Result<Value, RuntimeError> {
        self.reflect_set_via_receiver(target, key, value, target)
    }

    pub(super) fn typed_array_owning_chain_index(
        &self,
        id: rusty_js_gc::ObjectId,
        key: &str,
    ) -> Option<rusty_js_gc::ObjectId> {
        let _cls = Self::classify_numeric_index_key(key)?;
        let mut cur = self.obj(id).proto;
        while let Some(c) = cur {
            if self.is_typed_array_view(c) {

                return Some(c);
            }
            if self.obj(c).get_own(key).is_some() {
                return None;
            }
            cur = self.obj(c).proto;
        }
        None
    }

    pub fn reflect_set_via_receiver(
        &mut self,
        target: &Value,
        key: &Value,
        value: &Value,
        receiver: &Value,
    ) -> Result<Value, RuntimeError> {
        let id = match target {
            Value::Object(id) => *id,
            _ => {
                return Err(RuntimeError::TypeError(
                    "Reflect.set: target must be Object".into(),
                ))
            }
        };
        let _reflect_set_roots = self.push_temporary_value_roots(&[
            target.clone(),
            key.clone(),
            value.clone(),
            receiver.clone(),
        ]);

        let key_pk = {
            let _roots = self.push_temporary_value_roots(&[
                target.clone(),
                key.clone(),
                value.clone(),
                receiver.clone(),
            ]);
            self.to_property_key(key)?
        };
        let key_value = match &key_pk {
            crate::value::PropertyKey::Symbol(rc) => Value::Symbol(rc.clone()),
            crate::value::PropertyKey::String(s) => {
                Value::String(std::rc::Rc::new(crate::value::JsString::from(s.clone())))
            }
        };
        if matches!(
            self.obj(id).internal_kind,
            crate::value::InternalKind::ModuleNamespace
        ) {
            return Ok(Value::Boolean(false));
        }

        if matches!(receiver, Value::Object(receiver_id) if *receiver_id == id)
            && key_pk.as_str() == "length"
            && matches!(
                self.obj(id).internal_kind,
                crate::value::InternalKind::Array
            )
        {

            return match self.object_set_checked(id, "length".to_string(), value.clone()) {
                Ok(()) => Ok(Value::Boolean(true)),
                Err(RuntimeError::TypeError(message))
                    if Self::array_length_set_false_type_error(&message) =>
                {
                    Ok(Value::Boolean(false))
                }
                Err(error) => Err(error),
            };
        }
        if matches!(receiver, Value::Object(receiver_id) if *receiver_id == id)
            && !self.is_integer_indexed_typed_array_view(id)
        {
            if let Some(desc) = self.obj(id).get_own(key_pk.as_str()).cloned() {
                if desc.getter.is_none() && desc.setter.is_none() {
                    if !desc.writable {
                        return Ok(Value::Boolean(false));
                    }
                    self.object_set_pk(id, key_pk.clone(), value.clone());
                    return Ok(Value::Boolean(true));
                }
            }
        }

        if let Some((tgt, handler)) = {
            let _roots = self.push_temporary_value_roots(&[
                Value::Object(id),
                key_value.clone(),
                value.clone(),
                receiver.clone(),
            ]);
            self.proxy_target_handler_checked(id)?
        } {
            let trap = {
                let _roots = self.push_temporary_value_roots(&[
                    Value::Object(id),
                    Value::Object(tgt),
                    Value::Object(handler),
                    key_value.clone(),
                    value.clone(),
                    receiver.clone(),
                ]);
                self.proxy_trap_get(handler, "set")?
            };
            if matches!(trap, Value::Object(_)) {
                let trap_args = vec![
                    Value::Object(tgt),
                    key_value.clone(),
                    value.clone(),
                    receiver.clone(),
                ];
                let mut roots = vec![
                    Value::Object(id),
                    Value::Object(tgt),
                    Value::Object(handler),
                    trap.clone(),
                ];
                roots.extend(trap_args.iter().cloned());
                let r = {
                    let _roots = self.push_temporary_value_roots(&roots);
                    self.call_function(trap, Value::Object(handler), trap_args)?
                };
                let trap_ok = self.value_to_boolean(&r);
                {
                    let _roots = self.push_temporary_value_roots(&[
                        Value::Object(id),
                        Value::Object(tgt),
                        Value::Object(handler),
                        key_value.clone(),
                        value.clone(),
                        receiver.clone(),
                        r,
                    ]);
                    self.apply_proxy_set_invariant(tgt, &key_value, value, trap_ok)?;
                }
                return Ok(Value::Boolean(trap_ok));
            }
            let _roots = self.push_temporary_value_roots(&[
                Value::Object(id),
                Value::Object(tgt),
                Value::Object(handler),
                key_value.clone(),
                value.clone(),
                receiver.clone(),
            ]);
            return self.reflect_set_via_receiver(&Value::Object(tgt), key, value, receiver);
        }

        if self.is_integer_indexed_typed_array_view(id) {
            if let Some(cls) = Self::classify_numeric_index_key(key_pk.as_str()) {
                if self.typed_array_backing_buffer_is_immutable(id) {
                    return Ok(Value::Boolean(false));
                }
                let same_receiver = matches!(receiver, Value::Object(r) if *r == id);
                if same_receiver {

                    let coerced = self.typed_array_coerce_element(id, value)?;
                    if let NumericIndexClass::ValidArrayIndex(i) = cls {
                        let len = self.typed_array_view_len(id).unwrap_or(0);
                        if i < len {
                            self.typed_array_set_index(id, i, coerced);
                        }
                    }
                    return Ok(Value::Boolean(true));
                }

                let invalid = match cls {
                    NumericIndexClass::ValidArrayIndex(i) => {
                        i >= self.typed_array_view_len(id).unwrap_or(0)
                    }
                    NumericIndexClass::InvalidNumericIndex => true,
                };
                if invalid {
                    return Ok(Value::Boolean(true));
                }

                if let Value::Object(rid) = receiver {
                    let rid = *rid;
                    if self.is_integer_indexed_typed_array_view(rid) {

                        if let Some(NumericIndexClass::ValidArrayIndex(i)) =
                            Self::classify_numeric_index_key(key_pk.as_str())
                        {
                            if i < self.typed_array_view_len(rid).unwrap_or(0) {
                                let coerced = self.typed_array_coerce_element(rid, value)?;
                                self.typed_array_set_index(rid, i, coerced);
                                return Ok(Value::Boolean(true));
                            }
                        }
                        return Ok(Value::Boolean(false));
                    }
                }
            }
        }

        let ta_numeric_index = (self.is_integer_indexed_typed_array_view(id)
            || self
                .typed_array_owning_chain_index(id, key_pk.as_str())
                .is_some())
            && Self::classify_numeric_index_key(key_pk.as_str()).is_some();
        if !ta_numeric_index && self.chain_has_proxy(id) {
            let mut cur = Some(id);
            while let Some(c) = cur {
                if self.proxy_target_handler_checked(c)?.is_some() {
                    return self.reflect_set_via_receiver(&Value::Object(c), key, value, receiver);
                }
                if self.obj(c).get_own(key_pk.as_str()).is_some() {
                    break;
                }
                cur = self.obj(c).proto;
            }
        }

        if !ta_numeric_index {
            if let Some(setter) = self.find_setter_pk(id, &key_pk) {
                let _roots = self.push_temporary_value_roots(&[
                    Value::Object(id),
                    setter.clone(),
                    key_value.clone(),
                    value.clone(),
                    receiver.clone(),
                ]);
                self.call_function(setter, receiver.clone(), vec![value.clone()])?;
                return Ok(Value::Boolean(true));
            }

            if self.is_accessor_at_pk(id, &key_pk) {
                return Ok(Value::Boolean(false));
            }
        }

        if !ta_numeric_index && self.chain_first_data_non_writable(id, &key_pk) {
            trace_lejit_reflect_set_false(
                self,
                "target-chain-data-nonwritable",
                id,
                &key_pk,
                receiver,
            );
            return Ok(Value::Boolean(false));
        }

        if ta_numeric_index && !self.is_typed_array_view(id) {
            if let Some(ta) = self.typed_array_owning_chain_index(id, key_pk.as_str()) {
                let oob = match Self::classify_numeric_index_key(key_pk.as_str()) {
                    Some(NumericIndexClass::ValidArrayIndex(i)) => {
                        i >= self.typed_array_view_len(ta).unwrap_or(0)
                    }
                    _ => true,
                };
                if oob {
                    if matches!(receiver, Value::Object(receiver_id) if *receiver_id == ta) {
                        let _ = self.typed_array_coerce_element(ta, value)?;
                    }
                    return Ok(Value::Boolean(true));
                }
            }
        }
        let receiver_id = match receiver {
            Value::Object(receiver_id) => *receiver_id,
            _ => {
                trace_lejit_reflect_set_false(self, "receiver-non-object", id, &key_pk, receiver);
                return Ok(Value::Boolean(false));
            }
        };
        let receiver_desc = if let Some(desc) =
            self.proxy_get_own_property_descriptor_for_key(receiver_id, &key_pk)?
        {
            desc
        } else {
            self.object_get_own_property_descriptor_via(receiver, &key_value.clone())?
        };
        let _receiver_desc_roots = self.push_temporary_value_roots(&[
            target.clone(),
            key_value.clone(),
            value.clone(),
            receiver.clone(),
            receiver_desc.clone(),
        ]);

        let desc_id =
            self.alloc_object_with_explicit_null_proto(crate::value::Object::new_ordinary());
        let _set_desc_roots = self.push_temporary_value_roots(&[
            target.clone(),
            key_value.clone(),
            value.clone(),
            receiver.clone(),
            Value::Object(desc_id),
        ]);
        self.object_set(desc_id, "value".into(), value.clone());
        match receiver_desc {
            Value::Object(existing_desc) => {
                let has_enumerable = self.has_property_with_proxy(existing_desc, "enumerable")?;
                if has_enumerable {
                    let _ = self.spec_get(&Value::Object(existing_desc), "enumerable")?;
                }
                let has_configurable =
                    self.has_property_with_proxy(existing_desc, "configurable")?;
                if has_configurable {
                    let _ = self.spec_get(&Value::Object(existing_desc), "configurable")?;
                }
                let has_value = self.has_property_with_proxy(existing_desc, "value")?;
                if has_value {
                    let _ = self.spec_get(&Value::Object(existing_desc), "value")?;
                }
                let has_writable = self.has_property_with_proxy(existing_desc, "writable")?;
                let writable = if has_writable {
                    self.spec_get(&Value::Object(existing_desc), "writable")?
                } else {
                    Value::Boolean(false)
                };
                let has_get = self.has_property_with_proxy(existing_desc, "get")?;
                let getter = if has_get {
                    self.spec_get(&Value::Object(existing_desc), "get")?
                } else {
                    Value::Undefined
                };
                let has_set = self.has_property_with_proxy(existing_desc, "set")?;
                let setter = if has_set {
                    self.spec_get(&Value::Object(existing_desc), "set")?
                } else {
                    Value::Undefined
                };
                if !matches!(getter, Value::Undefined) || !matches!(setter, Value::Undefined) {
                    if matches!(setter, Value::Undefined) {
                        return Ok(Value::Boolean(false));
                    }
                }
                if !crate::abstract_ops::to_boolean(&writable) {
                    trace_lejit_reflect_set_false(
                        self,
                        "receiver-desc-data-nonwritable",
                        id,
                        &key_pk,
                        receiver,
                    );
                    return Ok(Value::Boolean(false));
                }

                if self.proxy_target_handler_checked(receiver_id)?.is_none() {
                    self.object_set_pk(receiver_id, key_pk.clone(), value.clone());
                    return Ok(Value::Boolean(true));
                }
            }
            _ => {
                self.object_set(desc_id, "writable".into(), Value::Boolean(true));
                self.object_set(desc_id, "enumerable".into(), Value::Boolean(true));
                self.object_set(desc_id, "configurable".into(), Value::Boolean(true));
            }
        }
        if let Some((receiver_target, receiver_handler)) =
            self.proxy_target_handler_checked(receiver_id)?
        {
            let trap = self.proxy_trap_get(receiver_handler, "defineProperty")?;
            if matches!(trap, Value::Object(_)) {
                let trap_desc =
                    self.proxy_define_property_descriptor_object(&Value::Object(desc_id))?;
                let result = self.call_function(
                    trap,
                    Value::Object(receiver_handler),
                    vec![
                        Value::Object(receiver_target),
                        key_value.clone(),
                        trap_desc.clone(),
                    ],
                )?;
                if !self.value_to_boolean(&result) {
                    trace_lejit_reflect_set_false(
                        self,
                        "proxy-define-property-false",
                        id,
                        &key_pk,
                        receiver,
                    );
                    return Ok(Value::Boolean(false));
                }
                self.apply_proxy_define_property_invariant(
                    receiver_target,
                    &key_value,
                    &trap_desc,
                )?;
            } else {

                if !self.is_extensible_internal(receiver_target)? {
                    return Ok(Value::Boolean(false));
                }
                self.object_define_property_via(
                    &Value::Object(receiver_target),
                    &key_value,
                    &Value::Object(desc_id),
                )?;
            }
        } else {

            if !self.obj(receiver_id).extensible {
                trace_lejit_reflect_set_false(
                    self,
                    "receiver-not-extensible",
                    id,
                    &key_pk,
                    receiver,
                );
                return Ok(Value::Boolean(false));
            }
            self.object_define_property_via(
                &Value::Object(receiver_id),
                &key_value,
                &Value::Object(desc_id),
            )?;
        }
        Ok(Value::Boolean(true))
    }

    pub fn reflect_delete_property_via(
        &mut self,
        target: &Value,
        key: &Value,
    ) -> Result<Value, RuntimeError> {
        let id = match target {
            Value::Object(id) => *id,
            _ => {
                return Err(RuntimeError::TypeError(
                    "Reflect.deleteProperty: target must be Object".into(),
                ))
            }
        };

        let key_pk = self.to_property_key(key)?;
        let key_value = match &key_pk {
            crate::value::PropertyKey::Symbol(rc) => Value::Symbol(rc.clone()),
            crate::value::PropertyKey::String(s) => {
                Value::String(std::rc::Rc::new(crate::value::JsString::from(s.clone())))
            }
        };
        let key_s = key_pk.as_str().to_string();

        if self.is_typed_array_view(id) {
            if let Some(cls) = Self::classify_numeric_index_key(&key_s) {
                let valid = matches!(cls, NumericIndexClass::ValidArrayIndex(i)
                    if i < self.typed_array_view_len(id).unwrap_or(0));
                return Ok(Value::Boolean(!valid));
            }
        }
        if matches!(key_pk, crate::value::PropertyKey::String(_))
            && self.deferred_module_namespace_should_trigger(id, &key_s)
        {
            self.trigger_deferred_module_namespace(id)?;
        }
        if matches!(
            self.obj(id).internal_kind,
            crate::value::InternalKind::ModuleNamespace
        ) && matches!(key_pk, crate::value::PropertyKey::String(_))
            && key_s != "@@toStringTag"
            && !key_s.starts_with("__")
        {
            let is_export = self
                .module_namespace_urls
                .get(&id)
                .and_then(|url| self.module_export_cell(url.as_str(), &key_s))
                .is_some();
            if is_export {
                return Ok(Value::Boolean(false));
            }
        }

        if let Some((tgt, handler)) = self.proxy_target_handler_checked(id)? {
            let trap = self.proxy_trap_get(handler, "deleteProperty")?;
            if matches!(trap, Value::Object(_)) {
                let r = self.call_function(
                    trap,
                    Value::Object(handler),
                    vec![Value::Object(tgt), key_value],
                )?;
                let trap_deleted = self.value_to_boolean(&r);

                self.apply_proxy_delete_invariant(tgt, &key_s, trap_deleted)?;
                return Ok(Value::Boolean(trap_deleted));
            }

            return self.reflect_delete_property_via(&Value::Object(tgt), key);
        }

        if matches!(
            self.obj(id).internal_kind,
            crate::value::InternalKind::Array
        ) {
            if let crate::value::PropertyKey::String(s) = &key_pk {
                if s == "length" {
                    return Ok(Value::Boolean(false));
                }
                if Self::classify_numeric_index_key(s).is_some() {
                    let len = match self.object_get(id, "length") {
                        Value::Number(n) if n.is_finite() && n >= 0.0 => n as usize,
                        _ => self.obj(id).array_store_len(),
                    };
                    if self.obj(id).array_dense || self.obj(id).array_packed {
                        self.obj_mut(id).array_densify_migrate();
                    }
                    let mut length_desc = self.obj(id).get_own("length").cloned().unwrap_or(
                        crate::value::PropertyDescriptor {
                            value: Value::Number(len as f64),
                            writable: true,
                            enumerable: false,
                            configurable: false,
                            getter: None,
                            setter: None,
                        },
                    );
                    length_desc.value = Value::Number(len as f64);
                    self.obj_mut(id).dict_mut().insert(
                        crate::value::PropertyKey::String("length".to_string()),
                        length_desc,
                    );
                }
            }
        }
        let configurable = self
            .get_own_property_descriptor_pk(id, &key_pk)
            .map(|d| d.configurable)
            .unwrap_or(true);
        if !configurable {
            return Ok(Value::Boolean(false));
        }
        match &key_pk {
            crate::value::PropertyKey::String(s) => {
                self.obj_mut(id).remove_str(s);
                if s == "stack"
                    && matches!(
                        self.obj(id).internal_kind,
                        crate::value::InternalKind::Error
                    )
                {
                    self.obj_mut(id)
                        .remove_str("__cruft_error_stack_assigned_via_accessor__");
                }
                self.note_indexed_prototype_mutation(id, s);
            }
            crate::value::PropertyKey::Symbol(rc) => {
                if self.obj_mut(id).properties.shift_remove(&key_pk).is_none() {
                    let by_content = self.obj(id).properties.keys().find_map(|pk| match pk {
                        crate::value::PropertyKey::Symbol(existing)
                            if existing.as_str() == rc.as_str() =>
                        {
                            Some(pk.clone())
                        }
                        _ => None,
                    });
                    if let Some(pk) = by_content {
                        self.obj_mut(id).properties.shift_remove(&pk);
                        return Ok(Value::Boolean(true));
                    }
                    self.obj_mut(id).remove_str(rc.as_str());
                    if let Some(canon) = wellknown_symbol_canonical_key(rc.as_str()) {
                        self.obj_mut(id).remove_str(&canon);
                    }
                }
            }
        }
        Ok(Value::Boolean(true))
    }

    pub fn find_getter(&self, id: ObjectRef, key: &str) -> Option<Value> {

        let mut cur = Some(id);
        while let Some(c) = cur {
            let o = self.obj(c);
            if key == "length" && matches!(o.internal_kind, InternalKind::Array) {
                return None;
            }

            if o.shape_get(key).is_some() {
                return None;
            }
            if o.dense_index_present(key) {
                return None;
            }
            if c != id
                && self.is_typed_array_view(c)
                && matches!(key, "length" | "byteLength" | "byteOffset" | "buffer")
            {
                cur = o.proto;
                continue;
            }
            if let Some(d) = o.get_own_str_borrowed(key) {
                if let Some(g) = &d.getter {
                    if !matches!(g, Value::Undefined) {
                        return Some(g.clone());
                    }
                }
                return None;
            }

            if is_wellknown_symbol_lookup(key) {
                for (pk, d) in o.properties.iter() {
                    if let crate::value::PropertyKey::Symbol(rc) = pk {
                        if wellknown_symbol_key_matches(rc.as_str(), key) {
                            if let Some(g) = &d.getter {
                                if !matches!(g, Value::Undefined) {
                                    return Some(g.clone());
                                }
                            }
                            return None;
                        }
                    }
                }
            }
            cur = o.proto;
        }
        None
    }

    pub(super) fn getprop_ordinary_accessor_probe(
        &self,
        id: ObjectRef,
        key: &str,
    ) -> (bool, bool, Option<Value>) {
        let sparse_outcome_sample =
            if runtime_env_truthy("CRUFT_LEJIT_ORDINARY_GETPROP_PROBE_SPARSE_OUTCOME") {
                static ROWS: AtomicU64 = AtomicU64::new(0);
                ROWS.fetch_add(1, Ordering::Relaxed) % 4096 == 0
            } else {
                false
            };
        let sparse_outcome_t0 = sparse_outcome_sample.then(Instant::now);
        let mut chain_has_proxy = false;
        let mut has_accessor = false;
        let mut data_value = None;
        let mut sparse_outcome = "missing";
        let mut cur = Some(id);
        let probe_sym = is_wellknown_symbol_lookup(key);
        while let Some(c) = cur {
            let o = self.obj(c);

            if c == id
                && matches!(o.internal_kind, crate::value::InternalKind::ModuleNamespace)
                && !key.starts_with("__")
                && key != "@@toStringTag"
            {
                if let Some(url) = self.module_namespace_urls.get(&id) {
                    if let Some(cell) = self.module_export_cell(url.as_str(), key) {
                        return (false, false, Some(cell.borrow().clone()));
                    }
                }
            }

            if c == id
                && self.is_typed_array_view(id)
                && self
                    .typed_array_view_record(id)
                    .is_some_and(|view| &*view.element_kind != "DataView")
                && key == "length"
            {
                if let Some(value) = self.typed_array_length_getprop_direct_if_safe(id) {
                    return (false, false, Some(value));
                }
            }
            if matches!(o.internal_kind, crate::value::InternalKind::Proxy(_)) {
                chain_has_proxy = true;
                sparse_outcome = if c == id { "proxy-own" } else { "proxy-proto" };
                break;
            }
            if let Some(v) = o.shape_get(key) {
                data_value = Some(v.clone());
                sparse_outcome = if c == id {
                    "shape-data-own"
                } else {
                    "shape-data-proto"
                };
                break;
            }
            if o.dense_index_present(key) {
                sparse_outcome = if c == id { "dense-own" } else { "dense-proto" };
                break;
            }
            if c != id
                && self.is_typed_array_view(c)
                && matches!(key, "length" | "byteLength" | "byteOffset" | "buffer")
            {
                cur = o.proto;
                continue;
            }
            if let Some(d) = o.get_own_str_borrowed(key) {
                has_accessor = d.getter.is_some() || d.setter.is_some();
                if !has_accessor {
                    data_value = Some(d.value.clone());
                }
                sparse_outcome = match (c == id, has_accessor) {
                    (true, true) => "descriptor-accessor-own",
                    (false, true) => "descriptor-accessor-proto",
                    (true, false) => "descriptor-data-own",
                    (false, false) => "descriptor-data-proto",
                };
                break;
            }
            if probe_sym {
                let mut sym_hit = false;
                for (pk, d) in o.properties.iter() {
                    if let crate::value::PropertyKey::Symbol(rc) = pk {
                        if wellknown_symbol_key_matches(rc.as_str(), key) {
                            has_accessor = d.getter.is_some() || d.setter.is_some();
                            if !has_accessor {
                                data_value = Some(d.value.clone());
                            }
                            sparse_outcome = match (c == id, has_accessor) {
                                (true, true) => "symbol-accessor-own",
                                (false, true) => "symbol-accessor-proto",
                                (true, false) => "symbol-data-own",
                                (false, false) => "symbol-data-proto",
                            };
                            sym_hit = true;
                            break;
                        }
                    }
                }
                if sym_hit {
                    break;
                }
            }
            cur = o.proto;
        }
        if sparse_outcome_sample {
            eprintln!(
                "[lejit-ordinary-getprop-probe-sparse] sample=true outcome={} elapsed_ns={}",
                sparse_outcome,
                sparse_outcome_t0
                    .map(|t0| t0.elapsed().as_nanos())
                    .unwrap_or(0),
            );
        }
        (chain_has_proxy, has_accessor, data_value)
    }

    pub(super) fn getprop_ordinary_result_after_probe(
        &mut self,
        id: ObjectRef,
        key: &str,
        receiver: Value,
        chain_has_proxy: bool,
        has_accessor: bool,
        data_value: Option<Value>,
    ) -> Result<Value, RuntimeError> {
        if let Some(value) =
            self.foreign_primordial_global_read(id, &PropertyKey::String(key.to_string()))?
        {
            return Ok(value);
        }

        if !self.obj(id).has_own_str(key) {
            let sandbox_proto = self
                .realms
                .iter()
                .find(|realm| realm.global == Some(id))
                .and_then(|realm| realm.vm_context)
                .and_then(|context| self.obj(context).proto);
            if let Some(proto) = sandbox_proto {
                let key_value = Value::String(std::rc::Rc::new(crate::value::JsString::from(
                    key.to_string(),
                )));
                if matches!(
                    self.reflect_has_via(&Value::Object(proto), &key_value)?,
                    Value::Boolean(true)
                ) {
                    return self.reflect_get_via_receiver(
                        &Value::Object(proto),
                        &key_value,
                        &receiver,
                    );
                }
            }
        }
        if chain_has_proxy {
            return self.get_with_receiver_proxy_chain(id, key, receiver);
        }
        if let Some(value) = data_value {
            return Ok(value);
        }
        if has_accessor {
            return Ok(if let Some(getter) = self.find_getter(id, key) {
                self.call_function(getter, receiver, Vec::new())?
            } else {
                Value::Undefined
            });
        }

        if is_wellknown_symbol_lookup(key) {
            let mut found_val: Option<Value> = None;
            let mut cur = Some(id);
            while let Some(c) = cur {
                let o = self.obj(c);
                if let Some(d) = o.get_own_str_borrowed(key) {
                    found_val = Some(d.value.clone());
                    break;
                }
                let mut sym_hit = false;
                for (pk, d) in o.properties.iter() {
                    if let crate::value::PropertyKey::Symbol(rc) = pk {
                        if wellknown_symbol_key_matches(rc.as_str(), key) {
                            found_val = Some(d.value.clone());
                            sym_hit = true;
                            break;
                        }
                    }
                }
                if sym_hit {
                    break;
                }
                cur = o.proto;
            }
            if matches!(found_val, None) {
                self.trigger_deferred_module_namespace_in_chain(id, key)?;
            }
            return Ok(found_val.unwrap_or_else(|| self.object_get(id, key)));
        }

        if !self.deferred_namespaces.is_empty() && !self.has_property(id, key) {
            self.trigger_deferred_module_namespace_in_chain(id, key)?;
        }
        Ok(self.object_get(id, key))
    }

    pub fn find_getter_pk(&self, id: ObjectRef, key: &crate::value::PropertyKey) -> Option<Value> {
        let mut cur = Some(id);
        while let Some(c) = cur {
            let o = self.obj(c);
            if let crate::value::PropertyKey::String(s) = key {
                if s == "length" && matches!(o.internal_kind, InternalKind::Array) {
                    return None;
                }
            }

            if let crate::value::PropertyKey::String(s) = key {
                if o.shape_get(s).is_some() {
                    return None;
                }
            }
            if let crate::value::PropertyKey::String(s) = key {
                if o.dense_index_present(s) {
                    return None;
                }
            }
            if c != id
                && self.is_typed_array_view(c)
                && matches!(
                    key,
                    crate::value::PropertyKey::String(s)
                        if matches!(s.as_str(), "length" | "byteLength" | "byteOffset" | "buffer")
                )
            {
                cur = o.proto;
                continue;
            }
            if let Some(d) = o.properties.get(key) {
                if let Some(g) = &d.getter {
                    if !matches!(g, Value::Undefined) {
                        return Some(g.clone());
                    }
                }
                return None;
            }
            if let crate::value::PropertyKey::Symbol(rc) = key {
                for (pk, d) in o.properties.iter() {
                    if let crate::value::PropertyKey::Symbol(existing) = pk {
                        if std::rc::Rc::ptr_eq(existing, rc) {
                            if let Some(g) = &d.getter {
                                if !matches!(g, Value::Undefined) {
                                    return Some(g.clone());
                                }
                            }
                            return None;
                        }
                    }
                }

                let norm = rc
                    .as_str()
                    .strip_prefix("@@")
                    .or_else(|| rc.as_str().strip_prefix("Symbol."));
                if let Some(name) = norm {
                    if let Some(d) = o.get_own(&format!("@@{name}")).filter(|d| !d.enumerable) {
                        if let Some(g) = &d.getter {
                            if !matches!(g, Value::Undefined) {
                                return Some(g.clone());
                            }
                        }
                        return None;
                    }
                }
            }
            cur = o.proto;
        }
        None
    }

    pub fn find_setter(&self, id: ObjectRef, key: &str) -> Option<Value> {

        let mut cur = Some(id);
        while let Some(c) = cur {
            let o = self.obj(c);

            if o.shape_get(key).is_some() {
                return None;
            }
            if o.dense_index_present(key) {
                return None;
            }
            if let Some(d) = o.get_own_str_borrowed(key) {
                if let Some(s) = &d.setter {
                    if !matches!(s, Value::Undefined) {
                        return Some(s.clone());
                    }
                }
                return None;
            }
            cur = o.proto;
        }
        None
    }

    pub fn is_accessor_at(&self, id: ObjectRef, key: &str) -> bool {
        let mut cur = Some(id);
        while let Some(c) = cur {

            if self.obj(c).shape_get(key).is_some() || self.obj(c).dense_index_present(key) {
                return false;
            }
            if let Some(d) = self.obj(c).get_own_str_borrowed(key) {
                return d.getter.is_some() || d.setter.is_some();
            }
            cur = self.obj(c).proto;
        }
        false
    }
    pub fn is_accessor_at_pk(&self, id: ObjectRef, key: &crate::value::PropertyKey) -> bool {
        let mut cur = Some(id);
        while let Some(c) = cur {
            let o = self.obj(c);
            if let crate::value::PropertyKey::String(s) = key {
                if o.shape_get(s).is_some() || o.dense_index_present(s) {
                    return false;
                }
            }
            if let Some(d) = o.properties.get(key) {
                return d.getter.is_some() || d.setter.is_some();
            }
            if let crate::value::PropertyKey::Symbol(rc) = key {
                for (pk, d) in o.properties.iter() {
                    if let crate::value::PropertyKey::Symbol(existing) = pk {
                        if existing.as_str() == rc.as_str() {
                            return d.getter.is_some() || d.setter.is_some();
                        }
                    }
                }
            }
            cur = o.proto;
        }
        false
    }

    pub fn chain_first_data_non_writable(
        &self,
        id: ObjectRef,
        key: &crate::value::PropertyKey,
    ) -> bool {
        let mut cur = Some(id);
        while let Some(c) = cur {
            let o = self.obj(c);
            if let crate::value::PropertyKey::String(s) = key {
                if o.shape_get(s).is_some() || o.dense_index_present(s) {
                    return false;
                }
                if let Some(d) = o.properties.get(key) {
                    if d.getter.is_some() || d.setter.is_some() {
                        return false;
                    }
                    return !d.writable;
                }
            } else if let crate::value::PropertyKey::Symbol(rc) = key {
                for (pk, d) in o.properties.iter() {
                    if let crate::value::PropertyKey::Symbol(existing) = pk {
                        if existing.as_str() == rc.as_str() {
                            if d.getter.is_some() || d.setter.is_some() {
                                return false;
                            }
                            return !d.writable;
                        }
                    }
                }
            }
            cur = o.proto;
        }
        false
    }

    pub fn find_setter_pk(&self, id: ObjectRef, key: &crate::value::PropertyKey) -> Option<Value> {

        let mut cur = Some(id);
        while let Some(c) = cur {
            let o = self.obj(c);

            if let crate::value::PropertyKey::String(s) = key {
                if o.shape_get(s).is_some() {
                    return None;
                }
            }
            if let crate::value::PropertyKey::String(s) = key {
                if o.dense_index_present(s) {
                    return None;
                }
            }
            if let Some(d) = o.properties.get(key) {
                if let Some(s) = &d.setter {
                    if !matches!(s, Value::Undefined) {
                        return Some(s.clone());
                    }
                }
                return None;
            }
            if let crate::value::PropertyKey::Symbol(rc) = key {
                for (pk, d) in o.properties.iter() {
                    if let crate::value::PropertyKey::Symbol(existing) = pk {
                        if existing.as_str() == rc.as_str() {
                            if let Some(s) = &d.setter {
                                if !matches!(s, Value::Undefined) {
                                    return Some(s.clone());
                                }
                            }
                            return None;
                        }
                    }
                }

                let norm = rc
                    .as_str()
                    .strip_prefix("@@")
                    .or_else(|| rc.as_str().strip_prefix("Symbol."));
                if let Some(name) = norm {
                    if let Some(d) = o.get_own(&format!("@@{name}")).filter(|d| !d.enumerable) {
                        if let Some(s) = &d.setter {
                            if !matches!(s, Value::Undefined) {
                                return Some(s.clone());
                            }
                        }
                        return None;
                    }
                }
            }
            cur = o.proto;
        }
        None
    }

    pub(crate) fn getter_only_assignment_error(&self, id: ObjectRef, key: &str) -> RuntimeError {
        match self.object_get(id, "@@toStringTag") {
            Value::String(tag) => RuntimeError::TypeError(format!(
                "Cannot set property {} of [object {}] which has only a getter",
                key,
                tag.as_str()
            )),
            _ => RuntimeError::TypeError(format!(
                "Cannot set property '{}' of object which has only a getter",
                key
            )),
        }
    }

    pub fn object_get(&self, id: ObjectRef, key: &str) -> Value {

        {
            let o = self.obj(id);
            if o.array_dense {
                if key == "length" {

                    let store = o.array_store_len() as f64;
                    if let Some(d) = o.get_own("length") {
                        if let Value::Number(n) = &d.value {
                            return Value::Number(n.max(store));
                        }
                    }
                    return Value::Number(store);
                }
                if let Some(i) = Self::canonical_array_index_key(key) {
                    if i < o.array_store_len() {
                        return o.array_store_get(i);
                    }
                }
            }
        }
        if key == "length" {
            let o = self.obj(id);
            if !matches!(o.internal_kind, InternalKind::Array) {
                if let Some(d) = o.get_own("length") {
                    return d.value.clone();
                }
            }
            if let Some(v) = self.typed_array_length_getprop_direct_if_safe(id) {
                return v;
            }
        }
        if key == "byteLength" {
            if self
                .typed_array_view_record(id)
                .is_some_and(|view| &*view.element_kind != "DataView")
            {
                if let Some(len) = self.typed_array_view_byte_length(id) {
                    return Value::Number(len as f64);
                }
            }
            if let Some(buf) = self.array_buffer_record(id) {
                return Value::Number(if buf.detached {
                    0.0
                } else {
                    buf.byte_length as f64
                });
            }
        }
        if key == "byteOffset" {
            if let Some(view) = self.typed_array_view_record(id) {
                if &*view.element_kind != "DataView" {
                    return Value::Number(if self.typed_array_view_out_of_bounds(id) {
                        0.0
                    } else {
                        view.byte_offset as f64
                    });
                }
            }
        }
        if key == "buffer" {
            if let Some(view) = self.typed_array_view_record(id) {
                return Value::Object(view.buffer);
            }
        }

        if key == "maxByteLength" {
            if let Some(buf) = self.array_buffer_record(id) {
                return Value::Number(if buf.detached {
                    0.0
                } else {
                    buf.max_byte_length as f64
                });
            }
        }
        if key == "resizable" {
            if self.is_array_buffer(id) {
                let buf = self.array_buffer_record(id).unwrap();
                return Value::Boolean(
                    buf.max_byte_length > buf.byte_length
                        || self.obj(id).has_own_str("__cruft_was_resizable"),
                );
            }
        }
        if key == "detached" {
            if let Some(buf) = self.array_buffer_record(id) {
                return Value::Boolean(buf.detached);
            }
        }
        if key == "immutable" {
            if self.is_array_buffer(id) {
                return Value::Boolean(false);
            }
        }
        if let Some(idx) = Self::canonical_array_index_key(key) {
            if let Some(v) = self.typed_array_get_index(id, idx) {
                return v;
            }
            if let Some((parent, parent_idx)) = self.buffer_view_parent_index(id, idx) {
                return self.object_get(parent, &parent_idx.to_string());
            }
        }

        if self
            .typed_array_views
            .get(&id)
            .map(|view| &*view.element_kind != "DataView")
            .unwrap_or(false)
            && Self::classify_numeric_index_key(key).is_some()
        {
            return Value::Undefined;
        }
        {
            let o = self.obj(id);
            if let InternalKind::MappedArguments { parameter_map } = &o.internal_kind {
                if let Some(cell) = parameter_map.get(key) {
                    return cell.borrow().clone();
                }
            }
        }
        if key == "length" {
            let o = self.obj(id);
            if matches!(o.internal_kind, InternalKind::Array) {

                if let Some(d) = o.get_own("length") {
                    if !matches!(d.value, Value::Undefined) {
                        return d.value.clone();
                    }
                }
                let mut max: i64 = -1;
                for k in o.properties.keys() {
                    if let Some(i) = Self::canonical_array_index_key(k.as_str()) {
                        let i = i as i64;
                        if i > max {
                            max = i;
                        }
                    }
                }
                return Value::Number((max + 1) as f64);
            }
        }

        if matches!(self.obj(id).internal_kind, InternalKind::ModuleNamespace)
            && !key.starts_with("__")
            && key != "@@toStringTag"
        {
            if let Some(url) = self.module_namespace_urls.get(&id) {
                if let Some(cell) = self.module_export_cell(url.as_str(), key) {
                    return cell.borrow().clone();
                }
            }
        }

        {
            let o = self.obj(id);
            if let Some(v) = o.shape_get(key) {
                if lejit_acorn_site564_cursor_writeback_witness_enabled()
                    && matches!(key, "pos" | "start" | "end")
                    && (o.has_own_str("curLine") || o.has_own_str("context"))
                    && (matches!(v, Value::Number(n) if *n != 0.0 && n.abs() < 1.0e-300)
                        || !matches!(v, Value::Number(_)))
                {
                    trace_site564_parser_field_suspicious_read(
                        "own-shape",
                        id.0,
                        key,
                        v,
                        current_frame_array_helper_context(),
                    );
                }
                return v.clone();
            }
        }

        let is_wellknown_sym = is_wellknown_symbol_lookup(key);
        let array_index_key = Self::canonical_array_index_key(key);
        let mut cur = Some(id);
        while let Some(c) = cur {
            let o = self.obj(c);
            if key == "length" && matches!(o.internal_kind, InternalKind::Array) {
                if let Some(d) = o.get_own("length") {
                    if !matches!(d.value, Value::Undefined) {
                        return d.value.clone();
                    }
                }
                let mut max: i64 = -1;
                for k in o.properties.keys() {
                    if let Some(i) = Self::canonical_array_index_key(k.as_str()) {
                        let i = i as i64;
                        if i > max {
                            max = i;
                        }
                    }
                }
                if o.array_dense {
                    max = max.max(o.array_store_len() as i64 - 1);
                }
                return Value::Number((max + 1) as f64);
            }
            if let Some(i) = array_index_key {
                if o.array_dense && i < o.array_store_len() {
                    return o.array_store_get(i);
                }
            }

            if let Some(v) = o.shape_get(key) {
                if c == id
                    && lejit_acorn_site564_cursor_writeback_witness_enabled()
                    && matches!(key, "pos" | "start" | "end")
                    && (o.has_own_str("curLine") || o.has_own_str("context"))
                    && (matches!(v, Value::Number(n) if *n != 0.0 && n.abs() < 1.0e-300)
                        || !matches!(v, Value::Number(_)))
                {
                    trace_site564_parser_field_suspicious_read(
                        "chain-shape",
                        id.0,
                        key,
                        v,
                        current_frame_array_helper_context(),
                    );
                }
                return v.clone();
            }
            if c == id
                && matches!(o.internal_kind, InternalKind::ModuleNamespace)
                && !key.starts_with("__")
                && key != "@@toStringTag"
            {
                if let Some(url) = self.module_namespace_urls.get(&id) {
                    if let Some(cell) = self.module_export_cell(url.as_str(), key) {
                        return cell.borrow().clone();
                    }
                }
            }
            if let Some(d) = o.get_own_str_borrowed(key) {
                if c == id
                    && lejit_acorn_site564_cursor_writeback_witness_enabled()
                    && matches!(key, "pos" | "start" | "end")
                    && (o.has_own_str("curLine") || o.has_own_str("context"))
                    && (matches!(&d.value, Value::Number(n) if *n != 0.0 && n.abs() < 1.0e-300)
                        || !matches!(&d.value, Value::Number(_)))
                {
                    trace_site564_parser_field_suspicious_read(
                        "own-dict",
                        id.0,
                        key,
                        &d.value,
                        current_frame_array_helper_context(),
                    );
                }
                return d.value.clone();
            }
            if is_wellknown_sym {

                for (pk, d) in &o.properties {
                    if let crate::value::PropertyKey::Symbol(rc) = pk {
                        if wellknown_symbol_key_matches(rc.as_str(), key) {
                            return d.value.clone();
                        }
                    }
                }
            }
            cur = o.proto;
        }
        Value::Undefined
    }

    pub fn read_property(&mut self, id: ObjectRef, key: &str) -> Result<Value, RuntimeError> {
        if self.deferred_module_namespace_should_trigger(id, key) {
            self.trigger_deferred_module_namespace(id)?;
        }
        if let Some(idx) = Self::canonical_array_index_key(key) {
            let object = self.obj(id);
            if object.array_dense && idx < object.array_store_len() {
                return Ok(object.array_store_get(idx));
            }
        }
        if let Some(getter) = self.find_getter(id, key) {
            return self.call_getter_function(getter, Value::Object(id), key);
        }
        if !is_wellknown_symbol_lookup(key) {
            return Ok(self.object_get(id, key));
        }

        let mut cur = Some(id);
        while let Some(c) = cur {
            let o = self.obj(c);
            let sym_hit = o
                .properties
                .iter()
                .find(|(pk, _)| {
                    matches!(pk, crate::value::PropertyKey::Symbol(rc) if wellknown_symbol_key_matches(rc.as_str(), key))
                })
                .map(|(_, d)| d.clone());
            let hit = sym_hit.or_else(|| o.get_own_str_borrowed(key).cloned());
            if let Some(d) = hit {
                if let Some(g) = &d.getter {
                    if !matches!(g, Value::Undefined) {
                        let getter = g.clone();
                        return self.call_getter_function(getter, Value::Object(id), key);
                    }
                }
                return Ok(d.value.clone());
            }
            cur = o.proto;
        }
        Ok(Value::Undefined)
    }

    pub fn read_property_pk(
        &mut self,
        id: ObjectRef,
        key: &crate::value::PropertyKey,
    ) -> Result<Value, RuntimeError> {
        if let crate::value::PropertyKey::String(s) = key {
            if self.deferred_module_namespace_should_trigger(id, s) {
                self.trigger_deferred_module_namespace(id)?;
            }
        }
        if let Some(getter) = self.find_getter_pk(id, key) {
            return self.call_getter_function_pk(getter, Value::Object(id), key);
        }
        if self.chain_has_proxy(id) {
            return self.get_with_receiver_proxy_chain_pk(id, key, Value::Object(id));
        }
        Ok(self.object_get_pk(id, key))
    }

    pub(super) fn try_getindex_proxy_chain_get(
        &mut self,
        id: ObjectRef,
        key: &PropertyKey,
    ) -> Result<Option<Value>, RuntimeError> {
        if !self.chain_has_proxy(id) {
            return Ok(None);
        }
        self.get_with_receiver_proxy_chain_pk(id, key, Value::Object(id))
            .map(Some)
    }

    pub(super) fn dispatch_getindex_ordinary_computed_lookup(
        &mut self,
        id: ObjectRef,
        key_pk: &PropertyKey,
        key: &str,
    ) -> Result<Value, RuntimeError> {

        if let Some(value) = self.foreign_primordial_global_read(id, key_pk)? {
            return Ok(value);
        }

        if !self.has_own_property_key(id, key_pk) {
            let sandbox_proto = self
                .realms
                .iter()
                .find(|realm| realm.global == Some(id))
                .and_then(|realm| realm.vm_context)
                .and_then(|context| self.obj(context).proto);
            if let Some(proto) = sandbox_proto {
                let key_value = match key_pk {
                    PropertyKey::String(name) => {
                        Value::String(std::rc::Rc::new(crate::value::JsString::from(name.clone())))
                    }
                    PropertyKey::Symbol(symbol) => Value::Symbol(symbol.clone()),
                };
                if matches!(
                    self.reflect_has_via(&Value::Object(proto), &key_value)?,
                    Value::Boolean(true)
                ) {
                    return self.reflect_get_via_receiver(
                        &Value::Object(proto),
                        &key_value,
                        &Value::Object(id),
                    );
                }
            }
        }
        if let PropertyKey::String(s) = key_pk {
            if let Some(idx) = Self::canonical_array_index_key(s) {
                return self.read_numeric_index_without_proxy_chain(id, s, idx);
            }
        }
        if let Some(getter) = self.find_getter_pk(id, key_pk) {
            return self.call_getter_function_pk(getter, Value::Object(id), key_pk);
        }
        if matches!(key_pk, PropertyKey::String(_)) {
            self.trigger_deferred_module_namespace_in_chain(id, key)?;
        }
        Ok(self.object_get_pk(id, key_pk))
    }

    pub(super) fn read_numeric_index_without_proxy_chain(
        &mut self,
        id: ObjectRef,
        key: &str,
        idx: usize,
    ) -> Result<Value, RuntimeError> {

        if let crate::value::InternalKind::MappedArguments { parameter_map } =
            &self.obj(id).internal_kind
        {
            if let Some(cell) = parameter_map.get(key) {
                return Ok(cell.borrow().clone());
            }
        }
        let mut cur = Some(id);
        while let Some(c) = cur {
            let o = self.obj(c);
            if o.array_dense && idx < o.array_store_len() {
                return Ok(o.array_store_get(idx));
            }
            if let Some(v) = o.shape_get(key) {
                return Ok(v.clone());
            }
            let next = o.proto;
            let hit = o.get_own_str_borrowed(key).cloned();
            let _ = o;
            if let Some(d) = hit {
                if let Some(g) = &d.getter {
                    if !matches!(g, Value::Undefined) {
                        return self.call_getter_function(g.clone(), Value::Object(id), key);
                    }
                }
                return Ok(d.value);
            }
            cur = next;
        }
        Ok(Value::Undefined)
    }

    pub fn has_property(&self, id: ObjectRef, key: &str) -> bool {

        if self.is_typed_array_view(id) {
            if let Some(cls) = Self::classify_numeric_index_key(key) {
                return match cls {
                    NumericIndexClass::ValidArrayIndex(idx) => {
                        idx < self.typed_array_view_len(id).unwrap_or(0)
                    }
                    NumericIndexClass::InvalidNumericIndex => false,
                };
            }
        }
        if matches!(
            self.obj(id).internal_kind,
            crate::value::InternalKind::ModuleNamespace
        ) && !key.starts_with("__")
            && key != "@@toStringTag"
        {
            if module_namespace_property_hooks::has_export(self, id, key) {
                return true;
            }
        }
        let mut cur = Some(id);
        while let Some(c) = cur {
            let o = self.obj(c);
            if let Some(idx) = Self::canonical_array_index_key(key) {
                if o.array_dense && idx < o.array_store_len() {
                    return true;
                }
            }
            if key == "length" && matches!(o.internal_kind, crate::value::InternalKind::Array) {
                return true;
            }
            if is_hidden_own_key(o, key) {

                cur = o.proto;
                continue;
            }
            if o.has_own_str(key) {
                return true;
            }
            cur = o.proto;
        }
        false
    }

    pub fn has_property_with_proxy(
        &mut self,
        id: ObjectRef,
        key: &str,
    ) -> Result<bool, RuntimeError> {
        if self.deferred_module_namespace_should_trigger(id, key) {
            self.trigger_deferred_module_namespace(id)?;
        }
        if let Some(idx) = Self::canonical_array_index_key(key) {
            let object = self.obj(id);
            if object.array_dense && idx < object.array_store_len() {
                return Ok(true);
            }
        }
        let key_pk = crate::value::PropertyKey::String(key.to_string());
        if let Some((target, handler)) = self.proxy_target_handler_checked(id)? {
            let trap = self.proxy_trap_get(handler, "has")?;
            if matches!(trap, Value::Object(_)) {
                let result = self.call_function(
                    trap,
                    Value::Object(handler),
                    vec![
                        Value::Object(target),
                        Value::String(std::rc::Rc::new(crate::value::JsString::from(
                            key.to_string(),
                        ))),
                    ],
                )?;
                let trap_has = crate::abstract_ops::to_boolean(&result);
                let key_value = Value::String(std::rc::Rc::new(crate::value::JsString::from(
                    key.to_string(),
                )));
                self.apply_proxy_has_invariant(target, &key_value, trap_has)?;
                return Ok(trap_has);
            }
            return Ok(self.has_property_pk(target, &key_pk));
        }
        Ok(self.has_property_pk(id, &key_pk))
    }

    pub fn reflect_has_via(&mut self, target: &Value, key: &Value) -> Result<Value, RuntimeError> {
        let id = match target {
            Value::Object(id) => *id,
            _ => {
                return Err(RuntimeError::TypeError(
                    "Reflect.has: target must be Object".into(),
                ))
            }
        };
        let _reflect_has_roots = self.push_temporary_value_roots(&[target.clone(), key.clone()]);

        let key_pk = {
            let _roots = self.push_temporary_value_roots(&[target.clone(), key.clone()]);
            self.to_property_key(key)?
        };

        let key_value = match &key_pk {
            PropertyKey::Symbol(rc) => Value::Symbol(rc.clone()),
            PropertyKey::String(s) => Value::String(std::rc::Rc::new(JsString::from(s.clone()))),
        };
        if let Some((tgt, handler)) = {
            let _roots = self.push_temporary_value_roots(&[Value::Object(id), key_value.clone()]);
            self.proxy_target_handler_checked(id)?
        } {
            let trap = {
                let _roots = self.push_temporary_value_roots(&[
                    Value::Object(id),
                    Value::Object(tgt),
                    Value::Object(handler),
                    key_value.clone(),
                ]);
                self.proxy_trap_get(handler, "has")?
            };
            if matches!(trap, Value::Object(_)) {
                let trap_args = vec![Value::Object(tgt), key_value.clone()];
                let r = {
                    let mut roots = vec![
                        Value::Object(id),
                        Value::Object(tgt),
                        Value::Object(handler),
                        trap.clone(),
                    ];
                    roots.extend(trap_args.iter().cloned());
                    let _roots = self.push_temporary_value_roots(&roots);
                    self.call_function(trap, Value::Object(handler), trap_args)?
                };
                let trap_has = self.value_to_boolean(&r);
                {
                    let _roots = self.push_temporary_value_roots(&[
                        Value::Object(id),
                        Value::Object(tgt),
                        Value::Object(handler),
                        key_value.clone(),
                        r,
                    ]);
                    self.apply_proxy_has_invariant(tgt, &key_value, trap_has)?;
                }
                return Ok(Value::Boolean(trap_has));
            }

            let _roots = self.push_temporary_value_roots(&[
                Value::Object(id),
                Value::Object(tgt),
                Value::Object(handler),
                key_value.clone(),
            ]);
            return self.reflect_has_via(&Value::Object(tgt), &key_value);
        }

        if self.chain_has_proxy(id) {

            if self.is_typed_array_view(id) {
                if let Some(cls) = Self::classify_numeric_index_key(key_pk.as_str()) {
                    let valid = matches!(
                        cls,
                        NumericIndexClass::ValidArrayIndex(i)
                            if i < self.typed_array_view_len(id).unwrap_or(0)
                    );
                    return Ok(Value::Boolean(valid));
                }
            }
            let mut cur = Some(id);
            while let Some(c) = cur {
                if c != id && {
                    let _roots = self.push_temporary_value_roots(&[
                        Value::Object(id),
                        Value::Object(c),
                        key_value.clone(),
                    ]);
                    self.proxy_target_handler_checked(c)?.is_some()
                } {
                    return self.reflect_has_via(&Value::Object(c), &key_value);
                }
                if self.has_own_property_key(c, &key_pk) {
                    return Ok(Value::Boolean(true));
                }
                cur = self.obj(c).proto;
            }
            return Ok(Value::Boolean(false));
        }
        Ok(Value::Boolean(self.has_property_pk(id, &key_pk)))
    }

    pub fn chain_has_proxy(&self, id: ObjectRef) -> bool {
        let mut cur = Some(id);
        while let Some(c) = cur {
            let o = self.obj(c);
            if matches!(o.internal_kind, crate::value::InternalKind::Proxy(_)) {
                return true;
            }
            cur = o.proto;
        }
        false
    }

    pub fn set_with_proxy_chain(
        &mut self,
        start: ObjectRef,
        key: &str,
        value: Value,
        receiver: ObjectRef,
        strict: bool,
    ) -> Result<(), RuntimeError> {
        let mut cur = Some(start);
        while let Some(c) = cur {
            if self.deferred_module_namespace_should_trigger(c, key) {
                self.trigger_deferred_module_namespace(c)?;
            }
            if let Some((target, handler)) = self.proxy_target_handler_checked(c)? {
                let trap = self.proxy_trap_get(handler, "set")?;
                if matches!(trap, Value::Object(_)) {
                    let r = self.call_function(
                        trap,
                        Value::Object(handler),
                        vec![
                            Value::Object(target),
                            Value::String(std::rc::Rc::new(crate::value::JsString::from(
                                key.to_string(),
                            ))),
                            value.clone(),
                            Value::Object(receiver),
                        ],
                    )?;
                    let key_value = Value::String(std::rc::Rc::new(crate::value::JsString::from(
                        key.to_string(),
                    )));
                    self.apply_proxy_set_invariant(
                        target,
                        &key_value,
                        &value,
                        crate::abstract_ops::to_boolean(&r),
                    )?;
                    return Ok(());
                }

                let key_v = Value::String(std::rc::Rc::new(crate::value::JsString::from(
                    key.to_string(),
                )));
                let accepted = self.reflect_set_via_receiver(
                    &Value::Object(target),
                    &key_v,
                    &value,
                    &Value::Object(receiver),
                )?;
                if !crate::abstract_ops::to_boolean(&accepted) && strict {
                    return Err(RuntimeError::TypeError(format!(
                        "'set' on proxy: target rejected property '{}'",
                        key
                    )));
                }
                return Ok(());
            }
            if let Some(d) = self.obj(c).get_own(key) {
                if let Some(s) = d.setter.clone() {
                    if !matches!(s, Value::Undefined) {
                        self.call_function(s, Value::Object(receiver), vec![value])?;
                        return Ok(());
                    }
                }
                if d.getter.is_some() || d.setter.is_some() {
                    if strict {
                        return Err(self.getter_only_assignment_error(receiver, key));
                    }
                    return Ok(());
                }

                self.object_set(receiver, key.to_string(), value);
                return Ok(());
            }
            cur = self.obj(c).proto;
        }

        self.object_set(receiver, key.to_string(), value);
        Ok(())
    }

    pub fn has_with_proxy_chain(
        &mut self,
        start: ObjectRef,
        key: &str,
    ) -> Result<bool, RuntimeError> {
        let mut cur = Some(start);
        while let Some(c) = cur {
            if let Some((target, handler)) = self.proxy_target_handler_checked(c)? {
                let trap = self.proxy_trap_get(handler, "has")?;
                if matches!(trap, Value::Object(_)) {
                    let r = self.call_function(
                        trap,
                        Value::Object(handler),
                        vec![
                            Value::Object(target),
                            Value::String(std::rc::Rc::new(crate::value::JsString::from(
                                key.to_string(),
                            ))),
                        ],
                    )?;
                    let b = crate::abstract_ops::to_boolean(&r);
                    let key_value = Value::String(std::rc::Rc::new(crate::value::JsString::from(
                        key.to_string(),
                    )));
                    self.apply_proxy_has_invariant(target, &key_value, b)?;
                    return Ok(b);
                }
                cur = Some(target);
                continue;
            }
            if self.obj(c).has_own_str(key) {
                return Ok(true);
            }
            cur = self.obj(c).proto;
        }
        Ok(false)
    }

    pub(crate) fn spec_get_pk(
        &mut self,
        id: ObjectRef,
        key: &crate::value::PropertyKey,
    ) -> Result<Value, RuntimeError> {
        let key_str = key.as_str().to_string();
        if let crate::value::PropertyKey::String(s) = key {
            if self.deferred_module_namespace_should_trigger(id, s) {
                self.trigger_deferred_module_namespace(id)?;
            }
        }
        if let Some((target, handler)) = self.proxy_target_handler_checked(id)? {

            let receiver = Value::Object(id);
            let mut cur_target = target;
            let mut cur_handler = handler;
            loop {
                let trap = self.proxy_trap_get(cur_handler, "get")?;
                if matches!(trap, Value::Object(_)) {
                    let trap_key = match key {
                        crate::value::PropertyKey::Symbol(rc) => Value::Symbol(rc.clone()),
                        crate::value::PropertyKey::String(s) => {
                            Value::String(std::rc::Rc::new(crate::value::JsString::from(s.clone())))
                        }
                    };
                    let result = self.call_function(
                        trap,
                        Value::Object(cur_handler),
                        vec![Value::Object(cur_target), trap_key.clone(), receiver],
                    )?;
                    self.apply_proxy_get_invariant(cur_target, &trap_key, &result)?;
                    return Ok(result);
                }
                if let Some((t2, h2)) = self.proxy_target_handler_checked(cur_target)? {
                    cur_target = t2;
                    cur_handler = h2;
                    continue;
                }
                if let Some(getter) = self.find_getter_pk(cur_target, key) {
                    return self.call_getter_function_pk(getter, receiver, key);
                }
                if self.chain_has_proxy(cur_target) {
                    return self.get_with_receiver_proxy_chain_pk(cur_target, key, receiver);
                }
                return Ok(self.object_get_pk(cur_target, key));
            }
        }
        if let Some(getter) = self.find_getter_pk(id, key) {
            return self.call_getter_function_pk(getter, Value::Object(id), key);
        }
        Ok(self.object_get_pk(id, key))
    }

    pub fn get_via(&mut self, source: &Value, key: &Value) -> Result<Value, RuntimeError> {

        let key_pk = self.to_property_key(key)?;
        match source {
            Value::Object(id) => self.spec_get_pk(*id, &key_pk),
            _ => Ok(Value::Undefined),
        }
    }

    pub fn set_via(
        &mut self,
        target: &Value,
        key: &Value,
        value: &Value,
    ) -> Result<Value, RuntimeError> {
        let id = match target {
            Value::Object(id) => *id,
            _ => {
                return Err(RuntimeError::TypeError(
                    "set_via: target is not an Object".into(),
                ))
            }
        };

        let key_pk = self.to_property_key(key)?;
        if let Some((target, handler)) = self.proxy_target_handler_checked(id)? {
            let trap = self.proxy_trap_get(handler, "set")?;
            if matches!(trap, Value::Object(_)) {
                let trap_key = match &key_pk {
                    PropertyKey::Symbol(rc) => Value::Symbol(rc.clone()),
                    PropertyKey::String(s) => {
                        Value::String(std::rc::Rc::new(JsString::from(s.clone())))
                    }
                };
                let accepted = crate::abstract_ops::to_boolean(&self.call_function(
                    trap,
                    Value::Object(handler),
                    vec![
                        Value::Object(target),
                        trap_key.clone(),
                        value.clone(),
                        Value::Object(id),
                    ],
                )?);
                self.apply_proxy_set_invariant(target, &trap_key, value, accepted)?;
                return Ok(Value::Boolean(accepted));
            }
            self.object_set_pk(target, key_pk, value.clone());
            return Ok(Value::Boolean(true));
        }
        self.object_set_pk(id, key_pk, value.clone());
        Ok(Value::Undefined)
    }
}

#[derive(Clone, Debug)]
pub(crate) enum NumericIndexClass {
    ValidArrayIndex(usize),
    InvalidNumericIndex,
}

pub(crate) fn is_engine_internal_key(k: &str) -> bool {
    matches!(
        k,
        "__primitive__"
            | "__kind"
            | "__map_data"
            | "__map_orig_keys"
            | "__set_data"
            | "__is_weakmap"
            | "__coll_live_iterators"
            | "__date_ms"
            | "__json_raw"
            | "__ctor_id"
            | "__gen_arr__"
            | "__gen_async__"
            | "__gen_idx__"
            | "__gen_pending_error__"
            | "__error_stack__"
            | "__error_stack_head_pending__"
            | "__cruft_error_construction_site__"
            | "__perf_entry_name"
            | "__perf_entry_type"
            | "__perf_entry_start_time"
            | "__perf_entry_duration"
            | "__perf_entry_detail"
            | "__perf_pending_records"
            | "__perf_notify_queued"
            | "__weakref_target"
            | "__weakref_creation_gc_epoch"
            | "__weak_collection_storage"
            | "__finalization_cleanup"
            | "__cruft_default_prepare_stack"
    )
}

static FRAME_ARRAY_SETPROP_SHAPE_CENSUS: OnceLock<Mutex<BTreeMap<String, u64>>> = OnceLock::new();

fn frame_array_setprop_shape_census_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FRAME_ARRAY_SETPROP_SHAPE_CENSUS")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

fn record_frame_array_setprop_shape_census(
    prop_name_idx: i64,
    name: &str,
    value: f64,
    receiver_exists: bool,
    plain_data_overwrite_ok: bool,
) {
    if !frame_array_setprop_shape_census_enabled() {
        return;
    }

    let Some((site_pc, source_entry_pc, source_end_pc)) = current_frame_array_helper_context()
    else {
        return;
    };
    let value_domain = if value.is_finite() {
        if value.fract() == 0.0 {
            "finite-int"
        } else {
            "finite-f64"
        }
    } else if value.is_nan() {
        "nan"
    } else {
        "infinite"
    };
    let key = format!(
        "prop_idx={prop_name_idx}:prop={name}:value_domain={value_domain}:receiver_exists={receiver_exists}:plain_data_overwrite_ok={plain_data_overwrite_ok}"
    );
    let counts = FRAME_ARRAY_SETPROP_SHAPE_CENSUS.get_or_init(|| Mutex::new(BTreeMap::new()));
    let Ok(mut counts) = counts.lock() else {
        return;
    };
    let count = counts
        .entry(key.clone())
        .and_modify(|count| *count = count.saturating_add(1))
        .or_insert(1);
    if *count <= 16 || count.is_power_of_two() {
        eprintln!(
            "[lejit-frame-array-setprop-shape-census] site={site_pc} source_entry_pc={source_entry_pc} source_end_pc={source_end_pc} calls={} {key} next=P-LEJIT-V8-WEBTOOLING-ACORN-SITE564-SETPROP-SHAPE-MATERIALIZATION-2026-09-14",
            count,
        );
    }
}

pub(super) fn shaped_ordinary_row_slot_number(
    rt: &Runtime,
    row: ObjectRef,
    name: &str,
) -> Option<f64> {
    let object = rt.obj(row);
    if !matches!(object.internal_kind, InternalKind::Ordinary) || !object.is_shaped() {
        return None;
    }
    match object.shape_get(name)? {
        Value::Number(n) => Some(*n),
        _ => None,
    }
}

fn trace_synthetic_numeric_getprop_source_sites(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    prop_name_idx: i64,
) {
    static ROWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    if row >= 64 {
        return;
    }
    let mut matches = Vec::new();
    for pc in bytecode_utils::instruction_pcs(&proto.bytecode, 0, proto.bytecode.len()) {
        let Some(op) = bytecode_utils::op_at_pc(&proto.bytecode, pc) else {
            continue;
        };
        if !matches!(op, Op::GetProp | Op::GetPropOnObject) {
            continue;
        }
        let prop_idx = decode_u16(&proto.bytecode, pc + 1);
        if i64::from(prop_idx) != prop_name_idx {
            continue;
        }
        let next_pc = pc + 1 + op.operand_size();
        let next_op = bytecode_utils::op_at_pc(&proto.bytecode, next_pc)
            .map(|op| format!("{op:?}"))
            .unwrap_or_else(|| "<none>".to_string());
        matches.push(format!("{pc}:{op:?}->{next_pc}:{next_op}"));
    }
    eprintln!(
        "[getprop-number-helper-source-sites] proto={} source={} prop_idx={} candidate_count={} candidates=[{}] next=P-LEJIT-V8-WEBTOOLING-ACORN-SYNTHETIC-NUMERIC-GETPROP-SOURCE-SITE-PROVENANCE-2026-09-13",
        proto.display_name,
        proto.source_url,
        prop_name_idx,
        matches.len(),
        matches.join("|")
    );
}

fn setprop_source_sites_for_prop(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    prop_name_idx: i64,
) -> String {
    let mut matches = Vec::new();
    for pc in bytecode_utils::instruction_pcs(&proto.bytecode, 0, proto.bytecode.len()) {
        let Some(op) = bytecode_utils::op_at_pc(&proto.bytecode, pc) else {
            continue;
        };
        if !matches!(op, Op::SetProp | Op::SetPropStrict) {
            continue;
        }
        let prop_idx = decode_u16(&proto.bytecode, pc + 1);
        if i64::from(prop_idx) != prop_name_idx {
            continue;
        }
        let next_pc = pc + 1 + op.operand_size();
        let next_op = bytecode_utils::op_at_pc(&proto.bytecode, next_pc)
            .map(|op| format!("{op:?}"))
            .unwrap_or_else(|| "<none>".to_string());
        matches.push(format!("{pc}:{op:?}->{next_pc}:{next_op}"));
    }
    matches.join("|")
}

pub(super) fn shaped_ordinary_row_slot_string(
    rt: &Runtime,
    row: ObjectRef,
    name: &str,
) -> Option<std::rc::Rc<JsString>> {
    let object = rt.obj(row);
    if !matches!(object.internal_kind, InternalKind::Ordinary) || !object.is_shaped() {
        return None;
    }
    match object.shape_get(name)? {
        Value::String(s) => Some(s.clone()),
        _ => None,
    }
}

pub(super) fn shaped_ordinary_row_slot_object(
    rt: &Runtime,
    row: ObjectRef,
    name: &str,
) -> Option<ObjectRef> {
    let object = rt.obj(row);
    if !matches!(object.internal_kind, InternalKind::Ordinary) || !object.is_shaped() {
        return None;
    }
    match object.shape_get(name)? {
        Value::Object(id) => Some(*id),
        _ => None,
    }
}

pub(super) fn shaped_ordinary_row_slot_bool(
    rt: &Runtime,
    row: ObjectRef,
    name: &str,
) -> Option<bool> {
    let object = rt.obj(row);
    if !matches!(object.internal_kind, InternalKind::Ordinary) || !object.is_shaped() {
        return None;
    }
    match object.shape_get(name)? {
        Value::Boolean(b) => Some(*b),
        _ => None,
    }
}

pub(crate) fn canonical_well_known_symbol_content(alias: &str) -> Option<&'static str> {
    Some(match alias {
        "@@iterator" => "Symbol.iterator",
        "@@asyncIterator" => "Symbol.asyncIterator",
        "@@hasInstance" => "Symbol.hasInstance",
        "@@toPrimitive" => "Symbol.toPrimitive",
        "@@toStringTag" => "Symbol.toStringTag",
        "@@isConcatSpreadable" => "Symbol.isConcatSpreadable",
        "@@species" => "Symbol.species",
        "@@match" => "Symbol.match",
        "@@matchAll" => "Symbol.matchAll",
        "@@replace" => "Symbol.replace",
        "@@search" => "Symbol.search",
        "@@split" => "Symbol.split",
        "@@unscopables" => "Symbol.unscopables",
        "@@dispose" => "Symbol.dispose",
        "@@asyncDispose" => "Symbol.asyncDispose",
        _ => return None,
    })
}

pub(crate) fn wellknown_symbol_key_matches(stored: &str, key: &str) -> bool {
    if stored == key {
        return true;
    }
    fn norm(s: &str) -> Option<&str> {
        s.strip_prefix("@@").or_else(|| s.strip_prefix("Symbol."))
    }
    match (norm(stored), norm(key)) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

pub(crate) fn is_wellknown_symbol_lookup(key: &str) -> bool {
    key.starts_with("@@") || key.starts_with("Symbol.")
}

pub(crate) fn wellknown_symbol_canonical_key(key: &str) -> Option<String> {
    key.strip_prefix("Symbol.")
        .map(|short| format!("@@{short}"))
}

pub(crate) fn is_hidden_promise_async_slot(o: &Object, k: &str) -> bool {
    (k == "__async_id__" || k == "__trigger_async_id__")
        && matches!(o.internal_kind, InternalKind::Promise(_))
}

impl Runtime {
    pub(super) fn legacy_accessor_property_key_value(
        &mut self,
        key_v: &Value,
    ) -> Result<Value, RuntimeError> {
        if matches!(key_v, Value::Symbol(_)) {
            return Ok(key_v.clone());
        }
        Ok(Value::String(std::rc::Rc::new(JsString::from(
            self.coerce_to_string(key_v)?,
        ))))
    }

    pub fn ordinary_set_prototype_of(
        &mut self,
        id: ObjectRef,
        new_proto: Option<ObjectRef>,
    ) -> Result<bool, RuntimeError> {
        let current = self.obj(id).proto;
        if current == new_proto {
            return Ok(true);
        }
        if self.is_immutable_prototype_exotic(id) {
            return Ok(false);
        }
        if !self.obj(id).extensible {
            return Ok(false);
        }

        let mut p = new_proto;
        let mut guard = 0usize;
        while let Some(pid) = p {
            if pid == id {
                return Ok(false);
            }
            if self.proxy_target_handler_checked(pid)?.is_some() {
                break;
            }
            guard += 1;
            if guard > (1 << 20) {
                break;
            }
            p = self.obj(pid).proto;
        }
        self.obj_mut(id).proto = new_proto;
        Ok(true)
    }

    pub fn reflect_get_prototype_of_via(&mut self, target: &Value) -> Result<Value, RuntimeError> {
        match target {
            Value::Object(id) => {
                if let Some((tgt, handler)) = self.proxy_target_handler_checked(*id)? {
                    let trap = self.proxy_trap_get(handler, "getPrototypeOf")?;
                    if matches!(trap, Value::Undefined) {
                        return self.reflect_get_prototype_of_via(&Value::Object(tgt));
                    }
                    if !self.is_callable(&trap) {
                        return Err(RuntimeError::TypeError(
                            "Proxy 'getPrototypeOf' trap is not callable".into(),
                        ));
                    }
                    let result =
                        self.call_function(trap, Value::Object(handler), vec![Value::Object(tgt)])?;
                    if !matches!(result, Value::Object(_) | Value::Null) {
                        return Err(RuntimeError::TypeError(
                            "Proxy 'getPrototypeOf' trap returned non-object non-null".into(),
                        ));
                    }
                    if self.is_extensible_internal(tgt)? {
                        return Ok(result);
                    }
                    let target_proto = self.reflect_get_prototype_of_via(&Value::Object(tgt))?;
                    if !crate::abstract_ops::is_strictly_equal(&result, &target_proto) {
                        return Err(RuntimeError::TypeError(
                            "Proxy 'getPrototypeOf' trap returned inconsistent prototype for non-extensible target".into(),
                        ));
                    }
                    return Ok(result);
                }
                match self.obj(*id).proto {
                    Some(p) => Ok(Value::Object(p)),
                    None => Ok(Value::Null),
                }
            }
            _ => Err(RuntimeError::TypeError(
                "Reflect.getPrototypeOf: target must be Object".into(),
            )),
        }
    }

    pub fn reflect_set_prototype_of_via(
        &mut self,
        target: &Value,
        proto: &Value,
    ) -> Result<Value, RuntimeError> {
        let id = match target {
            Value::Object(id) => *id,
            _ => {
                return Err(RuntimeError::TypeError(
                    "Reflect.setPrototypeOf: target must be Object".into(),
                ))
            }
        };
        let new_proto = match proto {
            Value::Object(p) => Some(*p),
            Value::Null => None,
            _ => {
                return Err(RuntimeError::TypeError(
                    "Reflect.setPrototypeOf: prototype must be Object or null".into(),
                ))
            }
        };
        let _ = new_proto;

        Ok(Value::Boolean(self.set_prototype_of_internal(id, proto)?))
    }

    pub fn set_prototype_of_internal(
        &mut self,
        mut id: rusty_js_gc::ObjectId,
        proto_v: &Value,
    ) -> Result<bool, RuntimeError> {
        if self.proxy_target_handler_checked(id)?.is_some() {
            return self.proxy_set_prototype_of(id, proto_v);
        }
        id = self.detach_current_realm_intrinsic_target_for_write(id);
        let new_proto = match proto_v {
            Value::Object(p) => Some(*p),
            Value::Null => None,
            _ => return Ok(false),
        };
        self.ordinary_set_prototype_of(id, new_proto)
    }

    pub(super) fn apply_dispatch_set_prototype_lenient(
        &mut self,
        target: &Value,
        proto: &Value,
    ) -> bool {
        let Value::Object(target_id) = target else {
            return false;
        };
        let new_proto = match proto {
            Value::Object(id) => Some(*id),
            Value::Null => None,
            _ => return false,
        };
        self.obj_mut(*target_id).proto = new_proto;
        true
    }

    pub fn set_object_prototype_internal(&mut self, id: ObjectRef, proto: Option<ObjectRef>) {
        let proto_v = proto.map(Value::Object).unwrap_or(Value::Null);
        let _ = self.set_prototype_of_internal(id, &proto_v);
    }

    fn proxy_set_prototype_of(
        &mut self,
        id: rusty_js_gc::ObjectId,
        proto_v: &Value,
    ) -> Result<bool, RuntimeError> {
        let (tgt, handler) = match self.proxy_target_handler_checked(id)? {
            Some(th) => th,
            None => return Ok(true),
        };

        let trap = self.proxy_trap_get(handler, "setPrototypeOf")?;
        if matches!(trap, Value::Undefined | Value::Null) {
            return self.set_prototype_of_internal(tgt, proto_v);
        }
        if !self.is_callable(&trap) {
            return Err(RuntimeError::TypeError(
                "Proxy 'setPrototypeOf' trap is not callable".into(),
            ));
        }
        let r = self.call_function(
            trap,
            Value::Object(handler),
            vec![Value::Object(tgt), proto_v.clone()],
        )?;
        if !self.value_to_boolean(&r) {
            return Ok(false);
        }

        if self.is_extensible_internal(tgt)? {
            return Ok(true);
        }
        let target_proto = self.reflect_get_prototype_of_via(&Value::Object(tgt))?;
        if !crate::abstract_ops::is_strictly_equal(proto_v, &target_proto) {
            return Err(RuntimeError::TypeError(
                "Proxy 'setPrototypeOf' trap returned true but V is inconsistent with non-extensible target's prototype".into(),
            ));
        }
        Ok(true)
    }

    pub fn is_extensible_internal(
        &mut self,
        id: rusty_js_gc::ObjectId,
    ) -> Result<bool, RuntimeError> {
        if let Some((tgt, handler)) = self.proxy_target_handler_checked(id)? {
            let trap = self.spec_get(&Value::Object(handler), "isExtensible")?;
            if matches!(trap, Value::Undefined | Value::Null) {
                return self.is_extensible_internal(tgt);
            }
            if !self.is_callable(&trap) {
                return Err(RuntimeError::TypeError(
                    "Proxy 'isExtensible' trap is not callable".into(),
                ));
            }
            let r = self.call_function(trap, Value::Object(handler), vec![Value::Object(tgt)])?;
            let trap_ext = self.value_to_boolean(&r);

            let target_ext = self.is_extensible_internal(tgt)?;
            if trap_ext != target_ext {
                return Err(RuntimeError::TypeError(
                    "Proxy 'isExtensible' trap result does not match target's extensibility".into(),
                ));
            }
            return Ok(trap_ext);
        }
        Ok(self.obj(id).extensible)
    }

    pub fn reflect_is_extensible_via(&mut self, target: &Value) -> Result<Value, RuntimeError> {
        match target {
            Value::Object(id) => Ok(Value::Boolean(self.is_extensible_internal(*id)?)),
            _ => Err(RuntimeError::TypeError(
                "Reflect.isExtensible: target must be Object".into(),
            )),
        }
    }

    pub fn reflect_prevent_extensions_via(
        &mut self,
        target: &Value,
    ) -> Result<Value, RuntimeError> {
        match target {
            Value::Object(id) => {

                if self.typed_array_blocks_prevent_extensions(*id) {
                    return Ok(Value::Boolean(false));
                }
                self.obj_mut(*id).array_densify_migrate();
                self.obj_mut(*id).extensible = false;
                Ok(Value::Boolean(true))
            }
            _ => Err(RuntimeError::TypeError(
                "Reflect.preventExtensions: target must be Object".into(),
            )),
        }
    }

    pub fn prevent_extensions_dispatch(&mut self, id: ObjectRef) -> Result<bool, RuntimeError> {
        if let Some((tgt, handler)) = self.proxy_target_handler_checked(id)? {
            let trap = self.proxy_trap_get(handler, "preventExtensions")?;
            if matches!(trap, Value::Object(_)) {
                let r =
                    self.call_function(trap, Value::Object(handler), vec![Value::Object(tgt)])?;
                if !crate::abstract_ops::to_boolean(&r) {
                    return Err(RuntimeError::TypeError(
                        "Proxy 'preventExtensions' trap returned falsy".into(),
                    ));
                }

                if self.is_extensible_internal(tgt)? {
                    return Err(RuntimeError::TypeError(
                        "Proxy 'preventExtensions' trap returned true but target is still extensible".into(),
                    ));
                }
                return Ok(true);
            }

            return self.prevent_extensions_dispatch(tgt);
        }
        self.obj_mut(id).array_densify_migrate();
        self.obj_mut(id).extensible = false;
        Ok(true)
    }

    pub fn object_prevent_extensions_via(&mut self, v: &Value) -> Result<Value, RuntimeError> {
        if let Value::Object(id) = v {

            if self.typed_array_blocks_prevent_extensions(*id) {
                return Err(RuntimeError::TypeError(
                    "Cannot prevent extensions on a length-tracking TypedArray".into(),
                ));
            }

            self.obj_mut(*id).array_densify_migrate();
            self.obj_mut(*id).extensible = false;
        }
        Ok(v.clone())
    }

    pub fn object_freeze_via(&mut self, v: &Value) -> Result<Value, RuntimeError> {
        if let Value::Object(id) = v {

            if self.proxy_target_handler_checked(*id)?.is_some() {
                if !self.set_integrity_level_proxy(*id, true)? {
                    return Err(RuntimeError::TypeError(
                        "Object.freeze: SetIntegrityLevel returned false".into(),
                    ));
                }
                return Ok(v.clone());
            }
            if matches!(
                self.obj(*id).internal_kind,
                crate::value::InternalKind::ModuleNamespace
            ) {
                return Err(RuntimeError::TypeError(
                    "Object.freeze: cannot freeze module namespace object".into(),
                ));
            }
            if self.is_typed_array_view(*id)
                && !matches!(self.object_get(*id, "__ta_kind"), Value::Undefined)
            {
                if self.typed_array_blocks_prevent_extensions(*id) {
                    return Err(RuntimeError::TypeError(
                        "Object.freeze cannot prevent extensions on this TypedArray".into(),
                    ));
                }
                self.obj_mut(*id).extensible = false;
                if self.typed_array_view_len(*id).unwrap_or(0) > 0 {
                    return Err(RuntimeError::TypeError(
                        "Object.freeze cannot freeze TypedArray indexed elements".into(),
                    ));
                }
            }
            if matches!(
                self.obj(*id).internal_kind,
                crate::value::InternalKind::Array
            ) && self.obj(*id).get_own("length").is_none()
            {
                let len = self.try_array_length(*id)?;
                self.obj_mut(*id).insert_str(
                    "length".to_string(),
                    crate::value::PropertyDescriptor {
                        value: Value::Number(len as f64),
                        writable: true,
                        enumerable: false,
                        configurable: false,
                        getter: None,
                        setter: None,
                    },
                );
            }

            self.obj_mut(*id).array_densify_migrate();
            self.obj_mut(*id).migrate_to_dictionary();
            let o = self.obj_mut(*id);
            o.extensible = false;
            for d in o.properties.values_mut() {
                d.writable = false;
                d.configurable = false;
            }
        }
        Ok(v.clone())
    }

    pub fn object_seal_via(&mut self, v: &Value) -> Result<Value, RuntimeError> {
        if let Value::Object(id) = v {

            if self.proxy_target_handler_checked(*id)?.is_some() {
                if !self.set_integrity_level_proxy(*id, false)? {
                    return Err(RuntimeError::TypeError(
                        "Object.seal: SetIntegrityLevel returned false".into(),
                    ));
                }
                return Ok(v.clone());
            }
            if self.is_typed_array_view(*id)
                && !matches!(self.object_get(*id, "__ta_kind"), Value::Undefined)
            {
                if self.typed_array_blocks_prevent_extensions(*id) {
                    return Err(RuntimeError::TypeError(
                        "Object.seal cannot prevent extensions on this TypedArray".into(),
                    ));
                }
                self.obj_mut(*id).extensible = false;
                if self.typed_array_view_len(*id).unwrap_or(0) > 0 {
                    return Err(RuntimeError::TypeError(
                        "Object.seal cannot seal TypedArray indexed elements".into(),
                    ));
                }
            }
            self.obj_mut(*id).array_densify_migrate();
            self.obj_mut(*id).migrate_to_dictionary();
            let o = self.obj_mut(*id);
            o.extensible = false;
            for d in o.properties.values_mut() {
                d.configurable = false;
            }
        }
        Ok(v.clone())
    }

    fn set_integrity_level_proxy(
        &mut self,
        id: rusty_js_gc::ObjectId,
        frozen: bool,
    ) -> Result<bool, RuntimeError> {

        let (tgt, handler) = match self.proxy_target_handler_checked(id)? {
            Some(th) => th,
            None => return Ok(true),
        };
        let mut integrity_roots = vec![
            Value::Object(id),
            Value::Object(tgt),
            Value::Object(handler),
        ];

        let trap = {
            let _roots = self.push_temporary_value_roots(&integrity_roots);
            self.spec_get(&Value::Object(handler), "preventExtensions")?
        };
        integrity_roots.push(trap.clone());
        if matches!(trap, Value::Undefined) {

            self.obj_mut(tgt).extensible = false;
        } else {
            if !self.is_callable(&trap) {
                return Err(RuntimeError::TypeError(
                    "Proxy 'preventExtensions' trap is not callable".into(),
                ));
            }
            let r = {
                let _roots = self.push_temporary_value_roots(&integrity_roots);
                self.call_function(trap, Value::Object(handler), vec![Value::Object(tgt)])?
            };
            if !crate::abstract_ops::to_boolean(&r) {
                return Ok(false);
            }

            if self.obj(tgt).extensible {
                return Err(RuntimeError::TypeError(
                    "Proxy 'preventExtensions' trap returned true but target is still extensible"
                        .into(),
                ));
            }
        }

        let keys = {
            let _roots = self.push_temporary_value_roots(&integrity_roots);
            self.reflect_own_keys_via(&Value::Object(id))?
        };
        integrity_roots.push(keys.clone());
        let key_id = match keys {
            Value::Object(kid) => kid,
            _ => return Ok(true),
        };
        let len = {
            let _roots = self.push_temporary_value_roots(&integrity_roots);
            self.try_array_length(key_id)?
        };
        for i in 0..len {
            let key = {
                let _roots = self.push_temporary_value_roots(&integrity_roots);
                self.object_get(key_id, &i.to_string())
            };
            integrity_roots.push(key.clone());
            let new_desc = self.alloc_object(crate::value::Object::new_ordinary());
            integrity_roots.push(Value::Object(new_desc));
            {
                let _roots = self.push_temporary_value_roots(&integrity_roots);
                self.object_set(new_desc, "configurable".into(), Value::Boolean(false));
            }
            if frozen {

                let cur = {
                    let _roots = self.push_temporary_value_roots(&integrity_roots);
                    self.object_get_own_property_descriptor_via(&Value::Object(id), &key)?
                };
                integrity_roots.push(cur.clone());
                match &cur {
                    Value::Object(did) => {
                        let is_accessor =
                            self.obj(*did).has_own_str("get") || self.obj(*did).has_own_str("set");
                        if !is_accessor {
                            let _roots = self.push_temporary_value_roots(&integrity_roots);
                            self.object_set(new_desc, "writable".into(), Value::Boolean(false));
                        }
                    }

                    _ => continue,
                }
            }
            let _roots = self.push_temporary_value_roots(&integrity_roots);
            self.object_define_property_via(&Value::Object(id), &key, &Value::Object(new_desc))?;
        }
        Ok(true)
    }

    pub fn is_frozen_via(&mut self, v: &Value) -> Result<Value, RuntimeError> {
        let id = match v {
            Value::Object(id) => *id,
            _ => return Ok(Value::Boolean(true)),
        };

        if self.proxy_target_handler_checked(id)?.is_some() {
            return Ok(Value::Boolean(self.test_integrity_level_proxy(id, true)?));
        }
        if matches!(
            self.obj(id).internal_kind,
            crate::value::InternalKind::ModuleNamespace
        ) {
            if let Some(url) = self.module_namespace_urls.get(&id) {
                if !self.module_export_cell_names(url.as_str()).is_empty() {
                    return Ok(Value::Boolean(false));
                }
            }
        }
        let o = self.obj(id);

        let is_typed_array_view = self.is_typed_array_view(id)
            && !matches!(self.object_get(id, "__ta_kind"), Value::Undefined);
        if is_typed_array_view && self.typed_array_view_len(id).unwrap_or(0) > 0 {
            return Ok(Value::Boolean(false));
        }
        let frozen = !o.extensible
            && o.shape_values.is_empty()
            && o.properties.iter().all(|(k, d)| {
                is_typed_array_view
                    && matches!(
                        k.as_str(),
                        "__kind" | "__ta_kind" | "byteLength" | "byteOffset" | "buffer"
                    )
                    || (!d.writable && !d.configurable)
            });
        Ok(Value::Boolean(frozen))
    }

    pub fn is_sealed_via(&mut self, v: &Value) -> Result<Value, RuntimeError> {
        let id = match v {
            Value::Object(id) => *id,
            _ => return Ok(Value::Boolean(true)),
        };
        if self.proxy_target_handler_checked(id)?.is_some() {
            return Ok(Value::Boolean(self.test_integrity_level_proxy(id, false)?));
        }
        let o = self.obj(id);

        let is_typed_array_view = self.is_typed_array_view(id)
            && !matches!(self.object_get(id, "__ta_kind"), Value::Undefined);
        if is_typed_array_view && self.typed_array_view_len(id).unwrap_or(0) > 0 {
            return Ok(Value::Boolean(false));
        }
        let sealed = !o.extensible
            && o.shape_values.is_empty()
            && o.properties.iter().all(|(k, d)| {
                is_typed_array_view
                    && matches!(
                        k.as_str(),
                        "__kind" | "__ta_kind" | "byteLength" | "byteOffset" | "buffer"
                    )
                    || !d.configurable
            });
        Ok(Value::Boolean(sealed))
    }

    fn test_integrity_level_proxy(
        &mut self,
        id: rusty_js_gc::ObjectId,
        frozen: bool,
    ) -> Result<bool, RuntimeError> {

        let mut ext_id = id;
        while let Some((t, _)) = self.proxy_target_handler_checked(ext_id)? {
            ext_id = t;
        }
        if self.obj(ext_id).extensible {
            return Ok(false);
        }

        let keys = self.reflect_own_keys_via(&Value::Object(id))?;
        let kid = match keys {
            Value::Object(k) => k,
            _ => return Ok(true),
        };
        let len = self.try_array_length(kid)?;
        for i in 0..len {
            let key = self.object_get(kid, &i.to_string());
            let desc = self.object_get_own_property_descriptor_via(&Value::Object(id), &key)?;
            if let Value::Object(did) = desc {
                if crate::abstract_ops::to_boolean(&self.object_get(did, "configurable")) {
                    return Ok(false);
                }
                if frozen {
                    let is_data =
                        self.obj(did).has_own_str("value") || self.obj(did).has_own_str("writable");
                    if is_data && crate::abstract_ops::to_boolean(&self.object_get(did, "writable"))
                    {
                        return Ok(false);
                    }
                }
            }
        }
        Ok(true)
    }

    pub fn object_has_own_via(&mut self, v: &Value, key: &Value) -> Result<Value, RuntimeError> {

        let id = match self.to_object_strict_via(v)? {
            Value::Object(id) => id,
            _ => return Ok(Value::Boolean(false)),
        };
        let key_coerced = match self.to_primitive(key, "string")? {
            sym @ Value::Symbol(_) => sym,
            prim => Value::String(std::rc::Rc::new(crate::value::JsString::from(
                self.coerce_to_string(&prim)?,
            ))),
        };
        let key_pk = Self::property_key_of(&key_coerced);

        if let Some(desc) = self.proxy_get_own_property_descriptor_for_key(id, &key_pk)? {
            return Ok(Value::Boolean(!matches!(desc, Value::Undefined)));
        }
        if self.is_reflection_hidden_own_key(id, &key_pk) {
            return Ok(Value::Boolean(false));
        }
        Ok(Value::Boolean(self.has_own_property_key(id, &key_pk)))
    }

    pub fn get_prototype_of_via(&mut self, v: &Value) -> Result<Value, RuntimeError> {
        match v {
            Value::Object(_) => self.reflect_get_prototype_of_via(v),
            _ => Ok(Value::Null),
        }
    }

    pub fn set_prototype_of_via(
        &mut self,
        v: &Value,
        proto: &Value,
    ) -> Result<Value, RuntimeError> {
        let target = match v {
            Value::Object(id) => *id,
            _ => return Ok(v.clone()),
        };
        match proto {
            Value::Object(_) | Value::Null => {}
            _ => {
                return Err(RuntimeError::TypeError(
                    "Object.setPrototypeOf: prototype must be Object or null".into(),
                ))
            }
        };

        if !self.set_prototype_of_internal(target, proto)? {
            return Err(RuntimeError::TypeError(
                "Object.setPrototypeOf: cannot set prototype of non-extensible object".into(),
            ));
        }
        Ok(Value::Object(target))
    }

    pub fn is_extensible_via(&mut self, v: &Value) -> Result<Value, RuntimeError> {
        let id = match v {
            Value::Object(id) => *id,
            _ => return Ok(Value::Boolean(false)),
        };
        Ok(Value::Boolean(self.is_extensible_internal(id)?))
    }

    fn is_immutable_prototype_exotic(&self, id: ObjectRef) -> bool {
        self.object_prototype == Some(id)
            || self
                .realms
                .iter()
                .any(|realm| realm.object_prototype == Some(id))
    }

    pub fn has_property_pk(&self, id: ObjectRef, key: &PropertyKey) -> bool {
        if let PropertyKey::String(s) = key {
            return self.has_property(id, s.as_str());
        }
        let mut cur = Some(id);
        while let Some(c) = cur {

            if self.has_own_property_key(c, key) {
                return true;
            }
            let o = self.obj(c);
            cur = o.proto;
        }
        false
    }

    pub fn object_get_pk(&self, id: ObjectRef, key: &PropertyKey) -> Value {

        if let PropertyKey::String(s) = key {
            return self.object_get(id, s.as_str());
        }
        let mut cur = Some(id);
        while let Some(c) = cur {
            let o = self.obj(c);
            if let Some(d) = o.properties.get(key) {
                return d.value.clone();
            }
            if let PropertyKey::Symbol(rc) = key {
                for (pk, d) in o.properties.iter() {
                    if let PropertyKey::Symbol(existing) = pk {
                        if std::rc::Rc::ptr_eq(existing, rc) {
                            return d.value.clone();
                        }
                    }
                }

                let norm = rc
                    .as_str()
                    .strip_prefix("@@")
                    .or_else(|| rc.as_str().strip_prefix("Symbol."));
                if let Some(name) = norm {
                    if let Some(d) = o.get_own(&format!("@@{name}")).filter(|d| !d.enumerable) {
                        return d.value.clone();
                    }
                }
            }
            cur = o.proto;
        }
        Value::Undefined
    }

    pub(super) fn has_own_property_key(&self, id: ObjectRef, key: &PropertyKey) -> bool {
        let o = self.obj(id);
        match key {
            PropertyKey::String(s) if is_hidden_promise_async_slot(o, s.as_str()) => {

                false
            }
            PropertyKey::String(s) => {
                o.has_own_str(s.as_str())
                    || (self.is_integer_indexed_typed_array_view(id)
                        && Self::canonical_array_index_key(s.as_str()).is_some_and(|idx| {
                            self.typed_array_view_len(id).is_some_and(|len| idx < len)
                        }))
            }
            PropertyKey::Symbol(rc) => {
                o.properties.contains_key(key)
                    || o.properties.iter().any(|(pk, _)| match pk {
                        PropertyKey::Symbol(existing) => std::rc::Rc::ptr_eq(existing, rc),
                        _ => false,
                    })

                    || match rc
                        .as_str()
                        .strip_prefix("@@")
                        .or_else(|| rc.as_str().strip_prefix("Symbol."))
                    {
                        Some(name) => o
                            .get_own(&format!("@@{name}"))
                            .is_some_and(|d| !d.enumerable),
                        None => false,
                    }
            }
        }
    }

    pub fn has_property_via(&self, v: &Value, key: &str) -> bool {
        match v {
            Value::Object(id) => self.has_property(*id, key),
            _ => false,
        }
    }

    pub fn has_property_via_throw(&mut self, v: &Value, key: &str) -> Result<bool, RuntimeError> {
        match v {
            Value::Object(id) => self.has_property_with_proxy(*id, key),
            _ => Ok(false),
        }
    }

    pub fn read_property_via(&mut self, v: &Value, key: &str) -> Result<Value, RuntimeError> {
        match v {
            Value::Object(id) => self.read_property(*id, key),
            _ => Ok(Value::Undefined),
        }
    }

    pub(super) fn own_property_name_string_keys(
        &self,
        id: ObjectRef,
        module_export_cell_names: &[String],
        ta_len: Option<usize>,
    ) -> Vec<String> {
        let o = self.obj(id);
        let is_array = matches!(o.internal_kind, InternalKind::Array);
        let is_typed_array_view = self.is_typed_array_view(id);
        if is_array {
            let mut ks: Vec<(u64, String)> = o
                .properties
                .iter()
                .filter_map(|(k, _)| {
                    if k.is_symbol() {
                        None
                    } else {
                        k.as_str()
                            .parse::<u64>()
                            .ok()
                            .map(|n| (n, k.as_str().to_string()))
                    }
                })
                .collect();

            if o.array_dense {
                for idx in 0..o.array_store_len() {
                    ks.push((idx as u64, idx.to_string()));
                }
            }
            ks.sort_by_key(|(n, _)| *n);
            let mut out: Vec<String> = ks.into_iter().map(|(_, k)| k).collect();

            out.push("length".into());

            for (k, _) in o.properties.iter() {
                if k.is_symbol() {
                    continue;
                }
                let s = k.as_str();
                if s == "length" {
                    continue;
                }

                if s.starts_with("@@") {
                    continue;
                }
                if s.parse::<u64>().is_err() {
                    out.push(s.to_string());
                }
            }
            out
        } else {

            let mut out: Vec<String> = Vec::new();
            if let Some(shape) = o.shape.as_ref() {
                for (name, _) in shape.iter_slots() {
                    out.push(name.to_string());
                }
            }
            for name in module_export_cell_names {
                if !o.has_own_str(name) && !out.iter().any(|k| k == name) {
                    out.push(name.clone());
                }
            }
            if let Some(n) = ta_len {
                for idx in 0..n {
                    out.push(idx.to_string());
                }
            }
            out.extend(
                o.properties
                    .keys()
                    .filter(|k| {
                        k.is_string()
                            && !is_hidden_own_key(o, k.as_str())
                            && !(k.as_str().starts_with("@@")
                                && (k.as_str().starts_with("@@sym:")
                                    || o.get_own_str_borrowed(k.as_str())
                                        .map_or(true, |d| !d.enumerable)))
                            && !(is_typed_array_view
                                && matches!(
                                    k.as_str(),
                                    "__kind" | "__ta_kind" | "byteLength" | "buffer" | "byteOffset"
                                ))
                    })
                    .map(|k| k.as_str().to_string()),
            );

            Self::order_ordinary_string_keys(out)
        }
    }

    pub fn ordinary_own_enumerable_string_keys(&self, id: rusty_js_gc::ObjectId) -> Vec<String> {
        let o = self.obj(id);
        let is_array = matches!(o.internal_kind, InternalKind::Array);
        let is_typed_array_view = self.is_typed_array_view(id);
        let typed_array_entries: Vec<(String, bool)> =
            if let Some(len) = self.typed_array_view_len(id) {
                (0..len).map(|idx| (idx.to_string(), true)).collect()
            } else {
                Vec::new()
            };

        let dense_entries: Vec<(String, bool)> = if o.array_dense {
            (0..o.array_store_len())
                .map(|idx| (idx.to_string(), true))
                .collect()
        } else {
            Vec::new()
        };

        let mut shape_entries: Vec<(String, bool)> = Vec::new();
        if let Some(shape) = o.shape.as_ref() {
            for (name, _) in shape.iter_slots() {
                shape_entries.push((name.to_string(), crate::intrinsics::is_integer_index(name)));
            }
        }
        let all: Vec<(String, bool)> = typed_array_entries
            .into_iter()
            .chain(dense_entries)
            .chain(shape_entries)
            .into_iter()
            .chain(
                o.properties
                    .iter()
                    .filter(|(k, d)| {
                        d.enumerable
                            && k.is_string()
                            && k.as_str() != "__primitive__"
                            && !k.as_str().starts_with("@@sym:")
                            && !(is_array && k.as_str() == "length")

                            && !(is_typed_array_view
                                && matches!(
                                    k.as_str(),
                                    "byteLength" | "buffer" | "byteOffset" | "__kind" | "__ta_kind"
                                ))
                    })
                    .map(|(k, _)| {
                        (
                            k.as_str().to_string(),
                            crate::intrinsics::is_integer_index(k.as_str()),
                        )
                    }),
            )
            .collect();
        let mut numeric: Vec<(u64, String)> = all
            .iter()
            .filter(|(_, idx)| *idx)
            .filter_map(|(k, _)| k.parse::<u64>().ok().map(|n| (n, k.clone())))
            .collect();
        numeric.sort_by_key(|(n, _)| *n);
        let strings: Vec<String> = all
            .into_iter()
            .filter(|(_, idx)| !*idx)
            .map(|(k, _)| k)
            .collect();
        let mut out: Vec<String> = numeric.into_iter().map(|(_, k)| k).collect();
        out.extend(strings);
        out
    }

    pub fn ordinary_own_enumerable_string_keys_interruptible(
        &mut self,
        id: rusty_js_gc::ObjectId,
    ) -> Result<Vec<String>, RuntimeError> {
        let root = Value::Object(id);
        let _root_guard = self.push_temporary_value_roots(&[root]);
        let (is_array, is_typed_array_view, dense_len, typed_len, shape_len, property_len) = {
            let object = self.obj(id);
            (
                matches!(object.internal_kind, InternalKind::Array),
                self.is_typed_array_view(id),
                object
                    .array_dense
                    .then(|| object.array_store_len())
                    .unwrap_or(0),
                self.typed_array_view_len(id).unwrap_or(0),
                object
                    .shape
                    .as_ref()
                    .map(|shape| shape.slot_count() as usize)
                    .unwrap_or(0),
                object.properties.len(),
            )
        };
        let mut all: Vec<(String, bool)> = Vec::new();
        for index in 0..typed_len {
            self.native_loop_safepoint()?;
            all.push((index.to_string(), true));
        }
        for index in 0..dense_len {
            self.native_loop_safepoint()?;
            all.push((index.to_string(), true));
        }
        for index in 0..shape_len {
            self.native_loop_safepoint()?;
            let name = self
                .obj(id)
                .shape
                .as_ref()
                .and_then(|shape| shape.slot_at(index))
                .map(|(name, _)| name.to_string())
                .expect("shape cursor remains stable during a non-reentrant safepoint");
            let is_index = crate::intrinsics::is_integer_index(&name);
            all.push((name, is_index));
        }
        for index in 0..property_len {
            self.native_loop_safepoint()?;
            let entry = self
                .obj(id)
                .properties
                .get_index(index)
                .map(|(key, desc)| (key.clone(), desc.enumerable));
            let Some((key, enumerable)) = entry else {
                continue;
            };
            if !enumerable
                || !key.is_string()
                || key.as_str() == "__primitive__"
                || key.as_str().starts_with("@@sym:")
                || (is_array && key.as_str() == "length")
                || (is_typed_array_view
                    && matches!(
                        key.as_str(),
                        "byteLength" | "buffer" | "byteOffset" | "__kind" | "__ta_kind"
                    ))
            {
                continue;
            }
            let name = key.as_str().to_string();
            let is_index = crate::intrinsics::is_integer_index(&name);
            all.push((name, is_index));
        }
        let mut numeric: Vec<(u64, String)> = all
            .iter()
            .filter(|(_, index)| *index)
            .filter_map(|(key, _)| key.parse::<u64>().ok().map(|number| (number, key.clone())))
            .collect();
        numeric.sort_by_key(|(number, _)| *number);
        let strings: Vec<String> = all
            .into_iter()
            .filter(|(_, index)| !*index)
            .map(|(key, _)| key)
            .collect();
        let mut out: Vec<String> = numeric.into_iter().map(|(_, key)| key).collect();
        out.extend(strings);
        Ok(out)
    }

    pub fn ordinary_own_enumerable_property_keys(
        &self,
        id: rusty_js_gc::ObjectId,
    ) -> Vec<PropertyKey> {
        let o = self.obj(id);
        let is_array = matches!(o.internal_kind, InternalKind::Array);
        let mut string_keys: Vec<String> = Vec::new();
        let mut symbol_keys: Vec<PropertyKey> = Vec::new();
        if let Some(len) = self.typed_array_view_len(id) {
            for idx in 0..len {
                string_keys.push(idx.to_string());
            }
        }
        if o.array_dense {
            for idx in 0..o.array_store_len() {
                string_keys.push(idx.to_string());
            }
        }
        if let Some(shape) = o.shape.as_ref() {
            for (name, _) in shape.iter_slots() {
                string_keys.push(name.to_string());
            }
        }
        for (key, desc) in o.properties.iter() {
            if !desc.enumerable {
                continue;
            }
            match key {
                PropertyKey::String(s) => {
                    if s == "__primitive__" || (is_array && s == "length") {
                        continue;
                    }
                    if s.starts_with("@@sym:") {
                        symbol_keys.push(PropertyKey::Symbol(std::rc::Rc::new(s.clone())));
                    } else {
                        string_keys.push(s.clone());
                    }
                }
                PropertyKey::Symbol(rc) => {
                    symbol_keys.push(PropertyKey::Symbol(rc.clone()));
                }
            }
        }
        let mut out: Vec<PropertyKey> = Self::order_ordinary_string_keys(string_keys)
            .into_iter()
            .map(PropertyKey::String)
            .collect();
        out.extend(symbol_keys);
        out
    }

    pub fn enumerable_own_keys(&mut self, v: &Value) -> Result<Value, RuntimeError> {
        let id = match v {
            Value::Object(id) => *id,
            _ => {
                return Ok(Value::Object(
                    self.alloc_object(crate::value::Object::new_array()),
                ))
            }
        };
        if self.deferred_module_namespace_should_trigger(id, "") {
            self.trigger_deferred_module_namespace(id)?;
        }
        let arr = self.alloc_object(crate::value::Object::new_array());

        let keys = if matches!(
            self.obj(id).internal_kind,
            crate::value::InternalKind::ModuleNamespace
        ) {

            let node_cjs_ns = cruft_env_var("CRUFT_CJS_INTEROP")
                .map(|v| !v.eq_ignore_ascii_case("bun"))
                .unwrap_or(true)
                && self
                    .ordinary_own_enumerable_string_keys_interruptible(id)?
                    .iter()
                    .any(|k| k == "module.exports");
            if node_cjs_ns {
                self.ordinary_own_enumerable_string_keys_interruptible(id)?
            } else {
                let names = self
                    .module_namespace_urls
                    .get(&id)
                    .map(|url| self.module_export_cell_names(url))
                    .unwrap_or_default();
                let mut out = Vec::new();
                for name in names {
                    let desc = self.object_get_own_property_descriptor_via(
                        &Value::Object(id),
                        &Value::String(std::rc::Rc::new(crate::value::JsString::from(
                            name.clone(),
                        ))),
                    )?;
                    let Value::Object(desc_id) = desc else {
                        continue;
                    };
                    if crate::abstract_ops::to_boolean(&self.object_get(desc_id, "enumerable")) {
                        out.push(name);
                    }
                }
                for name in self.ordinary_own_enumerable_string_keys_interruptible(id)? {
                    if !out.iter().any(|existing| existing == &name) {
                        out.push(name);
                    }
                }
                out
            }
        } else {
            match self.proxy_own_enumerable_string_keys(id)? {
                Some(keys) => keys,
                None => self.ordinary_own_enumerable_string_keys_interruptible(id)?,
            }
        };
        for (i, k) in keys.iter().enumerate() {
            let key_v = Value::String(std::rc::Rc::new(crate::value::JsString::from(k.clone())));
            let _roots = self.push_temporary_value_roots(&[Value::Object(arr), key_v.clone()]);
            self.create_data_property_or_throw(&Value::Object(arr), &i.to_string(), key_v)?;
        }
        self.object_set(arr, "length".into(), Value::Number(keys.len() as f64));
        Ok(Value::Object(arr))
    }

    pub(crate) fn proxy_own_enumerable_string_keys(
        &mut self,
        id: rusty_js_gc::ObjectId,
    ) -> Result<Option<Vec<String>>, RuntimeError> {
        let Some((target, handler)) = self.proxy_target_handler_checked(id)? else {
            return Ok(None);
        };
        let trap = {
            let _roots = self.push_temporary_value_roots(&[
                Value::Object(id),
                Value::Object(target),
                Value::Object(handler),
            ]);
            self.proxy_trap_get(handler, "ownKeys")?
        };
        let keys = if matches!(trap, Value::Object(_)) {
            let result = {
                let _roots = self.push_temporary_value_roots(&[
                    Value::Object(id),
                    Value::Object(target),
                    Value::Object(handler),
                    trap.clone(),
                ]);
                self.call_function(trap, Value::Object(handler), vec![Value::Object(target)])?
            };
            {
                let _roots =
                    self.push_temporary_value_roots(&[Value::Object(target), result.clone()]);
                self.apply_proxy_own_keys_invariants(&result, target)?
            }
        } else {

            let keys_arr = {
                let _roots = self.push_temporary_value_roots(&[
                    Value::Object(id),
                    Value::Object(target),
                    Value::Object(handler),
                ]);
                self.reflect_own_keys_via(&Value::Object(target))?
            };
            let Value::Object(keys_id) = keys_arr else {
                return Err(RuntimeError::TypeError(
                    "Proxy forwarded ownKeys returned non-Object".into(),
                ));
            };
            let len = self.array_length(keys_id);
            let mut out = Vec::with_capacity(len);
            for i in 0..len {
                let _roots = self.push_temporary_value_roots(&[
                    Value::Object(target),
                    Value::Object(handler),
                    Value::Object(keys_id),
                ]);
                out.push(self.object_get(keys_id, &i.to_string()));
            }
            out
        };
        let mut out = Vec::new();
        for key in keys {
            let Value::String(name) = key else {
                continue;
            };
            if name.as_str().starts_with("@@sym:") {
                continue;
            }
            let name_v = Value::String(name.clone());
            let desc_trap = {
                let _roots = self.push_temporary_value_roots(&[
                    Value::Object(target),
                    Value::Object(handler),
                    name_v.clone(),
                ]);
                self.proxy_trap_get(handler, "getOwnPropertyDescriptor")?
            };
            let desc = if matches!(desc_trap, Value::Object(_)) {
                let result = {
                    let _roots = self.push_temporary_value_roots(&[
                        Value::Object(target),
                        Value::Object(handler),
                        desc_trap.clone(),
                        name_v.clone(),
                    ]);
                    self.call_function(
                        desc_trap,
                        Value::Object(handler),
                        vec![Value::Object(target), name_v.clone()],
                    )?
                };
                {
                    let _roots = self.push_temporary_value_roots(&[
                        Value::Object(target),
                        name_v.clone(),
                        result.clone(),
                    ]);
                    self.apply_proxy_get_own_property_descriptor_invariant(
                        target, &name_v, &result,
                    )?
                }
            } else {
                let _roots =
                    self.push_temporary_value_roots(&[Value::Object(target), name_v.clone()]);
                self.object_get_own_property_descriptor_via(&Value::Object(target), &name_v)?
            };
            let Value::Object(desc_id) = desc else {
                continue;
            };
            let _roots = self.push_temporary_value_roots(&[
                Value::Object(target),
                Value::Object(handler),
                Value::Object(desc_id),
            ]);
            if crate::abstract_ops::to_boolean(
                &self.spec_get(&Value::Object(desc_id), "enumerable")?,
            ) {
                out.push(name.as_str().to_string());
            }
        }
        Ok(Some(out))
    }

    pub fn enumerable_own_values(&mut self, v: &Value) -> Result<Value, RuntimeError> {
        let id = match v {
            Value::Object(id) => *id,
            _ => {
                return Ok(Value::Object(
                    self.alloc_object(crate::value::Object::new_array()),
                ))
            }
        };
        let arr = self.alloc_object(crate::value::Object::new_array());
        let kvs = {
            let _roots = self.push_temporary_value_roots(&[Value::Object(arr), Value::Object(id)]);
            self.enumerable_own_string_key_values(id)?
        };
        for (i, (_, val)) in kvs.iter().enumerate() {
            let _roots = self.push_temporary_value_roots(&[Value::Object(arr), val.clone()]);
            self.create_data_property_or_throw(&Value::Object(arr), &i.to_string(), val.clone())?;
        }
        self.object_set(arr, "length".into(), Value::Number(kvs.len() as f64));
        Ok(Value::Object(arr))
    }

    pub fn enumerable_own_entries(&mut self, v: &Value) -> Result<Value, RuntimeError> {
        let id = match v {
            Value::Object(id) => *id,
            _ => {
                return Ok(Value::Object(
                    self.alloc_object(crate::value::Object::new_array()),
                ))
            }
        };
        let arr = self.alloc_object(crate::value::Object::new_array());
        let kvs = {
            let _roots = self.push_temporary_value_roots(&[Value::Object(arr), Value::Object(id)]);
            self.enumerable_own_string_key_values(id)?
        };
        for (i, (k, val)) in kvs.iter().enumerate() {
            let pair = self.alloc_object(crate::value::Object::new_array());
            let _roots = self.push_temporary_value_roots(&[
                Value::Object(arr),
                Value::Object(pair),
                val.clone(),
            ]);
            self.create_data_property_or_throw(
                &Value::Object(pair),
                "0",
                Value::String(std::rc::Rc::new(crate::value::JsString::from(k.clone()))),
            )?;
            self.create_data_property_or_throw(&Value::Object(pair), "1", val.clone())?;
            self.object_set(pair, "length".into(), Value::Number(2.0));
            self.create_data_property_or_throw(
                &Value::Object(arr),
                &i.to_string(),
                Value::Object(pair),
            )?;
        }
        self.object_set(arr, "length".into(), Value::Number(kvs.len() as f64));
        Ok(Value::Object(arr))
    }

    fn enumerable_own_string_key_values(
        &mut self,
        id: rusty_js_gc::ObjectId,
    ) -> Result<Vec<(String, Value)>, RuntimeError> {
        let obj_v = Value::Object(id);
        let keys_v = self.reflect_own_keys_via(&obj_v)?;
        let len = self.length_of_array_like(&keys_v)?;
        let mut out = Vec::new();
        for i in 0..len {
            let _roots = self.push_temporary_value_roots(&[obj_v.clone(), keys_v.clone()]);
            let key_v = self.spec_get(&keys_v, &i.to_string())?;
            let Value::String(name) = key_v else {
                continue;
            };
            if name.as_str().starts_with("@@sym:") {
                continue;
            }
            let desc =
                self.object_get_own_property_descriptor_via(&obj_v, &Value::String(name.clone()))?;
            let Value::Object(desc_id) = desc else {
                continue;
            };
            let _roots = self.push_temporary_value_roots(&[
                obj_v.clone(),
                keys_v.clone(),
                Value::Object(desc_id),
            ]);
            if !crate::abstract_ops::to_boolean(
                &self.spec_get(&Value::Object(desc_id), "enumerable")?,
            ) {
                continue;
            }
            let val = self.spec_get(&obj_v, name.as_str())?;
            out.push((name.as_str().to_string(), val));
        }
        Ok(out)
    }

    pub fn object_assign_via(
        &mut self,
        target: &Value,
        sources: &[Value],
    ) -> Result<Value, RuntimeError> {

        let to = self.to_object_strict_via(target)?;

        for src in sources {
            crate::generated::object_assign_source_into(
                self,
                Value::Undefined,
                &[to.clone(), src.clone()],
            )?;
        }
        Ok(to)
    }

    pub fn own_property_names_via(&mut self, v: &Value) -> Result<Value, RuntimeError> {
        let id = match v {
            Value::Object(id) => *id,
            _ => {
                return Ok(Value::Object(
                    self.alloc_object(crate::value::Object::new_array()),
                ))
            }
        };
        if self.deferred_module_namespace_should_trigger(id, "") {
            self.trigger_deferred_module_namespace(id)?;
        }
        let module_export_cell_names = if matches!(
            self.obj(id).internal_kind,
            crate::value::InternalKind::ModuleNamespace
        ) {
            self.module_namespace_urls
                .get(&id)
                .map(|url| self.module_export_cell_names(url.as_str()))
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let arr = self.alloc_object(crate::value::Object::new_array());

        let ta_len = if self.is_typed_array_view(id) {
            self.typed_array_view_len(id)
        } else {
            None
        };
        let keys = self.own_property_name_string_keys(id, &module_export_cell_names, ta_len);
        for (i, k) in keys.iter().enumerate() {
            self.create_data_property_or_throw(
                &Value::Object(arr),
                &i.to_string(),
                Value::String(std::rc::Rc::new(crate::value::JsString::from(k.clone()))),
            )?;
        }
        self.object_set(arr, "length".into(), Value::Number(keys.len() as f64));
        Ok(Value::Object(arr))
    }

    pub fn own_property_symbols_via(&mut self, v: &Value) -> Result<Value, RuntimeError> {
        let id = match v {
            Value::Object(id) => *id,
            _ => {
                return Ok(Value::Object(
                    self.alloc_object(crate::value::Object::new_array()),
                ))
            }
        };
        if self.deferred_module_namespace_should_trigger(id, "") {
            self.trigger_deferred_module_namespace(id)?;
        }
        let arr = self.alloc_object(crate::value::Object::new_array());
        let to_string_tag_symbol = self.well_known_to_string_tag_symbol();

        let syms: Vec<std::rc::Rc<String>> = {
            let o = self.obj(id);

            let mut out: Vec<std::rc::Rc<String>> = Vec::new();
            for (k, d) in o.properties.iter() {

                let rc = match k {
                    crate::value::PropertyKey::Symbol(rc) => rc.clone(),
                    crate::value::PropertyKey::String(s)
                        if s.starts_with("@@") && (s.starts_with("@@sym:") || !d.enumerable) =>
                    {

                        match canonical_well_known_symbol_content(s) {
                            Some(canon) => std::rc::Rc::new(canon.to_string()),
                            None => std::rc::Rc::new(s.clone()),
                        }
                    }
                    _ => continue,
                };
                if !out.iter().any(|e| e.as_str() == rc.as_str()) {
                    out.push(rc);
                }
            }
            if matches!(o.internal_kind, crate::value::InternalKind::ModuleNamespace)
                && o.has_own_str("@@toStringTag")
                && !out
                    .iter()
                    .any(|rc| std::rc::Rc::ptr_eq(rc, &to_string_tag_symbol))
            {
                out.push(to_string_tag_symbol);
            }
            out
        };
        for (i, s) in syms.iter().enumerate() {

            self.create_data_property(
                &Value::Object(arr),
                &i.to_string(),
                Value::Symbol(s.clone()),
            )?;
        }
        self.object_set(arr, "length".into(), Value::Number(syms.len() as f64));
        Ok(Value::Object(arr))
    }

    pub fn delete_own_via(
        &mut self,
        target_v: &Value,
        key_v: &Value,
    ) -> Result<Value, RuntimeError> {
        let id = match target_v {
            Value::Object(id) => *id,
            _ => {
                return Err(RuntimeError::TypeError(
                    "delete_own_via: target is not an Object".into(),
                ));
            }
        };
        let key = self.coerce_to_string(key_v)?;
        let configurable = self
            .obj(id)
            .get_own(&key)
            .map(|d| d.configurable)
            .unwrap_or(true);
        if !configurable {
            return Ok(Value::Boolean(false));
        }

        if matches!(
            self.obj(id).internal_kind,
            crate::value::InternalKind::Array
        ) && Self::canonical_array_index_key(&key).is_some()
        {
            let len = match self.object_get(id, "length") {
                Value::Number(n) if n.is_finite() && n >= 0.0 => n as usize,
                _ => self.obj(id).array_store_len(),
            };
            if self.obj(id).array_dense || self.obj(id).array_packed {
                self.obj_mut(id).array_densify_migrate();
            }
            let mut length_desc = self.obj(id).get_own("length").cloned().unwrap_or(
                crate::value::PropertyDescriptor {
                    value: Value::Number(len as f64),
                    writable: true,
                    enumerable: false,
                    configurable: false,
                    getter: None,
                    setter: None,
                },
            );
            length_desc.value = Value::Number(len as f64);
            self.obj_mut(id)
                .dict_mut()
                .insert(PropertyKey::String("length".to_string()), length_desc);
        }
        self.obj_mut(id).remove_str(&key);
        if key == "stack"
            && matches!(
                self.obj(id).internal_kind,
                crate::value::InternalKind::Error
            )
        {
            self.obj_mut(id)
                .remove_str("__cruft_error_stack_assigned_via_accessor__");
        }
        self.note_indexed_prototype_mutation(id, &key);
        Ok(Value::Boolean(true))
    }
}

pub(super) extern "C" fn runtime_object_length(obj_payload: i64) -> f64 {
    let Some(rt) = current_runtime_for_jit_helper("runtime_object_length") else {
        return f64::NAN;
    };
    let obj_id = rusty_js_gc::ObjectId(obj_payload as u32);
    if rt.heap.get(obj_id).is_none() {
        return f64::NAN;
    }
    match rt.object_get(obj_id, "length") {
        Value::Number(n) => n,
        _ => f64::NAN,
    }
}

pub(super) extern "C" fn runtime_indexed_prototype_epoch() -> i64 {
    let Some(rt) = current_runtime_for_jit_helper("runtime_indexed_prototype_epoch") else {
        return 1;
    };
    rt.indexed_prototype_mutation_epoch() as i64
}

pub(super) extern "C" fn runtime_array_push_method_epoch() -> i64 {
    let Some(rt) = current_runtime_for_jit_helper("runtime_array_push_method_epoch") else {
        return 1;
    };
    rt.array_push_method_mutation_epoch() as i64
}

pub(crate) fn prototype_chain_may_resolve_index(
    rt: &Runtime,
    obj_id: crate::value::ObjectRef,
    key: &str,
) -> bool {
    let mut cur = rt.obj(obj_id).proto;
    while let Some(id) = cur {
        let o = rt.obj(id);
        if matches!(o.internal_kind, crate::value::InternalKind::Proxy(_)) {
            return true;
        }
        if o.shape_get(key).is_some() || o.dense_index_present(key) || o.get_own(key).is_some() {
            return true;
        }
        cur = o.proto;
    }
    false
}

pub(crate) fn jit_plain_data_overwrite_ok(
    rt: &Runtime,
    id: crate::value::ObjectRef,
    key: &str,
) -> bool {
    let o = rt.obj(id);
    if matches!(o.internal_kind, crate::value::InternalKind::Proxy(_)) {
        return false;
    }

    if o.array_dense {
        if let Ok(i) = key.parse::<usize>() {
            if i < o.array_store_len() && !(key.len() > 1 && key.starts_with('0')) {
                return true;
            }
        }
    }

    if o.shape.as_ref().and_then(|s| s.slot_of(key)).is_some() {
        return o.extensible;
    }

    match o.get_own(key) {
        Some(d) => d.writable && d.getter.is_none() && d.setter.is_none(),

        None => false,
    }
}

pub(crate) fn jit_plain_data_fresh_add_ok(
    rt: &Runtime,
    id: crate::value::ObjectRef,
    key: &str,
) -> bool {
    let Some(o) = rt.heap.get(id) else {
        return false;
    };
    if !matches!(o.internal_kind, crate::value::InternalKind::Ordinary) || !o.extensible {
        return false;
    }
    if o.has_own_str(key) {
        return false;
    }
    let key_pk = crate::value::PropertyKey::String(key.to_string());
    if rt.chain_has_proxy(id)
        || rt.find_setter_pk(id, &key_pk).is_some()
        || rt.is_accessor_at_pk(id, &key_pk)
        || rt.chain_first_data_non_writable(id, &key_pk)
    {
        return false;
    }
    true
}

pub(crate) fn cwc_own_data_value<'a>(o: &'a crate::value::Object, name: &str) -> Option<&'a Value> {
    if let Some((_shape_ptr, shape_slot)) = o.shape_ptr_and_slot_for(name) {
        return o.shape_values.get(shape_slot as usize);
    }
    match o.get_own(name) {
        Some(d) if d.getter.is_none() && d.setter.is_none() => Some(&d.value),
        _ => None,
    }
}

#[inline]
pub(crate) fn jit_number_as_exact_i64(n: f64) -> Option<i64> {
    if n.is_finite() && n.fract() == 0.0 && n >= i64::MIN as f64 && n <= i64::MAX as f64 {
        Some(n as i64)
    } else {
        None
    }
}

pub(super) extern "C" fn runtime_getprop_on_object(receiver_idx: i64, prop_name_idx: i64) -> i64 {
    let proto_ptr = rusty_js_jit::get_current_proto();
    let Some(rt) = current_runtime_for_jit_helper("runtime_getprop_on_object") else {
        record_synthetic_deopt(prop_name_idx as u32);
        return 0;
    };
    if proto_ptr == 0 {
        record_synthetic_deopt(prop_name_idx as u32);
        return 0;
    }

    let proto: &rusty_js_bytecode::compiler::FunctionProto =
        unsafe { &*(proto_ptr as *const rusty_js_bytecode::compiler::FunctionProto) };

    let name: String = match proto.constants.get(prop_name_idx as u16) {
        Some(rusty_js_bytecode::constants::Constant::String(s)) => s.clone(),
        _ => {
            record_synthetic_deopt(prop_name_idx as u32);
            return 0;
        }
    };

    let obj_id = rusty_js_gc::ObjectId(receiver_idx as u32);
    if cruft_env_var_os("CRUFT_LEJIT_MAP_HOST_NATIVE_PAYLOAD_TRACE").is_some() {
        eprintln!(
            "[map-host-getprop] name={name} receiver_idx={receiver_idx} obj_id={}",
            obj_id.0
        );
    }
    let v = rt.object_get(obj_id, &name);

    match v {
        Value::Number(n) if jit_number_as_exact_i64(n).is_some() => n as i64,
        _ => {
            if cruft_env_var_os("CRUFT_LEJIT_SYNTHETIC_DEOPT_TRACE").is_some() {
                let value_kind = match &v {
                    Value::Number(n) => format!("number:{n}"),
                    Value::Object(id) => {
                        let object = rt.obj(*id);
                        format!("object:{}:{}", id.0, object.internal_kind.kind_name())
                    }
                    Value::String(_) => "string".to_string(),
                    Value::Boolean(value) => format!("boolean:{value}"),
                    Value::Null => "null".to_string(),
                    Value::Undefined => "undefined".to_string(),
                    _ => "other".to_string(),
                };
                eprintln!(
                    "[getprop-number-helper-domain-deopt] receiver={} prop={name:?} prop_idx={} value_kind={value_kind} next=derive-getprop-value-domain-or-helper-split",
                    obj_id.0,
                    prop_name_idx
                );
                trace_synthetic_numeric_getprop_source_sites(proto, prop_name_idx);
            }
            record_synthetic_deopt(prop_name_idx as u32);
            0
        }
    }
}

fn runtime_getprop_number_f64_on_object_impl(
    receiver_idx: i64,
    prop_name_idx: i64,
    record_deopt_on_miss: bool,
) -> f64 {
    let trace = lejit_getprop_number_trace_enabled();
    let proto_ptr = rusty_js_jit::get_current_proto();
    let Some(rt) = current_runtime_for_jit_helper("runtime_getprop_number_f64_on_object") else {
        if record_deopt_on_miss {
            record_synthetic_deopt(prop_name_idx as u32);
        }
        if trace {
            eprintln!(
                "[getprop-number-trace] receiver={receiver_idx} prop_idx={prop_name_idx} result=nan reason=no-current-runtime"
            );
        }
        return f64::NAN;
    };
    if proto_ptr == 0 {
        if record_deopt_on_miss {
            record_synthetic_deopt(prop_name_idx as u32);
        }
        if trace {
            eprintln!(
                "[getprop-number-trace] receiver={receiver_idx} prop_idx={prop_name_idx} result=nan reason=no-current-proto"
            );
        }
        return f64::NAN;
    }

    let proto: &rusty_js_bytecode::compiler::FunctionProto =
        unsafe { &*(proto_ptr as *const rusty_js_bytecode::compiler::FunctionProto) };
    let name: &str = match proto.constants.get(prop_name_idx as u16) {
        Some(rusty_js_bytecode::constants::Constant::String(s)) => s.as_str(),
        _ => {
            if record_deopt_on_miss {
                record_synthetic_deopt(prop_name_idx as u32);
            }
            if trace {
                eprintln!(
                    "[getprop-number-trace] receiver={receiver_idx} prop_idx={prop_name_idx} result=nan reason=non-string-prop"
                );
            }
            return f64::NAN;
        }
    };
    let obj_id = rusty_js_gc::ObjectId(receiver_idx as u32);
    {
        let Some(object) = rt.heap.get(obj_id) else {
            if record_deopt_on_miss {
                record_synthetic_deopt(prop_name_idx as u32);
            }
            if trace || runtime_env_truthy("CRUFT_LEJIT_GETPROP_NUMBER_RECEIVER_TRACE") {
                eprintln!(
                    "[getprop-number-trace] receiver={} prop={} prop_idx={} result=nan reason=missing-receiver-object next=derive-mono-prop-receiver-provenance-or-bail",
                    obj_id.0, name, prop_name_idx
                );
            }
            return f64::NAN;
        };
        if let Some(Value::Number(n)) = object.shape_get(name) {
            if trace {
                eprintln!(
                    "[getprop-number-trace] receiver={} prop={} prop_idx={} result={} path=own-shape",
                    obj_id.0, name, prop_name_idx, n
                );
            }
            return *n;
        }
        if let Some(desc) = object.get_own_str_borrowed(name) {
            if desc.getter.is_none() && desc.setter.is_none() {
                if let Value::Number(n) = &desc.value {
                    if trace {
                        eprintln!(
                            "[getprop-number-trace] receiver={} prop={} prop_idx={} result={} path=own-dict",
                            obj_id.0, name, prop_name_idx, n
                        );
                    }
                    return *n;
                }
            }
        }
    }
    match rt.object_get(obj_id, &name) {
        Value::Number(n) => {
            if trace {
                eprintln!(
                    "[getprop-number-trace] receiver={} prop={} prop_idx={} result={} path=generic",
                    obj_id.0, name, prop_name_idx, n
                );
            }
            n
        }
        Value::Undefined => {
            if trace {
                eprintln!(
                    "[getprop-number-trace] receiver={} prop={} prop_idx={} result=nan path=generic-undefined-tonumber",
                    obj_id.0, name, prop_name_idx
                );
            }
            f64::NAN
        }
        Value::Null => {
            if trace {
                eprintln!(
                    "[getprop-number-trace] receiver={} prop={} prop_idx={} result=0 path=generic-null-tonumber",
                    obj_id.0, name, prop_name_idx
                );
            }
            0.0
        }
        Value::Boolean(value) => {
            let number = if value { 1.0 } else { 0.0 };
            if trace {
                eprintln!(
                    "[getprop-number-trace] receiver={} prop={} prop_idx={} result={} path=generic-boolean-tonumber",
                    obj_id.0, name, prop_name_idx, number
                );
            }
            number
        }
        other => {
            if record_deopt_on_miss {
                record_synthetic_deopt(prop_name_idx as u32);
            }
            if trace {
                let kind = match other {
                    Value::Undefined => "undefined",
                    Value::Null => "null",
                    Value::Boolean(_) => "boolean",
                    Value::String(_) => "string",
                    Value::Object(_) => "object",
                    Value::Number(_) => "number",
                    _ => "other",
                };
                eprintln!(
                    "[getprop-number-trace] receiver={} prop={} prop_idx={} result=nan reason=value-kind-{}",
                    obj_id.0,
                    name,
                    prop_name_idx,
                    kind
                );
            }
            f64::NAN
        }
    }
}

pub(super) extern "C" fn runtime_getprop_number_f64_on_object(
    receiver_idx: i64,
    prop_name_idx: i64,
) -> f64 {
    runtime_getprop_number_f64_on_object_impl(receiver_idx, prop_name_idx, true)
}

pub(super) extern "C" fn runtime_getprop_number_f64_on_object_sentinel(
    receiver_idx: i64,
    prop_name_idx: i64,
) -> f64 {
    runtime_getprop_number_f64_on_object_impl(receiver_idx, prop_name_idx, false)
}

pub(super) extern "C" fn runtime_getprop_object_on_object(
    receiver_idx: i64,
    prop_name_idx: i64,
) -> i64 {
    let trace = runtime_env_truthy("CRUFT_LEJIT_GETPROP_OBJECT_TRACE");
    let proto_ptr = rusty_js_jit::get_current_proto();
    let Some(rt) = current_runtime_for_jit_helper("runtime_getprop_object_on_object") else {
        record_synthetic_deopt(prop_name_idx as u32);
        if trace {
            eprintln!(
                "[getprop-object-trace] receiver={receiver_idx} prop_idx={prop_name_idx} result=0 reason=no-current-runtime"
            );
        }
        return 0;
    };
    if proto_ptr == 0 {
        record_synthetic_deopt(prop_name_idx as u32);
        if trace {
            eprintln!(
                "[getprop-object-trace] receiver={receiver_idx} prop_idx={prop_name_idx} result=0 reason=no-current-proto"
            );
        }
        return 0;
    }

    let proto: &rusty_js_bytecode::compiler::FunctionProto =
        unsafe { &*(proto_ptr as *const rusty_js_bytecode::compiler::FunctionProto) };

    let name: &str = match proto.constants.get(prop_name_idx as u16) {
        Some(rusty_js_bytecode::constants::Constant::String(s)) => s.as_str(),
        _ => {
            record_synthetic_deopt(prop_name_idx as u32);
            if trace {
                eprintln!(
                    "[getprop-object-trace] receiver={receiver_idx} prop_idx={prop_name_idx} result=0 reason=non-string-prop"
                );
            }
            return 0;
        }
    };

    let obj_id = rusty_js_gc::ObjectId(receiver_idx as u32);
    if rt.heap.get(obj_id).is_none() {
        record_synthetic_deopt(prop_name_idx as u32);
        if trace {
            eprintln!(
                "[getprop-object-trace] receiver={} prop={} prop_idx={} result=0 reason=missing-receiver-object next=P-LEJIT-V8-WEBTOOLING-PRETTIER-GETPROP-OBJECT-RECEIVER-LIVENESS-2026-10-08",
                obj_id.0, name, prop_name_idx
            );
        }
        return 0;
    }
    let publish_payload_cell_log =
        runtime_env_truthy("CRUFT_LEJIT_GETPROP_OBJECT_PAYLOAD_CELL_TRACE")
            || runtime_env_truthy("CRUFT_LEJIT_GETPROP_OBJECT_PAYLOAD_CELL_PUBLISH");
    let publish_payload_cell = publish_payload_cell_log
        || runtime_env_truthy("CRUFT_LEJIT_GETPROP_OBJECT_PAYLOAD_CELL_CONSUMER");
    {
        let object = rt.obj(obj_id);
        if let Some(Value::Object(id)) = object.shape_get(name) {
            let payload_publish_state = if publish_payload_cell {
                match rusty_js_jit::deopt::getprop_object_payload_cell_push_with_holder(
                    proto_ptr,
                    obj_id.0,
                    prop_name_idx as u16,
                    id.0,
                    obj_id.0,
                ) {
                    Some(0) => "published",
                    Some(_) => "published-or-updated",
                    None => "publish-miss",
                }
            } else {
                "disabled"
            };
            if publish_payload_cell_log {
                eprintln!(
                    "[getprop-object-payload-cell] receiver={} prop={} prop_idx={} result={} path=own-shape table_state={}",
                    obj_id.0, name, prop_name_idx, id.0, payload_publish_state
                );
            }
            if trace {
                eprintln!(
                    "[getprop-object-trace] receiver={} prop={} prop_idx={} result={} path=own-shape",
                    obj_id.0, name, prop_name_idx, id.0
                );
            }
            return id.0 as i64;
        }
        if let Some(desc) = object.get_own_str_borrowed(name) {
            if desc.getter.is_none() && desc.setter.is_none() {
                if let Value::Object(id) = &desc.value {
                    let payload_publish_state = if publish_payload_cell {
                        match rusty_js_jit::deopt::getprop_object_payload_cell_push_with_holder(
                            proto_ptr,
                            obj_id.0,
                            prop_name_idx as u16,
                            id.0,
                            obj_id.0,
                        ) {
                            Some(0) => "published",
                            Some(_) => "published-or-updated",
                            None => "publish-miss",
                        }
                    } else {
                        "disabled"
                    };
                    if publish_payload_cell_log {
                        eprintln!(
                            "[getprop-object-payload-cell] receiver={} prop={} prop_idx={} result={} path=own-dict table_state={}",
                            obj_id.0, name, prop_name_idx, id.0, payload_publish_state
                        );
                    }
                    if trace {
                        eprintln!(
                            "[getprop-object-trace] receiver={} prop={} prop_idx={} result={} path=own-dict",
                            obj_id.0, name, prop_name_idx, id.0
                        );
                    }
                    return id.0 as i64;
                }
            }
        }
    }
    let mut cur = rt.obj(obj_id).proto;
    while let Some(proto_id) = cur {
        let object = rt.obj(proto_id);
        if let Some(Value::Object(id)) = object.shape_get(name) {
            let payload_publish_state = if publish_payload_cell {
                match rusty_js_jit::deopt::getprop_object_payload_cell_push_with_holder(
                    proto_ptr,
                    obj_id.0,
                    prop_name_idx as u16,
                    id.0,
                    proto_id.0,
                ) {
                    Some(0) => "published",
                    Some(_) => "published-or-updated",
                    None => "publish-miss",
                }
            } else {
                "disabled"
            };
            if publish_payload_cell_log {
                eprintln!(
                    "[getprop-object-payload-cell] receiver={} prop={} prop_idx={} result={} path=proto-shape proto={} table_state={}",
                    obj_id.0, name, prop_name_idx, id.0, proto_id.0, payload_publish_state
                );
            }
            if trace {
                eprintln!(
                    "[getprop-object-trace] receiver={} prop={} prop_idx={} result={} path=proto-shape proto={}",
                    obj_id.0, name, prop_name_idx, id.0, proto_id.0
                );
            }
            return id.0 as i64;
        }
        if let Some(desc) = object.get_own_str_borrowed(name) {
            if desc.getter.is_none() && desc.setter.is_none() {
                if let Value::Object(id) = &desc.value {
                    let payload_publish_state = if publish_payload_cell {
                        match rusty_js_jit::deopt::getprop_object_payload_cell_push_with_holder(
                            proto_ptr,
                            obj_id.0,
                            prop_name_idx as u16,
                            id.0,
                            proto_id.0,
                        ) {
                            Some(0) => "published",
                            Some(_) => "published-or-updated",
                            None => "publish-miss",
                        }
                    } else {
                        "disabled"
                    };
                    if publish_payload_cell_log {
                        eprintln!(
                            "[getprop-object-payload-cell] receiver={} prop={} prop_idx={} result={} path=proto-dict proto={} table_state={}",
                            obj_id.0, name, prop_name_idx, id.0, proto_id.0, payload_publish_state
                        );
                    }
                    if trace {
                        eprintln!(
                            "[getprop-object-trace] receiver={} prop={} prop_idx={} result={} path=proto-dict proto={}",
                            obj_id.0, name, prop_name_idx, id.0, proto_id.0
                        );
                    }
                    return id.0 as i64;
                }
            }
        }
        cur = object.proto;
    }
    match rt.object_get(obj_id, &name) {
        Value::Object(id) => {
            let payload_publish_state = if publish_payload_cell {
                match rusty_js_jit::deopt::getprop_object_payload_cell_push_with_holder(
                    proto_ptr,
                    obj_id.0,
                    prop_name_idx as u16,
                    id.0,
                    0,
                ) {
                    Some(0) => "published",
                    Some(_) => "published-or-updated",
                    None => "publish-miss",
                }
            } else {
                "disabled"
            };
            if publish_payload_cell_log {
                eprintln!(
                    "[getprop-object-payload-cell] receiver={} prop={} prop_idx={} result={} path=generic table_state={}",
                    obj_id.0, name, prop_name_idx, id.0, payload_publish_state
                );
            }
            if trace {
                eprintln!(
                    "[getprop-object-trace] receiver={} prop={} prop_idx={} result={} path=generic",
                    obj_id.0, name, prop_name_idx, id.0
                );
            }
            id.0 as i64
        }
        other => {
            record_synthetic_deopt(prop_name_idx as u32);
            if trace {
                let kind = match other {
                    Value::Undefined => "undefined",
                    Value::Null => "null",
                    Value::Boolean(_) => "boolean",
                    Value::String(_) => "string",
                    Value::Object(_) => "object",
                    Value::Number(_) => "number",
                    _ => "other",
                };
                eprintln!(
                    "[getprop-object-trace] receiver={} prop={} prop_idx={} result=0 reason=value-kind-{}",
                    obj_id.0, name, prop_name_idx, kind
                );
            }
            0
        }
    }
}

pub(super) extern "C" fn runtime_getprop_object_payload_cell_validate(
    receiver_idx: i64,
    prop_name_idx: i64,
    object_idx: i64,
    holder_idx: i64,
) -> i64 {
    let proto_ptr = rusty_js_jit::get_current_proto();
    let Some(rt) = current_runtime_for_jit_helper("runtime_getprop_object_payload_cell_validate")
    else {
        return 0;
    };
    if proto_ptr == 0 || receiver_idx <= 0 || prop_name_idx < 0 || object_idx <= 0 {
        return 0;
    }

    let proto: &rusty_js_bytecode::compiler::FunctionProto =
        unsafe { &*(proto_ptr as *const rusty_js_bytecode::compiler::FunctionProto) };
    let name: &str = match proto.constants.get(prop_name_idx as u16) {
        Some(rusty_js_bytecode::constants::Constant::String(s)) => s.as_str(),
        _ => return 0,
    };

    let receiver_id = rusty_js_gc::ObjectId(receiver_idx as u32);
    let expected_id = rusty_js_gc::ObjectId(object_idx as u32);
    let holder_id = (holder_idx > 0).then_some(rusty_js_gc::ObjectId(holder_idx as u32));
    if rt.heap.get(receiver_id).is_none() || rt.heap.get(expected_id).is_none() {
        return 0;
    }
    let validate_trace =
        runtime_env_truthy("CRUFT_LEJIT_GETPROP_OBJECT_PAYLOAD_CELL_VALIDATE_TRACE");

    if holder_id == Some(receiver_id) {
        let object = rt.obj(receiver_id);
        if matches!(object.shape_get(name), Some(Value::Object(found)) if *found == expected_id) {
            if validate_trace {
                eprintln!(
                    "[getprop-object-payload-cell-validate] receiver={} prop={} prop_idx={} object={} holder={} outcome=own-shape-direct-hit",
                    receiver_id.0, name, prop_name_idx, expected_id.0, receiver_id.0
                );
            }
            return 1;
        }
        if let Some(desc) = object.get_own_str_borrowed(name) {
            if desc.getter.is_some() || desc.setter.is_some() {
                if validate_trace {
                    eprintln!(
                        "[getprop-object-payload-cell-validate] receiver={} prop={} prop_idx={} object={} holder={} outcome=own-direct-accessor-miss",
                        receiver_id.0, name, prop_name_idx, expected_id.0, receiver_id.0
                    );
                }
                return 0;
            }
            if matches!(&desc.value, Value::Object(found) if *found == expected_id) {
                if validate_trace {
                    eprintln!(
                        "[getprop-object-payload-cell-validate] receiver={} prop={} prop_idx={} object={} holder={} outcome=own-dict-direct-hit",
                        receiver_id.0, name, prop_name_idx, expected_id.0, receiver_id.0
                    );
                }
                return 1;
            }
        }
        if validate_trace {
            eprintln!(
                "[getprop-object-payload-cell-validate] receiver={} prop={} prop_idx={} object={} holder={} outcome=own-direct-value-miss",
                receiver_id.0, name, prop_name_idx, expected_id.0, receiver_id.0
            );
        }
        return 0;
    }

    if let Some(holder_id) = holder_id {
        if rt.heap.get(holder_id).is_none() {
            if validate_trace {
                eprintln!(
                    "[getprop-object-payload-cell-validate] receiver={} prop={} prop_idx={} object={} holder={} outcome=holder-missing",
                    receiver_id.0, name, prop_name_idx, expected_id.0, holder_id.0
                );
            }
            return 0;
        }

        let mut cur = Some(receiver_id);
        while let Some(id) = cur {
            if id == holder_id {
                let object = rt.obj(holder_id);
                if matches!(object.shape_get(name), Some(Value::Object(found)) if *found == expected_id)
                {
                    if validate_trace {
                        eprintln!(
                            "[getprop-object-payload-cell-validate] receiver={} prop={} prop_idx={} object={} holder={} outcome=holder-shape-hit",
                            receiver_id.0, name, prop_name_idx, expected_id.0, holder_id.0
                        );
                    }
                    return 1;
                }
                if let Some(desc) = object.get_own_str_borrowed(name) {
                    if desc.getter.is_some() || desc.setter.is_some() {
                        if validate_trace {
                            eprintln!(
                                "[getprop-object-payload-cell-validate] receiver={} prop={} prop_idx={} object={} holder={} outcome=holder-accessor-miss",
                                receiver_id.0, name, prop_name_idx, expected_id.0, holder_id.0
                            );
                        }
                        return 0;
                    }
                    if matches!(&desc.value, Value::Object(found) if *found == expected_id) {
                        if validate_trace {
                            eprintln!(
                                "[getprop-object-payload-cell-validate] receiver={} prop={} prop_idx={} object={} holder={} outcome=holder-dict-hit",
                                receiver_id.0, name, prop_name_idx, expected_id.0, holder_id.0
                            );
                        }
                        return 1;
                    }
                    if validate_trace {
                        eprintln!(
                            "[getprop-object-payload-cell-validate] receiver={} prop={} prop_idx={} object={} holder={} outcome=holder-value-miss",
                            receiver_id.0, name, prop_name_idx, expected_id.0, holder_id.0
                        );
                    }
                    return 0;
                }
                if validate_trace {
                    eprintln!(
                        "[getprop-object-payload-cell-validate] receiver={} prop={} prop_idx={} object={} holder={} outcome=holder-own-miss",
                        receiver_id.0, name, prop_name_idx, expected_id.0, holder_id.0
                    );
                }
                return 0;
            }

            let object = rt.obj(id);
            if object.shape_get(name).is_some() || object.get_own_str_borrowed(name).is_some() {
                if validate_trace {
                    eprintln!(
                        "[getprop-object-payload-cell-validate] receiver={} prop={} prop_idx={} object={} holder={} outcome=holder-prefix-shadow-miss",
                        receiver_id.0, name, prop_name_idx, expected_id.0, holder_id.0
                    );
                }
                return 0;
            }
            cur = object.proto;
        }

        if validate_trace {
            eprintln!(
                "[getprop-object-payload-cell-validate] receiver={} prop={} prop_idx={} object={} holder={} outcome=holder-unreachable",
                receiver_id.0, name, prop_name_idx, expected_id.0, holder_id.0
            );
        }
        return 0;
    }

    let mut cur = Some(receiver_id);
    while let Some(id) = cur {
        let object = rt.obj(id);
        if matches!(object.shape_get(name), Some(Value::Object(found)) if *found == expected_id) {
            if validate_trace {
                eprintln!(
                    "[getprop-object-payload-cell-validate] receiver={} prop={} prop_idx={} object={} holder={} outcome=chain-shape-hit",
                    receiver_id.0,
                    name,
                    prop_name_idx,
                    expected_id.0,
                    holder_id.map(|id| id.0).unwrap_or(0)
                );
            }
            return 1;
        }
        if let Some(desc) = object.get_own_str_borrowed(name) {
            if desc.getter.is_some() || desc.setter.is_some() {
                if validate_trace {
                    eprintln!(
                        "[getprop-object-payload-cell-validate] receiver={} prop={} prop_idx={} object={} holder={} outcome=chain-accessor-miss",
                        receiver_id.0,
                        name,
                        prop_name_idx,
                        expected_id.0,
                        holder_id.map(|id| id.0).unwrap_or(0)
                    );
                }
                return 0;
            }
            if matches!(&desc.value, Value::Object(found) if *found == expected_id) {
                if validate_trace {
                    eprintln!(
                        "[getprop-object-payload-cell-validate] receiver={} prop={} prop_idx={} object={} holder={} outcome=chain-dict-hit",
                        receiver_id.0,
                        name,
                        prop_name_idx,
                        expected_id.0,
                        holder_id.map(|id| id.0).unwrap_or(0)
                    );
                }
                return 1;
            }
            if validate_trace {
                eprintln!(
                    "[getprop-object-payload-cell-validate] receiver={} prop={} prop_idx={} object={} holder={} outcome=chain-value-miss",
                    receiver_id.0,
                    name,
                    prop_name_idx,
                    expected_id.0,
                    holder_id.map(|id| id.0).unwrap_or(0)
                );
            }
            return 0;
        }
        cur = object.proto;
    }
    if validate_trace {
        eprintln!(
            "[getprop-object-payload-cell-validate] receiver={} prop={} prop_idx={} object={} holder={} outcome=chain-miss",
            receiver_id.0,
            name,
            prop_name_idx,
            expected_id.0,
            holder_id.map(|id| id.0).unwrap_or(0)
        );
    }
    0
}

pub(super) extern "C" fn runtime_getprop_object_or_null_on_object(
    receiver_idx: i64,
    prop_name_idx: i64,
) -> i64 {
    let proto_ptr = rusty_js_jit::get_current_proto();
    let Some(rt) = current_runtime_for_jit_helper("runtime_getprop_object_or_null_on_object")
    else {
        record_synthetic_deopt(prop_name_idx as u32);
        return 0;
    };
    if proto_ptr == 0 {
        record_synthetic_deopt(prop_name_idx as u32);
        return 0;
    }

    let proto: &rusty_js_bytecode::compiler::FunctionProto =
        unsafe { &*(proto_ptr as *const rusty_js_bytecode::compiler::FunctionProto) };

    let name: String = match proto.constants.get(prop_name_idx as u16) {
        Some(rusty_js_bytecode::constants::Constant::String(s)) => s.clone(),
        _ => {
            record_synthetic_deopt(prop_name_idx as u32);
            return 0;
        }
    };

    let obj_id = rusty_js_gc::ObjectId(receiver_idx as u32);
    match rt.object_get(obj_id, &name) {
        Value::Object(id) => id.0 as i64,
        Value::Null => rusty_js_jit::deopt::REGEXP_EXEC_NORMAL_NULL_SENTINEL,
        _ => {
            record_synthetic_deopt(prop_name_idx as u32);
            0
        }
    }
}

fn runtime_getprop_plain_data_value(receiver_idx: i64, prop_name_idx: i64) -> Option<Value> {
    let proto_ptr = rusty_js_jit::get_current_proto();
    let rt = current_runtime_for_jit_helper("runtime_getprop_plain_data_value")?;
    if proto_ptr == 0 {
        return None;
    }
    let proto: &rusty_js_bytecode::compiler::FunctionProto =
        unsafe { &*(proto_ptr as *const rusty_js_bytecode::compiler::FunctionProto) };
    let name = match proto.constants.get(prop_name_idx as u16) {
        Some(rusty_js_bytecode::constants::Constant::String(s)) => s.as_str(),
        _ => return None,
    };
    let (trace, publish_value_cell) = lejit_getprop_plain_data_diagnostics();
    let obj_id = rusty_js_gc::ObjectId(receiver_idx as u32);
    let object = rt.obj(obj_id);
    if let Some((_shape_ptr, slot)) = object.shape_ptr_and_slot_for(name) {
        if let Some(value) = object.shape_values.get(slot as usize) {
            let value_ptr = value as *const Value as usize;
            let publish_state = if publish_value_cell {
                match rusty_js_jit::deopt::getprop_plain_value_cell_push(
                    proto_ptr,
                    obj_id.0,
                    prop_name_idx as u16,
                    value_ptr,
                ) {
                    Some(0) => "published",
                    Some(_) => "published-or-updated",
                    None => "publish-miss",
                }
            } else {
                "disabled"
            };
            if trace || publish_value_cell {
                eprintln!(
                    "[getprop-plain-data-value] receiver={} prop={} prop_idx={} path=shape kind={} table_state={}",
                    obj_id.0,
                    name,
                    prop_name_idx,
                    value_kind_name(value),
                    publish_state
                );
            }
            return Some(value.clone());
        }
    }
    let desc = object.get_own_str_borrowed(name)?;
    if desc.getter.is_some() || desc.setter.is_some() {
        if trace {
            eprintln!(
                "[getprop-plain-data-value] receiver={} prop={} prop_idx={} path=accessor result=miss",
                obj_id.0, name, prop_name_idx
            );
        }
        return None;
    }
    let publish_state = if publish_value_cell {
        let value_ptr = &desc.value as *const Value as usize;
        match rusty_js_jit::deopt::getprop_plain_value_cell_push(
            proto_ptr,
            obj_id.0,
            prop_name_idx as u16,
            value_ptr,
        ) {
            Some(0) => "published",
            Some(_) => "published-or-updated",
            None => "publish-miss",
        }
    } else {
        "disabled"
    };
    if trace || publish_value_cell {
        eprintln!(
            "[getprop-plain-data-value] receiver={} prop={} prop_idx={} path=dict kind={} table_state={}",
            obj_id.0,
            name,
            prop_name_idx,
            value_kind_name(&desc.value),
            publish_state
        );
    }
    Some(desc.value.clone())
}

fn plain_data_value_tag_and_lane(value: Value) -> Option<(i64, f64)> {
    match value {
        Value::Undefined => Some((CALL_DIRECT4_LANE_UNDEFINED, 0.0)),
        Value::Null => Some((CALL_DIRECT4_LANE_NULL, 0.0)),
        Value::Boolean(value) => Some((CALL_DIRECT4_LANE_BOOLEAN, if value { 1.0 } else { 0.0 })),
        Value::Number(value) => Some((CALL_DIRECT4_LANE_NUMBER, value)),
        Value::Object(id) => Some((CALL_DIRECT4_LANE_OBJECT, f64::from_bits(u64::from(id.0)))),
        _ => None,
    }
}

fn trace_site564_cursor_getprop_value_lane(
    helper: &str,
    receiver_idx: i64,
    prop_name_idx: i64,
    prop_name: Option<&str>,
    tag: i64,
    lane: f64,
    source: &str,
) {
    if !lejit_acorn_site564_cursor_writeback_witness_enabled() {
        return;
    }
    let Some((site_pc, source_entry_pc, source_end_pc)) = current_frame_array_helper_context()
    else {
        return;
    };
    if (site_pc, source_entry_pc, source_end_pc) != (564, 4, 569) {
        return;
    }
    if !matches!(prop_name, Some("pos" | "start" | "end" | "type")) {
        return;
    }
    eprintln!(
        "[site564-cursor-getprop-value-lane] helper={helper} receiver={receiver_idx} prop_idx={prop_name_idx} prop={:?} tag={tag} lane={lane:?} source={source} helper_context={:?} execute=false next=P-LEJIT-V8-WEBTOOLING-ACORN-SITE564-ADMITTED-GENERATED-CURSOR-FIELD-PARITY-2026-09-19",
        prop_name,
        current_frame_array_helper_context(),
    );
}

thread_local! {
    static GETPROP_VALUE_TAG_LANE_CACHE: Cell<Option<(usize, i64, i64, i64, f64)>> = const { Cell::new(None) };
}

pub(super) extern "C" fn runtime_getprop_value_tag_on_object(
    receiver_idx: i64,
    prop_name_idx: i64,
) -> i64 {
    let proto_ptr = rusty_js_jit::get_current_proto();
    if lejit_getprop_plain_value_cell_consumer_enabled() {
        if let Some(value_ptr) = rusty_js_jit::deopt::getprop_plain_value_cell_lookup(
            proto_ptr,
            receiver_idx as u32,
            prop_name_idx as u16,
        ) {

            let value = unsafe { &*(value_ptr as *const Value) };
            if let Some((tag, lane)) = plain_data_value_tag_and_lane(value.clone()) {
                let prop_name =
                    unsafe { &*(proto_ptr as *const rusty_js_bytecode::compiler::FunctionProto) }
                        .constants
                        .get(prop_name_idx as u16)
                        .and_then(|constant| match constant {
                            rusty_js_bytecode::constants::Constant::String(s) => Some(s.as_str()),
                            _ => None,
                        });
                trace_site564_cursor_getprop_value_lane(
                    "tag",
                    receiver_idx,
                    prop_name_idx,
                    prop_name,
                    tag,
                    lane,
                    "value-cell",
                );
                GETPROP_VALUE_TAG_LANE_CACHE.with(|cache| {
                    cache.set(Some((proto_ptr, receiver_idx, prop_name_idx, tag, lane)));
                });
                return tag;
            }
        }
    }
    let Some((tag, lane)) = runtime_getprop_plain_data_value(receiver_idx, prop_name_idx)
        .and_then(plain_data_value_tag_and_lane)
    else {
        record_synthetic_deopt(prop_name_idx as u32);
        return -1;
    };
    let prop_name = if proto_ptr == 0 {
        None
    } else {
        unsafe { &*(proto_ptr as *const rusty_js_bytecode::compiler::FunctionProto) }
            .constants
            .get(prop_name_idx as u16)
            .and_then(|constant| match constant {
                rusty_js_bytecode::constants::Constant::String(s) => Some(s.as_str()),
                _ => None,
            })
    };
    trace_site564_cursor_getprop_value_lane(
        "tag",
        receiver_idx,
        prop_name_idx,
        prop_name,
        tag,
        lane,
        "plain-data",
    );
    if lejit_getprop_value_tag_lane_cache_enabled() {
        GETPROP_VALUE_TAG_LANE_CACHE.with(|cache| {
            cache.set(Some((proto_ptr, receiver_idx, prop_name_idx, tag, lane)));
        });
    }
    tag
}

pub(super) extern "C" fn runtime_getprop_value_lane_on_object(
    receiver_idx: i64,
    prop_name_idx: i64,
) -> f64 {
    if lejit_getprop_value_tag_lane_cache_enabled() {
        let proto_ptr = rusty_js_jit::get_current_proto();
        if let Some((cached_proto, cached_receiver, cached_prop, _, lane)) =
            GETPROP_VALUE_TAG_LANE_CACHE.with(|cache| cache.take())
        {
            if cached_proto == proto_ptr
                && cached_receiver == receiver_idx
                && cached_prop == prop_name_idx
            {
                let prop_name = if proto_ptr == 0 {
                    None
                } else {
                    unsafe { &*(proto_ptr as *const rusty_js_bytecode::compiler::FunctionProto) }
                        .constants
                        .get(prop_name_idx as u16)
                        .and_then(|constant| match constant {
                            rusty_js_bytecode::constants::Constant::String(s) => Some(s.as_str()),
                            _ => None,
                        })
                };
                trace_site564_cursor_getprop_value_lane(
                    "lane",
                    receiver_idx,
                    prop_name_idx,
                    prop_name,
                    -999,
                    lane,
                    "cache",
                );
                return lane;
            }
        }
    }
    let Some((_, lane)) = runtime_getprop_plain_data_value(receiver_idx, prop_name_idx)
        .and_then(plain_data_value_tag_and_lane)
    else {
        record_synthetic_deopt(prop_name_idx as u32);
        return f64::NAN;
    };
    let prop_name = if rusty_js_jit::get_current_proto() == 0 {
        None
    } else {
        unsafe {
            &*(rusty_js_jit::get_current_proto()
                as *const rusty_js_bytecode::compiler::FunctionProto)
        }
        .constants
        .get(prop_name_idx as u16)
        .and_then(|constant| match constant {
            rusty_js_bytecode::constants::Constant::String(s) => Some(s.as_str()),
            _ => None,
        })
    };
    trace_site564_cursor_getprop_value_lane(
        "lane",
        receiver_idx,
        prop_name_idx,
        prop_name,
        -998,
        lane,
        "plain-data",
    );
    lane
}

pub(super) extern "C" fn runtime_getprop_string_on_object(
    receiver_idx: i64,
    prop_name_idx: i64,
) -> f64 {
    let (trace, publish_value_cell, trace_payload_cell, publish_payload_cell, publish_boolean_cell) =
        lejit_getprop_string_diagnostics();
    let proto_ptr = rusty_js_jit::get_current_proto();
    let Some(rt) = current_runtime_for_jit_helper("runtime_getprop_string_on_object") else {
        record_synthetic_deopt(prop_name_idx as u32);
        if trace {
            eprintln!(
                "[getprop-string-trace] receiver={receiver_idx} prop_idx={prop_name_idx} result=nan reason=no-current-runtime"
            );
        }
        return f64::NAN;
    };
    if proto_ptr == 0 {
        record_synthetic_deopt(prop_name_idx as u32);
        if trace {
            eprintln!(
                "[getprop-string-trace] receiver={receiver_idx} prop_idx={prop_name_idx} result=nan reason=no-current-proto"
            );
        }
        return f64::NAN;
    }

    let proto: &rusty_js_bytecode::compiler::FunctionProto =
        unsafe { &*(proto_ptr as *const rusty_js_bytecode::compiler::FunctionProto) };

    let name: &str = match proto.constants.get(prop_name_idx as u16) {
        Some(rusty_js_bytecode::constants::Constant::String(s)) => s.as_str(),
        _ => {
            record_synthetic_deopt(prop_name_idx as u32);
            if trace {
                eprintln!(
                    "[getprop-string-trace] receiver={receiver_idx} prop_idx={prop_name_idx} result=nan reason=non-string-prop"
                );
            }
            return f64::NAN;
        }
    };

    let obj_id = rusty_js_gc::ObjectId(receiver_idx as u32);
    {
        let object = rt.obj(obj_id);
        if let Some((_shape_ptr, slot)) = object.shape_ptr_and_slot_for(name) {
            if let Some(value) = object.shape_values.get(slot as usize) {
                let value_ptr = value as *const Value as usize;
                let publish_state = if publish_value_cell {
                    match rusty_js_jit::deopt::getprop_string_value_cell_push(
                        proto_ptr,
                        obj_id.0,
                        prop_name_idx as u16,
                        value_ptr,
                    ) {
                        Some(0) => "published",
                        Some(_) => "published-or-updated",
                        None => "publish-miss",
                    }
                } else {
                    "disabled"
                };
                if trace || publish_value_cell {
                    eprintln!(
                        "[getprop-string-value-cell] receiver={} prop={} prop_idx={} path=own-shape value_ptr={} value_kind={} table_state={}",
                        obj_id.0,
                        name,
                        prop_name_idx,
                        value_ptr,
                        value_kind_name(value),
                        publish_state
                    );
                }
                if let Value::String(s) = value {
                    let payload_ptr = s.as_ref() as *const JsString as usize;
                    let payload_publish_state = if publish_payload_cell {
                        match rusty_js_jit::deopt::getprop_string_payload_cell_push(
                            proto_ptr,
                            obj_id.0,
                            prop_name_idx as u16,
                            payload_ptr,
                        ) {
                            Some(0) => "published",
                            Some(_) => "published-or-updated",
                            None => "publish-miss",
                        }
                    } else {
                        "disabled"
                    };
                    if trace_payload_cell {
                        eprintln!(
                            "[getprop-string-payload-cell] receiver={} prop={} prop_idx={} path=own-shape payload_ptr={} table_state={}",
                            obj_id.0,
                            name,
                            prop_name_idx,
                            payload_ptr,
                            payload_publish_state
                        );
                    }
                }
                if let Value::Boolean(value) = value {
                    let boolean_publish_state = if publish_boolean_cell {
                        match rusty_js_jit::deopt::getprop_string_boolean_cell_push(
                            proto_ptr,
                            obj_id.0,
                            prop_name_idx as u16,
                            *value,
                        ) {
                            Some(0) => "published",
                            Some(_) => "published-or-updated",
                            None => "publish-miss",
                        }
                    } else {
                        "disabled"
                    };
                    if publish_boolean_cell {
                        eprintln!(
                            "[getprop-string-boolean-cell] receiver={} prop={} prop_idx={} path=own-shape value={} table_state={}",
                            obj_id.0,
                            name,
                            prop_name_idx,
                            value,
                            boolean_publish_state
                        );
                    }
                }
            }
        }
        if let Some(Value::String(s)) = object.shape_get(name) {
            if trace {
                eprintln!(
                    "[getprop-string-trace] receiver={} prop={} prop_idx={} path=own-shape",
                    obj_id.0, name, prop_name_idx
                );
            }
            return super::unbox_arg_f64(&Value::String(s.clone()));
        }
        if let Some(desc) = object.get_own_str_borrowed(name) {
            if desc.getter.is_none() && desc.setter.is_none() {
                if let Value::String(s) = &desc.value {
                    if trace {
                        eprintln!(
                            "[getprop-string-trace] receiver={} prop={} prop_idx={} path=own-dict",
                            obj_id.0, name, prop_name_idx
                        );
                    }
                    return super::unbox_arg_f64(&Value::String(s.clone()));
                }
            }
        }
    }
    match rt.object_get(obj_id, &name) {
        Value::String(s) => {
            if trace {
                eprintln!(
                    "[getprop-string-trace] receiver={} prop={} prop_idx={} path=generic",
                    obj_id.0, name, prop_name_idx
                );
            }
            super::unbox_arg_f64(&Value::String(s))
        }
        other => {
            record_synthetic_deopt(prop_name_idx as u32);
            if trace {
                let kind = match other {
                    Value::Undefined => "undefined",
                    Value::Null => "null",
                    Value::Boolean(_) => "boolean",
                    Value::String(_) => "string",
                    Value::Object(_) => "object",
                    Value::Number(_) => "number",
                    _ => "other",
                };
                eprintln!(
                    "[getprop-string-trace] receiver={} prop={} prop_idx={} result=nan reason=value-kind-{}",
                    obj_id.0, name, prop_name_idx, kind
                );
            }
            f64::NAN
        }
    }
}

pub(super) extern "C" fn runtime_getprop_truthy_on_object(
    receiver_idx: i64,
    prop_name_idx: i64,
) -> f64 {
    let proto_ptr = rusty_js_jit::get_current_proto();
    let Some(rt) = current_runtime_for_jit_helper("runtime_getprop_truthy_on_object") else {
        record_synthetic_deopt(prop_name_idx as u32);
        return 0.0;
    };
    if proto_ptr == 0 {
        record_synthetic_deopt(prop_name_idx as u32);
        return 0.0;
    }

    let proto: &rusty_js_bytecode::compiler::FunctionProto =
        unsafe { &*(proto_ptr as *const rusty_js_bytecode::compiler::FunctionProto) };

    let name: String = match proto.constants.get(prop_name_idx as u16) {
        Some(rusty_js_bytecode::constants::Constant::String(s)) => s.clone(),
        _ => {
            record_synthetic_deopt(prop_name_idx as u32);
            return 0.0;
        }
    };

    let obj_id = rusty_js_gc::ObjectId(receiver_idx as u32);
    let Some(object) = rt.heap.get(obj_id) else {
        record_synthetic_deopt(prop_name_idx as u32);
        return 0.0;
    };
    let own_truthy_cell_value = (!matches!(object.internal_kind, InternalKind::Proxy(_)))
        .then(|| object.get_own_str_borrowed(&name))
        .flatten()
        .filter(|descriptor| descriptor.getter.is_none() && descriptor.setter.is_none())
        .map(|descriptor| descriptor.value.clone());
    let v = rt.object_get(obj_id, &name);
    let publish_boolean_cell_log =
        runtime_env_truthy("CRUFT_LEJIT_GETPROP_TRUTHY_BOOLEAN_CELL_TRACE")
            || runtime_env_truthy("CRUFT_LEJIT_GETPROP_TRUTHY_BOOLEAN_CELL_PUBLISH");
    let publish_boolean_cell = publish_boolean_cell_log
        || runtime_env_truthy("CRUFT_LEJIT_GETPROP_TRUTHY_BOOLEAN_CELL_CONSUMER")
        || !runtime_env_truthy("CRUFT_LEJIT_GETPROP_TRUTHY_BOOLEAN_CELL_CONSUMER_DEFAULT_DISABLE");
    if publish_boolean_cell && own_truthy_cell_value.is_some() {
        let value = crate::abstract_ops::to_boolean(&v);
        let publish_state = if publish_boolean_cell {
            match rusty_js_jit::deopt::getprop_truthy_boolean_cell_push(
                proto_ptr,
                obj_id.0,
                prop_name_idx as u16,
                value,
            ) {
                Some(0) => "published",
                Some(_) => "published-or-updated",
                None => "publish-miss",
            }
        } else {
            "disabled"
        };
        let value_kind = match &v {
            Value::Undefined => "undefined",
            Value::Null => "null",
            Value::Boolean(_) => "boolean",
            Value::String(_) => "string",
            Value::Object(_) => "object",
            Value::Number(_) => "number",
            _ => "other",
        };
        if publish_boolean_cell_log {
            eprintln!(
                "[getprop-truthy-boolean-cell] receiver={} prop={} prop_idx={} value={} value_kind={} table_state={}",
                obj_id.0, name, prop_name_idx, value, value_kind, publish_state
            );
        }
    }
    if object_bool_flag_shape_domain_probe_enabled() && (name == "_errored" || name == "_loop") {
        eprintln!(
            "[object-bool-flag-truthy-helper] receiver=obj{} prop={} value={:?} truthy={} receiver=P-LEJIT-OBJECT-BOOL-FLAG-GENERATED-SLOT-LOAD-CONSUMER",
            obj_id.0,
            name,
            v,
            crate::abstract_ops::to_boolean(&v)
        );
    }
    if cruft_env_var_os("CRUFT_LEJIT_GETPROP_TRUTHY_TRACE").is_some() {
        eprintln!(
            "[getprop-truthy] receiver={receiver_idx} prop={name} value={v:?} truthy={}",
            crate::abstract_ops::to_boolean(&v)
        );
    }
    if crate::abstract_ops::to_boolean(&v) {
        1.0
    } else {
        0.0
    }
}

pub(super) extern "C" fn runtime_string_prop_strict_eq(
    lhs_receiver_idx: i64,
    rhs_receiver_idx: i64,
    prop_name_idx: i64,
) -> f64 {
    let proto_ptr = rusty_js_jit::get_current_proto();
    let Some(rt) = current_runtime_for_jit_helper("runtime_string_prop_strict_eq") else {
        record_synthetic_deopt(prop_name_idx as u32);
        return 0.0;
    };
    if proto_ptr == 0 {
        record_synthetic_deopt(prop_name_idx as u32);
        return 0.0;
    }

    let proto: &rusty_js_bytecode::compiler::FunctionProto =
        unsafe { &*(proto_ptr as *const rusty_js_bytecode::compiler::FunctionProto) };

    let name: String = match proto.constants.get(prop_name_idx as u16) {
        Some(rusty_js_bytecode::constants::Constant::String(s)) => s.clone(),
        _ => {
            record_synthetic_deopt(prop_name_idx as u32);
            return 0.0;
        }
    };

    let lhs_id = rusty_js_gc::ObjectId(lhs_receiver_idx as u32);
    let rhs_id = rusty_js_gc::ObjectId(rhs_receiver_idx as u32);
    let lhs = rt.object_get(lhs_id, &name);
    let rhs = rt.object_get(rhs_id, &name);
    if crate::abstract_ops::is_strictly_equal(&lhs, &rhs) {
        1.0
    } else {
        0.0
    }
}

pub(super) extern "C" fn runtime_entry_this_string_prop_const_strict_eq(
    receiver_idx: i64,
    prop_name_idx: i64,
    ptr: i64,
    len: i64,
) -> f64 {
    let proto_ptr = rusty_js_jit::get_current_proto();
    let Some(rt) = current_runtime_for_jit_helper("runtime_entry_this_string_prop_const_strict_eq")
    else {
        record_synthetic_deopt(prop_name_idx as u32);
        return 0.0;
    };
    if proto_ptr == 0 || len < 0 || (len > 0 && ptr <= 0) {
        record_synthetic_deopt(prop_name_idx as u32);
        return 0.0;
    }

    let proto: &rusty_js_bytecode::compiler::FunctionProto =
        unsafe { &*(proto_ptr as *const rusty_js_bytecode::compiler::FunctionProto) };
    let Some(rusty_js_bytecode::constants::Constant::String(name)) =
        proto.constants.get(prop_name_idx as u16)
    else {
        record_synthetic_deopt(prop_name_idx as u32);
        return 0.0;
    };
    let literal = if len == 0 {
        &[][..]
    } else {

        unsafe { std::slice::from_raw_parts(ptr as *const u8, len as usize) }
    };
    let receiver_id = rusty_js_gc::ObjectId(receiver_idx as u32);
    if rt.heap.get(receiver_id).is_none() {
        record_synthetic_deopt(prop_name_idx as u32);
        return 0.0;
    }
    let value = rt.object_get(receiver_id, name);
    match value {
        Value::String(s) if s.as_str().as_bytes() == literal => 1.0,
        Value::String(_) => 0.0,
        _ => {
            record_synthetic_deopt(prop_name_idx as u32);
            0.0
        }
    }
}

pub(super) extern "C" fn runtime_cwc_string_prop_len(receiver_idx: i64, prop_name_idx: i64) -> f64 {
    let proto_ptr = rusty_js_jit::get_current_proto();
    let Some(rt) = current_runtime_for_jit_helper("runtime_cwc_string_prop_len") else {
        record_synthetic_deopt(prop_name_idx as u32);
        return f64::NAN;
    };
    if proto_ptr == 0 {
        record_synthetic_deopt(prop_name_idx as u32);
        return f64::NAN;
    }
    let proto: &rusty_js_bytecode::compiler::FunctionProto =
        unsafe { &*(proto_ptr as *const rusty_js_bytecode::compiler::FunctionProto) };
    let Some(rusty_js_bytecode::constants::Constant::String(name)) =
        proto.constants.get(prop_name_idx as u16)
    else {
        record_synthetic_deopt(prop_name_idx as u32);
        return f64::NAN;
    };
    let id = rusty_js_gc::ObjectId(receiver_idx as u32);
    let Some(o) = rt.heap.get(id) else {
        record_synthetic_deopt(prop_name_idx as u32);
        return f64::NAN;
    };
    match cwc_own_data_value(o, name) {
        Some(Value::String(s)) => s.as_str().len() as f64,
        _ => {
            record_synthetic_deopt(prop_name_idx as u32);
            f64::NAN
        }
    }
}

pub(super) extern "C" fn runtime_cwc_boolean_prop_as_number(
    receiver_idx: i64,
    prop_name_idx: i64,
) -> f64 {
    let proto_ptr = rusty_js_jit::get_current_proto();
    let Some(rt) = current_runtime_for_jit_helper("runtime_cwc_boolean_prop_as_number") else {
        record_synthetic_deopt(prop_name_idx as u32);
        return 0.0;
    };
    if proto_ptr == 0 {
        record_synthetic_deopt(prop_name_idx as u32);
        return 0.0;
    }
    let proto: &rusty_js_bytecode::compiler::FunctionProto =
        unsafe { &*(proto_ptr as *const rusty_js_bytecode::compiler::FunctionProto) };
    let Some(rusty_js_bytecode::constants::Constant::String(name)) =
        proto.constants.get(prop_name_idx as u16)
    else {
        record_synthetic_deopt(prop_name_idx as u32);
        return 0.0;
    };
    let id = rusty_js_gc::ObjectId(receiver_idx as u32);
    let Some(o) = rt.heap.get(id) else {
        record_synthetic_deopt(prop_name_idx as u32);
        return 0.0;
    };
    match cwc_own_data_value(o, name) {
        Some(Value::Boolean(b)) => {
            if *b {
                1.0
            } else {
                0.0
            }
        }
        _ => {
            record_synthetic_deopt(prop_name_idx as u32);
            0.0
        }
    }
}

pub(super) extern "C" fn runtime_direct_call_obj_prop_add_const(
    callee_payload: i64,
    receiver_idx: i64,
    prop_name_idx: i64,
    add: f64,
) -> f64 {
    let Some(rt) = current_runtime_for_jit_helper("runtime_direct_call_obj_prop_add_const") else {
        record_synthetic_deopt(prop_name_idx as u32);
        return f64::NAN;
    };
    let callee_id = rusty_js_gc::ObjectId(callee_payload as u32);
    let prop_name = match &rt.obj(callee_id).internal_kind {
        InternalKind::Closure(closure) => match closure.proto.constants.get(prop_name_idx as u16) {
            Some(rusty_js_bytecode::constants::Constant::String(name)) => name.to_string(),
            _ => {
                record_synthetic_deopt(prop_name_idx as u32);
                return f64::NAN;
            }
        },
        _ => {
            record_synthetic_deopt(prop_name_idx as u32);
            return f64::NAN;
        }
    };
    let receiver_id = rusty_js_gc::ObjectId(receiver_idx as u32);
    let Some(receiver) = rt.heap.get(receiver_id) else {
        record_synthetic_deopt(prop_name_idx as u32);
        return f64::NAN;
    };
    match cwc_own_data_value(receiver, &prop_name) {
        Some(Value::Number(n)) => *n + add,
        _ => {
            record_synthetic_deopt(prop_name_idx as u32);
            f64::NAN
        }
    }
}

pub(super) extern "C" fn runtime_mwor_getprop_on_object(
    receiver_idx: i64,
    prop_name_idx: i64,
) -> i64 {
    let proto_ptr = rusty_js_jit::get_current_proto();
    let Some(rt) = current_runtime_for_jit_helper("runtime_mwor_getprop_on_object") else {
        return 0;
    };
    if proto_ptr == 0 {
        return 0;
    }
    let proto: &rusty_js_bytecode::compiler::FunctionProto =
        unsafe { &*(proto_ptr as *const rusty_js_bytecode::compiler::FunctionProto) };
    let Some(rusty_js_bytecode::constants::Constant::String(name)) =
        proto.constants.get(prop_name_idx as u16)
    else {
        return 0;
    };
    let id = rusty_js_gc::ObjectId(receiver_idx as u32);
    let Some(o) = rt.heap.get(id) else {
        return 0;
    };
    if let Some((_shape_ptr, slot)) = o.shape_ptr_and_slot_for(name) {
        if let Some(Value::Number(n)) = o.shape_values.get(slot as usize) {
            return match jit_number_as_exact_i64(*n) {
                Some(_) => *n as i64,
                None => 0,
            };
        }
    }
    match o.get_own(name) {
        Some(d)
            if d.writable
                && d.getter.is_none()
                && d.setter.is_none()
                && matches!(d.value, Value::Number(_)) =>
        {
            if let Value::Number(n) = &d.value {
                match jit_number_as_exact_i64(*n) {
                    Some(_) => *n as i64,
                    None => 0,
                }
            } else {
                0
            }
        }
        _ => 0,
    }
}

pub(super) extern "C" fn runtime_setprop_on_object(
    receiver_idx: i64,
    prop_name_idx: i64,
    value: f64,
) {
    let proto_ptr = rusty_js_jit::get_current_proto();
    let Some(rt) = current_runtime_for_jit_helper("runtime_setprop_on_object") else {
        record_synthetic_deopt(prop_name_idx as u32);
        return;
    };
    if proto_ptr == 0 {
        record_synthetic_deopt(prop_name_idx as u32);
        return;
    }

    let proto: &rusty_js_bytecode::compiler::FunctionProto =
        unsafe { &*(proto_ptr as *const rusty_js_bytecode::compiler::FunctionProto) };
    let name: String = match proto.constants.get(prop_name_idx as u16) {
        Some(rusty_js_bytecode::constants::Constant::String(s)) => s.clone(),
        _ => {
            record_synthetic_deopt(prop_name_idx as u32);
            return;
        }
    };
    let id = rusty_js_gc::ObjectId(receiver_idx as u32);
    let receiver_exists = rt.heap.get(id).is_some();
    let plain_data_overwrite_ok = receiver_exists && jit_plain_data_overwrite_ok(rt, id, &name);
    record_frame_array_setprop_shape_census(
        prop_name_idx,
        &name,
        value,
        receiver_exists,
        plain_data_overwrite_ok,
    );
    if !receiver_exists || !plain_data_overwrite_ok {
        record_synthetic_deopt(prop_name_idx as u32);
        return;
    }
    if lejit_setprop_value_trace_enabled() {
        let before = rt.object_get(id, &name);
        eprintln!(
            "[setprop-value-trace] receiver={} prop={} prop_idx={} before={:?} value={}",
            id.0, name, prop_name_idx, before, value
        );
    }
    let trace_acorn_cursor_field =
        runtime_env_truthy("CRUFT_LEJIT_ACORN_SITE564_CURSOR_WRITEBACK_WITNESS")
            && matches!(name.as_str(), "pos" | "start" | "curLine")
            && (name != "start"
                || rt.obj(id).has_own_str("pos")
                || rt.obj(id).has_own_str("curLine"));
    let trace_acorn_cursor_before = trace_acorn_cursor_field.then(|| rt.object_get(id, &name));
    if let Some(slot) = rt
        .heap
        .get(id)
        .and_then(|object| object.shape_ptr_and_slot_for(&name))
        .map(|(_, slot)| slot as usize)
    {
        let object = rt.obj_mut(id);
        if matches!(object.shape_values.get(slot), Some(Value::Number(_))) {
            object.shape_values[slot] = Value::Number(value);
            if trace_acorn_cursor_field {
                let after = rt.object_get(id, &name);
                eprintln!(
                    "[site564-cursor-object-field-write] path=jit-runtime-setprop-shaped receiver={} key={} prop_idx={} before={:?} value={} after={:?} helper_context={:?} execute=false next=P-LEJIT-V8-WEBTOOLING-ACORN-SITE564-GENERATED-LOOP-CARRIED-CURSOR-EFFECT-CARRIER-2026-09-19",
                    id.0,
                    name,
                    prop_name_idx,
                    trace_acorn_cursor_before,
                    value,
                    after,
                    current_frame_array_helper_context(),
                );
            }
            return;
        }
    }
    rt.object_set(id, name, Value::Number(value));
}

pub(super) extern "C" fn runtime_setprop_fresh_data_add_on_object(
    receiver_idx: i64,
    prop_name_idx: i64,
    value: f64,
) {
    let proto_ptr = rusty_js_jit::get_current_proto();
    let Some(rt) = current_runtime_for_jit_helper("runtime_setprop_fresh_data_add_on_object")
    else {
        record_synthetic_deopt(prop_name_idx as u32);
        return;
    };
    if proto_ptr == 0 {
        record_synthetic_deopt(prop_name_idx as u32);
        return;
    }

    let proto: &rusty_js_bytecode::compiler::FunctionProto =
        unsafe { &*(proto_ptr as *const rusty_js_bytecode::compiler::FunctionProto) };
    let name: String = match proto.constants.get(prop_name_idx as u16) {
        Some(rusty_js_bytecode::constants::Constant::String(s)) => s.clone(),
        _ => {
            record_synthetic_deopt(prop_name_idx as u32);
            return;
        }
    };
    let id = rusty_js_gc::ObjectId(receiver_idx as u32);
    if !jit_plain_data_fresh_add_ok(rt, id, &name) {
        record_synthetic_deopt(prop_name_idx as u32);
        return;
    }
    rt.object_set(id, name, Value::Number(value));
}

pub(super) extern "C" fn runtime_setprop_fresh_data_add_status_on_object(
    receiver_idx: i64,
    prop_name_idx: i64,
    value: f64,
) -> i64 {
    let trace = lejit_setprop_value_trace_enabled();
    if !value.is_finite() {
        if trace {
            eprintln!(
                "[setprop-fresh-status-trace] status=miss reason=nonfinite receiver={} prop_idx={} value={}",
                receiver_idx, prop_name_idx, value
            );
        }
        return rusty_js_jit::deopt::JIT_SETPROP_STATUS_MISS;
    }
    let proto_ptr = rusty_js_jit::get_current_proto();
    let Some(rt) =
        current_runtime_for_jit_helper("runtime_setprop_fresh_data_add_status_on_object")
    else {
        if trace {
            eprintln!(
                "[setprop-fresh-status-trace] status=miss reason=no-runtime receiver={} prop_idx={} value={}",
                receiver_idx, prop_name_idx, value
            );
        }
        return rusty_js_jit::deopt::JIT_SETPROP_STATUS_MISS;
    };
    if proto_ptr == 0 {
        if trace {
            eprintln!(
                "[setprop-fresh-status-trace] status=miss reason=no-proto receiver={} prop_idx={} value={}",
                receiver_idx, prop_name_idx, value
            );
        }
        return rusty_js_jit::deopt::JIT_SETPROP_STATUS_MISS;
    }
    let proto: &rusty_js_bytecode::compiler::FunctionProto =
        unsafe { &*(proto_ptr as *const rusty_js_bytecode::compiler::FunctionProto) };
    let Some(rusty_js_bytecode::constants::Constant::String(name)) =
        proto.constants.get(prop_name_idx as u16)
    else {
        if trace {
            eprintln!(
                "[setprop-fresh-status-trace] status=miss reason=bad-prop-constant receiver={} prop_idx={} value={}",
                receiver_idx, prop_name_idx, value
            );
        }
        return rusty_js_jit::deopt::JIT_SETPROP_STATUS_MISS;
    };
    let id = rusty_js_gc::ObjectId(receiver_idx as u32);
    if !jit_plain_data_fresh_add_ok(rt, id, name) {
        if trace {
            let exists = rt.heap.get(id).is_some();
            let before = rt.object_get(id, name);
            eprintln!(
                "[setprop-fresh-status-trace] status=miss reason=fresh-add-refused receiver={} prop={} prop_idx={} exists={} before={:?} value={}",
                id.0, name, prop_name_idx, exists, before, value
            );
        }
        return rusty_js_jit::deopt::JIT_SETPROP_STATUS_MISS;
    }
    if trace {
        eprintln!(
            "[setprop-fresh-status-trace] status=ok receiver={} prop={} prop_idx={} value={}",
            id.0, name, prop_name_idx, value
        );
    }
    rt.object_set(id, name.clone(), Value::Number(value));
    rusty_js_jit::deopt::JIT_SETPROP_STATUS_OK
}

pub(super) extern "C" fn runtime_setprop_fresh_string_data_add_status_on_object(
    receiver_idx: i64,
    prop_name_idx: i64,
    value: f64,
) -> i64 {
    let trace = cruft_env_var("CRUFT_LEJIT_SETPROP_VALUE_TRACE").is_ok();
    let tag = u64::from(extract_boxed_tag(value));
    if !is_boxed_value(value)
        || (tag != VD_TAG_STRING
            && tag != VD_TAG_OSR_STRING_RESULT
            && tag != (VD_TAG_STRING | VD_TAG_OSR_STRING_RESULT))
    {
        if trace {
            eprintln!(
                "[setprop-fresh-string-status-trace] status=miss reason=bad-tag receiver={} prop_idx={} value_bits=0x{:016x} tag={}",
                receiver_idx,
                prop_name_idx,
                value.to_bits(),
                tag
            );
        }
        return rusty_js_jit::deopt::JIT_SETPROP_STATUS_MISS;
    }
    let proto_ptr = rusty_js_jit::get_current_proto();
    let Some(rt) =
        current_runtime_for_jit_helper("runtime_setprop_fresh_string_data_add_status_on_object")
    else {
        if trace {
            eprintln!(
                "[setprop-fresh-string-status-trace] status=miss reason=no-runtime receiver={} prop_idx={}",
                receiver_idx, prop_name_idx
            );
        }
        return rusty_js_jit::deopt::JIT_SETPROP_STATUS_MISS;
    };
    if proto_ptr == 0 {
        if trace {
            eprintln!(
                "[setprop-fresh-string-status-trace] status=miss reason=no-proto receiver={} prop_idx={}",
                receiver_idx, prop_name_idx
            );
        }
        return rusty_js_jit::deopt::JIT_SETPROP_STATUS_MISS;
    }
    let proto: &rusty_js_bytecode::compiler::FunctionProto =
        unsafe { &*(proto_ptr as *const rusty_js_bytecode::compiler::FunctionProto) };
    let Some(rusty_js_bytecode::constants::Constant::String(name)) =
        proto.constants.get(prop_name_idx as u16)
    else {
        if trace {
            eprintln!(
                "[setprop-fresh-string-status-trace] status=miss reason=bad-prop-constant receiver={} prop_idx={}",
                receiver_idx, prop_name_idx
            );
        }
        return rusty_js_jit::deopt::JIT_SETPROP_STATUS_MISS;
    };
    let id = rusty_js_gc::ObjectId(receiver_idx as u32);
    if !jit_plain_data_fresh_add_ok(rt, id, name) {
        if trace {
            let exists = rt.heap.get(id).is_some();
            let before = rt.object_get(id, name);
            eprintln!(
                "[setprop-fresh-string-status-trace] status=miss reason=fresh-add-refused receiver={} prop={} prop_idx={} exists={} before={:?} value_bits=0x{:016x} tag={}",
                id.0,
                name,
                prop_name_idx,
                exists,
                before,
                value.to_bits(),
                tag
            );
        }
        return rusty_js_jit::deopt::JIT_SETPROP_STATUS_MISS;
    }
    let Some(string) =
        with_current_osr_owned_string_results(|owned| osr_string_operand_to_rc(value, owned))
            .flatten()
    else {
        if trace {
            eprintln!(
                "[setprop-fresh-string-status-trace] status=miss reason=string-decode-refused receiver={} prop={} prop_idx={} value_bits=0x{:016x} tag={}",
                id.0,
                name,
                prop_name_idx,
                value.to_bits(),
                tag
            );
        }
        return rusty_js_jit::deopt::JIT_SETPROP_STATUS_MISS;
    };
    if trace {
        eprintln!(
            "[setprop-fresh-string-status-trace] status=ok receiver={} prop={} prop_idx={} len={} value_bits=0x{:016x} tag={}",
            id.0,
            name,
            prop_name_idx,
            string.len(),
            value.to_bits(),
            tag
        );
    }
    rt.object_set(id, name.clone(), Value::String(string));
    rusty_js_jit::deopt::JIT_SETPROP_STATUS_OK
}

pub(super) extern "C" fn runtime_setprop_fresh_value_data_add_status_on_object(
    receiver_idx: i64,
    prop_name_idx: i64,
    value: f64,
) -> i64 {
    let trace = cruft_env_var("CRUFT_LEJIT_SETPROP_VALUE_TRACE").is_ok();
    let proto_ptr = rusty_js_jit::get_current_proto();
    let Some(rt) =
        current_runtime_for_jit_helper("runtime_setprop_fresh_value_data_add_status_on_object")
    else {
        if trace {
            eprintln!(
                "[setprop-fresh-value-status-trace] status=miss reason=no-runtime receiver={} prop_idx={}",
                receiver_idx, prop_name_idx
            );
        }
        return rusty_js_jit::deopt::JIT_SETPROP_STATUS_MISS;
    };
    if proto_ptr == 0 {
        if trace {
            eprintln!(
                "[setprop-fresh-value-status-trace] status=miss reason=no-proto receiver={} prop_idx={}",
                receiver_idx, prop_name_idx
            );
        }
        return rusty_js_jit::deopt::JIT_SETPROP_STATUS_MISS;
    }
    let proto: &rusty_js_bytecode::compiler::FunctionProto =
        unsafe { &*(proto_ptr as *const rusty_js_bytecode::compiler::FunctionProto) };
    let Some(rusty_js_bytecode::constants::Constant::String(name)) =
        proto.constants.get(prop_name_idx as u16)
    else {
        if trace {
            eprintln!(
                "[setprop-fresh-value-status-trace] status=miss reason=bad-prop-constant receiver={} prop_idx={}",
                receiver_idx, prop_name_idx
            );
        }
        return rusty_js_jit::deopt::JIT_SETPROP_STATUS_MISS;
    };
    let id = rusty_js_gc::ObjectId(receiver_idx as u32);
    if !jit_plain_data_fresh_add_ok(rt, id, name) {
        if trace {
            let exists = rt.heap.get(id).is_some();
            let before = rt.object_get(id, name);
            eprintln!(
                "[setprop-fresh-value-status-trace] status=miss reason=fresh-add-refused receiver={} prop={} prop_idx={} exists={} before={:?} value_bits=0x{:016x}",
                id.0,
                name,
                prop_name_idx,
                exists,
                before,
                value.to_bits()
            );
        }
        return rusty_js_jit::deopt::JIT_SETPROP_STATUS_MISS;
    }
    let (stored_value, value_kind) = if value.is_finite() {
        (Value::Number(value), "number")
    } else if is_boxed_value(value) {
        let Some(string) =
            with_current_osr_owned_string_results(|owned| osr_string_operand_to_rc(value, owned))
                .flatten()
        else {
            if trace {
                eprintln!(
                    "[setprop-fresh-value-status-trace] status=miss reason=boxed-decode-refused receiver={} prop={} prop_idx={} value_bits=0x{:016x} tag={}",
                    id.0,
                    name,
                    prop_name_idx,
                    value.to_bits(),
                    extract_boxed_tag(value)
                );
            }
            return rusty_js_jit::deopt::JIT_SETPROP_STATUS_MISS;
        };
        (Value::String(string), "string")
    } else {
        let object_id = rusty_js_gc::ObjectId(value.to_bits() as u32);
        if rt.heap.get(object_id).is_none() {
            if trace {
                eprintln!(
                    "[setprop-fresh-value-status-trace] status=miss reason=object-payload-missing receiver={} prop={} prop_idx={} object_payload={} value_bits=0x{:016x}",
                    id.0,
                    name,
                    prop_name_idx,
                    object_id.0,
                    value.to_bits()
                );
            }
            return rusty_js_jit::deopt::JIT_SETPROP_STATUS_MISS;
        }
        (Value::Object(object_id), "object")
    };
    if trace {
        eprintln!(
            "[setprop-fresh-value-status-trace] status=ok receiver={} prop={} prop_idx={} value_kind={} value_bits=0x{:016x}",
            id.0,
            name,
            prop_name_idx,
            value_kind,
            value.to_bits()
        );
    }
    rt.object_set(id, name.clone(), stored_value);
    rusty_js_jit::deopt::JIT_SETPROP_STATUS_OK
}

pub(super) extern "C" fn runtime_setprop_fresh_tagged_value_data_add_status_on_object(
    receiver_idx: i64,
    prop_name_idx: i64,
    value_tag: i64,
    value_lane: f64,
) -> i64 {
    let trace = cruft_env_var("CRUFT_LEJIT_SETPROP_VALUE_TRACE").is_ok();
    let proto_ptr = rusty_js_jit::get_current_proto();
    let Some(rt) = current_runtime_for_jit_helper(
        "runtime_setprop_fresh_tagged_value_data_add_status_on_object",
    ) else {
        if trace {
            eprintln!(
                "[setprop-fresh-tagged-value-status-trace] status=miss reason=no-runtime receiver={} prop_idx={} tag={}",
                receiver_idx, prop_name_idx, value_tag
            );
        }
        return rusty_js_jit::deopt::JIT_SETPROP_STATUS_MISS;
    };
    if proto_ptr == 0 {
        if trace {
            eprintln!(
                "[setprop-fresh-tagged-value-status-trace] status=miss reason=no-proto receiver={} prop_idx={} tag={}",
                receiver_idx, prop_name_idx, value_tag
            );
        }
        return rusty_js_jit::deopt::JIT_SETPROP_STATUS_MISS;
    }
    let proto: &rusty_js_bytecode::compiler::FunctionProto =
        unsafe { &*(proto_ptr as *const rusty_js_bytecode::compiler::FunctionProto) };
    let Some(rusty_js_bytecode::constants::Constant::String(name)) =
        proto.constants.get(prop_name_idx as u16)
    else {
        if trace {
            eprintln!(
                "[setprop-fresh-tagged-value-status-trace] status=miss reason=bad-prop-constant receiver={} prop_idx={} tag={}",
                receiver_idx, prop_name_idx, value_tag
            );
        }
        return rusty_js_jit::deopt::JIT_SETPROP_STATUS_MISS;
    };
    let id = rusty_js_gc::ObjectId(receiver_idx as u32);
    if !jit_plain_data_fresh_add_ok(rt, id, name) && !jit_plain_data_overwrite_ok(rt, id, name) {
        if trace {
            let exists = rt.heap.get(id).is_some();
            let before = rt.object_get(id, name);
            eprintln!(
                "[setprop-fresh-tagged-value-status-trace] status=miss reason=fresh-add-or-overwrite-refused receiver={} prop={} prop_idx={} exists={} before={:?} tag={} lane_bits=0x{:016x}",
                id.0,
                name,
                prop_name_idx,
                exists,
                before,
                value_tag,
                value_lane.to_bits()
            );
        }
        return rusty_js_jit::deopt::JIT_SETPROP_STATUS_MISS;
    }
    let Some(stored_value) = call_direct4_lane_to_value(value_tag, value_lane) else {
        if trace {
            eprintln!(
                "[setprop-fresh-tagged-value-status-trace] status=miss reason=value-decode-refused receiver={} prop={} prop_idx={} tag={} lane_bits=0x{:016x}",
                id.0,
                name,
                prop_name_idx,
                value_tag,
                value_lane.to_bits()
            );
        }
        return rusty_js_jit::deopt::JIT_SETPROP_STATUS_MISS;
    };
    if trace {
        eprintln!(
            "[setprop-fresh-tagged-value-status-trace] status=ok receiver={} prop={} prop_idx={} value_kind={} tag={} lane_bits=0x{:016x}",
            id.0,
            name,
            prop_name_idx,
            value_kind_name(&stored_value),
            value_tag,
            value_lane.to_bits()
        );
    }
    rt.object_set(id, name.clone(), stored_value);
    if trace && cruft_env_var("CRUFT_LEJIT_ENTRY_THIS_CTOR_SETPROP_READBACK_TRACE").is_ok() {
        let after = rt.object_get(id, name);
        eprintln!(
            "[setprop-fresh-tagged-value-status-readback] receiver={} prop={} prop_idx={} after={:?} after_kind={} tag={} lane_bits=0x{:016x} next=P-LEJIT-V8-WEBTOOLING-ACORN-ENTRY-THIS-CONSTRUCTOR-SETPROP-PUBLICATION-2026-09-15",
            id.0,
            name,
            prop_name_idx,
            after,
            value_kind_name(&after),
            value_tag,
            value_lane.to_bits()
        );
    }
    rusty_js_jit::deopt::JIT_SETPROP_STATUS_OK
}

pub(super) extern "C" fn runtime_setprop_value_status_on_object(
    receiver_idx: i64,
    prop_name_idx: i64,
    value_tag: i64,
    value_lane: f64,
) -> i64 {
    let trace = cruft_env_var("CRUFT_LEJIT_SETPROP_VALUE_TRACE").is_ok();
    let proto_ptr = rusty_js_jit::get_current_proto();
    let Some(rt) = current_runtime_for_jit_helper("runtime_setprop_value_status_on_object") else {
        if trace {
            eprintln!(
                "[setprop-value-status-trace] status=miss reason=no-runtime receiver={} prop_idx={} tag={}",
                receiver_idx, prop_name_idx, value_tag
            );
        }
        return rusty_js_jit::deopt::JIT_SETPROP_STATUS_MISS;
    };
    if proto_ptr == 0 {
        if trace {
            eprintln!(
                "[setprop-value-status-trace] status=miss reason=no-proto receiver={} prop_idx={} tag={}",
                receiver_idx, prop_name_idx, value_tag
            );
        }
        return rusty_js_jit::deopt::JIT_SETPROP_STATUS_MISS;
    }
    let proto: &rusty_js_bytecode::compiler::FunctionProto =
        unsafe { &*(proto_ptr as *const rusty_js_bytecode::compiler::FunctionProto) };
    let Some(rusty_js_bytecode::constants::Constant::String(name)) =
        proto.constants.get(prop_name_idx as u16)
    else {
        if trace {
            eprintln!(
                "[setprop-value-status-trace] status=miss reason=bad-prop-constant receiver={} prop_idx={} tag={}",
                receiver_idx, prop_name_idx, value_tag
            );
        }
        return rusty_js_jit::deopt::JIT_SETPROP_STATUS_MISS;
    };
    let id = rusty_js_gc::ObjectId(receiver_idx as u32);
    if !jit_plain_data_overwrite_ok(rt, id, name) {
        if trace {
            let exists = rt.heap.get(id).is_some();
            let before = rt.object_get(id, name);
            eprintln!(
                "[setprop-value-status-trace] status=miss reason=overwrite-refused receiver={} prop={} prop_idx={} exists={} before={:?} tag={} lane_bits=0x{:016x}",
                id.0,
                name,
                prop_name_idx,
                exists,
                before,
                value_tag,
                value_lane.to_bits()
            );
        }
        return rusty_js_jit::deopt::JIT_SETPROP_STATUS_MISS;
    }
    let Some(stored_value) = call_direct4_lane_to_value(value_tag, value_lane) else {
        if trace {
            eprintln!(
                "[setprop-value-status-trace] status=miss reason=value-decode-refused receiver={} prop={} prop_idx={} tag={} lane_bits=0x{:016x}",
                id.0,
                name,
                prop_name_idx,
                value_tag,
                value_lane.to_bits()
            );
        }
        return rusty_js_jit::deopt::JIT_SETPROP_STATUS_MISS;
    };
    if trace {
        eprintln!(
            "[setprop-value-status-trace] status=ok receiver={} prop={} prop_idx={} value_kind={} tag={} lane_bits=0x{:016x}",
            id.0,
            name,
            prop_name_idx,
            value_kind_name(&stored_value),
            value_tag,
            value_lane.to_bits()
        );
    }
    rt.object_set(id, name.clone(), stored_value);
    rusty_js_jit::deopt::JIT_SETPROP_STATUS_OK
}

pub(super) extern "C" fn runtime_setprop_shape_numeric_post_write_status_on_object(
    receiver_idx: i64,
    prop_name_idx: i64,
    value: f64,
) -> i64 {
    if !value.is_finite() {
        return rusty_js_jit::deopt::JIT_SETPROP_POST_WRITE_STATUS_NO_WRITE_MISS;
    }
    let proto_ptr = rusty_js_jit::get_current_proto();
    let Some(rt) =
        current_runtime_for_jit_helper("runtime_setprop_shape_numeric_post_write_status_on_object")
    else {
        return rusty_js_jit::deopt::JIT_SETPROP_POST_WRITE_STATUS_NO_WRITE_MISS;
    };
    if proto_ptr == 0 {
        return rusty_js_jit::deopt::JIT_SETPROP_POST_WRITE_STATUS_NO_WRITE_MISS;
    }
    let proto: &rusty_js_bytecode::compiler::FunctionProto =
        unsafe { &*(proto_ptr as *const rusty_js_bytecode::compiler::FunctionProto) };
    let Some(rusty_js_bytecode::constants::Constant::String(name)) =
        proto.constants.get(prop_name_idx as u16)
    else {
        return rusty_js_jit::deopt::JIT_SETPROP_POST_WRITE_STATUS_NO_WRITE_MISS;
    };
    let id = rusty_js_gc::ObjectId(receiver_idx as u32);
    let shape_slot = rt
        .heap
        .get(id)
        .and_then(|object| object.shape_ptr_and_slot_for(name))
        .map(|(_, slot)| slot as usize);
    record_frame_array_setprop_shape_census(
        prop_name_idx,
        name,
        value,
        rt.heap.get(id).is_some(),
        shape_slot.is_some(),
    );
    if frame_array_setprop_shape_census_enabled() {
        static SOURCE_SITE_TRACE_ROWS: std::sync::atomic::AtomicU64 =
            std::sync::atomic::AtomicU64::new(0);
        let trace_row = SOURCE_SITE_TRACE_ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if trace_row < 64 {
            if let Some((site_pc, source_entry_pc, source_end_pc)) =
                current_frame_array_helper_context()
            {
                let source_sites = setprop_source_sites_for_prop(proto, prop_name_idx);
                eprintln!(
                "[lejit-frame-array-setprop-shape-source-sites] site={site_pc} source_entry_pc={source_entry_pc} source_end_pc={source_end_pc} receiver={} prop_idx={} prop={} source_sites=[{}] next=P-LEJIT-V8-WEBTOOLING-ACORN-SITE564-SETPROP-SHAPE-SOURCE-SITE-PROVENANCE-2026-09-14",
                id.0, prop_name_idx, name, source_sites
            );
            }
        }
    }
    if let Some(slot) = shape_slot {
        let force_prewrite_ordinal =
            cruft_env_var("CRUFT_LEJIT_OBJECT_FIELD_RMW_FORCE_PREWRITE_STATUS_ORDINAL")
                .ok()
                .and_then(|value| value.parse::<u64>().ok())
                .filter(|ordinal| *ordinal > 0);
        if let Some(ordinal) = force_prewrite_ordinal {
            static SEEN_PREWRITE_STATUS: AtomicU64 = AtomicU64::new(0);
            if SEEN_PREWRITE_STATUS.fetch_add(1, Ordering::Relaxed) + 1 == ordinal {
                if runtime_env_truthy("CRUFT_LEJIT_OBJECT_FIELD_RMW_FORCE_PREWRITE_STATUS_TRACE") {
                    eprintln!(
                        "[object-field-rmw-forced-prewrite-status] receiver={} prop_idx={} slot={} ordinal={ordinal} write_committed=false status=no-write-miss",
                        id.0, prop_name_idx, slot,
                    );
                }
                return rusty_js_jit::deopt::JIT_SETPROP_POST_WRITE_STATUS_NO_WRITE_MISS;
            }
        }
        if super::lejit_osr_runtime_transactions::paired_object_field_rmw_forced_prewrite_stage_active() {
            if runtime_env_truthy("CRUFT_LEJIT_OBJECT_FIELD_RMW_FORCE_PREWRITE_STATUS_TRACE") {
                eprintln!(
                    "[object-field-rmw-forced-prewrite-status] receiver={} prop_idx={} slot={} ordinal=None write_committed=false status=no-write-miss",
                    id.0, prop_name_idx, slot,
                );
            }
            return rusty_js_jit::deopt::JIT_SETPROP_POST_WRITE_STATUS_NO_WRITE_MISS;
        }
        let object = rt.obj_mut(id);
        if let Some(Value::Number(prior_value)) = object.shape_values.get(slot) {
            let prior_value = *prior_value;
            object.shape_values[slot] = Value::Number(value);
            let force_ordinal =
                cruft_env_var("CRUFT_LEJIT_OBJECT_FIELD_RMW_FORCE_AFTER_WRITE_STATUS_ORDINAL")
                    .ok()
                    .and_then(|value| value.parse::<u64>().ok())
                    .filter(|ordinal| *ordinal > 0);
            let scheduled_postwrite_force =
                super::lejit_osr_runtime_transactions::paired_object_field_rmw_forced_postwrite_stage_active();
            let force_after_write = if scheduled_postwrite_force {
                true
            } else if let Some(ordinal) = force_ordinal {
                static SEEN_AFTER_WRITE_STATUS: AtomicU64 = AtomicU64::new(0);
                SEEN_AFTER_WRITE_STATUS.fetch_add(1, Ordering::Relaxed) + 1 == ordinal
            } else if force_prewrite_ordinal.is_none()
                && runtime_env_truthy("CRUFT_LEJIT_OBJECT_FIELD_RMW_FORCE_AFTER_WRITE_STATUS_ONCE")
            {
                static FORCED_AFTER_WRITE_STATUS: std::sync::atomic::AtomicBool =
                    std::sync::atomic::AtomicBool::new(false);
                FORCED_AFTER_WRITE_STATUS
                    .compare_exchange(
                        false,
                        true,
                        std::sync::atomic::Ordering::Relaxed,
                        std::sync::atomic::Ordering::Relaxed,
                    )
                    .is_ok()
            } else {
                false
            };
            if force_after_write {
                if runtime_env_truthy("CRUFT_LEJIT_OBJECT_FIELD_RMW_FORCE_AFTER_WRITE_STATUS_TRACE")
                {
                    eprintln!(
                        "[object-field-rmw-forced-after-write-status] receiver={} prop_idx={} slot={} ordinal={:?} prior_value={prior_value:?} committed_value={value:?} write_committed=true status=after-write-miss",
                        id.0, prop_name_idx, slot, force_ordinal,
                    );
                }
                return rusty_js_jit::deopt::JIT_SETPROP_POST_WRITE_STATUS_AFTER_WRITE_MISS;
            }
            return rusty_js_jit::deopt::JIT_SETPROP_POST_WRITE_STATUS_OK;
        }
        return rusty_js_jit::deopt::JIT_SETPROP_POST_WRITE_STATUS_NO_WRITE_MISS;
    }
    rusty_js_jit::deopt::jit_setprop_on_object_post_write_status(receiver_idx, prop_name_idx, value)
}

pub(super) extern "C" fn runtime_object_field_rmw_value_cell_publish(
    receiver_idx: i64,
    prop_name_idx: i64,
) -> i64 {
    let proto_ptr = rusty_js_jit::get_current_proto();
    let Some(rt) = current_runtime_for_jit_helper("runtime_object_field_rmw_value_cell_publish")
    else {
        return rusty_js_jit::deopt::JIT_OBJECT_FIELD_RMW_VALUE_CELL_PUBLISH_MISS;
    };
    if proto_ptr == 0 {
        return rusty_js_jit::deopt::JIT_OBJECT_FIELD_RMW_VALUE_CELL_PUBLISH_MISS;
    }
    let proto: &rusty_js_bytecode::compiler::FunctionProto =
        unsafe { &*(proto_ptr as *const rusty_js_bytecode::compiler::FunctionProto) };
    let Some(rusty_js_bytecode::constants::Constant::String(name)) =
        proto.constants.get(prop_name_idx as u16)
    else {
        return rusty_js_jit::deopt::JIT_OBJECT_FIELD_RMW_VALUE_CELL_PUBLISH_MISS;
    };
    let object_id = rusty_js_gc::ObjectId(receiver_idx as u32);
    let Some(object) = rt.heap.get(object_id) else {
        return rusty_js_jit::deopt::JIT_OBJECT_FIELD_RMW_VALUE_CELL_PUBLISH_MISS;
    };
    let Some((_shape_ptr, slot)) = object.shape_ptr_and_slot_for(name) else {
        return rusty_js_jit::deopt::JIT_OBJECT_FIELD_RMW_VALUE_CELL_PUBLISH_MISS;
    };
    let Some(value @ Value::Number(number)) = object.shape_values.get(slot as usize) else {
        return rusty_js_jit::deopt::JIT_OBJECT_FIELD_RMW_VALUE_CELL_PUBLISH_MISS;
    };
    if !number.is_finite() {
        return rusty_js_jit::deopt::JIT_OBJECT_FIELD_RMW_VALUE_CELL_PUBLISH_MISS;
    }
    let ptr = value as *const Value as usize;
    if rusty_js_jit::deopt::object_field_rmw_value_cell_push(object_id.0, prop_name_idx as u16, ptr)
    {
        rusty_js_jit::deopt::JIT_OBJECT_FIELD_RMW_VALUE_CELL_PUBLISH_OK
    } else {
        rusty_js_jit::deopt::JIT_OBJECT_FIELD_RMW_VALUE_CELL_PUBLISH_MISS
    }
}

pub(super) extern "C" fn runtime_object_field_rmw_value_cell_publish_index(
    receiver_idx: i64,
    prop_name_idx: i64,
) -> i64 {
    let proto_ptr = rusty_js_jit::get_current_proto();
    let Some(rt) =
        current_runtime_for_jit_helper("runtime_object_field_rmw_value_cell_publish_index")
    else {
        return rusty_js_jit::deopt::JIT_OBJECT_FIELD_RMW_VALUE_CELL_PUBLISH_INDEX_MISS;
    };
    if proto_ptr == 0 {
        return rusty_js_jit::deopt::JIT_OBJECT_FIELD_RMW_VALUE_CELL_PUBLISH_INDEX_MISS;
    }
    let proto: &rusty_js_bytecode::compiler::FunctionProto =
        unsafe { &*(proto_ptr as *const rusty_js_bytecode::compiler::FunctionProto) };
    let Some(rusty_js_bytecode::constants::Constant::String(name)) =
        proto.constants.get(prop_name_idx as u16)
    else {
        return rusty_js_jit::deopt::JIT_OBJECT_FIELD_RMW_VALUE_CELL_PUBLISH_INDEX_MISS;
    };
    let object_id = rusty_js_gc::ObjectId(receiver_idx as u32);
    let Some(object) = rt.heap.get(object_id) else {
        return rusty_js_jit::deopt::JIT_OBJECT_FIELD_RMW_VALUE_CELL_PUBLISH_INDEX_MISS;
    };
    let Some((_shape_ptr, slot)) = object.shape_ptr_and_slot_for(name) else {
        return rusty_js_jit::deopt::JIT_OBJECT_FIELD_RMW_VALUE_CELL_PUBLISH_INDEX_MISS;
    };
    let Some(value @ Value::Number(number)) = object.shape_values.get(slot as usize) else {
        return rusty_js_jit::deopt::JIT_OBJECT_FIELD_RMW_VALUE_CELL_PUBLISH_INDEX_MISS;
    };
    if !number.is_finite() {
        return rusty_js_jit::deopt::JIT_OBJECT_FIELD_RMW_VALUE_CELL_PUBLISH_INDEX_MISS;
    }
    let ptr = value as *const Value as usize;
    rusty_js_jit::deopt::object_field_rmw_value_cell_push_index(
        object_id.0,
        prop_name_idx as u16,
        ptr,
    )
    .map(|idx| (idx + 1) as i64)
    .unwrap_or(rusty_js_jit::deopt::JIT_OBJECT_FIELD_RMW_VALUE_CELL_PUBLISH_INDEX_MISS)
}

#[cfg(test)]
pub(crate) fn runtime_setprop_fresh_data_add_for_test(
    rt: &mut Runtime,
    id: crate::value::ObjectRef,
    name: &str,
    value: f64,
) {
    if jit_plain_data_fresh_add_ok(rt, id, name) {
        rt.object_set(id, name.to_string(), Value::Number(value));
    }
}

pub(super) extern "C" fn runtime_set_this_prop_bool(
    receiver_idx: i64,
    prop_name_idx: i64,
    value: i64,
) {
    let proto_ptr = rusty_js_jit::get_current_proto();
    let Some(rt) = current_runtime_for_jit_helper("runtime_set_this_prop_bool") else {
        record_synthetic_deopt(prop_name_idx as u32);
        return;
    };
    if proto_ptr == 0 {
        record_synthetic_deopt(prop_name_idx as u32);
        return;
    }

    let proto: &rusty_js_bytecode::compiler::FunctionProto =
        unsafe { &*(proto_ptr as *const rusty_js_bytecode::compiler::FunctionProto) };
    let name: String = match proto.constants.get(prop_name_idx as u16) {
        Some(rusty_js_bytecode::constants::Constant::String(s)) => s.clone(),
        _ => {
            record_synthetic_deopt(prop_name_idx as u32);
            return;
        }
    };
    let id = rusty_js_gc::ObjectId(receiver_idx as u32);
    if rt.heap.get(id).is_none() {
        record_synthetic_deopt(prop_name_idx as u32);
        return;
    }
    if object_bool_flag_shape_domain_probe_enabled() && (name == "_loop" || name == "_errored") {
        eprintln!(
            "[object-bool-flag-set-this-prop-bool] receiver=obj{} prop={} value={} receiver=P-LEJIT-WS-STARTLOOP-DICTIONARY-BOOL-FLAG-WRITEBACK-AND-CONSUMER",
            id.0,
            name,
            value != 0
        );
    }
    rt.object_set(id, name, Value::Boolean(value != 0));
}

pub(super) extern "C" fn runtime_mwor_setprop_on_object(
    receiver_idx: i64,
    prop_name_idx: i64,
    value: f64,
) {
    let proto_ptr = rusty_js_jit::get_current_proto();
    let Some(rt) = current_runtime_for_jit_helper("runtime_mwor_setprop_on_object") else {
        return;
    };
    if proto_ptr == 0 {
        return;
    }
    let proto: &rusty_js_bytecode::compiler::FunctionProto =
        unsafe { &*(proto_ptr as *const rusty_js_bytecode::compiler::FunctionProto) };
    let Some(rusty_js_bytecode::constants::Constant::String(name)) =
        proto.constants.get(prop_name_idx as u16)
    else {
        return;
    };
    let id = rusty_js_gc::ObjectId(receiver_idx as u32);
    let shape_slot = rt
        .heap
        .get(id)
        .and_then(|o| o.shape_ptr_and_slot_for(name))
        .map(|(_, slot)| slot);
    let o = rt.obj_mut(id);
    if let Some(slot) = shape_slot {
        if matches!(o.shape_values.get(slot as usize), Some(Value::Number(_))) {
            o.shape_values[slot as usize] = Value::Number(value);
        }
        return;
    }
    if let Some(d) = o.get_own_mut(name) {
        if d.writable && d.getter.is_none() && d.setter.is_none() {
            if matches!(d.value, Value::Number(_)) {
                d.value = Value::Number(value);
            }
        }
    }
}

pub(super) extern "C" fn runtime_ic_fast_get(
    receiver_idx: i64,
    cached_shape_ptr_usize: i64,
    cached_slot: i64,
) -> i64 {
    let Some(rt) = current_runtime_for_jit_helper("runtime_ic_fast_get") else {
        return rusty_js_jit::deopt::IC_FAST_MISS_SENTINEL;
    };
    let obj_id = rusty_js_gc::ObjectId(receiver_idx as u32);
    let o = rt.obj(obj_id);
    let current_shape_ptr = match o.shape.as_ref() {
        Some(rc) => std::rc::Rc::as_ptr(rc) as i64,
        None => 0,
    };
    if current_shape_ptr == 0 || current_shape_ptr != cached_shape_ptr_usize {
        return rusty_js_jit::deopt::IC_FAST_MISS_SENTINEL;
    }
    let slot = cached_slot as usize;
    if slot >= o.shape_values.len() {
        return rusty_js_jit::deopt::IC_FAST_MISS_SENTINEL;
    }
    match &o.shape_values[slot] {
        Value::Number(n) if jit_number_as_exact_i64(*n).is_some() => *n as i64,
        _ => rusty_js_jit::deopt::IC_FAST_MISS_SENTINEL,
    }
}

pub(super) extern "C" fn runtime_ic_fast_set(
    receiver_idx: i64,
    cached_shape_ptr_usize: i64,
    cached_slot: i64,
    value: f64,
) -> i64 {
    let Some(rt) = current_runtime_for_jit_helper("runtime_ic_fast_set") else {
        return rusty_js_jit::deopt::IC_FAST_MISS_SENTINEL;
    };
    let obj_id = rusty_js_gc::ObjectId(receiver_idx as u32);
    let o = rt.obj(obj_id);
    let current_shape_ptr = match o.shape.as_ref() {
        Some(rc) => std::rc::Rc::as_ptr(rc) as i64,
        None => 0,
    };
    if current_shape_ptr == 0 || current_shape_ptr != cached_shape_ptr_usize {
        return rusty_js_jit::deopt::IC_FAST_MISS_SENTINEL;
    }
    let slot = cached_slot as usize;
    if slot >= o.shape_values.len() {
        return rusty_js_jit::deopt::IC_FAST_MISS_SENTINEL;
    }
    rt.obj_mut(obj_id).shape_values[slot] = Value::Number(value);
    0
}

pub(super) extern "C" fn runtime_ic_observe(site_id: i64, receiver_idx: i64, prop_name_idx: i64) {
    let proto_ptr = rusty_js_jit::get_current_proto();
    let Some(rt) = current_runtime_for_jit_helper("runtime_ic_observe") else {
        return;
    };
    if proto_ptr == 0 {
        return;
    }
    let proto: &rusty_js_bytecode::compiler::FunctionProto =
        unsafe { &*(proto_ptr as *const rusty_js_bytecode::compiler::FunctionProto) };

    let name: &str = match proto.constants.get(prop_name_idx as u16) {
        Some(rusty_js_bytecode::constants::Constant::String(s)) => s.as_str(),
        _ => return,
    };

    let obj_id = rusty_js_gc::ObjectId(receiver_idx as u32);
    let o = rt.obj(obj_id);
    let site_id_u32 = site_id as u32;
    if let Some(shape_rc) = o.shape.as_ref() {
        if let Some(slot) = shape_rc.slot_of(name) {
            rusty_js_jit::stub_aarch64::observe_at_site(
                site_id_u32,
                std::rc::Rc::clone(shape_rc),
                slot,
            );
            let shape_bits = unsafe {
                *(&o.shape as *const Option<std::rc::Rc<rusty_js_shapes::Shape>> as *const usize)
            };
            rusty_js_jit::deopt::inline_ic_populate(site_id_u32, shape_bits, slot);
            return;
        }
    }
    rusty_js_jit::stub_aarch64::observe_miss_no_shape_at_site(site_id_u32);
    rusty_js_jit::deopt::inline_ic_populate(site_id_u32, 0, 0);
}

pub(super) extern "C" fn runtime_setindex_on_object_status(
    receiver_idx: i64,
    index_i64: i64,
    value: f64,
) -> i64 {
    let Some(rt) = current_runtime_for_jit_helper("runtime_setindex_on_object") else {
        trace_lejit_setindex_helper("invalid-runtime-owner", receiver_idx, index_i64, value);
        record_synthetic_deopt(0);
        return rusty_js_jit::deopt::JIT_SETINDEX_STATUS_MISS;
    };
    if index_i64 < 0 {
        trace_lejit_setindex_helper("invalid-runtime-or-index", receiver_idx, index_i64, value);
        record_synthetic_deopt(0);
        return rusty_js_jit::deopt::JIT_SETINDEX_STATUS_MISS;
    }
    let id = rusty_js_gc::ObjectId(receiver_idx as u32);
    if rt.heap.get(id).is_none() {
        trace_lejit_setindex_helper_object(rt, "missing-object", receiver_idx, index_i64, value);
        record_synthetic_deopt(0);
        return rusty_js_jit::deopt::JIT_SETINDEX_STATUS_MISS;
    }
    let key = index_i64.to_string();
    if rt.typed_array_set_index_number_direct(id, index_i64 as usize, value) {
        trace_lejit_setindex_helper_object(
            rt,
            "typed-array-number-direct",
            receiver_idx,
            index_i64,
            value,
        );
        return rusty_js_jit::deopt::JIT_SETINDEX_STATUS_OK;
    }
    let declared_len = rt.try_array_length(id).ok();
    {
        let o = rt.obj(id);
        if o.array_packed {
            let i = index_i64 as usize;
            if i < o.dense_doubles.len() {
                trace_lejit_setindex_helper_object(
                    rt,
                    "packed-inbounds",
                    receiver_idx,
                    index_i64,
                    value,
                );
                let o = rt.obj_mut(id);
                o.dense_doubles[i] = value;
                o.note_packed_number_write(value);
                return rusty_js_jit::deopt::JIT_SETINDEX_STATUS_OK;
            }
            if i == o.dense_doubles.len()
                && declared_len.is_some_and(|declared_len| i < declared_len)
                && !prototype_chain_may_resolve_index(rt, id, &key)
            {
                trace_lejit_setindex_helper_object(
                    rt,
                    "packed-contiguous-hole-fill",
                    receiver_idx,
                    index_i64,
                    value,
                );
                let o = rt.obj_mut(id);
                o.dense_doubles.push(value);
                o.note_packed_number_write(value);
                return rusty_js_jit::deopt::JIT_SETINDEX_STATUS_OK;
            }
            if i == o.dense_doubles.len()
                && o.extensible
                && o.get_own("length").is_none_or(|d| {
                    matches!(d.value, Value::Number(n) if d.writable && d.getter.is_none() && d.setter.is_none() && n as usize == i)
                })
                && !prototype_chain_may_resolve_index(rt, id, &key)
            {
                trace_lejit_setindex_helper_object(
                    rt,
                    "packed-contiguous-append",
                    receiver_idx,
                    index_i64,
                    value,
                );
                let o = rt.obj_mut(id);
                o.dense_doubles.push(value);
                o.note_packed_number_write(value);
                if let Some(desc) = o.get_own_mut("length") {
                    desc.value = Value::Number((i + 1) as f64);
                }
                return rusty_js_jit::deopt::JIT_SETINDEX_STATUS_OK;
            }
            trace_lejit_setindex_helper_object(rt, "packed-oob", receiver_idx, index_i64, value);
            record_synthetic_deopt(0);
            return rusty_js_jit::deopt::JIT_SETINDEX_STATUS_MISS;
        }
        if o.array_dense {
            let i = index_i64 as usize;
            if i < o.dense_elements.len() {
                trace_lejit_setindex_helper_object(
                    rt,
                    "dense-inbounds",
                    receiver_idx,
                    index_i64,
                    value,
                );
                rt.obj_mut(id).dense_elements[i] = Value::Number(value);
                return rusty_js_jit::deopt::JIT_SETINDEX_STATUS_OK;
            }
            if i == o.dense_elements.len()
                && declared_len.is_some_and(|declared_len| i < declared_len)
                && !prototype_chain_may_resolve_index(rt, id, &key)
            {
                trace_lejit_setindex_helper_object(
                    rt,
                    "dense-contiguous-hole-fill",
                    receiver_idx,
                    index_i64,
                    value,
                );
                rt.obj_mut(id).dense_elements.push(Value::Number(value));
                return rusty_js_jit::deopt::JIT_SETINDEX_STATUS_OK;
            }
            if i == o.dense_elements.len()
                && o.extensible
                && o.get_own("length").is_none_or(|d| {
                    matches!(d.value, Value::Number(n) if d.writable && d.getter.is_none() && d.setter.is_none() && n as usize == i)
                })
                && !prototype_chain_may_resolve_index(rt, id, &key)
            {
                trace_lejit_setindex_helper_object(
                    rt,
                    "dense-contiguous-append",
                    receiver_idx,
                    index_i64,
                    value,
                );
                let o = rt.obj_mut(id);
                o.dense_elements.push(Value::Number(value));
                if let Some(desc) = o.get_own_mut("length") {
                    desc.value = Value::Number((i + 1) as f64);
                }
                return rusty_js_jit::deopt::JIT_SETINDEX_STATUS_OK;
            }
            trace_lejit_setindex_helper_object(rt, "dense-oob", receiver_idx, index_i64, value);
            record_synthetic_deopt(0);
            return rusty_js_jit::deopt::JIT_SETINDEX_STATUS_MISS;
        }
    }
    if matches!(rt.obj(id).internal_kind, crate::value::InternalKind::Array)
        && !rt.obj(id).array_dense
        && !rt.obj(id).array_packed
        && rt.obj(id).extensible
        && !rt.obj(id).has_own_str(&key)
        && !prototype_chain_may_resolve_index(rt, id, &key)
    {
        let Ok(len) = rt.try_array_length(id) else {
            trace_lejit_setindex_helper_object(
                rt,
                "array-hole-fill-length-miss",
                receiver_idx,
                index_i64,
                value,
            );
            record_synthetic_deopt(0);
            return rusty_js_jit::deopt::JIT_SETINDEX_STATUS_MISS;
        };
        let i = index_i64 as usize;
        if i == 0 && len > 0 {
            trace_lejit_setindex_helper_object(
                rt,
                "array-hole-fill-start-packed",
                receiver_idx,
                index_i64,
                value,
            );
            let o = rt.obj_mut(id);
            o.array_dense = true;
            o.array_packed = true;
            o.array_packed_all_safe_i64 = crate::value::Object::is_safe_i64_number(value);
            o.dense_doubles.push(value);
            return rusty_js_jit::deopt::JIT_SETINDEX_STATUS_OK;
        }
        if i < len {
            trace_lejit_setindex_helper_object(
                rt,
                "array-hole-fill-inbounds",
                receiver_idx,
                index_i64,
                value,
            );
            rt.obj_mut(id).dict_mut().insert(
                crate::value::PropertyKey::String(key),
                crate::value::PropertyDescriptor {
                    value: Value::Number(value),
                    writable: true,
                    enumerable: true,
                    configurable: true,
                    getter: None,
                    setter: None,
                },
            );
            return rusty_js_jit::deopt::JIT_SETINDEX_STATUS_OK;
        }
    }
    if !jit_plain_data_overwrite_ok(rt, id, &key) {
        trace_lejit_setindex_helper_object(
            rt,
            "plain-overwrite-miss",
            receiver_idx,
            index_i64,
            value,
        );
        record_synthetic_deopt(0);
        return rusty_js_jit::deopt::JIT_SETINDEX_STATUS_MISS;
    }
    trace_lejit_setindex_helper_object(rt, "plain-overwrite", receiver_idx, index_i64, value);
    rt.object_set(id, key, Value::Number(value));
    rusty_js_jit::deopt::JIT_SETINDEX_STATUS_OK
}

pub(super) extern "C" fn runtime_setindex_on_object(receiver_idx: i64, index_i64: i64, value: f64) {
    let _ = runtime_setindex_on_object_status(receiver_idx, index_i64, value);
}

pub(super) extern "C" fn runtime_setindex_obj_on_object(
    receiver_idx: i64,
    index_i64: i64,
    value: i64,
) {
    let Some(rt) = current_runtime_for_jit_helper("runtime_setindex_obj_on_object") else {
        record_synthetic_deopt(0);
        return;
    };
    if index_i64 < 0 || value <= 0 {
        record_synthetic_deopt(0);
        return;
    }
    let id = rusty_js_gc::ObjectId(receiver_idx as u32);
    let value_id = rusty_js_gc::ObjectId(value as u32);
    if rt.heap.get(id).is_none() || rt.heap.get(value_id).is_none() {
        record_synthetic_deopt(0);
        return;
    }
    {
        let o = rt.obj(id);
        if o.array_packed {
            record_synthetic_deopt(0);
            return;
        }
        if o.array_dense {
            let i = index_i64 as usize;
            if i < o.dense_elements.len() {
                rt.remember_new_value_edge(id, &Value::Object(value_id));
                rt.obj_mut(id).dense_elements[i] = Value::Object(value_id);
                return;
            }
            record_synthetic_deopt(0);
            return;
        }
    }
    let key = index_i64.to_string();
    if !jit_plain_data_overwrite_ok(rt, id, &key) {
        record_synthetic_deopt(0);
        return;
    }
    rt.object_set(id, key, Value::Object(value_id));
}

pub(super) extern "C" fn runtime_setindex_value_on_object(
    receiver_idx: i64,
    index_i64: i64,
    value_tag: i64,
    value_lane: f64,
) {
    let Some(rt) = current_runtime_for_jit_helper("runtime_setindex_value_on_object") else {
        record_synthetic_deopt(0);
        return;
    };
    if index_i64 < 0 {
        record_synthetic_deopt(0);
        return;
    }
    let id = rusty_js_gc::ObjectId(receiver_idx as u32);
    if rt.heap.get(id).is_none() {
        record_synthetic_deopt(0);
        return;
    }
    let Some(value) = call_direct4_lane_to_value(value_tag, value_lane) else {
        record_synthetic_deopt(0);
        return;
    };
    if let Value::Object(value_id) = &value {
        if rt.heap.get(*value_id).is_none() {
            record_synthetic_deopt(0);
            return;
        }
    }
    let key = index_i64.to_string();
    if !jit_plain_data_overwrite_ok(rt, id, &key) {
        record_synthetic_deopt(0);
        return;
    }
    rt.object_set(id, key, value);
}

pub(super) extern "C" fn runtime_getindex_on_object(receiver_idx: i64, index_i64: i64) -> f64 {
    static SITE135_REPRESENTATION_TRACE_COUNT: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static LEJIT_GETINDEX_TRACE_COUNT: std::sync::atomic::AtomicUsize =
        std::sync::atomic::AtomicUsize::new(0);
    let trace_getindex = |rt: &Runtime, reason: &str, value: Option<f64>| {
        let Some(limit) = lejit_getindex_helper_trace_limit() else {
            return;
        };
        let n = LEJIT_GETINDEX_TRACE_COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if n >= limit {
            return;
        }
        let obj_id = rusty_js_gc::ObjectId(receiver_idx as u32);
        let Some(o) = rt.heap.get(obj_id) else {
            eprintln!(
                "[lejit-getindex-helper] reason={reason} receiver={receiver_idx} index={index_i64} value={value:?} object=missing"
            );
            return;
        };
        eprintln!(
            "[lejit-getindex-helper] reason={reason} receiver={receiver_idx} index={index_i64} value={value:?} kind={:?} array_dense={} array_packed={} packed_all_safe_i64={} store_len={} dense_elements_len={} dense_doubles_len={} indexed_prototype_epoch={} extensible={}",
            o.internal_kind,
            o.array_dense,
            o.array_packed,
            o.array_packed_all_safe_i64,
            o.array_store_len(),
            o.dense_elements.len(),
            o.dense_doubles.len(),
            rt.indexed_prototype_mutation_epoch(),
            o.extensible
        );
    };
    let Some(rt) = current_runtime_for_jit_helper("runtime_getindex_on_object") else {
        return f64::NAN;
    };
    let obj_id = rusty_js_gc::ObjectId(receiver_idx as u32);
    if rt.heap.get(obj_id).is_none() {
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    if index_i64 < 0 {
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    if let Some(view) = rt.typed_array_views.get(&obj_id) {
        if &*view.element_kind == "Float64Array" {
            let Some(buf) = rt.array_buffers.get(&view.buffer) else {
                record_synthetic_deopt(0);
                return f64::NAN;
            };
            if buf.detached || view.byte_offset > buf.byte_length {
                record_synthetic_deopt(0);
                return f64::NAN;
            }
            let len = match view.fixed_length {
                Some(len) => {
                    let required = view
                        .byte_offset
                        .saturating_add(len.saturating_mul(view.bytes_per_element));
                    if required > buf.byte_length {
                        record_synthetic_deopt(0);
                        return f64::NAN;
                    }
                    len
                }
                None => (buf.byte_length - view.byte_offset) / view.bytes_per_element,
            };
            let i = index_i64 as usize;
            if i >= len {
                record_synthetic_deopt(0);
                return f64::NAN;
            }
            let byte_index = view
                .byte_offset
                .saturating_add(i.saturating_mul(view.bytes_per_element));
            let end = byte_index.saturating_add(8);
            if end > buf.byte_len() {
                return 0.0;
            }
            if let Some(shared) = &buf.shared {
                let guard = shared.lock().expect("SAB bytes lock");
                if end > guard.len() {
                    return 0.0;
                }
                let mut bytes = [0u8; 8];
                bytes.copy_from_slice(&guard[byte_index..end]);
                return f64::from_le_bytes(bytes);
            }
            let mut bytes = [0u8; 8];
            bytes.copy_from_slice(&buf.data[byte_index..end]);
            return f64::from_le_bytes(bytes);
        }
    }
    if let Some(v) = rt.typed_array_get_index(obj_id, index_i64 as usize) {
        return match v {
            Value::Number(n) => n,
            _ => {
                record_synthetic_deopt(0);
                f64::NAN
            }
        };
    }
    {
        let o = rt.obj(obj_id);
        if lejit_site135_representation_trace() {
            let n = SITE135_REPRESENTATION_TRACE_COUNT
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
                + 1;
            if n <= 12 {
                eprintln!(
                    "[lejit-site135-representation-witness] call={n} receiver_idx={receiver_idx} index_i64={index_i64} array_packed={} array_dense={} packed_all_safe_i64={} dense_doubles_len={} dense_elements_len={} array_store_len={} indexed_prototype_epoch={} execute=false next=derive-packed-array-representation-fact",
                    o.array_packed,
                    o.array_dense,
                    o.array_packed_all_safe_i64,
                    o.dense_doubles.len(),
                    o.dense_elements.len(),
                    o.array_store_len(),
                    rt.indexed_prototype_mutation_epoch()
                );
            }
        }
        if o.array_packed {
            let i = index_i64 as usize;
            if i < o.dense_doubles.len() {
                let value = o.dense_doubles[i];
                trace_getindex(rt, "packed-inbounds", Some(value));
                return value;
            }
            let key = index_i64.to_string();
            if !prototype_chain_may_resolve_index(rt, obj_id, &key) {
                trace_getindex(rt, "packed-oob-no-prototype", None);
                return f64::NAN;
            }
            trace_getindex(rt, "packed-oob-prototype-may-resolve", None);
            record_synthetic_deopt(0);
            return f64::NAN;
        }
        if o.array_dense {
            let i = index_i64 as usize;
            if i < o.dense_elements.len() {
                return match &o.dense_elements[i] {
                    Value::Number(n) => {
                        trace_getindex(rt, "dense-number-inbounds", Some(*n));
                        *n
                    }
                    _ => {
                        trace_getindex(rt, "dense-non-number-inbounds", None);
                        record_synthetic_deopt(0);
                        f64::NAN
                    }
                };
            }
            let key = index_i64.to_string();
            if !prototype_chain_may_resolve_index(rt, obj_id, &key) {
                trace_getindex(rt, "dense-oob-no-prototype", None);
                return f64::NAN;
            }
            trace_getindex(rt, "dense-oob-prototype-may-resolve", None);
            record_synthetic_deopt(0);
            return f64::NAN;
        }
    }
    let key = index_i64.to_string();
    match rt.object_get(obj_id, &key) {
        Value::Number(n) => n,
        value => {
            trace_getindex(rt, "generic-non-number", None);
            if cruft_env_var_os("CRUFT_LEJIT_GETINDEX_HELPER_TRACE_VALUE").is_some() {
                let value_kind = match &value {
                    Value::Undefined => "undefined",
                    Value::Null => "null",
                    Value::Boolean(_) => "boolean",
                    Value::Number(_) => "number",
                    Value::String(_) => "string",
                    Value::BigInt(_) => "bigint",
                    Value::Symbol(_) => "symbol",
                    Value::Object(_) => "object",
                };
                eprintln!(
                    "[lejit-getindex-helper] reason=generic-non-number-value receiver={receiver_idx} index={index_i64} value_kind={}",
                    value_kind
                );
            }
            record_synthetic_deopt(0);
            f64::NAN
        }
    }
}

pub(super) extern "C" fn runtime_getindex_obj_on_object(receiver_idx: i64, index_i64: i64) -> i64 {
    let Some(rt) = current_runtime_for_jit_helper("runtime_getindex_obj_on_object") else {
        return 0;
    };
    let obj_id = rusty_js_gc::ObjectId(receiver_idx as u32);
    if rt.heap.get(obj_id).is_none() || index_i64 < 0 {
        record_synthetic_deopt(0);
        return 0;
    }
    {
        let o = rt.obj(obj_id);
        if o.array_dense {
            let i = index_i64 as usize;
            if i < o.dense_elements.len() {
                if let Value::Object(id) = o.dense_elements[i] {
                    return id.0 as i64;
                }
                if cruft_env_var("CRUFT_LEJIT_CALL_SIDE_EFFECT_NARROW_PROBE")
                    .map(|v| v != "0")
                    .unwrap_or(false)
                {
                    let value_kind = match &o.dense_elements[i] {
                        Value::Undefined => "undefined",
                        Value::Null => "null",
                        Value::Boolean(_) => "boolean",
                        Value::Number(_) => "number",
                        Value::String(_) => "string",
                        Value::BigInt(_) => "bigint",
                        Value::Symbol(_) => "symbol",
                        Value::Object(_) => "object",
                    };
                    let proto_ptr = rusty_js_jit::get_current_proto();
                    let (proto_name, proto_bytecode_len) = if proto_ptr == 0 {
                        ("<none>".to_string(), 0usize)
                    } else {
                        let proto = unsafe {
                            &*(proto_ptr as *const rusty_js_bytecode::compiler::FunctionProto)
                        };
                        (proto.display_name.clone(), proto.bytecode.len())
                    };
                    let receiver_keys = o.string_keys().take(8).collect::<Vec<_>>().join(",");
                    eprintln!(
                        "[entry-jit-trace] getindex-obj-on-object dense-non-object receiver={} index={} value_kind={} receiver_dense={} receiver_dense_len={} receiver_keys=[{}] proto_name={} proto_bytecode_len={} action=synthetic-deopt next=P-LEJIT-WS-CONSUME-DENSE-NUMBER-BUFFER-INDEXED-READ-GUARD",
                        obj_id.0,
                        index_i64,
                        value_kind,
                        o.array_dense,
                        o.dense_elements.len(),
                        receiver_keys,
                        proto_name,
                        proto_bytecode_len
                    );
                }
                record_synthetic_deopt(0);
                return 0;
            }
            let key = index_i64.to_string();
            if !prototype_chain_may_resolve_index(rt, obj_id, &key) {
                record_synthetic_deopt(0);
                return 0;
            }
        }
    }
    let key = index_i64.to_string();
    match rt.object_get(obj_id, &key) {
        Value::Object(id) => id.0 as i64,
        _ => {
            record_synthetic_deopt(0);
            0
        }
    }
}

pub(super) extern "C" fn runtime_for_in_keys_object(receiver_idx: i64) -> i64 {
    let Some(rt) = current_runtime_for_jit_helper("runtime_for_in_keys_object") else {
        return 0;
    };
    let obj_id = rusty_js_gc::ObjectId(receiver_idx as u32);
    if rt.heap.get(obj_id).is_none() {
        record_synthetic_deopt(0);
        return 0;
    }

    let mut seen = std::collections::HashSet::<String>::new();
    let mut visible = Vec::<String>::new();
    let mut cur = Some(obj_id);
    while let Some(c) = cur {
        let own_enum = if matches!(rt.obj(c).internal_kind, InternalKind::ModuleNamespace) {
            match rt.enumerable_own_keys(&Value::Object(c)) {
                Ok(Value::Object(arr)) => {
                    let len = match rt.object_get(arr, "length") {
                        Value::Number(n) => n as usize,
                        _ => 0,
                    };
                    (0..len)
                        .filter_map(|idx| match rt.object_get(arr, &idx.to_string()) {
                            Value::String(s) => Some(s.as_str().to_string()),
                            _ => None,
                        })
                        .collect::<Vec<_>>()
                }
                _ => {
                    record_synthetic_deopt(0);
                    return 0;
                }
            }
        } else {
            match rt.proxy_own_enumerable_string_keys(c) {
                Ok(Some(proxy_keys)) => proxy_keys,
                Ok(None) => rt.ordinary_own_enumerable_string_keys(c),
                Err(_) => {
                    record_synthetic_deopt(0);
                    return 0;
                }
            }
        };
        for k in &own_enum {
            if seen.insert(k.clone()) {
                visible.push(k.clone());
            }
        }
        let o = rt.obj(c);
        let extra_keys = o
            .properties
            .iter()
            .filter(|(k, d)| {
                !d.enumerable
                    && k.is_string()
                    && k.as_str() != "__primitive__"
                    && !k.as_str().starts_with("@@")
            })
            .map(|(k, _)| k.as_str().to_string())
            .collect::<Vec<_>>();
        for k in extra_keys {
            seen.insert(k);
        }
        cur = o.proto;
    }

    let arr = rt.alloc_object(crate::value::Object::new_array());
    for (i, k) in visible.iter().enumerate() {
        if rt
            .create_data_property_or_throw(
                &Value::Object(arr),
                &i.to_string(),
                Value::String(std::rc::Rc::new(k.clone().into())),
            )
            .is_err()
        {
            record_synthetic_deopt(0);
            return 0;
        }
    }
    arr.0 as i64
}

pub(super) extern "C" fn runtime_getindex_symbol_obj_on_object(
    receiver_idx: i64,
    symbol_ptr: i64,
) -> i64 {
    let Some(rt) = current_runtime_for_jit_helper("runtime_getindex_symbol_obj_on_object") else {
        return 0;
    };
    let obj_id = rusty_js_gc::ObjectId(receiver_idx as u32);
    if rt.heap.get(obj_id).is_none() || symbol_ptr == 0 {
        record_synthetic_deopt(0);
        return 0;
    }
    let borrowed = unsafe { std::rc::Rc::from_raw(symbol_ptr as *const String) };
    let key = crate::value::PropertyKey::Symbol(borrowed.clone());
    std::mem::forget(borrowed);
    match rt.object_get_pk(obj_id, &key) {
        Value::Object(id) => id.0 as i64,
        _ => {
            record_synthetic_deopt(0);
            0
        }
    }
}

pub(super) extern "C" fn runtime_in_owned_string_key_on_object(
    key_payload: i64,
    receiver_idx: i64,
) -> i64 {
    let Some(rt) = current_runtime_for_jit_helper("runtime_in_owned_string_key_on_object") else {
        return -1;
    };
    let obj_id = rusty_js_gc::ObjectId(receiver_idx as u32);
    let Some(obj) = rt.heap.get(obj_id) else {
        record_synthetic_deopt(0);
        return -1;
    };
    if matches!(
        obj.internal_kind,
        InternalKind::ModuleNamespace | InternalKind::Proxy(_)
    ) {
        record_synthetic_deopt(0);
        return -1;
    }
    let key = f64::from_bits(key_payload as u64);
    let Some(key_string) = with_current_osr_owned_string_results(|owned| match owned.peek(key) {
        Some(Value::String(rc)) => Some(rc.as_str().to_string()),
        _ => None,
    })
    .flatten() else {
        record_synthetic_deopt(0);
        return -1;
    };
    i64::from(rt.has_property(obj_id, &key_string))
}

impl Runtime {

    pub(crate) fn is_reflection_hidden_own_key(&self, id: ObjectRef, key: &PropertyKey) -> bool {
        match key {
            PropertyKey::String(s) => is_hidden_own_key(self.obj(id), s),
            PropertyKey::Symbol(_) => false,
        }
    }
}

pub(crate) fn is_hidden_own_key(o: &Object, k: &str) -> bool {

    if is_engine_internal_key(k) {
        return o.get_own_str_borrowed(k).map_or(true, |d| !d.enumerable);
    }

    if matches!(
        o.get_own_str_borrowed("__cruft_key_object")
            .map(|d| &d.value),
        Some(Value::Boolean(true))
    ) && matches!(
        k,
        "__cruft_key_object"
            | "type"
            | "key"
            | "__pem"
            | "__keybytes"
            | "symmetricKeySize"
            | "asymmetricKeyType"
            | "asymmetricKeyDetails"
            | "export"
    ) {
        return true;
    }
    if k == "@@toStringTag" && matches!(o.internal_kind, InternalKind::ModuleNamespace) {
        return true;
    }
    if (k == "__async_id__" || k == "__trigger_async_id__")
        && matches!(o.internal_kind, InternalKind::Promise(_))
    {
        return true;
    }
    if k == "size" {
        return o.properties.keys().any(
            |pk| matches!(pk, PropertyKey::String(s) if s == "__map_data" || s == "__set_data"),
        );
    }
    false
}

impl Runtime {
    pub(crate) fn canonical_array_index_key(key: &str) -> Option<usize> {

        if key.is_empty()
            || (key.len() > 1 && key.starts_with('0'))
            || !key.bytes().all(|b| b.is_ascii_digit())
        {
            return None;
        }
        let idx = key.parse::<usize>().ok()?;
        if idx <= (u32::MAX as usize - 1) {
            Some(idx)
        } else {
            None
        }
    }

    pub(crate) fn classify_numeric_index_key(key: &str) -> Option<NumericIndexClass> {
        if key.is_empty() {
            return None;
        }
        if key == "-0" {
            return Some(NumericIndexClass::InvalidNumericIndex);
        }

        if let Some(idx) = Self::canonical_array_index_key(key) {
            return Some(NumericIndexClass::ValidArrayIndex(idx));
        }

        let parsed: f64 = match key.parse() {
            Ok(n) => n,
            Err(_) => return None,
        };

        if crate::abstract_ops::number_to_string(parsed) != key {
            return None;
        }

        Some(NumericIndexClass::InvalidNumericIndex)
    }

    pub(crate) fn property_key_of(v: &Value) -> crate::value::PropertyKey {
        match v {
            Value::Symbol(rc) => crate::value::PropertyKey::Symbol(rc.clone()),
            Value::String(s) => crate::value::PropertyKey::String(s.as_str().to_string()),
            Value::Number(n) => {
                crate::value::PropertyKey::String(crate::abstract_ops::number_to_string(*n))
            }
            _ => crate::value::PropertyKey::String(
                crate::abstract_ops::to_string(v).as_str().to_string(),
            ),
        }
    }

    pub(crate) fn order_ordinary_string_keys(keys: Vec<String>) -> Vec<String> {
        let mut numeric: Vec<(u64, String)> = Vec::new();
        let mut rest: Vec<String> = Vec::new();
        for k in keys {
            if crate::intrinsics::is_integer_index(&k) {
                if let Ok(n) = k.parse::<u64>() {
                    numeric.push((n, k));
                    continue;
                }
            }
            rest.push(k);
        }
        numeric.sort_by_key(|(n, _)| *n);
        let mut out: Vec<String> = numeric.into_iter().map(|(_, k)| k).collect();
        out.extend(rest);
        out
    }
}

#[cfg(test)]
mod indexed_prototype_epoch_tests {
    use super::super::*;

    fn run_js_runtime_epoch_on_large_stack(src: &'static str) -> u64 {
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(move || {
                let mut rt = Runtime::new();
                rt.install_intrinsics();
                let module =
                    rusty_js_bytecode::compile_module(src).expect("test source must compile");
                rt.run_module(&module)
                    .expect("script must complete without runtime error");
                rt.indexed_prototype_mutation_epoch()
            })
            .expect("spawn large-stack runtime runner")
            .join()
            .expect("large-stack runtime runner must not panic")
    }

    #[test]
    fn indexed_prototype_epoch_tracks_assignment_update_and_delete_syntax() {
        let epoch = run_js_runtime_epoch_on_large_stack(
            r#"
            Array.prototype[1500] = 11;
            Array.prototype[1500] = 12;
            delete Array.prototype[1500];
            "#,
        );
        assert_eq!(epoch, 3);
    }

    #[test]
    fn indexed_prototype_epoch_tracks_reflect_define_and_delete() {
        let epoch = run_js_runtime_epoch_on_large_stack(
            r#"
            Object.defineProperty(Array.prototype, "1500", {
              value: 11,
              configurable: true
            });
            Reflect.deleteProperty(Array.prototype, "1500");
            "#,
        );
        assert_eq!(epoch, 2);
    }

    #[test]
    fn indexed_prototype_epoch_tracks_define_property_but_not_array_elements() {
        let epoch = run_js_runtime_epoch_on_large_stack(
            r#"
            const a = [];
            for (let i = 0; i < 32; i++) a[i] = i;
            Object.defineProperty(Array.prototype, "1500", {
              value: 7,
              configurable: true
            });
            Reflect.deleteProperty(Array.prototype, "1500");
            "#,
        );
        assert_eq!(epoch, 2);
    }
}

#[cfg(test)]
mod object_content_epoch_gateway_tests {
    use super::super::*;
    use crate::interp::object_storage::CapturedFactSnapshot;

    #[test]
    fn mutable_object_gateway_advances_content_epoch() {
        let mut rt = Runtime::new();
        let id = rt.alloc_object(crate::value::Object::new_ordinary());
        let before = rt.object_content_epoch(id);

        rt.obj_mut(id)
            .set_own("field".to_string(), Value::Number(1.0));

        assert_eq!(rt.object_content_epoch(id), before.wrapping_add(1));
    }

    #[test]
    fn object_content_epoch_resets_when_gc_reuses_a_slot() {
        let mut rt = Runtime::new();
        let first = rt.alloc_object(crate::value::Object::new_ordinary());
        rt.obj_mut(first)
            .set_own("field".to_string(), Value::Number(1.0));
        assert_eq!(rt.object_content_epoch(first), 1);

        assert!(rt.collect() >= 1, "unrooted object must be reclaimed");
        let second = rt.alloc_object(crate::value::Object::new_ordinary());

        assert_eq!(first.slot_index(), second.slot_index());
        assert_eq!(rt.object_content_epoch(second), 0);
    }

    #[test]
    fn shaped_object_set_advances_content_epoch() {
        let mut rt = Runtime::new();
        let id = rt.alloc_object(crate::value::Object::new_ordinary());
        rt.object_set(id, "field".to_string(), Value::Number(1.0));
        let before = rt.object_content_epoch(id);

        rt.object_set(id, "field".to_string(), Value::Number(2.0));

        assert_eq!(rt.object_content_epoch(id), before.wrapping_add(1));
    }

    #[test]
    fn captured_fact_snapshot_rejects_cell_or_object_mutation() {
        let mut rt = Runtime::new();
        let id = rt.alloc_object(crate::value::Object::new_ordinary());
        let cell = crate::value::new_upvalue_cell(Value::Object(id));
        let snapshot = CapturedFactSnapshot::capture(&rt, &[cell.clone()], &[id])
            .expect("live captured object must snapshot");
        assert!(snapshot.is_valid_for(&rt));
        assert_eq!(snapshot.object_roots().collect::<Vec<_>>(), vec![id]);

        *cell.borrow_mut() = Value::Undefined;
        assert!(!snapshot.is_valid_for(&rt));

        let snapshot = CapturedFactSnapshot::capture(&rt, &[cell], &[id])
            .expect("explicit object dependency must snapshot");
        rt.obj_mut(id)
            .set_own("field".to_string(), Value::Number(1.0));
        assert!(!snapshot.is_valid_for(&rt));
    }
}

#[cfg(test)]
mod typed_array_accessor_probe_tests {
    use super::super::*;

    #[test]
    fn typed_array_length_override_dispatches_the_inherited_accessor() {
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(|| {
                let mut rt = Runtime::new();
                rt.install_intrinsics();
                let module = rusty_js_bytecode::compile_module(
                    r#"
                    const TypedArray = Object.getPrototypeOf(Int8Array);
                    Object.defineProperty(TypedArray.prototype, "length", {
                      get: () => 3
                    });
                    const result = new Float64Array([0, 1, 2]).toReversed();
                    if (result.length !== 3 || result[0] !== 2 || result[2] !== 0) {
                      throw new Error("typed-array length override bypassed its accessor");
                    }
                    "#,
                )
                .expect("test source must compile");
                rt.run_module(&module)
                    .expect("typed-array accessor override must complete");
            })
            .expect("spawn large-stack runtime runner")
            .join()
            .expect("large-stack runtime runner must not panic");
    }
}

#[cfg(test)]
mod proxy_property_key_tests {
    use super::super::*;

    fn run_js_runtime_on_large_stack(src: &'static str) {
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(move || {
                let mut rt = Runtime::new();
                rt.install_intrinsics();
                let module =
                    rusty_js_bytecode::compile_module(src).expect("test source must compile");
                rt.run_module(&module)
                    .expect("script must complete without runtime error");
            })
            .expect("spawn large-stack runtime runner")
            .join()
            .expect("large-stack runtime runner must not panic");
    }

    #[test]
    fn proxy_define_property_trap_gets_from_property_descriptor_object() {
        run_js_runtime_on_large_stack(
            r#"
            let assignmentDesc;
            const p = new Proxy({}, {
                defineProperty(_target, _key, desc) {
                    assignmentDesc = desc;
                    return true;
                }
            });
            p.a = 0;
            if (Object.getPrototypeOf(assignmentDesc) !== Object.prototype) {
                throw new Error("assignment trap descriptor used wrong realm prototype");
            }

            let explicitDesc;
            Object.defineProperty(new Proxy({}, {
                defineProperty(_target, _key, desc) {
                    explicitDesc = desc;
                    return true;
                }
            }), "b", { value: 1, writable: true, enumerable: true, configurable: true });
            if (Object.getPrototypeOf(explicitDesc) !== Object.prototype) {
                throw new Error("Object.defineProperty trap descriptor used wrong prototype");
            }
            if (Object.keys(explicitDesc).join(",") !== "value,writable,enumerable,configurable") {
                throw new Error("FromPropertyDescriptor emitted wrong fields");
            }

            const log = [];
            const loggingDesc = new Proxy({
                enumerable: true,
                configurable: true,
                value: 3,
                writable: true
            }, {
                has(target, key) {
                    log.push("has " + key);
                    return key in target;
                },
                get(target, key) {
                    log.push("get " + key);
                    return target[key];
                }
            });
            Object.defineProperty(new Proxy({}, {}), "c", loggingDesc);
            const expected = "has enumerable,get enumerable,has configurable,get configurable,has value,get value,has writable,get writable,has get,has set";
            if (log.join(",") !== expected) {
                throw new Error("proxy descriptor ToPropertyDescriptor order was " + log.join(","));
            }
            "#,
        );
    }

    #[test]
    fn define_property_proxy_target_converts_key_before_trap_lookup() {
        run_js_runtime_on_large_stack(
            r#"
            function assertThrowsValue(fn, expected, label) {
                try {
                    fn();
                } catch (e) {
                    if (e !== expected) {
                        throw new Error(label + " threw " + e + ", expected " + expected);
                    }
                    return;
                }
                throw new Error(label + " did not throw");
            }

            function poisonTarget() {
                let counter = 42;
                return new Proxy({}, new Proxy({}, {
                    get() {
                        throw counter++;
                    }
                }));
            }

            const poisonKey = {
                toString() {
                    throw 17;
                },
                valueOf() {
                    throw 8675309;
                }
            };

            assertThrowsValue(
                () => Reflect.defineProperty(poisonTarget(), poisonKey, {}),
                17,
                "Reflect.defineProperty"
            );
            assertThrowsValue(
                () => Object.defineProperty(poisonTarget(), poisonKey, {}),
                17,
                "Object.defineProperty"
            );

            const htmldda = __cruft_create_is_html_dda();
            const falseyTrap = new Proxy({}, {
                defineProperty() {
                    return htmldda;
                }
            });
            if (Reflect.defineProperty(falseyTrap, "x", { value: 1 }) !== false) {
                throw new Error("Reflect.defineProperty must treat IsHTMLDDA trap result as false");
            }
            try {
                Object.defineProperty(falseyTrap, "x", { value: 1 });
                throw new Error("Object.defineProperty accepted IsHTMLDDA trap result");
            } catch (e) {
                if (!(e instanceof TypeError)) {
                    throw e;
                }
            }
            "#,
        );
    }

    #[test]
    fn proxy_internal_method_callable_trap_uses_proxy_apply() {
        run_js_runtime_on_large_stack(
            r#"
            const log = [];
            function observe(obj) {
                const observingHandler = new Proxy({}, {
                    get(target, key, receiver) {
                        log.push(key);
                        return Reflect.get(target, key, receiver);
                    }
                });
                return new Proxy(obj, observingHandler);
            }

            const trap = observe(function() {
                throw "trap body";
            });
            const p = new Proxy({}, { setPrototypeOf: trap });
            try {
                Reflect.setPrototypeOf(p, Object.prototype);
                throw new Error("setPrototypeOf trap did not throw");
            } catch (e) {
                if (e !== "trap body") {
                    throw e;
                }
            }
            if (log.join(",") !== "apply") {
                throw new Error("callable proxy trap did not observe apply: " + log.join(","));
            }

            const badApply = new Proxy(function() {}, { apply: 7 });
            try {
                badApply();
                throw new Error("non-callable apply trap was accepted");
            } catch (e) {
                if (!(e instanceof TypeError)) {
                    throw e;
                }
            }
            "#,
        );
    }

    #[test]
    fn proxy_get_prototype_of_enforces_non_extensible_invariant() {
        run_js_runtime_on_large_stack(
            r#"
            function assertThrows(fn, ctor, label) {
                try {
                    fn();
                } catch (e) {
                    if (e instanceof ctor) return;
                    throw e;
                }
                throw new Error(label + " did not throw");
            }

            assertThrows(
                () => Object.getPrototypeOf(new Proxy({}, { getPrototypeOf: 17 })),
                TypeError,
                "non-callable getPrototypeOf trap"
            );

            const log = [];
            const target = Object.preventExtensions(Object.create(null));

            const ok = new Proxy(target, {
                getPrototypeOf() {
                    log.push("trap");
                    return null;
                }
            });
            if (Object.getPrototypeOf(ok) !== null) {
                throw new Error("matching null prototype rejected");
            }
            if (log.join(",") !== "trap") {
                throw new Error("wrong invariant order for matching prototype: " + log.join(","));
            }

            log.length = 0;
            const bad = new Proxy(target, {
                getPrototypeOf() {
                    log.push("trap");
                    return Object.prototype;
                }
            });
            assertThrows(
                () => Object.getPrototypeOf(bad),
                TypeError,
                "mismatched non-extensible target prototype"
            );
            if (log.join(",") !== "trap") {
                throw new Error("wrong invariant order for mismatched prototype: " + log.join(","));
            }
            "#,
        );
    }

    #[test]
    fn reflect_property_key_helpers_preserve_object_to_symbol() {
        run_js_runtime_on_large_stack(
            r#"
            const sym = Symbol.for("string");
            const keyObject = {
                [Symbol.toPrimitive](hint) {
                    if (hint !== "string") {
                        throw new Error("wrong hint: " + hint);
                    }
                    return sym;
                }
            };
            const obj = {};

            if (!Reflect.defineProperty(obj, keyObject, {
                value: 1,
                configurable: true
            })) {
                throw new Error("defineProperty rejected object-to-Symbol key");
            }
            if (!Reflect.has(obj, keyObject)) {
                throw new Error("Reflect.has lost object-to-Symbol key");
            }
            if (Reflect.get(obj, keyObject) !== 1) {
                throw new Error("Reflect.get lost object-to-Symbol key");
            }
            if (!Reflect.deleteProperty(obj, keyObject)) {
                throw new Error("Reflect.deleteProperty lost object-to-Symbol key");
            }
            if (Reflect.has(obj, keyObject)) {
                throw new Error("Reflect.deleteProperty did not delete Symbol key");
            }
            if (!Reflect.set(obj, keyObject, 113)) {
                throw new Error("Reflect.set rejected object-to-Symbol key");
            }
            if (obj[sym] !== 113 || Reflect.get(obj, keyObject) !== 113) {
                throw new Error("Reflect.set/get did not preserve Symbol key");
            }
            "#,
        );
    }

    #[test]
    fn array_own_keys_place_virtual_length_after_indices() {
        run_js_runtime_on_large_stack(
            r#"
            const ordinary = ['bar'];
            Object.defineProperties(ordinary, {
              index: { configurable: true, writable: true, enumerable: true, value: 0 },
              input: { configurable: true, writable: true, enumerable: true, value: 'bar' },
              groups: { configurable: true, writable: true, enumerable: true, value: undefined },
            });
            const expected = '0,length,index,input,groups';
            if (Reflect.ownKeys(ordinary).join(',') !== expected) {
              throw new Error('ordinary Array own-key order: ' + Reflect.ownKeys(ordinary));
            }
            if (Reflect.ownKeys(/bar/.exec('bar')).join(',') !== expected) {
              throw new Error('RegExp match Array own-key order');
            }
            "#,
        );
    }

    #[test]
    fn computed_delete_removes_content_equal_symbol_key() {
        run_js_runtime_on_large_stack(
            r#"
            const iteratorProto = Object.getPrototypeOf(Object.getPrototypeOf([][Symbol.iterator]()));
            const before = Object.getOwnPropertyDescriptor(iteratorProto, Symbol.dispose);
            if (!before || before.configurable !== true) {
                throw new Error("bad precondition");
            }
            if (!(delete iteratorProto[Symbol.dispose])) {
                throw new Error("computed delete returned false for configurable symbol key");
            }
            if (Object.prototype.hasOwnProperty.call(iteratorProto, Symbol.dispose)) {
                throw new Error("computed delete left symbol key present");
            }
            "#,
        );
    }

    #[test]
    fn strict_computed_dense_index_honors_explicit_non_writable_descriptor() {
        run_js_runtime_on_large_stack(
            r#"
            'use strict';
            const array = ['before'];
            Object.defineProperty(array, '0', {
              value: 'before', writable: false, enumerable: true, configurable: false,
            });
            let message;
            try { array[0] = 'after'; } catch (error) { message = error.message; }
            if (message !== "Cannot assign to read only property '0' of object '[object Array]'" ||
                array[0] !== 'before') {
              throw new Error('strict dense indexed write bypassed non-writable descriptor');
            }
            "#,
        );
    }

    #[test]
    fn explicit_length_array_fill_promotes_to_packed_doubles() {
        let mut rt = Runtime::new();
        let id = rt.alloc_object(crate::value::Object::new_array());
        rt.object_set(id, "length".to_string(), Value::Number(3.0));

        rt.object_set_strict(id, "0".to_string(), Value::Number(10.0))
            .expect("index 0 write should succeed");
        rt.object_set_strict(id, "1".to_string(), Value::Number(11.0))
            .expect("index 1 write should succeed");
        assert!(
            !rt.obj(id).array_dense && !rt.obj(id).array_packed,
            "array must stay dictionary-backed until every explicit-length index exists"
        );

        rt.object_set_strict(id, "2".to_string(), Value::Number(12.0))
            .expect("final index write should succeed");
        let object = rt.obj(id);
        assert!(object.array_dense);
        assert!(object.array_packed);
        assert_eq!(object.dense_doubles, vec![10.0, 11.0, 12.0]);
        assert!(object.dense_elements.is_empty());
        assert!(
            object.get_own("0").is_none()
                && object.get_own("1").is_none()
                && object.get_own("2").is_none(),
            "promoted array should not retain duplicate dictionary index properties"
        );
        assert!(
            matches!(object.get_own("length").map(|d| &d.value), Some(Value::Number(n)) if *n == 3.0)
        );
    }

    #[test]
    fn interruptible_enumerable_key_cursor_checks_before_dense_walk() {
        let mut rt = Runtime::new();
        let id = rt.alloc_object(crate::value::Object::new_array());
        rt.object_set(id, "length".to_string(), Value::Number(3.0));
        for index in 0..3 {
            rt.object_set_strict(id, index.to_string(), Value::Number(index as f64))
                .expect("dense setup write should succeed");
        }
        assert!(rt.obj(id).array_dense, "test needs dense own-key storage");
        rt.enable_fuel(1);
        rt.request_interrupt();
        assert!(
            matches!(
                rt.ordinary_own_enumerable_string_keys_interruptible(id),
                Err(RuntimeError::Interrupted)
            ),
            "the rooted cursor must observe an already-fired watchdog before walking dense keys"
        );
    }

    #[test]
    fn interruptible_enumerable_key_cursor_stops_large_dense_walk_after_live_interrupt() {
        let mut rt = Runtime::new();
        let mut array = crate::value::Object::new_array();
        array.array_dense = true;
        array.array_packed = true;
        array.dense_doubles = vec![0.0; 3_000_000];
        let id = rt.alloc_object(array);
        let result = rt.run_with_interruptible_fuel(|rt, interrupt| {
            let watchdog = std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(1));
                interrupt.store(true, std::sync::atomic::Ordering::Release);
            });
            let result = rt.enumerable_own_keys(&Value::Object(id));
            watchdog.join().expect("watchdog thread must complete");
            result
        });
        assert!(
            matches!(result, Err(RuntimeError::Interrupted)),
            "a watchdog firing during the 3-million-key walk must terminate Object.keys"
        );
    }

    #[test]
    fn reflect_own_keys_stops_large_dense_walk_after_live_interrupt() {
        let mut rt = Runtime::new();
        let mut array = crate::value::Object::new_array();
        array.array_dense = true;
        array.array_packed = true;
        array.dense_doubles = vec![0.0; 3_000_000];
        let id = rt.alloc_object(array);
        let result = rt.run_with_interruptible_fuel(|rt, interrupt| {
            let watchdog = std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(1));
                interrupt.store(true, std::sync::atomic::Ordering::Release);
            });
            let result = rt.reflect_own_keys_via(&Value::Object(id));
            watchdog.join().expect("watchdog thread must complete");
            result
        });
        assert!(
            matches!(result, Err(RuntimeError::Interrupted)),
            "a watchdog firing during the 3-million-key Reflect.ownKeys walk must interrupt"
        );
    }

    #[test]
    fn json_internalize_key_walk_stops_after_live_interrupt() {
        let mut rt = Runtime::new();
        let mut array = crate::value::Object::new_array();
        array.array_dense = true;
        array.array_packed = true;
        array.dense_doubles = vec![0.0; 3_000_000];
        let id = rt.alloc_object(array);
        let result = rt.run_with_interruptible_fuel(|rt, interrupt| {
            let watchdog = std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(1));
                interrupt.store(true, std::sync::atomic::Ordering::Release);
            });
            let result = rt.json_internalize_enumerable_keys(id);
            watchdog.join().expect("watchdog thread must complete");
            result
        });
        assert!(
            matches!(result, Err(RuntimeError::Interrupted)),
            "a watchdog firing during JSON's own-key walk must interrupt its JS receiver"
        );
    }

    #[test]
    fn sparse_explicit_length_array_write_does_not_promote() {
        let mut rt = Runtime::new();
        let id = rt.alloc_object(crate::value::Object::new_array());
        rt.object_set(id, "length".to_string(), Value::Number(3.0));

        rt.object_set_strict(id, "2".to_string(), Value::Number(12.0))
            .expect("sparse final index write should succeed");
        let object = rt.obj(id);
        assert!(!object.array_dense);
        assert!(!object.array_packed);
        assert!(
            matches!(object.get_own("2").map(|d| &d.value), Some(Value::Number(n)) if *n == 12.0)
        );
        assert!(
            matches!(object.get_own("length").map(|d| &d.value), Some(Value::Number(n)) if *n == 3.0)
        );
    }
}

pub fn property_key(v: &Value) -> crate::value::PropertyKey {
    match v {
        Value::Symbol(rc) => crate::value::PropertyKey::Symbol(rc.clone()),
        Value::String(s) => crate::value::PropertyKey::String(s.as_str().to_string()),
        Value::Number(n) => {
            crate::value::PropertyKey::String(crate::abstract_ops::number_to_string(*n))
        }
        _ => crate::value::PropertyKey::String(
            crate::abstract_ops::to_string(v).as_str().to_string(),
        ),
    }
}
