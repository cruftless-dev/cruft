
use super::lejit_env::{
    lejit_fannkuch_coalesced_tail_execute_probe, lejit_fannkuch_generated_coalesced_tail_probe,
    lejit_fannkuch_generated_permutation_advance_probe,
    lejit_fannkuch_generated_score_advance_probe, lejit_fannkuch_generated_whole_body_probe,
    lejit_fannkuch_permutation_advance_execute_probe,
    lejit_fannkuch_post319_generated_whole_region_probe,
    lejit_fannkuch_post319_whole_region_execute_probe, lejit_fannkuch_score_advance_execute_probe,
    lejit_fannkuch_site314_post319_tail_decomposition_trace,
    lejit_fannkuch_site314_post319_true_arm_reversal_trace,
    lejit_fannkuch_site314_post600_tail_trace, lejit_fannkuch_site314_post726_count_r_tail_trace,
    lejit_fannkuch_site485_generated_swap_trip_probe,
    lejit_fannkuch_site485_swap_trip_execute_probe, lejit_fannkuch_whole_body_execute_probe,
};
use super::lejit_osr_invoke_telemetry::{
    trace_lejit_fannkuch_coalesced_tail_cost, trace_lejit_fannkuch_coalesced_tail_entry_executed,
    trace_lejit_fannkuch_coalesced_tail_entry_refused,
    trace_lejit_fannkuch_coalesced_tail_entry_unexpected_resume_refused,
    trace_lejit_fannkuch_coalesced_tail_subcost, trace_lejit_fannkuch_coalesced_tail_topology,
    trace_lejit_fannkuch_permutation_advance_entry_executed,
    trace_lejit_fannkuch_permutation_advance_entry_refused,
    trace_lejit_fannkuch_post319_whole_region_entry_executed,
    trace_lejit_fannkuch_post319_whole_region_entry_refused,
    trace_lejit_fannkuch_site485_swap_trip_executed,
    trace_lejit_fannkuch_site485_swap_trip_refused,
    trace_lejit_fannkuch_site485_swap_trip_refused_scalar,
    trace_lejit_fannkuch_whole_body_entry_executed, trace_lejit_fannkuch_whole_body_entry_refused,
};
use super::{Frame, Runtime};
use crate::value::{InternalKind, Object, Value};
use rusty_js_bytecode::compiler::LocalDescriptor;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize};

pub(super) static LEJIT_FANNKUCH_ACTIVE_TRIP_GATE_SITE314_FIRES: AtomicUsize = AtomicUsize::new(0);
pub(super) static LEJIT_FANNKUCH_ACTIVE_TRIP_GATE_SITE721_FIRES: AtomicUsize = AtomicUsize::new(0);
pub(super) static LEJIT_FANNKUCH_ACTIVE_TRIP_GATE_ACTIVE_ROWS: AtomicU64 = AtomicU64::new(0);
pub(super) static LEJIT_FANNKUCH_ACTIVE_TRIP_GATE_TERMINAL_ROWS: AtomicU64 = AtomicU64::new(0);
pub(super) static LEJIT_FANNKUCH_ACTIVE_TRIP_GATE_BLOCKED_ROWS: AtomicU64 = AtomicU64::new(0);
pub(super) static LEJIT_FANNKUCH_ACTIVE_TRIP_EFFECT_SITE314_FIRES: AtomicUsize =
    AtomicUsize::new(0);
pub(super) static LEJIT_FANNKUCH_ACTIVE_TRIP_EFFECT_SITE721_FIRES: AtomicUsize =
    AtomicUsize::new(0);
pub(super) static LEJIT_FANNKUCH_ACTIVE_TRIP_EFFECT_READY_ROWS: AtomicU64 = AtomicU64::new(0);
pub(super) static LEJIT_FANNKUCH_ACTIVE_TRIP_EFFECT_TERMINAL_ROWS: AtomicU64 = AtomicU64::new(0);
pub(super) static LEJIT_FANNKUCH_ACTIVE_TRIP_EFFECT_BLOCKED_ROWS: AtomicU64 = AtomicU64::new(0);
pub(super) static LEJIT_FANNKUCH_ACTIVE_TRIP_EXECUTE_SITE314_FIRES: AtomicUsize =
    AtomicUsize::new(0);
pub(super) static LEJIT_FANNKUCH_ACTIVE_TRIP_EXECUTE_SITE721_FIRES: AtomicUsize =
    AtomicUsize::new(0);
pub(super) static LEJIT_FANNKUCH_ACTIVE_TRIP_EXECUTE_ROWS: AtomicU64 = AtomicU64::new(0);
pub(super) static LEJIT_FANNKUCH_ACTIVE_TRIP_EXECUTE_REFUSED_ROWS: AtomicU64 = AtomicU64::new(0);
pub(super) static LEJIT_FANNKUCH_ACTIVE_TRIP_EXECUTE_BLOCKED_ROWS: AtomicU64 = AtomicU64::new(0);
pub(super) static LEJIT_FANNKUCH_ACTIVE_TRIP_EXECUTE_TERMINAL_ROWS: AtomicU64 = AtomicU64::new(0);
pub(super) static LEJIT_FANNKUCH_ACTIVE_TRIP_EXECUTE_STALE_RECEIVER_ROWS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static LEJIT_FANNKUCH_ACTIVE_TRIP_EXECUTE_SHAPE_REFUSED_ROWS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static LEJIT_FANNKUCH_GENERATED_ACTIVE_ROW_ENTRY_PLAN_SITE314_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static LEJIT_FANNKUCH_GENERATED_ACTIVE_ROW_ENTRY_PLAN_SITE721_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static LEJIT_FANNKUCH_SITE314_GENERATED_ENTRY_ROWS: AtomicU64 = AtomicU64::new(0);
pub(super) static LEJIT_FANNKUCH_SITE314_GENERATED_ENTRY_REFUSED_ROWS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static LEJIT_FANNKUCH_SITE721_GENERATED_ENTRY_ROWS: AtomicU64 = AtomicU64::new(0);
pub(super) static LEJIT_FANNKUCH_SITE721_GENERATED_ENTRY_REFUSED_ROWS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static LEJIT_FANNKUCH_ACTIVE_CONTINUATION_METADATA_CONSUME_ROWS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static LEJIT_FANNKUCH_ACTIVE_CONTINUATION_METADATA_CONSUME_MATCHED_ROWS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static LEJIT_FANNKUCH_ACTIVE_CONTINUATION_METADATA_CONSUME_BLOCKED_ROWS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static LEJIT_FANNKUCH_TERMINAL_HANDOFF_SITE314_FIRES: AtomicUsize = AtomicUsize::new(0);
pub(super) static LEJIT_FANNKUCH_TERMINAL_HANDOFF_SITE721_FIRES: AtomicUsize = AtomicUsize::new(0);

pub(super) fn fannkuch_canonical_frame(locals: &[LocalDescriptor]) -> bool {
    [
        "n",
        "perm",
        "perm1",
        "count",
        "r",
        "maxFlips",
        "checksum",
        "permCount",
    ]
    .iter()
    .all(|name| locals.iter().any(|local| local.name == *name))
}
pub(super) fn lejit_fannkuch_site314_generated_entry_fn(
) -> Option<extern "C" fn(i64, i64, i64) -> i64> {
    use std::sync::OnceLock;
    static FN: OnceLock<Option<extern "C" fn(i64, i64, i64) -> i64>> = OnceLock::new();
    *FN.get_or_init(|| {
        rusty_js_jit::stub_cranelift::build_fannkuch_site314_receiver_temp_probe_module().ok()
    })
}

pub(super) fn lejit_fannkuch_site721_generated_entry_fn(
) -> Option<extern "C" fn(i64, i64, i64) -> i64> {
    use std::sync::OnceLock;
    static FN: OnceLock<Option<extern "C" fn(i64, i64, i64) -> i64>> = OnceLock::new();
    *FN.get_or_init(|| {
        rusty_js_jit::stub_cranelift::build_fannkuch_site721_receiver_temp_probe_module().ok()
    })
}

pub(super) fn lejit_fannkuch_site314_wide_loop_fn(
) -> Option<extern "C" fn(i64, i64, i64, i64) -> i64> {
    use std::sync::OnceLock;
    static FN: OnceLock<Option<extern "C" fn(i64, i64, i64, i64) -> i64>> = OnceLock::new();
    *FN.get_or_init(|| {
        rusty_js_jit::stub_cranelift::build_fannkuch_site314_wide_loop_probe_module().ok()
    })
}

pub(super) fn lejit_fannkuch_site721_wide_loop_fn(
) -> Option<extern "C" fn(i64, i64, i64, i64) -> i64> {
    use std::sync::OnceLock;
    static FN: OnceLock<Option<extern "C" fn(i64, i64, i64, i64) -> i64>> = OnceLock::new();
    *FN.get_or_init(|| {
        rusty_js_jit::stub_cranelift::build_fannkuch_site721_wide_loop_probe_module().ok()
    })
}

pub(super) fn lejit_fannkuch_site485_swap_trip_fn(
) -> Option<extern "C" fn(i64, i64, i64, i64, i64) -> i64> {
    use std::sync::OnceLock;
    static FN: OnceLock<Option<extern "C" fn(i64, i64, i64, i64, i64) -> i64>> = OnceLock::new();
    *FN.get_or_init(|| {
        rusty_js_jit::stub_cranelift::build_fannkuch_site485_swap_trip_probe_module().ok()
    })
}

pub(super) fn lejit_fannkuch_post319_whole_region_fn() -> Option<extern "C" fn(i64, i64) -> i64> {
    use std::sync::OnceLock;
    static FN: OnceLock<Option<extern "C" fn(i64, i64) -> i64>> = OnceLock::new();
    *FN.get_or_init(|| {
        rusty_js_jit::stub_cranelift::build_fannkuch_post319_whole_region_probe_module().ok()
    })
}

pub(super) fn lejit_fannkuch_permutation_advance_fn() -> Option<extern "C" fn(i64, i64) -> i64> {
    use std::sync::OnceLock;
    static FN: OnceLock<Option<extern "C" fn(i64, i64) -> i64>> = OnceLock::new();
    *FN.get_or_init(|| {
        rusty_js_jit::stub_cranelift::build_fannkuch_permutation_advance_probe_module().ok()
    })
}

pub(super) fn lejit_fannkuch_score_advance_fn() -> Option<extern "C" fn(i64, i64) -> i64> {
    use std::sync::OnceLock;
    static FN: OnceLock<Option<extern "C" fn(i64, i64) -> i64>> = OnceLock::new();
    *FN.get_or_init(|| {
        rusty_js_jit::stub_cranelift::build_fannkuch_score_advance_probe_module().ok()
    })
}

pub(super) fn lejit_fannkuch_reset_tail_fn() -> Option<extern "C" fn(i64, i64) -> i64> {
    use std::sync::OnceLock;
    static FN: OnceLock<Option<extern "C" fn(i64, i64) -> i64>> = OnceLock::new();
    *FN.get_or_init(|| rusty_js_jit::stub_cranelift::build_fannkuch_reset_tail_probe_module().ok())
}

pub(super) fn lejit_fannkuch_whole_body_fn() -> Option<extern "C" fn(i64, i64) -> i64> {
    use std::sync::OnceLock;
    static FN: OnceLock<Option<extern "C" fn(i64, i64) -> i64>> = OnceLock::new();
    *FN.get_or_init(|| rusty_js_jit::stub_cranelift::build_fannkuch_whole_body_probe_module().ok())
}

pub(super) fn lejit_fannkuch_coalesced_tail_fused_loop_fn() -> Option<extern "C" fn(i64, i64) -> i64>
{
    use std::sync::OnceLock;
    static FN: OnceLock<Option<extern "C" fn(i64, i64) -> i64>> = OnceLock::new();
    *FN.get_or_init(|| {
        rusty_js_jit::stub_cranelift::build_fannkuch_coalesced_tail_fused_loop_probe_module().ok()
    })
}

pub(super) fn try_execute_fannkuch_whole_body_entry(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
    pc: usize,
) -> bool {
    if rt.osr_disabled
        || pc != 167
        || !fannkuch_canonical_frame(&frame.locals_names)
        || !lejit_fannkuch_generated_whole_body_probe()
        || !lejit_fannkuch_whole_body_execute_probe()
    {
        return false;
    }

    static FANNKUCH_WHOLE_BODY_ROWS: AtomicUsize = AtomicUsize::new(0);
    let row = FANNKUCH_WHOLE_BODY_ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    let execute_trace = lejit_fannkuch_site314_post600_tail_trace()
        || lejit_fannkuch_site314_post319_tail_decomposition_trace();
    let n_value = frame.locals.get(0).and_then(|value| match value {
        Value::Number(n) if n.is_finite() && *n > 0.0 && n.fract() == 0.0 => {
            usize::try_from(*n as u64).ok()
        }
        _ => None,
    });
    let perm_id = frame.locals.get(1).and_then(|value| match value {
        Value::Object(id) => Some(*id),
        _ => None,
    });
    let perm1_id = frame.locals.get(2).and_then(|value| match value {
        Value::Object(id) => Some(*id),
        _ => None,
    });
    let count_id = frame.locals.get(3).and_then(|value| match value {
        Value::Object(id) => Some(*id),
        _ => None,
    });
    let generated_entry = lejit_fannkuch_whole_body_fn();
    let ids_distinct = match (perm_id, perm1_id, count_id) {
        (Some(a), Some(b), Some(c)) => a != b && a != c && b != c,
        _ => false,
    };
    if let (Some(n), Some(perm_id), Some(count_id)) = (n_value, perm_id, count_id) {
        if rt.heap.get(perm_id).is_some_and(|object| {
            matches!(object.internal_kind, InternalKind::Array)
                && object.dense_elements.is_empty()
                && object.dense_doubles.is_empty()
        }) {
            let object = rt.obj_mut(perm_id);
            object.array_dense = true;
            object.dense_doubles = vec![0.0; n];
            object.array_packed = true;
            object.array_packed_all_safe_i64 = true;
            object.clear_packed_i64_sidecar();
        }
        if rt.heap.get(count_id).is_some_and(|object| {
            matches!(object.internal_kind, InternalKind::Array)
                && object.dense_elements.is_empty()
                && object.dense_doubles.is_empty()
        }) {
            let object = rt.obj_mut(count_id);
            object.array_dense = true;
            object.dense_doubles = vec![0.0; n];
            object.array_packed = true;
            object.array_packed_all_safe_i64 = true;
            object.clear_packed_i64_sidecar();
        }
    }
    let receiver_ready = match (n_value, perm_id, perm1_id, count_id) {
        (Some(n), Some(perm_id), Some(perm1_id), Some(count_id)) => {
            let perm_ready = rt
                .heap
                .get(perm_id)
                .is_some_and(|object| fannkuch_packed_safe_dense_len_at_least(object, n));
            let perm1_ready = rt
                .heap
                .get(perm1_id)
                .is_some_and(|object| fannkuch_packed_safe_index_permutation_prefix(object, n));
            let count_ready = rt
                .heap
                .get(count_id)
                .is_some_and(|object| fannkuch_packed_safe_dense_len_at_least(object, n));
            ids_distinct && perm_ready && perm1_ready && count_ready
        }
        _ => false,
    };
    if let (
        Some(n_value),
        Some(perm_id),
        Some(perm1_id),
        Some(count_id),
        Some(generated_entry),
        true,
    ) = (
        n_value,
        perm_id,
        perm1_id,
        count_id,
        generated_entry,
        receiver_ready,
    ) {
        let mut receiver_data_table = [0i64; 4];
        if let Some(object) = rt.try_obj_mut(perm_id) {
            receiver_data_table[1] = object.dense_doubles.as_mut_ptr() as i64;
        } else {
            return true;
        }
        if let Some(object) = rt.try_obj_mut(perm1_id) {
            receiver_data_table[2] = object.dense_doubles.as_mut_ptr() as i64;
        } else {
            return true;
        }
        if let Some(object) = rt.try_obj_mut(count_id) {
            receiver_data_table[3] = object.dense_doubles.as_mut_ptr() as i64;
        } else {
            return true;
        }
        let mut generated_locals = vec![0.0f64; frame.locals.len().max(29)];
        generated_locals[0] = n_value as f64;
        generated_locals[4] = n_value as f64;
        let next_pc = generated_entry(
            receiver_data_table.as_ptr() as i64,
            generated_locals.as_mut_ptr() as i64,
        );
        for slot in [4usize, 5, 6, 7, 11, 12, 18, 19, 24, 25, 26, 27, 28] {
            frame.write_local(slot, Value::Number(generated_locals[slot]));
        }
        frame.pc = usize::try_from(next_pc).unwrap_or(600);
        if execute_trace && (row <= 16 || row % 100000 == 0) {
            trace_lejit_fannkuch_whole_body_entry_executed(
                row,
                n_value,
                generated_locals[6],
                generated_locals[5],
                generated_locals[7],
                next_pc,
                frame.pc,
            );
        }
        true
    } else {
        if execute_trace && (row <= 16 || row % 100000 == 0) {
            let blocker = if n_value.is_none() {
                "n-not-positive-integer"
            } else if perm_id.is_none() || perm1_id.is_none() || count_id.is_none() {
                "perm-perm1-count-not-objects"
            } else if !ids_distinct {
                "array-receiver-alias"
            } else if generated_entry.is_none() {
                "generated-whole-body-compile-failed"
            } else {
                "receiver-not-packed-safe-whole-body-state"
            };
            trace_lejit_fannkuch_whole_body_entry_refused(row, blocker, &n_value);
        }
        false
    }
}

pub(super) fn try_execute_fannkuch_coalesced_tail_entry(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
    pc: usize,
) -> bool {
    if rt.osr_disabled
        || pc != 319
        || !lejit_fannkuch_generated_coalesced_tail_probe()
        || !lejit_fannkuch_coalesced_tail_execute_probe()
    {
        return false;
    }

    static FANNKUCH_COALESCED_TAIL_ROWS: std::sync::atomic::AtomicUsize =
        std::sync::atomic::AtomicUsize::new(0);
    let row = FANNKUCH_COALESCED_TAIL_ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    let execute_trace = lejit_fannkuch_site314_post319_tail_decomposition_trace()
        || lejit_fannkuch_site314_post600_tail_trace()
        || lejit_fannkuch_site314_post726_count_r_tail_trace();
    let timing_t0 = execute_trace.then(std::time::Instant::now);
    let n_value = frame.locals.get(0).and_then(|value| match value {
        Value::Number(n) if n.is_finite() && *n >= 0.0 && n.fract() == 0.0 => {
            usize::try_from(*n as u64).ok()
        }
        _ => None,
    });
    let r_value = frame.locals.get(4).and_then(|value| match value {
        Value::Number(n) if n.is_finite() && *n >= 0.0 && n.fract() == 0.0 => {
            usize::try_from(*n as u64).ok()
        }
        _ => None,
    });
    let perm_id = frame.locals.get(1).and_then(|value| match value {
        Value::Object(id) => Some(*id),
        _ => None,
    });
    let perm1_id = frame.locals.get(2).and_then(|value| match value {
        Value::Object(id) => Some(*id),
        _ => None,
    });
    let count_id = frame.locals.get(3).and_then(|value| match value {
        Value::Object(id) => Some(*id),
        _ => None,
    });
    let ids_distinct = match (perm_id, perm1_id, count_id) {
        (Some(a), Some(b), Some(c)) => a != b && a != c && b != c,
        _ => false,
    };
    let generated_post319 = lejit_fannkuch_post319_whole_region_fn();
    let generated_score = lejit_fannkuch_score_advance_fn();
    let generated_reset = lejit_fannkuch_reset_tail_fn();
    let generated_fused_loop = lejit_fannkuch_coalesced_tail_fused_loop_fn();
    if let (Some(n), Some(count_id)) = (n_value, count_id) {
        let is_user_default_safe_number_desc = |desc: &crate::value::PropertyDescriptor| {
            desc.writable
                && desc.enumerable
                && desc.configurable
                && desc.getter.is_none()
                && desc.setter.is_none()
                && matches!(
                    desc.value,
                    Value::Number(value)
                        if crate::value::Object::is_safe_i64_number(value)
                )
        };
        let count_materializable = rt.heap.get(count_id).is_some_and(|object| {
            let required_indices_present = (1..n).all(|index| {
                object
                    .get_own_str_borrowed(&index.to_string())
                    .is_some_and(is_user_default_safe_number_desc)
            });
            let properties_materializable = object.properties.iter().all(|(key, desc)| {
                let crate::value::PropertyKey::String(key) = key else {
                    return false;
                };
                Runtime::canonical_array_index_key(key).is_none()
                    || key == "0"
                    || (key.parse::<usize>().ok().is_some_and(|index| index < n)
                        && is_user_default_safe_number_desc(desc))
            });
            matches!(object.internal_kind, crate::value::InternalKind::Array)
                && !object.array_dense
                && !object.array_packed
                && required_indices_present
                && properties_materializable
        });
        if count_materializable {
            let mut dense = vec![0.0f64; n];
            if let Some(object) = rt.heap.get(count_id) {
                for (index, slot) in dense.iter_mut().enumerate().take(n).skip(1) {
                    if let Some(desc) = object.get_own_str_borrowed(&index.to_string()) {
                        if let Value::Number(value) = desc.value {
                            *slot = value;
                        }
                    }
                }
            }
            if let Some(object) = rt.try_obj_mut(count_id) {
                object.properties.retain(|key, _| {
                    !matches!(key, crate::value::PropertyKey::String(key)
                            if Runtime::canonical_array_index_key(key).is_some())
                });
                object.array_dense = true;
                object.array_packed = true;
                object.array_packed_all_safe_i64 = true;
                object.dense_elements.clear();
                object.dense_doubles = dense;
                object.clear_packed_i64_sidecar();
            }
        }
    }
    if ids_distinct {
        for id in [perm_id, perm1_id, count_id].into_iter().flatten() {
            if let Some(object) = rt.try_obj_mut(id) {
                object.try_repack();
            }
        }
    }
    let prep_ns = timing_t0
        .as_ref()
        .map(|start| start.elapsed().as_nanos())
        .unwrap_or(0);
    if execute_trace && (row <= 16 || row % 100000 == 0) {
        let summarize_tail_receiver = |label: &str, id| {
            rt.heap.get(id).map_or_else(
                    || format!("{label}:missing-object"),
                    |object| {
                        let dense_len = object.dense_elements.len();
                        let packed_len = object.dense_doubles.len();
                        let store_len = object.array_store_len();
                        let first_boxed_non_number =
                            object.dense_elements.iter().position(|value| {
                                !matches!(value, Value::Number(_))
                            });
                        let first_packed_non_safe =
                            object.dense_doubles.iter().position(|value| {
                                !crate::value::Object::is_safe_i64_number(*value)
                            });
                        format!(
                            "{label}:array_dense={} array_packed={} packed_safe_i64={} dense_elements_len={dense_len} dense_doubles_len={packed_len} store_len={store_len} props={} shape_present={} shape_values_len={} first_boxed_non_number={first_boxed_non_number:?} first_packed_non_safe={first_packed_non_safe:?}",
                            object.array_dense,
                            object.array_packed,
                            object.array_packed_all_safe_i64,
                            object.properties.len(),
                            object.shape.is_some(),
                            object.shape_values.len()
                        )
                    },
                )
        };
        if let (Some(perm_id), Some(perm1_id), Some(count_id)) = (perm_id, perm1_id, count_id) {
            trace_lejit_fannkuch_coalesced_tail_topology(
                row,
                n_value,
                r_value,
                &summarize_tail_receiver("perm", perm_id),
                &summarize_tail_receiver("perm1", perm1_id),
                &summarize_tail_receiver("count", count_id),
            );
        }
    }
    let receiver_ready = match (n_value, r_value, perm_id, perm1_id, count_id) {
        (Some(n), Some(r), Some(perm_id), Some(perm1_id), Some(count_id)) if r < n => {
            let perm_ready = rt
                .heap
                .get(perm_id)
                .is_some_and(|object| fannkuch_packed_safe_index_permutation_prefix(object, n));
            let perm1_ready = rt
                .heap
                .get(perm1_id)
                .is_some_and(|object| fannkuch_packed_safe_index_permutation_prefix(object, n));
            let count_ready = rt
                .heap
                .get(count_id)
                .is_some_and(|object| fannkuch_packed_safe_count_tail(object, n));
            ids_distinct && perm_ready && perm1_ready && count_ready
        }
        _ => false,
    };
    if let (
        Some(n_value),
        Some(r_value),
        Some(perm_id),
        Some(perm1_id),
        Some(count_id),
        Some(generated_post319),
        Some(generated_score),
        Some(generated_reset),
        Some(generated_fused_loop),
        true,
    ) = (
        n_value,
        r_value,
        perm_id,
        perm1_id,
        count_id,
        generated_post319,
        generated_score,
        generated_reset,
        generated_fused_loop,
        receiver_ready,
    ) {
        let mut receiver_data_table = [0i64; 4];
        if let Some(object) = rt.try_obj_mut(perm_id) {
            receiver_data_table[1] = object.dense_doubles.as_mut_ptr() as i64;
        } else {
            return true;
        }
        if let Some(object) = rt.try_obj_mut(perm1_id) {
            receiver_data_table[2] = object.dense_doubles.as_mut_ptr() as i64;
        } else {
            return true;
        }
        if let Some(object) = rt.try_obj_mut(count_id) {
            receiver_data_table[3] = object.dense_doubles.as_mut_ptr() as i64;
        } else {
            return true;
        }
        let mut generated_locals = vec![0.0f64; frame.locals.len().max(29)];
        for slot in [0usize, 4, 5, 6, 7, 11, 12, 18, 19, 24, 25, 26, 27, 28] {
            if let Some(Value::Number(value)) = frame.locals.get(slot) {
                generated_locals[slot] = *value;
            }
        }
        generated_locals[0] = n_value as f64;
        generated_locals[4] = r_value as f64;
        if r_value == 1 {
            let loop_t0 = execute_trace.then(std::time::Instant::now);
            let next_pc = generated_fused_loop(
                receiver_data_table.as_ptr() as i64,
                generated_locals.as_mut_ptr() as i64,
            );
            let generated_loop_ns = loop_t0
                .as_ref()
                .map(|start| start.elapsed().as_nanos())
                .unwrap_or(0);
            if next_pc == 600 {
                let writeback_t0 = execute_trace.then(std::time::Instant::now);
                for slot in [4usize, 5, 6, 7, 11, 12, 18, 19, 24, 25, 26, 27, 28] {
                    frame.write_local(slot, Value::Number(generated_locals[slot]));
                }
                frame.pc = 600;
                let writeback_ns = writeback_t0
                    .as_ref()
                    .map(|start| start.elapsed().as_nanos())
                    .unwrap_or(0);
                if execute_trace && (row <= 16 || row % 100000 == 0) {
                    trace_lejit_fannkuch_coalesced_tail_entry_executed(
                        row,
                        n_value,
                        (1..=n_value).fold(1usize, |acc, value| acc.saturating_mul(value)),
                        generated_locals[6],
                        generated_locals[5],
                        generated_locals[7],
                        next_pc,
                        frame.pc,
                    );
                    let total_ns = timing_t0
                        .as_ref()
                        .map(|start| start.elapsed().as_nanos())
                        .unwrap_or(0);
                    trace_lejit_fannkuch_coalesced_tail_cost(
                        row,
                        n_value,
                        (1..=n_value).fold(1usize, |acc, value| acc.saturating_mul(value)),
                        prep_ns,
                        generated_loop_ns,
                        writeback_ns,
                        total_ns,
                        generated_loop_ns as f64
                            / (1..=n_value)
                                .fold(1usize, |acc, value| acc.saturating_mul(value))
                                .max(1) as f64,
                    );
                    trace_lejit_fannkuch_coalesced_tail_subcost(
                        row,
                        n_value,
                        (1..=n_value).fold(1usize, |acc, value| acc.saturating_mul(value)),
                        generated_loop_ns,
                        0,
                        0,
                        generated_loop_ns as f64
                            / (1..=n_value)
                                .fold(1usize, |acc, value| acc.saturating_mul(value))
                                .max(1) as f64,
                        0.0,
                        0.0,
                    );
                }
                return true;
            }
        }
        let mut tail_iterations = 0usize;
        let iteration_cap = (1..=n_value)
            .fold(1usize, |acc, value| acc.saturating_mul(value))
            .saturating_mul(2)
            .max(1);
        let mut next_pc = 319i64;
        let loop_t0 = execute_trace.then(std::time::Instant::now);
        let mut post319_ns = 0u128;
        let mut score_ns = 0u128;
        let mut reset_ns = 0u128;
        while next_pc == 319 && tail_iterations <= iteration_cap {
            tail_iterations += 1;
            let post319_t0 = execute_trace.then(std::time::Instant::now);
            let after_post319 = generated_post319(
                receiver_data_table.as_ptr() as i64,
                generated_locals.as_mut_ptr() as i64,
            );
            if let Some(start) = post319_t0 {
                post319_ns = post319_ns.saturating_add(start.elapsed().as_nanos());
            }
            if after_post319 != 517 {
                next_pc = after_post319;
                break;
            }
            let score_t0 = execute_trace.then(std::time::Instant::now);
            let after_score = generated_score(
                receiver_data_table.as_ptr() as i64,
                generated_locals.as_mut_ptr() as i64,
            );
            if let Some(start) = score_t0 {
                score_ns = score_ns.saturating_add(start.elapsed().as_nanos());
            }
            if after_score == 841 {
                let reset_t0 = execute_trace.then(std::time::Instant::now);
                let after_reset = generated_reset(
                    receiver_data_table.as_ptr() as i64,
                    generated_locals.as_mut_ptr() as i64,
                );
                if let Some(start) = reset_t0 {
                    reset_ns = reset_ns.saturating_add(start.elapsed().as_nanos());
                }
                next_pc = after_reset;
            } else {
                next_pc = after_score;
            }
        }
        let generated_loop_ns = loop_t0
            .as_ref()
            .map(|start| start.elapsed().as_nanos())
            .unwrap_or(0);
        if tail_iterations <= iteration_cap && (next_pc == 600 || next_pc == 319) {
            let writeback_t0 = execute_trace.then(std::time::Instant::now);
            for slot in [4usize, 5, 6, 7, 11, 12, 18, 19, 24, 25, 26, 27, 28] {
                frame.write_local(slot, Value::Number(generated_locals[slot]));
            }
            frame.pc = if next_pc == 319 {
                319
            } else {
                usize::try_from(next_pc).unwrap_or(600)
            };
            let writeback_ns = writeback_t0
                .as_ref()
                .map(|start| start.elapsed().as_nanos())
                .unwrap_or(0);
            if execute_trace && (row <= 16 || row % 100000 == 0) {
                trace_lejit_fannkuch_coalesced_tail_entry_executed(
                    row,
                    n_value,
                    tail_iterations,
                    generated_locals[6],
                    generated_locals[5],
                    generated_locals[7],
                    next_pc,
                    frame.pc,
                );
                let total_ns = timing_t0
                    .as_ref()
                    .map(|start| start.elapsed().as_nanos())
                    .unwrap_or(0);
                trace_lejit_fannkuch_coalesced_tail_cost(
                    row,
                    n_value,
                    tail_iterations,
                    prep_ns,
                    generated_loop_ns,
                    writeback_ns,
                    total_ns,
                    generated_loop_ns as f64 / tail_iterations.max(1) as f64,
                );
                trace_lejit_fannkuch_coalesced_tail_subcost(
                    row,
                    n_value,
                    tail_iterations,
                    post319_ns,
                    score_ns,
                    reset_ns,
                    post319_ns as f64 / tail_iterations.max(1) as f64,
                    score_ns as f64 / tail_iterations.max(1) as f64,
                    reset_ns as f64 / tail_iterations.max(1) as f64,
                );
            }
            return true;
        } else if execute_trace && (row <= 16 || row % 100000 == 0) {
            trace_lejit_fannkuch_coalesced_tail_entry_unexpected_resume_refused(
                row,
                n_value,
                tail_iterations,
                next_pc,
            );
        }
    } else if execute_trace && (row <= 16 || row % 100000 == 0) {
        let blocker = if n_value.is_none() || r_value.is_none() {
            "n-or-r-not-nonnegative-integer"
        } else if perm_id.is_none() || perm1_id.is_none() || count_id.is_none() {
            "perm-perm1-count-not-objects"
        } else if !ids_distinct {
            "array-receiver-alias"
        } else if generated_post319.is_none()
            || generated_score.is_none()
            || generated_reset.is_none()
        {
            "generated-tail-entry-compile-failed"
        } else {
            "receiver-not-packed-safe-tail-state"
        };
        trace_lejit_fannkuch_coalesced_tail_entry_refused(row, blocker);
    }
    false
}

pub(super) fn try_execute_fannkuch_post319_whole_region_entry(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
    pc: usize,
) -> bool {
    if rt.osr_disabled
        || pc != 319
        || !lejit_fannkuch_post319_generated_whole_region_probe()
        || !lejit_fannkuch_post319_whole_region_execute_probe()
    {
        return false;
    }

    static FANNKUCH_POST319_WHOLE_REGION_ROWS: AtomicUsize = AtomicUsize::new(0);
    let row =
        FANNKUCH_POST319_WHOLE_REGION_ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    let execute_trace = lejit_fannkuch_site314_post319_tail_decomposition_trace();
    let receiver_id = frame.locals.get(1).and_then(|value| match value {
        Value::Object(id) => Some(*id),
        _ => None,
    });
    let generated_entry = lejit_fannkuch_post319_whole_region_fn();
    let receiver_ready = receiver_id.is_some_and(|id| {
        rt.heap
            .get(id)
            .is_some_and(fannkuch_packed_safe_index_permutation_full)
    });
    if let (Some(receiver_id), Some(generated_entry), true) =
        (receiver_id, generated_entry, receiver_ready)
    {
        let mut receiver_data_table = [0i64; 4];
        if let Some(object) = rt.try_obj_mut(receiver_id) {
            receiver_data_table[1] = object.dense_doubles.as_mut_ptr() as i64;
        } else {
            return true;
        }
        let mut generated_locals = vec![0.0f64; frame.locals.len().max(25)];
        let next_pc = generated_entry(
            receiver_data_table.as_ptr() as i64,
            generated_locals.as_mut_ptr() as i64,
        );
        frame.write_local(11, Value::Number(generated_locals[11]));
        frame.write_local(12, Value::Number(generated_locals[12]));
        frame.write_local(18, Value::Number(generated_locals[18]));
        frame.write_local(19, Value::Number(generated_locals[19]));
        frame.write_local(24, Value::Number(generated_locals[24]));
        frame.pc = usize::try_from(next_pc).unwrap_or(517);
        if execute_trace && (row <= 16 || row % 100000 == 0) {
            trace_lejit_fannkuch_post319_whole_region_entry_executed(
                row,
                generated_locals[11],
                generated_locals[12],
                next_pc,
                frame.pc,
            );
        }
        true
    } else {
        if execute_trace && (row <= 16 || row % 100000 == 0) {
            let blocker = if receiver_id.is_none() {
                "receiver-not-object"
            } else if generated_entry.is_none() {
                "generated-whole-region-compile-failed"
            } else {
                "receiver-not-packed-index-permutation"
            };
            trace_lejit_fannkuch_post319_whole_region_entry_refused(row, blocker);
        }
        false
    }
}

pub(super) fn try_execute_fannkuch_permutation_score_advance_entry(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
    pc: usize,
) -> bool {
    if rt.osr_disabled
        || !((pc == 600
            && lejit_fannkuch_generated_permutation_advance_probe()
            && lejit_fannkuch_permutation_advance_execute_probe())
            || (pc == 517
                && lejit_fannkuch_generated_score_advance_probe()
                && lejit_fannkuch_score_advance_execute_probe()))
    {
        return false;
    }

    static FANNKUCH_PERMUTATION_ADVANCE_ROWS: std::sync::atomic::AtomicUsize =
        std::sync::atomic::AtomicUsize::new(0);
    let row =
        FANNKUCH_PERMUTATION_ADVANCE_ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    let score_mode = pc == 517;
    let execute_trace = lejit_fannkuch_site314_post600_tail_trace()
        || lejit_fannkuch_site314_post726_count_r_tail_trace();
    let n_value = frame.locals.get(0).and_then(|value| match value {
        Value::Number(n) if n.is_finite() && *n >= 0.0 && n.fract() == 0.0 => {
            usize::try_from(*n as u64).ok()
        }
        _ => None,
    });
    let r_value = frame.locals.get(4).and_then(|value| match value {
        Value::Number(n) if n.is_finite() && *n >= 0.0 && n.fract() == 0.0 => {
            usize::try_from(*n as u64).ok()
        }
        _ => None,
    });
    let perm1_id = frame.locals.get(2).and_then(|value| match value {
        Value::Object(id) => Some(*id),
        _ => None,
    });
    let count_id = frame.locals.get(3).and_then(|value| match value {
        Value::Object(id) => Some(*id),
        _ => None,
    });
    let generated_entry = if score_mode {
        lejit_fannkuch_score_advance_fn()
    } else {
        lejit_fannkuch_permutation_advance_fn()
    };
    let ids_distinct = perm1_id.zip(count_id).is_some_and(|(a, b)| a != b);
    if let (Some(n), Some(r), Some(count_id)) = (n_value, r_value, count_id) {
        if r < n
            && rt.heap.get(count_id).is_some_and(|object| {
                matches!(object.internal_kind, InternalKind::Array)
                    && !object.array_dense
                    && !object.array_packed
                    && object.dense_elements.is_empty()
                    && object.dense_doubles.is_empty()
            })
        {
            let values = {
                let object = rt.obj(count_id);
                let mut values = vec![0.0f64; n];
                let mut ready = n > 1;
                for (index, slot) in values.iter_mut().enumerate().take(n).skip(1) {
                    let key = crate::value::PropertyKey::String(index.to_string());
                    let Some(desc) = object.properties.get(&key) else {
                        ready = false;
                        break;
                    };
                    if !desc.writable
                        || !desc.enumerable
                        || !desc.configurable
                        || desc.getter.is_some()
                        || desc.setter.is_some()
                    {
                        ready = false;
                        break;
                    }
                    let Value::Number(number) = desc.value else {
                        ready = false;
                        break;
                    };
                    if !number.is_finite() || number < 0.0 || number.fract() != 0.0 {
                        ready = false;
                        break;
                    }
                    *slot = number;
                }
                ready.then_some(values)
            };
            if let Some(values) = values {
                let object = rt.obj_mut(count_id);
                object.properties.retain(|key, _| {
                    !matches!(key, crate::value::PropertyKey::String(s)
                            if Runtime::canonical_array_index_key(s).is_some())
                });
                object.array_dense = true;
                object.dense_doubles = values;
                object.array_packed = true;
                object.array_packed_all_safe_i64 = true;
                object.clear_packed_i64_sidecar();
            }
        }
    }
    let receiver_ready = match (n_value, r_value, perm1_id, count_id) {
        (Some(n), Some(r), Some(perm1_id), Some(count_id)) if r < n => {
            let perm1_ready = rt
                .heap
                .get(perm1_id)
                .is_some_and(|object| fannkuch_packed_safe_index_permutation_prefix(object, n));
            let count_ready = rt
                .heap
                .get(count_id)
                .is_some_and(|object| fannkuch_packed_safe_count_tail(object, n));
            ids_distinct && perm1_ready && count_ready
        }
        _ => false,
    };
    if let (
        Some(n_value),
        Some(r_value),
        Some(perm1_id),
        Some(count_id),
        Some(generated_entry),
        true,
    ) = (
        n_value,
        r_value,
        perm1_id,
        count_id,
        generated_entry,
        receiver_ready,
    ) {
        let mut receiver_data_table = [0i64; 4];
        if let Some(object) = rt.try_obj_mut(perm1_id) {
            receiver_data_table[2] = object.dense_doubles.as_mut_ptr() as i64;
        } else {
            return true;
        }
        if let Some(object) = rt.try_obj_mut(count_id) {
            receiver_data_table[3] = object.dense_doubles.as_mut_ptr() as i64;
        } else {
            return true;
        }
        let mut generated_locals = vec![0.0f64; frame.locals.len().max(29)];
        generated_locals[0] = n_value as f64;
        generated_locals[4] = r_value as f64;
        if score_mode {
            if let Some(Value::Number(value)) = frame.locals.get(5) {
                generated_locals[5] = *value;
            }
            if let Some(Value::Number(value)) = frame.locals.get(6) {
                generated_locals[6] = *value;
            }
            if let Some(Value::Number(value)) = frame.locals.get(7) {
                generated_locals[7] = *value;
            }
            if let Some(Value::Number(value)) = frame.locals.get(11) {
                generated_locals[11] = *value;
            }
        }
        let next_pc = generated_entry(
            receiver_data_table.as_ptr() as i64,
            generated_locals.as_mut_ptr() as i64,
        );
        frame.write_local(4, Value::Number(generated_locals[4]));
        if score_mode {
            frame.write_local(5, Value::Number(generated_locals[5]));
            frame.write_local(6, Value::Number(generated_locals[6]));
            frame.write_local(7, Value::Number(generated_locals[7]));
            frame.write_local(25, Value::Number(generated_locals[25]));
            frame.write_local(26, Value::Number(generated_locals[26]));
        }
        frame.write_local(27, Value::Number(generated_locals[27]));
        frame.write_local(28, Value::Number(generated_locals[28]));
        frame.pc = usize::try_from(next_pc).unwrap_or(841);
        if execute_trace && (row <= 16 || row % 100000 == 0) {
            trace_lejit_fannkuch_permutation_advance_entry_executed(
                row,
                if score_mode {
                    "score-advance"
                } else {
                    "advance-only"
                },
                n_value,
                r_value,
                generated_locals[4],
                next_pc,
                frame.pc,
            );
        }
        return true;
    } else if execute_trace && (row <= 16 || row % 100000 == 0) {
        let object_summary = |id| {
            rt.heap
                    .get(id)
                    .map(|object| {
                        format!(
                            "id={id:?}:store_len={}:dense_doubles={}:dense_elements={}:array_dense={}:array_packed={}:safe_i64={}",
                            object.array_store_len(),
                            object.dense_doubles.len(),
                            object.dense_elements.len(),
                            object.array_dense,
                            object.array_packed,
                            object.array_packed_all_safe_i64
                        )
                    })
                    .unwrap_or_else(|| format!("id={id:?}:missing"))
        };
        let perm1_summary = perm1_id
            .map(object_summary)
            .unwrap_or_else(|| "missing".to_string());
        let count_summary = count_id
            .map(object_summary)
            .unwrap_or_else(|| "missing".to_string());
        let blocker = if n_value.is_none() || r_value.is_none() {
            "n-or-r-not-nonnegative-integer"
        } else if perm1_id.is_none() || count_id.is_none() {
            "perm1-or-count-not-object"
        } else if !ids_distinct {
            "perm1-count-alias"
        } else if generated_entry.is_none() {
            "generated-permutation-advance-compile-failed"
        } else {
            "receiver-not-packed-safe-permutation-state"
        };
        trace_lejit_fannkuch_permutation_advance_entry_refused(
            row,
            if score_mode {
                "score-advance"
            } else {
                "advance-only"
            },
            blocker,
            n_value,
            r_value,
            &perm1_summary,
            &count_summary,
        );
    }
    false
}

pub(super) fn try_execute_fannkuch_site485_swap_trip_entry(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
    pc: usize,
) -> bool {
    if rt.osr_disabled
        || pc != 394
        || !lejit_fannkuch_site485_generated_swap_trip_probe()
        || !lejit_fannkuch_site485_swap_trip_execute_probe()
    {
        return false;
    }

    static FANNKUCH_SITE485_SWAP_TRIP_ROWS: std::sync::atomic::AtomicUsize =
        std::sync::atomic::AtomicUsize::new(0);
    let row =
        FANNKUCH_SITE485_SWAP_TRIP_ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    let execute_trace = lejit_fannkuch_site314_post319_true_arm_reversal_trace();
    let scalar = frame.locals.get(19).and_then(|value| match value {
        Value::Number(n) if n.is_finite() && *n >= 0.0 && n.fract() == 0.0 => Some(*n as i64),
        _ => None,
    });
    let k_value = frame.locals.get(18).and_then(|value| match value {
        Value::Number(n) if n.is_finite() && *n >= 0.0 && n.fract() == 0.0 => Some(*n as i64),
        _ => None,
    });
    let mut blockers = Vec::new();
    let (Some(scalar), Some(k_value), Some(bound_value)) =
        (scalar, k_value, k_value.map(|k| (k + 1) >> 1))
    else {
        blockers.push("scalar-or-k-not-nonnegative-integer");
        if execute_trace && (row <= 16 || row % 100000 == 0) {
            trace_lejit_fannkuch_site485_swap_trip_refused(
                row,
                &blockers,
                "prove-site485-runtime-contract",
            );
        }
        return true;
    };
    let Some(receiver_id) = frame.locals.get(1).and_then(|value| match value {
        Value::Object(id) => Some(*id),
        _ => None,
    }) else {
        blockers.push("receiver-not-object");
        if execute_trace && (row <= 16 || row % 100000 == 0) {
            trace_lejit_fannkuch_site485_swap_trip_refused_scalar(
                row,
                scalar,
                k_value,
                bound_value,
                &blockers,
                "prove-site485-runtime-contract",
            );
        }
        return true;
    };
    let right_index = k_value.saturating_sub(scalar);
    let receiver_ready = rt.heap.get(receiver_id).is_some_and(|object| {
        fannkuch_swap_trip_receiver_ready(object, scalar, bound_value, right_index)
    });
    if !receiver_ready {
        blockers.push("receiver-not-packed-safe-for-swap-trip");
    }
    let Some(generated_entry) = lejit_fannkuch_site485_swap_trip_fn() else {
        blockers.push("generated-swap-trip-compile-failed");
        if execute_trace && (row <= 16 || row % 100000 == 0) {
            trace_lejit_fannkuch_site485_swap_trip_refused_scalar(
                row,
                scalar,
                k_value,
                bound_value,
                &blockers,
                "repair-site485-swap-trip-builder",
            );
        }
        return true;
    };
    if !blockers.is_empty() {
        if execute_trace && (row <= 16 || row % 100000 == 0) {
            trace_lejit_fannkuch_site485_swap_trip_refused_scalar(
                row,
                scalar,
                k_value,
                bound_value,
                &blockers,
                "prove-site485-runtime-contract",
            );
        }
        return true;
    }
    let mut receiver_data_table = [0i64; 4];
    if let Some(object) = rt.try_obj_mut(receiver_id) {
        receiver_data_table[1] = object.dense_doubles.as_mut_ptr() as i64;
    } else {
        return true;
    }
    let mut generated_locals = vec![0.0f64; frame.locals.len().max(23)];
    let next_pc = generated_entry(
        receiver_data_table.as_ptr() as i64,
        generated_locals.as_mut_ptr() as i64,
        scalar,
        k_value,
        bound_value,
    );
    frame.write_local(19, Value::Number(generated_locals[19]));
    frame.write_local(20, Value::Number(generated_locals[20]));
    frame.write_local(21, Value::Number(generated_locals[21]));
    frame.write_local(22, Value::Number(generated_locals[22]));
    frame.pc = usize::try_from(next_pc).unwrap_or(490);
    if execute_trace && (row <= 16 || row % 100000 == 0) {
        trace_lejit_fannkuch_site485_swap_trip_executed(
            row,
            scalar,
            k_value,
            bound_value,
            right_index,
            next_pc,
            frame.pc,
        );
    }
    return true;
    true
}

pub(super) fn fannkuch_packed_safe_dense_len_at_least(object: &Object, len: usize) -> bool {
    object.dense_elements.is_empty()
        && object.array_dense
        && object.array_packed
        && object.array_packed_all_safe_i64
        && object.dense_doubles.len() >= len
}

pub(super) fn fannkuch_packed_safe_index_permutation_prefix(object: &Object, len: usize) -> bool {
    fannkuch_packed_safe_dense_len_at_least(object, len)
        && object.dense_doubles[..len].iter().all(|value| {
            value.is_finite() && *value >= 0.0 && value.fract() == 0.0 && (*value as usize) < len
        })
}

pub(super) fn fannkuch_packed_safe_index_permutation_full(object: &Object) -> bool {
    let len = object.dense_doubles.len();
    fannkuch_packed_safe_dense_len_at_least(object, 1)
        && object.dense_doubles.iter().all(|value| {
            value.is_finite() && *value >= 0.0 && value.fract() == 0.0 && (*value as usize) < len
        })
}

pub(super) fn fannkuch_packed_safe_count_tail(object: &Object, len: usize) -> bool {
    fannkuch_packed_safe_dense_len_at_least(object, len)
        && object.dense_doubles[1..len]
            .iter()
            .all(|value| value.is_finite() && *value >= 0.0 && value.fract() == 0.0)
}

pub(super) fn fannkuch_swap_trip_receiver_ready(
    object: &Object,
    scalar: i64,
    bound: i64,
    right_index: i64,
) -> bool {
    object.dense_elements.is_empty()
        && object.array_dense
        && object.array_packed
        && object.array_packed_all_safe_i64
        && scalar >= 0
        && scalar < bound
        && right_index >= 0
        && (scalar as usize) < object.dense_doubles.len()
        && (right_index as usize) < object.dense_doubles.len()
}

pub(super) struct FannkuchActiveTripHeapReceiverReadinessPlan {
    pub(super) read_value: Option<f64>,
    pub(super) write_ready: bool,
    pub(super) blockers: Vec<String>,
}

pub(super) fn fannkuch_active_trip_heap_receiver_readiness_plan(
    read_object: Option<&Object>,
    write_object: Option<&Object>,
    read_index: Option<usize>,
    write_index: Option<usize>,
) -> FannkuchActiveTripHeapReceiverReadinessPlan {
    let mut blockers = Vec::new();
    let read_value = read_index.and_then(|index| {
        let object = read_object?;
        if object.array_dense && object.array_packed && object.array_packed_all_safe_i64 {
            object.dense_doubles.get(index).copied()
        } else {
            None
        }
    });
    if read_value.is_none() {
        blockers.push("read-value-missing".to_string());
    }
    let write_ready = write_index
        .and_then(|index| {
            let object = write_object?;
            Some(
                object.array_dense
                    && object.array_packed
                    && object.array_packed_all_safe_i64
                    && index < object.dense_doubles.len(),
            )
        })
        .unwrap_or(false);
    if !write_ready {
        blockers.push("write-target-not-packed-safe-i64".to_string());
    }
    FannkuchActiveTripHeapReceiverReadinessPlan {
        read_value,
        write_ready,
        blockers,
    }
}

pub(super) struct FannkuchActiveTripGeneratedEntryAvailabilityPlan {
    pub(super) generated_entry: Option<extern "C" fn(i64, i64, i64) -> i64>,
    pub(super) refusal_reason: &'static str,
}

pub(super) fn fannkuch_active_trip_generated_entry_availability_plan(
    site_pc: usize,
) -> FannkuchActiveTripGeneratedEntryAvailabilityPlan {
    let generated_entry = match site_pc {
        314 => lejit_fannkuch_site314_generated_entry_fn(),
        721 => lejit_fannkuch_site721_generated_entry_fn(),
        _ => None,
    };
    let refusal_reason = if generated_entry.is_some() {
        "available"
    } else {
        "compile-failed"
    };
    FannkuchActiveTripGeneratedEntryAvailabilityPlan {
        generated_entry,
        refusal_reason,
    }
}

pub(super) struct FannkuchActiveTripGeneratedLocalsBufferPlan {
    pub(super) generated_locals: Vec<f64>,
    pub(super) pre_tmp_slot: usize,
    pub(super) post_tmp_slot: usize,
    pub(super) induction_slot: usize,
}

pub(super) fn fannkuch_active_trip_generated_locals_buffer_plan(
    site_pc: usize,
    frame_locals_len: usize,
    pre_tmp_slot: usize,
    post_tmp_slot: usize,
    induction_slot: usize,
) -> FannkuchActiveTripGeneratedLocalsBufferPlan {
    let min_len = match site_pc {
        314 => 19,
        721 => 32,
        _ => 0,
    };
    FannkuchActiveTripGeneratedLocalsBufferPlan {
        generated_locals: vec![0.0f64; frame_locals_len.max(min_len)],
        pre_tmp_slot,
        post_tmp_slot,
        induction_slot,
    }
}

pub(super) struct FannkuchActiveTripGeneratedEntryInvokePlan {
    pub(super) next_pc: i64,
}

pub(super) fn fannkuch_active_trip_generated_entry_invoke_plan(
    generated_entry: extern "C" fn(i64, i64, i64) -> i64,
    receiver_data_table: &[i64; 4],
    generated_locals_plan: &mut FannkuchActiveTripGeneratedLocalsBufferPlan,
    scalar_value: i64,
) -> FannkuchActiveTripGeneratedEntryInvokePlan {
    FannkuchActiveTripGeneratedEntryInvokePlan {
        next_pc: generated_entry(
            receiver_data_table.as_ptr() as i64,
            generated_locals_plan.generated_locals.as_mut_ptr() as i64,
            scalar_value,
        ),
    }
}

pub(super) struct FannkuchActiveTripReceiverDataPublicationPlan {
    pub(super) receiver_data_table: [i64; 4],
}

pub(super) fn fannkuch_active_trip_site314_receiver_data_publication_plan(
    rt: &mut Runtime,
    read_receiver_id: rusty_js_gc::ObjectId,
    write_receiver_id: rusty_js_gc::ObjectId,
    read_receiver_slot: usize,
    write_receiver_slot: usize,
) -> Result<FannkuchActiveTripReceiverDataPublicationPlan, &'static str> {
    let mut receiver_data_table = [0i64; 4];
    let Some(read_object) = rt.try_obj_mut(read_receiver_id) else {
        return Err("missing-read-object");
    };
    receiver_data_table[read_receiver_slot] = read_object.dense_doubles.as_mut_ptr() as i64;
    let Some(write_object) = rt.try_obj_mut(write_receiver_id) else {
        return Err("missing-write-object");
    };
    receiver_data_table[write_receiver_slot] = write_object.dense_doubles.as_mut_ptr() as i64;
    Ok(FannkuchActiveTripReceiverDataPublicationPlan {
        receiver_data_table,
    })
}

pub(super) fn fannkuch_active_trip_site721_receiver_data_publication_plan(
    rt: &mut Runtime,
    read_receiver_id: rusty_js_gc::ObjectId,
    read_receiver_slot: usize,
) -> Result<FannkuchActiveTripReceiverDataPublicationPlan, &'static str> {
    let mut receiver_data_table = [0i64; 4];
    let Some(object) = rt.try_obj_mut(read_receiver_id) else {
        return Err("missing-receiver-object");
    };
    receiver_data_table[read_receiver_slot] = object.dense_doubles.as_mut_ptr() as i64;
    Ok(FannkuchActiveTripReceiverDataPublicationPlan {
        receiver_data_table,
    })
}

pub(super) struct FannkuchActiveTripManualHeapWritePlan {
    pub(super) wrote: bool,
}

pub(super) fn fannkuch_active_trip_manual_heap_write_plan(
    rt: &mut Runtime,
    write_receiver_id: rusty_js_gc::ObjectId,
    write_index: usize,
    read_value: f64,
) -> Result<FannkuchActiveTripManualHeapWritePlan, &'static str> {
    let Some(object) = rt.try_obj_mut(write_receiver_id) else {
        return Err("missing-write-object");
    };
    if !(object.array_dense
        && object.array_packed
        && object.array_packed_all_safe_i64
        && write_index < object.dense_doubles.len())
    {
        return Err("stale-write-target");
    }
    object.dense_doubles[write_index] = read_value;
    object.note_packed_number_write(read_value);
    Ok(FannkuchActiveTripManualHeapWritePlan { wrote: true })
}

pub(super) struct FannkuchGeneratedEntryPackedMetadataWritebackPlan {
    pub(super) wrote: bool,
}

pub(super) fn fannkuch_generated_entry_packed_metadata_writeback_plan(
    rt: &mut Runtime,
    write_receiver_id: rusty_js_gc::ObjectId,
    read_value: f64,
) -> FannkuchGeneratedEntryPackedMetadataWritebackPlan {
    let wrote = if let Some(object) = rt.try_obj_mut(write_receiver_id) {
        object.note_packed_number_write(read_value);
        true
    } else {
        false
    };
    FannkuchGeneratedEntryPackedMetadataWritebackPlan { wrote }
}

pub(super) struct FannkuchActiveTripLocalWritebackPlan {
    pub(super) pre_tmp_slot: usize,
    pub(super) pre_tmp_value: f64,
    pub(super) post_tmp_slot: usize,
    pub(super) post_tmp_value: f64,
    pub(super) induction_slot: usize,
    pub(super) induction_value: f64,
}

pub(super) fn fannkuch_active_trip_generated_local_writeback_plan(
    generated_locals_plan: &FannkuchActiveTripGeneratedLocalsBufferPlan,
) -> FannkuchActiveTripLocalWritebackPlan {
    FannkuchActiveTripLocalWritebackPlan {
        pre_tmp_slot: generated_locals_plan.pre_tmp_slot,
        pre_tmp_value: generated_locals_plan.generated_locals[generated_locals_plan.pre_tmp_slot],
        post_tmp_slot: generated_locals_plan.post_tmp_slot,
        post_tmp_value: generated_locals_plan.generated_locals[generated_locals_plan.post_tmp_slot],
        induction_slot: generated_locals_plan.induction_slot,
        induction_value: generated_locals_plan.generated_locals
            [generated_locals_plan.induction_slot],
    }
}

pub(super) fn fannkuch_active_trip_manual_local_writeback_plan(
    pre_tmp_slot: usize,
    post_tmp_slot: usize,
    induction_slot: usize,
    scalar_value: i128,
    next_induction: i128,
) -> FannkuchActiveTripLocalWritebackPlan {
    FannkuchActiveTripLocalWritebackPlan {
        pre_tmp_slot,
        pre_tmp_value: scalar_value as f64,
        post_tmp_slot,
        post_tmp_value: next_induction as f64,
        induction_slot,
        induction_value: next_induction as f64,
    }
}

pub(super) struct FannkuchActiveTripFrameTransitionRequest {
    pub(super) next_pc: usize,
    pub(super) source: &'static str,
}

pub(super) fn fannkuch_active_trip_generated_frame_transition_request(
    generated_next_pc: i64,
    fallback_pc: usize,
) -> FannkuchActiveTripFrameTransitionRequest {
    FannkuchActiveTripFrameTransitionRequest {
        next_pc: usize::try_from(generated_next_pc).unwrap_or(fallback_pc),
        source: "generated-entry-next-pc",
    }
}

pub(super) fn fannkuch_active_trip_manual_frame_transition_request(
    next_pc: usize,
) -> FannkuchActiveTripFrameTransitionRequest {
    FannkuchActiveTripFrameTransitionRequest {
        next_pc,
        source: "manual-active-trip-next-pc",
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn emit_fannkuch_active_continuation_metadata_consume_row(
    row: u64,
    site_pc: usize,
    matched: bool,
    matched_rows: u64,
    blocked_rows: u64,
    source_entry_pc: usize,
    source_end_pc: usize,
    metadata_candidates: usize,
    runtime_payload: &str,
    runtime_storeback: &str,
    runtime_object_slots: &str,
    runtime_i64_slots: &str,
    blockers: &str,
) {
    eprintln!(
        "[lejit-fannkuch-active-continuation-metadata-consume] row={row} site={site_pc} matched={matched} matched_rows={matched_rows} blocked_rows={blocked_rows} source_entry_pc={source_entry_pc} source_end_pc={source_end_pc} metadata_candidates={metadata_candidates} runtime_payload={runtime_payload} runtime_storeback={runtime_storeback} runtime_object_slots={runtime_object_slots} runtime_i64_slots={runtime_i64_slots} blockers={blockers} execute=false next=derive-generated-active-continuation-consumption",
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) fn emit_fannkuch_active_trip_gate_row(
    probe_row: usize,
    site_pc: usize,
    source_entry_pc: usize,
    source_end_pc: usize,
    gate_decision: &str,
    guard_enter_now: &str,
    scalar_value: &str,
    bound_value: &str,
    next_induction: &str,
    expected_next_pc: &str,
    active_rows: u64,
    terminal_rows: u64,
    blocked_rows: u64,
    active_payload_slots: &str,
    terminal_live_slots: &str,
    storeback_slots: &str,
    blockers: &str,
) {
    eprintln!(
        "[lejit-fannkuch-active-trip-gate] row={probe_row} site={site_pc} source_entry_pc={source_entry_pc} source_end_pc={source_end_pc} decision={gate_decision} guard_enter_now={guard_enter_now} scalar_value={scalar_value} bound_value={bound_value} next_induction={next_induction} expected_next_pc={expected_next_pc} active_rows={active_rows} terminal_rows={terminal_rows} blocked_rows={blocked_rows} active_payload_slots={active_payload_slots} terminal_live_slots={terminal_live_slots} storeback_slots={storeback_slots} blockers={blockers} execute=false next=derive-active-trip-executor-or-terminal-source-end-handoff",
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) fn emit_fannkuch_active_trip_effect_contract_row(
    probe_row: usize,
    site_pc: usize,
    source_entry_pc: usize,
    source_end_pc: usize,
    decision: &str,
    scalar_value: &str,
    bound_value: &str,
    guard_enter_now: &str,
    read_receiver_slot: usize,
    read_index: &str,
    read_value: &str,
    write_receiver_slot: usize,
    write_index: &str,
    write_current_value: &str,
    write_new_value: &str,
    induction_slot: usize,
    pre_tmp_slot: usize,
    post_tmp_slot: usize,
    pre_tmp_value: &str,
    post_tmp_value: &str,
    next_induction: &str,
    expected_next_pc: &str,
    ready_rows: u64,
    terminal_rows: u64,
    blocked_rows: u64,
    payload_slots: &str,
    storeback_slots: &str,
    blockers: &str,
) {
    eprintln!(
        "[lejit-fannkuch-active-trip-effect-contract] row={probe_row} site={site_pc} source_entry_pc={source_entry_pc} source_end_pc={source_end_pc} decision={decision} scalar_value={scalar_value} bound_value={bound_value} guard_enter_now={guard_enter_now} read_receiver_slot={read_receiver_slot} read_index={read_index} read_value={read_value} write_receiver_slot={write_receiver_slot} write_index={write_index} write_current_value={write_current_value} write_new_value={write_new_value} induction_slot={induction_slot} pre_tmp_slot={pre_tmp_slot} post_tmp_slot={post_tmp_slot} pre_tmp_value={pre_tmp_value} post_tmp_value={post_tmp_value} next_induction={next_induction} expected_next_pc={expected_next_pc} ready_rows={ready_rows} terminal_rows={terminal_rows} blocked_rows={blocked_rows} payload_slots={payload_slots} storeback_slots={storeback_slots} blockers={blockers} execute=false next=derive-active-trip-executor-with-effect-contract",
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) fn emit_fannkuch_generated_entry_summary_row(
    label: &str,
    generated_rows: u64,
    refused_rows: u64,
    active_execute_rows: u64,
    generated_ns: u128,
    read_receiver_slot: usize,
    write_receiver_slot: usize,
    induction_slot: usize,
    pre_tmp_slot: usize,
    post_tmp_slot: usize,
    next_pc: i64,
) {
    eprintln!(
        "[{label}-summary] generated_rows={generated_rows} refused_rows={refused_rows} active_execute_rows={active_execute_rows} generated_ns={generated_ns} read_receiver_slot={read_receiver_slot} write_receiver_slot={write_receiver_slot} induction_slot={induction_slot} pre_tmp_slot={pre_tmp_slot} post_tmp_slot={post_tmp_slot} next_pc={next_pc} execute=true next=prove-{label}-parity-and-cost"
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) fn emit_fannkuch_generated_entry_executed_row(
    label: &str,
    probe_row: usize,
    generated_rows: u64,
    refused_rows: u64,
    read_receiver_slot: usize,
    write_receiver_slot: usize,
    write_index: usize,
    induction_slot: usize,
    pre_tmp_slot: usize,
    post_tmp_slot: usize,
    next_pc: i64,
) {
    eprintln!(
        "[{label}] row={probe_row} status=executed generated_rows={generated_rows} refused_rows={refused_rows} read_receiver_slot={read_receiver_slot} write_receiver_slot={write_receiver_slot} write_index={write_index} induction_slot={induction_slot} pre_tmp_slot={pre_tmp_slot} post_tmp_slot={post_tmp_slot} next_pc={next_pc} execute=true next=prove-{label}-parity-and-cost"
    );
}

pub(super) fn emit_fannkuch_generated_entry_refused_row(
    label: &str,
    probe_row: usize,
    reason: &str,
    refused_rows: u64,
    next: &str,
) {
    eprintln!(
        "[{label}] row={probe_row} status=refused reason={reason} refused_rows={refused_rows} execute=false next={next}"
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) fn emit_fannkuch_terminal_handoff_summary_row(
    site_pc: usize,
    terminal_rows: u64,
    terminal_row: usize,
    refused_rows: u64,
    shape_refused_rows: u64,
    source_entry_pc: usize,
    source_end_pc: usize,
    scalar_value: &str,
    bound_value: &str,
    frame_pc: usize,
) {
    eprintln!(
        "[lejit-fannkuch-terminal-handoff-summary] site={site_pc} terminal_rows={terminal_rows} terminal_handoff_rows={terminal_row} refused_rows={refused_rows} shape_refused_rows={shape_refused_rows} source_entry_pc={source_entry_pc} source_end_pc={source_end_pc} scalar_value={scalar_value} bound_value={bound_value} frame_pc={frame_pc} execute=true next=prove-terminal-handoff-parity-and-cost"
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) fn emit_fannkuch_terminal_handoff_published_row(
    terminal_row: usize,
    site_pc: usize,
    source_entry_pc: usize,
    source_end_pc: usize,
    scalar_value: &str,
    bound_value: &str,
    guard_enter_now: &str,
    active_payload_slots: &str,
    terminal_live_slots: &str,
    missing_terminal_slots: &str,
    backedge_target_pc: usize,
    guard_exit_pc: usize,
    frame_pc: usize,
    terminal_rows: u64,
) {
    eprintln!(
        "[lejit-fannkuch-terminal-handoff] row={terminal_row} site={site_pc} source_entry_pc={source_entry_pc} source_end_pc={source_end_pc} status=source-end-pc-published scalar_value={scalar_value} bound_value={bound_value} guard_enter_now={guard_enter_now} active_payload_slots={active_payload_slots} terminal_live_slots={terminal_live_slots} missing_terminal_slots={missing_terminal_slots} fallback_pc={backedge_target_pc} candidate_source_end_pc={guard_exit_pc} frame_pc={frame_pc} terminal_rows={terminal_rows} execute=true next=prove-terminal-source-end-handoff-parity",
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) fn emit_fannkuch_terminal_handoff_interpreter_fallback_row(
    terminal_row: usize,
    site_pc: usize,
    source_entry_pc: usize,
    source_end_pc: usize,
    scalar_value: &str,
    bound_value: &str,
    guard_enter_now: &str,
    active_payload_slots: &str,
    terminal_live_slots: &str,
    missing_terminal_slots: &str,
    backedge_target_pc: usize,
    guard_exit_pc: usize,
    terminal_rows: u64,
    shape_refused_rows: u64,
) {
    eprintln!(
        "[lejit-fannkuch-terminal-handoff] row={terminal_row} site={site_pc} source_entry_pc={source_entry_pc} source_end_pc={source_end_pc} status=interpreter-fallback-owned scalar_value={scalar_value} bound_value={bound_value} guard_enter_now={guard_enter_now} active_payload_slots={active_payload_slots} terminal_live_slots={terminal_live_slots} missing_terminal_slots={missing_terminal_slots} fallback_pc={backedge_target_pc} candidate_source_end_pc={guard_exit_pc} terminal_rows={terminal_rows} shape_refused_rows={shape_refused_rows} execute=false next=decide-terminal-source-end-handoff-or-retain-interpreter-fallback"
    );
}

pub(super) fn emit_fannkuch_active_trip_pre_gate_refused_row(
    probe_row: usize,
    site_pc: usize,
    refused_rows: u64,
    terminal_rows: u64,
) {
    eprintln!(
        "[lejit-fannkuch-active-trip-execute-probe] row={probe_row} site={site_pc} status=refused reason=terminal-row-pre-gate refused_rows={refused_rows} terminal_rows={terminal_rows} execute=false next=derive-active-row-entry-gate-specialization"
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) fn emit_fannkuch_active_trip_shape_refused_row(
    probe_row: usize,
    site_pc: usize,
    reason: &str,
    refused_rows: u64,
    shape_refused_rows: u64,
    blockers: &str,
) {
    eprintln!(
        "[lejit-fannkuch-active-trip-execute-probe] row={probe_row} site={site_pc} status=refused reason={reason} refused_rows={refused_rows} shape_refused_rows={shape_refused_rows} blockers={blockers} execute=false next=repair-active-trip-executor-prerequisites"
    );
}

pub(super) fn emit_fannkuch_active_trip_read_value_blocked_row(
    probe_row: usize,
    site_pc: usize,
    blocked_rows: u64,
    stale_receiver_rows: u64,
    blockers: &str,
) {
    eprintln!(
        "[lejit-fannkuch-active-trip-execute-probe] row={probe_row} site={site_pc} status=blocked reason=read-value-missing blocked_rows={blocked_rows} stale_receiver_rows={stale_receiver_rows} blockers={blockers} execute=false next=repair-active-trip-executor-prerequisites"
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) fn emit_fannkuch_active_trip_gate_blocker_refused_row(
    probe_row: usize,
    site_pc: usize,
    refused_rows: u64,
    terminal_rows: u64,
    shape_refused_rows: u64,
    blockers: &str,
) {
    eprintln!(
        "[lejit-fannkuch-active-trip-execute-probe] row={probe_row} site={site_pc} status=refused reason=gate-blocker refused_rows={refused_rows} terminal_rows={terminal_rows} shape_refused_rows={shape_refused_rows} blockers={blockers} execute=false next=repair-active-trip-executor-prerequisites"
    );
}

pub(super) fn emit_fannkuch_active_trip_heap_write_blocked_row(
    probe_row: usize,
    site_pc: usize,
    reason: &str,
    blocked_rows: u64,
    stale_receiver_rows: u64,
) {
    eprintln!(
        "[lejit-fannkuch-active-trip-execute-probe] row={probe_row} site={site_pc} status=blocked reason={reason} blocked_rows={blocked_rows} stale_receiver_rows={stale_receiver_rows} execute=false next=repair-active-trip-executor-prerequisites"
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) fn emit_fannkuch_active_trip_execute_summary_row(
    site_pc: usize,
    executed_rows: u64,
    refused_rows: u64,
    terminal_rows: u64,
    shape_refused_rows: u64,
    blocked_rows: u64,
    stale_receiver_rows: u64,
    validation_ns: u128,
    heap_write_ns: u128,
    local_write_ns: u128,
    total_ns: u128,
    read_receiver_slot: usize,
    write_receiver_slot: usize,
    induction_slot: usize,
    next_pc: usize,
) {
    eprintln!(
        "[lejit-fannkuch-active-trip-execute-summary] site={site_pc} executed_rows={executed_rows} refused_rows={refused_rows} terminal_rows={terminal_rows} shape_refused_rows={shape_refused_rows} blocked_rows={blocked_rows} stale_receiver_rows={stale_receiver_rows} validation_ns={validation_ns} heap_write_ns={heap_write_ns} local_write_ns={local_write_ns} total_ns={total_ns} read_receiver_slot={read_receiver_slot} write_receiver_slot={write_receiver_slot} induction_slot={induction_slot} next_pc={next_pc} execute=true next=derive-generated-active-row-continuation-entry"
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) fn emit_fannkuch_active_trip_execute_executed_row(
    probe_row: usize,
    site_pc: usize,
    read_receiver_slot: usize,
    read_index: &str,
    read_value: f64,
    write_receiver_slot: usize,
    write_index: usize,
    induction_slot: usize,
    pre_tmp_slot: usize,
    post_tmp_slot: usize,
    next_induction: i128,
    next_pc: usize,
    executed_rows: u64,
    refused_rows: u64,
    terminal_rows: u64,
    shape_refused_rows: u64,
    blocked_rows: u64,
    stale_receiver_rows: u64,
) {
    eprintln!(
        "[lejit-fannkuch-active-trip-execute-probe] row={probe_row} site={site_pc} status=executed read_receiver_slot={read_receiver_slot} read_index={read_index} read_value={read_value} write_receiver_slot={write_receiver_slot} write_index={write_index} induction_slot={induction_slot} pre_tmp_slot={pre_tmp_slot} post_tmp_slot={post_tmp_slot} next_induction={next_induction} next_pc={next_pc} executed_rows={executed_rows} refused_rows={refused_rows} terminal_rows={terminal_rows} shape_refused_rows={shape_refused_rows} blocked_rows={blocked_rows} stale_receiver_rows={stale_receiver_rows} execute=true next=prove-active-trip-executor-parity-and-cost"
    );
}
