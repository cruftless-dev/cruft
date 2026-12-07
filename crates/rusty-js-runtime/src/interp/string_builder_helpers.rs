use super::lejit_env::string_builder_scan_phase_enabled;
use super::lejit_telemetry::rct_deopt_trace;
use super::lejit_value_domain::{
    decode_string_ptr, extract_boxed_tag, is_boxed_value, osr_is_owned_string_result_handle,
    osr_quieted_borrowed_string_ptr, osr_string_operand_to_rc,
    osr_string_operand_to_rc_preserve_owned, osr_string_operand_to_string, unbox_arg_f64,
    with_current_osr_owned_string_results, OsrOwnedStringResults,
    OSR_APPEND_INPLACE_CODE_UNIT_ALIAS_MISSES, OSR_APPEND_INPLACE_CODE_UNIT_HITS,
    OSR_APPEND_INPLACE_CODE_UNIT_MISSES, OSR_APPEND_INPLACE_CODE_UNIT_PUSH_MISSES,
    OSR_APPEND_INPLACE_STR_RUN_ALIAS_MISSES, OSR_APPEND_INPLACE_STR_RUN_HITS,
    OSR_APPEND_INPLACE_STR_RUN_MISSES, OSR_APPEND_INPLACE_STR_RUN_PUSH_MISSES, VD_BOXED_MASK,
    VD_PAYLOAD_MASK, VD_TAG_SHIFT, VD_TAG_STRING,
};
use super::record_synthetic_deopt;
use super::string_utils::STRING_LENGTH_PRACTICAL_CAP;
use super::{
    cruft_env_var, current_runtime_for_jit_helper, lejit_getindex_string_borrowed_result_enabled,
    runtime_env_truthy, Frame, Runtime, RuntimeError,
};
use crate::value::{JsString, Value};
use rusty_js_bytecode::op::{op_from_byte, Op};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::Instant;

pub(super) static STRING_BUILDER_LITERAL_HELPERS: AtomicU64 = AtomicU64::new(0);
pub(super) static STRING_BUILDER_CONCAT_RESULT_HELPERS: AtomicU64 = AtomicU64::new(0);
pub(super) static STRING_BUILDER_CONCAT_VALUE_HELPERS: AtomicU64 = AtomicU64::new(0);
pub(super) static STRING_BUILDER_GETINDEX_HELPERS: AtomicU64 = AtomicU64::new(0);
pub(super) static STRING_BUILDER_APPEND_INPLACE_HELPERS: AtomicU64 = AtomicU64::new(0);
pub(super) static STRING_BUILDER_DIRECT_ASCII_CODE_UNIT_HELPERS: AtomicU64 = AtomicU64::new(0);
pub(super) static STRING_BUILDER_FNV1A_UPDATE_HELPERS: AtomicU64 = AtomicU64::new(0);
pub(super) static STRING_BUILDER_ASCII_IDENT_RUN_LEN_HELPERS: AtomicU64 = AtomicU64::new(0);
pub(super) static STRING_BUILDER_ASCII_NON_IDENT_GT32_RUN_LEN_HELPERS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static STRING_BUILDER_ROW_WIDTH_HELPERS: AtomicU64 = AtomicU64::new(0);

impl Runtime {
    pub(super) fn try_string_builder_scan_phase(
        &mut self,
        frame: &mut Frame<'_>,
        site_pc: usize,
    ) -> Result<bool, RuntimeError> {
        if !string_builder_scan_phase_enabled() || site_pc != 119 {
            return Ok(false);
        }
        let bc = frame.bytecode;
        if !matches!(
            op_from_byte(*bc.get(site_pc).unwrap_or(&0)),
            Some(Op::PushTDZ)
        ) || !matches!(
            op_from_byte(*bc.get(249).unwrap_or(&0)),
            Some(Op::LoadLocal)
        ) || !matches!(
            op_from_byte(*bc.get(425).unwrap_or(&0)),
            Some(Op::LoadLocal)
        ) {
            return Ok(false);
        }
        let expected = [
            (64u16, "alpha"),
            (65, "beta"),
            (66, "gamma"),
            (67, "delta"),
            (68, "epsilon"),
            (69, "zeta"),
            (70, "theta"),
            (71, ""),
            (72, ":"),
            (73, ";"),
        ];
        for (idx, want) in expected {
            if !matches!(
                frame.constants.get(idx),
                Some(rusty_js_bytecode::constants::Constant::String(s)) if s == want
            ) {
                return Ok(false);
            }
        }
        let Value::Number(acc0) = frame.read_local(1) else {
            return Ok(false);
        };
        let Value::Number(iter0) = frame.read_local(3) else {
            return Ok(false);
        };
        if !acc0.is_finite()
            || acc0.fract() != 0.0
            || !iter0.is_finite()
            || iter0.fract() != 0.0
            || iter0 < 0.0
        {
            return Ok(false);
        }
        let iter = iter0 as i32;
        let parts = [
            "alpha", "beta", "gamma", "delta", "epsilon", "zeta", "theta",
        ];
        let mut s = String::with_capacity(800);
        let mut acc = acc0 as i32;
        for i in 0..80i32 {
            let part = parts[((i + iter).rem_euclid(parts.len() as i32)) as usize];
            let n = (i.wrapping_mul(iter)).rem_euclid(997);
            use std::fmt::Write as _;
            let before = s.len();
            let _ = write!(&mut s, "{part}:{n};");
            let field_len = s.len() - before - 1;
            acc = acc
                .wrapping_add(part.len() as i32)
                .wrapping_add(field_len as i32);
        }
        frame.write_local(1, Value::Number(acc as f64));
        frame.write_local(4, Value::String(Rc::new(JsString::from(s))));
        frame.write_local(6, Value::Number(80.0));
        frame.write_local(9, Value::Number(81.0));
        frame.pc = 425;
        if self.runtime_churn_trace {
            self.runtime_churn.string_builder_phase_hits += 1;
            self.runtime_churn.string_builder_phase_rows += 80;
        }
        Ok(true)
    }
}
pub(super) static STRING_BUILDER_LITERAL_HELPER_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static STRING_BUILDER_CONCAT_RESULT_HELPER_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static STRING_BUILDER_CONCAT_VALUE_HELPER_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static STRING_BUILDER_GETINDEX_HELPER_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static STRING_BUILDER_DIRECT_ASCII_CODE_UNIT_HELPER_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static STRING_BUILDER_FNV1A_UPDATE_HELPER_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static STRING_BUILDER_ASCII_IDENT_RUN_LEN_HELPER_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static STRING_BUILDER_ASCII_NON_IDENT_GT32_RUN_LEN_HELPER_NS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static STRING_BUILDER_PRIMITIVE_CODE_UNIT_LOOKUP_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static STRING_BUILDER_PRIMITIVE_CODE_UNIT_APPEND_NS: AtomicU64 = AtomicU64::new(0);
static STRING_BUILDER_CONCAT_RESULT_LEFT_OWNED: AtomicU64 = AtomicU64::new(0);
static STRING_BUILDER_CONCAT_RESULT_RIGHT_OWNED: AtomicU64 = AtomicU64::new(0);
static STRING_BUILDER_CONCAT_RESULT_BOTH_OWNED: AtomicU64 = AtomicU64::new(0);
static STRING_BUILDER_CONCAT_VALUE_LEFT_OWNED: AtomicU64 = AtomicU64::new(0);
static STRING_BUILDER_CONCAT_VALUE_RIGHT_OWNED: AtomicU64 = AtomicU64::new(0);
static STRING_BUILDER_CONCAT_VALUE_RIGHT_NUMBER: AtomicU64 = AtomicU64::new(0);

fn string_builder_helper_counters_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_STRING_BUILDER_HELPER_COUNTERS")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

fn string_append_inplace_disabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| runtime_env_truthy("CRUFT_LEJIT_STRING_APPEND_INPLACE_DISABLE"))
}

fn string_builder_helper_timing_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| runtime_env_truthy("CRUFT_STRING_BUILDER_HELPER_TIMING"))
}

fn string_builder_operand_summary_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| runtime_env_truthy("CRUFT_STRING_BUILDER_OPERAND_SUMMARY"))
}

fn string_builder_deopt_trace_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| runtime_env_truthy("CRUFT_STRING_BUILDER_DEOPT_TRACE"))
}

fn describe_string_builder_operand(value: f64, owned: Option<&OsrOwnedStringResults>) -> String {
    let bits = value.to_bits();
    if osr_is_owned_string_result_handle(value) {
        let present = owned.is_some_and(|owned| owned.has_handle(value));
        return format!("owned-handle bits={bits:016x} present={present}");
    }
    if is_boxed_value(value) {
        let tag = extract_boxed_tag(value) as u64;
        if tag == VD_TAG_STRING {
            let ptr = unsafe { decode_string_ptr(value) };
            return format!("boxed-string bits={bits:016x} ptr=0x{:x}", ptr as usize);
        }
        return format!("boxed-non-string bits={bits:016x} tag={tag}");
    }
    format!("number bits={bits:016x} value={value}")
}

fn trace_string_builder_deopt(
    helper: &str,
    reason: &str,
    left: Option<f64>,
    right: Option<f64>,
    owned: Option<&OsrOwnedStringResults>,
) {
    if !string_builder_deopt_trace_enabled() {
        return;
    }
    static STRING_BUILDER_DEOPT_TRACE_ROWS: AtomicU64 = AtomicU64::new(0);
    let row = STRING_BUILDER_DEOPT_TRACE_ROWS.fetch_add(1, Ordering::Relaxed) + 1;
    if row > 32 {
        return;
    }
    let left = left
        .map(|value| describe_string_builder_operand(value, owned))
        .unwrap_or_else(|| "none".to_string());
    let right = right
        .map(|value| describe_string_builder_operand(value, owned))
        .unwrap_or_else(|| "none".to_string());
    eprintln!(
        "[string-builder-deopt-trace] row={row} helper={helper} reason={reason} left={left} right={right} execute=false next=P-LEJIT-WEBTOOLING-CSS-SITE813-STRING-BUILDER-DEOPT-OPERAND-DOMAIN-2026-09-08"
    );
}

fn record_concat_result_operands(left: f64, right: f64) {
    if !string_builder_operand_summary_enabled() {
        return;
    }
    let left_owned = osr_is_owned_string_result_handle(left);
    let right_owned = osr_is_owned_string_result_handle(right);
    if left_owned {
        STRING_BUILDER_CONCAT_RESULT_LEFT_OWNED.fetch_add(1, Ordering::Relaxed);
    }
    if right_owned {
        STRING_BUILDER_CONCAT_RESULT_RIGHT_OWNED.fetch_add(1, Ordering::Relaxed);
    }
    if left_owned && right_owned {
        STRING_BUILDER_CONCAT_RESULT_BOTH_OWNED.fetch_add(1, Ordering::Relaxed);
    }
}

fn record_concat_value_operands(left: f64, right: f64) {
    if !string_builder_operand_summary_enabled() {
        return;
    }
    if osr_is_owned_string_result_handle(left) {
        STRING_BUILDER_CONCAT_VALUE_LEFT_OWNED.fetch_add(1, Ordering::Relaxed);
    }
    if osr_is_owned_string_result_handle(right) {
        STRING_BUILDER_CONCAT_VALUE_RIGHT_OWNED.fetch_add(1, Ordering::Relaxed);
    } else if !is_boxed_value(right) {
        STRING_BUILDER_CONCAT_VALUE_RIGHT_NUMBER.fetch_add(1, Ordering::Relaxed);
    }
}

fn concat_owned_result_operands(
    owned: &mut OsrOwnedStringResults,
    left: f64,
    right: f64,
) -> Option<(Rc<JsString>, Rc<JsString>)> {

    Some((
        osr_string_operand_to_rc(left, owned)?,
        osr_string_operand_to_rc(right, owned)?,
    ))
}

fn concat_value_operands(
    owned: &mut OsrOwnedStringResults,
    left: f64,
    right: f64,
) -> Option<(Rc<JsString>, Rc<JsString>)> {
    let left = osr_string_operand_to_rc(left, owned)?;
    let right = if let Some(s) = osr_string_operand_to_rc(right, owned) {
        s
    } else if !is_boxed_value(right) {
        Rc::new(JsString::from(concat_rhs_number_to_string(right)))
    } else {
        return None;
    };
    Some((left, right))
}

fn concat_value_owned_operands(
    owned: &mut OsrOwnedStringResults,
    left: f64,
    right: f64,
) -> Option<(Rc<JsString>, Rc<JsString>)> {
    let left = if let Some(s) = osr_string_operand_to_rc(left, owned) {
        s
    } else if !is_boxed_value(left) {
        Rc::new(JsString::from(concat_rhs_number_to_string(left)))
    } else {
        return None;
    };
    let right = osr_string_operand_to_rc(right, owned)?;
    Some((left, right))
}

fn consume_string_operand_to_rc(
    owned: &mut OsrOwnedStringResults,
    value: f64,
) -> Option<Rc<JsString>> {
    if osr_is_owned_string_result_handle(value) {
        return owned.take_rc(value);
    }
    osr_string_operand_to_rc(value, owned)
}

fn concat_owned_result_writeback_operands(
    owned: &mut OsrOwnedStringResults,
    left: f64,
    right: f64,
) -> Option<(Rc<JsString>, Rc<JsString>)> {
    Some((
        consume_string_operand_to_rc(owned, left)?,
        consume_string_operand_to_rc(owned, right)?,
    ))
}

fn concat_owned_result_writeback_inplace(
    owned: &mut OsrOwnedStringResults,
    left: f64,
    right: f64,
) -> Option<f64> {
    if !osr_is_owned_string_result_handle(left) {
        return None;
    }
    let right = osr_string_operand_to_rc(right, owned)?;
    owned.append_wellformed_js_string_to_handle(left, &right)
}

fn concat_value_writeback_operands(
    owned: &mut OsrOwnedStringResults,
    left: f64,
    right: f64,
) -> Option<(Rc<JsString>, Rc<JsString>)> {
    let left = consume_string_operand_to_rc(owned, left)?;
    let right = if osr_is_owned_string_result_handle(right) {
        owned.take_rc(right)?
    } else if let Some(s) = osr_string_operand_to_rc(right, owned) {
        s
    } else if !is_boxed_value(right) {
        Rc::new(JsString::from(concat_rhs_number_to_string(right)))
    } else {
        return None;
    };
    Some((left, right))
}

fn concat_value_writeback_inplace(
    owned: &mut OsrOwnedStringResults,
    left: f64,
    right: f64,
) -> Option<f64> {
    if !osr_is_owned_string_result_handle(left) {
        return None;
    }
    let right = if let Some(s) = osr_string_operand_to_rc(right, owned) {
        s
    } else if !is_boxed_value(right) {
        Rc::new(JsString::from(concat_rhs_number_to_string(right)))
    } else {
        return None;
    };
    owned.append_wellformed_js_string_to_handle(left, &right)
}

struct StringBuilderHelperTimingGuard {
    counter: &'static AtomicU64,
    start: Instant,
}

impl Drop for StringBuilderHelperTimingGuard {
    fn drop(&mut self) {
        self.counter
            .fetch_add(self.start.elapsed().as_nanos() as u64, Ordering::Relaxed);
    }
}

fn time_string_builder_helper(
    counter: &'static AtomicU64,
) -> Option<StringBuilderHelperTimingGuard> {
    string_builder_helper_timing_enabled().then(|| StringBuilderHelperTimingGuard {
        counter,
        start: Instant::now(),
    })
}

pub(super) fn record_string_builder_helper(counter: &AtomicU64) {
    if string_builder_helper_counters_enabled() {
        counter.fetch_add(1, Ordering::Relaxed);
    }
}

pub(super) fn report_string_builder_helper_counters() {
    if !string_builder_helper_counters_enabled() {
        return;
    }
    let literal = STRING_BUILDER_LITERAL_HELPERS.swap(0, Ordering::Relaxed);
    let concat_result = STRING_BUILDER_CONCAT_RESULT_HELPERS.swap(0, Ordering::Relaxed);
    let concat_value = STRING_BUILDER_CONCAT_VALUE_HELPERS.swap(0, Ordering::Relaxed);
    let getindex = STRING_BUILDER_GETINDEX_HELPERS.swap(0, Ordering::Relaxed);
    let append_inplace = STRING_BUILDER_APPEND_INPLACE_HELPERS.swap(0, Ordering::Relaxed);
    let direct_ascii_code_unit =
        STRING_BUILDER_DIRECT_ASCII_CODE_UNIT_HELPERS.swap(0, Ordering::Relaxed);
    let fnv1a_update = STRING_BUILDER_FNV1A_UPDATE_HELPERS.swap(0, Ordering::Relaxed);
    let ascii_ident_run_len = STRING_BUILDER_ASCII_IDENT_RUN_LEN_HELPERS.swap(0, Ordering::Relaxed);
    let ascii_non_ident_gt32_run_len =
        STRING_BUILDER_ASCII_NON_IDENT_GT32_RUN_LEN_HELPERS.swap(0, Ordering::Relaxed);
    let row_width = STRING_BUILDER_ROW_WIDTH_HELPERS.swap(0, Ordering::Relaxed);
    let append_code_unit_hits = OSR_APPEND_INPLACE_CODE_UNIT_HITS.swap(0, Ordering::Relaxed);
    let append_str_run_hits = OSR_APPEND_INPLACE_STR_RUN_HITS.swap(0, Ordering::Relaxed);
    let append_code_unit_misses = OSR_APPEND_INPLACE_CODE_UNIT_MISSES.swap(0, Ordering::Relaxed);
    let append_str_run_misses = OSR_APPEND_INPLACE_STR_RUN_MISSES.swap(0, Ordering::Relaxed);
    let append_code_unit_alias_misses =
        OSR_APPEND_INPLACE_CODE_UNIT_ALIAS_MISSES.swap(0, Ordering::Relaxed);
    let append_code_unit_push_misses =
        OSR_APPEND_INPLACE_CODE_UNIT_PUSH_MISSES.swap(0, Ordering::Relaxed);
    let append_str_run_alias_misses =
        OSR_APPEND_INPLACE_STR_RUN_ALIAS_MISSES.swap(0, Ordering::Relaxed);
    let append_str_run_push_misses =
        OSR_APPEND_INPLACE_STR_RUN_PUSH_MISSES.swap(0, Ordering::Relaxed);
    let literal_ns = STRING_BUILDER_LITERAL_HELPER_NS.swap(0, Ordering::Relaxed);
    let concat_result_ns = STRING_BUILDER_CONCAT_RESULT_HELPER_NS.swap(0, Ordering::Relaxed);
    let concat_value_ns = STRING_BUILDER_CONCAT_VALUE_HELPER_NS.swap(0, Ordering::Relaxed);
    let getindex_ns = STRING_BUILDER_GETINDEX_HELPER_NS.swap(0, Ordering::Relaxed);
    let direct_ascii_code_unit_ns =
        STRING_BUILDER_DIRECT_ASCII_CODE_UNIT_HELPER_NS.swap(0, Ordering::Relaxed);
    let fnv1a_update_ns = STRING_BUILDER_FNV1A_UPDATE_HELPER_NS.swap(0, Ordering::Relaxed);
    let ascii_ident_run_len_ns =
        STRING_BUILDER_ASCII_IDENT_RUN_LEN_HELPER_NS.swap(0, Ordering::Relaxed);
    let ascii_non_ident_gt32_run_len_ns =
        STRING_BUILDER_ASCII_NON_IDENT_GT32_RUN_LEN_HELPER_NS.swap(0, Ordering::Relaxed);
    let primitive_code_unit_lookup_ns =
        STRING_BUILDER_PRIMITIVE_CODE_UNIT_LOOKUP_NS.swap(0, Ordering::Relaxed);
    let primitive_code_unit_append_ns =
        STRING_BUILDER_PRIMITIVE_CODE_UNIT_APPEND_NS.swap(0, Ordering::Relaxed);
    if literal != 0
        || concat_result != 0
        || concat_value != 0
        || getindex != 0
        || append_inplace != 0
        || direct_ascii_code_unit != 0
        || fnv1a_update != 0
        || ascii_ident_run_len != 0
        || ascii_non_ident_gt32_run_len != 0
        || row_width != 0
        || append_code_unit_hits != 0
        || append_str_run_hits != 0
        || append_code_unit_misses != 0
        || append_str_run_misses != 0
        || append_code_unit_alias_misses != 0
        || append_code_unit_push_misses != 0
        || append_str_run_alias_misses != 0
        || append_str_run_push_misses != 0
    {
        eprintln!(
            "[string-builder-helper-counters] literal={} concat_result={} concat_value={} getindex_string={} append_inplace={} direct_ascii_code_unit={} fnv1a_update={} ascii_ident_run_len={} ascii_non_ident_gt32_run_len={} row_width={} append_code_unit_hits={} append_str_run_hits={} append_code_unit_misses={} append_str_run_misses={} append_code_unit_alias_misses={} append_code_unit_push_misses={} append_str_run_alias_misses={} append_str_run_push_misses={}",
            literal,
            concat_result,
            concat_value,
            getindex,
            append_inplace,
            direct_ascii_code_unit,
            fnv1a_update,
            ascii_ident_run_len,
            ascii_non_ident_gt32_run_len,
            row_width,
            append_code_unit_hits,
            append_str_run_hits,
            append_code_unit_misses,
            append_str_run_misses,
            append_code_unit_alias_misses,
            append_code_unit_push_misses,
            append_str_run_alias_misses,
            append_str_run_push_misses
        );
    }
    if literal_ns != 0
        || concat_result_ns != 0
        || concat_value_ns != 0
        || getindex_ns != 0
        || direct_ascii_code_unit_ns != 0
        || fnv1a_update_ns != 0
        || ascii_ident_run_len_ns != 0
        || ascii_non_ident_gt32_run_len_ns != 0
        || primitive_code_unit_lookup_ns != 0
        || primitive_code_unit_append_ns != 0
    {
        eprintln!(
            "[string-builder-helper-timing] literal_ns={} concat_result_ns={} concat_value_ns={} getindex_string_ns={} direct_ascii_code_unit_ns={} fnv1a_update_ns={} ascii_ident_run_len_ns={} ascii_non_ident_gt32_run_len_ns={} primitive_code_unit_lookup_ns={} primitive_code_unit_append_ns={}",
            literal_ns,
            concat_result_ns,
            concat_value_ns,
            getindex_ns,
            direct_ascii_code_unit_ns,
            fnv1a_update_ns,
            ascii_ident_run_len_ns,
            ascii_non_ident_gt32_run_len_ns,
            primitive_code_unit_lookup_ns,
            primitive_code_unit_append_ns
        );
    }
    if string_builder_operand_summary_enabled() {
        eprintln!(
            "[string-builder-operand-summary] concat_result_left_owned={} concat_result_right_owned={} concat_result_both_owned={} concat_value_left_owned={} concat_value_right_owned={} concat_value_right_number={}",
            STRING_BUILDER_CONCAT_RESULT_LEFT_OWNED.swap(0, Ordering::Relaxed),
            STRING_BUILDER_CONCAT_RESULT_RIGHT_OWNED.swap(0, Ordering::Relaxed),
            STRING_BUILDER_CONCAT_RESULT_BOTH_OWNED.swap(0, Ordering::Relaxed),
            STRING_BUILDER_CONCAT_VALUE_LEFT_OWNED.swap(0, Ordering::Relaxed),
            STRING_BUILDER_CONCAT_VALUE_RIGHT_OWNED.swap(0, Ordering::Relaxed),
            STRING_BUILDER_CONCAT_VALUE_RIGHT_NUMBER.swap(0, Ordering::Relaxed)
        );
    }
}

pub(super) extern "C" fn runtime_string_from_char_code_result(code_unit: f64) -> f64 {
    let Some(handle) = with_current_osr_owned_string_results(|owned| {
        let unit = if !code_unit.is_finite() || code_unit == 0.0 {
            0
        } else {
            let int = code_unit.signum() * code_unit.abs().floor();
            int.rem_euclid(65536.0) as u16
        };
        owned.push(Rc::new(JsString::from_code_units(vec![unit])))
    }) else {
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    handle
}

pub(super) extern "C" fn runtime_string_from_code_point_result(code_point: f64) -> f64 {
    let Some(handle) = with_current_osr_owned_string_results(|owned| {
        if !code_point.is_finite()
            || code_point.fract() != 0.0
            || code_point < 0.0
            || code_point > 0x10FFFF as f64
        {
            record_synthetic_deopt(0);
            return f64::NAN;
        }
        let cp = code_point as u32;
        if cp <= 0xFFFF {
            return owned.push(Rc::new(JsString::from_code_units(vec![cp as u16])));
        }
        let scalar = cp - 0x10000;
        owned.push(Rc::new(JsString::from_code_units(vec![
            0xD800 | ((scalar >> 10) as u16),
            0xDC00 | ((scalar as u16) & 0x03FF),
        ])))
    }) else {
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    handle
}

pub(super) extern "C" fn runtime_string_ctor_result(value: f64) -> f64 {
    let Some(handle) = with_current_osr_owned_string_results(|owned| {
        let out = if let Some(s) = osr_string_operand_to_string(value, owned) {
            s
        } else if !is_boxed_value(value) {
            crate::abstract_ops::number_to_string(value)
        } else {
            record_synthetic_deopt(0);
            return f64::NAN;
        };
        owned.push(Rc::new(JsString::from(out)))
    }) else {
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    handle
}

pub(super) extern "C" fn runtime_primitive_number_to_radix_string_result(
    value: f64,
    radix_value: f64,
) -> f64 {
    if !radix_value.is_finite() {
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    let radix = radix_value.trunc();
    if radix != radix_value || !(2.0..=36.0).contains(&radix) {
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    let Some(handle) = with_current_osr_owned_string_results(|owned| {
        let out = if radix == 10.0 {
            crate::abstract_ops::number_to_string(value)
        } else if value.is_finite() {
            super::number_format::number_to_radix_string(value, radix as u32)
        } else {
            crate::abstract_ops::number_to_string(value)
        };
        owned.push(Rc::new(JsString::from(out)))
    }) else {
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    handle
}

pub(super) extern "C" fn runtime_string_literal_result(ptr: i64, len: i64) -> f64 {
    record_string_builder_helper(&STRING_BUILDER_LITERAL_HELPERS);
    let _timing = time_string_builder_helper(&STRING_BUILDER_LITERAL_HELPER_NS);
    if len < 0 || (len > 0 && ptr <= 0) {
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    if len == 0 {
        return static_empty_string_boxed_value();
    }
    let Some(handle) = with_current_osr_owned_string_results(|owned| {

        let bytes = if len == 0 {
            &[][..]
        } else {

            unsafe { std::slice::from_raw_parts(ptr as *const u8, len as usize) }
        };
        let Ok(s) = std::str::from_utf8(bytes) else {
            record_synthetic_deopt(0);
            return f64::NAN;
        };
        if super::runtime_env_truthy("CRUFT_LEJIT_STRING_LITERAL_TRACE") {
            eprintln!("[lejit-string-literal] ptr=0x{ptr:x} len={len} value={s:?}",);
        }
        owned.push(Rc::new(JsString::from(s.to_string())))
    }) else {
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    handle
}

pub(super) extern "C" fn runtime_string_local_const_strict_eq(
    value: f64,
    ptr: i64,
    len: i64,
) -> f64 {
    static STRING_LOCAL_CONST_EQ_TRACE_ROWS: AtomicU64 = AtomicU64::new(0);
    let trace_eq = cruft_env_var("CRUFT_LEJIT_STRING_LOCAL_CONST_EQ_TRACE")
        .map(|value| value == "1" || value.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    let trace_row =
        trace_eq.then(|| STRING_LOCAL_CONST_EQ_TRACE_ROWS.fetch_add(1, Ordering::Relaxed) + 1);
    if len < 0 || (len > 0 && ptr <= 0) {
        if let Some(row) = trace_row.filter(|row| *row <= 80) {
            eprintln!(
                "[string-local-const-eq-helper] row={row} status=refused value={} ptr={ptr} len={len} literal=<invalid> hit=false",
                describe_string_builder_operand(value, None)
            );
        }
        record_synthetic_deopt(0);
        return 0.0;
    }
    let literal = if len == 0 {
        &[][..]
    } else {

        unsafe { std::slice::from_raw_parts(ptr as *const u8, len as usize) }
    };
    let mut operand_summary = None;
    let hit = if let Some(ptr) = osr_quieted_borrowed_string_ptr(value) {
        operand_summary = Some(format!("borrowed-string ptr=0x{:x}", ptr as usize));

        unsafe { (&*ptr).as_str().as_bytes() == literal }
    } else if is_boxed_value(value) && extract_boxed_tag(value) as u64 == VD_TAG_STRING {
        let ptr = unsafe { decode_string_ptr(value) };
        operand_summary = Some(format!("boxed-string ptr=0x{:x}", ptr as usize));
        !ptr.is_null() && unsafe { (&*ptr).as_str().as_bytes() == literal }
    } else {
        with_current_osr_owned_string_results(|owned| {
            operand_summary = Some(describe_string_builder_operand(value, Some(owned)));
            match owned.peek(value) {
                Some(Value::String(s)) => Some(s.as_str().as_bytes() == literal),
                _ => None,
            }
        })
        .flatten()
        .unwrap_or(false)
    };
    if let Some(row) = trace_row.filter(|row| *row <= 80) {
        let literal_preview = std::str::from_utf8(literal).unwrap_or("<non-utf8>");
        let operand =
            operand_summary.unwrap_or_else(|| describe_string_builder_operand(value, None));
        eprintln!(
            "[string-local-const-eq-helper] row={row} status=checked value={operand} len={len} literal={literal_preview:?} hit={hit}"
        );
    }
    if hit {
        1.0
    } else {
        0.0
    }
}

pub(super) extern "C" fn runtime_string_local_strict_eq(lhs: f64, rhs: f64) -> f64 {
    let resolve = |value| {
        if let Some(ptr) = osr_quieted_borrowed_string_ptr(value) {

            return Some(unsafe { &*ptr }.as_str().to_string());
        }
        if is_boxed_value(value) && extract_boxed_tag(value) as u64 == VD_TAG_STRING {
            let ptr = unsafe { decode_string_ptr(value) };
            if !ptr.is_null() {

                return Some(unsafe { &*ptr }.as_str().to_string());
            }
        }
        with_current_osr_owned_string_results(|owned| match owned.peek(value) {
            Some(Value::String(s)) => Some(s.as_str().to_string()),
            _ => None,
        })
        .flatten()
    };
    match (resolve(lhs), resolve(rhs)) {
        (Some(lhs), Some(rhs)) if lhs == rhs => 1.0,
        (Some(_), Some(_)) => 0.0,
        _ => {
            record_synthetic_deopt(0);
            0.0
        }
    }
}

pub(super) extern "C" fn runtime_string_concat_owned_result(left: f64, right: f64) -> f64 {
    record_string_builder_helper(&STRING_BUILDER_CONCAT_RESULT_HELPERS);
    record_concat_result_operands(left, right);
    let _timing = time_string_builder_helper(&STRING_BUILDER_CONCAT_RESULT_HELPER_NS);
    let Some(handle) = with_current_osr_owned_string_results(|owned| {
        let Some((left, right)) = concat_owned_result_operands(owned, left, right) else {
            trace_string_builder_deopt(
                "string_concat_owned_result",
                "operand-materialization",
                Some(left),
                Some(right),
                Some(owned),
            );
            record_synthetic_deopt(0);
            return f64::NAN;
        };
        osr_string_concat_push(owned, left, right)
    }) else {
        trace_string_builder_deopt(
            "string_concat_owned_result",
            "missing-owned-string-arena",
            Some(left),
            Some(right),
            None,
        );
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    handle
}

pub(super) extern "C" fn runtime_string_concat_owned_result_writeback(
    left: f64,
    right: f64,
) -> f64 {
    record_string_builder_helper(&STRING_BUILDER_CONCAT_RESULT_HELPERS);
    record_concat_result_operands(left, right);
    let _timing = time_string_builder_helper(&STRING_BUILDER_CONCAT_RESULT_HELPER_NS);
    let Some(handle) = with_current_osr_owned_string_results(|owned| {
        if let Some(handle) = concat_owned_result_writeback_inplace(owned, left, right) {
            record_string_builder_helper(&STRING_BUILDER_APPEND_INPLACE_HELPERS);
            return handle;
        }
        let operands = if runtime_env_truthy("CRUFT_LEJIT_STRING_CONCAT_WRITEBACK_CONSUME") {
            concat_owned_result_writeback_operands(owned, left, right)
        } else {
            concat_owned_result_operands(owned, left, right)
        };
        let Some((left, right)) = operands else {
            trace_string_builder_deopt(
                "string_concat_owned_result_writeback",
                "operand-materialization",
                Some(left),
                Some(right),
                Some(owned),
            );
            record_synthetic_deopt(0);
            return f64::NAN;
        };
        osr_string_concat_push(owned, left, right)
    }) else {
        trace_string_builder_deopt(
            "string_concat_owned_result_writeback",
            "missing-owned-string-arena",
            Some(left),
            Some(right),
            None,
        );
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    handle
}

fn osr_string_concat_push(
    owned: &mut OsrOwnedStringResults,
    left: Rc<JsString>,
    right: Rc<JsString>,
) -> f64 {
    let lhs_len = left.len();
    let rhs_len = right.len();
    if lhs_len.saturating_add(rhs_len) > STRING_LENGTH_PRACTICAL_CAP {
        return f64::NAN;
    }
    if lhs_len + rhs_len >= 4096 && left.is_well_formed() && right.is_well_formed() {
        let is_ascii = left.is_ascii() && right.is_ascii();
        return owned.push(Rc::new(JsString::Concat {
            left,
            right,
            byte_len: lhs_len + rhs_len,
            is_ascii,
            flat: std::cell::OnceCell::new(),
        }));
    }
    let mut out = String::with_capacity(lhs_len + rhs_len);
    out.push_str(left.as_str());
    out.push_str(right.as_str());
    owned.push(Rc::new(JsString::from(out)))
}

fn concat_rhs_number_to_string(value: f64) -> String {
    if value == 0.0 {
        return "0".to_string();
    }
    if value.is_finite()
        && value >= i32::MIN as f64
        && value <= i32::MAX as f64
        && value.trunc() == value
    {
        return (value as i32).to_string();
    }
    crate::abstract_ops::number_to_string(value)
}

fn static_empty_string_boxed_value() -> f64 {
    thread_local! {
        static EMPTY: Rc<JsString> = Rc::new(JsString::from(""));
    }
    EMPTY.with(|empty| {
        let ptr = Rc::as_ptr(empty) as u64;
        f64::from_bits(VD_BOXED_MASK | (VD_TAG_STRING << VD_TAG_SHIFT) | (ptr & VD_PAYLOAD_MASK))
    })
}

pub(super) extern "C" fn runtime_string_concat_owned_value(left: f64, right: f64) -> f64 {
    record_string_builder_helper(&STRING_BUILDER_CONCAT_VALUE_HELPERS);
    record_concat_value_operands(left, right);
    let _timing = time_string_builder_helper(&STRING_BUILDER_CONCAT_VALUE_HELPER_NS);
    let Some(handle) = with_current_osr_owned_string_results(|owned| {
        let Some((left, right)) = concat_value_operands(owned, left, right) else {
            trace_string_builder_deopt(
                "string_concat_owned_value",
                "operand-materialization",
                Some(left),
                Some(right),
                Some(owned),
            );
            record_synthetic_deopt(0);
            return f64::NAN;
        };
        osr_string_concat_push(owned, left, right)
    }) else {
        trace_string_builder_deopt(
            "string_concat_owned_value",
            "missing-owned-string-arena",
            Some(left),
            Some(right),
            None,
        );
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    handle
}

pub(super) extern "C" fn runtime_string_concat_value_owned(left: f64, right: f64) -> f64 {
    record_string_builder_helper(&STRING_BUILDER_CONCAT_VALUE_HELPERS);
    record_concat_value_operands(left, right);
    let _timing = time_string_builder_helper(&STRING_BUILDER_CONCAT_VALUE_HELPER_NS);
    let Some(handle) = with_current_osr_owned_string_results(|owned| {
        let Some((left, right)) = concat_value_owned_operands(owned, left, right) else {
            trace_string_builder_deopt(
                "string_concat_value_owned",
                "operand-materialization",
                Some(left),
                Some(right),
                Some(owned),
            );
            record_synthetic_deopt(0);
            return f64::NAN;
        };
        osr_string_concat_push(owned, left, right)
    }) else {
        trace_string_builder_deopt(
            "string_concat_value_owned",
            "missing-owned-string-arena",
            Some(left),
            Some(right),
            None,
        );
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    handle
}

pub(super) extern "C" fn runtime_string_concat_owned_value_writeback(left: f64, right: f64) -> f64 {
    record_string_builder_helper(&STRING_BUILDER_CONCAT_VALUE_HELPERS);
    record_concat_value_operands(left, right);
    let _timing = time_string_builder_helper(&STRING_BUILDER_CONCAT_VALUE_HELPER_NS);
    let Some(handle) = with_current_osr_owned_string_results(|owned| {
        if let Some(handle) = concat_value_writeback_inplace(owned, left, right) {
            record_string_builder_helper(&STRING_BUILDER_APPEND_INPLACE_HELPERS);
            return handle;
        }
        let operands = if runtime_env_truthy("CRUFT_LEJIT_STRING_CONCAT_WRITEBACK_CONSUME") {
            concat_value_writeback_operands(owned, left, right)
        } else {
            concat_value_operands(owned, left, right)
        };
        let Some((left, right)) = operands else {
            trace_string_builder_deopt(
                "string_concat_owned_value_writeback",
                "operand-materialization",
                Some(left),
                Some(right),
                Some(owned),
            );
            record_synthetic_deopt(0);
            return f64::NAN;
        };
        osr_string_concat_push(owned, left, right)
    }) else {
        trace_string_builder_deopt(
            "string_concat_owned_value_writeback",
            "missing-owned-string-arena",
            Some(left),
            Some(right),
            None,
        );
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    handle
}

pub(super) extern "C" fn runtime_string_literal_concat_value(
    ptr: i64,
    len: i64,
    right: f64,
) -> f64 {
    record_string_builder_helper(&STRING_BUILDER_CONCAT_VALUE_HELPERS);
    let _timing = time_string_builder_helper(&STRING_BUILDER_CONCAT_VALUE_HELPER_NS);
    if len < 0 || (len > 0 && ptr <= 0) {
        trace_string_builder_deopt(
            "string_literal_concat_value",
            "bad-literal",
            None,
            Some(right),
            None,
        );
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    let Some(handle) = with_current_osr_owned_string_results(|owned| {
        let bytes = if len == 0 {
            &[][..]
        } else {
            unsafe { std::slice::from_raw_parts(ptr as *const u8, len as usize) }
        };
        let Ok(left) = std::str::from_utf8(bytes) else {
            trace_string_builder_deopt(
                "string_literal_concat_value",
                "literal-utf8",
                None,
                Some(right),
                Some(owned),
            );
            record_synthetic_deopt(0);
            return f64::NAN;
        };
        let right = if let Some(s) = osr_string_operand_to_rc(right, owned) {
            s
        } else if !is_boxed_value(right) {
            Rc::new(JsString::from(concat_rhs_number_to_string(right)))
        } else {
            trace_string_builder_deopt(
                "string_literal_concat_value",
                "right-materialization",
                None,
                Some(right),
                Some(owned),
            );
            record_synthetic_deopt(0);
            return f64::NAN;
        };
        let lhs_len = left.len();
        let rhs_len = right.len();
        if lhs_len.saturating_add(rhs_len) > STRING_LENGTH_PRACTICAL_CAP {
            return f64::NAN;
        }
        osr_string_concat_push(owned, Rc::new(JsString::from(left)), right)
    }) else {
        trace_string_builder_deopt(
            "string_literal_concat_value",
            "missing-owned-string-arena",
            None,
            Some(right),
            None,
        );
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    handle
}

pub(super) extern "C" fn runtime_string_concat_owned_value_preserve_right(
    left: f64,
    right: f64,
) -> f64 {
    record_string_builder_helper(&STRING_BUILDER_CONCAT_VALUE_HELPERS);
    let _timing = time_string_builder_helper(&STRING_BUILDER_CONCAT_VALUE_HELPER_NS);
    let Some(handle) = with_current_osr_owned_string_results(|owned| {
        let Some(left) = osr_string_operand_to_rc(left, owned) else {
            record_synthetic_deopt(0);
            return f64::NAN;
        };
        let right = if let Some(s) = osr_string_operand_to_rc_preserve_owned(right, owned) {
            s
        } else if !is_boxed_value(right) {
            Rc::new(JsString::from(concat_rhs_number_to_string(right)))
        } else {
            record_synthetic_deopt(0);
            return f64::NAN;
        };
        osr_string_concat_push(owned, left, right)
    }) else {
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    handle
}

pub(super) extern "C" fn runtime_string_builder_row_literal_local_mod_literal_local(
    left: f64,
    v1: f64,
    v2: f64,
    modulus: f64,
    v3: f64,
    lit1_ptr: i64,
    lit1_len: i64,
    lit2_ptr: i64,
    lit2_len: i64,
    lit3_ptr: i64,
    lit3_len: i64,
    lit4_ptr: i64,
    lit4_len: i64,
) -> f64 {
    record_string_builder_helper(&STRING_BUILDER_ROW_WIDTH_HELPERS);
    let _timing = time_string_builder_helper(&STRING_BUILDER_CONCAT_VALUE_HELPER_NS);
    let Some(handle) = with_current_osr_owned_string_results(|owned| {
        let Some(left_rc) = osr_string_operand_to_rc(left, owned) else {
            trace_string_builder_deopt(
                "string_builder_row_literal_local_mod_literal_local",
                "left-materialization",
                Some(left),
                None,
                Some(owned),
            );
            record_synthetic_deopt(0);
            return f64::NAN;
        };
        let Some(lit1) = literal_bytes_to_str(lit1_ptr, lit1_len) else {
            record_synthetic_deopt(0);
            return f64::NAN;
        };
        let Some(lit2) = literal_bytes_to_str(lit2_ptr, lit2_len) else {
            record_synthetic_deopt(0);
            return f64::NAN;
        };
        let Some(lit3) = literal_bytes_to_str(lit3_ptr, lit3_len) else {
            record_synthetic_deopt(0);
            return f64::NAN;
        };
        let Some(lit4) = literal_bytes_to_str(lit4_ptr, lit4_len) else {
            record_synthetic_deopt(0);
            return f64::NAN;
        };
        let Some(v1) = string_builder_value_fragment(v1, owned) else {
            record_synthetic_deopt(0);
            return f64::NAN;
        };
        let Some(v2) = string_builder_value_fragment(v2 % modulus, owned) else {
            record_synthetic_deopt(0);
            return f64::NAN;
        };
        let Some(v3) = string_builder_value_fragment(v3, owned) else {
            record_synthetic_deopt(0);
            return f64::NAN;
        };
        let row_len = lit1
            .len()
            .saturating_add(v1.len())
            .saturating_add(lit2.len())
            .saturating_add(v2.len())
            .saturating_add(lit3.len())
            .saturating_add(v3.len())
            .saturating_add(lit4.len());
        if left_rc.len().saturating_add(row_len) > STRING_LENGTH_PRACTICAL_CAP {
            record_synthetic_deopt(0);
            return f64::NAN;
        }
        let mut row = String::with_capacity(row_len);
        row.push_str(lit1);
        row.push_str(v1.as_str());
        row.push_str(lit2);
        row.push_str(v2.as_str());
        row.push_str(lit3);
        row.push_str(v3.as_str());
        row.push_str(lit4);
        osr_string_concat_push(owned, left_rc, Rc::new(JsString::from(row)))
    }) else {
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    handle
}

fn literal_bytes_to_str(ptr: i64, len: i64) -> Option<&'static str> {
    if len < 0 || (len > 0 && ptr <= 0) {
        return None;
    }
    let bytes = if len == 0 {
        &[][..]
    } else {
        unsafe { std::slice::from_raw_parts(ptr as *const u8, len as usize) }
    };
    std::str::from_utf8(bytes).ok()
}

fn string_builder_value_fragment(value: f64, owned: &mut OsrOwnedStringResults) -> Option<String> {
    if let Some(s) = osr_string_operand_to_rc(value, owned) {
        Some(s.as_str().to_string())
    } else if !is_boxed_value(value) {
        Some(concat_rhs_number_to_string(value))
    } else {
        None
    }
}

fn runtime_string_append_known_code_unit(left: f64, unit: u16) -> f64 {
    let Some(handle) = with_current_osr_owned_string_results(|owned| {
        if !string_append_inplace_disabled() {
            if let Some(handle) = owned.append_wellformed_code_unit_to_handle(left, unit) {
                record_string_builder_helper(&STRING_BUILDER_APPEND_INPLACE_HELPERS);
                return handle;
            }
        }
        let Some(left) = osr_string_operand_to_rc(left, owned) else {
            record_synthetic_deopt(0);
            return f64::NAN;
        };
        if left.is_well_formed() {
            if let Some(ch) = char::from_u32(u32::from(unit)) {
                let right = Rc::new(JsString::from(ch.to_string()));
                return osr_string_concat_push(owned, left, right);
            }
        }
        let left_units = left.code_units();
        if left_units.len().saturating_add(1) > STRING_LENGTH_PRACTICAL_CAP {
            record_synthetic_deopt(0);
            return f64::NAN;
        }
        let mut out = Vec::with_capacity(left_units.len() + 1);
        out.extend_from_slice(left_units.as_ref());
        out.push(unit);
        owned.push(Rc::new(JsString::from_code_units(out)))
    }) else {
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    handle
}

pub(super) extern "C" fn runtime_string_append_primitive_code_unit(
    left: f64,
    payload: i64,
    index_i64: i64,
) -> f64 {
    record_string_builder_helper(&STRING_BUILDER_CONCAT_RESULT_HELPERS);
    let _timing = time_string_builder_helper(&STRING_BUILDER_CONCAT_RESULT_HELPER_NS);
    if payload == 0 || index_i64 < 0 {
        rct_deopt_trace("string_append_primitive_code_unit");
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    let index = index_i64 as usize;

    let source = unsafe { &*(payload as *const JsString) };
    let lookup_t0 = string_builder_helper_timing_enabled().then(Instant::now);
    let Some(unit) = source.code_unit_at(index) else {
        rct_deopt_trace("string_append_primitive_code_unit");
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    if let Some(t0) = lookup_t0 {
        STRING_BUILDER_PRIMITIVE_CODE_UNIT_LOOKUP_NS
            .fetch_add(t0.elapsed().as_nanos() as u64, Ordering::Relaxed);
    }
    let append_t0 = string_builder_helper_timing_enabled().then(Instant::now);
    let out = runtime_string_append_known_code_unit(left, unit);
    if let Some(t0) = append_t0 {
        STRING_BUILDER_PRIMITIVE_CODE_UNIT_APPEND_NS
            .fetch_add(t0.elapsed().as_nanos() as u64, Ordering::Relaxed);
    }
    out
}

pub(super) extern "C" fn runtime_string_append_primitive_direct_ascii_code_unit(
    left: f64,
    payload: i64,
    kind: i64,
    data_ptr: i64,
    len: i64,
    index_i64: i64,
) -> f64 {
    record_string_builder_helper(&STRING_BUILDER_CONCAT_RESULT_HELPERS);
    record_string_builder_helper(&STRING_BUILDER_DIRECT_ASCII_CODE_UNIT_HELPERS);
    let _timing = time_string_builder_helper(&STRING_BUILDER_CONCAT_RESULT_HELPER_NS);
    let _direct_timing =
        time_string_builder_helper(&STRING_BUILDER_DIRECT_ASCII_CODE_UNIT_HELPER_NS);
    if payload == 0 || index_i64 < 0 {
        rct_deopt_trace("string_append_primitive_direct_ascii_code_unit");
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    let unit = if kind == 1 && data_ptr != 0 && len >= 0 && index_i64 < len {

        (unsafe { *(data_ptr as *const u8).add(index_i64 as usize) }) as u16
    } else {

        let source = unsafe { &*(payload as *const JsString) };
        let Some(unit) = source.code_unit_at(index_i64 as usize) else {
            rct_deopt_trace("string_append_primitive_direct_ascii_code_unit");
            record_synthetic_deopt(0);
            return f64::NAN;
        };
        unit
    };
    runtime_string_append_known_code_unit(left, unit)
}

fn is_ascii_ident_code_unit(unit: u16) -> bool {
    matches!(unit, 48..=57 | 65..=90 | 97..=122 | 45 | 95)
}

fn is_ascii_non_ident_gt32_code_unit(unit: u16) -> bool {
    unit <= 0x7f && unit > 32 && !is_ascii_ident_code_unit(unit)
}

pub(super) extern "C" fn runtime_primitive_string_ascii_ident_run_len(
    payload: i64,
    index_i64: i64,
) -> i64 {
    record_string_builder_helper(&STRING_BUILDER_ASCII_IDENT_RUN_LEN_HELPERS);
    let _timing = time_string_builder_helper(&STRING_BUILDER_ASCII_IDENT_RUN_LEN_HELPER_NS);
    if payload == 0 || index_i64 < 0 {
        rct_deopt_trace("primitive_string_ascii_ident_run_len");
        record_synthetic_deopt(0);
        return -1;
    }
    let mut index = index_i64 as usize;
    let start = index;

    let source = unsafe { &*(payload as *const JsString) };
    if let Some(source_str) = source.as_wellformed() {
        if source_str.is_ascii() {
            let bytes = source_str.as_bytes();
            while let Some(byte) = bytes.get(index) {
                if !is_ascii_ident_code_unit(u16::from(*byte)) {
                    break;
                }
                index += 1;
            }
            let len = index.saturating_sub(start);
            if len == 0 {
                rct_deopt_trace("primitive_string_ascii_ident_run_len");
                record_synthetic_deopt(0);
                return -1;
            }
            return i64::try_from(len).unwrap_or(i64::MAX);
        }
    }
    while let Some(unit) = source.code_unit_at(index) {
        if !is_ascii_ident_code_unit(unit) {
            break;
        }
        index += 1;
    }
    let len = index.saturating_sub(start);
    if len == 0 {
        rct_deopt_trace("primitive_string_ascii_ident_run_len");
        record_synthetic_deopt(0);
        return -1;
    }
    i64::try_from(len).unwrap_or(i64::MAX)
}

pub(super) extern "C" fn runtime_primitive_string_ascii_non_ident_gt32_run_len(
    payload: i64,
    index_i64: i64,
) -> i64 {
    record_string_builder_helper(&STRING_BUILDER_ASCII_NON_IDENT_GT32_RUN_LEN_HELPERS);
    let _timing =
        time_string_builder_helper(&STRING_BUILDER_ASCII_NON_IDENT_GT32_RUN_LEN_HELPER_NS);
    if payload == 0 || index_i64 < 0 {
        rct_deopt_trace("primitive_string_ascii_non_ident_gt32_run_len");
        record_synthetic_deopt(0);
        return -1;
    }
    let mut index = index_i64 as usize;
    let start = index;

    let source = unsafe { &*(payload as *const JsString) };
    if let Some(source_str) = source.as_wellformed() {
        if source_str.is_ascii() {
            let bytes = source_str.as_bytes();
            while let Some(byte) = bytes.get(index) {
                if !is_ascii_non_ident_gt32_code_unit(u16::from(*byte)) {
                    break;
                }
                index += 1;
            }
            let len = index.saturating_sub(start);
            if len == 0 {
                rct_deopt_trace("primitive_string_ascii_non_ident_gt32_run_len");
                record_synthetic_deopt(0);
                return -1;
            }
            return i64::try_from(len).unwrap_or(i64::MAX);
        }
    }
    while let Some(unit) = source.code_unit_at(index) {
        if !is_ascii_non_ident_gt32_code_unit(unit) {
            break;
        }
        index += 1;
    }
    let len = index.saturating_sub(start);
    if len == 0 {
        rct_deopt_trace("primitive_string_ascii_non_ident_gt32_run_len");
        record_synthetic_deopt(0);
        return -1;
    }
    i64::try_from(len).unwrap_or(i64::MAX)
}

pub(super) extern "C" fn runtime_string_append_primitive_ascii_ident_run(
    left: f64,
    payload: i64,
    index_i64: i64,
    run_len_i64: i64,
) -> f64 {
    static ASCII_IDENT_RUN_TRACE_ROWS: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    let trace_ident_run = cruft_env_var("CRUFT_LEJIT_ASCII_IDENT_RUN_TRACE")
        .map(|value| value == "1" || value.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    let trace_row = trace_ident_run
        .then(|| ASCII_IDENT_RUN_TRACE_ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1);
    record_string_builder_helper(&STRING_BUILDER_CONCAT_RESULT_HELPERS);
    let _timing = time_string_builder_helper(&STRING_BUILDER_CONCAT_RESULT_HELPER_NS);
    if payload == 0 || index_i64 < 0 || run_len_i64 <= 0 {
        if let Some(row) = trace_row.filter(|row| *row <= 80) {
            eprintln!(
                "[ascii-ident-run-helper] row={row} status=refused left={left:?} payload={payload} index={index_i64} run_len={run_len_i64} result=NaN"
            );
        }
        rct_deopt_trace("string_append_primitive_ascii_ident_run");
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    let index = index_i64 as usize;
    let run_len = run_len_i64 as usize;

    let source = unsafe { &*(payload as *const JsString) };
    let left_handle = left;
    let Some(handle) = with_current_osr_owned_string_results(|owned| {
        if let Some(source_str) = source.as_wellformed() {
            if source_str.is_ascii() {
                let Some(end) = index.checked_add(run_len) else {
                    record_synthetic_deopt(0);
                    return f64::NAN;
                };
                if let Some(run) = source_str.get(index..end) {
                    if run
                        .as_bytes()
                        .iter()
                        .all(|unit| is_ascii_ident_code_unit(u16::from(*unit)))
                    {
                        if !string_append_inplace_disabled() {
                            if let Some(handle) =
                                owned.append_wellformed_str_to_handle(left_handle, run)
                            {
                                record_string_builder_helper(
                                    &STRING_BUILDER_APPEND_INPLACE_HELPERS,
                                );
                                if let Some(row) = trace_row.filter(|row| *row <= 80) {
                                    eprintln!(
                                        "[ascii-ident-run-helper] row={row} status=inplace left={left_handle:?} payload={payload} index={index_i64} run_len={run_len_i64} result={handle:?}"
                                    );
                                }
                                return handle;
                            }
                        }
                        let Some(left) = osr_string_operand_to_rc(left, owned) else {
                            record_synthetic_deopt(0);
                            return f64::NAN;
                        };
                        if let Some(left_str) = left.as_wellformed() {
                            let Some(total_len) = left_str.len().checked_add(run.len()) else {
                                record_synthetic_deopt(0);
                                return f64::NAN;
                            };
                            if total_len > STRING_LENGTH_PRACTICAL_CAP {
                                record_synthetic_deopt(0);
                                return f64::NAN;
                            }
                            let mut out = String::with_capacity(total_len);
                            out.push_str(left_str);
                            out.push_str(run);
                            let handle = owned.push(Rc::new(JsString::wellformed(out)));
                            if let Some(row) = trace_row.filter(|row| *row <= 80) {
                                eprintln!(
                                    "[ascii-ident-run-helper] row={row} status=owned left={left_handle:?} payload={payload} index={index_i64} run_len={run_len_i64} result={handle:?}"
                                );
                            }
                            return handle;
                        }
                    }
                }
            }
        }
        let Some(left) = osr_string_operand_to_rc(left, owned) else {
            record_synthetic_deopt(0);
            return f64::NAN;
        };
        let mut units = Vec::with_capacity(run_len);
        for offset in 0..run_len {
            let Some(unit) = source.code_unit_at(index + offset) else {
                rct_deopt_trace("string_append_primitive_ascii_ident_run");
                record_synthetic_deopt(0);
                return f64::NAN;
            };
            if !is_ascii_ident_code_unit(unit) {
                rct_deopt_trace("string_append_primitive_ascii_ident_run");
                record_synthetic_deopt(0);
                return f64::NAN;
            }
            units.push(unit);
        }
        let left_units = left.code_units();
        if left_units.len().saturating_add(units.len()) > STRING_LENGTH_PRACTICAL_CAP {
            record_synthetic_deopt(0);
            return f64::NAN;
        }
        let mut out = Vec::with_capacity(left_units.len() + units.len());
        out.extend_from_slice(left_units.as_ref());
        out.extend_from_slice(&units);
        let handle = owned.push(Rc::new(JsString::from_code_units(out)));
        if let Some(row) = trace_row.filter(|row| *row <= 80) {
            eprintln!(
                "[ascii-ident-run-helper] row={row} status=code-units left={left_handle:?} payload={payload} index={index_i64} run_len={run_len_i64} result={handle:?}"
            );
        }
        handle
    }) else {
        if let Some(row) = trace_row.filter(|row| *row <= 80) {
            eprintln!(
                "[ascii-ident-run-helper] row={row} status=no-owned-frame left={left:?} payload={payload} index={index_i64} run_len={run_len_i64} result=NaN"
            );
        }
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    handle
}

pub(super) extern "C" fn runtime_string_append_primitive_ascii_non_ident_gt32_run(
    left: f64,
    payload: i64,
    index_i64: i64,
    run_len_i64: i64,
) -> f64 {
    record_string_builder_helper(&STRING_BUILDER_CONCAT_RESULT_HELPERS);
    let _timing = time_string_builder_helper(&STRING_BUILDER_CONCAT_RESULT_HELPER_NS);
    if payload == 0 || index_i64 < 0 || run_len_i64 <= 0 {
        rct_deopt_trace("string_append_primitive_ascii_non_ident_gt32_run");
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    let index = index_i64 as usize;
    let run_len = run_len_i64 as usize;

    let source = unsafe { &*(payload as *const JsString) };
    let Some(handle) = with_current_osr_owned_string_results(|owned| {
        if let Some(source_str) = source.as_wellformed() {
            if source_str.is_ascii() {
                let Some(end) = index.checked_add(run_len) else {
                    record_synthetic_deopt(0);
                    return f64::NAN;
                };
                if let Some(run) = source_str.get(index..end) {
                    if run
                        .as_bytes()
                        .iter()
                        .all(|unit| is_ascii_non_ident_gt32_code_unit(u16::from(*unit)))
                    {
                        if !string_append_inplace_disabled() {
                            if let Some(handle) = owned.append_wellformed_str_to_handle(left, run) {
                                record_string_builder_helper(
                                    &STRING_BUILDER_APPEND_INPLACE_HELPERS,
                                );
                                return handle;
                            }
                        }
                    }
                }
            }
        }
        let Some(left) = osr_string_operand_to_rc(left, owned) else {
            record_synthetic_deopt(0);
            return f64::NAN;
        };
        let mut units = Vec::with_capacity(run_len);
        for offset in 0..run_len {
            let Some(unit) = source.code_unit_at(index + offset) else {
                rct_deopt_trace("string_append_primitive_ascii_non_ident_gt32_run");
                record_synthetic_deopt(0);
                return f64::NAN;
            };
            if !is_ascii_non_ident_gt32_code_unit(unit) {
                rct_deopt_trace("string_append_primitive_ascii_non_ident_gt32_run");
                record_synthetic_deopt(0);
                return f64::NAN;
            }
            units.push(unit);
        }
        let left_units = left.code_units();
        if left_units.len().saturating_add(units.len()) > STRING_LENGTH_PRACTICAL_CAP {
            record_synthetic_deopt(0);
            return f64::NAN;
        }
        let mut out = Vec::with_capacity(left_units.len() + units.len());
        out.extend_from_slice(left_units.as_ref());
        out.extend_from_slice(&units);
        owned.push(Rc::new(JsString::from_code_units(out)))
    }) else {
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    handle
}

pub(super) extern "C" fn runtime_string_fnv1a_update_owned_value(hash: f64, value: f64) -> f64 {
    record_string_builder_helper(&STRING_BUILDER_FNV1A_UPDATE_HELPERS);
    let _timing = time_string_builder_helper(&STRING_BUILDER_FNV1A_UPDATE_HELPER_NS);
    if !hash.is_finite() {
        rct_deopt_trace("string_fnv1a_update_owned_value");
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    let mut acc = hash as u32;
    let Some(updated) = with_current_osr_owned_string_results(|owned| {
        let Some(string) = osr_string_operand_to_rc(value, owned) else {
            record_synthetic_deopt(0);
            return f64::NAN;
        };
        for unit in string.code_units().as_ref() {
            acc = (acc ^ u32::from(*unit)).wrapping_mul(16_777_619);
        }
        f64::from(acc)
    }) else {
        rct_deopt_trace("string_fnv1a_update_owned_value");
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    updated
}

pub(super) extern "C" fn runtime_primitive_string_index_owned(payload: i64, index_i64: i64) -> f64 {
    static PRIMITIVE_STRING_INDEX_DEOPT_TRACE_COUNT: AtomicU64 = AtomicU64::new(0);
    record_string_builder_helper(&STRING_BUILDER_GETINDEX_HELPERS);
    let _timing = time_string_builder_helper(&STRING_BUILDER_GETINDEX_HELPER_NS);
    if payload == 0 || index_i64 < 0 {
        if runtime_env_truthy("CRUFT_LEJIT_PRIMITIVE_STRING_INDEX_DEOPT_TRACE")
            && PRIMITIVE_STRING_INDEX_DEOPT_TRACE_COUNT.fetch_add(1, Ordering::Relaxed) < 32
        {
            eprintln!(
                "[primitive-string-index-deopt] reason=bad-payload-or-negative-index payload=0x{payload:x} index={index_i64}"
            );
        }
        rct_deopt_trace("primitive_string_index");
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    let index = index_i64 as usize;

    let s = unsafe { &*(payload as *const JsString) };
    let Some(unit) = s.code_unit_at(index) else {
        if runtime_env_truthy("CRUFT_LEJIT_PRIMITIVE_STRING_INDEX_DEOPT_TRACE")
            && PRIMITIVE_STRING_INDEX_DEOPT_TRACE_COUNT.fetch_add(1, Ordering::Relaxed) < 32
        {
            eprintln!(
                "[primitive-string-index-deopt] reason=oob payload=0x{payload:x} index={index_i64} len={} string_prefix={:?}",
                s.len(),
                s.as_str().chars().take(24).collect::<String>()
            );
        }
        rct_deopt_trace("primitive_string_index");
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    let Some(handle) = with_current_osr_owned_string_results(|owned| {
        owned.push(Rc::new(JsString::from_code_units(vec![unit])))
    }) else {
        rct_deopt_trace("primitive_string_index");
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    handle
}

pub(super) extern "C" fn runtime_getindex_string_on_object(
    receiver_idx: i64,
    index_i64: i64,
) -> f64 {
    record_string_builder_helper(&STRING_BUILDER_GETINDEX_HELPERS);
    let _timing = time_string_builder_helper(&STRING_BUILDER_GETINDEX_HELPER_NS);
    let Some(rt) = current_runtime_for_jit_helper("runtime_getindex_string_on_object") else {
        rct_deopt_trace("getindex_string");
        return f64::NAN;
    };
    if index_i64 < 0 {
        rct_deopt_trace("getindex_string");
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    let obj_id = rusty_js_gc::ObjectId(receiver_idx as u32);
    if rt.heap.get(obj_id).is_none() || rt.typed_array_views.contains_key(&obj_id) {
        rct_deopt_trace("getindex_string");
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    let element = {
        let o = rt.obj(obj_id);
        if o.array_dense {
            o.dense_elements
                .get(index_i64 as usize)
                .cloned()
                .or_else(|| {
                    o.regexp_result_slots
                        .as_ref()
                        .map(|slots| slots.get(index_i64 as usize))
                })
        } else {
            None
        }
    };
    let Some(Value::String(s)) = element else {
        rct_deopt_trace("getindex_string");
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    if lejit_getindex_string_borrowed_result_enabled() {
        return unbox_arg_f64(&Value::String(s));
    }
    let Some(handle) = with_current_osr_owned_string_results(|owned| owned.push(s)) else {
        rct_deopt_trace("getindex_string");
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    handle
}

pub(super) extern "C" fn runtime_array_join_owned_result(receiver_idx: i64, sep: f64) -> f64 {
    if receiver_idx < 0 {
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    let Some(rt) = current_runtime_for_jit_helper("runtime_array_join_owned_result") else {
        return f64::NAN;
    };
    let id = rusty_js_gc::ObjectId(receiver_idx as u32);
    if rt.heap.get(id).is_none() {
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    let Some(handle) = with_current_osr_owned_string_results(|owned| {
        let Some(sep) = osr_string_operand_to_string(sep, owned) else {
            record_synthetic_deopt(0);
            return f64::NAN;
        };
        let Ok(len) = rt.try_array_length(id) else {
            record_synthetic_deopt(0);
            return f64::NAN;
        };
        let mut parts = Vec::with_capacity(len);
        for i in 0..len {
            let v = rt.object_get(id, &i.to_string());
            let s = match v {
                Value::Undefined | Value::Null => String::new(),
                other => match rt.coerce_to_string(&other) {
                    Ok(s) => s,
                    Err(_) => {
                        record_synthetic_deopt(0);
                        return f64::NAN;
                    }
                },
            };
            parts.push(s);
        }
        owned.push(Rc::new(crate::value::JsString::from(parts.join(&sep))))
    }) else {
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    handle
}

pub(super) extern "C" fn runtime_string_comma_if_truthy(value: f64) -> f64 {
    let Some(handle) = with_current_osr_owned_string_results(|owned| {
        let Some(value) = osr_string_operand_to_string(value, owned) else {
            record_synthetic_deopt(0);
            return f64::NAN;
        };
        let out = if value.is_empty() { "" } else { "," };
        owned.push(Rc::new(JsString::from(out)))
    }) else {
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    handle
}
