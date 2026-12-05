use super::lejit_env::buffer_alloc_zeroed_fast_enabled;
use super::lejit_telemetry::record_buffer_static_call_direct;
use super::lejit_value_domain::{
    decode_string_ptr, extract_boxed_tag, is_boxed_value, osr_string_operand_to_rc,
    osr_string_operand_to_rc_preserve_owned, osr_string_operand_to_string,
    with_current_osr_owned_string_results, CALL_DIRECT4_LANE_NUMBER, VD_TAG_STRING,
};
use super::path_helpers::posix_parse_name_for_host_bridge;
use super::{
    canonicalize_collection_key, cruft_env_var_os, current_runtime_for_jit_helper, map_storage_key,
    record_synthetic_deopt, set_lejit_side_effect_call_value, to_string, ArrayBufferRecord,
    Runtime, RuntimeError, TypedArrayViewRecord,
};
use crate::value::{InternalKind, JsString, Object, Value};
use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::Instant;

static MAP_STRING_KEY_INCREMENT_HELPER_CALLS: AtomicU64 = AtomicU64::new(0);
static MAP_STRING_KEY_INCREMENT_HELPER_NS: AtomicU64 = AtomicU64::new(0);
static MAP_SUBSTR_KEY_INCREMENT_HELPER_CALLS: AtomicU64 = AtomicU64::new(0);
static MAP_SUBSTR_KEY_INCREMENT_HELPER_NS: AtomicU64 = AtomicU64::new(0);
static MAP_SUBSTR_KEY_INCREMENT_VALIDATE_NS: AtomicU64 = AtomicU64::new(0);
static MAP_SUBSTR_KEY_INCREMENT_SOURCE_NS: AtomicU64 = AtomicU64::new(0);
static MAP_SUBSTR_KEY_INCREMENT_RANGE_NS: AtomicU64 = AtomicU64::new(0);
static MAP_SUBSTR_KEY_INCREMENT_STORAGE_NS: AtomicU64 = AtomicU64::new(0);
static MAP_SUBSTR_KEY_INCREMENT_UPDATE_NS: AtomicU64 = AtomicU64::new(0);
static MAP_SUBSTR_KEY_INCREMENT_BATCH_TRACE_CALLS: AtomicU64 = AtomicU64::new(0);
static MAP_SUBSTR_KEY_INCREMENT_BATCH_NS: AtomicU64 = AtomicU64::new(0);
static MAP_SUBSTR_KEY_INCREMENT_BATCH_COMPLETED: AtomicU64 = AtomicU64::new(0);
static MAP_STORAGE_SLICE_KEY_INCREMENT_HELPER_CALLS: AtomicU64 = AtomicU64::new(0);
static MAP_STORAGE_SLICE_KEY_INCREMENT_HELPER_NS: AtomicU64 = AtomicU64::new(0);
static MAP_STORAGE_SLICE_KEY_INCREMENT_VALIDATE_NS: AtomicU64 = AtomicU64::new(0);
static MAP_STORAGE_SLICE_KEY_INCREMENT_SOURCE_NS: AtomicU64 = AtomicU64::new(0);
static MAP_STORAGE_SLICE_KEY_INCREMENT_RANGE_NS: AtomicU64 = AtomicU64::new(0);
static MAP_STORAGE_SLICE_KEY_INCREMENT_STORAGE_NS: AtomicU64 = AtomicU64::new(0);
static MAP_STORAGE_SLICE_KEY_INCREMENT_UPDATE_NS: AtomicU64 = AtomicU64::new(0);
static HOST_METHOD2_STRING_CALLS: AtomicU64 = AtomicU64::new(0);
static HOST_METHOD2_STRING_NS: AtomicU64 = AtomicU64::new(0);
static HOST_METHOD1_STRING_RESULT_TRACE_CALLS: AtomicU64 = AtomicU64::new(0);
static HOST_HELPER_ARG_OBJECT_PAYLOAD_REFUSALS: AtomicU64 = AtomicU64::new(0);

thread_local! {
    static MAP_SUBSTR_LAST_STORAGE: Cell<Option<(u32, u32)>> = const { Cell::new(None) };
}

fn map_substr_storage_for_receiver(
    rt: &mut Runtime,
    receiver_id: rusty_js_gc::ObjectId,
) -> Option<rusty_js_gc::ObjectId> {
    if let Some(storage) = MAP_SUBSTR_LAST_STORAGE.with(|cache| {
        cache
            .get()
            .and_then(|(receiver, storage)| (receiver == receiver_id.0).then_some(storage))
    }) {
        return Some(rusty_js_gc::ObjectId(storage));
    }
    let storage = rt.get_engine_sentinel_object(receiver_id, "__map_data")?;
    MAP_SUBSTR_LAST_STORAGE.with(|cache| cache.set(Some((receiver_id.0, storage.0))));
    Some(storage)
}

pub(super) extern "C" fn runtime_host_map_storage_identity(receiver_payload: i64) -> i64 {
    let Some(rt) = current_runtime_for_jit_helper("runtime_host_map_storage_identity") else {
        record_synthetic_deopt(0);
        return -1;
    };
    let receiver_id = rusty_js_gc::ObjectId(receiver_payload as u32);
    match map_substr_storage_for_receiver(rt, receiver_id) {
        Some(storage) => i64::from(storage.0),
        None => {
            record_synthetic_deopt(0);
            -1
        }
    }
}

fn map_string_key_increment_helper_timing_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| cruft_env_var_os("CRUFT_LEJIT_MAP_INCREMENT_HELPER_TIMING").is_some())
}

fn host_method1_string_result_trace_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED
        .get_or_init(|| cruft_env_var_os("CRUFT_LEJIT_HOST_METHOD1_STRING_RESULT_TRACE").is_some())
}

fn host_helper_arg_object_payload_classifier_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var_os("CRUFT_LEJIT_HOST_HELPER_ARG_OBJECT_PAYLOAD_CLASSIFIER").is_some()
    })
}

fn map_host_native_payload_trace_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| cruft_env_var_os("CRUFT_LEJIT_MAP_HOST_NATIVE_PAYLOAD_TRACE").is_some())
}

fn runtime_payload_method2_value_probe_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var_os("CRUFT_LEJIT_RUNTIME_PAYLOAD_METHOD2_VALUE_PAYLOAD_PROBE").is_some()
    })
}

fn runtime_payload_substr_owned_string_result_witness_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var_os("CRUFT_LEJIT_RUNTIME_PAYLOAD_SUBSTR_OWNED_STRING_RESULT_WITNESS").is_some()
    })
}

fn osr_owned_string_trace_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| cruft_env_var_os("CRUFT_OSR_OWNED_STRING_TRACE").is_some())
}

fn trace_host_method1_string_result(
    receiver_payload: i64,
    prop_name_idx: i64,
    name: &str,
    outcome: &str,
    handle: Option<f64>,
) {
    if name != "stringify" || !host_method1_string_result_trace_enabled() {
        return;
    }
    let row = HOST_METHOD1_STRING_RESULT_TRACE_CALLS.fetch_add(1, Ordering::Relaxed) + 1;
    if row <= 8 {
        let handle_bits = handle.map(f64::to_bits);
        eprintln!(
            "[host-method1-string-result] row={row} name={name} receiver={receiver_payload} prop={prop_name_idx} outcome={outcome} handle_bits={handle_bits:?}"
        );
    }
}

fn map_string_key_increment_helper_timing_every() -> u64 {
    static EVERY: OnceLock<u64> = OnceLock::new();
    *EVERY.get_or_init(|| {
        cruft_env_var_os("CRUFT_LEJIT_MAP_INCREMENT_HELPER_TIMING_EVERY")
            .and_then(|v| v.to_str().and_then(|s| s.parse::<u64>().ok()))
            .filter(|n| *n > 0)
            .unwrap_or(100_000)
    })
}

fn record_map_string_key_increment_helper_timing(start: Instant) {
    let elapsed = start.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64;
    let calls = MAP_STRING_KEY_INCREMENT_HELPER_CALLS.fetch_add(1, Ordering::Relaxed) + 1;
    let total_ns =
        MAP_STRING_KEY_INCREMENT_HELPER_NS.fetch_add(elapsed, Ordering::Relaxed) + elapsed;
    let every = map_string_key_increment_helper_timing_every();
    if calls <= 8 || calls % every == 0 {
        eprintln!(
            "[lejit-map-increment-helper-timing] calls={} total_ns={} last_ns={} avg_ns={:.1}",
            calls,
            total_ns,
            elapsed,
            total_ns as f64 / calls as f64
        );
    }
}

fn map_substr_key_increment_helper_timing_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var_os("CRUFT_LEJIT_MAP_SUBSTR_KEY_INCREMENT_HELPER_TIMING").is_some()
    })
}

fn map_substr_key_increment_helper_timing_every() -> u64 {
    static EVERY: OnceLock<u64> = OnceLock::new();
    *EVERY.get_or_init(|| {
        cruft_env_var_os("CRUFT_LEJIT_MAP_SUBSTR_KEY_INCREMENT_HELPER_TIMING_EVERY")
            .and_then(|v| v.to_str().and_then(|s| s.parse::<u64>().ok()))
            .filter(|n| *n > 0)
            .unwrap_or(100_000)
    })
}

fn map_storage_slice_key_increment_helper_timing_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED
        .get_or_init(|| cruft_env_var_os("CRUFT_LEJIT_MAP_STORAGE_SLICE_HELPER_TIMING").is_some())
}

fn map_storage_slice_key_increment_helper_timing_every() -> u64 {
    static EVERY: OnceLock<u64> = OnceLock::new();
    *EVERY.get_or_init(|| {
        cruft_env_var_os("CRUFT_LEJIT_MAP_STORAGE_SLICE_HELPER_TIMING_EVERY")
            .and_then(|v| v.to_str().and_then(|s| s.parse::<u64>().ok()))
            .filter(|n| *n > 0)
            .unwrap_or(100_000)
    })
}

fn map_substr_key_increment_batch_trace_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var_os("CRUFT_LEJIT_KNUCLEOTIDE_COUNTFRAMES_BATCH_HELPER_TRACE").is_some()
    })
}

fn map_substr_key_increment_batch_trace_limit() -> u64 {
    static LIMIT: OnceLock<u64> = OnceLock::new();
    *LIMIT.get_or_init(|| {
        cruft_env_var_os("CRUFT_LEJIT_KNUCLEOTIDE_COUNTFRAMES_BATCH_HELPER_TRACE_LIMIT")
            .and_then(|v| v.to_str().and_then(|s| s.parse::<u64>().ok()))
            .filter(|n| *n > 0)
            .unwrap_or(8)
    })
}

fn map_substr_key_increment_batch_encoded_kmer_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var_os("CRUFT_LEJIT_KNUCLEOTIDE_COUNTFRAMES_ENCODED_KMER_STORAGE_WITNESS")
            .is_some()
    })
}

fn map_substr_key_increment_batch_encoded_kmer_producer_witness_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var_os("CRUFT_LEJIT_KNUCLEOTIDE_COUNTFRAMES_ENCODED_KMER_PRODUCER_WITNESS")
            .is_some()
    })
}

fn map_substr_key_increment_batch_producer_witness_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var_os("CRUFT_LEJIT_KNUCLEOTIDE_COUNTFRAMES_SUBSTR_BATCH_PRODUCER_WITNESS")
            .is_some()
    })
}

fn map_string_key_increment_producer_witness_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var_os("CRUFT_LEJIT_KNUCLEOTIDE_COUNTFRAMES_MAP_STRING_PRODUCER_WITNESS")
            .is_some()
    })
}

fn map_substr_key_increment_producer_witness_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var_os("CRUFT_LEJIT_KNUCLEOTIDE_COUNTFRAMES_MAP_SUBSTR_PRODUCER_WITNESS")
            .is_some()
    })
}

fn map_storage_slice_key_increment_producer_witness_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var_os("CRUFT_LEJIT_KNUCLEOTIDE_COUNTFRAMES_MAP_STORAGE_SLICE_PRODUCER_WITNESS")
            .is_some()
    })
}

fn encode_acgt_kmer(bytes: &[u8]) -> Option<usize> {
    let mut encoded = 0usize;
    for b in bytes {
        let lane = match *b {
            b'a' => 0usize,
            b'c' => 1usize,
            b'g' => 2usize,
            b't' => 3usize,
            _ => return None,
        };
        encoded = (encoded << 2) | lane;
    }
    Some(encoded)
}

fn decode_acgt_kmer(mut encoded: usize, k: usize) -> String {
    let mut bytes = vec![b'a'; k];
    for slot in bytes.iter_mut().rev() {
        *slot = match encoded & 0b11 {
            0 => b'a',
            1 => b'c',
            2 => b'g',
            _ => b't',
        };
        encoded >>= 2;
    }
    String::from_utf8(bytes).expect("acgt key is valid utf8")
}

fn map_storage_slice_key_increment_direct_storage_payload_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var_os("CRUFT_LEJIT_KNUCLEOTIDE_STORAGE_IDENTITY_HELPER_PAYLOAD_WITNESS")
            .or_else(|| {
                cruft_env_var_os("CRUFT_LEJIT_KNUCLEOTIDE_FRAME_CARRIER_EXECUTE_POLICY_WITNESS")
            })
            .is_some()
    })
}

fn record_map_substr_key_increment_batch_trace(
    start_n: f64,
    count_n: f64,
    bound_n: f64,
    completed: i64,
    status: &str,
) {
    if !map_substr_key_increment_batch_trace_enabled() {
        return;
    }
    let call = MAP_SUBSTR_KEY_INCREMENT_BATCH_TRACE_CALLS.fetch_add(1, Ordering::Relaxed) + 1;
    if completed > 0 {
        MAP_SUBSTR_KEY_INCREMENT_BATCH_COMPLETED.fetch_add(completed as u64, Ordering::Relaxed);
    }
    if call <= map_substr_key_increment_batch_trace_limit() {
        eprintln!(
            "[lejit-knucleotide-countframes-batch-helper] call={call} start={start_n} count={count_n} bound={bound_n} completed={completed} status={status}"
        );
    }
}

fn record_map_substr_key_increment_batch_timing(start: Instant, completed: i64, status: &str) {
    if !map_substr_key_increment_batch_trace_enabled() {
        return;
    }
    let elapsed = start.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64;
    let total_ns =
        MAP_SUBSTR_KEY_INCREMENT_BATCH_NS.fetch_add(elapsed, Ordering::Relaxed) + elapsed;
    let calls = MAP_SUBSTR_KEY_INCREMENT_BATCH_TRACE_CALLS.load(Ordering::Relaxed);
    let completed_total = MAP_SUBSTR_KEY_INCREMENT_BATCH_COMPLETED.load(Ordering::Relaxed);
    let every = map_substr_key_increment_batch_trace_limit();
    if calls <= 8 || calls % every == 0 {
        eprintln!(
            "[lejit-knucleotide-countframes-batch-helper-timing] calls={} completed_total={} total_ns={} last_ns={} avg_call_ns={:.1} avg_iteration_ns={:.1} completed_last={} status={}",
            calls,
            completed_total,
            total_ns,
            elapsed,
            if calls == 0 {
                0.0
            } else {
                total_ns as f64 / calls as f64
            },
            if completed_total == 0 {
                0.0
            } else {
                total_ns as f64 / completed_total as f64
            },
            completed,
            status
        );
    }
}

fn record_map_substr_key_increment_helper_timing(
    start: Instant,
    key_len: Option<usize>,
    status: &str,
    subphase: Option<MapSubstrKeyIncrementSubphaseTiming>,
) {
    let elapsed = start.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64;
    let calls = MAP_SUBSTR_KEY_INCREMENT_HELPER_CALLS.fetch_add(1, Ordering::Relaxed) + 1;
    let total_ns =
        MAP_SUBSTR_KEY_INCREMENT_HELPER_NS.fetch_add(elapsed, Ordering::Relaxed) + elapsed;
    if let Some(subphase) = subphase {
        MAP_SUBSTR_KEY_INCREMENT_VALIDATE_NS.fetch_add(subphase.validate_ns, Ordering::Relaxed);
        MAP_SUBSTR_KEY_INCREMENT_SOURCE_NS.fetch_add(subphase.source_ns, Ordering::Relaxed);
        MAP_SUBSTR_KEY_INCREMENT_RANGE_NS.fetch_add(subphase.range_ns, Ordering::Relaxed);
        MAP_SUBSTR_KEY_INCREMENT_STORAGE_NS.fetch_add(subphase.storage_ns, Ordering::Relaxed);
        MAP_SUBSTR_KEY_INCREMENT_UPDATE_NS.fetch_add(subphase.update_ns, Ordering::Relaxed);
    }
    let every = map_substr_key_increment_helper_timing_every();
    if calls <= 8 || calls % every == 0 {
        let validate_ns = MAP_SUBSTR_KEY_INCREMENT_VALIDATE_NS.load(Ordering::Relaxed);
        let source_ns = MAP_SUBSTR_KEY_INCREMENT_SOURCE_NS.load(Ordering::Relaxed);
        let range_ns = MAP_SUBSTR_KEY_INCREMENT_RANGE_NS.load(Ordering::Relaxed);
        let storage_ns = MAP_SUBSTR_KEY_INCREMENT_STORAGE_NS.load(Ordering::Relaxed);
        let update_ns = MAP_SUBSTR_KEY_INCREMENT_UPDATE_NS.load(Ordering::Relaxed);
        eprintln!(
            "[lejit-map-substr-key-increment-helper-timing] calls={} total_ns={} last_ns={} avg_ns={:.1} validate_ns={} source_ns={} range_ns={} storage_ns={} update_ns={} key_len={} status={}",
            calls,
            total_ns,
            elapsed,
            total_ns as f64 / calls as f64,
            validate_ns,
            source_ns,
            range_ns,
            storage_ns,
            update_ns,
            key_len
                .map(|len| len.to_string())
                .unwrap_or_else(|| "-".to_string()),
            status
        );
    }
}

fn record_map_storage_slice_key_increment_helper_timing(
    start: Instant,
    key_len: Option<usize>,
    status: &str,
    subphase: MapStorageSliceKeyIncrementSubphaseTiming,
) {
    let elapsed = start.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64;
    let calls = MAP_STORAGE_SLICE_KEY_INCREMENT_HELPER_CALLS.fetch_add(1, Ordering::Relaxed) + 1;
    let total_ns =
        MAP_STORAGE_SLICE_KEY_INCREMENT_HELPER_NS.fetch_add(elapsed, Ordering::Relaxed) + elapsed;
    MAP_STORAGE_SLICE_KEY_INCREMENT_VALIDATE_NS.fetch_add(subphase.validate_ns, Ordering::Relaxed);
    MAP_STORAGE_SLICE_KEY_INCREMENT_SOURCE_NS.fetch_add(subphase.source_ns, Ordering::Relaxed);
    MAP_STORAGE_SLICE_KEY_INCREMENT_RANGE_NS.fetch_add(subphase.range_ns, Ordering::Relaxed);
    MAP_STORAGE_SLICE_KEY_INCREMENT_STORAGE_NS.fetch_add(subphase.storage_ns, Ordering::Relaxed);
    MAP_STORAGE_SLICE_KEY_INCREMENT_UPDATE_NS.fetch_add(subphase.update_ns, Ordering::Relaxed);
    let every = map_storage_slice_key_increment_helper_timing_every();
    if calls <= 8 || calls % every == 0 {
        let validate_ns = MAP_STORAGE_SLICE_KEY_INCREMENT_VALIDATE_NS.load(Ordering::Relaxed);
        let source_ns = MAP_STORAGE_SLICE_KEY_INCREMENT_SOURCE_NS.load(Ordering::Relaxed);
        let range_ns = MAP_STORAGE_SLICE_KEY_INCREMENT_RANGE_NS.load(Ordering::Relaxed);
        let storage_ns = MAP_STORAGE_SLICE_KEY_INCREMENT_STORAGE_NS.load(Ordering::Relaxed);
        let update_ns = MAP_STORAGE_SLICE_KEY_INCREMENT_UPDATE_NS.load(Ordering::Relaxed);
        eprintln!(
            "[lejit-map-storage-slice-helper-timing] calls={} total_ns={} last_ns={} avg_ns={:.1} validate_ns={} source_ns={} range_ns={} storage_ns={} update_ns={} key_len={} status={}",
            calls,
            total_ns,
            elapsed,
            total_ns as f64 / calls as f64,
            validate_ns,
            source_ns,
            range_ns,
            storage_ns,
            update_ns,
            key_len
                .map(|len| len.to_string())
                .unwrap_or_else(|| "-".to_string()),
            status
        );
    }
}

#[derive(Clone, Copy, Default)]
struct MapSubstrKeyIncrementSubphaseTiming {
    validate_ns: u64,
    source_ns: u64,
    range_ns: u64,
    storage_ns: u64,
    update_ns: u64,
}

#[derive(Clone, Copy, Default)]
struct MapStorageSliceKeyIncrementSubphaseTiming {
    validate_ns: u64,
    source_ns: u64,
    range_ns: u64,
    storage_ns: u64,
    update_ns: u64,
}

enum MapSubstrSourceView<'a> {
    Borrowed(&'a JsString),
    Owned(Rc<JsString>),
}

impl<'a> MapSubstrSourceView<'a> {
    fn ascii_bytes_if_known(&self) -> Option<&[u8]> {
        match self {
            MapSubstrSourceView::Borrowed(s) => s.ascii_bytes_if_known(),
            MapSubstrSourceView::Owned(s) => s.ascii_bytes_if_known(),
        }
    }

    fn as_str(&self) -> &str {
        match self {
            MapSubstrSourceView::Borrowed(s) => s.as_str(),
            MapSubstrSourceView::Owned(s) => s.as_str(),
        }
    }
}

fn map_substr_source_view_from_payload<'a>(string_payload: i64) -> Option<MapSubstrSourceView<'a>> {
    let lane = f64::from_bits(string_payload as u64);
    if is_boxed_value(lane) && u64::from(extract_boxed_tag(lane)) == VD_TAG_STRING {

        let ptr = unsafe { decode_string_ptr(lane) };
        return (!ptr.is_null()).then(|| MapSubstrSourceView::Borrowed(unsafe { &*ptr }));
    }
    with_current_osr_owned_string_results(|owned| {
        osr_string_operand_to_rc_preserve_owned(lane, owned).map(MapSubstrSourceView::Owned)
    })
    .flatten()
}

fn elapsed_ns(start: Instant) -> u64 {
    start.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64
}

fn host_method2_string_timing_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| cruft_env_var_os("CRUFT_LEJIT_HOST_METHOD2_STRING_TIMING").is_some())
}

fn host_method2_string_timing_every() -> u64 {
    static EVERY: OnceLock<u64> = OnceLock::new();
    *EVERY.get_or_init(|| {
        cruft_env_var_os("CRUFT_LEJIT_HOST_METHOD2_STRING_TIMING_EVERY")
            .and_then(|v| v.to_str().and_then(|s| s.parse::<u64>().ok()))
            .filter(|n| *n > 0)
            .unwrap_or(100_000)
    })
}

fn record_host_method2_string_timing(
    start: Instant,
    name: Option<&str>,
    result_len: Option<usize>,
    ok: bool,
) {
    let elapsed = start.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64;
    let calls = HOST_METHOD2_STRING_CALLS.fetch_add(1, Ordering::Relaxed) + 1;
    let total_ns = HOST_METHOD2_STRING_NS.fetch_add(elapsed, Ordering::Relaxed) + elapsed;
    let every = host_method2_string_timing_every();
    if calls <= 8 || calls % every == 0 {
        eprintln!(
            "[lejit-host-method2-string-timing] calls={} total_ns={} last_ns={} avg_ns={:.1} name={} result_len={} ok={ok}",
            calls,
            total_ns,
            elapsed,
            total_ns as f64 / calls as f64,
            name.unwrap_or("<unknown>"),
            result_len
                .map(|len| len.to_string())
                .unwrap_or_else(|| "<none>".to_string()),
        );
    }
}

pub(super) fn entry_object_is_path_namespace(object: &crate::value::Object) -> bool {
    !matches!(
        object.internal_kind,
        InternalKind::Closure(_) | InternalKind::Function(_)
    ) && object.has_own_str("parse")
        && object.has_own_str("join")
        && object.has_own_str("normalize")
        && object.has_own_str("sep")
        && object.has_own_str("delimiter")
}

pub(super) fn entry_object_is_buffer_constructor(object: &crate::value::Object) -> bool {
    matches!(
        object.internal_kind,
        InternalKind::Closure(_) | InternalKind::Function(_)
    ) && object.has_own_str("alloc")
        && object.has_own_str("byteLength")
        && object.has_own_str("from")
        && object.has_own_str("concat")
        && object.has_own_str("isBuffer")
        && object.has_own_str("prototype")
}

pub(super) fn entry_object_is_array_buffer_constructor(object: &crate::value::Object) -> bool {
    matches!(
        &object.internal_kind,
        InternalKind::Function(f) if f.name == "ArrayBuffer" && f.is_constructor
    ) && object.has_own_str("prototype")
}

pub(super) fn entry_object_is_fast_buffer_constructor(object: &crate::value::Object) -> bool {
    matches!(
        &object.internal_kind,
        InternalKind::Function(f) if f.name == "FastBuffer" && f.is_constructor
    )
}

pub(super) fn entry_object_is_buffer_instance(object: &crate::value::Object) -> bool {
    object.is_buffer
}

pub(super) fn entry_object_is_string_decoder_constructor(object: &crate::value::Object) -> bool {
    matches!(
        &object.internal_kind,
        InternalKind::Function(f) if f.name == "StringDecoder" && f.is_constructor
    )
}

pub(super) fn entry_object_is_util_namespace(object: &crate::value::Object) -> bool {
    !matches!(
        object.internal_kind,
        InternalKind::Closure(_) | InternalKind::Function(_)
    ) && object.has_own_str("format")
        && object.has_own_str("inspect")
        && object.has_own_str("types")
        && object.has_own_str("promisify")
}

pub(super) fn entry_object_is_querystring_namespace(object: &crate::value::Object) -> bool {
    !matches!(
        object.internal_kind,
        InternalKind::Closure(_) | InternalKind::Function(_)
    ) && object.has_own_str("stringify")
        && object.has_own_str("parse")
        && object.has_own_str("escape")
        && object.has_own_str("unescape")
        && object.has_own_str("encode")
        && object.has_own_str("decode")
        && object.has_own_str("default")
}

pub(super) fn entry_object_is_crypto_namespace(object: &crate::value::Object) -> bool {
    !matches!(
        object.internal_kind,
        InternalKind::Closure(_) | InternalKind::Function(_)
    ) && object.has_own_str("createHash")
        && object.has_own_str("createHmac")
        && object.has_own_str("randomBytes")
        && object.has_own_str("randomUUID")
        && object.has_own_str("webcrypto")
}

fn runtime_host_arg_object_payload_value(rt: &Runtime, helper: &str, arg: f64) -> Option<Value> {
    let bits = arg.to_bits();
    let refusal = if bits == 0 {
        Some("zero")
    } else if bits > u32::MAX as u64 {
        Some("out-of-u32-range")
    } else if rt.heap.get(rusty_js_gc::ObjectId(bits as u32)).is_none() {
        Some("missing-heap-object")
    } else {
        None
    };
    if let Some(reason) = refusal {
        if host_helper_arg_object_payload_classifier_enabled() {
            let row = HOST_HELPER_ARG_OBJECT_PAYLOAD_REFUSALS.fetch_add(1, Ordering::Relaxed) + 1;
            if row <= 32 || row.is_power_of_two() {
                eprintln!(
                    "[lejit-host-helper-arg-object-payload-refusal] row={row} helper={helper} bits=0x{bits:016x} object_id={} reason={reason} active_generated_runtime={} active_generated_proto={} next=P-LEJIT-JSON-INSPECTOR-DENSE-OBJECT-GETINDEX-PAYLOAD-CONSUMPTION-2026-10-22",
                    bits as u32,
                    rusty_js_jit::get_current_runtime() != 0,
                    rusty_js_jit::get_current_proto() != 0,
                );
            }
        }
        return None;
    }
    let id = rusty_js_gc::ObjectId(bits as u32);
    let object = rt
        .heap
        .get(id)
        .expect("checked object payload before reification");
    if host_helper_arg_object_payload_classifier_enabled() {
        static ROWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        if row <= 256 || row.is_power_of_two() {
            eprintln!(
                "[lejit-host-helper-arg-object-payload-classifier] row={} helper={} bits=0x{:016x} object_id={} kind={:?} shape_slots={} dict_props={} active_generated_runtime={} active_generated_proto={} next=P-LEJIT-V8-WEBTOOLING-ACORN-GENERATED-CALL-ARG-OBJECT-PAYLOAD-REIFICATION-2026-09-14",
                row,
                helper,
                bits,
                id.0,
                object.internal_kind,
                object.shape_values.len(),
                object.properties.len(),
                rusty_js_jit::get_current_runtime() != 0,
                rusty_js_jit::get_current_proto() != 0,
            );
        }
    }
    Some(Value::Object(id))
}

fn runtime_host_arg_value_preserve_owned_string_or_object(
    rt: &Runtime,
    helper: &str,
    arg: f64,
) -> Value {
    with_current_osr_owned_string_results(|owned| {
        osr_string_operand_to_rc_preserve_owned(arg, owned).map(Value::String)
    })
    .flatten()
    .or_else(|| runtime_host_arg_object_payload_value(rt, helper, arg))
    .unwrap_or(Value::Number(arg))
}

fn runtime_host_arg_value_string_or_object(rt: &Runtime, helper: &str, arg: f64) -> Value {
    with_current_osr_owned_string_results(|owned| {
        osr_string_operand_to_string(arg, owned)
            .map(|s| Value::String(Rc::new(crate::value::JsString::from(s))))
    })
    .flatten()
    .or_else(|| runtime_host_arg_object_payload_value(rt, helper, arg))
    .unwrap_or(Value::Number(arg))
}

fn runtime_host_payload_value_preserve_owned_string_or_object(
    rt: &Runtime,
    helper: &str,
    arg: i64,
) -> Value {
    let as_f64 = f64::from_bits(arg as u64);
    with_current_osr_owned_string_results(|owned| {
        osr_string_operand_to_rc_preserve_owned(as_f64, owned).map(Value::String)
    })
    .flatten()
    .or_else(|| runtime_host_arg_object_payload_value(rt, helper, arg as f64))
    .unwrap_or(Value::Number(as_f64))
}

fn runtime_host_payload_value_string_or_object(rt: &Runtime, helper: &str, arg: i64) -> Value {
    let as_f64 = f64::from_bits(arg as u64);
    with_current_osr_owned_string_results(|owned| {
        osr_string_operand_to_string(as_f64, owned)
            .map(|s| Value::String(Rc::new(crate::value::JsString::from(s))))
    })
    .flatten()
    .or_else(|| runtime_host_arg_object_payload_value(rt, helper, arg as f64))
    .unwrap_or(Value::Number(arg as f64))
}

fn runtime_host_payload_value_detail(value: &Value) -> String {
    match value {
        Value::String(s) => format!("string_len{}", s.len()),
        Value::Number(n) => format!("number:{n}"),
        Value::Undefined => "undefined".to_string(),
        Value::Object(object_id) => format!("object:{}", object_id.0),
        _ => "other".to_string(),
    }
}

fn record_map_string_key_shape(kind: &'static str, key_len: usize) {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !*ENABLED.get_or_init(|| {
        std::env::var("CRUFT_MAP_STRING_KEY_SHAPE_COUNTERS")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    }) {
        return;
    }
    static STRING_KEYS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static SLICE_KEYS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static KEY_BYTES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static EVERY: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    let every = *EVERY.get_or_init(|| {
        std::env::var("CRUFT_MAP_STRING_KEY_SHAPE_COUNTERS_EVERY")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .filter(|v| *v > 0)
            .unwrap_or(100_000)
    });
    let string_keys = STRING_KEYS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    let slice_keys = if kind == "slice" {
        SLICE_KEYS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1
    } else {
        SLICE_KEYS.load(std::sync::atomic::Ordering::Relaxed)
    };
    let key_bytes =
        KEY_BYTES.fetch_add(key_len as u64, std::sync::atomic::Ordering::Relaxed) + key_len as u64;
    if string_keys <= 16 || string_keys % every == 0 {
        eprintln!(
            "[map-string-key-shape] string_keys={string_keys} slice_keys={slice_keys} key_bytes={key_bytes} last={kind} key_len={key_len}"
        );
    }
}

pub(super) fn entry_object_is_zlib_namespace(object: &crate::value::Object) -> bool {
    !matches!(
        object.internal_kind,
        InternalKind::Closure(_) | InternalKind::Function(_)
    ) && object.has_own_str("gzipSync")
        && object.has_own_str("gunzipSync")
        && object.has_own_str("deflateSync")
        && object.has_own_str("inflateSync")
        && object.has_own_str("constants")
}

pub(super) extern "C" fn runtime_host_method1_objret(
    receiver_payload: i64,
    prop_name_idx: i64,
    arg0: f64,
) -> i64 {
    let Some(rt) = current_runtime_for_jit_helper("runtime_host_method1_objret") else {
        record_synthetic_deopt(0);
        return 0;
    };
    let rt_ptr = rusty_js_jit::get_current_runtime();
    let proto_ptr = rusty_js_jit::get_current_proto();
    if proto_ptr == 0 {
        record_synthetic_deopt(prop_name_idx as u32);
        return 0;
    }
    let proto: &rusty_js_bytecode::compiler::FunctionProto =
        unsafe { &*(proto_ptr as *const rusty_js_bytecode::compiler::FunctionProto) };
    let Some(rusty_js_bytecode::constants::Constant::String(name)) =
        proto.constants.get(prop_name_idx as u16)
    else {
        record_synthetic_deopt(prop_name_idx as u32);
        return 0;
    };
    let primitive_string_receiver = with_current_osr_owned_string_results(|owned| {
        osr_string_operand_to_rc_preserve_owned(f64::from_bits(receiver_payload as u64), owned)
    })
    .flatten();
    let receiver_id = rusty_js_gc::ObjectId(receiver_payload as u32);
    if name == "alloc" {
        let method_ok = matches!(
            (rt.obj(receiver_id).get_own(name), rt.intrinsic_buffer_alloc_id),
            (Some(desc), Some(expected)) if matches!(desc.value, Value::Object(id) if id == expected)
        );
        if method_ok {
            if let Some(buffer_proto) = rt.intrinsic_buffer_prototype_id {
                let args = [Value::Number(arg0)];
                let result = if buffer_alloc_zeroed_fast_enabled() {
                    crate::intrinsics::buffer_alloc_zeroed_fast_via(rt, buffer_proto, &args)
                        .unwrap_or_else(|| {
                            crate::intrinsics::buffer_alloc_via(rt, buffer_proto, &args)
                        })
                } else {
                    crate::intrinsics::buffer_alloc_via(rt, buffer_proto, &args)
                };
                rusty_js_jit::set_current_runtime(rt_ptr);
                rusty_js_jit::set_current_proto(proto_ptr);
                match result {
                    Ok(Value::Object(id)) => {
                        record_buffer_static_call_direct("alloc-jit-host-method", args.len());
                        return id.0 as i64;
                    }
                    Ok(_) | Err(_) => {
                        record_synthetic_deopt(prop_name_idx as u32);
                        return 0;
                    }
                }
            }
        }
    }
    let arg0_value = runtime_host_arg_value_preserve_owned_string_or_object(
        rt,
        "runtime_host_method1_objret",
        arg0,
    );
    let result = if let Some(text) = primitive_string_receiver {
        let receiver = Value::String(text.clone());
        match rt.getprop_string_primitive_property(&receiver, &text, name) {
            Ok(method) => rt.call_function(method, receiver, vec![arg0_value]),
            Err(error) => Err(error),
        }
    } else {
        let method = rt.object_get(receiver_id, name);
        rt.call_function(method, Value::Object(receiver_id), vec![arg0_value])
    };
    rusty_js_jit::set_current_runtime(rt_ptr);
    rusty_js_jit::set_current_proto(proto_ptr);
    match result {
        Ok(Value::Object(id)) => id.0 as i64,
        Ok(_) => {
            record_synthetic_deopt(prop_name_idx as u32);
            0
        }
        Err(_) => {
            record_synthetic_deopt(prop_name_idx as u32);
            0
        }
    }
}

pub(super) extern "C" fn runtime_host_method2_objret(
    receiver_payload: i64,
    prop_name_idx: i64,
    arg0: f64,
    arg1: f64,
) -> i64 {
    let Some(rt) = current_runtime_for_jit_helper("runtime_host_method2_objret") else {
        record_synthetic_deopt(0);
        return 0;
    };
    let rt_ptr = rusty_js_jit::get_current_runtime();
    let proto_ptr = rusty_js_jit::get_current_proto();
    if proto_ptr == 0 {
        record_synthetic_deopt(prop_name_idx as u32);
        return 0;
    }
    let proto: &rusty_js_bytecode::compiler::FunctionProto =
        unsafe { &*(proto_ptr as *const rusty_js_bytecode::compiler::FunctionProto) };
    let Some(rusty_js_bytecode::constants::Constant::String(name)) =
        proto.constants.get(prop_name_idx as u16)
    else {
        record_synthetic_deopt(prop_name_idx as u32);
        return 0;
    };
    let receiver_id = rusty_js_gc::ObjectId(receiver_payload as u32);
    let arg0_value =
        runtime_host_arg_value_string_or_object(rt, "runtime_host_method2_objret", arg0);
    let arg1_value =
        runtime_host_arg_value_string_or_object(rt, "runtime_host_method2_objret", arg1);
    if name == "set" {
        let Some(storage) = rt.get_engine_sentinel_object(receiver_id, "__map_data") else {
            record_synthetic_deopt(prop_name_idx as u32);
            return -1;
        };
        let key = canonicalize_collection_key(arg0_value);
        let key_s = map_storage_key(&key);
        rt.object_set_map_storage_data(storage, key_s.clone(), arg1_value.clone());
        return 0;
    }
    let method = rt.object_get(receiver_id, name);
    let result = rt.call_function(
        method,
        Value::Object(receiver_id),
        vec![arg0_value, arg1_value],
    );
    rusty_js_jit::set_current_runtime(rt_ptr);
    rusty_js_jit::set_current_proto(proto_ptr);
    match result {
        Ok(Value::Object(id)) => id.0 as i64,
        Ok(_) => {
            record_synthetic_deopt(prop_name_idx as u32);
            0
        }
        Err(_) => {
            record_synthetic_deopt(prop_name_idx as u32);
            0
        }
    }
}

pub(super) extern "C" fn runtime_host_method2_void(
    receiver_payload: i64,
    prop_name_idx: i64,
    arg0: i64,
    arg1: i64,
) -> i64 {
    let Some(rt) = current_runtime_for_jit_helper("runtime_host_method2_void") else {
        record_synthetic_deopt(prop_name_idx as u32);
        return -1;
    };
    let rt_ptr = rusty_js_jit::get_current_runtime();
    let proto_ptr = rusty_js_jit::get_current_proto();
    if proto_ptr == 0 {
        record_synthetic_deopt(prop_name_idx as u32);
        return -1;
    }
    let proto: &rusty_js_bytecode::compiler::FunctionProto =
        unsafe { &*(proto_ptr as *const rusty_js_bytecode::compiler::FunctionProto) };
    let Some(rusty_js_bytecode::constants::Constant::String(name)) =
        proto.constants.get(prop_name_idx as u16)
    else {
        record_synthetic_deopt(prop_name_idx as u32);
        return -1;
    };
    let receiver_id = rusty_js_gc::ObjectId(receiver_payload as u32);
    if map_host_native_payload_trace_enabled() {
        eprintln!(
            "[map-host-method2-void] entry name={name} receiver_payload={receiver_payload} receiver_id={}",
            receiver_id.0
        );
    }
    let arg0_value = runtime_host_payload_value_preserve_owned_string_or_object(
        rt,
        "runtime_host_method2_void",
        arg0,
    );
    let arg1_value =
        runtime_host_payload_value_string_or_object(rt, "runtime_host_method2_void", arg1);
    if name == "set" {
        if map_host_native_payload_trace_enabled() {
            let arg0_value_detail = runtime_host_payload_value_detail(&arg0_value);
            let arg1_value_detail = runtime_host_payload_value_detail(&arg1_value);
            eprintln!(
                "[map-host-method2-void] set receiver_id={} arg0_raw={:016x} arg1_raw={:016x} arg0_tag={} arg0_value={} arg1_tag={} arg1_value={}",
                receiver_id.0,
                arg0 as u64,
                arg1 as u64,
                match &arg0_value {
                    Value::String(_) => "string",
                    Value::Number(_) => "number",
                    Value::Undefined => "undefined",
                    Value::Object(_) => "object",
                    _ => "other",
                },
                arg0_value_detail,
                match &arg1_value {
                    Value::String(_) => "string",
                    Value::Number(_) => "number",
                    Value::Undefined => "undefined",
                    Value::Object(_) => "object",
                    _ => "other",
                },
                arg1_value_detail
            );
        }
        let Some(storage) = rt.get_engine_sentinel_object(receiver_id, "__map_data") else {
            record_synthetic_deopt(prop_name_idx as u32);
            return -1;
        };
        let key = canonicalize_collection_key(arg0_value);
        let key_s = map_storage_key(&key);
        rt.object_set_map_storage_data(storage, key_s.clone(), arg1_value.clone());
        if runtime_payload_method2_value_probe_enabled() {
            set_lejit_side_effect_call_value(Value::Object(receiver_id));
            if map_host_native_payload_trace_enabled() {
                eprintln!(
                    "[map-host-method2-void] set value_payload=receiver receiver_id={} action=synthetic-deopt-for-source-continuation next=P-LEJIT-DYNAMIC-LIVEIN-RUNTIME-PAYLOAD-SIDEEFFECT-CONTINUATION-EXECUTION-POLICY-2026-10-01",
                    receiver_id.0
                );
            }
            return -1;
        }
        return 0;
    }
    let method = rt.object_get(receiver_id, name);
    let result = rt.call_function(
        method,
        Value::Object(receiver_id),
        vec![arg0_value, arg1_value],
    );
    rusty_js_jit::set_current_runtime(rt_ptr);
    rusty_js_jit::set_current_proto(proto_ptr);
    match result {
        Ok(Value::Undefined) => 0,
        Ok(Value::Object(id)) if name == "set" && id == receiver_id => 0,
        Ok(_) | Err(_) => {
            record_synthetic_deopt(prop_name_idx as u32);
            -1
        }
    }
}

pub(super) extern "C" fn runtime_host_method0_numret(prop_name_idx: i64) -> f64 {
    let Some(rt) = current_runtime_for_jit_helper("runtime_host_method0_numret") else {
        record_synthetic_deopt(prop_name_idx as u32);
        return f64::NAN;
    };
    let rt_ptr = rusty_js_jit::get_current_runtime();
    let proto_ptr = rusty_js_jit::get_current_proto();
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
    let result = match name.as_str() {
        "now" => rt.date_now_via(),
        _ => Err(RuntimeError::TypeError(format!(
            "unsupported zero-arg numeric host method {name}"
        ))),
    };
    rusty_js_jit::set_current_runtime(rt_ptr);
    rusty_js_jit::set_current_proto(proto_ptr);
    match result {
        Ok(Value::Number(n)) => n,
        Ok(Value::Boolean(b)) => {
            if b {
                1.0
            } else {
                0.0
            }
        }
        Ok(Value::Undefined) if name == "get" => 0.0,
        Ok(_) => {
            record_synthetic_deopt(prop_name_idx as u32);
            f64::NAN
        }
        Err(_) => {
            record_synthetic_deopt(prop_name_idx as u32);
            f64::NAN
        }
    }
}

pub(super) extern "C" fn runtime_host_map_string_key_increment(
    receiver_payload: i64,
    key_payload: i64,
) -> i64 {
    let timing_start = map_string_key_increment_helper_timing_enabled().then(Instant::now);
    let Some(rt) = current_runtime_for_jit_helper("runtime_host_map_string_key_increment") else {
        record_synthetic_deopt(0);
        if let Some(start) = timing_start {
            record_map_string_key_increment_helper_timing(start);
        }
        return -1;
    };
    let receiver_id = rusty_js_gc::ObjectId(receiver_payload as u32);
    let key_value = runtime_host_payload_value_preserve_owned_string_or_object(
        rt,
        "runtime_host_map_string_key_increment",
        key_payload,
    );
    let Some(storage) = rt.get_engine_sentinel_object(receiver_id, "__map_data") else {
        record_synthetic_deopt(0);
        if let Some(start) = timing_start {
            record_map_string_key_increment_helper_timing(start);
        }
        return -1;
    };
    let increment_result = match &key_value {
        Value::String(s) => {
            let kind = match s.as_ref() {
                crate::value::JsString::Slice { .. } => "slice",
                _ => "other",
            };
            let key = s.as_str();
            record_map_string_key_shape(kind, key.len());
            let inserted = if map_string_key_increment_producer_witness_enabled() {
                !rt.obj(storage).has_own_str(key)
            } else {
                false
            };
            let result = rt.object_increment_map_storage_number_data_by_str(storage, key);
            if result.is_ok() && map_string_key_increment_producer_witness_enabled() {
                rusty_js_jit::deopt::record_knucleotide_map_string_increment_storage_publish(
                    key.len(),
                    inserted,
                );
            }
            result
        }
        _ => {
            let key_s = map_storage_key(&key_value);
            let inserted = if map_string_key_increment_producer_witness_enabled() {
                !rt.obj(storage).has_own_str(&key_s)
            } else {
                false
            };
            let result = rt.object_increment_map_storage_number_data_by_str(storage, &key_s);
            if result.is_ok() && map_string_key_increment_producer_witness_enabled() {
                rusty_js_jit::deopt::record_knucleotide_map_string_increment_storage_publish(
                    key_s.len(),
                    inserted,
                );
            }
            result
        }
    };
    if increment_result.is_err() {
        record_synthetic_deopt(0);
        if let Some(start) = timing_start {
            record_map_string_key_increment_helper_timing(start);
        }
        return -1;
    }
    if let Some(start) = timing_start {
        record_map_string_key_increment_helper_timing(start);
    }
    0
}

fn numeric_lane_value(tag: i64, lane: f64) -> Option<f64> {
    (tag == CALL_DIRECT4_LANE_NUMBER).then_some(lane)
}

fn substr_range_for_ascii_len(len: usize, start: f64, count: f64) -> Option<(usize, usize)> {
    if !start.is_finite() || !count.is_finite() {
        return None;
    }
    let len_i64 = len as i64;
    let mut from = start as i64;
    if from < 0 {
        from = (len_i64 + from).max(0);
    }
    let from = from.min(len_i64).max(0) as usize;
    let n = (count as i64).max(0) as usize;
    let to = from.saturating_add(n).min(len);
    Some((from, to))
}

fn substr_range_for_ascii_len_integer_fast(
    len: usize,
    start: f64,
    count: f64,
) -> Option<(usize, usize)> {
    if start >= 0.0
        && count >= 0.0
        && start <= (usize::MAX as f64)
        && count <= (usize::MAX as f64)
        && start.fract() == 0.0
        && count.fract() == 0.0
    {
        let from = (start as usize).min(len);
        let to = from.saturating_add(count as usize).min(len);
        Some((from, to))
    } else {
        substr_range_for_ascii_len(len, start, count)
    }
}

pub(super) extern "C" fn runtime_host_map_substr_key_increment(
    receiver_payload: i64,
    string_payload: i64,
    arg0_tag: i64,
    arg0: f64,
    arg1_tag: i64,
    arg1: f64,
) -> i64 {
    let timing_start = map_substr_key_increment_helper_timing_enabled().then(Instant::now);
    let mut subphase = MapSubstrKeyIncrementSubphaseTiming::default();
    let Some(rt) = current_runtime_for_jit_helper("runtime_host_map_substr_key_increment") else {
        record_synthetic_deopt(0);
        if let Some(start) = timing_start {
            record_map_substr_key_increment_helper_timing(
                start,
                None,
                "no-runtime",
                Some(subphase),
            );
        }
        return -1;
    };
    let phase_start = timing_start.map(|_| Instant::now());
    let Some(start_n) = numeric_lane_value(arg0_tag, arg0) else {
        record_synthetic_deopt(0);
        if let Some(start) = timing_start {
            if let Some(phase_start) = phase_start {
                subphase.validate_ns = subphase.validate_ns.saturating_add(elapsed_ns(phase_start));
            }
            record_map_substr_key_increment_helper_timing(start, None, "bad-start", Some(subphase));
        }
        return -1;
    };
    let Some(count_n) = numeric_lane_value(arg1_tag, arg1) else {
        record_synthetic_deopt(0);
        if let Some(start) = timing_start {
            if let Some(phase_start) = phase_start {
                subphase.validate_ns = subphase.validate_ns.saturating_add(elapsed_ns(phase_start));
            }
            record_map_substr_key_increment_helper_timing(start, None, "bad-count", Some(subphase));
        }
        return -1;
    };
    if let Some(phase_start) = phase_start {
        subphase.validate_ns = subphase.validate_ns.saturating_add(elapsed_ns(phase_start));
    }
    runtime_host_map_substr_key_increment_numeric_impl(
        rt,
        receiver_payload,
        string_payload,
        start_n,
        count_n,
        timing_start,
        subphase,
    )
}

pub(super) extern "C" fn runtime_host_map_substr_key_increment_num(
    receiver_payload: i64,
    string_payload: i64,
    start_n: f64,
    count_n: f64,
) -> i64 {
    let timing_start = map_substr_key_increment_helper_timing_enabled().then(Instant::now);
    let subphase = MapSubstrKeyIncrementSubphaseTiming::default();
    let Some(rt) = current_runtime_for_jit_helper("runtime_host_map_substr_key_increment_num")
    else {
        record_synthetic_deopt(0);
        if let Some(start) = timing_start {
            record_map_substr_key_increment_helper_timing(
                start,
                None,
                "no-runtime",
                Some(subphase),
            );
        }
        return -1;
    };
    runtime_host_map_substr_key_increment_numeric_impl(
        rt,
        receiver_payload,
        string_payload,
        start_n,
        count_n,
        timing_start,
        subphase,
    )
}

pub(super) extern "C" fn runtime_host_map_substr_key_increment_batch(
    receiver_payload: i64,
    string_payload: i64,
    start_n: f64,
    count_n: f64,
    bound_n: f64,
) -> i64 {
    let Some(rt) = current_runtime_for_jit_helper("runtime_host_map_substr_key_increment_batch")
    else {
        record_synthetic_deopt(0);
        return -1;
    };
    runtime_host_map_substr_key_increment_batch_impl(
        rt,
        receiver_payload,
        string_payload,
        start_n,
        count_n,
        bound_n,
    )
}

pub(super) extern "C" fn runtime_host_map_storage_slice_key_increment(
    receiver_or_storage_payload: i64,
    source_root_payload: i64,
    key_ptr: i64,
    key_len: i64,
) -> i64 {
    let timing_start = map_storage_slice_key_increment_helper_timing_enabled().then(Instant::now);
    let mut subphase = MapStorageSliceKeyIncrementSubphaseTiming::default();
    let Some(rt) = current_runtime_for_jit_helper("runtime_host_map_storage_slice_key_increment")
    else {
        record_synthetic_deopt(0);
        if let Some(start) = timing_start {
            record_map_storage_slice_key_increment_helper_timing(
                start,
                None,
                "no-runtime",
                subphase,
            );
        }
        return -1;
    };
    let phase_start = timing_start.map(|_| Instant::now());
    if key_ptr <= 0 || key_len < 0 {
        record_synthetic_deopt(0);
        if let Some(start) = timing_start {
            if let Some(phase_start) = phase_start {
                subphase.validate_ns = subphase.validate_ns.saturating_add(elapsed_ns(phase_start));
            }
            record_map_storage_slice_key_increment_helper_timing(start, None, "bad-key", subphase);
        }
        return -1;
    }
    if let Some(phase_start) = phase_start {
        subphase.validate_ns = subphase.validate_ns.saturating_add(elapsed_ns(phase_start));
    }
    let phase_start = timing_start.map(|_| Instant::now());
    let source_string = map_substr_source_view_from_payload(source_root_payload);
    let Some(source_string) = source_string else {
        record_synthetic_deopt(0);
        if let Some(start) = timing_start {
            if let Some(phase_start) = phase_start {
                subphase.source_ns = subphase.source_ns.saturating_add(elapsed_ns(phase_start));
            }
            record_map_storage_slice_key_increment_helper_timing(start, None, "source", subphase);
        }
        return -1;
    };
    if let Some(phase_start) = phase_start {
        subphase.source_ns = subphase.source_ns.saturating_add(elapsed_ns(phase_start));
    }
    let phase_start = timing_start.map(|_| Instant::now());
    let source = source_string.as_str();
    let source_start = source.as_ptr() as usize;
    let source_len = source.len();
    let key_start = key_ptr as usize;
    let key_len = key_len as usize;
    let Some(key_end) = key_start.checked_add(key_len) else {
        record_synthetic_deopt(0);
        if let Some(start) = timing_start {
            if let Some(phase_start) = phase_start {
                subphase.range_ns = subphase.range_ns.saturating_add(elapsed_ns(phase_start));
            }
            record_map_storage_slice_key_increment_helper_timing(
                start,
                Some(key_len),
                "range-overflow",
                subphase,
            );
        }
        return -1;
    };
    let source_end = source_start.saturating_add(source_len);
    if key_start < source_start || key_end > source_end {
        record_synthetic_deopt(0);
        if let Some(start) = timing_start {
            if let Some(phase_start) = phase_start {
                subphase.range_ns = subphase.range_ns.saturating_add(elapsed_ns(phase_start));
            }
            record_map_storage_slice_key_increment_helper_timing(
                start,
                Some(key_len),
                "range-outside-source",
                subphase,
            );
        }
        return -1;
    }
    let from = key_start - source_start;
    let to = from + key_len;
    let Some(key) = source.get(from..to) else {
        record_synthetic_deopt(0);
        if let Some(start) = timing_start {
            if let Some(phase_start) = phase_start {
                subphase.range_ns = subphase.range_ns.saturating_add(elapsed_ns(phase_start));
            }
            record_map_storage_slice_key_increment_helper_timing(
                start,
                Some(key_len),
                "utf8",
                subphase,
            );
        }
        return -1;
    };
    if let Some(phase_start) = phase_start {
        subphase.range_ns = subphase.range_ns.saturating_add(elapsed_ns(phase_start));
    }
    let phase_start = timing_start.map(|_| Instant::now());
    let receiver_or_storage_id = rusty_js_gc::ObjectId(receiver_or_storage_payload as u32);
    let storage = if map_storage_slice_key_increment_direct_storage_payload_enabled() {
        rt.heap
            .get(receiver_or_storage_id)
            .map(|_| receiver_or_storage_id)
    } else {
        map_substr_storage_for_receiver(rt, receiver_or_storage_id)
    };
    let Some(storage) = storage else {
        record_synthetic_deopt(0);
        if let Some(start) = timing_start {
            if let Some(phase_start) = phase_start {
                subphase.storage_ns = subphase.storage_ns.saturating_add(elapsed_ns(phase_start));
            }
            record_map_storage_slice_key_increment_helper_timing(
                start,
                Some(key_len),
                "storage",
                subphase,
            );
        }
        return -1;
    };
    if let Some(phase_start) = phase_start {
        subphase.storage_ns = subphase.storage_ns.saturating_add(elapsed_ns(phase_start));
    }
    let phase_start = timing_start.map(|_| Instant::now());
    record_map_string_key_shape("borrowed-substr-slice-helper", key.len());
    let inserted = if map_storage_slice_key_increment_producer_witness_enabled() {
        !rt.obj(storage).has_own_str(key)
    } else {
        false
    };
    let status = rt.object_increment_map_storage_number_data_by_str(storage, key);
    if status.is_ok() && map_storage_slice_key_increment_producer_witness_enabled() {
        rusty_js_jit::deopt::record_knucleotide_map_storage_slice_increment_storage_publish(
            key.len(),
            inserted,
        );
    }
    if status.is_err() {
        record_synthetic_deopt(0);
        if let Some(start) = timing_start {
            if let Some(phase_start) = phase_start {
                subphase.update_ns = subphase.update_ns.saturating_add(elapsed_ns(phase_start));
            }
            record_map_storage_slice_key_increment_helper_timing(
                start,
                Some(key_len),
                "update",
                subphase,
            );
        }
        return -1;
    }
    if let Some(phase_start) = phase_start {
        subphase.update_ns = subphase.update_ns.saturating_add(elapsed_ns(phase_start));
    }
    if let Some(start) = timing_start {
        record_map_storage_slice_key_increment_helper_timing(start, Some(key_len), "ok", subphase);
    }
    0
}

pub(super) fn runtime_host_map_substr_key_increment_batch_impl(
    rt: &mut Runtime,
    receiver_payload: i64,
    string_payload: i64,
    start_n: f64,
    count_n: f64,
    bound_n: f64,
) -> i64 {
    let timing_start = map_substr_key_increment_batch_trace_enabled().then(Instant::now);
    if !start_n.is_finite() || !count_n.is_finite() || !bound_n.is_finite() {
        record_synthetic_deopt(0);
        record_map_substr_key_increment_batch_trace(start_n, count_n, bound_n, -1, "nonfinite");
        if let Some(start) = timing_start {
            record_map_substr_key_increment_batch_timing(start, -1, "nonfinite");
        }
        return -1;
    }
    let source_string = map_substr_source_view_from_payload(string_payload);
    let Some(source_string) = source_string else {
        record_synthetic_deopt(0);
        record_map_substr_key_increment_batch_trace(start_n, count_n, bound_n, -1, "source");
        if let Some(start) = timing_start {
            record_map_substr_key_increment_batch_timing(start, -1, "source");
        }
        return -1;
    };
    let Some(ascii_bytes) = source_string.ascii_bytes_if_known() else {
        record_synthetic_deopt(0);
        record_map_substr_key_increment_batch_trace(start_n, count_n, bound_n, -1, "ascii");
        if let Some(start) = timing_start {
            record_map_substr_key_increment_batch_timing(start, -1, "ascii");
        }
        return -1;
    };
    let receiver_id = rusty_js_gc::ObjectId(receiver_payload as u32);
    let Some(storage) = map_substr_storage_for_receiver(rt, receiver_id) else {
        record_synthetic_deopt(0);
        record_map_substr_key_increment_batch_trace(start_n, count_n, bound_n, -1, "storage");
        if let Some(start) = timing_start {
            record_map_substr_key_increment_batch_timing(start, -1, "storage");
        }
        return -1;
    };
    let source = source_string.as_str();
    let mut current = start_n as i64;
    let bound = bound_n as i64;
    let mut completed = 0i64;
    if map_substr_key_increment_batch_encoded_kmer_enabled()
        && count_n.fract() == 0.0
        && (1.0..=6.0).contains(&count_n)
        && start_n.fract() == 0.0
        && bound_n.fract() == 0.0
    {
        let k = count_n as usize;
        let slots = 1usize << (k * 2);
        let mut counts = vec![0u32; slots];
        while current < bound {
            let Some((from, to)) =
                substr_range_for_ascii_len_integer_fast(ascii_bytes.len(), current as f64, count_n)
            else {
                record_synthetic_deopt(0);
                record_map_substr_key_increment_batch_trace(
                    start_n,
                    count_n,
                    bound_n,
                    -(completed + 1),
                    "encoded-kmer-range",
                );
                if let Some(start) = timing_start {
                    record_map_substr_key_increment_batch_timing(
                        start,
                        -(completed + 1),
                        "encoded-kmer-range",
                    );
                }
                return -(completed + 1);
            };
            let Some(encoded) = encode_acgt_kmer(&ascii_bytes[from..to]) else {
                record_synthetic_deopt(0);
                record_map_substr_key_increment_batch_trace(
                    start_n,
                    count_n,
                    bound_n,
                    -(completed + 1),
                    "encoded-kmer-byte",
                );
                if let Some(start) = timing_start {
                    record_map_substr_key_increment_batch_timing(
                        start,
                        -(completed + 1),
                        "encoded-kmer-byte",
                    );
                }
                return -(completed + 1);
            };
            counts[encoded] = counts[encoded].saturating_add(1);
            completed += 1;
            current += 1;
        }
        for (encoded, delta) in counts.into_iter().enumerate() {
            if delta == 0 {
                continue;
            }
            let key = decode_acgt_kmer(encoded, k);
            record_map_string_key_shape("encoded-kmer-storage-publish", key.len());
            let inserted = if map_substr_key_increment_batch_encoded_kmer_producer_witness_enabled()
            {
                !rt.obj(storage).has_own_str(&key)
            } else {
                false
            };
            if rt
                .object_add_map_storage_number_data_by_str(storage, &key, delta)
                .is_err()
            {
                record_synthetic_deopt(0);
                record_map_substr_key_increment_batch_trace(
                    start_n,
                    count_n,
                    bound_n,
                    -completed.max(1),
                    "encoded-kmer-storage-update",
                );
                if let Some(start) = timing_start {
                    record_map_substr_key_increment_batch_timing(
                        start,
                        -completed.max(1),
                        "encoded-kmer-storage-update",
                    );
                }
                return -completed.max(1);
            }
            if map_substr_key_increment_batch_encoded_kmer_producer_witness_enabled() {
                rusty_js_jit::deopt::record_knucleotide_encoded_kmer_storage_publish(
                    key.len(),
                    delta,
                    inserted,
                );
            }
        }
        record_map_substr_key_increment_batch_trace(
            start_n,
            count_n,
            bound_n,
            completed,
            "ok-encoded-kmer",
        );
        if let Some(start) = timing_start {
            record_map_substr_key_increment_batch_timing(start, completed, "ok-encoded-kmer");
        }
        return completed;
    }
    while current < bound {
        let Some((from, to)) =
            substr_range_for_ascii_len_integer_fast(ascii_bytes.len(), current as f64, count_n)
        else {
            record_synthetic_deopt(0);
            record_map_substr_key_increment_batch_trace(
                start_n,
                count_n,
                bound_n,
                -(completed + 1),
                "range",
            );
            if let Some(start) = timing_start {
                record_map_substr_key_increment_batch_timing(start, -(completed + 1), "range");
            }
            return -(completed + 1);
        };
        let key = &source[from..to];
        record_map_string_key_shape("borrowed-substr-batch", key.len());
        let inserted = if map_substr_key_increment_batch_producer_witness_enabled() {
            !rt.obj(storage).has_own_str(key)
        } else {
            false
        };
        if rt
            .object_increment_map_storage_number_data_by_str(storage, key)
            .is_err()
        {
            record_synthetic_deopt(0);
            record_map_substr_key_increment_batch_trace(
                start_n,
                count_n,
                bound_n,
                -(completed + 1),
                "storage-update",
            );
            if let Some(start) = timing_start {
                record_map_substr_key_increment_batch_timing(
                    start,
                    -(completed + 1),
                    "storage-update",
                );
            }
            return -(completed + 1);
        }
        if map_substr_key_increment_batch_producer_witness_enabled() {
            rusty_js_jit::deopt::record_knucleotide_substr_batch_storage_publish(
                key.len(),
                inserted,
            );
        }
        completed += 1;
        current += 1;
    }
    record_map_substr_key_increment_batch_trace(start_n, count_n, bound_n, completed, "ok");
    if let Some(start) = timing_start {
        record_map_substr_key_increment_batch_timing(start, completed, "ok");
    }
    completed
}

fn runtime_host_map_substr_key_increment_numeric_impl(
    rt: &mut Runtime,
    receiver_payload: i64,
    string_payload: i64,
    start_n: f64,
    count_n: f64,
    timing_start: Option<Instant>,
    mut subphase: MapSubstrKeyIncrementSubphaseTiming,
) -> i64 {
    let phase_start = timing_start.map(|_| Instant::now());
    let source_string = map_substr_source_view_from_payload(string_payload);
    let Some(source_string) = source_string else {
        record_synthetic_deopt(0);
        if let Some(start) = timing_start {
            if let Some(phase_start) = phase_start {
                subphase.source_ns = subphase.source_ns.saturating_add(elapsed_ns(phase_start));
            }
            record_map_substr_key_increment_helper_timing(
                start,
                None,
                "bad-source",
                Some(subphase),
            );
        }
        return -1;
    };
    if let Some(phase_start) = phase_start {
        subphase.source_ns = subphase.source_ns.saturating_add(elapsed_ns(phase_start));
    }
    let phase_start = timing_start.map(|_| Instant::now());
    let Some(ascii_bytes) = source_string.ascii_bytes_if_known() else {
        record_synthetic_deopt(0);
        if let Some(start) = timing_start {
            if let Some(phase_start) = phase_start {
                subphase.range_ns = subphase.range_ns.saturating_add(elapsed_ns(phase_start));
            }
            record_map_substr_key_increment_helper_timing(start, None, "bad-range", Some(subphase));
        }
        return -1;
    };
    let Some((from, to)) =
        substr_range_for_ascii_len_integer_fast(ascii_bytes.len(), start_n, count_n)
    else {
        record_synthetic_deopt(0);
        if let Some(start) = timing_start {
            if let Some(phase_start) = phase_start {
                subphase.range_ns = subphase.range_ns.saturating_add(elapsed_ns(phase_start));
            }
            record_map_substr_key_increment_helper_timing(
                start,
                None,
                "bad-range-number",
                Some(subphase),
            );
        }
        return -1;
    };
    if let Some(phase_start) = phase_start {
        subphase.range_ns = subphase.range_ns.saturating_add(elapsed_ns(phase_start));
    }
    let phase_start = timing_start.map(|_| Instant::now());
    let receiver_id = rusty_js_gc::ObjectId(receiver_payload as u32);
    let Some(storage) = map_substr_storage_for_receiver(rt, receiver_id) else {
        record_synthetic_deopt(0);
        if let Some(start) = timing_start {
            if let Some(phase_start) = phase_start {
                subphase.storage_ns = subphase.storage_ns.saturating_add(elapsed_ns(phase_start));
            }
            record_map_substr_key_increment_helper_timing(
                start,
                Some(to - from),
                "bad-storage",
                Some(subphase),
            );
        }
        return -1;
    };
    if let Some(phase_start) = phase_start {
        subphase.storage_ns = subphase.storage_ns.saturating_add(elapsed_ns(phase_start));
    }
    let source = source_string.as_str();
    let key = &source[from..to];
    record_map_string_key_shape("borrowed-substr", key.len());
    let phase_start = timing_start.map(|_| Instant::now());
    let inserted = if map_substr_key_increment_producer_witness_enabled() {
        !rt.obj(storage).has_own_str(key)
    } else {
        false
    };
    let status = rt.object_increment_map_storage_number_data_by_str(storage, key);
    if status.is_ok() && map_substr_key_increment_producer_witness_enabled() {
        rusty_js_jit::deopt::record_knucleotide_map_substr_increment_storage_publish(
            key.len(),
            inserted,
        );
    }
    if let Some(phase_start) = phase_start {
        subphase.update_ns = subphase.update_ns.saturating_add(elapsed_ns(phase_start));
    }
    if status.is_err() {
        record_synthetic_deopt(0);
        if let Some(start) = timing_start {
            record_map_substr_key_increment_helper_timing(
                start,
                Some(key.len()),
                "increment-error",
                Some(subphase),
            );
        }
        return -1;
    }
    if let Some(start) = timing_start {
        record_map_substr_key_increment_helper_timing(start, Some(key.len()), "ok", Some(subphase));
    }
    0
}

pub(super) extern "C" fn runtime_host_method1_numret(
    receiver_payload: i64,
    prop_name_idx: i64,
    arg0: i64,
) -> f64 {
    let trace = cruft_env_var_os("CRUFT_LEJIT_HOST_METHOD1_NUMRET_TRACE").is_some();
    let Some(rt) = current_runtime_for_jit_helper("runtime_host_method1_numret") else {
        record_synthetic_deopt(prop_name_idx as u32);
        return f64::NAN;
    };
    let rt_ptr = rusty_js_jit::get_current_runtime();
    let proto_ptr = rusty_js_jit::get_current_proto();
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
    let receiver_id = rusty_js_gc::ObjectId(receiver_payload as u32);
    let arg0_value = runtime_host_payload_value_preserve_owned_string_or_object(
        rt,
        "runtime_host_method1_numret",
        arg0,
    );
    let numeric_arg = match &arg0_value {
        Value::Number(value) => Some(*value),
        _ => None,
    };
    if name == "get" {
        let Some(storage) = rt.get_engine_sentinel_object(receiver_id, "__map_data") else {
            record_synthetic_deopt(prop_name_idx as u32);
            return f64::NAN;
        };
        let borrowed_key;
        let key_s;
        let key_ref = match &arg0_value {
            Value::String(s) => s.as_str(),
            _ => {
                key_s = map_storage_key(&arg0_value);
                borrowed_key = &key_s;
                borrowed_key
            }
        };
        return match rt.object_get_map_storage_number(storage, key_ref) {
            Ok(Some(n)) => n,
            Ok(None) => 0.0,
            Err(()) => {
                record_synthetic_deopt(prop_name_idx as u32);
                f64::NAN
            }
        };
    }
    let method = rt.object_get(receiver_id, name);
    let result = rt.call_function(method, Value::Object(receiver_id), vec![arg0_value]);
    rusty_js_jit::set_current_runtime(rt_ptr);
    rusty_js_jit::set_current_proto(proto_ptr);
    match result {
        Ok(Value::Number(n)) => {
            if trace {
                eprintln!(
                    "[host-method1-numret] receiver={} method={} raw_arg=0x{:x} numeric_arg={numeric_arg:?} result={n:?} execute=true next=identify-host-numeric-argument-carrier",
                    receiver_id.0,
                    name,
                    arg0 as u64,
                );
            }
            n
        }
        Ok(Value::Boolean(b)) => {
            if b {
                1.0
            } else {
                0.0
            }
        }
        Ok(_) => {
            record_synthetic_deopt(prop_name_idx as u32);
            f64::NAN
        }
        Err(_) => {
            record_synthetic_deopt(prop_name_idx as u32);
            f64::NAN
        }
    }
}

fn runtime_tagged_host_value(
    rt: &Runtime,
    helper: &'static str,
    payload: i64,
    tag: i64,
) -> Option<Value> {
    match tag {
        0 => Some(Value::Number(f64::from_bits(payload as u64))),
        1 => Some(Value::Boolean(payload != 0)),
        2 => Some(Value::Null),
        3 => Some(Value::Undefined),
        4 => Some(Value::Object(rusty_js_gc::ObjectId(payload as u32))),
        5 => with_current_osr_owned_string_results(|owned| {
            osr_string_operand_to_rc_preserve_owned(f64::from_bits(payload as u64), owned)
                .map(Value::String)
        })
        .flatten()
        .or_else(|| {
            let _ = (rt, helper);
            None
        }),
        _ => None,
    }
}

fn runtime_host_tagged_numret(
    receiver_payload: i64,
    prop_name_idx: i64,
    tagged_args: &[(i64, i64)],
    helper: &'static str,
) -> f64 {
    let Some(rt) = current_runtime_for_jit_helper(helper) else {
        record_synthetic_deopt(prop_name_idx as u32);
        return f64::NAN;
    };
    let rt_ptr = rusty_js_jit::get_current_runtime();
    let proto_ptr = rusty_js_jit::get_current_proto();
    let result = (|| {
        let proto: &rusty_js_bytecode::compiler::FunctionProto =
            unsafe { &*(proto_ptr as *const _) };
        let Some(rusty_js_bytecode::constants::Constant::String(name)) =
            proto.constants.get(prop_name_idx as u16)
        else {
            return None;
        };
        let args = tagged_args
            .iter()
            .map(|&(payload, tag)| runtime_tagged_host_value(rt, helper, payload, tag))
            .collect::<Option<Vec<_>>>()?;
        rt.call_function(
            rt.object_get(rusty_js_gc::ObjectId(receiver_payload as u32), name),
            Value::Object(rusty_js_gc::ObjectId(receiver_payload as u32)),
            args,
        )
        .ok()
    })();
    rusty_js_jit::set_current_runtime(rt_ptr);
    rusty_js_jit::set_current_proto(proto_ptr);
    match result {
        Some(Value::Number(n)) => n,
        Some(Value::Boolean(b)) => f64::from(b as u8),
        _ => {
            record_synthetic_deopt(prop_name_idx as u32);
            f64::NAN
        }
    }
}

pub(super) extern "C" fn runtime_host_method2_tagged_numret(
    receiver: i64,
    prop: i64,
    a0: i64,
    t0: i64,
    a1: i64,
    t1: i64,
) -> f64 {
    runtime_host_tagged_numret(
        receiver,
        prop,
        &[(a0, t0), (a1, t1)],
        "runtime_host_method2_tagged_numret",
    )
}

pub(super) extern "C" fn runtime_host_method3_tagged_numret(
    receiver: i64,
    prop: i64,
    a0: i64,
    t0: i64,
    a1: i64,
    t1: i64,
    a2: i64,
    t2: i64,
) -> f64 {
    runtime_host_tagged_numret(
        receiver,
        prop,
        &[(a0, t0), (a1, t1), (a2, t2)],
        "runtime_host_method3_tagged_numret",
    )
}

pub(super) extern "C" fn runtime_host_method1_obj_numret(
    receiver_payload: i64,
    prop_name_idx: i64,
    arg0_payload: i64,
) -> f64 {
    let Some(rt) = current_runtime_for_jit_helper("runtime_host_method1_obj_numret") else {
        record_synthetic_deopt(prop_name_idx as u32);
        return f64::NAN;
    };
    let rt_ptr = rusty_js_jit::get_current_runtime();
    let proto_ptr = rusty_js_jit::get_current_proto();
    if proto_ptr == 0 || receiver_payload <= 0 || arg0_payload <= 0 {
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
    let receiver_id = rusty_js_gc::ObjectId(receiver_payload as u32);
    let arg0_id = rusty_js_gc::ObjectId(arg0_payload as u32);
    let method = rt.object_get(receiver_id, name);
    let result = rt.call_function(
        method,
        Value::Object(receiver_id),
        vec![Value::Object(arg0_id)],
    );
    rusty_js_jit::set_current_runtime(rt_ptr);
    rusty_js_jit::set_current_proto(proto_ptr);
    match result {
        Ok(Value::Number(n)) => n,
        Ok(Value::Boolean(b)) => {
            if b {
                1.0
            } else {
                0.0
            }
        }
        Ok(_) => {
            record_synthetic_deopt(prop_name_idx as u32);
            f64::NAN
        }
        Err(_) => {
            record_synthetic_deopt(prop_name_idx as u32);
            f64::NAN
        }
    }
}

pub(super) extern "C" fn runtime_host_method1_string(
    receiver_payload: i64,
    prop_name_idx: i64,
    arg0: f64,
) -> f64 {
    let Some(rt) = current_runtime_for_jit_helper("runtime_host_method1_string") else {
        record_synthetic_deopt(prop_name_idx as u32);
        return f64::NAN;
    };
    let rt_ptr = rusty_js_jit::get_current_runtime();
    let proto_ptr = rusty_js_jit::get_current_proto();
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
    let receiver_f64 = f64::from_bits(receiver_payload as u64);
    let receiver_owned_string = with_current_osr_owned_string_results(|owned| {
        osr_string_operand_to_string(receiver_f64, owned)
            .map(|s| Rc::new(crate::value::JsString::from(s)))
    })
    .flatten();
    let receiver_borrowed_string = if is_boxed_value(receiver_f64)
        && u64::from(extract_boxed_tag(receiver_f64)) == VD_TAG_STRING
    {

        let ptr = unsafe { decode_string_ptr(receiver_f64) };
        (!ptr.is_null()).then(|| unsafe { Rc::new((*ptr).clone()) })
    } else {
        None
    };
    let arg0_value =
        runtime_host_arg_value_string_or_object(rt, "runtime_host_method1_string", arg0);
    if name == "parse" {
        let input = match &arg0_value {
            Value::String(s) => s.as_str().to_string(),
            other => to_string(other).as_str().to_string(),
        };
        let result = Rc::new(crate::value::JsString::from(
            posix_parse_name_for_host_bridge(&input),
        ));
        let Some(handle) = with_current_osr_owned_string_results(|owned| owned.push(result)) else {
            record_synthetic_deopt(prop_name_idx as u32);
            return f64::NAN;
        };
        return handle;
    }
    let result = if let Some(receiver_string) = receiver_owned_string.or(receiver_borrowed_string) {
        let receiver = Value::String(receiver_string);
        if name == "substr" {
            rt.string_proto_substr_via(&receiver, &arg0_value, &Value::Undefined)
        } else if name == "slice" {
            rt.string_proto_slice_via(&receiver, &arg0_value, &Value::Undefined)
        } else {
            let Some(string_proto) = rt.string_prototype else {
                record_synthetic_deopt(prop_name_idx as u32);
                return f64::NAN;
            };
            let method = rt.object_get(string_proto, name);
            rt.call_function(method, receiver, vec![arg0_value])
        }
    } else {
        let receiver_id = rusty_js_gc::ObjectId(receiver_payload as u32);
        let method = rt.object_get(receiver_id, name);
        rt.call_function(method, Value::Object(receiver_id), vec![arg0_value])
    };
    rusty_js_jit::set_current_runtime(rt_ptr);
    rusty_js_jit::set_current_proto(proto_ptr);
    let s = match result {
        Ok(Value::String(s)) => s,
        Ok(_) => {
            trace_host_method1_string_result(
                receiver_payload,
                prop_name_idx,
                name,
                "non-string-result",
                None,
            );
            record_synthetic_deopt(prop_name_idx as u32);
            return f64::NAN;
        }
        Err(error) => {
            if name == "stringify" && host_method1_string_result_trace_enabled() {
                let row =
                    HOST_METHOD1_STRING_RESULT_TRACE_CALLS.fetch_add(1, Ordering::Relaxed) + 1;
                if row <= 8 {
                    eprintln!(
                        "[host-method1-string-result] row={row} name={name} receiver={receiver_payload} prop={prop_name_idx} outcome=callee-error error={error:?}"
                    );
                }
            }
            record_synthetic_deopt(prop_name_idx as u32);
            return f64::NAN;
        }
    };
    let result_len = s.len();
    let Some(handle) = with_current_osr_owned_string_results(|owned| owned.push(s)) else {
        trace_host_method1_string_result(
            receiver_payload,
            prop_name_idx,
            name,
            "missing-owned-result-arena",
            None,
        );
        record_synthetic_deopt(prop_name_idx as u32);
        return f64::NAN;
    };
    trace_host_method1_string_result(
        receiver_payload,
        prop_name_idx,
        name,
        "owned-result",
        Some(handle),
    );
    if runtime_payload_substr_owned_string_result_witness_enabled() && name == "substr" {
        eprintln!(
            "[host-method1-string-result] name={name} receiver_payload={receiver_payload} arg0={} result_len={result_len} handle_bits={:016x}",
            arg0,
            handle.to_bits()
        );
    }
    handle
}

pub(super) extern "C" fn runtime_string_repeat(receiver: f64, count: f64) -> f64 {
    let Some(rt) = current_runtime_for_jit_helper("runtime_string_repeat") else {
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    let receiver_value = with_current_osr_owned_string_results(|owned| {
        osr_string_operand_to_rc_preserve_owned(receiver, owned).map(Value::String)
    })
    .flatten();
    let Some(this) = receiver_value else {
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    let result = rt.string_proto_repeat_via(&this, &Value::Number(count));
    let Ok(Value::String(s)) = result else {
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    let Some(handle) = with_current_osr_owned_string_results(|owned| owned.push(s)) else {
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    handle
}

pub(super) extern "C" fn runtime_host_method2_string(
    receiver_payload: i64,
    prop_name_idx: i64,
    arg0: f64,
    arg1: f64,
) -> f64 {
    let timing_start = host_method2_string_timing_enabled().then(Instant::now);
    let Some(rt) = current_runtime_for_jit_helper("runtime_host_method2_string") else {
        record_synthetic_deopt(prop_name_idx as u32);
        if let Some(start) = timing_start {
            record_host_method2_string_timing(start, None, None, false);
        }
        return f64::NAN;
    };
    let rt_ptr = rusty_js_jit::get_current_runtime();
    let proto_ptr = rusty_js_jit::get_current_proto();
    if proto_ptr == 0 {
        record_synthetic_deopt(prop_name_idx as u32);
        if let Some(start) = timing_start {
            record_host_method2_string_timing(start, None, None, false);
        }
        return f64::NAN;
    }
    let proto: &rusty_js_bytecode::compiler::FunctionProto =
        unsafe { &*(proto_ptr as *const rusty_js_bytecode::compiler::FunctionProto) };
    let Some(rusty_js_bytecode::constants::Constant::String(name)) =
        proto.constants.get(prop_name_idx as u16)
    else {
        record_synthetic_deopt(prop_name_idx as u32);
        if let Some(start) = timing_start {
            record_host_method2_string_timing(start, None, None, false);
        }
        return f64::NAN;
    };
    let receiver_f64 = f64::from_bits(receiver_payload as u64);
    let args = [arg0, arg1]
        .into_iter()
        .map(|arg| runtime_host_arg_value_string_or_object(rt, "runtime_host_method2_string", arg))
        .collect::<Vec<_>>();
    let arg0_value_detail = runtime_host_payload_value_detail(&args[0]);
    let arg1_value_detail = runtime_host_payload_value_detail(&args[1]);
    let receiver_owned_string = with_current_osr_owned_string_results(|owned| {
        osr_string_operand_to_rc_preserve_owned(receiver_f64, owned)
    })
    .flatten();
    let receiver_borrowed_string = if is_boxed_value(receiver_f64)
        && u64::from(extract_boxed_tag(receiver_f64)) == VD_TAG_STRING
    {

        let ptr = unsafe { decode_string_ptr(receiver_f64) };
        (!ptr.is_null()).then(|| unsafe { Rc::new((*ptr).clone()) })
    } else {
        None
    };

    let literal_token = arg0.to_bits() as i64;
    if name == "replace" && literal_token < 0 {
        let packed = (-literal_token - 1) as u64;
        let pattern_idx = (packed >> 16) as u16;
        let flags_idx = packed as u16;
        let literal = match (
            proto.constants.get(pattern_idx),
            proto.constants.get(flags_idx),
            receiver_owned_string.or(receiver_borrowed_string),
            args.get(1),
        ) {
            (
                Some(rusty_js_bytecode::constants::Constant::String(pattern)),
                Some(rusty_js_bytecode::constants::Constant::String(flags)),
                Some(input),
                Some(Value::String(replacement)),
            ) => crate::regexp::jit_replace_global_fixed_ascii_literal_via_jsstring(
                rt,
                pattern,
                flags,
                &input,
                replacement,
            ),
            _ => Ok(None),
        };
        match literal {
            Ok(Some(result)) => {
                let Some(handle) =
                    with_current_osr_owned_string_results(|owned| owned.push(result))
                else {
                    record_synthetic_deopt(prop_name_idx as u32);
                    return f64::NAN;
                };

                let _ = rusty_js_jit::take_last_deopt();
                return handle;
            }
            Ok(None) | Err(_) => {
                record_synthetic_deopt(prop_name_idx as u32);
                return f64::NAN;
            }
        }
    }
    let result = if let Some(receiver_string) = receiver_owned_string.or(receiver_borrowed_string) {
        let receiver = Value::String(receiver_string);
        if name == "substr" {
            rt.string_proto_substr_via(&receiver, &args[0], &args[1])
        } else if name == "slice" {
            rt.string_proto_slice_via(&receiver, &args[0], &args[1])
        } else if name == "substring" {
            rt.string_proto_substring_via(&receiver, &args[0], &args[1])
        } else {
            let Some(string_proto) = rt.string_prototype else {
                record_synthetic_deopt(prop_name_idx as u32);
                if let Some(start) = timing_start {
                    record_host_method2_string_timing(start, Some(name), None, false);
                }
                return f64::NAN;
            };
            let method = rt.object_get(string_proto, name);
            rt.call_function(method, receiver, args)
        }
    } else {
        let receiver_id = rusty_js_gc::ObjectId(receiver_payload as u32);
        let method = rt.object_get(receiver_id, name);
        rt.call_function(method, Value::Object(receiver_id), args)
    };
    rusty_js_jit::set_current_runtime(rt_ptr);
    rusty_js_jit::set_current_proto(proto_ptr);
    let Ok(Value::String(s)) = result else {
        record_synthetic_deopt(prop_name_idx as u32);
        if let Some(start) = timing_start {
            record_host_method2_string_timing(start, Some(name), None, false);
        }
        return f64::NAN;
    };
    let result_len = s.len();
    let Some(handle) = with_current_osr_owned_string_results(|owned| owned.push(s)) else {
        record_synthetic_deopt(prop_name_idx as u32);
        if let Some(start) = timing_start {
            record_host_method2_string_timing(start, Some(name), Some(result_len), false);
        }
        return f64::NAN;
    };
    if let Some(start) = timing_start {
        record_host_method2_string_timing(start, Some(name), Some(result_len), true);
    }
    if runtime_payload_substr_owned_string_result_witness_enabled() && name == "substr" {
        eprintln!(
            "[host-method2-string-result] name={name} receiver_payload={receiver_payload} arg0={} arg1={} arg0_value={} arg1_value={} result_len={result_len} handle_bits={:016x}",
            arg0,
            arg1,
            arg0_value_detail,
            arg1_value_detail,
            handle.to_bits()
        );
    }
    handle
}

pub(super) extern "C" fn runtime_host_method2_string_len(
    receiver_payload: i64,
    prop_name_idx: i64,
    arg0: f64,
    arg1: f64,
) -> f64 {
    let Some(rt) = current_runtime_for_jit_helper("runtime_host_method2_string_len") else {
        record_synthetic_deopt(prop_name_idx as u32);
        return f64::NAN;
    };
    let rt_ptr = rusty_js_jit::get_current_runtime();
    let proto_ptr = rusty_js_jit::get_current_proto();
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
    let args = [arg0, arg1]
        .into_iter()
        .map(|arg| {
            runtime_host_arg_value_string_or_object(rt, "runtime_host_method2_string_len", arg)
        })
        .collect::<Vec<_>>();
    let receiver_f64 = f64::from_bits(receiver_payload as u64);
    let receiver_owned_string = with_current_osr_owned_string_results(|owned| {
        osr_string_operand_to_string(receiver_f64, owned)
            .map(|s| Rc::new(crate::value::JsString::from(s)))
    })
    .flatten();
    let receiver_borrowed_string = if is_boxed_value(receiver_f64)
        && u64::from(extract_boxed_tag(receiver_f64)) == VD_TAG_STRING
    {
        let ptr = unsafe { decode_string_ptr(receiver_f64) };
        (!ptr.is_null()).then(|| unsafe { Rc::new((*ptr).clone()) })
    } else {
        None
    };
    let result = if let Some(receiver_string) = receiver_owned_string.or(receiver_borrowed_string) {
        let receiver = Value::String(receiver_string);
        if name == "substr" {
            let len = match &receiver {
                Value::String(s) => s.code_unit_len() as i64,
                _ => 0,
            };
            let mut from = match args.first() {
                Some(Value::Undefined) | None => 0,
                Some(v) => match rt.coerce_to_number(v) {
                    Ok(n) => n as i64,
                    Err(_) => {
                        record_synthetic_deopt(prop_name_idx as u32);
                        return f64::NAN;
                    }
                },
            };
            if from < 0 {
                from = (len + from).max(0);
            }
            let from = from.min(len).max(0) as usize;
            let count_n = match args.get(1) {
                Some(Value::Undefined) | None => (len - from as i64) as f64,
                Some(v) => match rt.coerce_to_number(v) {
                    Ok(n) => n,
                    Err(_) => {
                        record_synthetic_deopt(prop_name_idx as u32);
                        return f64::NAN;
                    }
                },
            };
            let n = (count_n as i64).max(0) as usize;
            let to = (from + n).min(len as usize);
            rusty_js_jit::set_current_runtime(rt_ptr);
            rusty_js_jit::set_current_proto(proto_ptr);
            return (to - from) as f64;
        } else if name == "slice" {
            let len = match &receiver {
                Value::String(s) => s.code_unit_len() as i64,
                _ => 0,
            };
            let mut from = match args.first() {
                Some(Value::Undefined) | None => 0,
                Some(v) => match rt.coerce_to_number(v) {
                    Ok(n) => n as i64,
                    Err(_) => {
                        record_synthetic_deopt(prop_name_idx as u32);
                        return f64::NAN;
                    }
                },
            };
            let mut to = match args.get(1) {
                Some(Value::Undefined) | None => len,
                Some(v) => match rt.coerce_to_number(v) {
                    Ok(n) => n as i64,
                    Err(_) => {
                        record_synthetic_deopt(prop_name_idx as u32);
                        return f64::NAN;
                    }
                },
            };
            if from < 0 {
                from = (len + from).max(0);
            } else {
                from = from.min(len);
            }
            if to < 0 {
                to = (len + to).max(0);
            } else {
                to = to.min(len);
            }
            rusty_js_jit::set_current_runtime(rt_ptr);
            rusty_js_jit::set_current_proto(proto_ptr);
            return (to - from).max(0) as f64;
        } else {
            let Some(string_proto) = rt.string_prototype else {
                record_synthetic_deopt(prop_name_idx as u32);
                return f64::NAN;
            };
            let method = rt.object_get(string_proto, name);
            rt.call_function(method, receiver, args)
        }
    } else {
        let receiver_id = rusty_js_gc::ObjectId(receiver_payload as u32);
        let method = rt.object_get(receiver_id, name);
        rt.call_function(method, Value::Object(receiver_id), args)
    };
    rusty_js_jit::set_current_runtime(rt_ptr);
    rusty_js_jit::set_current_proto(proto_ptr);
    let Ok(Value::String(s)) = result else {
        record_synthetic_deopt(prop_name_idx as u32);
        return f64::NAN;
    };
    s.code_unit_len() as f64
}

pub(super) extern "C" fn runtime_host_method4_string(
    receiver_payload: i64,
    prop_name_idx: i64,
    arg0: f64,
    arg1: f64,
    arg2: f64,
    arg3: f64,
) -> f64 {
    let Some(rt) = current_runtime_for_jit_helper("runtime_host_method4_string") else {
        record_synthetic_deopt(prop_name_idx as u32);
        return f64::NAN;
    };
    let rt_ptr = rusty_js_jit::get_current_runtime();
    let proto_ptr = rusty_js_jit::get_current_proto();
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
    let receiver_id = rusty_js_gc::ObjectId(receiver_payload as u32);
    let args = [arg0, arg1, arg2, arg3]
        .into_iter()
        .map(|arg| runtime_host_arg_value_string_or_object(rt, "runtime_host_method4_string", arg))
        .collect::<Vec<_>>();
    let method = rt.object_get(receiver_id, name);
    let result = rt.call_function(method, Value::Object(receiver_id), args);
    rusty_js_jit::set_current_runtime(rt_ptr);
    rusty_js_jit::set_current_proto(proto_ptr);
    let Ok(Value::String(s)) = result else {
        record_synthetic_deopt(prop_name_idx as u32);
        return f64::NAN;
    };
    let Some(handle) = with_current_osr_owned_string_results(|owned| owned.push(s)) else {
        record_synthetic_deopt(prop_name_idx as u32);
        return f64::NAN;
    };
    handle
}

pub(super) extern "C" fn runtime_host_global_object(
    global_name_idx: i64,
    global_kind_tag: i64,
) -> i64 {
    let Some(rt) = current_runtime_for_jit_helper("runtime_host_global_object") else {
        record_synthetic_deopt(global_name_idx as u32);
        return 0;
    };
    let name = match global_kind_tag {
        1 => "Array",
        2 => "ArrayBuffer",
        3 => "Blob",
        4 => "Buffer",
        5 => "Date",
        6 => "Math",
        7 => "__nodeApiProbePath",
        8 => "Uint8Array",
        9 => "URLSearchParams",
        10 => "JSON",
        11 => "Error",
        12 => "console",
        13 => "Map",
        14 => "Number",
        _ => {
            record_synthetic_deopt(global_name_idx as u32);
            return 0;
        }
    };
    match rt.global_get(name) {
        Value::Object(id) => id.0 as i64,
        _ => {
            record_synthetic_deopt(global_name_idx as u32);
            0
        }
    }
}

pub(super) extern "C" fn runtime_host_global_instanceof(
    value_payload: i64,
    constructor_payload: i64,
    global_kind_tag: i64,
) -> f64 {
    let Some(rt) = current_runtime_for_jit_helper("runtime_host_global_instanceof") else {
        record_synthetic_deopt(global_kind_tag as u32);
        return f64::NAN;
    };
    if value_payload <= 0 {
        return 0.0;
    }
    let Ok(value_id_raw) = u32::try_from(value_payload) else {
        record_synthetic_deopt(global_kind_tag as u32);
        return f64::NAN;
    };
    let value_id = rusty_js_gc::ObjectId(value_id_raw);
    match global_kind_tag {
        2 => {
            if constructor_payload <= 0 {
                record_synthetic_deopt(global_kind_tag as u32);
                return f64::NAN;
            }
            let Ok(constructor_id_raw) = u32::try_from(constructor_payload) else {
                record_synthetic_deopt(global_kind_tag as u32);
                return f64::NAN;
            };
            let constructor_id = rusty_js_gc::ObjectId(constructor_id_raw);
            let Some(constructor_obj) = rt.heap.get(constructor_id) else {
                record_synthetic_deopt(global_kind_tag as u32);
                return f64::NAN;
            };
            if !entry_object_is_array_buffer_constructor(constructor_obj) {
                record_synthetic_deopt(global_kind_tag as u32);
                return f64::NAN;
            }
            if rt.array_buffers.contains_key(&value_id) {
                1.0
            } else {
                0.0
            }
        }
        _ => {
            record_synthetic_deopt(global_kind_tag as u32);
            f64::NAN
        }
    }
}

pub(super) extern "C" fn runtime_host_object_prop_string(
    receiver_payload: i64,
    prop_name_idx: i64,
) -> f64 {
    let trace = osr_owned_string_trace_enabled();
    let Some(rt) = current_runtime_for_jit_helper("runtime_host_object_prop_string") else {
        if trace {
            eprintln!(
                "[osr-owned-string] host-prop-string miss=current-runtime prop={prop_name_idx}"
            );
        }
        record_synthetic_deopt(prop_name_idx as u32);
        return f64::NAN;
    };
    let rt_ptr = rusty_js_jit::get_current_runtime();
    let proto_ptr = rusty_js_jit::get_current_proto();
    if proto_ptr == 0 {
        if trace {
            eprintln!(
                "[osr-owned-string] host-prop-string miss=current-proto prop={prop_name_idx}"
            );
        }
        record_synthetic_deopt(prop_name_idx as u32);
        return f64::NAN;
    }
    let proto: &rusty_js_bytecode::compiler::FunctionProto =
        unsafe { &*(proto_ptr as *const rusty_js_bytecode::compiler::FunctionProto) };
    let Some(rusty_js_bytecode::constants::Constant::String(name)) =
        proto.constants.get(prop_name_idx as u16)
    else {
        if trace {
            eprintln!("[osr-owned-string] host-prop-string miss=constant prop={prop_name_idx}");
        }
        record_synthetic_deopt(prop_name_idx as u32);
        return f64::NAN;
    };
    let receiver_id = rusty_js_gc::ObjectId(receiver_payload as u32);
    let value = rt.object_get(receiver_id, name);
    let Value::String(s) = value else {
        if trace {
            eprintln!(
                "[osr-owned-string] host-prop-string miss=value receiver={} prop={} value={:?}",
                receiver_id.0, name, value
            );
        }
        record_synthetic_deopt(prop_name_idx as u32);
        return f64::NAN;
    };
    let len = s.len();
    let Some(handle) = with_current_osr_owned_string_results(|owned| owned.push(s)) else {
        if trace {
            eprintln!(
                "[osr-owned-string] host-prop-string miss=owned-results receiver={} prop={}",
                receiver_id.0, name
            );
        }
        record_synthetic_deopt(prop_name_idx as u32);
        return f64::NAN;
    };
    if trace {
        eprintln!(
            "[osr-owned-string] host-prop-string hit receiver={} prop={} len={} handle-bits={:016x}",
            receiver_id.0,
            name,
            len,
            handle.to_bits()
        );
    }
    handle
}

pub(super) extern "C" fn runtime_host_object_prop_numret(
    receiver_payload: i64,
    prop_name_idx: i64,
) -> f64 {
    let Some(rt) = current_runtime_for_jit_helper("runtime_host_object_prop_numret") else {
        record_synthetic_deopt(prop_name_idx as u32);
        return f64::NAN;
    };
    let rt_ptr = rusty_js_jit::get_current_runtime();
    let proto_ptr = rusty_js_jit::get_current_proto();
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
    let receiver_id = rusty_js_gc::ObjectId(receiver_payload as u32);
    let value = rt.object_get(receiver_id, name);
    match value {
        Value::Number(n) => n,
        _ => {
            record_synthetic_deopt(prop_name_idx as u32);
            f64::NAN
        }
    }
}

pub(super) extern "C" fn runtime_host_object_method0_string(
    receiver_payload: i64,
    prop_name_idx: i64,
) -> f64 {
    let Some(rt) = current_runtime_for_jit_helper("runtime_host_object_method0_string") else {
        record_synthetic_deopt(prop_name_idx as u32);
        return f64::NAN;
    };
    let rt_ptr = rusty_js_jit::get_current_runtime();
    let proto_ptr = rusty_js_jit::get_current_proto();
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
    let receiver_id = rusty_js_gc::ObjectId(receiver_payload as u32);
    let method = rt.object_get(receiver_id, name);
    let result = rt.call_function(method, Value::Object(receiver_id), Vec::new());
    rusty_js_jit::set_current_runtime(rt_ptr);
    rusty_js_jit::set_current_proto(proto_ptr);
    let Ok(Value::String(s)) = result else {
        record_synthetic_deopt(prop_name_idx as u32);
        return f64::NAN;
    };
    let Some(handle) = with_current_osr_owned_string_results(|owned| owned.push(s)) else {
        record_synthetic_deopt(prop_name_idx as u32);
        return f64::NAN;
    };
    handle
}

pub(super) extern "C" fn runtime_host_object_method1_string(
    receiver_payload: i64,
    prop_name_idx: i64,
    arg0: f64,
) -> f64 {
    let Some(rt) = current_runtime_for_jit_helper("runtime_host_object_method1_string") else {
        record_synthetic_deopt(prop_name_idx as u32);
        return f64::NAN;
    };
    let rt_ptr = rusty_js_jit::get_current_runtime();
    let proto_ptr = rusty_js_jit::get_current_proto();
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
    let receiver_id = rusty_js_gc::ObjectId(receiver_payload as u32);
    let arg0_value =
        runtime_host_arg_value_string_or_object(rt, "runtime_host_object_method1_string", arg0);
    let method = rt.object_get(receiver_id, name);
    let result = rt.call_function(method, Value::Object(receiver_id), vec![arg0_value]);
    rusty_js_jit::set_current_runtime(rt_ptr);
    rusty_js_jit::set_current_proto(proto_ptr);
    let Ok(Value::String(s)) = result else {
        record_synthetic_deopt(prop_name_idx as u32);
        return f64::NAN;
    };
    let Some(handle) = with_current_osr_owned_string_results(|owned| owned.push(s)) else {
        record_synthetic_deopt(prop_name_idx as u32);
        return f64::NAN;
    };
    handle
}
pub(super) extern "C" fn runtime_host_construct0_objret(callee_payload: i64) -> i64 {
    let Some(rt) = current_runtime_for_jit_helper("runtime_host_construct0_objret") else {
        record_synthetic_deopt(0);
        return 0;
    };
    let rt_ptr = rusty_js_jit::get_current_runtime();
    let proto_ptr = rusty_js_jit::get_current_proto();
    let callee_id = rusty_js_gc::ObjectId(callee_payload as u32);
    let result = rt.construct(Value::Object(callee_id), vec![]);
    rusty_js_jit::set_current_runtime(rt_ptr);
    rusty_js_jit::set_current_proto(proto_ptr);
    match result {
        Ok(Value::Object(id)) => id.0 as i64,
        Ok(_) => {
            record_synthetic_deopt(0);
            0
        }
        Err(_) => {
            record_synthetic_deopt(0);
            0
        }
    }
}

pub(super) extern "C" fn runtime_host_construct1_objret(callee_payload: i64, arg0: f64) -> i64 {
    let Some(rt) = current_runtime_for_jit_helper("runtime_host_construct1_objret") else {
        record_synthetic_deopt(0);
        return 0;
    };
    let rt_ptr = rusty_js_jit::get_current_runtime();
    let proto_ptr = rusty_js_jit::get_current_proto();
    let callee_id = rusty_js_gc::ObjectId(callee_payload as u32);
    let arg0_value =
        runtime_host_arg_value_string_or_object(rt, "runtime_host_construct1_objret", arg0);
    let result = rt.construct(Value::Object(callee_id), vec![arg0_value]);
    rusty_js_jit::set_current_runtime(rt_ptr);
    rusty_js_jit::set_current_proto(proto_ptr);
    match result {
        Ok(Value::Object(id)) => id.0 as i64,
        Ok(_) => {
            record_synthetic_deopt(0);
            0
        }
        Err(_) => {
            record_synthetic_deopt(0);
            0
        }
    }
}

pub(super) extern "C" fn runtime_host_construct1_objarg_objret(
    callee_payload: i64,
    arg0_payload: i64,
) -> i64 {
    let Some(rt) = current_runtime_for_jit_helper("runtime_host_construct1_objarg_objret") else {
        record_synthetic_deopt(0);
        return 0;
    };
    if callee_payload <= 0 || arg0_payload <= 0 {
        record_synthetic_deopt(0);
        return 0;
    }
    let rt_ptr = rusty_js_jit::get_current_runtime();
    let proto_ptr = rusty_js_jit::get_current_proto();
    let callee_id = rusty_js_gc::ObjectId(callee_payload as u32);
    let arg0_id = rusty_js_gc::ObjectId(arg0_payload as u32);
    let result = rt.construct(Value::Object(callee_id), vec![Value::Object(arg0_id)]);
    rusty_js_jit::set_current_runtime(rt_ptr);
    rusty_js_jit::set_current_proto(proto_ptr);
    match result {
        Ok(Value::Object(id)) => id.0 as i64,
        Ok(_) => {
            record_synthetic_deopt(0);
            0
        }
        Err(_) => {
            record_synthetic_deopt(0);
            0
        }
    }
}

pub(super) extern "C" fn runtime_host_construct2_num_num_objret(
    callee_payload: i64,
    arg0: f64,
    arg1: f64,
) -> i64 {
    let Some(rt) = current_runtime_for_jit_helper("runtime_host_construct2_num_num_objret") else {
        record_synthetic_deopt(0);
        return 0;
    };
    if callee_payload <= 0 {
        record_synthetic_deopt(0);
        return 0;
    }
    let rt_ptr = rusty_js_jit::get_current_runtime();
    let proto_ptr = rusty_js_jit::get_current_proto();
    let callee_id = rusty_js_gc::ObjectId(callee_payload as u32);
    let result = rt.construct(
        Value::Object(callee_id),
        vec![Value::Number(arg0), Value::Number(arg1)],
    );
    rusty_js_jit::set_current_runtime(rt_ptr);
    rusty_js_jit::set_current_proto(proto_ptr);
    match result {
        Ok(Value::Object(id)) => id.0 as i64,
        Ok(_) => {
            record_synthetic_deopt(0);
            0
        }
        Err(_) => {
            record_synthetic_deopt(0);
            0
        }
    }
}

pub(super) extern "C" fn runtime_host_construct3_obj_num_num_objret(
    callee_payload: i64,
    arg0_payload: i64,
    arg1: f64,
    arg2: f64,
) -> i64 {
    let Some(rt) = current_runtime_for_jit_helper("runtime_host_construct3_obj_num_num_objret")
    else {
        record_synthetic_deopt(0);
        return 0;
    };
    let rt_ptr = rusty_js_jit::get_current_runtime();
    let proto_ptr = rusty_js_jit::get_current_proto();
    let source_id = rusty_js_gc::ObjectId(arg0_payload as u32);
    let args = vec![
        Value::Object(source_id),
        Value::Number(arg1),
        Value::Number(arg2),
    ];
    let result = if callee_payload > 0 {
        let callee_id = rusty_js_gc::ObjectId(callee_payload as u32);
        rt.construct(Value::Object(callee_id), args)
    } else {
        runtime_construct_fast_buffer_from_args(rt, &args)
    };
    rusty_js_jit::set_current_runtime(rt_ptr);
    rusty_js_jit::set_current_proto(proto_ptr);
    match result {
        Ok(Value::Object(id)) => id.0 as i64,
        Ok(_) => {
            record_synthetic_deopt(0);
            0
        }
        Err(_) => {
            record_synthetic_deopt(0);
            0
        }
    }
}

pub(super) extern "C" fn runtime_host_construct4_obj_mixed_num_num_objret(
    callee_payload: i64,
    arg0_payload: i64,
    arg1: f64,
    arg2: f64,
    arg3: f64,
) -> i64 {
    let Some(rt) =
        current_runtime_for_jit_helper("runtime_host_construct4_obj_mixed_num_num_objret")
    else {
        record_synthetic_deopt(0);
        return 0;
    };
    let rt_ptr = rusty_js_jit::get_current_runtime();
    let proto_ptr = rusty_js_jit::get_current_proto();
    let callee_id = rusty_js_gc::ObjectId(callee_payload as u32);
    let arg0_id = rusty_js_gc::ObjectId(arg0_payload as u32);
    let mixed = if arg1.is_finite() {
        Value::Number(arg1)
    } else {
        let owned_string =
            with_current_osr_owned_string_results(|owned| osr_string_operand_to_rc(arg1, owned))
                .flatten();
        if let Some(string) = owned_string {
            Value::String(string)
        } else if !is_boxed_value(arg1) {
            let payload_id = rusty_js_gc::ObjectId(arg1.to_bits() as u32);
            if rt.heap.get(payload_id).is_none() {
                record_synthetic_deopt(0);
                rusty_js_jit::set_current_runtime(rt_ptr);
                rusty_js_jit::set_current_proto(proto_ptr);
                return 0;
            }
            Value::Object(payload_id)
        } else {
            record_synthetic_deopt(0);
            rusty_js_jit::set_current_runtime(rt_ptr);
            rusty_js_jit::set_current_proto(proto_ptr);
            return 0;
        }
    };
    let result = rt.construct(
        Value::Object(callee_id),
        vec![
            Value::Object(arg0_id),
            mixed,
            Value::Number(arg2),
            Value::Number(arg3),
        ],
    );
    rusty_js_jit::set_current_runtime(rt_ptr);
    rusty_js_jit::set_current_proto(proto_ptr);
    match result {
        Ok(Value::Object(id)) => id.0 as i64,
        Ok(_) | Err(_) => {
            record_synthetic_deopt(0);
            0
        }
    }
}

fn runtime_construct_fast_buffer_from_args(
    rt: &mut Runtime,
    args: &[Value],
) -> Result<Value, RuntimeError> {
    let bytes = match args.first() {
        Some(Value::Object(buffer_id)) if rt.array_buffers.contains_key(buffer_id) => {
            let offset = match args.get(1) {
                Some(Value::Number(n)) => (*n).max(0.0) as usize,
                _ => 0,
            };
            let requested_len = match args.get(2) {
                Some(Value::Number(n)) => Some((*n).max(0.0) as usize),
                _ => None,
            };
            let end = rt
                .array_buffers
                .get(buffer_id)
                .map(|rec| {
                    let total = rec.byte_len();
                    requested_len
                        .map(|len| offset.saturating_add(len).min(total))
                        .unwrap_or(total)
                })
                .unwrap_or(offset);
            rt.array_buffers
                .get(buffer_id)
                .map(|rec| rec.read_bytes(offset, end))
                .unwrap_or_default()
        }
        Some(Value::Object(view_id)) => {
            let offset_arg = match args.get(1) {
                Some(Value::Number(n)) => (*n).max(0.0) as usize,
                _ => 0,
            };
            let len_arg = match args.get(2) {
                Some(Value::Number(n)) => Some((*n).max(0.0) as usize),
                _ => None,
            };
            if let Some(view) = rt.typed_array_views.get(view_id).cloned() {
                let start = view.byte_offset.saturating_add(offset_arg);
                let available = view
                    .fixed_length
                    .unwrap_or_else(|| {
                        rt.array_buffers
                            .get(&view.buffer)
                            .map(|rec| rec.byte_len().saturating_sub(view.byte_offset))
                            .unwrap_or(0)
                            / view.bytes_per_element.max(1)
                    })
                    .saturating_mul(view.bytes_per_element.max(1));
                let end = len_arg
                    .map(|len| start.saturating_add(len).min(view.byte_offset + available))
                    .unwrap_or(view.byte_offset + available);
                rt.array_buffers
                    .get(&view.buffer)
                    .map(|rec| rec.read_bytes(start, end))
                    .unwrap_or_default()
            } else {
                let len = match rt.object_get(*view_id, "length") {
                    Value::Number(n) => n as usize,
                    _ => 0,
                };
                let start = offset_arg.min(len);
                let end = len_arg
                    .map(|n| start.saturating_add(n).min(len))
                    .unwrap_or(len);
                (start..end)
                    .map(|i| match rt.object_get(*view_id, &i.to_string()) {
                        Value::Number(n) => n as u8,
                        _ => 0,
                    })
                    .collect()
            }
        }
        _ => Vec::new(),
    };
    Ok(runtime_jit_buffer_from_bytes(rt, bytes))
}

fn runtime_jit_buffer_from_bytes(rt: &mut Runtime, bytes: Vec<u8>) -> Value {
    let length = bytes.len();
    let ab_proto = match rt.global_get("ArrayBuffer") {
        Value::Object(c) => match rt.object_get(c, "prototype") {
            Value::Object(p) => Some(p),
            _ => None,
        },
        _ => None,
    };
    let mut abo = Object::new_ordinary();
    abo.proto = ab_proto;
    let ab_id = rt.alloc_object(abo);
    rt.heap.note_external_alloc(length);
    rt.array_buffers.insert(
        ab_id,
        ArrayBufferRecord {
            byte_length: length,
            max_byte_length: length,
            backing_epoch: 0,
            data: bytes,
            detached: false,
            untransferable: false,
            immutable: false,
            shared: None,
        },
    );
    let buf_proto = match rt.global_get("Buffer") {
        Value::Object(c) => match rt.object_get(c, "prototype") {
            Value::Object(p) => Some(p),
            _ => None,
        },
        _ => None,
    };
    let mut vo = Object::new_ordinary();
    let uint8array_kind = Value::String(Rc::new(crate::value::JsString::from("Uint8Array")));
    vo.set_own_internal_batch([
        ("__kind", uint8array_kind.clone()),
        ("__ta_kind", uint8array_kind),
    ]);
    vo.is_buffer = true;
    vo.proto = buf_proto;
    let view_id = rt.alloc_object(vo);
    rt.register_typed_array_view(
        view_id,
        TypedArrayViewRecord {
            buffer: ab_id,
            byte_offset: 0,
            fixed_length: Some(length),
            bytes_per_element: 1,
            element_kind: Rc::<str>::from("Uint8Array"),
        },
    );
    rt.object_set(view_id, "__is_buffer__".into(), Value::Boolean(true));
    rt.object_set(view_id, "length".into(), Value::Number(length as f64));
    rt.object_set(view_id, "byteLength".into(), Value::Number(length as f64));
    rt.object_set(view_id, "byteOffset".into(), Value::Number(0.0));
    rt.object_set(view_id, "buffer".into(), Value::Object(ab_id));
    for (i, b) in rt
        .array_buffers
        .get(&ab_id)
        .map(|rec| rec.data.clone())
        .unwrap_or_default()
        .iter()
        .enumerate()
    {
        rt.object_set(view_id, i.to_string(), Value::Number(*b as f64));
    }
    Value::Object(view_id)
}
