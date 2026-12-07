use super::lejit_osr_types::{
    OsrInvokeKind, OsrStableCalleePreload, OsrStableHostGlobalPreload, OsrStableHostObjectPreload,
    OsrStableObjectUpvaluePreload, OsrStableStringUpvaluePreload,
};
use super::lejit_value_domain::{
    replace_current_osr_owned_string_results, restore_current_osr_owned_string_results,
    unbox_arg_f64, with_current_osr_owned_string_results, OsrOwnedStringResults,
};
use crate::value::{JsString, Value};
use rusty_js_jit::{
    OsrRuntimePayloadKind, OsrRuntimePayloadSlot, OsrTaggedRuntimePayloadDeoptContract,
    OsrTaggedRuntimePayloadDeoptSlot, OsrTaggedRuntimePayloadEntryAbi,
    OsrTaggedRuntimePayloadVectorAbi,
};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

const MAX_SAFE_INTEGER_F64: f64 = 9_007_199_254_740_992.0;
static TAGGED_NORMAL_RETURN_SHAPE_TRACE_ROWS: AtomicU64 = AtomicU64::new(0);
static TAGGED_NORMAL_RETURN_CARRIER_DETAIL_ROWS: AtomicU64 = AtomicU64::new(0);
static TAGGED_NORMAL_RETURN_ROOTED_CALL_DETAIL_ROWS: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug)]
pub(super) struct OsrRetainedTypedPayloadCarrier {
    pub(super) typed_slots: Vec<OsrRuntimePayloadSlot>,
    pub(super) f64_payload: Vec<f64>,
    pub(super) raw_i64_payload: Vec<i64>,
    pub(super) root_values: Vec<Value>,

    lane_values: Option<Vec<Value>>,
}

impl OsrRetainedTypedPayloadCarrier {
    pub(super) fn root_values(&self) -> &[Value] {
        &self.root_values
    }

    fn lane_value(&self, lane: usize) -> Option<&Value> {
        self.lane_values.as_ref()?.get(lane)
    }

    fn retains_deopt_lane_values(&self) -> bool {
        self.lane_values.is_some()
    }
}

#[derive(Debug)]
struct OsrNormalReturnTypedPayloadCarrier<'a> {
    typed_slots: &'a [OsrRuntimePayloadSlot],
    f64_payload: Vec<f64>,
    raw_i64_payload: Vec<i64>,
    root_values: Vec<Value>,
}

impl OsrNormalReturnTypedPayloadCarrier<'_> {
    fn root_values(&self) -> &[Value] {
        &self.root_values
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct OsrTaggedRuntimePayloadDeoptMaterialization {
    pub(super) resume_pc: u32,
    pub(super) local_values: Vec<(u16, Value)>,
    pub(super) stack_values: Vec<(u16, Value)>,
}

#[derive(Debug)]
pub(super) enum OsrTaggedRuntimePayloadCallOutcome {
    Returned(f64),
    Deopted(rusty_js_jit::DeoptRecoveredState),
}

#[derive(Clone, Copy, Debug)]
pub(super) struct OsrTaggedNormalReturnAdmission<'a> {
    pub(super) abi: &'a OsrTaggedRuntimePayloadEntryAbi,
    pub(super) typed_slots: &'a [OsrRuntimePayloadSlot],
    pub(super) storeback_slots: &'a [usize],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct OsrTaggedTypedStorebackPlan {
    storebacks: Vec<(usize, OsrRuntimePayloadKind)>,
}

#[derive(Clone, Debug)]
pub(super) struct OsrTaggedSideEffectDeoptAdmission {
    pub(super) abi: OsrTaggedRuntimePayloadEntryAbi,
    pub(super) typed_slots: Vec<OsrRuntimePayloadSlot>,
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct OsrTaggedNumericStorebackTiming {
    pub(super) admission_ns: u128,
    pub(super) carrier_ns: u128,
    pub(super) rooted_call_ns: u128,
    pub(super) commit_ns: u128,
}

#[derive(Clone, Copy, Debug, Default)]
struct OsrRetainedTypedPayloadTiming {
    storage_init_ns: u128,
    lane_materialization_ns: u128,
    root_materialization_ns: u128,
    owned_string_registration_ns: u128,
    contract_copy_ns: u128,
}

#[derive(Clone, Copy, Debug, Default)]
struct OsrTaggedPayloadCallTiming {
    root_install_ns: u128,
    stale_deopt_clear_ns: u128,
    stale_deopt_clear_skipped: bool,
    deopt_setup_ns: u128,
    generated_call_ns: u128,
    deopt_restore_ns: u128,
    root_teardown_ns: u128,
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct OsrRuntimePayloadContinuationExecutionFacts {
    pub(super) has_continuation_contract: bool,
    pub(super) explicit_install_and_call_probe: bool,
    pub(super) string_direct_normal_return_contract: bool,
    pub(super) packed_read_default_policy: bool,
    pub(super) bounded_numeric_continuation_policy: bool,

    pub(super) stable_local_callable_numeric_continuation: bool,
    pub(super) bytecode_policy_window: bool,
    pub(super) string_direct_guard_valid: bool,
    pub(super) result_abi_matches_payload: bool,
    pub(super) deopt_sites_empty: bool,
    pub(super) output_covers_storeback: bool,
}

pub(super) struct StableLocalCallableNumericContinuationFacts<'a> {
    pub(super) has_continuation_contract: bool,
    pub(super) scalar_object_payload_slots: &'a [usize],
    pub(super) local_object_identity_specs: &'a [(u16, u32)],
    pub(super) snapshot: &'a [Value],
    pub(super) string_direct_slots_empty: bool,
    pub(super) deopt_sites_empty: bool,
    pub(super) osr_resume_mode: bool,
    pub(super) mixed_arity_matches_payload: bool,
    pub(super) storeback_len: usize,
    pub(super) output_len: usize,
    pub(super) normalized_normal_return_control: bool,
}

pub(super) fn stable_local_callable_numeric_continuation_ready(
    facts: StableLocalCallableNumericContinuationFacts<'_>,
) -> bool {
    facts.has_continuation_contract
        && facts.scalar_object_payload_slots.len() == 1
        && facts.local_object_identity_specs.len() == 1
        && facts.local_object_identity_specs.iter().all(|(slot, id)| {
            facts
                .scalar_object_payload_slots
                .contains(&usize::from(*slot))
                && matches!(
                    facts.snapshot.get(usize::from(*slot)),
                    Some(Value::Object(current)) if current.0 == *id
                )
        })
        && facts.string_direct_slots_empty
        && facts.deopt_sites_empty
        && !facts.osr_resume_mode
        && facts.mixed_arity_matches_payload
        && facts.storeback_len == 1
        && facts.output_len >= 1
        && facts.normalized_normal_return_control
}

pub(super) fn osr_runtime_payload_continuation_execution_ready(
    facts: OsrRuntimePayloadContinuationExecutionFacts,
) -> bool {
    facts.has_continuation_contract
        && (facts.explicit_install_and_call_probe
            || facts.string_direct_normal_return_contract
            || facts.packed_read_default_policy
            || facts.bounded_numeric_continuation_policy
            || facts.stable_local_callable_numeric_continuation
            || facts.bytecode_policy_window)
        && facts.string_direct_guard_valid
        && facts.result_abi_matches_payload
        && facts.deopt_sites_empty
        && facts.output_covers_storeback
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct StringDirectSingleStorebackNormalReturnFacts {
    pub(super) string_direct_guard_valid: bool,
    pub(super) object_payload_slots_empty: bool,
    pub(super) mixed_arity_matches_payload: bool,
    pub(super) output_len: usize,
}

pub(super) fn string_direct_two_storeback_normal_return_ready(
    compiled: &rusty_js_jit::CompiledFn,
    facts: StringDirectSingleStorebackNormalReturnFacts,
) -> bool {
    compiled.runtime_payload_continuation_contract.is_some()
        && !compiled.string_direct_charcode_receiver_slots.is_empty()
        && facts.string_direct_guard_valid
        && facts.object_payload_slots_empty
        && facts.mixed_arity_matches_payload
        && compiled.deopt_sites.is_empty()
        && !compiled.osr_resume_mode
        && compiled.osr_storeback_slots.len() == 2
        && facts.output_len == 2
        && compiled.normalized_osr_normal_return_control
}

pub(super) fn string_direct_single_storeback_normal_return_ready(
    compiled: &rusty_js_jit::CompiledFn,
    facts: StringDirectSingleStorebackNormalReturnFacts,
) -> bool {
    let Some(contract) = compiled.runtime_payload_continuation_contract.as_ref() else {
        return false;
    };
    let Some(typed_slots) = contract.typed_slots() else {
        return false;
    };
    matches!(
        typed_slots.as_slice(),
        [
            OsrRuntimePayloadSlot {
                kind: OsrRuntimePayloadKind::String,
                ..
            },
            OsrRuntimePayloadSlot {
                kind: OsrRuntimePayloadKind::NumericF64,
                ..
            },
            OsrRuntimePayloadSlot {
                kind: OsrRuntimePayloadKind::NumericF64,
                ..
            },
        ]
    ) && compiled.string_direct_charcode_receiver_slots.len() == 1
        && contract.storeback_slots.len() == 1
        && facts.string_direct_guard_valid
        && facts.object_payload_slots_empty
        && facts.mixed_arity_matches_payload
        && facts.output_len == 1
        && compiled.deopt_sites.is_empty()
        && !compiled.osr_resume_mode
        && compiled.normalized_osr_normal_return_control
}

pub(super) fn osr_tagged_normal_return_admission(
    compiled: &rusty_js_jit::CompiledFn,
) -> Option<OsrTaggedNormalReturnAdmission<'_>> {
    let contract = compiled.runtime_payload_continuation_contract.as_ref()?;
    let fact = compiled.tagged_normal_return_fact.as_ref()?;
    let abi = &fact.abi;
    let typed_slots = fact.typed_slots.as_slice();
    let storeback_slots = fact.storeback_slots.as_slice();
    if !matches!(
        compiled.func,
        rusty_js_jit::JitFn::ArityOsrTaggedRuntimePayload(_)
    ) || abi.storeback_lane_count != storeback_slots.len()
        || compiled.osr_storeback_slots != storeback_slots
        || !storeback_slots
            .iter()
            .all(|slot| contract.runtime_numeric_payload_slots.contains(slot))
        || typed_slots.is_empty()
        || abi.vector.lane_count != typed_slots.len()
        || !abi
            .vector
            .kinds
            .iter()
            .copied()
            .eq(typed_slots.iter().map(|slot| slot.kind))
        || !compiled.deopt_sites.is_empty()
        || compiled.osr_resume_mode
        || !compiled.normalized_osr_normal_return_control
    {
        return None;
    }
    Some(OsrTaggedNormalReturnAdmission {
        abi,
        typed_slots,
        storeback_slots,
    })
}

pub(super) fn osr_tagged_typed_storeback_plan(
    compiled: &rusty_js_jit::CompiledFn,
) -> Option<OsrTaggedTypedStorebackPlan> {
    let fact = compiled.tagged_normal_return_fact.as_ref()?;
    let abi = &fact.abi;
    let typed_slots = fact.typed_slots.as_slice();
    let storeback_slots = fact.storeback_slots.as_slice();
    if !matches!(
        compiled.func,
        rusty_js_jit::JitFn::ArityOsrTaggedRuntimePayload(_)
    ) || abi.storeback_lane_count != storeback_slots.len()
        || compiled.osr_storeback_slots != storeback_slots
        || typed_slots.is_empty()
        || abi.vector.lane_count != typed_slots.len()
        || !abi
            .vector
            .kinds
            .iter()
            .copied()
            .eq(typed_slots.iter().map(|slot| slot.kind))
    {
        return None;
    }

    let mut storebacks = Vec::with_capacity(storeback_slots.len());
    for &storeback_slot in storeback_slots {
        let kind = typed_slots
            .iter()
            .find(|typed_slot| typed_slot.slot == storeback_slot)
            .map(|typed_slot| typed_slot.kind)?;
        if !matches!(
            kind,
            OsrRuntimePayloadKind::NumericF64 | OsrRuntimePayloadKind::ObjectIdentity
        ) {
            return None;
        }
        storebacks.push((storeback_slot, kind));
    }
    Some(OsrTaggedTypedStorebackPlan { storebacks })
}

pub(super) fn osr_tagged_side_effect_deopt_admission(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    compiled: &rusty_js_jit::CompiledFn,
) -> Option<OsrTaggedSideEffectDeoptAdmission> {
    let contract = compiled.runtime_payload_continuation_contract.as_ref()?;
    let abi = contract.tagged_entry_abi()?;
    let typed_slots = contract.typed_slots()?;
    if !matches!(
        compiled.func,
        rusty_js_jit::JitFn::ArityOsrTaggedRuntimePayload(_)
    ) || typed_slots.is_empty()
        || abi.vector.lane_count != typed_slots.len()
        || !abi
            .vector
            .kinds
            .iter()
            .copied()
            .eq(typed_slots.iter().map(|slot| slot.kind))
        || compiled.deopt_sites.is_empty()
        || !compiled.deopt_sites.iter().all(|site| {
            super::lejit_entry_deopt::entry_side_effect_tagged_runtime_payload_site_allowed(
                proto,
                site,
                &compiled.tagged_runtime_payload_deopt_domain_maps,
            )
        })
    {
        return None;
    }
    Some(OsrTaggedSideEffectDeoptAdmission { abi, typed_slots })
}

pub(super) fn osr_tagged_zero_storeback_normal_return_admission(
    compiled: &rusty_js_jit::CompiledFn,
) -> Option<OsrTaggedNormalReturnAdmission<'_>> {
    let admission = osr_tagged_normal_return_admission(compiled)?;
    admission.storeback_slots.is_empty().then_some(admission)
}

pub(super) fn osr_tagged_entry_compile_admission(
    scalar_contract: &rusty_js_jit::OsrScalarStorebackContract,
    runtime_contract: &rusty_js_jit::OsrRuntimePayloadContinuationContract,
) -> Option<OsrTaggedRuntimePayloadEntryAbi> {
    let abi = runtime_contract.tagged_entry_abi()?;
    (runtime_contract.matches_scalar_storeback_contract(scalar_contract)
        && runtime_contract.storeback_slots.iter().all(|slot| {
            runtime_contract
                .runtime_numeric_payload_slots
                .contains(slot)
        }))
    .then_some(abi)
}

pub(super) fn osr_tagged_numeric_storeback_commit_plan(
    admission: &OsrTaggedNormalReturnAdmission<'_>,
    out: &[f64],
    frame_local_count: usize,
) -> Option<Vec<(usize, Value)>> {
    if out.len() != admission.storeback_slots.len()
        || admission
            .storeback_slots
            .iter()
            .any(|slot| *slot >= frame_local_count)
    {
        return None;
    }
    Some(
        admission
            .storeback_slots
            .iter()
            .copied()
            .zip(out.iter().copied())
            .map(|(slot, value)| (slot, Value::Number(value)))
            .collect(),
    )
}

pub(super) fn osr_tagged_typed_storeback_commit_plan(
    rt: &super::Runtime,
    plan: &OsrTaggedTypedStorebackPlan,
    out: &[f64],
    frame_local_count: usize,
) -> Option<Vec<(usize, Value)>> {
    if out.len() != plan.storebacks.len()
        || plan
            .storebacks
            .iter()
            .any(|(slot, _)| *slot >= frame_local_count)
    {
        return None;
    }
    plan.storebacks
        .iter()
        .copied()
        .zip(out.iter().copied())
        .map(|((slot, kind), value)| {
            let value = match kind {
                OsrRuntimePayloadKind::NumericF64 => Value::Number(value),
                OsrRuntimePayloadKind::ObjectIdentity => {
                    let id = rusty_js_gc::ObjectId(u32::try_from(value.to_bits()).ok()?);
                    rt.heap.get(id)?;
                    Value::Object(id)
                }
                OsrRuntimePayloadKind::String => return None,
            };
            Some((slot, value))
        })
        .collect()
}

pub(super) fn osr_commit_tagged_numeric_storeback(
    frame: &mut super::Frame<'_>,
    admission: &OsrTaggedNormalReturnAdmission<'_>,
    out: &[f64],
) -> bool {
    if out.len() != admission.storeback_slots.len()
        || admission
            .storeback_slots
            .iter()
            .any(|slot| *slot >= frame.locals.len())
    {
        return false;
    }
    for (slot, value) in admission
        .storeback_slots
        .iter()
        .copied()
        .zip(out.iter().copied())
    {
        frame.write_local(slot, Value::Number(value));
    }
    true
}

pub(super) fn osr_execute_tagged_numeric_storeback_normal_return(
    rt: &mut super::Runtime,
    frame: &mut super::Frame<'_>,
    compiled: &rusty_js_jit::CompiledFn,
    site_pc: usize,
    snapshot: &[Value],
    owned_string_results: &mut OsrOwnedStringResults,
) -> Option<OsrTaggedNumericStorebackTiming> {
    if !tagged_normal_return_site_is_selected(site_pc) {
        return None;
    }
    let measure = super::runtime_env::runtime_env_truthy(
        "CRUFT_LEJIT_TAGGED_NUMERIC_STOREBACK_NORMAL_RETURN_TIMING",
    );
    let admission_t0 = measure.then(std::time::Instant::now);
    let Some(admission) = osr_tagged_normal_return_admission(compiled) else {
        return None;
    };
    let admission_ns = admission_t0.map_or(0, |t0| t0.elapsed().as_nanos());
    if admission.storeback_slots.is_empty() {
        return None;
    }
    let carrier_t0 = measure.then(std::time::Instant::now);
    let mut carrier_detail = OsrRetainedTypedPayloadTiming::default();
    let Some(carrier) = osr_normal_return_typed_payload_from_snapshot_with_timing(
        admission.typed_slots,
        snapshot,
        owned_string_results,
        measure.then_some(&mut carrier_detail),
    ) else {
        return None;
    };
    let carrier_ns = carrier_t0.map_or(0, |t0| t0.elapsed().as_nanos());
    if super::runtime_env::runtime_env_truthy(
        "CRUFT_LEJIT_TAGGED_NUMERIC_STOREBACK_CARRIER_DETAIL_TRACE",
    ) {
        let row = TAGGED_NORMAL_RETURN_CARRIER_DETAIL_ROWS.fetch_add(1, Ordering::Relaxed) + 1;
        if row <= 16 || row.is_power_of_two() {
            eprintln!(
                "[osr-tagged-numeric-storeback-carrier-detail] site={site_pc} row={row} storage_init_ns={} lane_materialization_ns={} root_materialization_ns={} owned_string_registration_ns={} contract_copy_ns={} typed_lanes={} roots={} deopt_lane_values={}",
                carrier_detail.storage_init_ns,
                carrier_detail.lane_materialization_ns,
                carrier_detail.root_materialization_ns,
                carrier_detail.owned_string_registration_ns,
                carrier_detail.contract_copy_ns,
                carrier.typed_slots.len(),
                carrier.root_values.len(),
                false,
            );
        }
    }
    if super::runtime_env::runtime_env_truthy(
        "CRUFT_LEJIT_TAGGED_NUMERIC_STOREBACK_NORMAL_RETURN_SHAPE_TRACE",
    ) {
        let row = TAGGED_NORMAL_RETURN_SHAPE_TRACE_ROWS.fetch_add(1, Ordering::Relaxed) + 1;
        if row <= 16 || row.is_power_of_two() {
            eprintln!(
                "[osr-tagged-numeric-storeback-shape] row={row} typed_lanes={} roots={} storebacks={} carrier_vectors=4 output_vector=1 execute=true",
                carrier.typed_slots.len(),
                carrier.root_values.len(),
                admission.storeback_slots.len(),
            );
        }
    }
    let mut out = vec![0.0; admission.storeback_slots.len()];
    let mut rooted_call_detail = OsrTaggedPayloadCallTiming::default();
    let rooted_call_t0 = measure.then(std::time::Instant::now);
    let outcome = osr_call_tagged_runtime_payload_fields_with_roots_with_timing(
        rt,
        compiled,
        admission.abi,
        carrier.typed_slots,
        &carrier.f64_payload,
        &carrier.raw_i64_payload,
        carrier.root_values(),
        &mut out,
        measure.then_some(&mut rooted_call_detail),
    );
    let outcome_name = match outcome.as_ref() {
        Some(OsrTaggedRuntimePayloadCallOutcome::Returned(_)) => "returned",
        Some(OsrTaggedRuntimePayloadCallOutcome::Deopted(_)) => "deopted",
        None => "not-called",
    };
    if super::runtime_env::runtime_env_truthy("CRUFT_LEJIT_TAGGED_NUMERIC_STOREBACK_DEOPT_TRACE") {
        if let Some(OsrTaggedRuntimePayloadCallOutcome::Deopted(state)) = outcome.as_ref() {
            let helper_name = match state.reason {
                rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id } => frame
                    .constants
                    .get(helper_id as u16)
                    .and_then(|constant| match constant {
                        super::Constant::String(name) => Some(name.as_str()),
                        _ => None,
                    })
                    .unwrap_or("<non-string-or-out-of-range>"),
                _ => "<not-runtime-helper>",
            };
            eprintln!(
                "[osr-tagged-numeric-storeback-deopt] site={site_pc} reason={:?} helper_name={helper_name:?} resume_pc={} locals={} stack={}",
                state.reason,
                state.resume_pc,
                state.local_values.len(),
                state.stack_values.len(),
            );
        }
    }
    let returned = matches!(
        outcome,
        Some(OsrTaggedRuntimePayloadCallOutcome::Returned(_))
    );
    let rooted_call_ns = rooted_call_t0.map_or(0, |t0| t0.elapsed().as_nanos());
    if super::runtime_env::runtime_env_truthy(
        "CRUFT_LEJIT_TAGGED_NUMERIC_STOREBACK_ROOTED_CALL_DETAIL_TRACE",
    ) {
        let row = TAGGED_NORMAL_RETURN_ROOTED_CALL_DETAIL_ROWS.fetch_add(1, Ordering::Relaxed) + 1;
        if row <= 16 || row.is_power_of_two() {
            eprintln!(
                "[osr-tagged-numeric-storeback-rooted-call-detail] site={site_pc} row={row} outcome={outcome_name} root_install_ns={} stale_deopt_clear_ns={} stale_deopt_clear_skipped={} deopt_setup_ns={} generated_call_ns={} deopt_restore_ns={} root_teardown_ns={}",
                rooted_call_detail.root_install_ns,
                rooted_call_detail.stale_deopt_clear_ns,
                rooted_call_detail.stale_deopt_clear_skipped,
                rooted_call_detail.deopt_setup_ns,
                rooted_call_detail.generated_call_ns,
                rooted_call_detail.deopt_restore_ns,
                rooted_call_detail.root_teardown_ns,
            );
        }
    }
    if !returned {
        return None;
    }
    let commit_t0 = measure.then(std::time::Instant::now);
    osr_commit_tagged_numeric_storeback(frame, &admission, &out).then_some(
        OsrTaggedNumericStorebackTiming {
            admission_ns,
            carrier_ns,
            rooted_call_ns,
            commit_ns: commit_t0.map_or(0, |t0| t0.elapsed().as_nanos()),
        },
    )
}

fn tagged_normal_return_site_is_selected(site_pc: usize) -> bool {
    let Ok(filter) = std::env::var("CRUFT_LEJIT_TAGGED_NORMAL_RETURN_SITE_FILTER") else {
        return true;
    };
    filter
        .split(',')
        .filter_map(|part| part.trim().parse::<usize>().ok())
        .any(|selected| selected == site_pc)
}

pub(super) fn osr_execute_tagged_zero_storeback_normal_return(
    rt: &mut super::Runtime,
    compiled: &rusty_js_jit::CompiledFn,
    snapshot: &[Value],
    owned_string_results: &mut OsrOwnedStringResults,
) -> Option<OsrTaggedRuntimePayloadCallOutcome> {
    let admission = osr_tagged_zero_storeback_normal_return_admission(compiled)?;
    let carrier = osr_retained_typed_payload_from_snapshot(
        admission.typed_slots,
        snapshot,
        owned_string_results,
    )?;
    osr_call_tagged_runtime_payload_with_roots(rt, compiled, admission.abi, &carrier, &mut [])
}

pub(super) fn osr_tagged_payload_side_exit_domain_map<'a>(
    deopt_sites: &[rusty_js_jit::DeoptSite],
    domain_maps: &'a [rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
    state: &rusty_js_jit::DeoptRecoveredState,
) -> Option<&'a rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap> {
    let mut sites = deopt_sites
        .iter()
        .filter(|site| site.reason == state.reason && site.resume_pc == state.resume_pc);
    let site = sites.next()?;
    if sites.next().is_some() {
        return None;
    }
    if !osr_recovered_slots_match_site(&state.local_values, &site.live_locals)
        || !osr_recovered_slots_match_site(&state.stack_values, &site.stack_slots)
    {
        return None;
    }

    let mut maps = domain_maps
        .iter()
        .filter(|map| map.matches_mixed_domain_snapshot_site(site));
    let map = maps.next()?;
    if maps.next().is_some() {
        return None;
    }
    Some(map)
}

pub(super) fn osr_tagged_runtime_payload_side_exit_domain_map<'a>(
    deopt_sites: &[rusty_js_jit::DeoptSite],
    domain_maps: &'a [rusty_js_jit::translator::TaggedRuntimePayloadDeoptDomainMap],
    state: &rusty_js_jit::DeoptRecoveredState,
) -> Option<&'a rusty_js_jit::translator::TaggedRuntimePayloadDeoptDomainMap> {
    let mut sites = deopt_sites
        .iter()
        .filter(|site| site.reason == state.reason && site.resume_pc == state.resume_pc);
    let site = sites.next()?;
    if sites.next().is_some()
        || !osr_recovered_slots_match_site(&state.local_values, &site.live_locals)
        || !osr_recovered_slots_match_site(&state.stack_values, &site.stack_slots)
    {
        return None;
    }
    let mut maps = domain_maps
        .iter()
        .filter(|map| map.matches_tagged_runtime_payload_site(site));
    let map = maps.next()?;
    if maps.next().is_some() {
        return None;
    }
    Some(map)
}

pub(super) fn osr_materialize_tagged_payload_side_exit(
    rt: &super::Runtime,
    state: &rusty_js_jit::DeoptRecoveredState,
    map: &rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap,
) -> Option<OsrTaggedRuntimePayloadDeoptMaterialization> {
    let local_values = state
        .local_values
        .iter()
        .map(|&(slot, raw)| {
            let value = if map.owned_string_local_slots.contains(&slot) {
                with_current_osr_owned_string_results(|owned| {
                    owned.peek(f64::from_bits(raw as u64))
                })
                .flatten()?
            } else {
                rt.materialize_numeric_object_deopt_local(map, slot, raw)?
            };
            Some((slot, value))
        })
        .collect::<Option<Vec<_>>>()?;
    let stack_values = state
        .stack_values
        .iter()
        .enumerate()
        .map(|(index, &(_, raw))| {
            let index = u8::try_from(index).ok()?;
            if map.owned_string_stack_indices.contains(&index) {
                return with_current_osr_owned_string_results(|owned| {
                    owned.peek(f64::from_bits(raw as u64))
                })
                .flatten();
            }
            if map.object_stack_indices.contains(&index) {
                let id = rusty_js_gc::ObjectId(u32::try_from(raw).ok()?);
                rt.heap.get(id)?;
                return Some(Value::Object(id));
            }
            if map.f64_bits_stack_indices.contains(&index) {
                return Some(Value::Number(f64::from_bits(raw as u64)));
            }
            Some(Value::Number(raw as f64))
        })
        .enumerate()
        .map(|(slot, value)| Some((u16::try_from(slot).ok()?, value?)))
        .collect::<Option<Vec<_>>>()?;

    Some(OsrTaggedRuntimePayloadDeoptMaterialization {
        resume_pc: state.resume_pc,
        local_values,
        stack_values,
    })
}

pub(super) fn osr_materialize_tagged_runtime_payload_side_exit(
    rt: &super::Runtime,
    state: &rusty_js_jit::DeoptRecoveredState,
    map: &rusty_js_jit::translator::TaggedRuntimePayloadDeoptDomainMap,
) -> Option<OsrTaggedRuntimePayloadDeoptMaterialization> {
    let local_values = state
        .local_values
        .iter()
        .map(|&(slot, raw)| {
            let value = if map.owned_string_local_slots.contains(&slot) {
                with_current_osr_owned_string_results(|owned| {
                    owned.peek(f64::from_bits(raw as u64))
                })
                .flatten()?
            } else {
                rt.materialize_tagged_runtime_payload_deopt_local(map, slot, raw)?
            };
            Some((slot, value))
        })
        .collect::<Option<Vec<_>>>()?;
    let stack_values = state
        .stack_values
        .iter()
        .enumerate()
        .map(|(index, &(_, raw))| {
            let index = u8::try_from(index).ok()?;
            let value = if map.owned_string_stack_indices.contains(&index) {
                with_current_osr_owned_string_results(|owned| {
                    owned.peek(f64::from_bits(raw as u64))
                })
                .flatten()?
            } else if map.object_stack_indices.contains(&index) {
                let id = rusty_js_gc::ObjectId(u32::try_from(raw).ok()?);
                rt.heap.get(id)?;
                Value::Object(id)
            } else if map.f64_bits_stack_indices.contains(&index) {
                Value::Number(f64::from_bits(raw as u64))
            } else {
                Value::Number(raw as f64)
            };
            Some((u16::try_from(index).ok()?, value))
        })
        .collect::<Option<Vec<_>>>()?;
    Some(OsrTaggedRuntimePayloadDeoptMaterialization {
        resume_pc: state.resume_pc,
        local_values,
        stack_values,
    })
}

pub(super) fn osr_tagged_payload_side_exit_source_resume_pc(
    state: &rusty_js_jit::DeoptRecoveredState,
    rewrite_pc_map: Option<&super::lejit_osr_preload::rewrite_coordinates::RewritePcMap>,
    source_entry_pc: usize,
    source_end_pc: usize,
    source_bytecode: &[u8],
) -> Option<u32> {
    let generated_resume_pc = state.resume_pc as usize;
    let source_resume_pc = match rewrite_pc_map {
        Some(map) => map.source_pc(generated_resume_pc, source_entry_pc)?,
        None => source_entry_pc.checked_add(generated_resume_pc)?,
    };
    if source_resume_pc < source_entry_pc
        || source_resume_pc >= source_end_pc
        || !super::bytecode_utils::instruction_pcs(source_bytecode, 0, source_bytecode.len())
            .contains(&source_resume_pc)
    {
        return None;
    }
    u32::try_from(source_resume_pc).ok()
}

pub(super) fn osr_prepare_tagged_payload_side_exit_resume(
    rt: &super::Runtime,
    deopt_sites: &[rusty_js_jit::DeoptSite],
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
    state: &rusty_js_jit::DeoptRecoveredState,
    rewrite_pc_map: Option<&super::lejit_osr_preload::rewrite_coordinates::RewritePcMap>,
    source_entry_pc: usize,
    source_end_pc: usize,
    source_bytecode: &[u8],
) -> Option<OsrTaggedRuntimePayloadDeoptMaterialization> {
    let map = osr_tagged_payload_side_exit_domain_map(deopt_sites, domain_maps, state)?;
    let mut materialization = osr_materialize_tagged_payload_side_exit(rt, state, map)?;
    materialization.resume_pc = osr_tagged_payload_side_exit_source_resume_pc(
        state,
        rewrite_pc_map,
        source_entry_pc,
        source_end_pc,
        source_bytecode,
    )?;
    Some(materialization)
}

pub(super) fn osr_prepare_tagged_runtime_payload_side_exit_resume(
    rt: &super::Runtime,
    deopt_sites: &[rusty_js_jit::DeoptSite],
    domain_maps: &[rusty_js_jit::translator::TaggedRuntimePayloadDeoptDomainMap],
    state: &rusty_js_jit::DeoptRecoveredState,
    rewrite_pc_map: Option<&super::lejit_osr_preload::rewrite_coordinates::RewritePcMap>,
    source_entry_pc: usize,
    source_end_pc: usize,
    source_bytecode: &[u8],
) -> Option<OsrTaggedRuntimePayloadDeoptMaterialization> {
    let map = osr_tagged_runtime_payload_side_exit_domain_map(deopt_sites, domain_maps, state)?;
    let mut materialization = osr_materialize_tagged_runtime_payload_side_exit(rt, state, map)?;
    materialization.resume_pc = osr_tagged_payload_side_exit_source_resume_pc(
        state,
        rewrite_pc_map,
        source_entry_pc,
        source_end_pc,
        source_bytecode,
    )?;
    Some(materialization)
}

fn osr_recovered_slots_match_site(
    recovered: &[(u16, i64)],
    live: &[rusty_js_jit::DeoptLiveLocal],
) -> bool {
    recovered.len() == live.len()
        && recovered
            .iter()
            .map(|(slot, _)| *slot)
            .collect::<std::collections::HashSet<_>>()
            .len()
            == recovered.len()
        && recovered
            .iter()
            .map(|(slot, _)| *slot)
            .eq(live.iter().map(|lane| lane.interp_slot))
}

pub(super) fn osr_materialize_tagged_payload_deopt(
    contract: &OsrTaggedRuntimePayloadDeoptContract,
    carrier: &OsrRetainedTypedPayloadCarrier,
) -> Option<OsrTaggedRuntimePayloadDeoptMaterialization> {
    if !osr_tagged_vector_abi_matches_carrier(&contract.abi, carrier) {
        return None;
    }

    let mut local_values = Vec::new();
    let mut stack_values = Vec::new();
    for slot in &contract.slots {
        match *slot {
            OsrTaggedRuntimePayloadDeoptSlot::Local {
                interp_slot,
                payload_lane,
            } => local_values.push((interp_slot, carrier.lane_value(payload_lane)?.clone())),
            OsrTaggedRuntimePayloadDeoptSlot::Stack {
                stack_slot,
                payload_lane,
            } => stack_values.push((stack_slot, carrier.lane_value(payload_lane)?.clone())),
        }
    }

    Some(OsrTaggedRuntimePayloadDeoptMaterialization {
        resume_pc: contract.resume_pc,
        local_values,
        stack_values,
    })
}

pub(super) fn osr_commit_tagged_payload_deopt_to_frame(
    frame: &mut super::Frame<'_>,
    materialization: &OsrTaggedRuntimePayloadDeoptMaterialization,
) -> bool {
    if materialization.resume_pc as usize > frame.bytecode.len()
        || materialization
            .local_values
            .iter()
            .any(|(slot, _)| usize::from(*slot) >= frame.locals.len())
        || materialization
            .stack_values
            .iter()
            .enumerate()
            .any(|(index, (slot, _))| usize::from(*slot) != index)
    {
        return false;
    }

    for (slot, value) in &materialization.local_values {
        frame.write_local(usize::from(*slot), value.clone());
    }
    frame.operand_stack = materialization
        .stack_values
        .iter()
        .map(|(_, value)| value.clone())
        .collect();
    frame.pc = materialization.resume_pc as usize;
    true
}

pub(super) fn osr_tagged_vector_abi_matches_carrier(
    abi: &OsrTaggedRuntimePayloadVectorAbi,
    carrier: &OsrRetainedTypedPayloadCarrier,
) -> bool {
    abi.lane_count == carrier.typed_slots.len()
        && abi.lane_count == carrier.f64_payload.len()
        && abi.lane_count == carrier.raw_i64_payload.len()
        && abi
            .kinds
            .iter()
            .copied()
            .eq(carrier.typed_slots.iter().map(|slot| slot.kind))
}

pub(super) fn osr_call_tagged_runtime_payload_with_roots(
    rt: &mut super::Runtime,
    compiled: &rusty_js_jit::CompiledFn,
    abi: &OsrTaggedRuntimePayloadEntryAbi,
    carrier: &OsrRetainedTypedPayloadCarrier,
    out: &mut [f64],
) -> Option<OsrTaggedRuntimePayloadCallOutcome> {
    osr_call_tagged_runtime_payload_fields_with_roots_with_timing(
        rt,
        compiled,
        abi,
        &carrier.typed_slots,
        &carrier.f64_payload,
        &carrier.raw_i64_payload,
        carrier.root_values(),
        out,
        None,
    )
}

fn osr_call_tagged_runtime_payload_fields_with_roots_with_timing(
    rt: &mut super::Runtime,
    compiled: &rusty_js_jit::CompiledFn,
    abi: &OsrTaggedRuntimePayloadEntryAbi,
    typed_slots: &[OsrRuntimePayloadSlot],
    f64_payload: &[f64],
    raw_i64_payload: &[i64],
    root_values: &[Value],
    out: &mut [f64],
    mut timing: Option<&mut OsrTaggedPayloadCallTiming>,
) -> Option<OsrTaggedRuntimePayloadCallOutcome> {
    if abi.vector.lane_count != typed_slots.len()
        || abi.vector.lane_count != f64_payload.len()
        || abi.vector.lane_count != raw_i64_payload.len()
        || !abi
            .vector
            .kinds
            .iter()
            .copied()
            .eq(typed_slots.iter().map(|slot| slot.kind))
        || out.len() != abi.storeback_lane_count
    {
        return None;
    }
    let measure = timing.is_some();
    let root_install_t0 = measure.then(std::time::Instant::now);
    let roots = rt.push_borrowed_value_roots(root_values);
    if let Some(timing) = timing.as_deref_mut() {
        timing.root_install_ns = root_install_t0.map_or(0, |t0| t0.elapsed().as_nanos());
    }

    let (requires_deopt_tls, may_synthetic_deopt) = compiled
        .tagged_normal_return_tls_requirements
        .map(|requirements| (requirements.deopt, requirements.may_synthetic_deopt))
        .unwrap_or((true, true));
    let needs_deopt_tls =
        requires_deopt_tls || may_synthetic_deopt || !compiled.deopt_sites.is_empty();
    if std::env::var_os("CRUFT_LEJIT_TAGGED_TLS_REQUIREMENT_TRACE").is_some() {
        static ROWS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        if row <= 64 {
            eprintln!(
                "[tagged-normal-return-tls-consumption] row={row} scoped_deopt={needs_deopt_tls} may_synthetic_deopt={} deopt_sites={}",
                may_synthetic_deopt,
                compiled.deopt_sites.len(),
            );
        }
    }
    let stale_deopt_clear_t0 = measure.then(std::time::Instant::now);

    if needs_deopt_tls {
        let _ = rusty_js_jit::take_last_deopt();
    } else if let Some(timing) = timing.as_deref_mut() {
        timing.stale_deopt_clear_skipped = true;
    }
    if let Some(timing) = timing.as_deref_mut() {
        timing.stale_deopt_clear_ns = stale_deopt_clear_t0.map_or(0, |t0| t0.elapsed().as_nanos());
    }
    let deopt_setup_t0 = measure.then(std::time::Instant::now);
    let prior_sites = needs_deopt_tls.then(rusty_js_jit::get_current_deopt_sites_ptr);
    if needs_deopt_tls {
        rusty_js_jit::set_current_deopt_sites(&compiled.deopt_sites);
    }
    if let Some(timing) = timing.as_deref_mut() {
        timing.deopt_setup_ns = deopt_setup_t0.map_or(0, |t0| t0.elapsed().as_nanos());
    }
    let generated_call_t0 = measure.then(std::time::Instant::now);
    let result = compiled.func.call_osr_tagged_runtime_payload(
        f64_payload,
        raw_i64_payload,
        out.as_mut_ptr(),
    );
    if let Some(timing) = timing.as_deref_mut() {
        timing.generated_call_ns = generated_call_t0.map_or(0, |t0| t0.elapsed().as_nanos());
    }
    let deopt_restore_t0 = measure.then(std::time::Instant::now);
    let deopt = needs_deopt_tls
        .then(rusty_js_jit::take_last_deopt)
        .flatten();
    if let Some(prior_sites) = prior_sites {
        rusty_js_jit::restore_current_deopt_sites_ptr(prior_sites);
    }
    if let Some(timing) = timing.as_deref_mut() {
        timing.deopt_restore_ns = deopt_restore_t0.map_or(0, |t0| t0.elapsed().as_nanos());
    }
    let root_teardown_t0 = measure.then(std::time::Instant::now);
    drop(roots);
    if let Some(timing) = timing.as_deref_mut() {
        timing.root_teardown_ns = root_teardown_t0.map_or(0, |t0| t0.elapsed().as_nanos());
    }
    deopt
        .map(OsrTaggedRuntimePayloadCallOutcome::Deopted)
        .or_else(|| result.map(OsrTaggedRuntimePayloadCallOutcome::Returned))
}

fn osr_normal_return_typed_payload_from_snapshot_with_timing<'a>(
    typed_slots: &'a [OsrRuntimePayloadSlot],
    snapshot: &[Value],
    owned_string_results: &mut OsrOwnedStringResults,
    mut timing: Option<&mut OsrRetainedTypedPayloadTiming>,
) -> Option<OsrNormalReturnTypedPayloadCarrier<'a>> {
    let measure = timing.is_some();
    let storage_t0 = measure.then(std::time::Instant::now);
    let mut f64_payload = Vec::with_capacity(typed_slots.len());
    let mut raw_i64_payload = Vec::with_capacity(typed_slots.len());
    let mut root_values = Vec::new();
    if let Some(timing) = timing.as_deref_mut() {
        timing.storage_init_ns = storage_t0.map_or(0, |t0| t0.elapsed().as_nanos());
    }

    let lane_t0 = measure.then(std::time::Instant::now);
    let mut root_materialization_ns = 0;
    let mut owned_string_registration_ns = 0;
    for typed_slot in typed_slots {
        let value = snapshot.get(typed_slot.slot)?;
        match (&typed_slot.kind, value) {
            (OsrRuntimePayloadKind::NumericF64, Value::Number(number)) => {
                f64_payload.push(*number);
                raw_i64_payload.push(0);
            }
            (OsrRuntimePayloadKind::String, Value::String(string)) => {
                let root_t0 = measure.then(std::time::Instant::now);
                root_values.push(Value::String(string.clone()));
                root_materialization_ns += root_t0.map_or(0, |t0| t0.elapsed().as_nanos());
                let owned_string_t0 = measure.then(std::time::Instant::now);
                let handle = owned_string_results.push(string.clone());
                owned_string_registration_ns +=
                    owned_string_t0.map_or(0, |t0| t0.elapsed().as_nanos());
                f64_payload.push(handle);
                raw_i64_payload.push(handle.to_bits() as i64);
            }
            (OsrRuntimePayloadKind::ObjectIdentity, Value::Object(id)) => {
                let root_t0 = measure.then(std::time::Instant::now);
                root_values.push(Value::Object(*id));
                root_materialization_ns += root_t0.map_or(0, |t0| t0.elapsed().as_nanos());
                f64_payload.push(0.0);
                raw_i64_payload.push(id.0 as i64);
            }
            _ => return None,
        }
    }
    if let Some(timing) = timing.as_deref_mut() {
        timing.lane_materialization_ns = lane_t0.map_or(0, |t0| t0.elapsed().as_nanos());
        timing.root_materialization_ns = root_materialization_ns;
        timing.owned_string_registration_ns = owned_string_registration_ns;
        timing.contract_copy_ns = 0;
    }
    Some(OsrNormalReturnTypedPayloadCarrier {
        typed_slots,
        f64_payload,
        raw_i64_payload,
        root_values,
    })
}

pub(super) fn osr_retained_typed_payload_from_snapshot(
    typed_slots: &[OsrRuntimePayloadSlot],
    snapshot: &[Value],
    owned_string_results: &mut OsrOwnedStringResults,
) -> Option<OsrRetainedTypedPayloadCarrier> {
    osr_retained_typed_payload_from_snapshot_with_timing(
        typed_slots,
        snapshot,
        owned_string_results,
        true,
        None,
    )
}

pub(super) fn osr_typed_runtime_payload_snapshot_admitted(
    typed_slots: &[OsrRuntimePayloadSlot],
    snapshot: &[Value],
) -> bool {
    typed_slots.iter().all(|typed_slot| {
        matches!(
            (&typed_slot.kind, snapshot.get(typed_slot.slot)),
            (OsrRuntimePayloadKind::NumericF64, Some(Value::Number(_)))
                | (OsrRuntimePayloadKind::String, Some(Value::String(_)))
                | (
                    OsrRuntimePayloadKind::ObjectIdentity,
                    Some(Value::Object(_))
                )
        )
    })
}

pub(super) fn osr_runtime_payload_loop_frame_reconstruction_admitted(
    compiled: &rusty_js_jit::CompiledFn,
    snapshot: &[Value],
) -> bool {
    let Some(contract) = compiled.runtime_payload_continuation_contract.as_ref() else {
        return false;
    };
    let Some(typed_slots) = contract.typed_slots() else {
        return false;
    };
    if !osr_typed_runtime_payload_snapshot_admitted(&typed_slots, snapshot)
        || compiled.runtime_payload_loop_continuation_shapes.is_empty()
    {
        return false;
    }
    let typed_slot_set = typed_slots
        .iter()
        .map(|typed_slot| typed_slot.slot)
        .collect::<std::collections::BTreeSet<_>>();
    let storeback_slot_set = contract
        .storeback_slots
        .iter()
        .copied()
        .collect::<std::collections::BTreeSet<_>>();
    compiled
        .runtime_payload_loop_continuation_shapes
        .iter()
        .all(|shape| {
            !shape.live_slots.is_empty()
                && shape.live_slots.windows(2).all(|pair| pair[0] < pair[1])
                && shape
                    .changed_live_slots
                    .windows(2)
                    .all(|pair| pair[0] < pair[1])
                && shape
                    .live_slots
                    .iter()
                    .all(|slot| typed_slot_set.contains(slot))
                && shape.changed_live_slots.iter().all(|slot| {
                    shape.live_slots.binary_search(slot).is_ok()
                        && storeback_slot_set.contains(slot)
                })
        })
}

fn osr_retained_typed_payload_from_snapshot_with_timing(
    typed_slots: &[OsrRuntimePayloadSlot],
    snapshot: &[Value],
    owned_string_results: &mut OsrOwnedStringResults,
    retain_deopt_lane_values: bool,
    mut timing: Option<&mut OsrRetainedTypedPayloadTiming>,
) -> Option<OsrRetainedTypedPayloadCarrier> {
    let measure = timing.is_some();
    let storage_t0 = measure.then(std::time::Instant::now);
    let mut f64_payload = Vec::with_capacity(typed_slots.len());
    let mut raw_i64_payload = Vec::with_capacity(typed_slots.len());
    let mut root_values = Vec::new();
    let mut lane_values = retain_deopt_lane_values.then(|| Vec::with_capacity(typed_slots.len()));
    if let Some(timing) = timing.as_deref_mut() {
        timing.storage_init_ns = storage_t0.map_or(0, |t0| t0.elapsed().as_nanos());
    }

    let lane_t0 = measure.then(std::time::Instant::now);
    for typed_slot in typed_slots {
        let value = snapshot.get(typed_slot.slot)?;
        match (&typed_slot.kind, value) {
            (OsrRuntimePayloadKind::NumericF64, Value::Number(number)) => {
                f64_payload.push(*number);
                raw_i64_payload.push(0);
                if let Some(lane_values) = lane_values.as_mut() {
                    lane_values.push(Value::Number(*number));
                }
            }
            (OsrRuntimePayloadKind::String, Value::String(string)) => {
                let rooted = Value::String(string.clone());
                let handle = owned_string_results.push(string.clone());
                if let Some(lane_values) = lane_values.as_mut() {
                    root_values.push(rooted.clone());
                    lane_values.push(rooted);
                } else {
                    root_values.push(rooted);
                }
                f64_payload.push(handle);
                raw_i64_payload.push(handle.to_bits() as i64);
            }
            (OsrRuntimePayloadKind::ObjectIdentity, Value::Object(id)) => {
                let rooted = Value::Object(*id);
                if let Some(lane_values) = lane_values.as_mut() {
                    root_values.push(rooted.clone());
                    lane_values.push(rooted);
                } else {
                    root_values.push(rooted);
                }
                f64_payload.push(0.0);
                raw_i64_payload.push(id.0 as i64);
            }
            _ => return None,
        }
    }
    if let Some(timing) = timing.as_deref_mut() {
        timing.lane_materialization_ns = lane_t0.map_or(0, |t0| t0.elapsed().as_nanos());
    }

    let contract_copy_t0 = measure.then(std::time::Instant::now);
    let typed_slots = typed_slots.to_vec();
    if let Some(timing) = timing.as_deref_mut() {
        timing.contract_copy_ns = contract_copy_t0.map_or(0, |t0| t0.elapsed().as_nanos());
    }
    Some(OsrRetainedTypedPayloadCarrier {
        typed_slots,
        f64_payload,
        raw_i64_payload,
        root_values,
        lane_values,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct OsrMixedDomainStringObjectRootingCarrier {
    pub(super) object_payload_slots: Vec<usize>,
    pub(super) string_payload_slots: Vec<u16>,
    pub(super) payload_object_slots: Vec<usize>,
    pub(super) payload_string_slots: Vec<usize>,
    pub(super) requires_owned_string_results: bool,
    pub(super) allow_string_object_payload: bool,
}

impl OsrMixedDomainStringObjectRootingCarrier {
    pub(super) fn requires_mixed_i64_payload(&self, i64_payload_slots: &[usize]) -> bool {
        !i64_payload_slots.is_empty()
            || !self.payload_object_slots.is_empty()
            || !self.payload_string_slots.is_empty()
    }
}

pub(super) fn osr_mixed_domain_string_object_rooting_carrier(
    payload_slots: &[usize],
    object_payload_slots: &[usize],
    string_payload_slots: &[u16],
    allow_string_object_payload: bool,
) -> OsrMixedDomainStringObjectRootingCarrier {
    let payload_object_slots = payload_slots
        .iter()
        .copied()
        .filter(|slot| object_payload_slots.contains(slot))
        .collect::<Vec<_>>();
    let payload_string_slots = payload_slots
        .iter()
        .copied()
        .filter(|slot| string_payload_slots.contains(&(*slot as u16)))
        .collect::<Vec<_>>();
    OsrMixedDomainStringObjectRootingCarrier {
        object_payload_slots: object_payload_slots.to_vec(),
        string_payload_slots: string_payload_slots.to_vec(),
        requires_owned_string_results: !payload_string_slots.is_empty()
            || (allow_string_object_payload
                && payload_object_slots
                    .iter()
                    .any(|slot| string_payload_slots.contains(&(*slot as u16)))),
        allow_string_object_payload,
        payload_object_slots,
        payload_string_slots,
    }
}

pub(super) struct OsrStablePayloadOverlayCarrier<'a> {
    pub(super) callee_payloads: &'a [(usize, f64)],
    pub(super) host_global_payloads: &'a [(usize, f64)],
    pub(super) host_object_payloads: &'a [(usize, f64)],
    pub(super) object_upvalue_payloads: &'a [(usize, f64)],
    pub(super) numeric_payloads: &'a [(usize, f64)],
    pub(super) string_payloads: &'a [(usize, f64)],
    pub(super) callee_preloads: &'a [OsrStableCalleePreload],
    pub(super) host_global_preloads: &'a [OsrStableHostGlobalPreload],
    pub(super) host_object_preloads: &'a [OsrStableHostObjectPreload],
    pub(super) object_upvalue_preloads: &'a [OsrStableObjectUpvaluePreload],
    pub(super) string_preloads: &'a [OsrStableStringUpvaluePreload],
}

impl OsrStablePayloadOverlayCarrier<'_> {
    pub(super) fn total_overlay_slots(&self) -> usize {
        self.callee_payloads.len()
            + self.host_global_payloads.len()
            + self.host_object_payloads.len()
            + self.object_upvalue_payloads.len()
            + self.numeric_payloads.len()
            + self.string_payloads.len()
    }

    pub(super) fn extend_overlay_slots(&self, out: &mut Vec<usize>) {
        out.extend(self.callee_payloads.iter().map(|(slot, _)| *slot));
        out.extend(self.host_global_payloads.iter().map(|(slot, _)| *slot));
        out.extend(self.host_object_payloads.iter().map(|(slot, _)| *slot));
        out.extend(self.object_upvalue_payloads.iter().map(|(slot, _)| *slot));
        out.extend(self.numeric_payloads.iter().map(|(slot, _)| *slot));
        out.extend(self.string_payloads.iter().map(|(slot, _)| *slot));
    }

    pub(super) fn numeric_value(&self, slot: usize) -> Option<f64> {
        self.numeric_payloads
            .iter()
            .find_map(|(payload_slot, value)| (*payload_slot == slot).then_some(*value))
    }

    pub(super) fn object_value_bits(&self, slot: usize) -> Option<f64> {
        self.callee_payloads
            .iter()
            .chain(self.host_global_payloads.iter())
            .chain(self.host_object_payloads.iter())
            .chain(self.object_upvalue_payloads.iter())
            .find_map(|(payload_slot, value)| (*payload_slot == slot).then_some(*value))
    }

    pub(super) fn object_scalar_value(&self, slot: usize) -> Option<f64> {
        self.object_value_bits(slot)
            .map(|bits| bits.to_bits() as f64)
    }

    pub(super) fn object_slot_contains(&self, slot: usize) -> bool {
        self.callee_preloads
            .iter()
            .any(|preload| usize::from(preload.local_slot) == slot)
            || self
                .host_global_preloads
                .iter()
                .any(|preload| usize::from(preload.local_slot) == slot)
            || self
                .host_object_preloads
                .iter()
                .any(|preload| usize::from(preload.local_slot) == slot)
            || self
                .object_upvalue_preloads
                .iter()
                .any(|preload| usize::from(preload.local_slot) == slot)
    }

    pub(super) fn string_slot_contains(&self, slot: usize) -> bool {
        self.string_preloads
            .iter()
            .any(|preload| usize::from(preload.local_slot) == slot)
    }

    pub(super) fn string_value(&self, slot: usize) -> Option<Rc<JsString>> {
        self.string_preloads.iter().find_map(|preload| {
            (usize::from(preload.local_slot) == slot).then_some(preload.string.clone())
        })
    }

    pub(super) fn object_root_value(&self, slot: usize) -> Option<Value> {
        for preload in self.callee_preloads {
            if usize::from(preload.local_slot) == slot {
                return Some(Value::Object(preload.callee_id));
            }
        }
        for preload in self.host_global_preloads {
            if usize::from(preload.local_slot) == slot {
                return Some(Value::Object(preload.object_id));
            }
        }
        for preload in self.host_object_preloads {
            if usize::from(preload.local_slot) == slot {
                return Some(Value::Object(preload.object_id));
            }
        }
        for preload in self.object_upvalue_preloads {
            if usize::from(preload.local_slot) == slot {
                return Some(Value::Object(preload.object_id));
            }
        }
        None
    }
}

pub(super) fn osr_stable_payload_overlay_carrier<'a>(
    callee_payloads: &'a [(usize, f64)],
    host_global_payloads: &'a [(usize, f64)],
    host_object_payloads: &'a [(usize, f64)],
    object_upvalue_payloads: &'a [(usize, f64)],
    numeric_payloads: &'a [(usize, f64)],
    string_payloads: &'a [(usize, f64)],
    callee_preloads: &'a [OsrStableCalleePreload],
    host_global_preloads: &'a [OsrStableHostGlobalPreload],
    host_object_preloads: &'a [OsrStableHostObjectPreload],
    object_upvalue_preloads: &'a [OsrStableObjectUpvaluePreload],
    string_preloads: &'a [OsrStableStringUpvaluePreload],
) -> OsrStablePayloadOverlayCarrier<'a> {
    OsrStablePayloadOverlayCarrier {
        callee_payloads,
        host_global_payloads,
        host_object_payloads,
        object_upvalue_payloads,
        numeric_payloads,
        string_payloads,
        callee_preloads,
        host_global_preloads,
        host_object_preloads,
        object_upvalue_preloads,
        string_preloads,
    }
}

pub(super) struct OsrOwnedStringResultScope {
    active: bool,
    previous: usize,
}

impl OsrOwnedStringResultScope {
    pub(super) fn clear_current(&mut self) {
        if self.active {
            restore_current_osr_owned_string_results(self.previous);
            self.active = false;
        }
    }
}

impl Drop for OsrOwnedStringResultScope {
    fn drop(&mut self) {
        self.clear_current();
    }
}

pub(super) fn osr_owned_string_result_scope(
    owned_string_results: &mut OsrOwnedStringResults,
) -> OsrOwnedStringResultScope {
    let previous = replace_current_osr_owned_string_results(owned_string_results);
    OsrOwnedStringResultScope {
        active: true,
        previous,
    }
}

pub(super) struct OsrDeoptMaterializationPlan {
    pub(super) reason_label: String,
    pub(super) resume_pc: u32,
    pub(super) absolute_resume_pc: usize,
    pub(super) local_payload_count: usize,
    pub(super) stack_payload_count: usize,
}

pub(super) fn osr_deopt_materialization_plan(
    absolute_resume_pc: usize,
    deopt_state: &rusty_js_jit::deopt::DeoptRecoveredState,
) -> OsrDeoptMaterializationPlan {
    OsrDeoptMaterializationPlan {
        reason_label: format!("{:?}", deopt_state.reason),
        resume_pc: deopt_state.resume_pc,
        absolute_resume_pc,
        local_payload_count: deopt_state.local_values.len(),
        stack_payload_count: deopt_state.stack_values.len(),
    }
}

pub(super) fn osr_scalar_return_contract_slot(invoke_kind: &OsrInvokeKind) -> Option<usize> {
    match invoke_kind {
        OsrInvokeKind::ScalarSingleReturn { return_slot, .. }
        | OsrInvokeKind::PackedArrayScalarReturn { return_slot, .. }
        | OsrInvokeKind::TypedArrayScalarReturn { return_slot, .. } => Some(*return_slot),
        OsrInvokeKind::GenericMixedScalarReturn { .. } | OsrInvokeKind::FrameArray => None,
    }
}

pub(super) fn osr_scalar_object_payload_slots_for_invoke_kind(
    invoke_kind: &OsrInvokeKind,
) -> &[usize] {
    match invoke_kind {
        OsrInvokeKind::PackedArrayScalarReturn {
            object_payload_slots,
            ..
        }
        | OsrInvokeKind::TypedArrayScalarReturn {
            object_payload_slots,
            ..
        }
        | OsrInvokeKind::GenericMixedScalarReturn {
            object_payload_slots,
            ..
        } => object_payload_slots.as_slice(),
        OsrInvokeKind::ScalarSingleReturn { .. } | OsrInvokeKind::FrameArray => &[],
    }
}

pub(super) fn osr_scalar_object_payload_slots_owned(invoke_kind: &OsrInvokeKind) -> Vec<usize> {
    osr_scalar_object_payload_slots_for_invoke_kind(invoke_kind).to_vec()
}

pub(super) fn osr_generic_mixed_receiver_slots_from_object_payload(
    invoke_kind: &OsrInvokeKind,
    object_payload_slots: &[usize],
) -> Option<Vec<u16>> {
    matches!(invoke_kind, OsrInvokeKind::GenericMixedScalarReturn { .. }).then(|| {
        object_payload_slots
            .iter()
            .copied()
            .filter_map(|slot| u16::try_from(slot).ok())
            .collect::<Vec<_>>()
    })
}

pub(super) fn osr_scalar_i64_payload_slots_for_invoke_kind(
    invoke_kind: &OsrInvokeKind,
) -> &[usize] {
    match invoke_kind {
        OsrInvokeKind::PackedArrayScalarReturn {
            i64_payload_slots, ..
        }
        | OsrInvokeKind::TypedArrayScalarReturn {
            i64_payload_slots, ..
        }
        | OsrInvokeKind::GenericMixedScalarReturn {
            i64_payload_slots, ..
        } => i64_payload_slots.as_slice(),
        OsrInvokeKind::ScalarSingleReturn { .. } | OsrInvokeKind::FrameArray => &[],
    }
}

pub(super) fn osr_payload_domain_row(
    payload_slots: &[usize],
    mut classify_slot: impl FnMut(usize) -> (&'static str, bool),
) -> Vec<String> {
    payload_slots
        .iter()
        .map(|slot| {
            let (kind, finite) = classify_slot(*slot);
            format!("{slot}:{kind}:finite={finite}")
        })
        .collect()
}

pub(super) fn osr_payload_materialized(
    payload_slots: &[usize],
    mut is_materialized: impl FnMut(usize) -> bool,
) -> bool {
    payload_slots.iter().all(|slot| is_materialized(*slot))
}

fn safe_i64_payload_number(value: f64) -> Option<i64> {
    (value.is_finite()
        && value.fract() == 0.0
        && (-MAX_SAFE_INTEGER_F64..=MAX_SAFE_INTEGER_F64).contains(&value))
    .then_some(value as i64)
}

pub(super) fn osr_mixed_i64_payload_from_snapshot(
    payload_slots: &[usize],
    i64_payload_slots: &[usize],
    object_payload_slots: &[usize],
    string_payload_slots: &[u16],
    snapshot: &[Value],
    stable_numeric_preload_value: impl Fn(usize) -> Option<f64>,
    stable_object_preload_root_value: impl Fn(usize) -> Option<Value>,
    stable_string_preload_value: impl Fn(usize) -> Option<Rc<JsString>>,
    owned_string_results: &mut OsrOwnedStringResults,
    allow_string_object_payload: bool,
) -> Option<Vec<i64>> {
    let has_string_i64_payload = payload_slots
        .iter()
        .any(|slot| string_payload_slots.contains(&(*slot as u16)));
    let has_object_i64_payload = payload_slots
        .iter()
        .any(|slot| object_payload_slots.contains(slot));
    if i64_payload_slots.is_empty() && !has_string_i64_payload && !has_object_i64_payload {
        return None;
    }

    let mut i64_payload = vec![0_i64; payload_slots.len()];
    for (payload_idx, &slot) in payload_slots.iter().enumerate() {
        if i64_payload_slots.contains(&slot) {
            if let Some(number) = stable_numeric_preload_value(slot) {
                i64_payload[payload_idx] = safe_i64_payload_number(number)?;
                continue;
            }
            if let Some(Value::Object(id)) = stable_object_preload_root_value(slot) {
                i64_payload[payload_idx] = id.0 as i64;
                continue;
            }
            match snapshot.get(slot) {
                Some(Value::Object(id)) if object_payload_slots.contains(&slot) => {
                    i64_payload[payload_idx] = id.0 as i64;
                }
                Some(Value::String(s))
                    if allow_string_object_payload
                        && object_payload_slots.contains(&slot)
                        && string_payload_slots.contains(&(slot as u16)) =>
                {
                    i64_payload[payload_idx] =
                        owned_string_results.push(s.clone()).to_bits() as i64;
                }
                Some(Value::Number(n)) => {
                    i64_payload[payload_idx] = safe_i64_payload_number(*n)?;
                }
                Some(Value::Boolean(value)) => {
                    i64_payload[payload_idx] = i64::from(*value);
                }
                _ => return None,
            }
        } else if object_payload_slots.contains(&slot) {
            if let Some(Value::Object(id)) = stable_object_preload_root_value(slot) {
                i64_payload[payload_idx] = id.0 as i64;
                continue;
            }
            match snapshot.get(slot) {
                Some(Value::Object(id)) => {
                    i64_payload[payload_idx] = id.0 as i64;
                }
                _ => return None,
            }
        } else if string_payload_slots.contains(&(slot as u16)) {
            if let Some(s) = stable_string_preload_value(slot) {
                i64_payload[payload_idx] = owned_string_results.push(s).to_bits() as i64;
                continue;
            }
            match snapshot.get(slot) {
                Some(Value::String(s)) => {
                    i64_payload[payload_idx] =
                        owned_string_results.push(s.clone()).to_bits() as i64;
                }
                _ => return None,
            }
        }
    }
    Some(i64_payload)
}

pub(super) fn osr_frame_array_from_snapshot(
    snapshot: &[Value],
    osr_snapshot_live_slots: &[usize],
    n_locals: usize,
    osr_proto_local_len: usize,
    sparse: bool,
    skipped_materialized_slots: &[usize],
) -> Vec<f64> {
    osr_frame_array_with_stack_from_snapshot(
        snapshot,
        &[],
        osr_snapshot_live_slots,
        n_locals,
        osr_proto_local_len,
        sparse,
        skipped_materialized_slots,
    )
}

pub(super) fn osr_frame_array_with_stack_from_snapshot(
    snapshot: &[Value],
    operand_stack: &[Value],
    osr_snapshot_live_slots: &[usize],
    n_locals: usize,
    osr_proto_local_len: usize,
    sparse: bool,
    skipped_materialized_slots: &[usize],
) -> Vec<f64> {
    let mut arr = if sparse {
        let mut arr = vec![unbox_arg_f64(&Value::Undefined); n_locals.max(osr_proto_local_len)];
        for &slot in osr_snapshot_live_slots {
            if slot < snapshot.len()
                && slot < arr.len()
                && !skipped_materialized_slots.contains(&slot)
            {
                arr[slot] = unbox_arg_f64(&snapshot[slot]);
            }
        }
        arr
    } else {
        snapshot.iter().map(unbox_arg_f64).collect::<Vec<_>>()
    };
    if arr.len() < osr_proto_local_len {
        arr.resize(osr_proto_local_len, unbox_arg_f64(&Value::Undefined));
    }
    arr.extend(operand_stack.iter().map(unbox_arg_f64));
    arr
}

#[cfg(test)]
mod tests {
    use super::{
        osr_runtime_payload_continuation_execution_ready, osr_tagged_typed_storeback_commit_plan,
        OsrRuntimePayloadContinuationExecutionFacts, OsrTaggedTypedStorebackPlan,
    };
    use crate::interp::Runtime;
    use crate::value::{Object, Value};
    use rusty_js_jit::OsrRuntimePayloadKind;

    fn ready_facts() -> OsrRuntimePayloadContinuationExecutionFacts {
        OsrRuntimePayloadContinuationExecutionFacts {
            has_continuation_contract: true,
            packed_read_default_policy: true,
            string_direct_guard_valid: true,
            result_abi_matches_payload: true,
            deopt_sites_empty: true,
            output_covers_storeback: true,
            ..Default::default()
        }
    }

    #[test]
    fn typed_storeback_plan_decodes_only_live_object_identity_bits() {
        let mut rt = Runtime::new();
        let object = rt.alloc_object(Object::new_array());
        let plan = OsrTaggedTypedStorebackPlan {
            storebacks: vec![
                (1, OsrRuntimePayloadKind::ObjectIdentity),
                (2, OsrRuntimePayloadKind::NumericF64),
            ],
        };
        let out = [f64::from_bits(object.0 as u64), 41.5];

        assert_eq!(
            osr_tagged_typed_storeback_commit_plan(&rt, &plan, &out, 3),
            Some(vec![(1, Value::Object(object)), (2, Value::Number(41.5))])
        );
        assert!(osr_tagged_typed_storeback_commit_plan(
            &rt,
            &plan,
            &[f64::from_bits(u32::MAX as u64), 41.5],
            3,
        )
        .is_none());
        assert!(osr_tagged_typed_storeback_commit_plan(&rt, &plan, &out, 2).is_none());
    }

    #[test]
    fn continuation_execution_requires_a_complete_packet_and_policy_mouth() {
        let ready = ready_facts();
        assert!(osr_runtime_payload_continuation_execution_ready(ready));
        assert!(!osr_runtime_payload_continuation_execution_ready(
            OsrRuntimePayloadContinuationExecutionFacts {
                has_continuation_contract: false,
                ..ready
            }
        ));
        assert!(!osr_runtime_payload_continuation_execution_ready(
            OsrRuntimePayloadContinuationExecutionFacts {
                packed_read_default_policy: false,
                ..ready
            }
        ));
        assert!(!osr_runtime_payload_continuation_execution_ready(
            OsrRuntimePayloadContinuationExecutionFacts {
                string_direct_guard_valid: false,
                ..ready
            }
        ));
        assert!(!osr_runtime_payload_continuation_execution_ready(
            OsrRuntimePayloadContinuationExecutionFacts {
                result_abi_matches_payload: false,
                ..ready
            }
        ));
        assert!(!osr_runtime_payload_continuation_execution_ready(
            OsrRuntimePayloadContinuationExecutionFacts {
                deopt_sites_empty: false,
                ..ready
            }
        ));
        assert!(!osr_runtime_payload_continuation_execution_ready(
            OsrRuntimePayloadContinuationExecutionFacts {
                output_covers_storeback: false,
                ..ready
            }
        ));
    }

    #[test]
    fn continuation_execution_accepts_each_independent_policy_family() {
        let base = OsrRuntimePayloadContinuationExecutionFacts {
            has_continuation_contract: true,
            string_direct_guard_valid: true,
            result_abi_matches_payload: true,
            deopt_sites_empty: true,
            output_covers_storeback: true,
            ..Default::default()
        };
        assert!(osr_runtime_payload_continuation_execution_ready(
            OsrRuntimePayloadContinuationExecutionFacts {
                explicit_install_and_call_probe: true,
                ..base
            }
        ));
        assert!(osr_runtime_payload_continuation_execution_ready(
            OsrRuntimePayloadContinuationExecutionFacts {
                string_direct_normal_return_contract: true,
                ..base
            }
        ));
        assert!(osr_runtime_payload_continuation_execution_ready(
            OsrRuntimePayloadContinuationExecutionFacts {
                bounded_numeric_continuation_policy: true,
                ..base
            }
        ));
        assert!(osr_runtime_payload_continuation_execution_ready(
            OsrRuntimePayloadContinuationExecutionFacts {
                bytecode_policy_window: true,
                ..base
            }
        ));
    }
}
