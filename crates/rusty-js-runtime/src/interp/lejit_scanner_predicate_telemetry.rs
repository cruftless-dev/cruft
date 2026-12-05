
use std::sync::atomic::{AtomicU64, Ordering};

use super::lejit_env::scanner_codeunit_shell_timing_enabled;

static SCANNER_CODEUNIT_CHARCODE_SHELL_TIMING_COUNT: AtomicU64 = AtomicU64::new(0);
static SCANNER_CODEUNIT_CHARCODE_SHELL_TIMING_NS: AtomicU64 = AtomicU64::new(0);
static SCANNER_CODEUNIT_CODEPOINT_SHELL_TIMING_COUNT: AtomicU64 = AtomicU64::new(0);
static SCANNER_CODEUNIT_CODEPOINT_SHELL_TIMING_NS: AtomicU64 = AtomicU64::new(0);
static SCANNER_CODEUNIT_LINEBREAK_SHELL_TIMING_COUNT: AtomicU64 = AtomicU64::new(0);
static SCANNER_CODEUNIT_LINEBREAK_SHELL_TIMING_NS: AtomicU64 = AtomicU64::new(0);

static SCANNER_CODE_UNIT_ROWS: AtomicU64 = AtomicU64::new(0);
static SCANNER_CODE_UNIT_CHAR_CODE_UNCHECKED: AtomicU64 = AtomicU64::new(0);
static SCANNER_CODE_UNIT_CODE_POINT_UNCHECKED: AtomicU64 = AtomicU64::new(0);
static SCANNER_CODE_UNIT_IS_LINE_BREAK: AtomicU64 = AtomicU64::new(0);
static SCANNER_CODE_UNIT_IS_IDENTIFIER_PART: AtomicU64 = AtomicU64::new(0);
static SCANNER_CODE_UNIT_IS_IDENTIFIER_START: AtomicU64 = AtomicU64::new(0);
static SCANNER_CODE_UNIT_SCAN_IDENTIFIER: AtomicU64 = AtomicU64::new(0);
static SCANNER_CODE_UNIT_GET_IDENTIFIER_TOKEN: AtomicU64 = AtomicU64::new(0);
static SCANNER_CODE_UNIT_IS_WHITESPACE_SINGLE_LINE: AtomicU64 = AtomicU64::new(0);
static SCANNER_CODE_UNIT_IS_DIGIT: AtomicU64 = AtomicU64::new(0);
static SCANNER_CODE_UNIT_NUMERIC_PREDICATE_LEAF: AtomicU64 = AtomicU64::new(0);

pub(super) fn record_scanner_codeunit_shell_timing(label: &str, ns: u64) {
    if !scanner_codeunit_shell_timing_enabled() {
        return;
    }
    let (count, total_ns) = match label {
        "charCodeUnchecked" => (
            &SCANNER_CODEUNIT_CHARCODE_SHELL_TIMING_COUNT,
            &SCANNER_CODEUNIT_CHARCODE_SHELL_TIMING_NS,
        ),
        "codePointUnchecked" => (
            &SCANNER_CODEUNIT_CODEPOINT_SHELL_TIMING_COUNT,
            &SCANNER_CODEUNIT_CODEPOINT_SHELL_TIMING_NS,
        ),
        "isLineBreak" => (
            &SCANNER_CODEUNIT_LINEBREAK_SHELL_TIMING_COUNT,
            &SCANNER_CODEUNIT_LINEBREAK_SHELL_TIMING_NS,
        ),
        _ => return,
    };
    let row = count.fetch_add(1, Ordering::Relaxed) + 1;
    let aggregate_ns = total_ns.fetch_add(ns, Ordering::Relaxed) + ns;
    if row <= 16 || row.is_power_of_two() {
        eprintln!(
            "[scanner-codeunit-shell-timing] label={} count={} total_ns={} avg_ns={} next=P-LEJIT-SCANNER-CODEUNIT-PREDICATE-SHELL-COST-OWNER-FBM147",
            label,
            row,
            aggregate_ns,
            aggregate_ns / row,
        );
    }
}

fn scanner_label_from_source(source: &str) -> Option<&'static str> {
    if source.contains("function charCodeUnchecked(pos)") {
        Some("charCodeUnchecked")
    } else if source.contains("function codePointUnchecked(pos)") {
        Some("codePointUnchecked")
    } else if source.contains("function isIdentifierPart(") {
        Some("isIdentifierPart")
    } else if source.contains("function isIdentifierStart(") {
        Some("isIdentifierStart")
    } else if source.contains("function isLineBreak(") {
        Some("isLineBreak")
    } else if source.contains("function isWhiteSpaceSingleLine(") {
        Some("isWhiteSpaceSingleLine")
    } else if source.contains("function isDigit(") {
        Some("isDigit")
    } else if source.contains("function scanIdentifier(") {
        Some("scanIdentifier")
    } else if source.contains("function getIdentifierToken(") {
        Some("getIdentifierToken")
    } else {
        None
    }
}

fn scanner_label_from_outcome(outcome: &str) -> Option<&'static str> {
    match outcome {
        "captured-string-char-code-at" | "pre-root-captured-string-char-code-at" => {
            Some("captured-string-char-code-at")
        }
        "captured-charcode-eq-advance" | "pre-root-captured-charcode-eq-advance" => {
            Some("captured-charcode-eq-advance")
        }
        "captured-string-code-point-at" | "pre-root-captured-string-code-point-at" => {
            Some("captured-string-code-point-at")
        }
        "string-code-point-at" | "pre-root-string-code-point-at" => Some("string-code-point-at"),
        "numeric-predicate-leaf" | "pre-root-numeric-predicate-leaf" => {
            Some("numeric-predicate-leaf")
        }
        "scanner-linebreak-predicate-leaf" | "pre-root-scanner-linebreak-predicate-leaf" => {
            Some("scanner-linebreak-predicate-leaf")
        }
        "captured-scan-identifier-ascii" | "pre-root-captured-scan-identifier-ascii" => {
            Some("captured-scan-identifier-ascii")
        }
        "captured-string-keyword-map-classifier"
        | "pre-root-captured-string-keyword-map-classifier" => {
            Some("captured-string-keyword-map-classifier")
        }
        "captured-conflict-marker-trivia" | "pre-root-captured-conflict-marker-trivia" => {
            Some("captured-conflict-marker-trivia")
        }
        _ => None,
    }
}

pub(super) fn record_scanner_code_unit_predicate_callfast(
    source_text: Option<&str>,
    outcome: &str,
    kind: &str,
    name: &str,
    argc: usize,
) {
    let scanner_label = source_text
        .and_then(scanner_label_from_source)
        .or_else(|| scanner_label_from_outcome(outcome));
    let Some(scanner_label) = scanner_label else {
        return;
    };
    let row = SCANNER_CODE_UNIT_ROWS.fetch_add(1, Ordering::Relaxed) + 1;
    match scanner_label {
        "charCodeUnchecked" | "captured-string-char-code-at" | "captured-charcode-eq-advance" => {
            SCANNER_CODE_UNIT_CHAR_CODE_UNCHECKED.fetch_add(1, Ordering::Relaxed);
        }
        "codePointUnchecked" | "captured-string-code-point-at" | "string-code-point-at" => {
            SCANNER_CODE_UNIT_CODE_POINT_UNCHECKED.fetch_add(1, Ordering::Relaxed);
        }
        "isLineBreak" | "scanner-linebreak-predicate-leaf" => {
            SCANNER_CODE_UNIT_IS_LINE_BREAK.fetch_add(1, Ordering::Relaxed);
        }
        "isIdentifierPart" => {
            SCANNER_CODE_UNIT_IS_IDENTIFIER_PART.fetch_add(1, Ordering::Relaxed);
        }
        "isIdentifierStart" => {
            SCANNER_CODE_UNIT_IS_IDENTIFIER_START.fetch_add(1, Ordering::Relaxed);
        }
        "scanIdentifier" | "captured-scan-identifier-ascii" => {
            SCANNER_CODE_UNIT_SCAN_IDENTIFIER.fetch_add(1, Ordering::Relaxed);
        }
        "getIdentifierToken" | "captured-string-keyword-map-classifier" => {
            SCANNER_CODE_UNIT_GET_IDENTIFIER_TOKEN.fetch_add(1, Ordering::Relaxed);
        }
        "isWhiteSpaceSingleLine" => {
            SCANNER_CODE_UNIT_IS_WHITESPACE_SINGLE_LINE.fetch_add(1, Ordering::Relaxed);
        }
        "isDigit" => {
            SCANNER_CODE_UNIT_IS_DIGIT.fetch_add(1, Ordering::Relaxed);
        }
        "numeric-predicate-leaf" => {
            SCANNER_CODE_UNIT_NUMERIC_PREDICATE_LEAF.fetch_add(1, Ordering::Relaxed);
        }
        _ => {}
    }
    if row <= 120 || row.is_power_of_two() {
        eprintln!(
            "[scanner-code-unit-predicate-callfast-probe] row={} label={} outcome={} kind={} name={} argc={} next=derive-scanner-code-unit-predicate-body-coverage",
            row, scanner_label, outcome, kind, name, argc,
        );
    }
    if row <= 16 || row.is_power_of_two() {
        eprintln!(
            "[scanner-code-unit-predicate-callfast-summary] row={} charCodeUnchecked={} codePointUnchecked={} isLineBreak={} isIdentifierPart={} isIdentifierStart={} scanIdentifier={} getIdentifierToken={} isWhiteSpaceSingleLine={} isDigit={} numericPredicateLeaf={} next=P-LEJIT-SCANNER-CODEUNIT-PREDICATE-AGGREGATE-HOT-FAMILY-COVERAGE-FBM147",
            row,
            SCANNER_CODE_UNIT_CHAR_CODE_UNCHECKED.load(Ordering::Relaxed),
            SCANNER_CODE_UNIT_CODE_POINT_UNCHECKED.load(Ordering::Relaxed),
            SCANNER_CODE_UNIT_IS_LINE_BREAK.load(Ordering::Relaxed),
            SCANNER_CODE_UNIT_IS_IDENTIFIER_PART.load(Ordering::Relaxed),
            SCANNER_CODE_UNIT_IS_IDENTIFIER_START.load(Ordering::Relaxed),
            SCANNER_CODE_UNIT_SCAN_IDENTIFIER.load(Ordering::Relaxed),
            SCANNER_CODE_UNIT_GET_IDENTIFIER_TOKEN.load(Ordering::Relaxed),
            SCANNER_CODE_UNIT_IS_WHITESPACE_SINGLE_LINE.load(Ordering::Relaxed),
            SCANNER_CODE_UNIT_IS_DIGIT.load(Ordering::Relaxed),
            SCANNER_CODE_UNIT_NUMERIC_PREDICATE_LEAF.load(Ordering::Relaxed),
        );
    }
}
