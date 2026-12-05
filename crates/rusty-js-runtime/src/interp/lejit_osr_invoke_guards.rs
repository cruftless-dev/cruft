
use std::cell::RefCell;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use super::bytecode_utils::{instruction_pcs, next_pc_after, op_at_pc};
use super::lejit_helper_bridge::{
    mono_prop_read_publish_value_ptr_guard, mono_string_prop_read_publish_value_ptr_guard,
    mwor_publish_value_ptr_guard,
};
use super::lejit_osr_invoke_telemetry::osr_invoke_live_locals_snapshot_row;
use super::lejit_osr_memo_policy::{
    osr_livein_numeric_consts_pass, osr_livein_object_identity_specs_pass,
};
use super::lejit_osr_types::OsrCompactFrameReceiverMetadata;
use super::runtime_env::cruft_env_var;
use super::site338_mandelbrot_helpers::site338_stale_coordinate_local_table_refused;
use super::{Frame, Runtime};
use crate::value::Value;
use rusty_js_bytecode::op::Op;
use rusty_js_bytecode::LocalDescriptor;

pub(super) fn osr_stack_empty_side_exit_enabled() -> bool {
    cruft_env_var("CRUFT_LEJIT_STACK_EMPTY_SIDE_EXIT_CONSUMER")
        .map(|value| value != "0" && !value.eq_ignore_ascii_case("false"))
        .unwrap_or(true)
}

thread_local! {
    static OSR_STACK_EMPTY_SIDE_EXIT_STREAK: RefCell<Option<(usize, usize, usize, usize, u64, u8)>> = const { RefCell::new(None) };
}

pub(super) fn osr_stack_empty_side_exit_should_retire(
    frame: &Frame<'_>,
    site_pc: usize,
    source_entry_pc: usize,
    absolute_resume_pc: usize,
    local_values: &[(u16, i64)],
) -> bool {
    let mut hasher = DefaultHasher::new();
    local_values.hash(&mut hasher);
    let payload_hash = hasher.finish();
    let key = (
        frame as *const Frame<'_> as usize,
        site_pc,
        source_entry_pc,
        absolute_resume_pc,
        payload_hash,
    );
    OSR_STACK_EMPTY_SIDE_EXIT_STREAK.with(|streak| {
        let mut streak = streak.borrow_mut();
        let count = match *streak {
            Some((frame_ptr, site, entry, resume, hash, count))
                if (frame_ptr, site, entry, resume, hash) == key =>
            {
                count.saturating_add(1)
            }
            _ => 1,
        };
        *streak = Some((key.0, key.1, key.2, key.3, key.4, count));
        count >= 2
    })
}

pub(super) fn osr_region_has_internal_boolean_return_before_site(
    bytecode: &[u8],
    source_entry_pc: usize,
    source_end_pc: usize,
    site_pc: usize,
) -> bool {
    osr_region_internal_boolean_return_pc_before_site(
        bytecode,
        source_entry_pc,
        source_end_pc,
        site_pc,
    )
    .is_some()
}

pub(super) fn osr_region_internal_boolean_return_pc_before_site(
    bytecode: &[u8],
    source_entry_pc: usize,
    source_end_pc: usize,
    site_pc: usize,
) -> Option<usize> {
    if source_entry_pc >= site_pc || site_pc > source_end_pc || source_end_pc > bytecode.len() {
        return None;
    }
    instruction_pcs(bytecode, source_entry_pc, site_pc)
        .into_iter()
        .find_map(|pc| {
            if matches!(op_at_pc(bytecode, pc), Some(Op::PushTrue | Op::PushFalse)) {
                next_pc_after(bytecode, pc)
                    .filter(|next| op_at_pc(bytecode, *next) == Some(Op::Return))
            } else {
                None
            }
        })
}

pub(super) enum OsrStableGuardCandidate<'a> {
    Mwor(&'a rusty_js_jit::translator::MultiWriteOsrCandidate),
    MonoPropRead(&'a rusty_js_jit::translator::MonomorphicPropertyReadCandidate),
    MonoStringPropRead(&'a rusty_js_jit::translator::MonomorphicStringPropertyReadCandidate),
}

impl OsrStableGuardCandidate<'_> {
    fn family(&self) -> &'static str {
        match self {
            Self::Mwor(_) => "MWOR",
            Self::MonoPropRead(_) => "MONO_PROP_READ",
            Self::MonoStringPropRead(_) => "MONO_STRING_PROP_READ",
        }
    }
}

pub(super) enum OsrStableGuardVerdict {
    Passed {
        family: &'static str,
    },
    Failed {
        family: &'static str,
        snapshot_row: String,
    },
}

pub(super) enum OsrStableGuardFailClosedDisposition {
    Continue {
        family: &'static str,
    },
    PoisonCacheAndFallback {
        family: &'static str,
        snapshot_row: String,
    },
}

pub(super) fn osr_stable_guard_fail_closed_disposition(
    verdict: OsrStableGuardVerdict,
) -> OsrStableGuardFailClosedDisposition {
    match verdict {
        OsrStableGuardVerdict::Passed { family } => {
            OsrStableGuardFailClosedDisposition::Continue { family }
        }
        OsrStableGuardVerdict::Failed {
            family,
            snapshot_row,
        } => OsrStableGuardFailClosedDisposition::PoisonCacheAndFallback {
            family,
            snapshot_row,
        },
    }
}

pub(super) fn osr_stable_guard_predicate_verdict(
    rt: &Runtime,
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    locals_names: &[LocalDescriptor],
    live_locals: &[Value],
    candidate: OsrStableGuardCandidate<'_>,
) -> OsrStableGuardVerdict {
    let family = candidate.family();
    let passed = match candidate {
        OsrStableGuardCandidate::Mwor(candidate) => {
            mwor_publish_value_ptr_guard(rt, live_locals, proto, candidate)
        }
        OsrStableGuardCandidate::MonoPropRead(candidate) => {
            mono_prop_read_publish_value_ptr_guard(rt, live_locals, proto, candidate)
        }
        OsrStableGuardCandidate::MonoStringPropRead(candidate) => {
            mono_string_prop_read_publish_value_ptr_guard(rt, live_locals, proto, candidate)
        }
    };
    if passed {
        OsrStableGuardVerdict::Passed { family }
    } else {
        OsrStableGuardVerdict::Failed {
            family,
            snapshot_row: osr_invoke_live_locals_snapshot_row(locals_names, live_locals),
        }
    }
}

pub(super) enum OsrMixedDomainGuardVerdict {
    Pass,
    Skip { trace_row: String },
    Refuse { trace_row: String },
}

pub(super) struct OsrSite874WordBoundaryEntry<'a> {
    pub source: Option<&'a str>,
    pub token: Option<&'a str>,
    pub p: Option<usize>,
    pub source_len: Option<usize>,
    pub token_len: Option<usize>,
    pub prev_unit: Option<u16>,
    pub current_unit: Option<u16>,
    pub prev_is_word: bool,
    pub current_is_word: bool,
    pub entry_mid_token: bool,
}

pub(super) enum OsrSite874EntryGuardDisposition {
    Continue,
    Refuse,
    PoisonCacheAndRefuse,
    PoisonAndRefuse,
}

pub(super) enum OsrSite874ContinuationAbiDisposition {
    Continue,
    PoisonCacheAndRefuse,
}

pub(super) enum OsrEarlyInvokeAdmissionDisposition {
    Continue,
    RemoveCacheAndRefuse,
    PoisonCacheAndRefuse,
}

pub(super) fn osr_early_invoke_admission_disposition(
    frame: &Frame<'_>,
    site_pc: usize,
    source_entry_pc: usize,
    source_end_pc: usize,
    livein_numeric_consts: &[rusty_js_jit::OsrLiveInNumericConst],
    local_object_identity_specs: &[(u16, u32)],
    trace: bool,
    dynamic_call_dispatch_witness_requested: bool,
) -> OsrEarlyInvokeAdmissionDisposition {
    if !osr_livein_numeric_consts_pass(frame, site_pc, livein_numeric_consts, trace) {
        if dynamic_call_dispatch_witness_requested {
            eprintln!(
                "[dynamic-call-invoke-early-guard] site={site_pc} status=refused-livein-numeric-const source_entry_pc={source_entry_pc} source_end_pc={source_end_pc} execute=false next=P-LEJIT-DYNAMIC-CALL-LIVEIN-NUMERIC-CONST-GUARD-2026-09-04"
            );
        }
        if trace {
            eprintln!(
                "[osr-livein-numeric-const] site={site_pc} status=poisoned-stale-entry action=interpreter-fallback execute=false next=P-LEJIT-DYNAMIC-LIVEIN-PAYLOAD-OR-RECOMPILE-2026-09-02"
            );
        }
        return OsrEarlyInvokeAdmissionDisposition::PoisonCacheAndRefuse;
    }
    if !osr_livein_object_identity_specs_pass(frame, site_pc, local_object_identity_specs, trace) {
        if dynamic_call_dispatch_witness_requested {
            eprintln!(
                "[dynamic-call-invoke-early-guard] site={site_pc} status=refused-livein-object-identity source_entry_pc={source_entry_pc} source_end_pc={source_end_pc} execute=false next=P-LEJIT-DYNAMIC-LIVEIN-LOCAL-OBJECT-IDENTITY-INVOKE-VALIDATION-2026-09-30"
            );
        }
        return OsrEarlyInvokeAdmissionDisposition::PoisonCacheAndRefuse;
    }

    if site338_stale_coordinate_local_table_refused(
        site_pc,
        source_entry_pc,
        source_end_pc,
        frame.locals.len(),
    ) {
        if dynamic_call_dispatch_witness_requested {
            eprintln!(
                "[dynamic-call-invoke-early-guard] site={site_pc} status=refused-stale-coordinate-local-table source_entry_pc={source_entry_pc} source_end_pc={source_end_pc} local_count={} execute=false next=P-LEJIT-DYNAMIC-CALL-LOCAL-TABLE-COORDINATE-2026-09-04",
                frame.locals.len()
            );
        }
        if trace {
            eprintln!(
                "[site338-coordinate-local-table-invoke] site={site_pc} status=evicted-stale-local-table source_entry_pc={source_entry_pc} source_end_pc={source_end_pc} local_count={} required_local_count=26 execute=false next=derive-coordinate-independent-site338-contract",
                frame.locals.len()
            );
        }
        return OsrEarlyInvokeAdmissionDisposition::PoisonCacheAndRefuse;
    }

    OsrEarlyInvokeAdmissionDisposition::Continue
}

pub(super) fn osr_site874_word_run_continuation_slots(
    site_pc: usize,
    source_entry_pc: usize,
    source_end_pc: usize,
) -> Option<(usize, usize, usize)> {
    if site_pc == 874 && source_entry_pc == 393 && source_end_pc == 879 {
        Some((0usize, 5usize, 7usize))
    } else if site_pc == 550 && source_entry_pc == 149 && source_end_pc == 555 {
        Some((5usize, 10usize, 11usize))
    } else {
        None
    }
}

pub(super) fn osr_site874_word_boundary_entry(
    locals: &[Value],
    slots: (usize, usize, usize),
) -> OsrSite874WordBoundaryEntry<'_> {
    let (source_slot, token_slot, p_slot) = slots;
    let source = locals.get(source_slot).and_then(|value| match value {
        Value::String(s) => Some(s.as_str()),
        _ => None,
    });
    let token = locals.get(token_slot).and_then(|value| match value {
        Value::String(s) => Some(s.as_str()),
        _ => None,
    });
    let p = locals.get(p_slot).and_then(|value| match value {
        Value::Number(n) if n.is_finite() && n.fract() == 0.0 && *n >= 0.0 => Some(*n as usize),
        _ => None,
    });
    let code_unit_at = |s: &str, idx: usize| s.encode_utf16().nth(idx);
    let is_word = |unit: Option<u16>| {
        matches!(
            unit,
            Some(95) | Some(48..=57) | Some(65..=90) | Some(97..=122)
        )
    };
    let prev_unit = source
        .and_then(|s| p.and_then(|idx| idx.checked_sub(1).and_then(|prev| code_unit_at(s, prev))));
    let current_unit = source.and_then(|s| p.and_then(|idx| code_unit_at(s, idx)));
    let prev_is_word = is_word(prev_unit);
    let current_is_word = is_word(current_unit);
    let entry_mid_token =
        token.map(|s| !s.is_empty()).unwrap_or(false) && prev_is_word && current_is_word;
    OsrSite874WordBoundaryEntry {
        source,
        token,
        p,
        source_len: source.map(|s| s.encode_utf16().count()),
        token_len: token.map(|s| s.len()),
        prev_unit,
        current_unit,
        prev_is_word,
        current_is_word,
        entry_mid_token,
    }
}

pub(super) fn osr_site874_word_entry_guard_disposition(
    locals: &[Value],
    slots: Option<(usize, usize, usize)>,
    site_pc: usize,
    source_entry_pc: usize,
    source_end_pc: usize,
    trace: bool,
    boundary_witness: bool,
    word_run_policy_enabled: bool,
    token_finalization_string_consumers_unit_lowering: bool,
    full_loop_admission: bool,
) -> OsrSite874EntryGuardDisposition {
    let Some(slots) = slots else {
        return OsrSite874EntryGuardDisposition::Continue;
    };
    if !word_run_policy_enabled {
        if trace || boundary_witness {
            eprintln!(
                "[site874-word-run-continuation-entry-guard] site={site_pc} source_entry_pc={source_entry_pc} source_end_pc={source_end_pc} admitted=false execute=false reason=policy-disabled next=derive-generated-invocation-abi-before-default"
            );
        }
        return OsrSite874EntryGuardDisposition::PoisonAndRefuse;
    }

    let boundary = osr_site874_word_boundary_entry(locals, slots);
    if !boundary.entry_mid_token {
        if trace || boundary_witness {
            eprintln!(
                "[site874-word-run-continuation-entry-guard] site={site_pc} source_entry_pc={source_entry_pc} source_end_pc={source_end_pc} p={:?} token={:?} prev_unit={:?} current_unit={:?} admitted=false execute=false next=derive-generated-boundary-entry-separate-lowering",
                boundary.p,
                boundary.token,
                boundary.prev_unit,
                boundary.current_unit,
            );
        }
        return OsrSite874EntryGuardDisposition::Refuse;
    }

    if trace || boundary_witness {
        eprintln!(
            "[site874-word-run-continuation-entry-guard] site={site_pc} source_entry_pc={source_entry_pc} source_end_pc={source_end_pc} p={:?} token={:?} prev_unit={:?} current_unit={:?} admitted=true execute=true next=observe-generated-word-run-continuation-byte-parity",
            boundary.p,
            boundary.token,
            boundary.prev_unit,
            boundary.current_unit,
        );
    }

    if token_finalization_string_consumers_unit_lowering || full_loop_admission {
        if trace || boundary_witness {
            eprintln!(
                "[site874-token-boundary-admission-guard] site={site_pc} source_entry_pc={source_entry_pc} source_end_pc={source_end_pc} p={:?} token={:?} prev_unit={:?} current_unit={:?} action=refuse-mid-token-entry execute=false next=P-LEJIT-DYNAMIC-CALL-OWNED-STRING-BYTE-PARITY-2026-09-04",
                boundary.p,
                boundary.token,
                boundary.prev_unit,
                boundary.current_unit,
            );
        }
        return OsrSite874EntryGuardDisposition::PoisonCacheAndRefuse;
    }

    OsrSite874EntryGuardDisposition::Continue
}

pub(super) fn osr_site874_continuation_abi_disposition(
    slots: Option<(usize, usize, usize)>,
    site_pc: usize,
    source_entry_pc: usize,
    source_end_pc: usize,
    osr_scalar_payload_slots: &[usize],
    osr_storeback_slots: &[usize],
    trace: bool,
    boundary_witness: bool,
    word_run_policy_enabled: bool,
) -> OsrSite874ContinuationAbiDisposition {
    if !word_run_policy_enabled || slots.is_none() {
        return OsrSite874ContinuationAbiDisposition::Continue;
    }

    let site874_contract_ready = site_pc == 874
        && source_entry_pc == 393
        && source_end_pc == 879
        && osr_scalar_payload_slots == [0, 5, 7, 1, 2, 3, 4]
        && osr_storeback_slots == [1, 2, 3, 4];
    let site550_contract_ready = site_pc == 550
        && source_entry_pc == 149
        && source_end_pc == 555
        && osr_scalar_payload_slots == [5, 10, 11, 0, 7, 8, 9]
        && osr_storeback_slots == [0, 7, 8, 9];

    if site874_contract_ready || site550_contract_ready {
        return OsrSite874ContinuationAbiDisposition::Continue;
    }

    if trace || boundary_witness {
        eprintln!(
            "[site874-word-run-continuation-abi-gate] site={site_pc} source_entry_pc={source_entry_pc} source_end_pc={source_end_pc} admitted=false execute=false reason=payload-storeback-contract-mismatch payload_slots={osr_scalar_payload_slots:?} storeback_slots={osr_storeback_slots:?} next=P-LEJIT-SCANNER-GENERATED-WORD-RUN-CONTINUATION-ABI-SHAPE-SPLIT-2026-09-10"
        );
    }
    OsrSite874ContinuationAbiDisposition::PoisonCacheAndRefuse
}

pub(super) struct OsrSite135CompactObjectOwnershipCarrier {
    owned_by_compact_receiver: bool,
    trace_row: Option<String>,
}

impl OsrSite135CompactObjectOwnershipCarrier {
    pub(super) fn skips_object_guards(&self) -> bool {
        self.owned_by_compact_receiver
    }

    pub(super) fn trace_row(&self) -> Option<&str> {
        self.trace_row.as_deref()
    }
}

pub(super) fn osr_site135_compact_object_ownership_carrier(
    site_pc: usize,
    metadata: Option<&OsrCompactFrameReceiverMetadata>,
    object_slots: &[u16],
    stable_object_preload_slot_contains: impl Fn(usize) -> bool,
    string_direct_charcode_receiver_slots: &[u16],
) -> OsrSite135CompactObjectOwnershipCarrier {
    let owned_by_compact_receiver = metadata.is_some_and(|metadata| {
        object_slots
            .iter()
            .filter(|slot| !stable_object_preload_slot_contains(usize::from(**slot)))
            .filter(|slot| !string_direct_charcode_receiver_slots.contains(slot))
            .all(|slot| {
                let slot = usize::from(*slot);
                slot == metadata.bound_receiver_slot
                    || slot == metadata.write_receiver_slot
                    || slot == metadata.inner_read_receiver_slot
            })
    });
    let trace_row = owned_by_compact_receiver.then(|| {
        format!(
            "[osr-trace] try_osr_invoke site={site_pc} skip object mixed-domain guards owned_by_compact_receiver=true"
        )
    });
    OsrSite135CompactObjectOwnershipCarrier {
        owned_by_compact_receiver,
        trace_row,
    }
}

pub(super) fn osr_mixed_domain_skip_row(
    site_pc: usize,
    domain: &'static str,
    slot: u16,
    reason: &'static str,
) -> OsrMixedDomainGuardVerdict {
    OsrMixedDomainGuardVerdict::Skip {
        trace_row: format!(
            "[osr-trace] try_osr_invoke site={site_pc} skip {domain} mixed-domain guard slot={slot} reason={reason}"
        ),
    }
}

pub(super) fn osr_mixed_domain_object_value_verdict(
    site_pc: usize,
    slot: u16,
    value: &Value,
) -> OsrMixedDomainGuardVerdict {
    if matches!(value, Value::Object(_)) {
        OsrMixedDomainGuardVerdict::Pass
    } else {
        OsrMixedDomainGuardVerdict::Refuse {
            trace_row: format!(
                "[osr-trace] try_osr_invoke site={site_pc} mixed-domain object guard failed slot={slot} value={value:?}"
            ),
        }
    }
}
