use super::{
    cruft_env_var_os, record_synthetic_deopt,
    string_utils::{string_direct_byte_value_view, STRING_LENGTH_PRACTICAL_CAP},
    RuntimeError,
};
use crate::value::{ObjectRef, Value};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;

pub(super) static OSR_APPEND_INPLACE_CODE_UNIT_HITS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_APPEND_INPLACE_STR_RUN_HITS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_APPEND_INPLACE_CODE_UNIT_MISSES: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_APPEND_INPLACE_STR_RUN_MISSES: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_APPEND_INPLACE_CODE_UNIT_ALIAS_MISSES: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_APPEND_INPLACE_CODE_UNIT_PUSH_MISSES: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_APPEND_INPLACE_STR_RUN_ALIAS_MISSES: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_APPEND_INPLACE_STR_RUN_PUSH_MISSES: AtomicU64 = AtomicU64::new(0);

fn osr_append_inplace_counter_enabled() -> bool {
    cruft_env_var_os("CRUFT_STRING_BUILDER_HELPER_COUNTERS").is_some()
}

fn osr_owned_string_trace_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| cruft_env_var_os("CRUFT_OSR_OWNED_STRING_TRACE").is_some())
}

fn osr_owned_string_arena_trace_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| cruft_env_var_os("CRUFT_OSR_OWNED_STRING_ARENA_TRACE").is_some())
}

pub fn jit_compatible_int_arg(v: &Value) -> bool {
    match v {
        Value::Number(f) => {
            f.is_finite() && f.fract() == 0.0 && *f >= i64::MIN as f64 && *f <= i64::MAX as f64
        }
        _ => false,
    }
}

pub fn unbox_int_arg(v: &Value) -> i64 {
    match v {
        Value::Number(f) => *f as i64,
        _ => 0,
    }
}

pub fn captured_nonnegative_u32_number(value: &Value) -> Option<u32> {
    let Value::Number(number) = *value else {
        return None;
    };
    if !number.is_finite() || number.fract() != 0.0 || number < 0.0 || number > u32::MAX as f64 {
        return None;
    }
    Some(number as u32)
}

pub fn jit_compatible_arg(v: &Value) -> bool {
    match v {
        Value::Number(f) => {
            f.is_finite() && f.fract() == 0.0 && *f >= i64::MIN as f64 && *f <= i64::MAX as f64
        }
        _ => false,
    }
}

pub fn unbox_int64(v: &Value) -> Result<i64, RuntimeError> {
    match v {
        Value::Number(f) => {
            if f.is_finite() && f.fract() == 0.0 && *f >= i64::MIN as f64 && *f <= i64::MAX as f64 {
                Ok(*f as i64)
            } else {
                Err(RuntimeError::TypeError(format!(
                    "typed-i64 op: operand {} is not an integer-valued Number",
                    f
                )))
            }
        }
        Value::Boolean(b) => Ok(if *b { 1 } else { 0 }),
        other => Err(RuntimeError::TypeError(format!(
            "typed-i64 op: operand is not a Number ({:?})",
            other
        ))),
    }
}

#[derive(Clone)]
pub(super) enum NumericPredicateValue {
    Number(f64),
    Boolean(bool),
    Object(ObjectRef),
    Undefined,
}

impl NumericPredicateValue {
    pub(super) fn truthy(&self) -> bool {
        match self {
            NumericPredicateValue::Number(n) => *n != 0.0 && !n.is_nan(),
            NumericPredicateValue::Boolean(b) => *b,
            NumericPredicateValue::Object(_) => true,
            NumericPredicateValue::Undefined => false,
        }
    }
}

pub fn unbox_arg(v: &Value) -> i64 {
    match v {
        Value::Number(f) => *f as i64,
        Value::Object(id) => id.0 as i64,
        _ => 0,
    }
}

pub const VD_BOXED_MASK: u64 = 0xFFF0_0000_0000_0000;
pub const VD_TAG_SHIFT: u32 = 48;
pub const VD_PAYLOAD_MASK: u64 = 0x0000_FFFF_FFFF_FFFF;
pub const VD_TAG_STRING: u64 = 2;
pub(super) const VD_TAG_OSR_STRING_RESULT: u64 = 8;

pub(super) const VD_TAG_ENTRY_STRING_RETURN: u64 = 9;

pub fn unbox_arg_f64(v: &Value) -> f64 {
    match v {
        Value::Number(n) => {

            if n.is_nan() {
                f64::NAN
            } else {
                *n
            }
        }
        Value::Object(id) => f64::from_bits(id.0 as u64),
        Value::Boolean(b) => {
            if *b {
                1.0
            } else {
                0.0
            }
        }
        Value::String(s) => {

            let ptr = Rc::as_ptr(s) as u64;
            f64::from_bits(
                VD_BOXED_MASK | (VD_TAG_STRING << VD_TAG_SHIFT) | (ptr & VD_PAYLOAD_MASK),
            )
        }
        _ => 0.0,
    }
}

#[inline]
pub fn is_boxed_value(f: f64) -> bool {
    let bits = f.to_bits();
    bits & VD_BOXED_MASK == VD_BOXED_MASK && ((bits >> VD_TAG_SHIFT) & 0xF) != 0
}

#[inline]
pub fn extract_boxed_tag(f: f64) -> u8 {
    ((f.to_bits() >> VD_TAG_SHIFT) & 0xF) as u8
}

#[inline]
pub fn extract_boxed_payload(f: f64) -> u64 {
    f.to_bits() & VD_PAYLOAD_MASK
}

#[inline]
pub unsafe fn decode_string_ptr(f: f64) -> *const crate::value::JsString {
    extract_boxed_payload(f) as *const crate::value::JsString
}

#[inline]
pub(super) fn osr_quieted_borrowed_string_ptr(f: f64) -> Option<*const crate::value::JsString> {
    if is_boxed_value(f)
        && u64::from(extract_boxed_tag(f)) == (VD_TAG_STRING | VD_TAG_OSR_STRING_RESULT)
    {
        let ptr = extract_boxed_payload(f) as *const crate::value::JsString;
        return (!ptr.is_null()).then_some(ptr);
    }

    let bits = f.to_bits();
    if bits & VD_BOXED_MASK != 0 || bits == 0 {
        return None;
    }
    let ptr = bits as *const crate::value::JsString;
    (!ptr.is_null()).then_some(ptr)
}

pub(super) fn osr_quieted_borrowed_string_len(f: f64) -> Option<usize> {
    let ptr = osr_quieted_borrowed_string_ptr(f)?;

    Some(unsafe { (&*ptr).len() })
}

pub(super) fn osr_quieted_borrowed_string_eq_literal(f: f64, literal: &str) -> Option<bool> {
    let ptr = osr_quieted_borrowed_string_ptr(f)?;

    Some(unsafe { (&*ptr).as_str() == literal })
}

pub(super) fn osr_string_operand_to_rc(
    f: f64,
    owned: &mut OsrOwnedStringResults,
) -> Option<Rc<crate::value::JsString>> {
    if let Some(Value::String(s)) = owned.peek(f) {
        return Some(s.clone());
    }
    if !is_boxed_value(f) || extract_boxed_tag(f) as u64 != VD_TAG_STRING {
        return None;
    }
    let ptr = unsafe { decode_string_ptr(f) };
    if ptr.is_null() {
        return None;
    }
    Some(Rc::new(unsafe { &*ptr }.clone()))
}

pub(super) fn osr_string_operand_to_rc_preserve_owned(
    f: f64,
    owned: &mut OsrOwnedStringResults,
) -> Option<Rc<crate::value::JsString>> {
    if let Some(Value::String(s)) = owned.peek(f) {
        return Some(s.clone());
    }
    if !is_boxed_value(f) || extract_boxed_tag(f) as u64 != VD_TAG_STRING {
        return None;
    }
    let ptr = unsafe { decode_string_ptr(f) };
    if ptr.is_null() {
        return None;
    }
    Some(Rc::new(unsafe { &*ptr }.clone()))
}

pub(super) fn osr_string_operand_to_string(
    f: f64,
    owned: &mut OsrOwnedStringResults,
) -> Option<String> {
    if let Some(Value::String(s)) = owned.peek(f) {
        return Some(s.as_str().to_string());
    }
    if !is_boxed_value(f) || extract_boxed_tag(f) as u64 != VD_TAG_STRING {
        return None;
    }
    let ptr = unsafe { decode_string_ptr(f) };
    if ptr.is_null() {
        return None;
    }
    Some(unsafe { &*ptr }.as_str().to_string())
}

thread_local! {
    static CURRENT_OSR_OWNED_STRING_RESULTS: std::cell::Cell<usize> =
        const { std::cell::Cell::new(0) };
}

pub fn box_to_value(f: f64, snapshot: &Value) -> Value {
    match snapshot {
        Value::Number(_) => Value::Number(f),
        _ => snapshot.clone(),
    }
}

pub(super) struct OsrOwnedStringResults {
    scope_id: u64,
    strings: Vec<Option<Rc<crate::value::JsString>>>,
    entry_returns: Vec<Option<Rc<crate::value::JsString>>>,
    pushed_count: usize,
    pushed_total_len: usize,
    pushed_max_len: usize,
    pushed_zero_len_count: usize,
    pushed_small_len_count: usize,
    pushed_large_len_count: usize,
    taken_count: usize,
}

impl Default for OsrOwnedStringResults {
    fn default() -> Self {
        static NEXT_SCOPE_ID: AtomicU64 = AtomicU64::new(1);
        Self {
            scope_id: NEXT_SCOPE_ID.fetch_add(1, Ordering::Relaxed),
            strings: Vec::new(),
            entry_returns: Vec::new(),
            pushed_count: 0,
            pushed_total_len: 0,
            pushed_max_len: 0,
            pushed_zero_len_count: 0,
            pushed_small_len_count: 0,
            pushed_large_len_count: 0,
            taken_count: 0,
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(super) struct OsrOwnedStringKeyHandleBits(i64);

impl OsrOwnedStringKeyHandleBits {
    pub(super) fn from_raw(raw: i64) -> Self {
        Self(raw)
    }

    pub(super) fn raw(self) -> i64 {
        self.0
    }
}

impl OsrOwnedStringResults {
    pub(super) fn push(&mut self, s: Rc<crate::value::JsString>) -> f64 {
        let idx = self.strings.len();
        let len = s.len();
        self.pushed_count += 1;
        self.pushed_total_len = self.pushed_total_len.saturating_add(len);
        self.pushed_max_len = self.pushed_max_len.max(len);
        if len == 0 {
            self.pushed_zero_len_count += 1;
        } else if len <= 8 {
            self.pushed_small_len_count += 1;
        } else if len >= 4096 {
            self.pushed_large_len_count += 1;
        }
        self.strings.push(Some(s));
        let handle = osr_owned_string_result_handle(idx);
        if osr_owned_string_trace_enabled() {
            eprintln!(
                "[osr-owned-string] push idx={idx} handle-bits={:016x} tag={} payload={} len={len}",
                handle.to_bits(),
                extract_boxed_tag(handle),
                extract_boxed_payload(handle)
            );
        }
        if osr_owned_string_arena_trace_enabled() {
            eprintln!(
                "[osr-owned-string-arena] event=push scope={} arena={:p} idx={idx} handle-bits={:016x} len={len} slots={} next=P-LEJIT-KNUCLEOTIDE-CHECKSUM-DEOPT-SITE-SLOT-QUALIFIED-OWNED-STRING-MATERIALIZATION-2026-10-04",
                self.scope_id,
                self,
                handle.to_bits(),
                self.strings.len(),
            );
        }
        handle
    }

    pub(super) fn take(&mut self, f: f64) -> Option<Value> {
        let idx = osr_owned_string_result_index(f)?;
        let slot = self.strings.get_mut(idx)?;
        let taken = slot.take();
        if taken.is_some() {
            self.taken_count += 1;
        }
        if osr_owned_string_trace_enabled() {
            eprintln!(
                "[osr-owned-string] take idx={idx} handle-bits={:016x} present={}",
                f.to_bits(),
                taken.is_some()
            );
        }
        if osr_owned_string_arena_trace_enabled() {
            eprintln!(
                "[osr-owned-string-arena] event=take scope={} arena={:p} idx={idx} handle-bits={:016x} present={} slots={} next=P-LEJIT-KNUCLEOTIDE-CHECKSUM-DEOPT-SITE-SLOT-QUALIFIED-OWNED-STRING-MATERIALIZATION-2026-10-04",
                self.scope_id,
                self,
                f.to_bits(),
                taken.is_some(),
                self.strings.len(),
            );
        }
        taken.map(Value::String)
    }

    pub(super) fn finalize_entry_return(&mut self, f: f64) -> Option<f64> {
        let Value::String(value) = self.peek(f)? else {
            return None;
        };
        let idx = self.entry_returns.len();
        self.entry_returns.push(Some(value));
        Some(entry_string_return_handle(idx))
    }

    pub(super) fn take_entry_return(&mut self, f: f64) -> Option<Value> {
        let idx = entry_string_return_index(f)?;
        self.entry_returns.get_mut(idx)?.take().map(Value::String)
    }

    pub(super) fn take_rc(&mut self, f: f64) -> Option<Rc<crate::value::JsString>> {
        let idx = osr_owned_string_result_index(f)?;
        let slot = self.strings.get_mut(idx)?;
        let taken = slot.take();
        if taken.is_some() {
            self.taken_count += 1;
        }
        if osr_owned_string_arena_trace_enabled() {
            eprintln!(
                "[osr-owned-string-arena] event=take-rc scope={} arena={:p} idx={idx} handle-bits={:016x} present={} slots={} next=P-LEJIT-KNUCLEOTIDE-CHECKSUM-DEOPT-SITE-SLOT-QUALIFIED-OWNED-STRING-MATERIALIZATION-2026-10-04",
                self.scope_id,
                self,
                f.to_bits(),
                taken.is_some(),
                self.strings.len(),
            );
        }
        taken
    }

    pub(super) fn has_handle(&self, f: f64) -> bool {
        let Some(idx) = osr_owned_string_result_index(f) else {
            return false;
        };
        self.strings
            .get(idx)
            .and_then(|slot| slot.as_ref())
            .is_some()
    }

    pub(super) fn scope_id(&self) -> u64 {
        self.scope_id
    }

    pub(super) fn peek(&self, f: f64) -> Option<Value> {
        let idx = osr_owned_string_result_index(f)?;
        self.strings
            .get(idx)?
            .as_ref()
            .map(|s| Value::String(s.clone()))
    }

    pub(super) fn code_unit_at(&self, f: f64, index: usize) -> Option<u16> {
        let idx = osr_owned_string_result_index(f)?;
        self.strings.get(idx)?.as_ref()?.code_unit_at(index)
    }

    pub(super) fn direct_byte_view(&self, f: f64) -> Option<(*const u8, usize)> {
        let idx = osr_owned_string_result_index(f)?;
        let value = Value::String(self.strings.get(idx)?.as_ref()?.clone());
        string_direct_byte_value_view(&value)
    }

    pub(super) fn append_wellformed_code_unit_to_handle(
        &mut self,
        f: f64,
        unit: u16,
    ) -> Option<f64> {
        let idx = osr_owned_string_result_index(f)?;
        let s = self.strings.get_mut(idx)?.as_mut()?;
        if s.len().saturating_add(1) > STRING_LENGTH_PRACTICAL_CAP {
            return None;
        }
        let strong_count = Rc::strong_count(s);
        if strong_count != 1 {
            if osr_append_inplace_counter_enabled() {
                OSR_APPEND_INPLACE_CODE_UNIT_MISSES.fetch_add(1, Ordering::Relaxed);
                OSR_APPEND_INPLACE_CODE_UNIT_ALIAS_MISSES.fetch_add(1, Ordering::Relaxed);
            }
            trace_append_inplace_miss("code-unit", "alias", idx, s.len(), strong_count);
            return None;
        }
        let Some(s_mut) = Rc::get_mut(s) else {
            if osr_append_inplace_counter_enabled() {
                OSR_APPEND_INPLACE_CODE_UNIT_MISSES.fetch_add(1, Ordering::Relaxed);
                OSR_APPEND_INPLACE_CODE_UNIT_ALIAS_MISSES.fetch_add(1, Ordering::Relaxed);
            }
            trace_append_inplace_miss("code-unit", "get-mut", idx, s.len(), strong_count);
            return None;
        };
        let appended = s_mut.push_wellformed_code_unit(unit);
        if osr_append_inplace_counter_enabled() {
            if appended {
                OSR_APPEND_INPLACE_CODE_UNIT_HITS.fetch_add(1, Ordering::Relaxed);
            } else {
                OSR_APPEND_INPLACE_CODE_UNIT_MISSES.fetch_add(1, Ordering::Relaxed);
                OSR_APPEND_INPLACE_CODE_UNIT_PUSH_MISSES.fetch_add(1, Ordering::Relaxed);
            }
        }
        if !appended {
            trace_append_inplace_miss("code-unit", "push", idx, s.len(), strong_count);
        }
        appended.then_some(f)
    }

    pub(super) fn append_wellformed_str_to_handle(&mut self, f: f64, run: &str) -> Option<f64> {
        let idx = osr_owned_string_result_index(f)?;
        let s = self.strings.get_mut(idx)?.as_mut()?;
        if s.len().saturating_add(run.len()) > STRING_LENGTH_PRACTICAL_CAP {
            return None;
        }
        let strong_count = Rc::strong_count(s);
        if strong_count != 1 {
            if osr_append_inplace_counter_enabled() {
                OSR_APPEND_INPLACE_STR_RUN_MISSES.fetch_add(1, Ordering::Relaxed);
                OSR_APPEND_INPLACE_STR_RUN_ALIAS_MISSES.fetch_add(1, Ordering::Relaxed);
            }
            trace_append_inplace_miss("str-run", "alias", idx, s.len(), strong_count);
            return None;
        }
        let Some(s_mut) = Rc::get_mut(s) else {
            if osr_append_inplace_counter_enabled() {
                OSR_APPEND_INPLACE_STR_RUN_MISSES.fetch_add(1, Ordering::Relaxed);
                OSR_APPEND_INPLACE_STR_RUN_ALIAS_MISSES.fetch_add(1, Ordering::Relaxed);
            }
            trace_append_inplace_miss("str-run", "get-mut", idx, s.len(), strong_count);
            return None;
        };
        let appended = s_mut.push_wellformed_str(run);
        if osr_append_inplace_counter_enabled() {
            if appended {
                OSR_APPEND_INPLACE_STR_RUN_HITS.fetch_add(1, Ordering::Relaxed);
            } else {
                OSR_APPEND_INPLACE_STR_RUN_MISSES.fetch_add(1, Ordering::Relaxed);
                OSR_APPEND_INPLACE_STR_RUN_PUSH_MISSES.fetch_add(1, Ordering::Relaxed);
            }
        }
        if !appended {
            trace_append_inplace_miss("str-run", "push", idx, s.len(), strong_count);
        }
        appended.then_some(f)
    }

    pub(super) fn append_wellformed_js_string_to_handle(
        &mut self,
        f: f64,
        rhs: &crate::value::JsString,
    ) -> Option<f64> {
        let run = rhs.as_wellformed()?;
        self.append_wellformed_str_to_handle(f, run)
    }
}

fn trace_append_inplace_miss(
    kind: &str,
    reason: &str,
    idx: usize,
    len: usize,
    strong_count: usize,
) {
    if cruft_env_var_os("CRUFT_OSR_APPEND_INPLACE_MISS_TRACE").is_none() {
        return;
    }
    static ROWS: AtomicU64 = AtomicU64::new(0);
    let row = ROWS.fetch_add(1, Ordering::Relaxed) + 1;
    if row > 80 {
        return;
    }
    eprintln!(
        "[osr-append-inplace-miss] row={row} kind={kind} reason={reason} idx={idx} len={len} strong_count={strong_count}"
    );
}

impl Drop for OsrOwnedStringResults {
    fn drop(&mut self) {
        if cruft_env_var_os("CRUFT_OSR_OWNED_STRING_SUMMARY").is_none() || self.pushed_count == 0 {
            return;
        }
        let live_count = self.strings.iter().filter(|slot| slot.is_some()).count();
        eprintln!(
            "[osr-owned-string-summary] pushed={} taken={} live={} total_len={} max_len={} zero_len={} small_len_le8={} large_len_ge4096={}",
            self.pushed_count,
            self.taken_count,
            live_count,
            self.pushed_total_len,
            self.pushed_max_len,
            self.pushed_zero_len_count,
            self.pushed_small_len_count,
            self.pushed_large_len_count
        );
    }
}

fn osr_owned_string_result_handle(idx: usize) -> f64 {
    let payload = (idx as u64) & VD_PAYLOAD_MASK;
    f64::from_bits(VD_BOXED_MASK | (VD_TAG_OSR_STRING_RESULT << VD_TAG_SHIFT) | payload)
}

fn osr_owned_string_result_index(f: f64) -> Option<usize> {
    if !is_boxed_value(f) || extract_boxed_tag(f) as u64 != VD_TAG_OSR_STRING_RESULT {
        return None;
    }
    Some(extract_boxed_payload(f) as usize)
}

fn entry_string_return_handle(idx: usize) -> f64 {
    let payload = (idx as u64) & VD_PAYLOAD_MASK;
    f64::from_bits(VD_BOXED_MASK | (VD_TAG_ENTRY_STRING_RETURN << VD_TAG_SHIFT) | payload)
}

fn entry_string_return_index(f: f64) -> Option<usize> {
    if !is_boxed_value(f) || extract_boxed_tag(f) as u64 != VD_TAG_ENTRY_STRING_RETURN {
        return None;
    }
    Some(extract_boxed_payload(f) as usize)
}

pub(super) fn osr_is_owned_string_result_handle(f: f64) -> bool {
    osr_owned_string_result_index(f).is_some()
}

pub(super) fn box_to_value_with_owned_strings(
    f: f64,
    snapshot: &Value,
    owned_strings: &mut OsrOwnedStringResults,
) -> Value {
    if let Some(v) = owned_strings.take(f) {
        return v;
    }
    if is_boxed_value(f) && extract_boxed_tag(f) as u64 == VD_TAG_STRING {
        let ptr = unsafe { decode_string_ptr(f) };
        if !ptr.is_null() {

            return Value::String(Rc::new(unsafe { &*ptr }.clone()));
        }
    }
    box_to_value(f, snapshot)
}

pub(super) fn box_to_value_preview_with_owned_strings(
    f: f64,
    snapshot: &Value,
    owned_strings: &OsrOwnedStringResults,
) -> Value {
    if is_boxed_value(f) && extract_boxed_tag(f) as u64 == VD_TAG_STRING {
        let ptr = unsafe { decode_string_ptr(f) };
        if !ptr.is_null() {
            return Value::String(Rc::new(unsafe { &*ptr }.clone()));
        }
    }
    owned_strings
        .peek(f)
        .unwrap_or_else(|| box_to_value(f, snapshot))
}

pub(super) fn set_current_osr_owned_string_results(results: &mut OsrOwnedStringResults) {
    let _ = replace_current_osr_owned_string_results(results);
}

pub(super) fn replace_current_osr_owned_string_results(
    results: &mut OsrOwnedStringResults,
) -> usize {
    CURRENT_OSR_OWNED_STRING_RESULTS.with(|c| c.replace(results as *mut _ as usize))
}

pub(super) fn restore_current_osr_owned_string_results(previous: usize) {
    CURRENT_OSR_OWNED_STRING_RESULTS.with(|c| c.set(previous));
}

pub(super) fn clear_current_osr_owned_string_results() {
    CURRENT_OSR_OWNED_STRING_RESULTS.with(|c| c.set(0));
}

pub(super) fn with_current_osr_owned_string_results<R>(
    f: impl FnOnce(&mut OsrOwnedStringResults) -> R,
) -> Option<R> {
    CURRENT_OSR_OWNED_STRING_RESULTS.with(|c| {
        let ptr = c.get();
        if ptr == 0 {
            None
        } else {
            Some(f(unsafe { &mut *(ptr as *mut OsrOwnedStringResults) }))
        }
    })
}

pub(super) fn current_osr_owned_string_results_addr() -> Option<usize> {
    CURRENT_OSR_OWNED_STRING_RESULTS.with(|c| {
        let ptr = c.get();
        (ptr != 0).then_some(ptr)
    })
}

pub(super) fn register_osr_direct_map_storage_owned_key_handle(
    key: Rc<crate::value::JsString>,
    stable_producer_keyed_source_internalization: bool,
) -> Option<OsrOwnedStringKeyHandleBits> {
    with_current_osr_owned_string_results(|owned| {
        rusty_js_jit::record_forof_fastnext_map_storage_direct_owned_key_move_register();
        if stable_producer_keyed_source_internalization {
            rusty_js_jit::record_forof_fastnext_map_storage_stable_producer_keyed_source_internalization();
        }
        OsrOwnedStringKeyHandleBits(owned.push(key).to_bits() as i64)
    })
}

pub(super) fn runtime_regexp_exec_arg_to_jsstring(arg: f64) -> Option<Rc<crate::value::JsString>> {

    with_current_osr_owned_string_results(|owned| {
        if let Some(Value::String(rc)) = owned.peek(arg) {
            Some(rc)
        } else {
            regexp_exec_boxed_string_arg_to_rc(arg)
        }
    })
    .flatten()
}

fn regexp_exec_boxed_string_arg_to_rc(arg: f64) -> Option<Rc<crate::value::JsString>> {
    if !is_boxed_value(arg) || extract_boxed_tag(arg) as u64 != VD_TAG_STRING {
        return None;
    }
    let ptr = unsafe { decode_string_ptr(arg) };
    if ptr.is_null() {
        return None;
    }
    Some(Rc::new(unsafe { &*ptr }.clone()))
}

pub(super) extern "C" fn runtime_finalize_entry_owned_string_return(handle: f64) -> f64 {
    let finalized =
        with_current_osr_owned_string_results(|owned| owned.finalize_entry_return(handle))
            .flatten()
            .unwrap_or(f64::NAN);
    if cruft_env_var_os("CRUFT_LEJIT_OWNED_STRING_ENTRY_RETURN_TRACE").is_some() {
        eprintln!(
            "[lejit-owned-string-entry-return] phase=mint scratch=0x{:016x} final=0x{:016x} minted={}",
            handle.to_bits(),
            finalized.to_bits(),
            entry_string_return_index(finalized).is_some(),
        );
    }
    finalized
}

pub(super) extern "C" fn runtime_owned_string_result_len(handle: f64) -> f64 {
    let trace = osr_owned_string_trace_enabled();
    if let Some(len) = osr_quieted_borrowed_string_len(handle).map(|len| len as f64) {
        if trace {
            eprintln!(
                "[osr-owned-string] len quieted-borrowed-string hit handle-bits={:016x} len={}",
                handle.to_bits(),
                len
            );
        }
        return len;
    }
    if is_boxed_value(handle) && extract_boxed_tag(handle) as u64 == VD_TAG_STRING {
        let ptr = extract_boxed_payload(handle) as *const crate::value::JsString;
        if !ptr.is_null() {

            let len = unsafe { (&*ptr).len() as f64 };
            if trace {
                eprintln!(
                    "[osr-owned-string] len borrowed-string hit handle-bits={:016x} len={}",
                    handle.to_bits(),
                    len
                );
            }
            return len;
        }
    }
    let Some(len) = with_current_osr_owned_string_results(|owned| match owned.peek(handle) {
        Some(Value::String(s)) => Some(s.len() as f64),
        _ => None,
    })
    .flatten() else {
        if cruft_env_var_os("CRUFT_OSR_OWNED_STRING_LEN_MISS_TRACE").is_some() {
            static OWNED_STRING_LEN_MISS_TRACE_ROWS: AtomicU64 = AtomicU64::new(0);
            let row = OWNED_STRING_LEN_MISS_TRACE_ROWS.fetch_add(1, Ordering::Relaxed) + 1;
            if row <= 32 {
                let owned_present =
                    with_current_osr_owned_string_results(|owned| owned.has_handle(handle));
                eprintln!(
                    "[osr-owned-string-len-miss] row={row} handle-bits={:016x} owned-handle={} owned-present={:?} boxed={} tag={} payload={} execute=false next=P-LEJIT-WEBTOOLING-CSS-SITE813-STRING-LEN-OWNED-HANDLE-DOMAIN-2026-09-08",
                    handle.to_bits(),
                    osr_is_owned_string_result_handle(handle),
                    owned_present,
                    is_boxed_value(handle),
                    if is_boxed_value(handle) {
                        extract_boxed_tag(handle)
                    } else {
                        0
                    },
                    if is_boxed_value(handle) {
                        extract_boxed_payload(handle)
                    } else {
                        0
                    }
                );
            }
        }
        if trace {
            eprintln!(
                "[osr-owned-string] len miss handle-bits={:016x} boxed={} tag={} payload={}",
                handle.to_bits(),
                is_boxed_value(handle),
                if is_boxed_value(handle) {
                    extract_boxed_tag(handle)
                } else {
                    0
                },
                if is_boxed_value(handle) {
                    extract_boxed_payload(handle)
                } else {
                    0
                }
            );
        }
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    if trace {
        eprintln!(
            "[osr-owned-string] len hit handle-bits={:016x} len={}",
            handle.to_bits(),
            len
        );
    }
    len
}

pub(super) extern "C" fn runtime_owned_string_result_len_i64(handle: f64) -> i64 {
    let len = runtime_owned_string_result_len(handle);
    if len.is_finite() && len >= 0.0 {
        len as i64
    } else {
        -1
    }
}

pub(super) extern "C" fn runtime_owned_string_result_char_code_at(
    handle: f64,
    index_i64: i64,
) -> f64 {
    let trace = osr_owned_string_trace_enabled();
    if index_i64 < 0 {
        if trace {
            eprintln!(
                "[osr-owned-string] charcode miss handle-bits={:016x} index={} reason=negative-index",
                handle.to_bits(),
                index_i64
            );
        }
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    if let Some(ptr) = osr_quieted_borrowed_string_ptr(handle) {

        if let Some(unit) = unsafe { (&*ptr).code_unit_at(index_i64 as usize) } {
            let unit = unit as f64;
            if trace {
                eprintln!(
                    "[osr-owned-string] charcode quieted-borrowed-string hit handle-bits={:016x} index={} unit={}",
                    handle.to_bits(),
                    index_i64,
                    unit
                );
            }
            return unit;
        }
    }
    if is_boxed_value(handle) && extract_boxed_tag(handle) as u64 == VD_TAG_STRING {
        let ptr = extract_boxed_payload(handle) as *const crate::value::JsString;
        if !ptr.is_null() {

            if let Some(unit) = unsafe { (&*ptr).code_unit_at(index_i64 as usize) } {
                let unit = unit as f64;
                if trace {
                    eprintln!(
                        "[osr-owned-string] charcode borrowed-string hit handle-bits={:016x} index={} unit={}",
                        handle.to_bits(),
                        index_i64,
                        unit
                    );
                }
                return unit;
            }
        }
    }
    let Some(unit) = with_current_osr_owned_string_results(|owned| {
        owned
            .code_unit_at(handle, index_i64 as usize)
            .map(|unit| unit as f64)
    })
    .flatten() else {
        if trace {
            eprintln!(
                "[osr-owned-string] charcode miss handle-bits={:016x} boxed={} tag={} payload={} index={}",
                handle.to_bits(),
                is_boxed_value(handle),
                if is_boxed_value(handle) {
                    extract_boxed_tag(handle)
                } else {
                    0
                },
                if is_boxed_value(handle) {
                    extract_boxed_payload(handle)
                } else {
                    0
                },
                index_i64
            );
        }
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    if trace {
        eprintln!(
            "[osr-owned-string] charcode hit handle-bits={:016x} index={} unit={}",
            handle.to_bits(),
            index_i64,
            unit
        );
    }
    unit
}

pub(super) extern "C" fn runtime_owned_string_result_direct_data_ptr(handle: f64) -> i64 {
    if let Some(ptr) = osr_quieted_borrowed_string_ptr(handle) {

        return super::string_utils::direct_byte_view_for_js_string(unsafe { &*ptr })
            .map(|(ptr, _)| ptr as i64)
            .unwrap_or(0);
    }
    if is_boxed_value(handle) && extract_boxed_tag(handle) as u64 == VD_TAG_STRING {
        let payload = extract_boxed_payload(handle) as i64;
        return super::runtime_string_direct_data_ptr(payload);
    }
    with_current_osr_owned_string_results(|owned| {
        owned
            .direct_byte_view(handle)
            .map(|(ptr, _)| ptr as i64)
            .unwrap_or(0)
    })
    .unwrap_or(0)
}

pub(super) extern "C" fn runtime_owned_string_result_direct_len(handle: f64) -> i64 {
    if let Some(ptr) = osr_quieted_borrowed_string_ptr(handle) {

        return super::string_utils::direct_byte_view_for_js_string(unsafe { &*ptr })
            .map(|(_, len)| len as i64)
            .unwrap_or(0);
    }
    if is_boxed_value(handle) && extract_boxed_tag(handle) as u64 == VD_TAG_STRING {
        let payload = extract_boxed_payload(handle) as i64;
        return super::runtime_string_direct_len(payload);
    }
    with_current_osr_owned_string_results(|owned| {
        owned
            .direct_byte_view(handle)
            .map(|(_, len)| len as i64)
            .unwrap_or(0)
    })
    .unwrap_or(0)
}

pub(super) const CALL_DIRECT4_LANE_UNDEFINED: i64 = 0;
pub(super) const CALL_DIRECT4_LANE_NUMBER: i64 = 1;
pub(super) const CALL_DIRECT4_LANE_OBJECT: i64 = 2;
pub(super) const CALL_DIRECT4_LANE_OWNED_STRING: i64 = 3;
pub(super) const CALL_DIRECT4_LANE_NULL: i64 = 4;
pub(super) const CALL_DIRECT4_LANE_BOOLEAN: i64 = 5;

pub(super) fn call_direct4_lane_to_value(tag: i64, lane: f64) -> Option<Value> {
    match tag {
        CALL_DIRECT4_LANE_UNDEFINED => Some(Value::Undefined),
        CALL_DIRECT4_LANE_NUMBER => Some(Value::Number(lane)),
        CALL_DIRECT4_LANE_OBJECT => {
            let payload = lane.to_bits() as u32;
            Some(Value::Object(rusty_js_gc::ObjectId(payload)))
        }
        CALL_DIRECT4_LANE_OWNED_STRING => {
            with_current_osr_owned_string_results(|owned| owned.peek(lane)).flatten()
        }
        CALL_DIRECT4_LANE_NULL => Some(Value::Null),
        CALL_DIRECT4_LANE_BOOLEAN => Some(Value::Boolean(lane != 0.0)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::{JsString, Value};

    #[test]
    fn vd_number_encoding_unchanged_per_c2() {

        for n in [
            0.0_f64,
            -0.0,
            1.0,
            -1.0,
            1e100,
            -1e100,
            f64::INFINITY,
            f64::NEG_INFINITY,
        ] {
            let v = Value::Number(n);
            let encoded = unbox_arg_f64(&v);
            assert_eq!(
                encoded.to_bits(),
                n.to_bits(),
                "Number {n} encoding changed; bits {:x} vs {:x}",
                encoded.to_bits(),
                n.to_bits()
            );
            assert!(!is_boxed_value(encoded), "Number {n} mis-detected as boxed");
        }
        let nan_encoded = unbox_arg_f64(&Value::Number(f64::NAN));
        assert!(
            nan_encoded.is_nan(),
            "NaN canonicalization must produce a NaN"
        );
        assert!(
            !is_boxed_value(nan_encoded),
            "canonical NaN must not be detected as boxed"
        );
    }

    #[test]
    fn vd_object_encoding_unchanged_per_c3() {

        for id in [0u32, 1, 42, 1000, 1_000_000, 1_000_000_000] {
            let v = Value::Object(rusty_js_gc::ObjectId(id));
            let encoded = unbox_arg_f64(&v);
            assert_eq!(
                encoded.to_bits(),
                id as u64,
                "Object id={id} encoding changed"
            );
        }
    }

    #[test]
    fn vd_string_encoding_round_trips_per_c5() {

        let s = Rc::new(JsString::from(String::from("hello, world")));
        let v_in = Value::String(s.clone());
        let encoded = unbox_arg_f64(&v_in);

        assert!(
            is_boxed_value(encoded),
            "String encoding must be detected as boxed"
        );
        assert_eq!(
            extract_boxed_tag(encoded),
            VD_TAG_STRING as u8,
            "String tag must match VD_TAG_STRING"
        );

        unsafe {
            let ptr = decode_string_ptr(encoded);

            let decoded_s: &JsString = &*ptr;
            assert_eq!(decoded_s.as_str(), "hello, world");
        }
        assert_eq!(
            Rc::strong_count(&s),
            2,
            "Rc strong count: 2 (one for s, one for v_in)"
        );
    }

    #[test]
    fn vd_string_encoding_collision_free_with_numbers() {

        for n in [
            0.0_f64,
            -0.0,
            1.0,
            -1.0,
            1e100,
            -1e100,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::MIN_POSITIVE,
            f64::EPSILON,
            3.141592653589793,
        ] {
            let v = Value::Number(n);
            let encoded = unbox_arg_f64(&v);
            assert!(
                !is_boxed_value(encoded),
                "Number {n} (bits {:x}) mis-detected as boxed",
                encoded.to_bits()
            );
        }
    }

    #[test]
    fn osr_box_to_value_number_snapshot_returns_new_number() {
        let snapshot = Value::Number(0.0);
        let result = box_to_value(42.5, &snapshot);
        match result {
            Value::Number(n) => {
                assert_eq!(n, 42.5, "Number snapshot should produce Value::Number(f)")
            }
            _ => panic!("expected Value::Number, got {:?}", result),
        }
    }

    #[test]
    fn osr_box_to_value_string_snapshot_returns_cloned_snapshot() {
        let s = Rc::new(JsString::from(String::from("preserved")));
        let snapshot = Value::String(s.clone());
        let encoded = unbox_arg_f64(&snapshot);
        let result = box_to_value(encoded, &snapshot);
        let result_clone = result.clone();
        match &result {
            Value::String(rs) => assert_eq!(
                rs.as_str(),
                "preserved",
                "String snapshot should round-trip via clone"
            ),
            other => panic!("expected Value::String, got {:?}", other),
        }
        assert_eq!(
            Rc::strong_count(&s),
            4,
            "Rc strong count: s + snapshot + result + result_clone"
        );
        drop(result);
        drop(result_clone);
        assert_eq!(Rc::strong_count(&s), 2, "after drops: s + snapshot");
    }

    #[test]
    fn osr_box_to_value_string_snapshot_ignores_different_encoded_string() {
        let old = Rc::new(JsString::from(String::from("old")));
        let new = Rc::new(JsString::from(String::from("new")));
        let snapshot = Value::String(old.clone());
        let encoded_new = unbox_arg_f64(&Value::String(new.clone()));

        let result = box_to_value(encoded_new, &snapshot);

        match &result {
            Value::String(rs) => assert_eq!(
                rs.as_str(),
                "old",
                "current OSR writeback preserves non-Number snapshots; generated string writes need a distinct ownership/writeback substrate"
            ),
            other => panic!("expected Value::String, got {:?}", other),
        }
        assert_eq!(Rc::strong_count(&old), 3, "old Rc: old + snapshot + result");
        assert_eq!(
            Rc::strong_count(&new),
            1,
            "encoded replacement was borrowed, not adopted"
        );
    }

    #[test]
    fn osr_owned_string_result_channel_adopts_once() {
        let snapshot = Value::String(Rc::new(JsString::from(String::from("old"))));
        let fresh = Rc::new(JsString::from(String::from("fresh")));
        let mut owned = OsrOwnedStringResults::default();
        let handle = owned.push(fresh.clone());

        let result = box_to_value_with_owned_strings(handle, &snapshot, &mut owned);

        match &result {
            Value::String(s) => assert_eq!(
                s.as_str(),
                "fresh",
                "helper-produced owned strings should be adopted by the result channel"
            ),
            other => panic!("expected Value::String, got {:?}", other),
        }
        assert_eq!(
            Rc::strong_count(&fresh),
            2,
            "fresh Rc is owned by caller binding + adopted result"
        );

        let second = box_to_value_with_owned_strings(handle, &snapshot, &mut owned);
        match &second {
            Value::String(s) => assert_eq!(
                s.as_str(),
                "old",
                "owned string result handles are one-shot; second adoption falls back to snapshot"
            ),
            other => panic!("expected Value::String fallback, got {:?}", other),
        }
    }

    #[test]
    fn osr_owned_string_result_helpers_borrow_until_writeback() {
        let snapshot = Value::String(Rc::new(JsString::from(String::from("old"))));
        let fresh = Rc::new(JsString::from(String::from("fresh")));
        let mut owned = OsrOwnedStringResults::default();
        let handle = owned.push(fresh.clone());

        let first = osr_string_operand_to_rc(handle, &mut owned).expect("borrow first");
        let second = osr_string_operand_to_rc(handle, &mut owned).expect("borrow second");
        assert_eq!(first.as_str(), "fresh");
        assert_eq!(second.as_str(), "fresh");

        let result = box_to_value_with_owned_strings(handle, &snapshot, &mut owned);
        match &result {
            Value::String(s) => assert_eq!(
                s.as_str(),
                "fresh",
                "generated helpers borrow owned results until frame writeback adopts them"
            ),
            other => panic!("expected Value::String, got {:?}", other),
        }
        let second_writeback = box_to_value_with_owned_strings(handle, &snapshot, &mut owned);
        match &second_writeback {
            Value::String(s) => assert_eq!(
                s.as_str(),
                "old",
                "frame writeback remains the one-shot adoption boundary"
            ),
            other => panic!("expected Value::String fallback, got {:?}", other),
        }
    }

    #[test]
    fn osr_owned_string_result_channel_rejects_borrowed_string_encoding() {
        let old = Rc::new(JsString::from(String::from("old")));
        let borrowed = Rc::new(JsString::from(String::from("borrowed")));
        let snapshot = Value::String(old.clone());
        let encoded_borrowed = unbox_arg_f64(&Value::String(borrowed.clone()));
        let mut owned = OsrOwnedStringResults::default();

        let result = box_to_value_with_owned_strings(encoded_borrowed, &snapshot, &mut owned);

        match &result {
            Value::String(s) => assert_eq!(
                s.as_str(),
                "old",
                "ordinary borrowed string encodings must not be adopted as owned results"
            ),
            other => panic!("expected Value::String snapshot fallback, got {:?}", other),
        }
        assert_eq!(
            Rc::strong_count(&borrowed),
            1,
            "borrowed encoded string remains unadopted"
        );
    }
}
