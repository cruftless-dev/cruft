use super::bytecode_utils::{
    instruction_pcs, jump_target_at, local_operand_at, op_at_pc, op_trace_detail,
    post_loop_direct_load_local_slots, previous_instruction_pc,
};
use super::cruft_env_var;
use super::lejit_osr_invoke_guards::OsrSite874WordBoundaryEntry;
use super::lejit_value_domain::{
    decode_string_ptr, extract_boxed_tag, is_boxed_value, osr_quieted_borrowed_string_ptr,
    with_current_osr_owned_string_results, VD_TAG_STRING,
};
use super::record_synthetic_deopt;
use super::Frame;
use crate::value::Value;
use rusty_js_bytecode::op::Op;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;

pub(super) const SITE874_TOKEN_FINALIZATION_DEOPT_SENTINEL: i64 = -1;
const SITE874_TOKEN_FINALIZATION_VALID_BIT: u64 = 1u64 << 34;
pub(super) const SITE874_TOKEN_FINALIZATION_NONEMPTY_BIT: u64 = 1u64 << 35;
const SITE874_WORD_RUN_CONTINUATION_CONSUMED_SHIFT: u64 = 36;
const SITE874_WORD_RUN_CONTINUATION_CONSUMED_MASK: u64 = 0x0fff_ffff;
const SITE874_WORD_RUN_CONTINUATION_EXPORT_SHIFT: u64 = 32;
const SITE874_WORD_RUN_CONTINUATION_FUNCTION_SHIFT: u64 = 42;
const SITE874_WORD_RUN_CONTINUATION_CONST_SHIFT: u64 = 52;
const SITE874_WORD_RUN_CONTINUATION_COUNT_MASK: u64 = 0x03ff;
const SITE874_TOKEN_FINALIZATION_KIND_SHIFT: u64 = 32;
const SITE874_TOKEN_FINALIZATION_KIND_MASK: u64 = 0x3;
pub(super) const SCANNER_MARKER_COUNT_CONTINUATION_DEOPT_SENTINEL: i64 = -1;
const SCANNER_MARKER_COUNT_CONTINUATION_VALID_BIT: u64 = 1u64 << 63;
const SCANNER_MARKER_COUNT_CONTINUATION_FINAL_MARKER_BIT: u64 = 1u64 << 62;
const SCANNER_MARKER_COUNT_CONTINUATION_COUNT_SHIFT: u64 = 32;
const SCANNER_MARKER_COUNT_CONTINUATION_FIELD_MASK: u64 = 0x3fff_ffff;
pub(super) const IDENTIFIER_KEYWORD_CONTINUATION_DEOPT_SENTINEL: i64 = -1;
const IDENTIFIER_KEYWORD_CONTINUATION_VALID_BIT: u64 = 1u64 << 63;
const IDENTIFIER_KEYWORD_CONTINUATION_CONSUMED_MASK: u64 = 0x001f_ffff;
const IDENTIFIER_KEYWORD_CONTINUATION_KEYWORD_SHIFT: u64 = 21;
const IDENTIFIER_KEYWORD_CONTINUATION_IDENT_SHIFT: u64 = 42;
const IDENTIFIER_KEYWORD_CONTINUATION_COUNT_MASK: u64 = 0x001f_ffff;
#[derive(Clone, Copy)]
struct IdentifierKeywordHashCache {
    source_bits: u64,
    token_bits: u64,
    p_bits: u64,
    hash_bits: u64,
    result: i64,
}

thread_local! {
    static IDENTIFIER_KEYWORD_HASH_CACHE: std::cell::RefCell<Option<IdentifierKeywordHashCache>> =
        const { std::cell::RefCell::new(None) };
}

pub(super) const NUMERIC_LITERAL_CONTINUATION_DEOPT_SENTINEL: i64 = -1;
const NUMERIC_LITERAL_CONTINUATION_VALID_BIT: u64 = 1u64 << 63;
const NUMERIC_LITERAL_CONTINUATION_CONSUMED_MASK: u64 = 0x001f_ffff;
const NUMERIC_LITERAL_CONTINUATION_FLOATS_SHIFT: u64 = 21;
const NUMERIC_LITERAL_CONTINUATION_HEXES_SHIFT: u64 = 42;
const NUMERIC_LITERAL_CONTINUATION_COUNT_MASK: u64 = 0x001f_ffff;
pub(super) const WHITESPACE_COMMENT_SCANNER_DEOPT_SENTINEL: i64 = -1;
const WHITESPACE_COMMENT_SCANNER_VALID_BIT: u64 = 1u64 << 63;
const WHITESPACE_COMMENT_SCANNER_FIELD_MASK: u64 = 0x001f_ffff;
const WHITESPACE_COMMENT_SCANNER_SPACES_SHIFT: u64 = 21;
const WHITESPACE_COMMENT_SCANNER_COMMENTS_SHIFT: u64 = 42;
const WHITESPACE_COMMENT_SCANNER_HASH_LINE_MASK: u64 = 0x001f_ffff;
pub(super) const SITE874_TOKEN_KIND_OTHER: u64 = 0;
pub(super) const SITE874_TOKEN_KIND_EXPORT: u64 = 1;
pub(super) const SITE874_TOKEN_KIND_FUNCTION: u64 = 2;
pub(super) const SITE874_TOKEN_KIND_CONST: u64 = 3;

pub(super) fn site874_token_finalization_pack(s: &str) -> i64 {
    let mut checksum = 0u32;
    for (idx, code_unit) in s.encode_utf16().enumerate() {
        let weight = (idx as u32).wrapping_add(17);
        checksum = checksum.wrapping_add(u32::from(code_unit).wrapping_mul(weight));
    }
    let kind = match s {
        "export" => SITE874_TOKEN_KIND_EXPORT,
        "function" => SITE874_TOKEN_KIND_FUNCTION,
        "const" => SITE874_TOKEN_KIND_CONST,
        _ => SITE874_TOKEN_KIND_OTHER,
    };
    let mut bits = u64::from(checksum)
        | (kind << SITE874_TOKEN_FINALIZATION_KIND_SHIFT)
        | SITE874_TOKEN_FINALIZATION_VALID_BIT;
    if !s.is_empty() {
        bits |= SITE874_TOKEN_FINALIZATION_NONEMPTY_BIT;
    }
    bits as i64
}

pub(super) fn site874_token_finalization_kind(packed: i64) -> u64 {
    ((packed as u64) >> SITE874_TOKEN_FINALIZATION_KIND_SHIFT)
        & SITE874_TOKEN_FINALIZATION_KIND_MASK
}

pub(super) fn site874_token_finalization_checksum_delta(packed: i64) -> u32 {
    packed as u32
}

#[allow(dead_code)]
pub(super) fn site874_word_run_continuation_consumed_units(packed: i64) -> u32 {
    (((packed as u64) >> SITE874_WORD_RUN_CONTINUATION_CONSUMED_SHIFT)
        & SITE874_WORD_RUN_CONTINUATION_CONSUMED_MASK) as u32
}

static SITE874_TOKEN_FINALIZATION_HELPER_CALLS: AtomicU64 = AtomicU64::new(0);
static SITE874_TOKEN_FINALIZATION_HELPER_EXPORTS: AtomicU64 = AtomicU64::new(0);
static SITE874_TOKEN_FINALIZATION_HELPER_FUNCTIONS: AtomicU64 = AtomicU64::new(0);
static SITE874_TOKEN_FINALIZATION_HELPER_CONSTS: AtomicU64 = AtomicU64::new(0);
static SITE874_TOKEN_FINALIZATION_HELPER_OTHERS: AtomicU64 = AtomicU64::new(0);
static SITE874_TOKEN_FINALIZATION_HELPER_DEOPTS: AtomicU64 = AtomicU64::new(0);
static SITE874_TOKEN_FINALIZATION_HELPER_CHECKSUM_DELTA_SUM: AtomicU64 = AtomicU64::new(0);

fn site874_token_finalization_counters_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE874_TOKEN_FINALIZATION_COUNTERS")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

fn site874_token_finalization_token_preview_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE874_TOKEN_FINALIZATION_TOKEN_PREVIEW")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

fn report_site874_token_finalization_token_preview(source: &str, s: &str, packed: i64) {
    if !site874_token_finalization_token_preview_enabled() {
        return;
    }
    static SITE874_TOKEN_FINALIZATION_TOKEN_PREVIEW_ROWS: AtomicU64 = AtomicU64::new(0);
    let row = SITE874_TOKEN_FINALIZATION_TOKEN_PREVIEW_ROWS.fetch_add(1, Ordering::Relaxed) + 1;
    if row <= 24 || row.is_power_of_two() {
        eprintln!(
            "[site874-token-finalization-token-preview] row={row} source={source} token={s:?} len={} kind={} checksum_delta={} execute=false next=P-LEJIT-DYNAMIC-CALL-OWNED-STRING-BYTE-PARITY-2026-09-04",
            s.len(),
            site874_token_finalization_kind(packed),
            site874_token_finalization_checksum_delta(packed),
        );
    }
}

fn site874_word_run_continuation_witness_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE874_WORD_RUN_CONTINUATION_WITNESS")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

fn site874_is_ascii_word_unit(unit: u16) -> bool {
    matches!(unit, 95 | 48..=57 | 65..=90 | 97..=122)
}

fn site874_utf16_suffix(source: &str, start_p: usize) -> Option<impl Iterator<Item = u16> + '_> {
    let mut iter = source.encode_utf16();
    for _ in 0..start_p {
        iter.next()?;
    }
    Some(iter)
}

#[derive(Clone, Copy)]
struct Site874StreamingToken {
    len: u32,
    checksum: u32,
    maybe_export: bool,
    maybe_function: bool,
    maybe_const: bool,
}

impl Site874StreamingToken {
    fn new() -> Self {
        Self {
            len: 0,
            checksum: 0,
            maybe_export: true,
            maybe_function: true,
            maybe_const: true,
        }
    }

    fn push_ascii_word_unit(&mut self, unit: u16) {
        let idx = self.len;
        self.checksum = self
            .checksum
            .wrapping_add(u32::from(unit).wrapping_mul(idx.wrapping_add(17)));
        self.len = self.len.wrapping_add(1);
        self.maybe_export &= site874_keyword_unit_matches(b"export", idx, unit);
        self.maybe_function &= site874_keyword_unit_matches(b"function", idx, unit);
        self.maybe_const &= site874_keyword_unit_matches(b"const", idx, unit);
    }

    fn reset(&mut self) {
        *self = Self::new();
    }
}

fn site874_keyword_unit_matches(keyword: &[u8], idx: u32, unit: u16) -> bool {
    usize::try_from(idx)
        .ok()
        .and_then(|idx| keyword.get(idx))
        .is_some_and(|expected| u16::from(*expected) == unit)
}

fn site874_finalize_streaming_token(
    token: &mut Site874StreamingToken,
    checksum: &mut u32,
    exports: &mut u64,
    functions: &mut u64,
    consts: &mut u64,
) {
    if token.len == 0 {
        return;
    }
    *checksum = checksum.wrapping_add(token.checksum);
    match token.len {
        6 if token.maybe_export => *exports = exports.saturating_add(1),
        8 if token.maybe_function => *functions = functions.saturating_add(1),
        5 if token.maybe_const => *consts = consts.saturating_add(1),
        _ => {}
    }
    token.reset();
}

pub(super) fn emit_site874_word_run_continuation_witness(
    source: Option<&str>,
    token: Option<&str>,
    p: Option<usize>,
) {
    if !site874_word_run_continuation_witness_enabled() {
        return;
    }
    use std::sync::atomic::{AtomicU64, Ordering};
    static SITE874_WORD_RUN_CONTINUATION_WITNESS_ROWS: AtomicU64 = AtomicU64::new(0);
    let row = SITE874_WORD_RUN_CONTINUATION_WITNESS_ROWS.fetch_add(1, Ordering::Relaxed) + 1;
    if row > 24 && !row.is_power_of_two() {
        return;
    }
    let Some(source) = source else {
        eprintln!(
            "[site874-word-run-continuation-witness] row={row} source=missing token={token:?} p={p:?} execute=false next=P-LEJIT-SCANNER-GENERATED-WORD-RUN-CONTINUATION-2026-09-05"
        );
        return;
    };
    let Some(token) = token else {
        eprintln!(
            "[site874-word-run-continuation-witness] row={row} source=present token=missing p={p:?} execute=false next=P-LEJIT-SCANNER-GENERATED-WORD-RUN-CONTINUATION-2026-09-05"
        );
        return;
    };
    let Some(start_p) = p else {
        eprintln!(
            "[site874-word-run-continuation-witness] row={row} source=present token={token:?} p=missing execute=false next=P-LEJIT-SCANNER-GENERATED-WORD-RUN-CONTINUATION-2026-09-05"
        );
        return;
    };
    let units = source.encode_utf16().collect::<Vec<_>>();
    let mut cursor = start_p.min(units.len());
    let run_start = cursor;
    while cursor < units.len() && site874_is_ascii_word_unit(units[cursor]) {
        cursor += 1;
    }
    let consumed_units = cursor.saturating_sub(run_start);
    let suffix = String::from_utf16_lossy(&units[run_start..cursor]);
    let completed_token = format!("{token}{suffix}");
    let delimiter_unit = units.get(cursor).copied();
    let packed = site874_token_finalization_pack(&completed_token);
    eprintln!(
        "[site874-word-run-continuation-witness] row={row} start_p={start_p} start_token={token:?} consumed_units={consumed_units} suffix={suffix:?} completed_token={completed_token:?} delimiter_p={cursor} delimiter_unit={delimiter_unit:?} kind={} checksum_delta={} execute=false next=P-LEJIT-SCANNER-GENERATED-WORD-RUN-CONTINUATION-2026-09-05",
        site874_token_finalization_kind(packed),
        site874_token_finalization_checksum_delta(packed),
    );
}

pub(super) fn emit_site874_token_boundary_entry_witness(
    site_pc: usize,
    source_entry_pc: usize,
    source_end_pc: usize,
    boundary: &OsrSite874WordBoundaryEntry<'_>,
) {
    if !cruft_env_var("CRUFT_LEJIT_SITE874_TOKEN_BOUNDARY_ENTRY_WITNESS")
        .map(|value| value == "1" || value.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    {
        return;
    }
    static SITE874_TOKEN_BOUNDARY_ENTRY_ROWS: AtomicU64 = AtomicU64::new(0);
    let row = SITE874_TOKEN_BOUNDARY_ENTRY_ROWS.fetch_add(1, Ordering::Relaxed) + 1;
    if row > 24 && !row.is_power_of_two() {
        return;
    }
    eprintln!(
        "[site874-token-boundary-entry] row={row} site={site_pc} source_entry_pc={source_entry_pc} source_end_pc={source_end_pc} p={:?} source_len={:?} token={:?} token_len={:?} prev_unit={:?} current_unit={:?} prev_is_word={} current_is_word={} entry_mid_token={} execute=false next=P-LEJIT-DYNAMIC-CALL-OWNED-STRING-BYTE-PARITY-2026-09-04",
        boundary.p,
        boundary.source_len,
        boundary.token,
        boundary.token_len,
        boundary.prev_unit,
        boundary.current_unit,
        boundary.prev_is_word,
        boundary.current_is_word,
        boundary.entry_mid_token,
    );
    emit_site874_word_run_continuation_witness(boundary.source, boundary.token, boundary.p);
}

fn site874_string_arg(arg: f64) -> Option<String> {
    if let Some(ptr) = osr_quieted_borrowed_string_ptr(arg) {
        return Some(unsafe { (&*ptr).as_str().to_string() });
    }
    if is_boxed_value(arg) && extract_boxed_tag(arg) as u64 == VD_TAG_STRING {
        let ptr = unsafe { decode_string_ptr(arg) };
        if !ptr.is_null() {
            return Some(unsafe { (&*ptr).as_str().to_string() });
        }
    }
    with_current_osr_owned_string_results(|owned| match owned.peek(arg) {
        Some(Value::String(s)) => Some(s.as_str().to_string()),
        _ => None,
    })
    .flatten()
}

fn with_site874_string_arg<R>(arg: f64, f: impl FnOnce(&str) -> R) -> Option<R> {
    if let Some(ptr) = site874_non_owned_string_ptr(arg) {

        return Some(f(unsafe { (&*ptr).as_str() }));
    }
    with_current_osr_owned_string_results(|owned| match owned.peek(arg) {
        Some(Value::String(s)) => Some(f(s.as_str())),
        _ => None,
    })
    .flatten()
}

fn site874_non_owned_string_ptr(arg: f64) -> Option<*const crate::value::JsString> {
    if let Some(ptr) = osr_quieted_borrowed_string_ptr(arg) {
        return Some(ptr);
    }
    if is_boxed_value(arg) && extract_boxed_tag(arg) as u64 == VD_TAG_STRING {
        let ptr = unsafe { decode_string_ptr(arg) };
        if !ptr.is_null() {
            return Some(ptr);
        }
    }
    None
}

fn with_two_site874_string_args<R>(
    source_arg: f64,
    token_arg: f64,
    f: impl FnOnce(&str, &str) -> R,
) -> Option<R> {
    match (
        site874_non_owned_string_ptr(source_arg),
        site874_non_owned_string_ptr(token_arg),
    ) {
        (Some(source_ptr), Some(token_ptr)) => {

            let source = unsafe { (&*source_ptr).as_str() };
            let token = unsafe { (&*token_ptr).as_str() };
            Some(f(source, token))
        }
        (Some(source_ptr), None) => with_current_osr_owned_string_results(|owned| {
            let source = unsafe { (&*source_ptr).as_str() };
            match owned.peek(token_arg) {
                Some(Value::String(token)) => Some(f(source, token.as_str())),
                _ => None,
            }
        })
        .flatten(),
        (None, Some(token_ptr)) => with_current_osr_owned_string_results(|owned| {
            let token = unsafe { (&*token_ptr).as_str() };
            match owned.peek(source_arg) {
                Some(Value::String(source)) => Some(f(source.as_str(), token)),
                _ => None,
            }
        })
        .flatten(),
        (None, None) => with_current_osr_owned_string_results(|owned| {
            match (owned.peek(source_arg), owned.peek(token_arg)) {
                (Some(Value::String(source)), Some(Value::String(token))) => {
                    Some(f(source.as_str(), token.as_str()))
                }
                _ => None,
            }
        })
        .flatten(),
    }
}

pub(super) fn scanner_marker_count_continuation_pack(
    source: &str,
    token: &str,
    start_p: usize,
) -> Option<i64> {
    let units = source.encode_utf16().collect::<Vec<_>>();
    if start_p > units.len() {
        return None;
    }
    if !token.encode_utf16().all(site874_is_ascii_word_unit) {
        return None;
    }
    let mut marker_nonempty = !token.is_empty();
    let mut ident_delta = 0u64;
    let mut cursor = start_p;
    while cursor < units.len() {
        if site874_is_ascii_word_unit(units[cursor]) {
            marker_nonempty = true;
        } else if marker_nonempty {
            ident_delta = ident_delta.saturating_add(1);
            marker_nonempty = false;
        }
        cursor += 1;
    }
    let consumed = cursor.saturating_sub(start_p) as u64;
    if consumed > SCANNER_MARKER_COUNT_CONTINUATION_FIELD_MASK
        || ident_delta > SCANNER_MARKER_COUNT_CONTINUATION_FIELD_MASK
    {
        return None;
    }
    let mut bits = SCANNER_MARKER_COUNT_CONTINUATION_VALID_BIT
        | consumed
        | (ident_delta << SCANNER_MARKER_COUNT_CONTINUATION_COUNT_SHIFT);
    if marker_nonempty {
        bits |= SCANNER_MARKER_COUNT_CONTINUATION_FINAL_MARKER_BIT;
    }
    Some(bits as i64)
}

#[allow(dead_code)]
pub(super) fn scanner_marker_count_continuation_consumed_units(packed: i64) -> u32 {
    ((packed as u64) & SCANNER_MARKER_COUNT_CONTINUATION_FIELD_MASK) as u32
}

#[allow(dead_code)]
pub(super) fn scanner_marker_count_continuation_count_delta(packed: i64) -> u32 {
    (((packed as u64) >> SCANNER_MARKER_COUNT_CONTINUATION_COUNT_SHIFT)
        & SCANNER_MARKER_COUNT_CONTINUATION_FIELD_MASK) as u32
}

#[allow(dead_code)]
pub(super) fn scanner_marker_count_continuation_final_marker_nonempty(packed: i64) -> bool {
    ((packed as u64) & SCANNER_MARKER_COUNT_CONTINUATION_FINAL_MARKER_BIT) != 0
}

#[allow(dead_code)]
pub(super) extern "C" fn runtime_scanner_marker_count_continuation_pack(
    source_arg: f64,
    token_arg: f64,
    p: f64,
) -> i64 {
    let Some(source) = site874_string_arg(source_arg) else {
        record_site874_token_finalization_helper_deopt();
        record_synthetic_deopt(0);
        return SCANNER_MARKER_COUNT_CONTINUATION_DEOPT_SENTINEL;
    };
    let Some(token) = site874_string_arg(token_arg) else {
        record_site874_token_finalization_helper_deopt();
        record_synthetic_deopt(0);
        return SCANNER_MARKER_COUNT_CONTINUATION_DEOPT_SENTINEL;
    };
    if !p.is_finite() || p.fract() != 0.0 || p < 0.0 {
        record_site874_token_finalization_helper_deopt();
        record_synthetic_deopt(0);
        return SCANNER_MARKER_COUNT_CONTINUATION_DEOPT_SENTINEL;
    }
    scanner_marker_count_continuation_pack(source.as_str(), token.as_str(), p as usize)
        .unwrap_or_else(|| {
            record_site874_token_finalization_helper_deopt();
            record_synthetic_deopt(0);
            SCANNER_MARKER_COUNT_CONTINUATION_DEOPT_SENTINEL
        })
}

fn acorn_micro_keyword(token: &str) -> bool {
    matches!(
        token,
        "function"
            | "return"
            | "const"
            | "let"
            | "if"
            | "else"
            | "while"
            | "for"
            | "class"
            | "extends"
            | "yield"
            | "await"
    )
}

#[derive(Clone, Copy)]
struct IdentifierKeywordStreamingToken {
    len: u32,
    maybe_function: bool,
    maybe_return: bool,
    maybe_const: bool,
    maybe_let: bool,
    maybe_if: bool,
    maybe_else: bool,
    maybe_while: bool,
    maybe_for: bool,
    maybe_class: bool,
    maybe_extends: bool,
    maybe_yield: bool,
    maybe_await: bool,
}

impl IdentifierKeywordStreamingToken {
    fn new() -> Self {
        Self {
            len: 0,
            maybe_function: true,
            maybe_return: true,
            maybe_const: true,
            maybe_let: true,
            maybe_if: true,
            maybe_else: true,
            maybe_while: true,
            maybe_for: true,
            maybe_class: true,
            maybe_extends: true,
            maybe_yield: true,
            maybe_await: true,
        }
    }

    fn push_ascii_word_unit(&mut self, unit: u16) {
        let idx = self.len;
        self.len = self.len.wrapping_add(1);
        self.maybe_function &= site874_keyword_unit_matches(b"function", idx, unit);
        self.maybe_return &= site874_keyword_unit_matches(b"return", idx, unit);
        self.maybe_const &= site874_keyword_unit_matches(b"const", idx, unit);
        self.maybe_let &= site874_keyword_unit_matches(b"let", idx, unit);
        self.maybe_if &= site874_keyword_unit_matches(b"if", idx, unit);
        self.maybe_else &= site874_keyword_unit_matches(b"else", idx, unit);
        self.maybe_while &= site874_keyword_unit_matches(b"while", idx, unit);
        self.maybe_for &= site874_keyword_unit_matches(b"for", idx, unit);
        self.maybe_class &= site874_keyword_unit_matches(b"class", idx, unit);
        self.maybe_extends &= site874_keyword_unit_matches(b"extends", idx, unit);
        self.maybe_yield &= site874_keyword_unit_matches(b"yield", idx, unit);
        self.maybe_await &= site874_keyword_unit_matches(b"await", idx, unit);
    }

    fn is_empty(&self) -> bool {
        self.len == 0
    }

    fn is_keyword(&self) -> bool {
        match self.len {
            8 => self.maybe_function,
            7 => self.maybe_extends,
            6 => self.maybe_return,
            5 => {
                self.maybe_const
                    || self.maybe_while
                    || self.maybe_class
                    || self.maybe_yield
                    || self.maybe_await
            }
            4 => self.maybe_else,
            3 => self.maybe_let || self.maybe_for,
            2 => self.maybe_if,
            _ => false,
        }
    }

    fn reset(&mut self) {
        *self = Self::new();
    }
}

fn identifier_keyword_continuation_helper_trace_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_IDENTIFIER_KEYWORD_CONTINUATION_HELPER_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

fn report_identifier_keyword_continuation_helper_arg(label: &str, arg: f64) {
    if !identifier_keyword_continuation_helper_trace_enabled() {
        return;
    }
    let quieted = osr_quieted_borrowed_string_ptr(arg).is_some();
    let boxed = is_boxed_value(arg);
    let tag = boxed.then(|| extract_boxed_tag(arg) as u64);
    let owned =
        with_current_osr_owned_string_results(|owned| owned.peek(arg).is_some()).unwrap_or(false);
    eprintln!(
        "[identifier-keyword-continuation-helper-arg] {label} bits=0x{:016x} boxed={} tag={:?} quieted_borrowed_string={} owned_string_result={}",
        arg.to_bits(),
        boxed,
        tag,
        quieted,
        owned
    );
}

pub(super) fn identifier_keyword_continuation_pack(
    source: &str,
    token: &str,
    start_p: usize,
) -> Option<i64> {
    identifier_keyword_continuation_pack_and_hash(source, token, start_p, 0)
        .map(|(packed, _)| packed)
}

fn identifier_keyword_continuation_pack_and_hash(
    source: &str,
    token: &str,
    start_p: usize,
    hash: u32,
) -> Option<(i64, i64)> {
    let mut current = IdentifierKeywordStreamingToken::new();
    let mut continuation_hash = hash;
    let mut keyword_delta = 0u64;
    let mut ident_delta = 0u64;
    let mut consumed = 0u64;
    for unit in token.encode_utf16() {
        if !site874_is_ascii_word_unit(unit) || unit > 0x7f {
            return None;
        }
        current.push_ascii_word_unit(unit);
        continuation_hash = ((continuation_hash << 5).wrapping_add(continuation_hash))
            .wrapping_add(u32::from(unit));
    }
    for unit in site874_utf16_suffix(source, start_p)? {
        if site874_is_ascii_word_unit(unit) {
            if unit > 0x7f {
                return None;
            }
            current.push_ascii_word_unit(unit);
            continuation_hash = ((continuation_hash << 5).wrapping_add(continuation_hash))
                .wrapping_add(u32::from(unit));
        } else if !current.is_empty() {
            if current.is_keyword() {
                keyword_delta = keyword_delta.saturating_add(1);
            } else {
                ident_delta = ident_delta.saturating_add(1);
            }
            current.reset();
        }
        consumed = consumed.saturating_add(1);
    }
    if !current.is_empty() {
        return None;
    }
    if consumed > IDENTIFIER_KEYWORD_CONTINUATION_CONSUMED_MASK
        || keyword_delta > IDENTIFIER_KEYWORD_CONTINUATION_COUNT_MASK
        || ident_delta > IDENTIFIER_KEYWORD_CONTINUATION_COUNT_MASK
    {
        return None;
    }
    let packed = (IDENTIFIER_KEYWORD_CONTINUATION_VALID_BIT
        | consumed
        | (keyword_delta << IDENTIFIER_KEYWORD_CONTINUATION_KEYWORD_SHIFT)
        | (ident_delta << IDENTIFIER_KEYWORD_CONTINUATION_IDENT_SHIFT)) as i64;
    Some((packed, i64::from(continuation_hash)))
}

pub(super) fn identifier_keyword_hash_continuation(
    source: &str,
    token: &str,
    start_p: usize,
    hash: u32,
) -> Option<i64> {
    if !token.encode_utf16().all(site874_is_ascii_word_unit) {
        return None;
    }
    let mut current = token.to_string();
    let mut hash = hash;
    for unit in site874_utf16_suffix(source, start_p)? {
        if site874_is_ascii_word_unit(unit) {
            if unit > 0x7f {
                return None;
            }
            current.push(char::from(unit as u8));
        } else if !current.is_empty() {
            for unit in current.encode_utf16() {
                hash = ((hash << 5).wrapping_add(hash)).wrapping_add(u32::from(unit));
            }
            current.clear();
        }
    }
    current.is_empty().then_some(i64::from(hash))
}

pub(super) fn numeric_literal_continuation_pack(
    source: &str,
    start_p: usize,
    total: u32,
) -> Option<(i64, i64)> {
    let units = source.encode_utf16().collect::<Vec<_>>();
    if start_p > units.len() {
        return None;
    }
    let mut cursor = start_p;
    let mut floats = 0u64;
    let mut hexes = 0u64;
    let mut total = total;
    while cursor < units.len() {
        let c = units[cursor];
        if (48..=57).contains(&c) {
            let start = cursor;
            let is_hex = c == 48 && matches!(units.get(cursor + 1).copied(), Some(120 | 88));
            if is_hex {
                cursor += 2;
                let mut h = 0u32;
                while cursor < units.len() {
                    let c = units[cursor];
                    let v = if (48..=57).contains(&c) {
                        i32::from(c) - 48
                    } else if (97..=102).contains(&c) {
                        i32::from(c) - 87
                    } else if (65..=70).contains(&c) {
                        i32::from(c) - 55
                    } else {
                        -1
                    };
                    if v < 0 {
                        break;
                    }
                    h = h.wrapping_mul(16).wrapping_add(v as u32);
                    cursor += 1;
                }
                hexes = hexes.saturating_add(1);
                total = total.wrapping_add(h);
            } else {
                while cursor < units.len() {
                    let c = units[cursor];
                    if !((48..=57).contains(&c) || c == 46) {
                        break;
                    }
                    cursor += 1;
                }
                floats = floats.saturating_add(1);
                total = total.wrapping_add(((cursor - start) as u32).wrapping_mul(131));
            }
        }
        cursor += 1;
    }
    let consumed = cursor.saturating_sub(start_p) as u64;
    if consumed > NUMERIC_LITERAL_CONTINUATION_CONSUMED_MASK
        || floats > NUMERIC_LITERAL_CONTINUATION_COUNT_MASK
        || hexes > NUMERIC_LITERAL_CONTINUATION_COUNT_MASK
    {
        return None;
    }
    Some((
        (NUMERIC_LITERAL_CONTINUATION_VALID_BIT
            | consumed
            | (floats << NUMERIC_LITERAL_CONTINUATION_FLOATS_SHIFT)
            | (hexes << NUMERIC_LITERAL_CONTINUATION_HEXES_SHIFT)) as i64,
        i64::from(total),
    ))
}

fn whitespace_comment_scanner_pack(source: &str, start_p: usize, hash: u32) -> Option<(i64, i64)> {
    let units = source.encode_utf16().collect::<Vec<_>>();
    if start_p > units.len() {
        return None;
    }
    let mut cursor = start_p;
    let mut spaces = 0u64;
    let mut comments = 0u64;
    let mut lines = 0u64;
    let mut hash = hash;
    while cursor < units.len() {
        let c = units[cursor];
        if c == 32 || c == 9 {
            spaces = spaces.saturating_add(1);
        } else if c == 10 || c == 13 {
            lines = lines.saturating_add(1);
        } else if c == 47 && matches!(units.get(cursor + 1).copied(), Some(47)) {
            comments = comments.saturating_add(1);
            while cursor < units.len() && units[cursor] != 10 {
                cursor += 1;
            }
        } else if c == 47 && matches!(units.get(cursor + 1).copied(), Some(42)) {
            comments = comments.saturating_add(1);
            cursor += 2;
            while cursor + 1 < units.len() && !(units[cursor] == 42 && units[cursor + 1] == 47) {
                cursor += 1;
            }
            cursor += 1;
        } else {
            let weight = ((cursor as u32) & 31).wrapping_add(1);
            hash = hash.wrapping_add(u32::from(c).wrapping_mul(weight));
        }
        cursor += 1;
    }
    let consumed = cursor.saturating_sub(start_p) as u64;
    if consumed > WHITESPACE_COMMENT_SCANNER_FIELD_MASK
        || spaces > WHITESPACE_COMMENT_SCANNER_FIELD_MASK
        || comments > WHITESPACE_COMMENT_SCANNER_FIELD_MASK
        || lines > WHITESPACE_COMMENT_SCANNER_HASH_LINE_MASK
    {
        return None;
    }
    Some((
        (WHITESPACE_COMMENT_SCANNER_VALID_BIT
            | consumed
            | (spaces << WHITESPACE_COMMENT_SCANNER_SPACES_SHIFT)
            | (comments << WHITESPACE_COMMENT_SCANNER_COMMENTS_SHIFT)) as i64,
        (u64::from(hash) | (lines << 32)) as i64,
    ))
}

fn whitespace_comment_scanner_helper_trace_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_WHITESPACE_COMMENT_SCANNER_HELPER_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

fn numeric_literal_continuation_helper_trace_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_NUMERIC_LITERAL_CONTINUATION_HELPER_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

#[allow(dead_code)]
pub(super) extern "C" fn runtime_numeric_literal_continuation_pack(
    source_arg: f64,
    p: f64,
    total: f64,
) -> i64 {
    static NUMERIC_LITERAL_PACK_HELPER_ROWS: AtomicU64 = AtomicU64::new(0);
    let trace = numeric_literal_continuation_helper_trace_enabled();
    let row = if trace {
        Some(NUMERIC_LITERAL_PACK_HELPER_ROWS.fetch_add(1, Ordering::Relaxed) + 1)
    } else {
        None
    };
    if let Some(row) = row {
        eprintln!(
            "[numeric-literal-continuation-helper] phase=pack-entry row={row} p={p} total={total} execute=true next=P-WEBTOOLING-ACORN-MICRO-NUMERIC-LITERAL-SCAN-TIER-C-E-2026-09-10"
        );
    }
    let Some(source) = site874_string_arg(source_arg) else {
        record_site874_token_finalization_helper_deopt();
        record_synthetic_deopt(0);
        return NUMERIC_LITERAL_CONTINUATION_DEOPT_SENTINEL;
    };
    if !p.is_finite()
        || p.fract() != 0.0
        || p < 0.0
        || !total.is_finite()
        || total.fract() != 0.0
        || total < 0.0
        || total > u32::MAX as f64
    {
        record_site874_token_finalization_helper_deopt();
        record_synthetic_deopt(0);
        return NUMERIC_LITERAL_CONTINUATION_DEOPT_SENTINEL;
    }
    let result = numeric_literal_continuation_pack(source.as_str(), p as usize, total as u32)
        .map(|(packed, _)| packed)
        .unwrap_or_else(|| {
            record_site874_token_finalization_helper_deopt();
            record_synthetic_deopt(0);
            NUMERIC_LITERAL_CONTINUATION_DEOPT_SENTINEL
        });
    if let Some(row) = row {
        eprintln!(
            "[numeric-literal-continuation-helper] phase=pack-return row={row} result={result} source_len={} execute=true next=P-WEBTOOLING-ACORN-MICRO-NUMERIC-LITERAL-SCAN-TIER-C-E-2026-09-10",
            source.len(),
        );
    }
    result
}

#[allow(dead_code)]
pub(super) extern "C" fn runtime_numeric_literal_total_continuation(
    source_arg: f64,
    p: f64,
    total: f64,
) -> i64 {
    let Some(source) = site874_string_arg(source_arg) else {
        record_site874_token_finalization_helper_deopt();
        record_synthetic_deopt(0);
        return NUMERIC_LITERAL_CONTINUATION_DEOPT_SENTINEL;
    };
    if !p.is_finite()
        || p.fract() != 0.0
        || p < 0.0
        || !total.is_finite()
        || total.fract() != 0.0
        || total < 0.0
        || total > u32::MAX as f64
    {
        record_site874_token_finalization_helper_deopt();
        record_synthetic_deopt(0);
        return NUMERIC_LITERAL_CONTINUATION_DEOPT_SENTINEL;
    }
    numeric_literal_continuation_pack(source.as_str(), p as usize, total as u32)
        .map(|(_, total)| total)
        .unwrap_or_else(|| {
            record_site874_token_finalization_helper_deopt();
            record_synthetic_deopt(0);
            NUMERIC_LITERAL_CONTINUATION_DEOPT_SENTINEL
        })
}

#[allow(dead_code)]
pub(super) extern "C" fn runtime_whitespace_comment_scanner_counts(
    source_arg: f64,
    p: f64,
    hash: f64,
) -> i64 {
    static WHITESPACE_COMMENT_COUNTS_HELPER_ROWS: AtomicU64 = AtomicU64::new(0);
    let trace = whitespace_comment_scanner_helper_trace_enabled();
    let row = if trace {
        Some(WHITESPACE_COMMENT_COUNTS_HELPER_ROWS.fetch_add(1, Ordering::Relaxed) + 1)
    } else {
        None
    };
    if let Some(row) = row {
        eprintln!(
            "[whitespace-comment-scanner-helper] phase=counts-entry row={row} p={p} hash={hash} source_arg_bits={} execute=true next=P-LEJIT-ACORN-MICRO-WHITESPACE-COMMENT-SCANNER-HELPER-PROGRESS-STOREBACK-2026-09-16",
            source_arg.to_bits(),
        );
    }
    let Some(source) = site874_string_arg(source_arg) else {
        if let Some(row) = row {
            eprintln!(
                "[whitespace-comment-scanner-helper] phase=counts-deopt row={row} reason=source execute=false next=derive-string-payload-publication"
            );
        }
        record_site874_token_finalization_helper_deopt();
        record_synthetic_deopt(0);
        return WHITESPACE_COMMENT_SCANNER_DEOPT_SENTINEL;
    };
    if !p.is_finite()
        || p.fract() != 0.0
        || p < 0.0
        || !hash.is_finite()
        || hash.fract() != 0.0
        || hash < 0.0
        || hash > u32::MAX as f64
    {
        if let Some(row) = row {
            eprintln!(
                "[whitespace-comment-scanner-helper] phase=counts-deopt row={row} reason=domain p={p} hash={hash} execute=false next=derive-numeric-domain-publication"
            );
        }
        record_site874_token_finalization_helper_deopt();
        record_synthetic_deopt(0);
        return WHITESPACE_COMMENT_SCANNER_DEOPT_SENTINEL;
    }
    let result = whitespace_comment_scanner_pack(source.as_str(), p as usize, hash as u32)
        .map(|(packed, _)| packed)
        .unwrap_or_else(|| {
            record_site874_token_finalization_helper_deopt();
            record_synthetic_deopt(0);
            WHITESPACE_COMMENT_SCANNER_DEOPT_SENTINEL
        });
    if let Some(row) = row {
        eprintln!(
            "[whitespace-comment-scanner-helper] phase=counts-return row={row} result={result} source_len={} p={p} hash={hash} execute=true next=derive-generated-storeback-consumption",
            source.len(),
        );
    }
    result
}

#[allow(dead_code)]
pub(super) extern "C" fn runtime_whitespace_comment_scanner_hash(
    source_arg: f64,
    p: f64,
    hash: f64,
) -> i64 {
    static WHITESPACE_COMMENT_HASH_HELPER_ROWS: AtomicU64 = AtomicU64::new(0);
    let trace = whitespace_comment_scanner_helper_trace_enabled();
    let row = if trace {
        Some(WHITESPACE_COMMENT_HASH_HELPER_ROWS.fetch_add(1, Ordering::Relaxed) + 1)
    } else {
        None
    };
    if let Some(row) = row {
        eprintln!(
            "[whitespace-comment-scanner-helper] phase=hash-entry row={row} p={p} hash={hash} source_arg_bits={} execute=true next=P-LEJIT-ACORN-MICRO-WHITESPACE-COMMENT-SCANNER-HELPER-PROGRESS-STOREBACK-2026-09-16",
            source_arg.to_bits(),
        );
    }
    let Some(source) = site874_string_arg(source_arg) else {
        if let Some(row) = row {
            eprintln!(
                "[whitespace-comment-scanner-helper] phase=hash-deopt row={row} reason=source execute=false next=derive-string-payload-publication"
            );
        }
        record_site874_token_finalization_helper_deopt();
        record_synthetic_deopt(0);
        return WHITESPACE_COMMENT_SCANNER_DEOPT_SENTINEL;
    };
    if !p.is_finite()
        || p.fract() != 0.0
        || p < 0.0
        || !hash.is_finite()
        || hash.fract() != 0.0
        || hash < 0.0
        || hash > u32::MAX as f64
    {
        if let Some(row) = row {
            eprintln!(
                "[whitespace-comment-scanner-helper] phase=hash-deopt row={row} reason=domain p={p} hash={hash} execute=false next=derive-numeric-domain-publication"
            );
        }
        record_site874_token_finalization_helper_deopt();
        record_synthetic_deopt(0);
        return WHITESPACE_COMMENT_SCANNER_DEOPT_SENTINEL;
    }
    let result = whitespace_comment_scanner_pack(source.as_str(), p as usize, hash as u32)
        .map(|(_, hash_and_lines)| hash_and_lines)
        .unwrap_or_else(|| {
            record_site874_token_finalization_helper_deopt();
            record_synthetic_deopt(0);
            WHITESPACE_COMMENT_SCANNER_DEOPT_SENTINEL
        });
    if let Some(row) = row {
        eprintln!(
            "[whitespace-comment-scanner-helper] phase=hash-return row={row} result={result} source_len={} p={p} hash={hash} execute=true next=derive-generated-storeback-consumption",
            source.len(),
        );
    }
    result
}

pub(super) fn runtime_whitespace_comment_scanner_storebacks(
    source_arg: f64,
    spaces: f64,
    comments: f64,
    lines: f64,
    hash: f64,
    p: f64,
) -> Option<[f64; 5]> {
    let source = site874_string_arg(source_arg)?;
    if !spaces.is_finite()
        || spaces.fract() != 0.0
        || spaces < 0.0
        || !comments.is_finite()
        || comments.fract() != 0.0
        || comments < 0.0
        || !lines.is_finite()
        || lines.fract() != 0.0
        || lines < 0.0
        || !hash.is_finite()
        || hash.fract() != 0.0
        || hash < 0.0
        || hash > u32::MAX as f64
        || !p.is_finite()
        || p.fract() != 0.0
        || p < 0.0
    {
        return None;
    }
    let (counts, hash_and_lines) =
        whitespace_comment_scanner_pack(source.as_str(), p as usize, hash as u32)?;
    let counts = counts as u64;
    let consumed = counts & WHITESPACE_COMMENT_SCANNER_FIELD_MASK;
    let spaces_delta =
        (counts >> WHITESPACE_COMMENT_SCANNER_SPACES_SHIFT) & WHITESPACE_COMMENT_SCANNER_FIELD_MASK;
    let comments_delta = (counts >> WHITESPACE_COMMENT_SCANNER_COMMENTS_SHIFT)
        & WHITESPACE_COMMENT_SCANNER_FIELD_MASK;
    let hash_and_lines = hash_and_lines as u64;
    let hash_next = (hash_and_lines & u64::from(u32::MAX)) as u32;
    let lines_delta = (hash_and_lines >> 32) & WHITESPACE_COMMENT_SCANNER_HASH_LINE_MASK;
    Some([
        spaces + spaces_delta as f64,
        comments + comments_delta as f64,
        lines + lines_delta as f64,
        hash_next as f64,
        p + consumed as f64,
    ])
}

#[allow(dead_code)]
pub(super) extern "C" fn runtime_identifier_keyword_continuation_pack(
    source_arg: f64,
    token_arg: f64,
    p: f64,
    hash: f64,
) -> i64 {
    static IDENTIFIER_KEYWORD_PACK_HELPER_ROWS: AtomicU64 = AtomicU64::new(0);
    let trace = identifier_keyword_continuation_helper_trace_enabled();
    let row = if trace {
        Some(IDENTIFIER_KEYWORD_PACK_HELPER_ROWS.fetch_add(1, Ordering::Relaxed) + 1)
    } else {
        None
    };
    if let Some(row) = row {
        eprintln!(
            "[identifier-keyword-continuation-helper] phase=pack-entry row={row} p={p} hash={hash} execute=true next=P-LEJIT-IDENTIFIER-KEYWORD-CONTINUATION-HELPER-RETURN-PROGRESS-2026-09-10"
        );
    }
    if !p.is_finite()
        || p.fract() != 0.0
        || p < 0.0
        || !hash.is_finite()
        || hash.fract() != 0.0
        || hash < 0.0
        || hash > u32::MAX as f64
    {
        report_identifier_keyword_continuation_helper_arg("p", p);
        report_identifier_keyword_continuation_helper_arg("hash", hash);
        record_site874_token_finalization_helper_deopt();
        record_synthetic_deopt(0);
        return IDENTIFIER_KEYWORD_CONTINUATION_DEOPT_SENTINEL;
    }
    let mut source_len = 0usize;
    let mut token_len = 0usize;
    let Some(result) = with_two_site874_string_args(source_arg, token_arg, |source, token| {
        source_len = source.len();
        token_len = token.len();
        identifier_keyword_continuation_pack_and_hash(source, token, p as usize, hash as u32)
    }) else {
        report_identifier_keyword_continuation_helper_arg("source", source_arg);
        report_identifier_keyword_continuation_helper_arg("token", token_arg);
        report_identifier_keyword_continuation_helper_arg("p", p);
        record_site874_token_finalization_helper_deopt();
        record_synthetic_deopt(0);
        return IDENTIFIER_KEYWORD_CONTINUATION_DEOPT_SENTINEL;
    };
    let result = result
        .map(|(packed, cached_hash)| {
            IDENTIFIER_KEYWORD_HASH_CACHE.with(|cache| {
                *cache.borrow_mut() = Some(IdentifierKeywordHashCache {
                    source_bits: source_arg.to_bits(),
                    token_bits: token_arg.to_bits(),
                    p_bits: p.to_bits(),
                    hash_bits: hash.to_bits(),
                    result: cached_hash,
                });
            });
            packed
        })
        .unwrap_or_else(|| {
            IDENTIFIER_KEYWORD_HASH_CACHE.with(|cache| {
                *cache.borrow_mut() = None;
            });
            record_site874_token_finalization_helper_deopt();
            record_synthetic_deopt(0);
            IDENTIFIER_KEYWORD_CONTINUATION_DEOPT_SENTINEL
        });
    if let Some(row) = row {
        eprintln!(
            "[identifier-keyword-continuation-helper] phase=pack-return row={row} result={result} source_len={} token_len={} execute=true next=P-LEJIT-IDENTIFIER-KEYWORD-CONTINUATION-GENERATED-BODY-RETURN-PROGRESS-2026-09-10",
            source_len,
            token_len,
        );
    }
    result
}

#[allow(dead_code)]
pub(super) extern "C" fn runtime_identifier_keyword_hash_continuation(
    source_arg: f64,
    token_arg: f64,
    p: f64,
    hash: f64,
) -> i64 {
    static IDENTIFIER_KEYWORD_HASH_HELPER_ROWS: AtomicU64 = AtomicU64::new(0);
    let trace = identifier_keyword_continuation_helper_trace_enabled();
    let row = if trace {
        Some(IDENTIFIER_KEYWORD_HASH_HELPER_ROWS.fetch_add(1, Ordering::Relaxed) + 1)
    } else {
        None
    };
    if let Some(row) = row {
        eprintln!(
            "[identifier-keyword-continuation-helper] phase=hash-entry row={row} p={p} hash={hash} execute=true next=P-LEJIT-IDENTIFIER-KEYWORD-CONTINUATION-HELPER-RETURN-PROGRESS-2026-09-10"
        );
    }
    if let Some(result) = IDENTIFIER_KEYWORD_HASH_CACHE.with(|cache| {
        let cached = cache.borrow().as_ref().copied();
        cached.and_then(|cached| {
            (cached.source_bits == source_arg.to_bits()
                && cached.token_bits == token_arg.to_bits()
                && cached.p_bits == p.to_bits()
                && cached.hash_bits == hash.to_bits())
            .then_some(cached.result)
        })
    }) {
        if let Some(row) = row {
            eprintln!(
                "[identifier-keyword-continuation-helper] phase=hash-cache-hit row={row} result={result} execute=true next=P-LEJIT-IDENTIFIER-KEYWORD-CONTINUATION-GENERATED-BODY-RETURN-PROGRESS-2026-09-10"
            );
        }
        return result;
    }
    if !p.is_finite()
        || p.fract() != 0.0
        || p < 0.0
        || !hash.is_finite()
        || hash.fract() != 0.0
        || hash < 0.0
        || hash > u32::MAX as f64
    {
        report_identifier_keyword_continuation_helper_arg("p", p);
        report_identifier_keyword_continuation_helper_arg("hash", hash);
        record_site874_token_finalization_helper_deopt();
        record_synthetic_deopt(0);
        return IDENTIFIER_KEYWORD_CONTINUATION_DEOPT_SENTINEL;
    }
    let mut source_len = 0usize;
    let mut token_len = 0usize;
    let Some(result) = with_two_site874_string_args(source_arg, token_arg, |source, token| {
        source_len = source.len();
        token_len = token.len();
        identifier_keyword_hash_continuation(source, token, p as usize, hash as u32)
    }) else {
        report_identifier_keyword_continuation_helper_arg("source", source_arg);
        report_identifier_keyword_continuation_helper_arg("token", token_arg);
        report_identifier_keyword_continuation_helper_arg("p", p);
        record_site874_token_finalization_helper_deopt();
        record_synthetic_deopt(0);
        return IDENTIFIER_KEYWORD_CONTINUATION_DEOPT_SENTINEL;
    };
    let result = result.unwrap_or_else(|| {
        record_site874_token_finalization_helper_deopt();
        record_synthetic_deopt(0);
        IDENTIFIER_KEYWORD_CONTINUATION_DEOPT_SENTINEL
    });
    if let Some(row) = row {
        eprintln!(
            "[identifier-keyword-continuation-helper] phase=hash-return row={row} result={result} source_len={} token_len={} execute=true next=P-LEJIT-IDENTIFIER-KEYWORD-CONTINUATION-GENERATED-BODY-RETURN-PROGRESS-2026-09-10",
            source_len,
            token_len,
        );
    }
    result
}

fn site874_word_run_continuation_helper_trace_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE874_WORD_RUN_CONTINUATION_HELPER_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

fn report_site874_word_run_continuation_helper_arg(label: &str, arg: f64) {
    if !site874_word_run_continuation_helper_trace_enabled() {
        return;
    }
    let quieted = osr_quieted_borrowed_string_ptr(arg).is_some();
    let boxed = is_boxed_value(arg);
    let tag = boxed.then(|| extract_boxed_tag(arg) as u64);
    let owned =
        with_current_osr_owned_string_results(|owned| owned.peek(arg).is_some()).unwrap_or(false);
    eprintln!(
        "[site874-word-run-continuation-helper-arg] {label} bits=0x{:016x} boxed={} tag={:?} quieted_borrowed_string={} owned_string_result={}",
        arg.to_bits(),
        boxed,
        tag,
        quieted,
        owned
    );
}

#[allow(dead_code)]
pub(super) fn site874_word_run_continuation_pack(
    source: &str,
    token: &str,
    start_p: usize,
) -> Option<i64> {
    if start_p > source.encode_utf16().count() {
        return None;
    }
    let mut exports = 0u64;
    let mut functions = 0u64;
    let mut consts = 0u64;
    let mut checksum = 0u32;
    let mut current_token = Site874StreamingToken::new();
    for unit in token.encode_utf16() {
        if !site874_is_ascii_word_unit(unit) {
            return None;
        }
        current_token.push_ascii_word_unit(unit);
    }
    for unit in source.encode_utf16().skip(start_p) {
        if site874_is_ascii_word_unit(unit) {
            current_token.push_ascii_word_unit(unit);
        } else {
            site874_finalize_streaming_token(
                &mut current_token,
                &mut checksum,
                &mut exports,
                &mut functions,
                &mut consts,
            );
        }
    }
    site874_finalize_streaming_token(
        &mut current_token,
        &mut checksum,
        &mut exports,
        &mut functions,
        &mut consts,
    );
    if exports > SITE874_WORD_RUN_CONTINUATION_COUNT_MASK
        || functions > SITE874_WORD_RUN_CONTINUATION_COUNT_MASK
        || consts > SITE874_WORD_RUN_CONTINUATION_COUNT_MASK
    {
        return None;
    }
    Some(
        (u64::from(checksum)
            | (exports << SITE874_WORD_RUN_CONTINUATION_EXPORT_SHIFT)
            | (functions << SITE874_WORD_RUN_CONTINUATION_FUNCTION_SHIFT)
            | (consts << SITE874_WORD_RUN_CONTINUATION_CONST_SHIFT)) as i64,
    )
}

#[allow(dead_code)]
pub(super) extern "C" fn runtime_site874_word_run_continuation_pack(
    source_arg: f64,
    token_arg: f64,
    p: f64,
) -> i64 {
    let Some(source) = site874_string_arg(source_arg) else {
        report_site874_word_run_continuation_helper_arg("source", source_arg);
        report_site874_word_run_continuation_helper_arg("token", token_arg);
        report_site874_word_run_continuation_helper_arg("p", p);
        record_site874_token_finalization_helper_deopt();
        record_synthetic_deopt(0);
        return SITE874_TOKEN_FINALIZATION_DEOPT_SENTINEL;
    };
    let Some(token) = site874_string_arg(token_arg) else {
        report_site874_word_run_continuation_helper_arg("source", source_arg);
        report_site874_word_run_continuation_helper_arg("token", token_arg);
        report_site874_word_run_continuation_helper_arg("p", p);
        record_site874_token_finalization_helper_deopt();
        record_synthetic_deopt(0);
        return SITE874_TOKEN_FINALIZATION_DEOPT_SENTINEL;
    };
    if !p.is_finite() || p.fract() != 0.0 || p < 0.0 {
        report_site874_word_run_continuation_helper_arg("p", p);
        record_site874_token_finalization_helper_deopt();
        record_synthetic_deopt(0);
        return SITE874_TOKEN_FINALIZATION_DEOPT_SENTINEL;
    }
    match site874_word_run_continuation_pack(source.as_str(), token.as_str(), p as usize) {
        Some(packed) => record_site874_word_run_continuation_helper(packed),
        None => {
            record_site874_token_finalization_helper_deopt();
            record_synthetic_deopt(0);
            SITE874_TOKEN_FINALIZATION_DEOPT_SENTINEL
        }
    }
}

fn site874_word_run_continuation_export_delta(packed: i64) -> u64 {
    ((packed as u64) >> SITE874_WORD_RUN_CONTINUATION_EXPORT_SHIFT)
        & SITE874_WORD_RUN_CONTINUATION_COUNT_MASK
}

fn site874_word_run_continuation_function_delta(packed: i64) -> u64 {
    ((packed as u64) >> SITE874_WORD_RUN_CONTINUATION_FUNCTION_SHIFT)
        & SITE874_WORD_RUN_CONTINUATION_COUNT_MASK
}

fn site874_word_run_continuation_const_delta(packed: i64) -> u64 {
    ((packed as u64) >> SITE874_WORD_RUN_CONTINUATION_CONST_SHIFT)
        & SITE874_WORD_RUN_CONTINUATION_COUNT_MASK
}

fn record_site874_word_run_continuation_helper(packed: i64) -> i64 {
    if site874_token_finalization_counters_enabled() {
        SITE874_TOKEN_FINALIZATION_HELPER_CALLS.fetch_add(1, Ordering::Relaxed);
        SITE874_TOKEN_FINALIZATION_HELPER_CHECKSUM_DELTA_SUM.fetch_add(
            u64::from(site874_token_finalization_checksum_delta(packed)),
            Ordering::Relaxed,
        );
        SITE874_TOKEN_FINALIZATION_HELPER_EXPORTS.fetch_add(
            site874_word_run_continuation_export_delta(packed),
            Ordering::Relaxed,
        );
        SITE874_TOKEN_FINALIZATION_HELPER_FUNCTIONS.fetch_add(
            site874_word_run_continuation_function_delta(packed),
            Ordering::Relaxed,
        );
        SITE874_TOKEN_FINALIZATION_HELPER_CONSTS.fetch_add(
            site874_word_run_continuation_const_delta(packed),
            Ordering::Relaxed,
        );
    }
    packed
}

pub(super) fn record_site874_token_finalization_helper(packed: i64) -> i64 {
    if site874_token_finalization_counters_enabled() {
        SITE874_TOKEN_FINALIZATION_HELPER_CALLS.fetch_add(1, Ordering::Relaxed);
        SITE874_TOKEN_FINALIZATION_HELPER_CHECKSUM_DELTA_SUM.fetch_add(
            u64::from(site874_token_finalization_checksum_delta(packed)),
            Ordering::Relaxed,
        );
        match site874_token_finalization_kind(packed) {
            SITE874_TOKEN_KIND_EXPORT => &SITE874_TOKEN_FINALIZATION_HELPER_EXPORTS,
            SITE874_TOKEN_KIND_FUNCTION => &SITE874_TOKEN_FINALIZATION_HELPER_FUNCTIONS,
            SITE874_TOKEN_KIND_CONST => &SITE874_TOKEN_FINALIZATION_HELPER_CONSTS,
            _ => &SITE874_TOKEN_FINALIZATION_HELPER_OTHERS,
        }
        .fetch_add(1, Ordering::Relaxed);
    }
    packed
}

fn record_site874_token_finalization_helper_for(source: &str, s: &str) -> i64 {
    let packed = record_site874_token_finalization_helper(site874_token_finalization_pack(s));
    report_site874_token_finalization_token_preview(source, s, packed);
    packed
}

pub(super) fn record_site874_token_finalization_helper_deopt() {
    if site874_token_finalization_counters_enabled() {
        SITE874_TOKEN_FINALIZATION_HELPER_DEOPTS.fetch_add(1, Ordering::Relaxed);
    }
}

pub(super) fn report_site874_token_finalization_counters() {
    if !site874_token_finalization_counters_enabled() {
        return;
    }
    let calls = SITE874_TOKEN_FINALIZATION_HELPER_CALLS.swap(0, Ordering::Relaxed);
    let exports = SITE874_TOKEN_FINALIZATION_HELPER_EXPORTS.swap(0, Ordering::Relaxed);
    let functions = SITE874_TOKEN_FINALIZATION_HELPER_FUNCTIONS.swap(0, Ordering::Relaxed);
    let consts = SITE874_TOKEN_FINALIZATION_HELPER_CONSTS.swap(0, Ordering::Relaxed);
    let others = SITE874_TOKEN_FINALIZATION_HELPER_OTHERS.swap(0, Ordering::Relaxed);
    let deopts = SITE874_TOKEN_FINALIZATION_HELPER_DEOPTS.swap(0, Ordering::Relaxed);
    let checksum_delta_sum =
        SITE874_TOKEN_FINALIZATION_HELPER_CHECKSUM_DELTA_SUM.swap(0, Ordering::Relaxed);
    if calls != 0 || deopts != 0 {
        eprintln!(
            "[site874-token-finalization-counters] calls={} export={} function={} const={} other={} deopts={} checksum_delta_sum={}",
            calls, exports, functions, consts, others, deopts, checksum_delta_sum
        );
    }
}

pub(super) fn site874_raw_backedge_continuation_pc(
    frame: &Frame<'_>,
    entry_pc: usize,
    end_pc: usize,
) -> Option<usize> {
    let backedge_pc = previous_instruction_pc(frame.bytecode, end_pc)?;
    if !matches!(op_at_pc(frame.bytecode, backedge_pc), Some(Op::Jump)) {
        return None;
    }
    let backedge_target = jump_target_at(frame.bytecode, backedge_pc, Op::Jump)?;
    if backedge_target != entry_pc {
        return None;
    }
    let mut token_reset_store_ready = false;
    let mut p_progress_store_ready = false;
    for pc in instruction_pcs(frame.bytecode, entry_pc, end_pc.min(frame.bytecode.len())) {
        match local_operand_at(frame.bytecode, pc, Op::StoreLocal) {
            Some(5) => token_reset_store_ready = true,
            Some(7) => p_progress_store_ready = true,
            _ => {}
        }
    }
    (token_reset_store_ready && p_progress_store_ready).then_some(backedge_target)
}

pub(super) fn emit_site874_token_finalization_continuation_contract_probe(
    frame: &Frame<'_>,
    site_pc: usize,
    entry_pc: usize,
    end_pc: usize,
    compile_result: &str,
) {
    use std::sync::atomic::{AtomicBool, Ordering};
    static SITE874_TOKEN_FINALIZATION_CONTINUATION_CONTRACT_PROBE_EMITTED: AtomicBool =
        AtomicBool::new(false);
    if SITE874_TOKEN_FINALIZATION_CONTINUATION_CONTRACT_PROBE_EMITTED.swap(true, Ordering::Relaxed)
    {
        return;
    }
    let post_end_live_slots =
        post_loop_direct_load_local_slots(frame.bytecode, end_pc, frame.locals.len());
    let post_end_live_named = post_end_live_slots
        .iter()
        .map(|slot| {
            let name = frame
                .locals_names
                .get(*slot)
                .map(|d| d.name.as_str())
                .unwrap_or("<missing>");
            format!("{slot}:{name}")
        })
        .collect::<Vec<_>>();
    let final_publication_slots = [1usize, 2, 3, 4];
    let continuation_kind = if final_publication_slots
        .iter()
        .all(|slot| post_end_live_slots.contains(slot))
        && !post_end_live_slots.contains(&5)
        && !post_end_live_slots.contains(&7)
    {
        "final-publication"
    } else {
        "unknown-or-loop-continuation"
    };
    let source_entry_window = instruction_pcs(
        frame.bytecode,
        entry_pc.saturating_sub(32),
        (entry_pc + 96).min(frame.bytecode.len()),
    )
    .into_iter()
    .filter_map(|pc| op_trace_detail(frame.bytecode, pc))
    .collect::<Vec<_>>();
    let slice_tail = instruction_pcs(frame.bytecode, entry_pc, end_pc.min(frame.bytecode.len()))
        .into_iter()
        .rev()
        .take(32)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .filter_map(|pc| op_trace_detail(frame.bytecode, pc))
        .collect::<Vec<_>>();
    let source_end_window = instruction_pcs(
        frame.bytecode,
        end_pc,
        (end_pc + 96).min(frame.bytecode.len()),
    )
    .into_iter()
    .filter_map(|pc| op_trace_detail(frame.bytecode, pc))
    .collect::<Vec<_>>();
    let backedge_pc = previous_instruction_pc(frame.bytecode, end_pc)
        .filter(|pc| matches!(op_at_pc(frame.bytecode, *pc), Some(Op::Jump)));
    let backedge_target = backedge_pc.and_then(|pc| jump_target_at(frame.bytecode, pc, Op::Jump));
    let tail_store_slots =
        instruction_pcs(frame.bytecode, entry_pc, end_pc.min(frame.bytecode.len()))
            .into_iter()
            .filter_map(|pc| {
                local_operand_at(frame.bytecode, pc, Op::StoreLocal).map(|slot| {
                    let name = frame
                        .locals_names
                        .get(slot)
                        .map(|d| d.name.as_str())
                        .unwrap_or("<missing>");
                    format!("{pc}:{slot}:{name}")
                })
            })
            .collect::<Vec<_>>();
    let token_reset_store_ready = tail_store_slots
        .iter()
        .any(|store| store.contains(":5:token"));
    let p_progress_store_ready = tail_store_slots.iter().any(|store| store.contains(":7:p"));
    let backedge_targets_entry = backedge_target == Some(entry_pc);
    let raw_backedge_continuation_pc =
        site874_raw_backedge_continuation_pc(frame, entry_pc, end_pc);
    let raw_backedge_continuation_ready = raw_backedge_continuation_pc.is_some();
    let invoke_publication_rule = "successful-osr-invoke-publishes-frame-pc-to-source_end_pc";
    eprintln!(
        "[site874-token-finalization-continuation-contract] site={site_pc} source_entry_pc={entry_pc} source_end_pc={end_pc} compile_result={compile_result} invoke_publication_rule={invoke_publication_rule} published_pc={end_pc} continuation_kind={continuation_kind} final_publication_slots={final_publication_slots:?} post_end_live_slots={post_end_live_slots:?} post_end_live_named={post_end_live_named:?} backedge_pc={backedge_pc:?} backedge_target={backedge_target:?} backedge_targets_entry={backedge_targets_entry} tail_store_slots={tail_store_slots:?} token_reset_store_ready={token_reset_store_ready} p_progress_store_ready={p_progress_store_ready} raw_backedge_continuation_pc={raw_backedge_continuation_pc:?} raw_backedge_continuation_ready={raw_backedge_continuation_ready} source_entry_window={source_entry_window:?} slice_tail={slice_tail:?} source_end_window={source_end_window:?} execute=false next=derive-site874-generated-continuation-override-before-execution"
    );
}

pub(super) extern "C" fn runtime_site874_token_finalization_string_consumers(token: f64) -> i64 {
    if let Some(ptr) = osr_quieted_borrowed_string_ptr(token) {

        return record_site874_token_finalization_helper_for("quieted-borrowed", unsafe {
            (&*ptr).as_str()
        });
    }
    if is_boxed_value(token) && extract_boxed_tag(token) as u64 == VD_TAG_STRING {
        let ptr = unsafe { decode_string_ptr(token) };
        if !ptr.is_null() {

            return record_site874_token_finalization_helper_for("boxed-string", unsafe {
                (&*ptr).as_str()
            });
        }
    }
    if let Some(packed) = with_current_osr_owned_string_results(|owned| match owned.peek(token) {
        Some(Value::String(s)) => Some(record_site874_token_finalization_helper_for(
            "owned-result",
            s.as_str(),
        )),
        _ => None,
    })
    .flatten()
    {
        return packed;
    }
    record_site874_token_finalization_helper_deopt();
    record_synthetic_deopt(0);
    SITE874_TOKEN_FINALIZATION_DEOPT_SENTINEL
}
