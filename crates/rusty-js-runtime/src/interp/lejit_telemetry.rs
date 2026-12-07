
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};

use crate::value::{ClosureInternals, InternalKind, Value};
use rusty_js_bytecode::op::{
    decode_i32, decode_u16, decode_u32, instruction_len_at, op_from_byte, Op,
};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

use super::async_await_resume_telemetry::record_async_await_resume_call_timing;
use super::lejit_direct_call_helpers::callee_bytecode_effect_descriptor_for_closure;
use super::lejit_direct_call_helpers::{
    SCANNER_CHARCODE_ISDIGIT_PAIR_ATTEMPT, SCANNER_CHARCODE_ISDIGIT_PAIR_FAIL_CLOSED,
    SCANNER_CHARCODE_ISDIGIT_PAIR_FUSED,
};
use super::lejit_entry_policy::object_bool_flag_expected_names;
use super::lejit_env::{
    array_callback_trace_enabled, buffer_static_call_counters_enabled,
    direct_numeric_timing_enabled, direct_obj_trace_enabled,
    entry_ic_shape_guard_fact_probe_enabled, event_emit_native_boundary_timing_enabled,
    interp_call_profile_enabled, interp_call_profile_source_names_enabled,
    json_fused_byte_output_counters_enabled, json_parse_call_boundary_counters_enabled,
    json_parse_transform_fused_phase_counters_enabled, json_parse_via_phase_counters_enabled,
    json_records_direct_materialize_counters_enabled, json_records_phase_counters_enabled,
    json_records_proto_prefill_counters_enabled, json_records_tags_materialize_counters_enabled,
    json_sampled_owner_counters_enabled, json_stringify_phase_counters_enabled,
    lejit_aria_caller_loop_body_subphase_timing_enabled, lejit_aria_parent_fusion_timing_enabled,
    lejit_binary_trees_longlived_virtual_lifetime_trace_enabled,
    lejit_binary_trees_producer_consumer_fusion_trace_enabled,
    lejit_call_arity_shape_counters_enabled, lejit_call_dispatch_timing_enabled,
    lejit_call_fast_admission_counters_enabled, lejit_call_inner_dispatch_timing_enabled,
    lejit_callmethod_candidate_trace_enabled, lejit_callmethod_site_stability_trace_enabled,
    lejit_captured_add_store_shape_sample_enabled, lejit_captured_add_store_shell_counters_enabled,
    lejit_closure_call_frame_timing_enabled, lejit_compartment_call_dispatch_timing_enabled,
    lejit_conditional_add_store_call_boundary_probe_enabled,
    lejit_conditional_add_store_compile_probe_enabled,
    lejit_conditional_add_store_contract_probe_enabled, lejit_construct_phase_timing_enabled,
    lejit_destructuring_iter_helper_direct_trace_enabled,
    lejit_direct_call_boundary_profiler_enabled,
    lejit_direct_call_boundary_proto_shape_labels_enabled,
    lejit_direct_tailcall_candidate_trace_enabled,
    lejit_direct_tailcall_void_leaf_admission_counters_enabled,
    lejit_direct_tailcall_void_leaf_phase_timing_enabled,
    lejit_entry_direct_candidate_timing_enabled, lejit_entry_gc_boundary_trace_enabled,
    lejit_entry_upvalue_fact_reason_counters_enabled, lejit_entry_upvalue_preload_timing_enabled,
    lejit_forof_fastnext_trace_all_enabled, lejit_forof_fastnext_trace_enabled,
    lejit_generated_value_profiler_enabled, lejit_generic_osr_dispatch_census_enabled,
    lejit_native_call_boundary_timing_enabled, lejit_object_non_callable_call_trace_enabled,
    lejit_op_call_admission_trace_enabled, lejit_op_call_phase_timing_enabled,
    lejit_op_call_receiver_shape_trace_enabled, lejit_pre_root_captured_phase_counters_enabled,
    lejit_prop_predicate_bridge_timing_enabled,
    lejit_script_var_global_bind_fast_path_trace_enabled, lejit_shape_add_body_classifier_enabled,
    lejit_shared_entry_execution_census_enabled, lejit_spectral_pair_fact_trace_enabled,
    object_bool_flag_shape_domain_probe_enabled, osr_backedge_phase_detail_enabled,
    osr_invoke_summary_every, osr_pre_snapshot_summary_every, osr_trace_enabled,
    promise_lazy_arrow_counters_enabled, safepoint_gc_phase_counters_enabled,
    timer_call_site_timing_enabled,
};

pub(super) fn lejit_fact_threaded_error_class_for_trace(error: &str) -> &'static str {
    if error.contains("side-effect-only general CallDirect")
        && error.contains("arity3-diagnostic-property-arg-materialization")
    {
        "side-effect-call-direct-pop-arity3-diagnostic-property-args"
    } else if error.contains("upvalue-callee property-arg materialization") {
        "side-effect-call-direct-pop-arity3-upvalue-callee-property-args"
    } else if error.contains("side-effect-only general CallDirect")
        && error.contains("object-field-rmw-callsite-arity")
    {
        "side-effect-call-direct-pop-object-field-rmw-arity"
    } else if error.contains("side-effect-only general CallDirect")
        && error.contains("object-field-rmw-mutated-object-param")
    {
        "side-effect-call-direct-pop-object-field-rmw-mutated-param"
    } else if error.contains("side-effect-only general CallDirect") {
        "side-effect-call-direct-pop"
    } else if error.contains("generic object method") {
        "generic-object-method-call"
    } else if error.contains("array-mutator IC call") {
        "array-mutator-ic-contract"
    } else if error.contains("entry return projection requires predicate-result ABI") {
        "predicate-result-abi"
    } else if error.contains("RegExp exec IC disabled: object-result resume boundary not derived") {
        "regexp-exec-object-result-resume-boundary"
    } else if error.contains("JumpIfKeep") || error.contains("kept cross-block stack value") {
        "jumpifkeep-cross-block-stack"
    } else if error.contains("stable constructor local") {
        "stable-constructor-argument-domain"
    } else if error.contains("mixed-domain OSR") {
        "mixed-domain-slot-map"
    } else {
        "other"
    }
}
use super::lejit_osr_types::{
    entry_numeric_captured_state_normalized_suffix_proto,
    entry_numeric_captured_state_storeback_prefix_owned_elided_contract,
    EntryNumericCapturedStateProbe, EntryStablePreloadProbe,
};
use super::lejit_scanner_predicate_telemetry::record_scanner_code_unit_predicate_callfast;
pub(super) use super::lejit_scanner_predicate_telemetry::record_scanner_codeunit_shell_timing;
use super::lejit_site338_prehot_prefix_timing_witness;
use super::osr_admission::{
    conditional_add_store_contract_for_closure, direct_tailcall_wrapper_mask_for_closure,
    osr_cache_state, osr_gate_trace_enabled, proto_is_accessor_tearoff, proto_reads_dynamic_this,
    shape_add_body_class_for_closure,
};
use super::runtime_env::{cruft_env_var, cruft_env_var_os, runtime_env_truthy};
use super::runtime_profiles::{
    interp_call_profile_source_suffix, interp_op_profile_by_frame_enabled,
    interp_op_profile_by_pc_enabled, EntryDirectCandidateTiming, EntryGcBoundaryTrace,
    EntryUpvaluePreloadTiming, InterpCallProfileRow, LejitCallDispatchTiming,
    LejitCallInnerDispatchTiming, LejitClosureCallFrameTiming, LejitDirectCallBoundaryProfileRow,
    LejitEntryCompiledInvokePhaseTiming, LejitGeneratedValueProfileRow,
    LejitNativeCallBoundaryTiming, LejitOpCallPhaseTiming, LejitStablePreloadDirectHitPhaseTiming,
    ARIA_ENTRY_FRAME_LOOP_TIMING_CALLS, ARIA_ENTRY_FRAME_LOOP_TIMING_CALL_NS,
    ARIA_ENTRY_FRAME_LOOP_TIMING_CLEANUP_NS, ARIA_ENTRY_FRAME_LOOP_TIMING_DECODE_NS,
    ARIA_ENTRY_FRAME_LOOP_TIMING_SETUP_NS, ARIA_ENTRY_FRAME_LOOP_TIMING_TOTAL_NS,
};
use super::{
    consume_op, describe_value_for_diag, entry_load_upvalue_next_op, entry_load_upvalue_next_shape,
    entry_load_upvalue_other_shape, entry_outer_body_shape, entry_outer_body_start_after_tdz,
    entry_outer_op_sequence, op_trace_detail, op_window_trace, scanner_jump_window_is_scan_frame,
    Frame, Runtime, RuntimeError, ACTIVE_FRAME_ALIASES,
};

pub(super) struct CallInnerShapeTiming {
    callee_kind: &'static str,
    display_name: String,
    params: usize,
    bytecode_len: usize,
    upvalues: usize,
    capture_payloads: String,
    locals: usize,
    jit_disabled: bool,
    reads_dynamic_this: bool,
    source_url: String,
    object_identity: Option<u32>,
    bytecode_fingerprint: Option<u64>,
    effect_kind: Option<rusty_js_jit::CalleeBytecodeEffectKind>,
    effect_surface: String,
}

pub(super) fn lejit_compile_error_next_receiver(err: &str) -> &'static str {
    if err.contains("InitPropStaticSlot")
        && err.contains("only fresh-object static init with represented value domain admitted")
    {
        "P-LEJIT-SURFACE-STRESS-WRITEBACKRMW-INITPROPSTATIC-FRESH-OBJECT-VALUE-DOMAIN-2026-09-20"
    } else if err.contains("Add at pc=271")
        && err.contains("owned string result requires exact local-string concat/writeback shape")
    {
        "P-LEJIT-SURFACE-STRESS-WRITEBACKRMW-OWNED-STRING-ADD-PC271-COMPILE-ADMISSION-2026-09-20"
    } else if err.contains(
        "function-tier SetPropOnObject disabled until named property writeback/deopt contract closes",
    ) {
        "P-LEJIT-SURFACE-STRESS-WRITEBACKRMW-SETPROPONOBJECT-NAMED-WRITEBACK-DEOPT-CONTRACT-2026-09-20"
    } else {
        "P-LEJIT-COMPILED-ENTRY-GENERIC-COMPILE-ERROR-ROUTE-2026-09-20"
    }
}

impl CallInnerShapeTiming {
    pub(super) fn capture(rt: &Runtime, callee: &Value) -> Option<Self> {
        if !call_inner_shape_capture_enabled() {
            return None;
        }
        let Value::Object(id) = callee else {
            return Some(Self::non_closure());
        };
        let object = rt.obj(*id);
        let InternalKind::Closure(c) = &object.internal_kind else {
            return Some(Self::non_closure());
        };
        Some(Self {
            callee_kind: "closure",
            display_name: c.proto.display_name.to_string(),
            params: usize::from(c.proto.params),
            bytecode_len: c.proto.bytecode.len(),
            upvalues: c.proto.upvalues.len(),
            capture_payloads: capture_payload_topology(rt, c),
            locals: c.proto.locals.len(),
            jit_disabled: c.jit_disabled.get(),
            reads_dynamic_this: proto_reads_dynamic_this(c.proto.as_ref()),
            source_url: c.proto.source_url.clone(),
            object_identity: Some(id.0),
            bytecode_fingerprint: Some(stable_bytecode_fingerprint(&c.proto.bytecode)),
            effect_kind: callee_bytecode_effect_descriptor_for_closure(rt, c).map(|row| row.kind),
            effect_surface: generic_callee_effect_surface(&c.proto.bytecode),
        })
    }

    fn non_closure() -> Self {
        Self {
            callee_kind: "non-closure",
            display_name: String::new(),
            params: 0,
            bytecode_len: 0,
            upvalues: 0,
            capture_payloads: String::new(),
            locals: 0,
            jit_disabled: false,
            reads_dynamic_this: false,
            source_url: String::new(),
            object_identity: None,
            bytecode_fingerprint: None,
            effect_kind: None,
            effect_surface: "non-closure".to_string(),
        }
    }
}

fn capture_payload_topology(rt: &Runtime, closure: &ClosureInternals) -> String {
    closure
        .upvalues
        .iter()
        .map(|cell| match &*cell.borrow() {
            Value::Undefined => "undefined",
            Value::Null => "null",
            Value::Boolean(_) => "boolean",
            Value::Number(_) => "number",
            Value::String(_) => "string",
            Value::BigInt(_) => "bigint",
            Value::Symbol(_) => "symbol",
            Value::Object(id) => match &rt.obj(*id).internal_kind {
                InternalKind::Ordinary => "object:ordinary",
                InternalKind::Array => "object:array",
                InternalKind::RegExp(_) => "object:regexp",
                InternalKind::Closure(_) => "object:closure",
                InternalKind::Function(_) => "object:function",
                InternalKind::BoundFunction(_) => "object:bound-function",
                InternalKind::Promise(_) => "object:promise",
                InternalKind::ModuleNamespace => "object:module-namespace",
                InternalKind::CompartmentProgram => "object:compartment-program",
                InternalKind::ArrayIterator => "object:array-iterator",
                InternalKind::Error => "object:error",
                InternalKind::Proxy(_) => "object:proxy",
                InternalKind::BoundaryWrapper(_) => "object:boundary-wrapper",
                InternalKind::NumberWrapper(_) => "object:number-wrapper",
                InternalKind::StringWrapper(_) => "object:string-wrapper",
                InternalKind::BooleanWrapper(_) => "object:boolean-wrapper",
                InternalKind::BigIntWrapper(_) => "object:bigint-wrapper",
                InternalKind::Composite => "object:composite",
                InternalKind::Generator(_) => "object:generator",
                InternalKind::MappedArguments { .. } => "object:mapped-arguments",
                InternalKind::IsHtmlDda => "object:is-html-dda",
            },
        })
        .collect::<Vec<_>>()
        .join(",")
}

fn call_inner_shape_capture_enabled() -> bool {
    let read = || {
        runtime_env_truthy("CRUFT_LEJIT_CALL_INNER_SHAPE_TIMING")
            || call_inner_direct_shape_census_enabled()
            || call_inner_semantic_census_enabled()
    };
    if cfg!(test) {
        return read();
    }
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(read)
}

fn call_inner_direct_shape_census_enabled() -> bool {
    if cfg!(test) {
        return runtime_env_truthy("CRUFT_LEJIT_CALL_INNER_DIRECT_SHAPE_CENSUS");
    }
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| runtime_env_truthy("CRUFT_LEJIT_CALL_INNER_DIRECT_SHAPE_CENSUS"))
}

fn generic_callee_effect_surface(bytecode: &[u8]) -> String {
    let mut pc = 0usize;
    let mut calls = false;
    let mut heap_read = false;
    let mut heap_write = false;
    let mut local_write = false;
    let mut may_throw = false;
    let mut suspend = false;

    while pc < bytecode.len() {
        let Some(op) = consume_op(bytecode, &mut pc) else {
            return "malformed".to_string();
        };
        let Some(next_pc) = pc.checked_add(op.operand_size()) else {
            return "malformed".to_string();
        };
        if next_pc > bytecode.len() {
            return "malformed".to_string();
        }
        pc = next_pc;
        match op {
            Op::Call
            | Op::CallMethod
            | Op::CallMethodIcCached
            | Op::TailCall
            | Op::TailCallMethod
            | Op::New
            | Op::DirectEval
            | Op::DirectEvalApply => {
                calls = true;
                may_throw = true;
            }
            Op::GetProp
            | Op::GetPropOnObject
            | Op::GetPropSkipForMethod
            | Op::GetArrayLengthDirect
            | Op::GetIndex
            | Op::SuperclassPrototype
            | Op::GetSuperConstructor => {
                heap_read = true;
                may_throw = true;
            }
            Op::SetProp
            | Op::SetPropStrict
            | Op::SetIndex
            | Op::SetIndexStrict
            | Op::DeleteProp
            | Op::DeleteIndex
            | Op::SetPrototype
            | Op::SetClassPrototype
            | Op::SetClassConstructorParent
            | Op::InitProp
            | Op::InitIndex
            | Op::InitPropStaticSlot => {
                heap_write = true;
                may_throw = true;
            }
            Op::StoreLocal
            | Op::StoreLocalHoistedFunc
            | Op::InitLocal
            | Op::StoreArg
            | Op::StoreUpvalue
            | Op::StoreUpvalueRaw
            | Op::StoreGlobal
            | Op::ResetLocalCell
            | Op::DeleteLocal
            | Op::DeleteUpvalue => local_write = true,
            Op::Throw
            | Op::TryEnter
            | Op::RequireObjectCoercible
            | Op::CheckConstructor
            | Op::CheckSuperclassConstructor => may_throw = true,
            Op::Await
            | Op::ModuleAwait
            | Op::Yield
            | Op::YieldDelegate
            | Op::AsyncYieldDelegate => suspend = true,
            _ => {}
        }
    }

    let mut classes = Vec::new();
    if calls {
        classes.push("call");
    }
    if heap_read {
        classes.push("heap-read");
    }
    if heap_write {
        classes.push("heap-write");
    }
    if local_write {
        classes.push("local-write");
    }
    if may_throw {
        classes.push("may-throw");
    }
    if suspend {
        classes.push("suspend");
    }
    if classes.is_empty() {
        "local-only".to_string()
    } else {
        classes.join("+")
    }
}

fn stable_bytecode_fingerprint(bytecode: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in bytecode {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100_0000_01b3);
    }
    hash
}

#[derive(Default)]
struct CallInnerDirectShapeCensusRow {
    calls: u64,
    identities: HashSet<u32>,
}

pub(super) fn record_call_inner_direct_shape_census(
    shape: Option<&CallInnerShapeTiming>,
    argc: usize,
) {
    if !call_inner_direct_shape_census_enabled() {
        return;
    }
    let Some(shape) = shape else {
        return;
    };
    let key = format!(
        "kind={} argc={} params={} bytecode_len={} bytecode_fp={} effect={} upvalues={} locals={} dynamic_this={}",
        shape.callee_kind,
        argc,
        shape.params,
        shape.bytecode_len,
        shape
            .bytecode_fingerprint
            .map(|fingerprint| format!("{fingerprint:016x}"))
            .unwrap_or_else(|| "none".to_string()),
        shape
            .effect_kind
            .map(|kind| format!("{kind:?}"))
            .unwrap_or_else(|| "unknown".to_string()),
        shape.upvalues,
        shape.locals,
        shape.reads_dynamic_this,
    );
    CALL_INNER_DIRECT_SHAPE_CENSUS.with(|census| {
        let mut census = census.borrow_mut();
        let row = census.entry(key.clone()).or_default();
        row.calls += 1;
        if let Some(identity) = shape.object_identity {
            row.identities.insert(identity);
        }
        if row.calls <= 8 || row.calls.is_power_of_two() {
            eprintln!(
                "[lejit-call-inner-direct-shape-census] calls={} identities={} {key}",
                row.calls,
                row.identities.len(),
            );
        }
    });
}

pub(super) fn call_inner_semantic_census_enabled() -> bool {
    if cfg!(test) {
        return runtime_env_truthy("CRUFT_LEJIT_CALL_INNER_SEMANTIC_CENSUS");
    }
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| runtime_env_truthy("CRUFT_LEJIT_CALL_INNER_SEMANTIC_CENSUS"))
}

fn call_inner_semantic_census_min_calls() -> u64 {
    static MIN_CALLS: OnceLock<u64> = OnceLock::new();
    *MIN_CALLS.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_CALL_INNER_SEMANTIC_CENSUS_MIN_CALLS")
            .ok()
            .and_then(|value| value.parse().ok())
            .filter(|value| *value > 0)
            .unwrap_or(1)
    })
}

fn call_inner_semantic_census_name_filter() -> Option<&'static str> {
    static FILTER: OnceLock<Option<String>> = OnceLock::new();
    FILTER
        .get_or_init(|| cruft_env_var("CRUFT_LEJIT_CALL_INNER_SEMANTIC_CENSUS_NAME").ok())
        .as_deref()
}

fn call_inner_semantic_census_should_emit(calls: u64, min_calls: u64) -> bool {
    if min_calls == 1 {
        calls <= 8 || calls.is_power_of_two()
    } else {
        calls >= min_calls && calls.is_power_of_two()
    }
}

#[derive(Default)]
struct CallInnerSemanticCensusRow {
    calls: u64,
}

pub(super) fn record_call_inner_semantic_census(
    shape: Option<&CallInnerShapeTiming>,
    this: &Value,
    args: &[Value],
    result: &Result<Value, RuntimeError>,
    pending_tail_call: bool,
    indexed_epoch_before: u64,
    indexed_epoch_after: u64,
    array_push_epoch_before: u64,
    array_push_epoch_after: u64,
    observed_object_epoch_deltas: &[(u64, u64)],
) {
    if !call_inner_semantic_census_enabled() {
        return;
    }
    let Some(shape) = shape else {
        return;
    };
    if let Some(name_filter) = call_inner_semantic_census_name_filter() {
        if shape.display_name != name_filter {
            return;
        }
    }
    let arg_domains = args
        .iter()
        .map(semantic_value_census_domain)
        .collect::<Vec<_>>()
        .join(",");
    let result_domain = match result {
        Ok(value) => semantic_value_domain(value),
        Err(_) => "throw",
    };
    let continuation = if pending_tail_call {
        "tail-call"
    } else {
        "return"
    };
    let observed_object_mutations = observed_object_epoch_deltas
        .iter()
        .filter(|(before, after)| before != after)
        .count();
    let key = format!(
        "kind={} name={} argc={} params={} bytecode_len={} bytecode_fp={} effect={} effect_surface={} upvalues={} capture_payloads=[{}] locals={} dynamic_this={} this={} args=[{}] result={} continuation={} mutation_epoch=indexed:{indexed_epoch_before}->{indexed_epoch_after};array_push:{array_push_epoch_before}->{array_push_epoch_after};object_args:observed:{}:changed:{observed_object_mutations}",
        shape.callee_kind,
        shape.display_name,
        args.len(),
        shape.params,
        shape.bytecode_len,
        shape
            .bytecode_fingerprint
            .map(|fingerprint| format!("{fingerprint:016x}"))
            .unwrap_or_else(|| "none".to_string()),
        shape
            .effect_kind
            .map(|kind| format!("{kind:?}"))
            .unwrap_or_else(|| "unknown".to_string()),
        shape.effect_surface,
        shape.upvalues,
        shape.capture_payloads,
        shape.locals,
        shape.reads_dynamic_this,
        semantic_value_domain(this),
        arg_domains,
        result_domain,
        continuation,
        observed_object_epoch_deltas.len(),
    );
    static EMITTED: AtomicU64 = AtomicU64::new(0);
    const MAX_ROWS: u64 = 256;
    CALL_INNER_SEMANTIC_CENSUS.with(|census| {
        let mut census = census.borrow_mut();
        let row = census.entry(key.clone()).or_default();
        row.calls += 1;
        if call_inner_semantic_census_should_emit(row.calls, call_inner_semantic_census_min_calls())
            && EMITTED.fetch_add(1, Ordering::Relaxed) < MAX_ROWS
        {
            eprintln!(
                "[lejit-call-inner-semantic-census] calls={} {key}",
                row.calls
            );
        }
    });
}

#[cfg(test)]
mod call_inner_semantic_census_tests {
    use super::call_inner_semantic_census_should_emit;

    #[test]
    fn default_emits_early_rows_and_powers_of_two() {
        assert!(call_inner_semantic_census_should_emit(3, 1));
        assert!(!call_inner_semantic_census_should_emit(9, 1));
        assert!(call_inner_semantic_census_should_emit(16, 1));
    }

    #[test]
    fn hotness_gate_emits_only_eligible_powers_of_two() {
        assert!(!call_inner_semantic_census_should_emit(512, 1024));
        assert!(call_inner_semantic_census_should_emit(1024, 1024));
        assert!(!call_inner_semantic_census_should_emit(1536, 1024));
        assert!(call_inner_semantic_census_should_emit(2048, 1024));
    }
}

fn semantic_value_domain(value: &Value) -> &'static str {
    match value {
        Value::Undefined => "undefined",
        Value::Null => "null",
        Value::Boolean(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::BigInt(_) => "bigint",
        Value::Symbol(_) => "symbol",
        Value::Object(_) => "object",
    }
}

fn semantic_value_census_domain(value: &Value) -> String {
    match value {
        Value::Number(number) if !number.is_finite() => "number:nonfinite".to_string(),
        Value::Number(number) if number.fract() != 0.0 => "number:fractional".to_string(),
        Value::Number(number) if (0.0..=127.0).contains(number) => "number:ascii".to_string(),
        Value::Number(number) if (0.0..=0xffff as f64).contains(number) => {
            "number:bmp-nonascii".to_string()
        }
        Value::Number(_) => "number:astral-or-outside".to_string(),
        _ => semantic_value_domain(value).to_string(),
    }
}

pub(super) fn trace_call_inner_shape_timing(
    shape: Option<&CallInnerShapeTiming>,
    argc: usize,
    inner_ns: u128,
) {
    if inner_ns < 1_000_000 && !runtime_env_truthy("CRUFT_LEJIT_CALL_INNER_SHAPE_TIMING_ALL") {
        return;
    }
    let Some(shape) = shape else {
        return;
    };
    eprintln!(
        "[lejit-call-inner-shape-timing] name={} argc={} ns={} callee_kind={} params={} bytecode_len={} upvalues={} locals={} jit_disabled={} reads_dynamic_this={} source_url=\"{}\" next=P-LEJIT-V8-WEBTOOLING-ACORN-DYNAMIC-THIS-SCANNER-LOOP-CHARCODE-DRAIN-2026-09-15",
        shape.display_name,
        argc,
        inner_ns,
        shape.callee_kind,
        shape.params,
        shape.bytecode_len,
        shape.upvalues,
        shape.locals,
        shape.jit_disabled,
        shape.reads_dynamic_this,
        shape.source_url.replace('"', "'"),
    );
}

pub(super) fn map_storage_count_churn_counters_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        std::env::var("CRUFT_MAP_STORAGE_COUNT_CHURN_COUNTERS")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn record_map_storage_count_churn(kind: &'static str, key_len: usize) {
    if !map_storage_count_churn_counters_enabled() {
        return;
    }
    static OPS: AtomicU64 = AtomicU64::new(0);
    static UPDATES: AtomicU64 = AtomicU64::new(0);
    static INSERTS: AtomicU64 = AtomicU64::new(0);
    static KEY_BYTES: AtomicU64 = AtomicU64::new(0);
    static EVERY: OnceLock<u64> = OnceLock::new();
    let every = *EVERY.get_or_init(|| {
        std::env::var("CRUFT_MAP_STORAGE_COUNT_CHURN_COUNTERS_EVERY")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .filter(|v| *v > 0)
            .unwrap_or(100_000)
    });
    let ops = OPS.fetch_add(1, Ordering::Relaxed) + 1;
    let updates = if kind == "update" {
        UPDATES.fetch_add(1, Ordering::Relaxed) + 1
    } else {
        UPDATES.load(Ordering::Relaxed)
    };
    let inserts = if kind == "insert" {
        INSERTS.fetch_add(1, Ordering::Relaxed) + 1
    } else {
        INSERTS.load(Ordering::Relaxed)
    };
    let key_bytes = KEY_BYTES.fetch_add(key_len as u64, Ordering::Relaxed) + key_len as u64;
    if ops <= 16 || ops % every == 0 {
        eprintln!(
            "[map-storage-count-churn] ops={ops} updates={updates} inserts={inserts} key_bytes={key_bytes} last={kind}"
        );
    }
}

pub(super) fn map_storage_size_counters_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        std::env::var("CRUFT_MAP_STORAGE_SIZE_COUNTERS")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn record_map_storage_size(kind: &'static str, key_len: usize, size: usize) {
    if !map_storage_size_counters_enabled() {
        return;
    }
    static OPS: AtomicU64 = AtomicU64::new(0);
    static MAX_SIZE: AtomicUsize = AtomicUsize::new(0);
    static SIZE_SUM: AtomicU64 = AtomicU64::new(0);
    static EVERY: OnceLock<u64> = OnceLock::new();
    let every = *EVERY.get_or_init(|| {
        std::env::var("CRUFT_MAP_STORAGE_SIZE_COUNTERS_EVERY")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .filter(|v| *v > 0)
            .unwrap_or(100_000)
    });
    let ops = OPS.fetch_add(1, Ordering::Relaxed) + 1;
    SIZE_SUM.fetch_add(size as u64, Ordering::Relaxed);
    let mut max_size = MAX_SIZE.load(Ordering::Relaxed);
    while size > max_size {
        match MAX_SIZE.compare_exchange_weak(max_size, size, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => break,
            Err(current) => max_size = current,
        }
    }
    if ops <= 16 || ops % every == 0 {
        let size_sum = SIZE_SUM.load(Ordering::Relaxed);
        let max_size = MAX_SIZE.load(Ordering::Relaxed);
        let avg_size = size_sum as f64 / ops as f64;
        eprintln!(
            "[map-storage-size] ops={ops} avg_size={avg_size:.1} max_size={max_size} last_size={size} last_key_len={key_len} last={kind}"
        );
    }
}

pub(super) fn record_map_proto_storage_churn(kind: &'static str, key_len: usize, existed: bool) {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    if !*ENABLED.get_or_init(|| {
        std::env::var("CRUFT_MAP_PROTO_STORAGE_CHURN_COUNTERS")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    }) {
        return;
    }
    static OPS: AtomicU64 = AtomicU64::new(0);
    static GETS: AtomicU64 = AtomicU64::new(0);
    static SETS: AtomicU64 = AtomicU64::new(0);
    static HITS: AtomicU64 = AtomicU64::new(0);
    static MISSES: AtomicU64 = AtomicU64::new(0);
    static KEY_BYTES: AtomicU64 = AtomicU64::new(0);
    static EVERY: OnceLock<u64> = OnceLock::new();
    let every = *EVERY.get_or_init(|| {
        std::env::var("CRUFT_MAP_PROTO_STORAGE_CHURN_COUNTERS_EVERY")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .filter(|v| *v > 0)
            .unwrap_or(100_000)
    });
    let ops = OPS.fetch_add(1, Ordering::Relaxed) + 1;
    let gets = if kind == "get" || kind == "has" {
        GETS.fetch_add(1, Ordering::Relaxed) + 1
    } else {
        GETS.load(Ordering::Relaxed)
    };
    let sets = if kind == "set" {
        SETS.fetch_add(1, Ordering::Relaxed) + 1
    } else {
        SETS.load(Ordering::Relaxed)
    };
    let hits = if existed {
        HITS.fetch_add(1, Ordering::Relaxed) + 1
    } else {
        HITS.load(Ordering::Relaxed)
    };
    let misses = if existed {
        MISSES.load(Ordering::Relaxed)
    } else {
        MISSES.fetch_add(1, Ordering::Relaxed) + 1
    };
    let key_bytes = KEY_BYTES.fetch_add(key_len as u64, Ordering::Relaxed) + key_len as u64;
    if ops <= 16 || ops % every == 0 {
        eprintln!(
            "[map-proto-storage-churn] ops={ops} gets={gets} sets={sets} hits={hits} misses={misses} key_bytes={key_bytes} last={kind} existed={existed}"
        );
    }
}

pub(super) fn lejit_call_dispatch_name(rt: &Runtime, callee: &Value) -> String {
    let Value::Object(id) = callee else {
        return format!("{:?}", std::mem::discriminant(callee));
    };
    match &rt.obj(*id).internal_kind {
        crate::value::InternalKind::Closure(c) => {
            let name = c.proto.display_name.as_str();
            if name.is_empty() {
                if lejit_direct_call_boundary_proto_shape_labels_enabled() {
                    format!(
                        "<closure:params={}:len={}:locals={}:upvalues={}:async={}:gen={}:class={}>",
                        c.proto.params,
                        c.proto.bytecode.len(),
                        c.proto.locals.len(),
                        c.proto.upvalues.len(),
                        c.proto.is_async,
                        c.proto.is_generator,
                        c.proto.is_class_constructor,
                    )
                } else {
                    "<closure>".to_string()
                }
            } else {
                name.to_string()
            }
        }
        crate::value::InternalKind::Function(f) => f.name.clone(),
        crate::value::InternalKind::BoundFunction(_) => "<bound>".to_string(),
        crate::value::InternalKind::Proxy(_) => "<proxy>".to_string(),
        crate::value::InternalKind::IsHtmlDda => "<is-html-dda>".to_string(),
        _ => "<non-callable-object>".to_string(),
    }
}

pub(super) fn interp_call_profile_name(rt: &Runtime, callee: &Value) -> String {
    let Value::Object(id) = callee else {
        return format!("{:?}", std::mem::discriminant(callee));
    };
    let object = rt.obj(*id);
    let crate::value::InternalKind::Closure(c) = &object.internal_kind else {
        return lejit_call_dispatch_name(rt, callee);
    };
    let name = c.proto.display_name.as_str();
    if !name.is_empty() {
        if interp_call_profile_source_names_enabled() {
            let source_label = interp_call_profile_source_suffix(&c.proto.source_url);
            return format!("{name}@{source_label}");
        }
        return name.to_string();
    }
    let proto_addr = std::rc::Rc::as_ptr(&c.proto) as usize;
    let source_label = c
        .proto
        .source_url
        .rsplit('/')
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or("<unknown>");
    let pos = c
        .proto
        .source_map
        .first()
        .and_then(|(_, span)| {
            (!c.proto.line_starts.is_empty()).then(|| {
                rusty_js_bytecode::byte_offset_to_line_col(
                    &c.proto.line_starts,
                    span.start() as u32,
                )
            })
        })
        .map(|(line, col)| format!("{line}:{col}"))
        .unwrap_or_else(|| "?:?".to_string());
    format!("<closure>@{source_label}:{pos}#{proto_addr:x}")
}

pub(super) fn interp_op_profile_frame_key(
    rt: &Runtime,
    frame: &Frame<'_>,
    pc: usize,
) -> Option<String> {
    let by_frame = interp_op_profile_by_frame_enabled();
    let by_pc = interp_op_profile_by_pc_enabled();
    if !by_frame && !by_pc {
        return None;
    }
    let source_label = interp_call_profile_source_suffix(frame.source_url);
    let frame_key = if let Some(id) = frame.executing_function {
        if let crate::value::InternalKind::Closure(c) = &rt.obj(id).internal_kind {
            let name = c.proto.display_name.as_str();
            if !name.is_empty() {
                format!("{name}@{source_label}")
            } else {
                source_label.to_string()
            }
        } else {
            source_label.to_string()
        }
    } else {
        source_label.to_string()
    };

    let frame_key = format!(
        "{frame_key}:bytecode={:x}/{}",
        frame.bytecode.as_ptr() as usize,
        frame.bytecode.len()
    );
    if by_pc {
        Some(format!("{frame_key}:pc={pc}"))
    } else {
        Some(frame_key)
    }
}

pub(super) fn interp_op_exclusive_profile_callee_key(
    rt: &Runtime,
    frame: &Frame<'_>,
) -> Option<String> {
    let id = frame.executing_function?;
    let crate::value::InternalKind::Closure(c) = &rt.obj(id).internal_kind else {
        return None;
    };
    let source_label = interp_call_profile_source_suffix(frame.source_url);
    let name = c.proto.display_name.as_str();
    let proto_addr = std::rc::Rc::as_ptr(&c.proto) as usize;
    Some(if name.is_empty() {
        format!("{source_label}#proto={proto_addr:x}")
    } else {
        format!("{name}@{source_label}#proto={proto_addr:x}")
    })
}

pub(super) fn lejit_focused_captured_upvalue_state_probe(
    rt: &Runtime,
    closure: &ClosureInternals,
) -> String {
    let mut loads = vec![0usize; closure.upvalues.len()];
    let mut stores = vec![0usize; closure.upvalues.len()];
    let mut raw_stores = vec![0usize; closure.upvalues.len()];
    let mut pc = 0usize;
    while pc < closure.proto.bytecode.len() {
        let Some(op) = consume_op(&closure.proto.bytecode, &mut pc) else {
            break;
        };
        let operand_start = pc;
        let operand_end = pc.saturating_add(op.operand_size());
        if operand_end > closure.proto.bytecode.len() {
            break;
        }
        if matches!(op, Op::LoadUpvalue | Op::StoreUpvalue | Op::StoreUpvalueRaw) {
            let slot = usize::from(decode_u16(&closure.proto.bytecode, operand_start));
            if let Some(count) = match op {
                Op::LoadUpvalue => loads.get_mut(slot),
                Op::StoreUpvalue => stores.get_mut(slot),
                Op::StoreUpvalueRaw => raw_stores.get_mut(slot),
                _ => None,
            } {
                *count += 1;
            }
        }
        pc = operand_end;
    }

    let mut rows = Vec::new();
    for (slot, cell) in closure.upvalues.iter().enumerate() {
        let load_count = loads.get(slot).copied().unwrap_or(0);
        let store_count = stores.get(slot).copied().unwrap_or(0);
        let raw_store_count = raw_stores.get(slot).copied().unwrap_or(0);
        if load_count == 0 && store_count == 0 && raw_store_count == 0 {
            continue;
        }
        let desc = closure
            .proto
            .upvalues
            .get(slot)
            .map(|desc| desc.name.as_str())
            .unwrap_or("<unnamed>");
        let value = cell.borrow();
        let domain = match &*value {
            Value::Number(n) if n.is_finite() => {
                if n.fract() == 0.0 && *n >= i64::MIN as f64 && *n <= i64::MAX as f64 {
                    "number:finite-int"
                } else {
                    "number:finite-f64"
                }
            }
            Value::Number(_) => "number:nonfinite",
            Value::Boolean(_) => "boolean",
            Value::String(_) => "string",
            Value::Symbol(symbol) => {
                rows.push(format!(
                    "{}:{}:symbol:key={}:loads={}:stores={}:raw_stores={}",
                    slot,
                    desc,
                    symbol.as_str(),
                    load_count,
                    store_count,
                    raw_store_count
                ));
                continue;
            }
            Value::Undefined => "undefined",
            Value::Null => "null",
            Value::Object(id) => {
                let object = rt.obj(*id);
                match &object.internal_kind {
                    InternalKind::Closure(c) => {
                        if c.is_arrow {
                            "object:arrow-closure"
                        } else {
                            "object:closure"
                        }
                    }
                    InternalKind::Array => "object:array",
                    InternalKind::Ordinary => "object:ordinary",
                    InternalKind::Function(_) => "object:function",
                    InternalKind::BoundFunction(_) => "object:bound-function",
                    _ => "object:other",
                }
            }
            _ => "other",
        };
        rows.push(format!(
            "{}:{}:{}:loads={}:stores={}:raw_stores={}",
            slot, desc, domain, load_count, store_count, raw_store_count
        ));
    }
    rows.join(";")
}

thread_local! {
    static INTERP_CALL_PROFILE_CHILD_STACK: RefCell<Vec<u128>> = const { RefCell::new(Vec::new()) };
    static DIRECT_CALL1_NUMERIC_TRACE_COUNT: Cell<u64> = const { Cell::new(0) };
    static DIRECT_CALL1_NUMERIC_TIMING_COUNT: Cell<u64> = const { Cell::new(0) };
    static DIRECT_CALL0_OBJRET_TRACE_COUNT: Cell<u64> = const { Cell::new(0) };
    static DIRECT_CALL1_OBJ_TRACE_COUNT: Cell<u64> = const { Cell::new(0) };
    static LEJIT_CALL_DISPATCH_TIMING: RefCell<LejitCallDispatchTiming> =
        const { RefCell::new(LejitCallDispatchTiming::new()) };
    static LEJIT_CALL_INNER_DISPATCH_TIMING: RefCell<LejitCallInnerDispatchTiming> =
        const { RefCell::new(LejitCallInnerDispatchTiming::new()) };
    static CALL_INNER_DIRECT_SHAPE_CENSUS: RefCell<HashMap<String, CallInnerDirectShapeCensusRow>> =
        RefCell::new(HashMap::new());
    static CALL_INNER_SEMANTIC_CENSUS: RefCell<HashMap<String, CallInnerSemanticCensusRow>> =
        RefCell::new(HashMap::new());
    static LEJIT_CLOSURE_CALL_FRAME_TIMING: RefCell<LejitClosureCallFrameTiming> =
        const { RefCell::new(LejitClosureCallFrameTiming::new()) };
    static LEJIT_CLOSURE_CALL_FRAME_TIMING_BY_SHAPE: RefCell<HashMap<String, LejitClosureCallFrameTiming>> =
        RefCell::new(HashMap::new());
    static LEJIT_NATIVE_CALL_BOUNDARY_TIMING: RefCell<LejitNativeCallBoundaryTiming> =
        const { RefCell::new(LejitNativeCallBoundaryTiming::new()) };
    static LEJIT_NATIVE_CALL_BOUNDARY_TIMING_BY_CALLEE: RefCell<HashMap<String, LejitNativeCallBoundaryTiming>> =
        RefCell::new(HashMap::new());
    static LEJIT_DIRECT_CALL_BOUNDARY_PROFILE: RefCell<HashMap<String, LejitDirectCallBoundaryProfileRow>> =
        RefCell::new(HashMap::new());
    static LEJIT_GENERATED_VALUE_PROFILE: RefCell<HashMap<usize, LejitGeneratedValueProfileRow>> =
        RefCell::new(HashMap::new());
    static INTERP_CALL_PROFILE: RefCell<HashMap<String, InterpCallProfileRow>> =
        RefCell::new(HashMap::new());
    static ENTRY_UPVALUE_PRELOAD_TIMING: RefCell<EntryUpvaluePreloadTiming> =
        const { RefCell::new(EntryUpvaluePreloadTiming::new()) };
    static ENTRY_DIRECT_CANDIDATE_TIMING: RefCell<EntryDirectCandidateTiming> =
        const { RefCell::new(EntryDirectCandidateTiming::new()) };
    static ENTRY_GC_BOUNDARY_TRACE: RefCell<EntryGcBoundaryTrace> =
        const { RefCell::new(EntryGcBoundaryTrace::new()) };
    static LEJIT_OP_CALL_PHASE_TIMING: RefCell<LejitOpCallPhaseTiming> =
        const { RefCell::new(LejitOpCallPhaseTiming::new()) };
    static LEJIT_OP_CALL_PHASE_TIMING_BY_RECEIVER: RefCell<HashMap<String, LejitOpCallPhaseTiming>> =
        RefCell::new(HashMap::new());
    static LEJIT_ARIA_CALLER_LOOP_BODY_SUBPHASE_TIMING: RefCell<LejitOpCallPhaseTiming> =
        const { RefCell::new(LejitOpCallPhaseTiming::new()) };
    static LEJIT_STABLE_PRELOAD_DIRECT_HIT_PHASE_TIMING: RefCell<LejitStablePreloadDirectHitPhaseTiming> =
        const { RefCell::new(LejitStablePreloadDirectHitPhaseTiming::new()) };
    static LEJIT_ENTRY_COMPILED_INVOKE_PHASE_TIMING: RefCell<HashMap<String, LejitEntryCompiledInvokePhaseTiming>> =
        RefCell::new(HashMap::new());
}

pub(super) static LEJIT_FANNKUCH_OBJECT_STATE_PROBE_SITE314_FIRES: AtomicUsize =
    AtomicUsize::new(0);
pub(super) static LEJIT_FANNKUCH_OBJECT_STATE_PROBE_SITE721_FIRES: AtomicUsize =
    AtomicUsize::new(0);
pub(super) static LEJIT_FANNKUCH_PACKED_LENGTH_ADMISSION_SITE314_FIRES: AtomicUsize =
    AtomicUsize::new(0);
pub(super) static LEJIT_FANNKUCH_PACKED_LENGTH_ADMISSION_SITE721_FIRES: AtomicUsize =
    AtomicUsize::new(0);
pub(super) static LEJIT_FANNKUCH_PACKED_LENGTH_ADMISSION_ROWS: AtomicU64 = AtomicU64::new(0);
pub(super) static LEJIT_FANNKUCH_PACKED_LENGTH_ADMISSION_VALIDATED: AtomicU64 = AtomicU64::new(0);
pub(super) static LEJIT_FANNKUCH_PACKED_LENGTH_ADMISSION_FAILURES: AtomicU64 = AtomicU64::new(0);
static PROMISE_LAZY_ARROW_THEN_HANDLER_VALUES: AtomicU64 = AtomicU64::new(0);
static PROMISE_LAZY_ARROW_MAKE_ARROW_ALLOCATIONS: AtomicU64 = AtomicU64::new(0);
static PROMISE_LAZY_ARROW_MARKER_CALL_SITES: AtomicU64 = AtomicU64::new(0);
static PROMISE_LAZY_ARROW_REACTION_HANDLERS: AtomicU64 = AtomicU64::new(0);

pub(super) fn record_promise_lazy_arrow_then_handler_value(
    on_fulfilled: Option<&Value>,
    on_rejected: Option<&Value>,
) {
    if !promise_lazy_arrow_counters_enabled() {
        return;
    }
    if on_fulfilled.is_none() && on_rejected.is_none() {
        return;
    }
    let n = PROMISE_LAZY_ARROW_THEN_HANDLER_VALUES.fetch_add(1, Ordering::Relaxed) + 1;
    if n <= 16 || n % 1024 == 0 {
        eprintln!(
            "[promise-lazy-arrow-counters] then_handler_values={} fulfilled={} rejected={}",
            n,
            on_fulfilled.is_some(),
            on_rejected.is_some()
        );
    }
}

pub(super) fn record_promise_lazy_arrow_make_arrow_allocation(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) {
    if !promise_lazy_arrow_counters_enabled() {
        return;
    }
    let n = PROMISE_LAZY_ARROW_MAKE_ARROW_ALLOCATIONS.fetch_add(1, Ordering::Relaxed) + 1;
    if n <= 16 || n % 1024 == 0 {
        eprintln!(
            "[promise-lazy-arrow-counters] make_arrow_allocations={} params={} upvalues={} bytecode_len={} name={}",
            n,
            proto.params,
            proto.upvalues.len(),
            proto.bytecode.len(),
            proto.display_name
        );
    }
}

fn frame_has_exact_construct_tag(frame: &Frame<'_>, site_pc: usize, tag: &'static str) -> bool {
    frame
        .construct_tags
        .iter()
        .any(|&(off, name)| off == site_pc && name == tag)
}

pub(super) fn record_promise_lazy_arrow_marker_call_site(
    frame: &Frame<'_>,
    site_pc: usize,
    argc: usize,
    method_name: Option<&str>,
) {
    if !promise_lazy_arrow_counters_enabled()
        || !frame_has_exact_construct_tag(frame, site_pc, "promise-then-inline-arrow")
    {
        return;
    }
    let n = PROMISE_LAZY_ARROW_MARKER_CALL_SITES.fetch_add(1, Ordering::Relaxed) + 1;
    if n <= 16 || n % 1024 == 0 {
        eprintln!(
            "[promise-lazy-arrow-counters] marker_call_sites={} pc={} argc={} method={}",
            n,
            site_pc,
            argc,
            method_name.unwrap_or("?")
        );
    }
}

pub(super) fn record_promise_lazy_arrow_reaction_handler(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) {
    if !promise_lazy_arrow_counters_enabled() {
        return;
    }
    let n = PROMISE_LAZY_ARROW_REACTION_HANDLERS.fetch_add(1, Ordering::Relaxed) + 1;
    if n <= 16 || n % 1024 == 0 {
        eprintln!(
            "[promise-lazy-arrow-counters] lazy_reaction_handlers={} params={} upvalues={} bytecode_len={} name={}",
            n,
            proto.params,
            proto.upvalues.len(),
            proto.bytecode.len(),
            proto.display_name
        );
    }
}

pub(super) fn trace_array_callback_fast(kind: &str, len: usize) {
    if array_callback_trace_enabled() {
        static FAST_COUNT: AtomicU64 = AtomicU64::new(0);
        let n = FAST_COUNT.fetch_add(1, Ordering::Relaxed) + 1;
        if n <= 12 || n % 1_000 == 0 {
            eprintln!("[array-callback-fast] count={n} kind={kind} len={len}");
        }
    }
}

pub(super) fn trace_array_callback_miss_reason(kind: &str, reason: &str) {
    if array_callback_trace_enabled() {
        static MISS_COUNT: AtomicU64 = AtomicU64::new(0);
        let n = MISS_COUNT.fetch_add(1, Ordering::Relaxed) + 1;
        if n <= 12 || n % 1_000 == 0 {
            eprintln!("[array-callback-fast-miss] count={n} kind={kind} reason={reason}");
        }
    }
}

pub(super) fn trace_array_callback_miss(
    kind: &str,
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) {
    if array_callback_trace_enabled() {
        static BYTECODE_MISS_COUNT: AtomicU64 = AtomicU64::new(0);
        let n = BYTECODE_MISS_COUNT.fetch_add(1, Ordering::Relaxed) + 1;
        if n <= 12 || n % 1_000 == 0 {
            eprintln!(
                "[array-callback-fast-miss-bytecode] count={n} kind={kind} name={} params={} bytecode={:?}",
                proto.display_name, proto.params, proto.bytecode
            );
        }
    }
}

pub(super) fn record_call_function3_callback_crossing(
    callee_name: &str,
    arm: &'static str,
    fast_shell_ns: u128,
    fallback_ns: u128,
    total_ns: u128,
    ok: bool,
) {
    static ROWS: AtomicU64 = AtomicU64::new(0);
    static SHELL_HITS: AtomicU64 = AtomicU64::new(0);
    static FALLBACKS: AtomicU64 = AtomicU64::new(0);
    static TOTAL_NS: AtomicU64 = AtomicU64::new(0);
    let row = ROWS.fetch_add(1, Ordering::Relaxed) + 1;
    if arm == "fallback-call-function" || arm == "depth-or-newtarget-fallback" {
        FALLBACKS.fetch_add(1, Ordering::Relaxed);
    } else {
        SHELL_HITS.fetch_add(1, Ordering::Relaxed);
    }
    let clamped_total_ns = total_ns.min(u64::MAX as u128) as u64;
    TOTAL_NS.fetch_add(clamped_total_ns, Ordering::Relaxed);
    if row <= 128 || row.is_power_of_two() || row % 4096 == 0 {
        let shell_hits = SHELL_HITS.load(Ordering::Relaxed);
        let fallbacks = FALLBACKS.load(Ordering::Relaxed);
        let aggregate_total_ns = TOTAL_NS.load(Ordering::Relaxed);
        eprintln!(
            "[lejit-callback-crossing-phase-timing] row={} name={} arm={} fast_shell_ns={} fallback_ns={} total_ns={} aggregate_total_ns={} shell_hits={} fallbacks={} ok={} next=P-LEJIT-V8-WEBTOOLING-ACORN-CALLBACK-FOREACH-REGION-FUSION-OR-CROSSING-COUNT-2026-09-19",
            row,
            callee_name,
            arm,
            fast_shell_ns,
            fallback_ns,
            total_ns,
            aggregate_total_ns,
            shell_hits,
            fallbacks,
            ok,
        );
    }
}

pub(super) fn record_lejit_shared_entry_execution_census(phase: &'static str) {
    if !lejit_shared_entry_execution_census_enabled() {
        return;
    }

    static CACHE_COMPILED: AtomicU64 = AtomicU64::new(0);
    static CACHE_NEGATIVE: AtomicU64 = AtomicU64::new(0);
    static CACHE_ABSENT: AtomicU64 = AtomicU64::new(0);
    static COMPILE_ATTEMPT: AtomicU64 = AtomicU64::new(0);
    static COMPILE_SUCCESS: AtomicU64 = AtomicU64::new(0);
    static COMPILE_REFUSED: AtomicU64 = AtomicU64::new(0);
    static INVOKE_ENTER: AtomicU64 = AtomicU64::new(0);
    static ADMISSION_REFUSED: AtomicU64 = AtomicU64::new(0);
    static DOMAIN_REFUSED: AtomicU64 = AtomicU64::new(0);
    static DEOPT_REFUSED: AtomicU64 = AtomicU64::new(0);
    static EXECUTION_DISABLED: AtomicU64 = AtomicU64::new(0);
    static GENERATED_DISPATCH: AtomicU64 = AtomicU64::new(0);
    static GENERATED_NO_RESULT: AtomicU64 = AtomicU64::new(0);
    static GENERATED_RESULT: AtomicU64 = AtomicU64::new(0);

    let counter = match phase {
        "cache-compiled" => &CACHE_COMPILED,
        "cache-negative" => &CACHE_NEGATIVE,
        "cache-absent" | "cache-stale-proto" => &CACHE_ABSENT,
        "compile-attempt" => &COMPILE_ATTEMPT,
        "compile-success" => &COMPILE_SUCCESS,
        "compile-refused" => &COMPILE_REFUSED,
        "invoke-enter" => &INVOKE_ENTER,
        "admission-refused" => &ADMISSION_REFUSED,
        "domain-refused" => &DOMAIN_REFUSED,
        "deopt-refused" => &DEOPT_REFUSED,
        "execution-disabled" => &EXECUTION_DISABLED,
        "generated-dispatch" => &GENERATED_DISPATCH,
        "generated-no-result" => &GENERATED_NO_RESULT,
        "generated-result" => &GENERATED_RESULT,
        _ => return,
    };
    let row = counter.fetch_add(1, Ordering::Relaxed) + 1;
    if row > 16 && !row.is_power_of_two() && row % 4096 != 0 {
        return;
    }
    eprintln!(
        "[lejit-shared-entry-execution-census] phase={phase} row={row} cache_compiled={} cache_negative={} cache_absent={} compile_attempt={} compile_success={} compile_refused={} invoke_enter={} admission_refused={} domain_refused={} deopt_refused={} execution_disabled={} generated_dispatch={} generated_no_result={} generated_result={} next=P-LEJIT-TYPESCRIPT-DEFAULT-JIT-SHARED-EXECUTION-ATTRIBUTION-FBM147",
        CACHE_COMPILED.load(Ordering::Relaxed),
        CACHE_NEGATIVE.load(Ordering::Relaxed),
        CACHE_ABSENT.load(Ordering::Relaxed),
        COMPILE_ATTEMPT.load(Ordering::Relaxed),
        COMPILE_SUCCESS.load(Ordering::Relaxed),
        COMPILE_REFUSED.load(Ordering::Relaxed),
        INVOKE_ENTER.load(Ordering::Relaxed),
        ADMISSION_REFUSED.load(Ordering::Relaxed),
        DOMAIN_REFUSED.load(Ordering::Relaxed),
        DEOPT_REFUSED.load(Ordering::Relaxed),
        EXECUTION_DISABLED.load(Ordering::Relaxed),
        GENERATED_DISPATCH.load(Ordering::Relaxed),
        GENERATED_NO_RESULT.load(Ordering::Relaxed),
        GENERATED_RESULT.load(Ordering::Relaxed),
    );
}

#[derive(Default)]
struct SharedEntryExecutionShapeCensusRow {
    invoke_enter: u64,
    admission_refused: u64,
    domain_refused: u64,
    deopt_refused: u64,
    generated_dispatch: u64,
    generated_no_result: u64,
    generated_result: u64,
}

pub(super) fn record_lejit_shared_entry_execution_shape_census(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    params: u16,
    argc: usize,
    phase: &'static str,
) {
    if !lejit_shared_entry_execution_census_enabled() {
        return;
    }
    let recipe_fingerprint =
        rusty_js_bytecode::constants::FunctionConstantMetadata::from_proto(proto)
            .recipe_fingerprint;
    let key = format!(
        "name={} source_url={} recipe_fingerprint={recipe_fingerprint:016x} params={} argc={} bytecode_len={} bytecode_fp={} effect_surface={} upvalues={} locals={} async={} generator={}",
        proto.display_name,
        proto.source_url,
        params,
        argc,
        proto.bytecode.len(),
        format!("{:016x}", stable_bytecode_fingerprint(&proto.bytecode)),
        generic_callee_effect_surface(&proto.bytecode),
        proto.upvalues.len(),
        proto.locals.len(),
        proto.is_async,
        proto.is_generator,
    );
    thread_local! {
        static CENSUS: RefCell<HashMap<String, SharedEntryExecutionShapeCensusRow>> = RefCell::new(HashMap::new());
    }
    static EMITTED: AtomicU64 = AtomicU64::new(0);
    const MAX_ROWS: u64 = 256;
    CENSUS.with(|census| {
        let mut census = census.borrow_mut();
        let row = census.entry(key.clone()).or_default();
        let row_count = {
            let counter = match phase {
            "invoke-enter" => &mut row.invoke_enter,
            "admission-refused" => &mut row.admission_refused,
            "domain-refused" => &mut row.domain_refused,
            "deopt-refused" => &mut row.deopt_refused,
            "generated-dispatch" => &mut row.generated_dispatch,
            "generated-no-result" => &mut row.generated_no_result,
            "generated-result" => &mut row.generated_result,
            _ => return,
            };
            *counter += 1;
            *counter
        };
        if (row_count <= 8 || row_count.is_power_of_two())
            && EMITTED.fetch_add(1, Ordering::Relaxed) < MAX_ROWS
        {
            eprintln!(
                "[lejit-shared-entry-execution-shape-census] phase={} row={} invoke_enter={} admission_refused={} domain_refused={} deopt_refused={} generated_dispatch={} generated_no_result={} generated_result={} {}",
                phase, row_count, row.invoke_enter, row.admission_refused,
                row.domain_refused, row.deopt_refused, row.generated_dispatch,
                row.generated_no_result, row.generated_result, key,
            );
        }
    });
}

pub(super) fn record_lejit_generic_osr_dispatch_census(phase: &'static str) {
    if !lejit_generic_osr_dispatch_census_enabled() {
        return;
    }

    static DISPATCH: AtomicU64 = AtomicU64::new(0);
    static COLD: AtomicU64 = AtomicU64::new(0);
    static HOT: AtomicU64 = AtomicU64::new(0);
    static GATE_ADMITTED: AtomicU64 = AtomicU64::new(0);
    static GATE_BLOCKED: AtomicU64 = AtomicU64::new(0);
    static CLOSED_FORM_FIRED: AtomicU64 = AtomicU64::new(0);
    static COMPILE_ATTEMPT: AtomicU64 = AtomicU64::new(0);
    static CACHE_COMPILED: AtomicU64 = AtomicU64::new(0);
    static CACHE_NEGATIVE: AtomicU64 = AtomicU64::new(0);
    static INVOKE_FIRED: AtomicU64 = AtomicU64::new(0);
    static INVOKE_MISS: AtomicU64 = AtomicU64::new(0);

    let counter = match phase {
        "dispatch" => &DISPATCH,
        "cold" => &COLD,
        "hot" => &HOT,
        "gate-admitted" => &GATE_ADMITTED,
        "gate-blocked" => &GATE_BLOCKED,
        "closed-form-fired" => &CLOSED_FORM_FIRED,
        "compile-attempt" => &COMPILE_ATTEMPT,
        "cache-compiled" => &CACHE_COMPILED,
        "cache-negative" => &CACHE_NEGATIVE,
        "invoke-fired" => &INVOKE_FIRED,
        "invoke-miss" => &INVOKE_MISS,
        _ => return,
    };
    let row = counter.fetch_add(1, Ordering::Relaxed) + 1;
    if row > 16 && !row.is_power_of_two() && row % 4096 != 0 {
        return;
    }
    eprintln!(
        "[lejit-generic-osr-dispatch-census] phase={phase} row={row} dispatch={} cold={} hot={} gate_admitted={} gate_blocked={} closed_form_fired={} compile_attempt={} cache_compiled={} cache_negative={} invoke_fired={} invoke_miss={}",
        DISPATCH.load(Ordering::Relaxed),
        COLD.load(Ordering::Relaxed),
        HOT.load(Ordering::Relaxed),
        GATE_ADMITTED.load(Ordering::Relaxed),
        GATE_BLOCKED.load(Ordering::Relaxed),
        CLOSED_FORM_FIRED.load(Ordering::Relaxed),
        COMPILE_ATTEMPT.load(Ordering::Relaxed),
        CACHE_COMPILED.load(Ordering::Relaxed),
        CACHE_NEGATIVE.load(Ordering::Relaxed),
        INVOKE_FIRED.load(Ordering::Relaxed),
        INVOKE_MISS.load(Ordering::Relaxed),
    );
}

pub(super) fn record_osr_structural_memo_lookup(
    structural_key: String,
    object_identity_count: usize,
    outcome: &'static str,
) {
    if !runtime_env_truthy("CRUFT_OSR_STRUCTURAL_MEMO_CENSUS") {
        return;
    }
    static ROWS: OnceLock<Mutex<HashMap<(String, &'static str), u64>>> = OnceLock::new();
    static EMITTED: AtomicU64 = AtomicU64::new(0);
    let key = (structural_key, outcome);
    let count = match ROWS.get_or_init(|| Mutex::new(HashMap::new())).lock() {
        Ok(mut rows) => {
            let count = rows.entry(key.clone()).or_default();
            *count += 1;
            *count
        }
        Err(_) => return,
    };
    if (count <= 8 || count.is_power_of_two()) && EMITTED.fetch_add(1, Ordering::Relaxed) < 256 {
        eprintln!(
            "[osr-structural-memo-census] outcome={outcome} count={count} object_identities={object_identity_count} key={}",
            key.0
        );
    }
}

pub(super) fn record_lejit_generic_osr_cold_prefix_profile(
    typed_specs_ns: u128,
    direct_leafs_ns: u128,
    hot_reason_ns: u128,
    gate_trace_ns: u128,
) {
    if !lejit_generic_osr_dispatch_census_enabled() {
        return;
    }
    static ROWS: AtomicU64 = AtomicU64::new(0);
    static TYPED_SPECS_NS: AtomicU64 = AtomicU64::new(0);
    static DIRECT_LEAFS_NS: AtomicU64 = AtomicU64::new(0);
    static HOT_REASON_NS: AtomicU64 = AtomicU64::new(0);
    static GATE_TRACE_NS: AtomicU64 = AtomicU64::new(0);
    let row = ROWS.fetch_add(1, Ordering::Relaxed) + 1;
    TYPED_SPECS_NS.fetch_add(
        typed_specs_ns.min(u64::MAX as u128) as u64,
        Ordering::Relaxed,
    );
    DIRECT_LEAFS_NS.fetch_add(
        direct_leafs_ns.min(u64::MAX as u128) as u64,
        Ordering::Relaxed,
    );
    HOT_REASON_NS.fetch_add(
        hot_reason_ns.min(u64::MAX as u128) as u64,
        Ordering::Relaxed,
    );
    GATE_TRACE_NS.fetch_add(
        gate_trace_ns.min(u64::MAX as u128) as u64,
        Ordering::Relaxed,
    );
    if row > 16 && !row.is_power_of_two() && row % 4096 != 0 {
        return;
    }
    eprintln!(
        "[lejit-generic-osr-cold-prefix-profile] row={row} typed_specs_ns={} direct_leafs_ns={} hot_reason_ns={} gate_trace_ns={}",
        TYPED_SPECS_NS.load(Ordering::Relaxed),
        DIRECT_LEAFS_NS.load(Ordering::Relaxed),
        HOT_REASON_NS.load(Ordering::Relaxed),
        GATE_TRACE_NS.load(Ordering::Relaxed),
    );
}

pub(super) fn record_lejit_generic_osr_hot_reason_profile(
    bytecode_hash_ns: u128,
    classifier_ns: u128,
) {
    if !lejit_generic_osr_dispatch_census_enabled() {
        return;
    }
    static ROWS: AtomicU64 = AtomicU64::new(0);
    static BYTECODE_HASH_NS: AtomicU64 = AtomicU64::new(0);
    static CLASSIFIER_NS: AtomicU64 = AtomicU64::new(0);
    let row = ROWS.fetch_add(1, Ordering::Relaxed) + 1;
    BYTECODE_HASH_NS.fetch_add(
        bytecode_hash_ns.min(u64::MAX as u128) as u64,
        Ordering::Relaxed,
    );
    CLASSIFIER_NS.fetch_add(
        classifier_ns.min(u64::MAX as u128) as u64,
        Ordering::Relaxed,
    );
    if row > 16 && !row.is_power_of_two() && row % 4096 != 0 {
        return;
    }
    eprintln!(
        "[lejit-generic-osr-hot-reason-profile] row={row} bytecode_hash_ns={} classifier_ns={}",
        BYTECODE_HASH_NS.load(Ordering::Relaxed),
        CLASSIFIER_NS.load(Ordering::Relaxed),
    );
}

pub(super) fn record_script_var_global_bind_fast_path_trace(
    name: &str,
    argc: usize,
    has_initializer: bool,
    deletable: bool,
    update: Option<&'static str>,
) {
    if !lejit_script_var_global_bind_fast_path_trace_enabled() {
        return;
    }
    static HITS: AtomicU64 = AtomicU64::new(0);
    let hits = HITS.fetch_add(1, Ordering::Relaxed) + 1;
    if hits > 16 && !hits.is_power_of_two() {
        return;
    }
    if let Some(update) = update {
        eprintln!(
            "[script-var-global-bind-fast-path] hits={hits} name={} argc={} has_initializer={} deletable={} update={} execute=true next=P-LEJIT-WEBTOOLING-CSS-SCRIPT-VAR-BIND-INPLACE-MIRROR-2026-09-07",
            name,
            argc,
            has_initializer,
            deletable,
            update,
        );
    } else {
        eprintln!(
            "[script-var-global-bind-fast-path] hits={hits} name={} argc={} has_initializer={} deletable={} execute=true next=P-LEJIT-WEBTOOLING-SCRIPT-VAR-BIND-HELPER-FAST-PATH-2026-09-04",
            name,
            argc,
            has_initializer,
            deletable,
        );
    }
}

pub(super) fn record_source_map_base64_vlq_string_return_fast_path_trace(
    argc: usize,
    value: f64,
    out_len: usize,
) {
    if !runtime_env_truthy("CRUFT_LEJIT_SOURCE_MAP_BASE64_VLQ_STRING_RETURN_FAST_PATH_TRACE") {
        return;
    }
    static HITS: AtomicU64 = AtomicU64::new(0);
    let hits = HITS.fetch_add(1, Ordering::Relaxed) + 1;
    if hits <= 16 || hits.is_power_of_two() {
        eprintln!(
            "[source-map-base64-vlq-string-return-fast-path] hits={hits} argc={} value={value} out_len={} execute=true next=P-LEJIT-WEBTOOLING-SOURCE-MAP-BASE64-VLQ-STRING-RETURN-LEAF-2026-09-04",
            argc,
            out_len,
        );
    }
}

pub(super) fn lejit_arity2_numeric_shell_phase_probe_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_ARITY2_NUMERIC_SHELL_PHASE_PROBE")
            .map(|value| value == "1" || value.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn record_lejit_arity2_numeric_shell_phase_probe(
    leaf: rusty_js_jit::DirectCallLeaf,
    gc_ns: u128,
    allow_ns: u128,
    object_ns: u128,
    proto_check_ns: u128,
    classify_ns: u128,
    apply_ns: u128,
    total_ns: u128,
) {
    static PHASE_PROBE_ROWS: AtomicU64 = AtomicU64::new(0);
    let row = PHASE_PROBE_ROWS.fetch_add(1, Ordering::Relaxed) + 1;
    if row <= 16 || row.is_power_of_two() {
        eprintln!(
            "[lejit-arity2-numeric-shell-phase] row={} leaf={:?} gc_ns={} allow_ns={} object_proto_ns={} proto_check_ns={} classify_ns={} apply_ns={} total_ns={} next=P-LEJIT-DIRECT-CALL-ARITY2-NUMERIC-SHELL-OVERHEAD-2026-08-29",
            row,
            leaf,
            gc_ns,
            allow_ns,
            object_ns,
            proto_check_ns,
            classify_ns,
            apply_ns,
            total_ns,
        );
    }
}

pub(super) fn lejit_numeric_storeback_phase_timing_enabled() -> bool {
    runtime_env_truthy("CRUFT_LEJIT_NUMERIC_STOREBACK_PHASE_TIMING")
}

pub(super) fn lejit_numeric_storeback_predispatch_timing_enabled() -> bool {
    runtime_env_truthy("CRUFT_LEJIT_NUMERIC_STOREBACK_PREDISPATCH_TIMING")
}

pub(super) fn record_lejit_numeric_storeback_predispatch_timing(
    name: &str,
    params: u16,
    argc: usize,
    frontdoor_ns: u128,
    closure_metadata_ns: u128,
    self_recursive_classifier_ns: u128,
    stable_preload_probe_ns: u128,
    numeric_storeback_admission_ns: u128,
    numeric_storeback_payload_probe_ns: u128,
    numeric_storeback_publication_ns: u128,
    negative_policy_ns: u128,
    dynamic_this_fact_ns: u128,
    entry_state_threshold_ns: u128,
    entry_diagnostic_gate_ns: u128,
    entry_hot_admission_cache_gate_ns: u128,
    generic_entry_candidate_cache_ns: u128,
    classifier_and_cache_ns: u128,
    predispatch_ns: u128,
) {
    static PHASE_ROWS: AtomicU64 = AtomicU64::new(0);
    let row = PHASE_ROWS.fetch_add(1, Ordering::Relaxed) + 1;
    if row <= 128 || row.is_power_of_two() || row % 4096 == 0 {
        eprintln!(
            "[lejit-numeric-storeback-predispatch-timing] row={} name={} params={} argc={} frontdoor_ns={} closure_metadata_ns={} self_recursive_classifier_ns={} stable_preload_probe_ns={} numeric_storeback_admission_ns={} numeric_storeback_payload_probe_ns={} numeric_storeback_publication_ns={} negative_policy_ns={} dynamic_this_fact_ns={} entry_state_threshold_ns={} entry_diagnostic_gate_ns={} entry_hot_admission_cache_gate_ns={} generic_entry_candidate_cache_ns={} classifier_and_cache_ns={} predispatch_ns={} next=P-RUNTIME-CALL-FUNCTION-CLOSURE-STATIC-ADMISSION-CACHE-PUBLICATION-COST-2026-10-16",
            row,
            name,
            params,
            argc,
            frontdoor_ns,
            closure_metadata_ns,
            self_recursive_classifier_ns,
            stable_preload_probe_ns,
            numeric_storeback_admission_ns,
            numeric_storeback_payload_probe_ns,
            numeric_storeback_publication_ns,
            negative_policy_ns,
            dynamic_this_fact_ns,
            entry_state_threshold_ns,
            entry_diagnostic_gate_ns,
            entry_hot_admission_cache_gate_ns,
            generic_entry_candidate_cache_ns,
            classifier_and_cache_ns,
            predispatch_ns,
        );
    }
}

pub(super) fn record_lejit_numeric_storeback_phase_timing(
    name: &str,
    params: u16,
    arm: &str,
    payload_len: usize,
    storeback_len: usize,
    payload_collect_ns: u128,
    tls_setup_ns: u128,
    generated_call_ns: u128,
    tls_cleanup_ns: u128,
    take_deopt_ns: u128,
    commit_ns: u128,
    total_ns: u128,
) {
    static PHASE_ROWS: AtomicU64 = AtomicU64::new(0);
    let row = PHASE_ROWS.fetch_add(1, Ordering::Relaxed) + 1;
    if row <= 128 || row.is_power_of_two() || row % 4096 == 0 {
        eprintln!(
            "[lejit-numeric-storeback-phase-timing] row={} name={} params={} arm={} payload_len={} storeback_len={} payload_collect_ns={} tls_setup_ns={} generated_call_ns={} tls_cleanup_ns={} take_deopt_ns={} commit_ns={} total_ns={} next=P-LEJIT-ACORN-MICRO-RECURSIVE-DESCENT-NUMERIC-STOREBACK-EARLY-CACHE-HIT-2026-09-16",
            row,
            name,
            params,
            arm,
            payload_len,
            storeback_len,
            payload_collect_ns,
            tls_setup_ns,
            generated_call_ns,
            tls_cleanup_ns,
            take_deopt_ns,
            commit_ns,
            total_ns,
        );
    }
}

pub(super) fn trace_fasta_call_boundary(
    phase: &str,
    name: &str,
    params: u16,
    argc: usize,
    bytecode_len: usize,
    jit_disabled: bool,
) {
    eprintln!(
        "[fasta-call-boundary] phase={} name={} params={} argc={} bytecode_len={} jit_disabled={}",
        phase, name, params, argc, bytecode_len, jit_disabled,
    );
}

pub(super) fn trace_fasta_checksum_stream_direct_shell_callee_miss(
    name: &str,
    params: u16,
    argc: usize,
    bytecode_len: usize,
    source: &str,
) {
    eprintln!(
        "[fasta-checksum-stream-direct-shell] callee-miss name={} params={} argc={} bytecode_len={} source={}",
        name,
        params,
        argc,
        bytecode_len,
        source,
    );
}

pub(super) fn trace_fasta_checksum_stream_direct_shell_success(iterations: u32, h: u32) {
    eprintln!(
        "[fasta-checksum-stream-direct-shell] success iterations={} h={}",
        iterations, h
    );
}

pub(super) fn trace_fasta_alu_checksum_code_unit_oob(
    index: usize,
    alu_len: usize,
    alu2_len: usize,
) {
    eprintln!(
        "[fasta-alu-checksum-stream-direct-shell] miss reason=code-unit-oob index={} alu_len={} alu2_len={}",
        index,
        alu_len,
        alu2_len,
    );
}

pub(super) fn trace_fasta_alu_checksum_success(iterations: u32, h: u32, alu_len: usize) {
    eprintln!(
        "[fasta-alu-checksum-stream-direct-shell] success iterations={} h={} alu_len={}",
        iterations, h, alu_len
    );
}

pub(super) fn trace_fasta_alu_payload_gen_non_object(kind: &str) {
    eprintln!(
        "[fasta-alu-checksum-stream-direct-shell] miss reason=gen-non-object kind={}",
        kind
    );
}

pub(super) fn trace_fasta_alu_payload_gen_non_closure(object: impl std::fmt::Debug) {
    eprintln!(
        "[fasta-alu-checksum-stream-direct-shell] miss reason=gen-non-closure object={:?}",
        object
    );
}

pub(super) fn trace_fasta_alu_payload_metadata_shape(
    name: &str,
    length: u16,
    is_async: bool,
    is_generator: bool,
    is_method: bool,
    jit_disabled: bool,
) {
    eprintln!(
        "[fasta-alu-checksum-stream-direct-shell] miss reason=metadata-shape name={} length={} async={} generator={} method={} jit_disabled={}",
        name,
        length,
        is_async,
        is_generator,
        is_method,
        jit_disabled,
    );
}

pub(super) fn trace_fasta_alu_payload_no_index_cell(captured_count: usize) {
    eprintln!(
        "[fasta-alu-checksum-stream-direct-shell] miss reason=no-index-cell captured_count={}",
        captured_count
    );
}

pub(super) fn trace_fasta_alu_payload_string_slot_count(count: usize, number_slot: Option<usize>) {
    eprintln!(
        "[fasta-alu-checksum-stream-direct-shell] miss reason=string-slot-count count={} number_slot={:?}",
        count,
        number_slot,
    );
}

pub(super) fn trace_fasta_alu_payload_string_length_contract(string_slots: &[usize]) {
    eprintln!(
        "[fasta-alu-checksum-stream-direct-shell] miss reason=string-length-contract string_slots={:?}",
        string_slots
    );
}

pub(super) fn trace_fasta_alu_payload_selected(
    idx_slot: usize,
    alu2_slot: usize,
    alu_slot: usize,
    alu2_len: usize,
    alu_len: usize,
    captured_count: usize,
) {
    eprintln!(
        "[fasta-alu-checksum-stream-direct-shell] payload-selected idx_slot={} alu2_slot={} alu_slot={} alu2_len={} alu_len={} captured_count={}",
        idx_slot,
        alu2_slot,
        alu_slot,
        alu2_len,
        alu_len,
        captured_count,
    );
}

pub(super) fn trace_fasta_random_iub_checksum_success(iterations: u32, h: u32, table_len: usize) {
    eprintln!(
        "[fasta-random-iub-checksum-stream-direct-shell] success iterations={} h={} table_len={}",
        iterations, h, table_len
    );
}

pub(super) fn trace_fasta_random_iub_rnd_payload_shape(
    name: &str,
    params: u16,
    bytecode_len: usize,
    proto_upvalues: usize,
    closure_upvalues: usize,
    jit_disabled: bool,
    source: &str,
) {
    eprintln!(
        "[fasta-random-iub-checksum-stream-direct-shell] miss reason=rnd-payload-shape name={} params={} bytecode_len={} proto_upvalues={} closure_upvalues={} jit_disabled={} source={}",
        name,
        params,
        bytecode_len,
        proto_upvalues,
        closure_upvalues,
        jit_disabled,
        source,
    );
}

pub(super) fn trace_fasta_generator_non_object(kind: &str) {
    eprintln!(
        "[fasta-checksum-stream-direct-shell] gen-miss reason=non-object kind={}",
        kind
    );
}

pub(super) fn trace_fasta_generator_non_closure(object: impl std::fmt::Debug) {
    eprintln!(
        "[fasta-checksum-stream-direct-shell] gen-miss reason=non-closure object={:?}",
        object
    );
}

pub(super) fn trace_fasta_generator_proto_shape(
    name: &str,
    params: u16,
    bytecode_len: usize,
    source: &str,
) {
    eprintln!(
        "[fasta-checksum-stream-direct-shell] gen-miss reason=proto-shape name={} params={} bytecode_len={} source={}",
        name, params, bytecode_len, source
    );
}

pub(super) fn trace_fasta_generator_candidate(
    bytecode_len: usize,
    upvalues: &str,
    has_rnd: bool,
    has_picker: bool,
    has_table: bool,
) {
    eprintln!(
        "[fasta-checksum-stream-direct-shell] gen-candidate bytecode_len={} upvalues=[{}] rnd={} picker={} table={}",
        bytecode_len, upvalues, has_rnd, has_picker, has_table
    );
}

pub(super) fn trace_fasta_generator_candidate_rnd_only(bytecode_len: usize) {
    eprintln!(
        "[fasta-checksum-stream-direct-shell] gen-candidate route=rnd-only bytecode_len={}",
        bytecode_len
    );
}

pub(super) fn record_safepoint_gc_phase_ns(
    ns: u128,
    before_requested: bool,
    before_owner: Option<usize>,
    result: Option<usize>,
    after_requested: bool,
    after_owner: Option<usize>,
) {
    if !safepoint_gc_phase_counters_enabled() {
        return;
    }
    static POLLS: AtomicU64 = AtomicU64::new(0);
    static ACTIVE_POLLS: AtomicU64 = AtomicU64::new(0);
    static RESULT_POLLS: AtomicU64 = AtomicU64::new(0);
    static START_POLLS: AtomicU64 = AtomicU64::new(0);
    static OWNER_POLLS: AtomicU64 = AtomicU64::new(0);
    static FULL_POLLS: AtomicU64 = AtomicU64::new(0);
    static TOTAL_NS: AtomicU64 = AtomicU64::new(0);
    static ACTIVE_NS: AtomicU64 = AtomicU64::new(0);
    static RESULT_NS: AtomicU64 = AtomicU64::new(0);
    let polls = POLLS.fetch_add(1, Ordering::Relaxed) + 1;
    let ns_u64 = ns as u64;
    let total_ns = TOTAL_NS.fetch_add(ns_u64, Ordering::Relaxed) + ns_u64;
    let active = before_requested || before_owner.is_some() || result.is_some();
    let active_polls = if active {
        ACTIVE_POLLS.fetch_add(1, Ordering::Relaxed) + 1
    } else {
        ACTIVE_POLLS.load(Ordering::Relaxed)
    };
    let active_ns = if active {
        ACTIVE_NS.fetch_add(ns_u64, Ordering::Relaxed) + ns_u64
    } else {
        ACTIVE_NS.load(Ordering::Relaxed)
    };
    let result_polls = if result.is_some() {
        RESULT_POLLS.fetch_add(1, Ordering::Relaxed) + 1
    } else {
        RESULT_POLLS.load(Ordering::Relaxed)
    };
    let result_ns = if result.is_some() {
        RESULT_NS.fetch_add(ns_u64, Ordering::Relaxed) + ns_u64
    } else {
        RESULT_NS.load(Ordering::Relaxed)
    };
    let start_polls = if before_requested && before_owner.is_none() && after_owner.is_some() {
        START_POLLS.fetch_add(1, Ordering::Relaxed) + 1
    } else {
        START_POLLS.load(Ordering::Relaxed)
    };
    let owner_polls = if before_owner.is_some() {
        OWNER_POLLS.fetch_add(1, Ordering::Relaxed) + 1
    } else {
        OWNER_POLLS.load(Ordering::Relaxed)
    };
    let full_polls = if before_requested
        && before_owner.is_none()
        && after_owner.is_none()
        && !after_requested
        && result.is_some()
    {
        FULL_POLLS.fetch_add(1, Ordering::Relaxed) + 1
    } else {
        FULL_POLLS.load(Ordering::Relaxed)
    };
    if polls <= 3
        || active && active_polls <= 3
        || polls % 10_000 == 0
        || active && active_polls % 64 == 0
    {
        eprintln!(
            "[safepoint-gc-phase] polls={} active_polls={} result_polls={} start_polls={} owner_polls={} full_polls={} avg_poll_ns={} avg_active_ns={} avg_result_ns={} last_ns={} before_requested={} before_owner={:?} result={:?} after_requested={} after_owner={:?}",
            polls,
            active_polls,
            result_polls,
            start_polls,
            owner_polls,
            full_polls,
            total_ns / polls,
            if active_polls == 0 {
                0
            } else {
                active_ns / active_polls
            },
            if result_polls == 0 {
                0
            } else {
                result_ns / result_polls
            },
            ns_u64,
            before_requested,
            before_owner,
            result,
            after_requested,
            after_owner
        );
    }
}

pub(super) fn trace_private_captured_leaf_miss(upvalue_slot: usize, reason: &str) {
    if osr_trace_direct_call_miss_allowed() {
        eprintln!(
            "[osr-trace] direct-call private captured numeric leaf miss upvalue_slot={upvalue_slot} reason={reason}"
        );
    }
}

pub(super) fn trace_binary_trees_producer_consumer_fusion(site_pc: usize, depth: i32, result: f64) {
    if !lejit_binary_trees_producer_consumer_fusion_trace_enabled() {
        return;
    }
    static SITE_142_COUNT: AtomicUsize = AtomicUsize::new(0);
    static SITE_267_COUNT: AtomicUsize = AtomicUsize::new(0);
    let count = match site_pc {
        142 => SITE_142_COUNT.fetch_add(1, Ordering::Relaxed) + 1,
        267 => SITE_267_COUNT.fetch_add(1, Ordering::Relaxed) + 1,
        _ => 1,
    };
    if count > 8 && count.count_ones() != 1 {
        return;
    }
    eprintln!(
        "[binary-trees-producer-consumer-fusion] site_pc={site_pc} count={count} depth={depth} result={result:.0} outcome=fused"
    );
}

pub(super) fn trace_binary_trees_longlived_virtual_lifetime(
    site_pc: usize,
    depth: i32,
    outcome: &str,
) {
    if !lejit_binary_trees_longlived_virtual_lifetime_trace_enabled() {
        return;
    }
    eprintln!(
        "[binary-trees-longlived-virtual-lifetime] site_pc={site_pc} depth={depth} outcome={outcome}"
    );
}

pub(super) fn osr_trace_direct_call_miss_allowed() -> bool {
    if !osr_trace_enabled() {
        return false;
    }
    static LIMIT: std::sync::OnceLock<Option<usize>> = std::sync::OnceLock::new();
    let limit = LIMIT.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_TRACE_DIRECT_CALL_MISS_LIMIT")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
    });
    let Some(limit) = *limit else {
        return true;
    };
    static COUNT: AtomicUsize = AtomicUsize::new(0);
    COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < limit
}

pub(super) fn binary_trees_self_recursive_object_entry_contract_should_emit(name: &str) -> bool {
    static EMITTED: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
    let bit = match name {
        "makeTree" => 0b01,
        "check" => 0b10,
        _ => return false,
    };
    loop {
        let current = EMITTED.load(std::sync::atomic::Ordering::Relaxed);
        if current & bit != 0 {
            return false;
        }
        if EMITTED
            .compare_exchange(
                current,
                current | bit,
                std::sync::atomic::Ordering::Relaxed,
                std::sync::atomic::Ordering::Relaxed,
            )
            .is_ok()
        {
            return true;
        }
    }
}

pub(super) fn rct_deopt_trace(site: &str) {
    if cruft_env_var("CRUFT_RCT_DEOPT_TRACE")
        .map(|v| v == "1")
        .unwrap_or(false)
    {
        eprintln!("[rct-deopt] {site}");
    }
}

pub(super) fn direct_numeric_trace_with_reason(
    path: &str,
    callee_payload: i64,
    outcome: &str,
    reason: Option<&str>,
) {
    if !cruft_env_var("CRUFT_LEJIT_DIRECT_NUMERIC_TRACE")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    {
        return;
    }
    DIRECT_CALL1_NUMERIC_TRACE_COUNT.with(|count| {
        let next = count.get() + 1;
        count.set(next);
        if next <= 32 || next.is_power_of_two() {
            match reason {
                Some(reason) => eprintln!(
                    "[direct-numeric-trace] call1 count={next} path={path} callee={callee_payload} outcome={outcome} reason={reason}"
                ),
                None => eprintln!(
                    "[direct-numeric-trace] call1 count={next} path={path} callee={callee_payload} outcome={outcome}"
                ),
            }
        }
    });
}

pub(super) fn direct_numeric_trace(path: &str, callee_payload: i64, outcome: &str) {
    direct_numeric_trace_with_reason(path, callee_payload, outcome, None);
}

pub(super) fn direct_numeric_timing_trace(
    path: &str,
    callee_payload: i64,
    outcome: &str,
    total_ns: u128,
    call_ns: u128,
) {
    if !direct_numeric_timing_enabled() {
        return;
    }
    DIRECT_CALL1_NUMERIC_TIMING_COUNT.with(|count| {
        let next = count.get() + 1;
        count.set(next);
        if next <= 32 || next.is_power_of_two() {
            eprintln!(
                "[direct-numeric-timing] call1 count={next} path={path} callee={callee_payload} outcome={outcome} total_ns={total_ns} call_ns={call_ns}"
            );
        }
    });
}

pub(super) fn direct_numeric_envelope_timing_trace(
    path: &str,
    callee_payload: i64,
    outcome: &str,
    entry_ns: u128,
    arg_ns: u128,
    call_ns: u128,
    restore_ns: u128,
    exit_ns: u128,
) {
    if !direct_numeric_timing_enabled() {
        return;
    }
    DIRECT_CALL1_NUMERIC_TIMING_COUNT.with(|count| {
        let next = count.get() + 1;
        count.set(next);
        if next <= 32 || next.is_power_of_two() {
            eprintln!(
                "[direct-numeric-envelope] call1 count={next} path={path} callee={callee_payload} outcome={outcome} entry_ns={entry_ns} arg_ns={arg_ns} call_ns={call_ns} restore_ns={restore_ns} exit_ns={exit_ns}"
            );
        }
    });
}

pub(super) fn trace_direct0_objret(callee_payload: i64, result: &Result<Value, RuntimeError>) {
    if !direct_obj_trace_enabled() {
        return;
    }
    DIRECT_CALL0_OBJRET_TRACE_COUNT.with(|count| {
        let next = count.get() + 1;
        count.set(next);
        let outcome = match result {
            Ok(Value::Object(_)) => "object",
            Ok(_) => "non-object",
            Err(_) => "err",
        };
        eprintln!(
            "[direct-obj-trace] call0_objret count={next} callee={callee_payload} outcome={outcome}"
        );
    });
}

pub(super) fn trace_direct1_obj(
    callee_payload: i64,
    arg0_payload: i64,
    result: &Result<Value, RuntimeError>,
) {
    if !direct_obj_trace_enabled() {
        return;
    }
    DIRECT_CALL1_OBJ_TRACE_COUNT.with(|count| {
        let next = count.get() + 1;
        count.set(next);
        let outcome = match result {
            Ok(Value::Number(_)) => "number",
            Ok(_) => "non-number",
            Err(_) => "err",
        };
        eprintln!(
            "[direct-obj-trace] call1_obj count={next} callee={callee_payload} arg0={arg0_payload} outcome={outcome}"
        );
    });
}

pub(super) fn trace_direct1_obj_fast(
    callee_payload: i64,
    arg0_payload: i64,
    path: &str,
    outcome: &str,
) {
    if !direct_obj_trace_enabled() {
        return;
    }
    eprintln!(
        "[direct-obj-trace] call1_obj_fast path={path} callee={callee_payload} arg0={arg0_payload} outcome={outcome}"
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) fn record_lejit_call_dispatch_timing(
    name: &str,
    argc: usize,
    iterations: u64,
    roots_ns: u128,
    fast_probes_ns: u128,
    inner_ns: u128,
    total_ns: u128,
    ok: bool,
) {
    if !(lejit_call_dispatch_timing_enabled() || lejit_compartment_call_dispatch_timing_enabled()) {
        return;
    }
    LEJIT_CALL_DISPATCH_TIMING.with(|timing| {
        let mut timing = timing.borrow_mut();
        timing.calls += 1;
        if ok {
            timing.ok += 1;
        } else {
            timing.err += 1;
        }
        timing.iterations += iterations;
        timing.roots_ns += roots_ns;
        timing.fast_probes_ns += fast_probes_ns;
        timing.inner_ns += inner_ns;
        timing.total_ns += total_ns;
        if timing.calls <= 8 || timing.calls.is_power_of_two() {
            let calls = u128::from(timing.calls);
            eprintln!(
                "[lejit-call-dispatch-timing] name={} argc={} calls={} ok={} err={} last_iterations={} last_roots_ns={} last_fast_probes_ns={} last_inner_ns={} last_total_ns={} avg_iterations={} avg_roots_ns={} avg_fast_probes_ns={} avg_inner_ns={} avg_total_ns={}",
                name,
                argc,
                timing.calls,
                timing.ok,
                timing.err,
                iterations,
                roots_ns,
                fast_probes_ns,
                inner_ns,
                total_ns,
                timing.iterations / timing.calls,
                timing.roots_ns / calls,
                timing.fast_probes_ns / calls,
                timing.inner_ns / calls,
                timing.total_ns / calls
            );
        }
    });
}

#[allow(clippy::too_many_arguments)]
pub(super) fn record_lejit_call_inner_dispatch_timing(
    name: &str,
    argc: usize,
    classify_ns: u128,
    native_ns: u128,
    closure_setup_ns: u128,
    closure_body_ns: u128,
    total_ns: u128,
    ok: bool,
) {
    if !lejit_call_inner_dispatch_timing_enabled()
        && !lejit_compartment_call_dispatch_timing_enabled()
        && !runtime_env_truthy("CRUFT_LEJIT_CALL_INNER_SPARSE_TIMING")
    {
        return;
    }
    LEJIT_CALL_INNER_DISPATCH_TIMING.with(|timing| {
        let mut timing = timing.borrow_mut();
        timing.calls += 1;
        if ok {
            timing.ok += 1;
        } else {
            timing.err += 1;
        }
        timing.classify_ns += classify_ns;
        timing.native_ns += native_ns;
        timing.closure_setup_ns += closure_setup_ns;
        timing.closure_body_ns += closure_body_ns;
        timing.total_ns += total_ns;
        if timing.calls <= 8 || timing.calls.is_power_of_two() {
            let calls = u128::from(timing.calls);
            eprintln!(
                "[lejit-call-inner-dispatch-timing] name={} argc={} calls={} ok={} err={} last_classify_ns={} last_native_ns={} last_closure_setup_ns={} last_closure_body_ns={} last_total_ns={} avg_classify_ns={} avg_native_ns={} avg_closure_setup_ns={} avg_closure_body_ns={} avg_total_ns={}",
                name,
                argc,
                timing.calls,
                timing.ok,
                timing.err,
                classify_ns,
                native_ns,
                closure_setup_ns,
                closure_body_ns,
                total_ns,
                timing.classify_ns / calls,
                timing.native_ns / calls,
                timing.closure_setup_ns / calls,
                timing.closure_body_ns / calls,
                timing.total_ns / calls
            );
        }
    });
}

#[allow(clippy::too_many_arguments)]
pub(super) fn record_interp_call_profile(
    name: &str,
    argc: usize,
    iterations: u64,
    roots_ns: u128,
    inner_ns: u128,
    self_ns: u128,
    total_ns: u128,
    ok: bool,
) {
    if !interp_call_profile_enabled() {
        return;
    }
    let key = format!("{name}/{argc}");
    INTERP_CALL_PROFILE.with(|profile| {
        let mut profile = profile.borrow_mut();
        let row = profile.entry(key).or_default();
        row.calls += 1;
        if ok {
            row.ok += 1;
        } else {
            row.err += 1;
        }
        row.iterations += iterations;
        row.roots_ns += roots_ns;
        row.inner_ns += inner_ns;
        row.self_ns += self_ns;
        row.total_ns += total_ns;
    });
}

pub fn interp_call_profile_summary(limit: usize) -> Vec<(String, u64, u64, u64, u64, u64, u64)> {
    INTERP_CALL_PROFILE.with(|profile| {
        let mut rows: Vec<(String, u64, u64, u64, u64, u64, u64)> = profile
            .borrow()
            .iter()
            .map(|(name, row)| {
                (
                    name.clone(),
                    row.calls,
                    row.iterations,
                    row.roots_ns as u64,
                    row.inner_ns as u64,
                    row.self_ns as u64,
                    row.total_ns as u64,
                )
            })
            .collect();
        rows.sort_by(|a, b| {
            b.5.cmp(&a.5)
                .then_with(|| b.6.cmp(&a.6))
                .then_with(|| b.1.cmp(&a.1))
        });
        rows.truncate(limit);
        rows
    })
}

pub fn clear_lejit_call_frame_boundary_witness_profiles() {
    LEJIT_CALL_DISPATCH_TIMING.with(|timing| *timing.borrow_mut() = LejitCallDispatchTiming::new());
    LEJIT_CALL_INNER_DISPATCH_TIMING
        .with(|timing| *timing.borrow_mut() = LejitCallInnerDispatchTiming::new());
    LEJIT_CLOSURE_CALL_FRAME_TIMING
        .with(|timing| *timing.borrow_mut() = LejitClosureCallFrameTiming::new());
    LEJIT_NATIVE_CALL_BOUNDARY_TIMING
        .with(|timing| *timing.borrow_mut() = LejitNativeCallBoundaryTiming::new());
    LEJIT_NATIVE_CALL_BOUNDARY_TIMING_BY_CALLEE.with(|timing| timing.borrow_mut().clear());
    INTERP_CALL_PROFILE.with(|profile| profile.borrow_mut().clear());
    clear_interp_call_profile_child_stack();
}

pub fn lejit_call_dispatch_timing_summary() -> (u64, u64, u64, u64, u64, u64, u64, u64) {
    LEJIT_CALL_DISPATCH_TIMING.with(|timing| {
        let timing = *timing.borrow();
        (
            timing.calls,
            timing.ok,
            timing.err,
            timing.iterations,
            timing.roots_ns as u64,
            timing.fast_probes_ns as u64,
            timing.inner_ns as u64,
            timing.total_ns as u64,
        )
    })
}

pub fn lejit_call_inner_dispatch_timing_summary() -> (u64, u64, u64, u64, u64, u64, u64, u64) {
    LEJIT_CALL_INNER_DISPATCH_TIMING.with(|timing| {
        let timing = *timing.borrow();
        (
            timing.calls,
            timing.ok,
            timing.err,
            timing.classify_ns as u64,
            timing.native_ns as u64,
            timing.closure_setup_ns as u64,
            timing.closure_body_ns as u64,
            timing.total_ns as u64,
        )
    })
}

pub fn lejit_closure_call_frame_timing_summary() -> (u64, u64, u64, u64, u64, u64) {
    LEJIT_CLOSURE_CALL_FRAME_TIMING.with(|timing| {
        let timing = *timing.borrow();
        (
            timing.calls,
            timing.ok,
            timing.err,
            timing.frame_setup_ns as u64,
            timing.body_ns as u64,
            timing.total_ns as u64,
        )
    })
}

pub fn lejit_native_call_boundary_timing_summary() -> (u64, u64, u64, u64, u64, u64, u64) {
    LEJIT_NATIVE_CALL_BOUNDARY_TIMING.with(|timing| {
        let timing = *timing.borrow();
        (
            timing.calls,
            timing.ok,
            timing.err,
            timing.setup_ns as u64,
            timing.call_ns as u64,
            timing.restore_ns as u64,
            timing.total_ns as u64,
        )
    })
}

#[allow(clippy::too_many_arguments)]
pub(super) fn record_lejit_direct_call_boundary_profile(
    name: &str,
    argc: usize,
    kind: &'static str,
    domain: &'static str,
    effect: &'static str,
    classify_ns: u128,
    arg_payload_ns: u128,
    frame_materialize_ns: u128,
    body_ns: u128,
    return_transport_ns: u128,
    storeback_ns: u128,
    deopt_handoff_ns: u128,
    total_ns: u128,
    ok: bool,
    deopt: bool,
) {
    if !lejit_direct_call_boundary_profiler_enabled() {
        return;
    }
    let key = format!("{name}|{argc}|{kind}|{domain}|{effect}");
    LEJIT_DIRECT_CALL_BOUNDARY_PROFILE.with(|profile| {
        let mut profile = profile.borrow_mut();
        let row = profile.entry(key).or_default();
        row.calls += 1;
        if ok {
            row.ok += 1;
        } else {
            row.err += 1;
        }
        if deopt {
            row.deopt += 1;
        }
        row.classify_ns += classify_ns;
        row.arg_payload_ns += arg_payload_ns;
        row.frame_materialize_ns += frame_materialize_ns;
        row.body_ns += body_ns;
        row.return_transport_ns += return_transport_ns;
        row.storeback_ns += storeback_ns;
        row.deopt_handoff_ns += deopt_handoff_ns;
        row.total_ns += total_ns;
        if row.calls <= 16 || row.calls.is_power_of_two() {
            let calls = u128::from(row.calls);
            eprintln!(
                "[lejit-direct-call-boundary] name={} argc={} kind={} domain={} effect={} calls={} ok={} err={} deopt={} avg_classify_ns={} avg_arg_payload_ns={} avg_frame_materialize_ns={} avg_body_ns={} avg_return_transport_ns={} avg_storeback_ns={} avg_deopt_handoff_ns={} avg_total_ns={}",
                name,
                argc,
                kind,
                domain,
                effect,
                row.calls,
                row.ok,
                row.err,
                row.deopt,
                row.classify_ns / calls,
                row.arg_payload_ns / calls,
                row.frame_materialize_ns / calls,
                row.body_ns / calls,
                row.return_transport_ns / calls,
                row.storeback_ns / calls,
                row.deopt_handoff_ns / calls,
                row.total_ns / calls
            );
        }
    });
}

#[allow(clippy::too_many_arguments)]
pub(super) fn record_lejit_closure_call_frame_timing(
    name: &str,
    argc: usize,
    params: u16,
    bytecode_len: usize,
    recipe_fingerprint: u64,
    entry_bytecode_hash: u64,
    bytecode_hash: u64,
    source_url: &str,
    this_ns: u128,
    captured_env_ns: u128,
    locals_ns: u128,
    arguments_ns: u128,
    frame_construct_ns: u128,
    frame_aux_ns: u128,
    realm_ns: u128,
    frame_setup_ns: u128,
    body_ns: u128,
    total_ns: u128,
    ok: bool,
) {
    if !lejit_closure_call_frame_timing_enabled()
        && !lejit_compartment_call_dispatch_timing_enabled()
    {
        return;
    }
    LEJIT_CLOSURE_CALL_FRAME_TIMING.with(|timing| {
        let mut timing = timing.borrow_mut();
        timing.calls += 1;
        if ok {
            timing.ok += 1;
        } else {
            timing.err += 1;
        }
        timing.this_ns += this_ns;
        timing.captured_env_ns += captured_env_ns;
        timing.locals_ns += locals_ns;
        timing.arguments_ns += arguments_ns;
        timing.frame_construct_ns += frame_construct_ns;
        timing.frame_aux_ns += frame_aux_ns;
        timing.realm_ns += realm_ns;
        timing.frame_setup_ns += frame_setup_ns;
        timing.body_ns += body_ns;
        timing.total_ns += total_ns;
        if timing.calls <= 8 || timing.calls.is_power_of_two() {
            let calls = u128::from(timing.calls);
            eprintln!(
                "[lejit-closure-call-frame-timing] name={} argc={} params={} calls={} ok={} err={} last_this_ns={} last_captured_env_ns={} last_locals_ns={} last_arguments_ns={} last_frame_construct_ns={} last_frame_aux_ns={} last_realm_ns={} last_frame_setup_ns={} last_body_ns={} last_total_ns={} avg_this_ns={} avg_captured_env_ns={} avg_locals_ns={} avg_arguments_ns={} avg_frame_construct_ns={} avg_frame_aux_ns={} avg_realm_ns={} avg_frame_setup_ns={} avg_body_ns={} avg_total_ns={}",
                name,
                argc,
                params,
                timing.calls,
                timing.ok,
                timing.err,
                this_ns,
                captured_env_ns,
                locals_ns,
                arguments_ns,
                frame_construct_ns,
                frame_aux_ns,
                realm_ns,
                frame_setup_ns,
                body_ns,
                total_ns,
                timing.this_ns / calls,
                timing.captured_env_ns / calls,
                timing.locals_ns / calls,
                timing.arguments_ns / calls,
                timing.frame_construct_ns / calls,
                timing.frame_aux_ns / calls,
                timing.realm_ns / calls,
                timing.frame_setup_ns / calls,
                timing.body_ns / calls,
                timing.total_ns / calls
            );
        }
    });
    let source = interp_call_profile_source_suffix(source_url);
    let key = format!("{name}/{argc}/params={params}/bc={bytecode_len}/src={source}");
    LEJIT_CLOSURE_CALL_FRAME_TIMING_BY_SHAPE.with(|timing| {
        let mut timing = timing.borrow_mut();
        let row = timing.entry(key).or_insert_with(LejitClosureCallFrameTiming::new);
        row.calls += 1;
        if ok {
            row.ok += 1;
        } else {
            row.err += 1;
        }
        row.this_ns += this_ns;
        row.captured_env_ns += captured_env_ns;
        row.locals_ns += locals_ns;
        row.arguments_ns += arguments_ns;
        row.frame_construct_ns += frame_construct_ns;
        row.frame_aux_ns += frame_aux_ns;
        row.realm_ns += realm_ns;
        row.frame_setup_ns += frame_setup_ns;
        row.body_ns += body_ns;
        row.total_ns += total_ns;
        if row.calls <= 8 || row.calls.is_power_of_two() {
            let calls = u128::from(row.calls);
            eprintln!(
                "[lejit-closure-call-frame-by-shape] name={} argc={} params={} bytecode_len={} recipe_fingerprint={recipe_fingerprint:016x} entry_bytecode_hash={entry_bytecode_hash:016x} bytecode_hash={bytecode_hash:016x} source={} calls={} ok={} err={} last_this_ns={} last_captured_env_ns={} last_locals_ns={} last_arguments_ns={} last_frame_construct_ns={} last_frame_aux_ns={} last_realm_ns={} last_frame_setup_ns={} last_body_ns={} last_total_ns={} avg_this_ns={} avg_captured_env_ns={} avg_locals_ns={} avg_arguments_ns={} avg_frame_construct_ns={} avg_frame_aux_ns={} avg_realm_ns={} avg_frame_setup_ns={} avg_body_ns={} avg_total_ns={}",
                name,
                argc,
                params,
                bytecode_len,
                source,
                row.calls,
                row.ok,
                row.err,
                this_ns,
                captured_env_ns,
                locals_ns,
                arguments_ns,
                frame_construct_ns,
                frame_aux_ns,
                realm_ns,
                frame_setup_ns,
                body_ns,
                total_ns,
                row.this_ns / calls,
                row.captured_env_ns / calls,
                row.locals_ns / calls,
                row.arguments_ns / calls,
                row.frame_construct_ns / calls,
                row.frame_aux_ns / calls,
                row.realm_ns / calls,
                row.frame_setup_ns / calls,
                row.body_ns / calls,
                row.total_ns / calls
            );
        }
    });
}

#[allow(clippy::too_many_arguments)]
pub(super) fn record_lejit_native_call_boundary_timing(
    name: &str,
    argc: usize,
    setup_ns: u128,
    call_ns: u128,
    restore_ns: u128,
    total_ns: u128,
    ok: bool,
) {
    if !lejit_native_call_boundary_timing_enabled() {
        return;
    }
    LEJIT_NATIVE_CALL_BOUNDARY_TIMING.with(|timing| {
        let mut timing = timing.borrow_mut();
        timing.calls += 1;
        if ok {
            timing.ok += 1;
        } else {
            timing.err += 1;
        }
        timing.setup_ns += setup_ns;
        timing.call_ns += call_ns;
        timing.restore_ns += restore_ns;
        timing.total_ns += total_ns;
        if timing.calls <= 8 || timing.calls.is_power_of_two() {
            let calls = u128::from(timing.calls);
            eprintln!(
                "[lejit-native-call-boundary-timing] name={} argc={} calls={} ok={} err={} last_setup_ns={} last_call_ns={} last_restore_ns={} last_total_ns={} avg_setup_ns={} avg_call_ns={} avg_restore_ns={} avg_total_ns={}",
                name,
                argc,
                timing.calls,
                timing.ok,
                timing.err,
                setup_ns,
                call_ns,
                restore_ns,
                total_ns,
                timing.setup_ns / calls,
                timing.call_ns / calls,
                timing.restore_ns / calls,
                timing.total_ns / calls
            );
        }
    });
    LEJIT_NATIVE_CALL_BOUNDARY_TIMING_BY_CALLEE.with(|timing| {
        let mut timing = timing.borrow_mut();
        let row = timing
            .entry(format!("{name}/{argc}"))
            .or_insert_with(LejitNativeCallBoundaryTiming::new);
        row.calls += 1;
        if ok {
            row.ok += 1;
        } else {
            row.err += 1;
        }
        row.setup_ns += setup_ns;
        row.call_ns += call_ns;
        row.restore_ns += restore_ns;
        row.total_ns += total_ns;
        if row.calls <= 8 || row.calls.is_power_of_two() {
            let calls = u128::from(row.calls);
            eprintln!(
                "[lejit-native-call-boundary-by-callee] name={} argc={} calls={} ok={} err={} avg_setup_ns={} avg_call_ns={} avg_restore_ns={} avg_total_ns={}",
                name,
                argc,
                row.calls,
                row.ok,
                row.err,
                row.setup_ns / calls,
                row.call_ns / calls,
                row.restore_ns / calls,
                row.total_ns / calls
            );
        }
    });
}

pub(super) fn record_lejit_generated_value_profile(
    site_pc: usize,
    count: u32,
    osr_hot: bool,
    cache_state_before: &'static str,
    cache_state_after: &'static str,
    compile_attempted: bool,
    osr_fired: bool,
) {
    if !lejit_generated_value_profiler_enabled() {
        return;
    }
    LEJIT_GENERATED_VALUE_PROFILE.with(|profile| {
        let mut profile = profile.borrow_mut();
        let row = profile.entry(site_pc).or_default();
        row.backedges += 1;
        if osr_hot {
            row.hot_backedges += 1;
        }
        if compile_attempted {
            row.compile_attempts += 1;
        }
        match cache_state_before {
            "compiled" => row.cache_compiled_before += 1,
            "bailed" => row.cache_bailed_before += 1,
            _ => row.cache_missing_before += 1,
        }
        match cache_state_after {
            "compiled" => row.cache_compiled_after += 1,
            "bailed" => row.cache_bailed_after += 1,
            _ => row.cache_missing_after += 1,
        }
        if osr_fired {
            row.fires += 1;
            row.generated_region_invocations += 1;
        } else {
            row.interpreted_backedges += 1;
        }
        row.last_count = count;
        if row.backedges <= 16 || row.backedges.is_power_of_two() || osr_fired {
            eprintln!(
                "[lejit-generated-value] site={} backedges={} hot={} compile_attempts={} cache_compiled_before={} cache_missing_before={} cache_bailed_before={} cache_compiled_after={} cache_missing_after={} cache_bailed_after={} fires={} interpreted_backedges={} generated_region_invocations={} fact_consumers={} fact_fallbacks={} last_count={}",
                site_pc,
                row.backedges,
                row.hot_backedges,
                row.compile_attempts,
                row.cache_compiled_before,
                row.cache_missing_before,
                row.cache_bailed_before,
                row.cache_compiled_after,
                row.cache_missing_after,
                row.cache_bailed_after,
                row.fires,
                row.interpreted_backedges,
                row.generated_region_invocations,
                row.fact_consumers,
                row.fact_fallbacks,
                row.last_count
            );
        }
    });
}

pub(super) fn record_lejit_generated_value_fact_counter(
    site_pc: usize,
    fact_consumers: u64,
    fallbacks: u64,
) {
    if !lejit_generated_value_profiler_enabled() {
        return;
    }
    LEJIT_GENERATED_VALUE_PROFILE.with(|profile| {
        let mut profile = profile.borrow_mut();
        let row = profile.entry(site_pc).or_default();
        row.fact_consumers = row.fact_consumers.saturating_add(fact_consumers);
        row.fact_fallbacks = row.fact_fallbacks.saturating_add(fallbacks);
        let total = row.fact_consumers.saturating_add(row.fact_fallbacks);
        if total <= 16 || total.is_power_of_two() {
            eprintln!(
                "[lejit-generated-value-facts] site={} fact_consumers={} fact_fallbacks={}",
                site_pc, row.fact_consumers, row.fact_fallbacks
            );
        }
    });
}

pub(super) extern "C" fn runtime_lejit_generated_value_fact_counter(
    site_pc: i64,
    fact_consumers: i64,
    fallbacks: i64,
) {
    let Ok(site_pc) = usize::try_from(site_pc) else {
        return;
    };
    let fact_consumers = u64::try_from(fact_consumers).unwrap_or(0);
    let fallbacks = u64::try_from(fallbacks).unwrap_or(0);
    record_lejit_generated_value_fact_counter(site_pc, fact_consumers, fallbacks);
}

pub(super) fn record_lejit_generated_value_invoke_split(
    site_pc: usize,
    source_entry_pc: usize,
    source_end_pc: usize,
    frame_payload_ns: u128,
    frame_jit_call_ns: u128,
    post_call_ns: u128,
    total_ns: u128,
) {
    if !lejit_generated_value_profiler_enabled() {
        return;
    }
    LEJIT_GENERATED_VALUE_PROFILE.with(|profile| {
        let mut profile = profile.borrow_mut();
        let row = profile.entry(site_pc).or_default();
        row.invoke_splits += 1;
        row.frame_payload_ns += frame_payload_ns;
        row.frame_jit_call_ns += frame_jit_call_ns;
        row.frame_post_call_ns += post_call_ns;
        row.frame_total_ns += total_ns;
        if row.invoke_splits <= 16 || row.invoke_splits.is_power_of_two() {
            let n = u128::from(row.invoke_splits);
            eprintln!(
                "[lejit-generated-value-invoke] site={} source_entry_pc={} source_end_pc={} invokes={} avg_frame_payload_ns={} avg_frame_jit_call_ns={} avg_post_call_ns={} avg_total_ns={} last_frame_payload_ns={} last_frame_jit_call_ns={} last_post_call_ns={} last_total_ns={}",
                site_pc,
                source_entry_pc,
                source_end_pc,
                row.invoke_splits,
                row.frame_payload_ns / n,
                row.frame_jit_call_ns / n,
                row.frame_post_call_ns / n,
                row.frame_total_ns / n,
                frame_payload_ns,
                frame_jit_call_ns,
                post_call_ns,
                total_ns
            );
        }
    });
}

pub(super) fn record_lejit_generated_value_deopt_outcome(
    site_pc: usize,
    source_entry_pc: usize,
    source_end_pc: usize,
    resume_pc: Option<usize>,
) {
    if !lejit_generated_value_profiler_enabled() {
        return;
    }
    LEJIT_GENERATED_VALUE_PROFILE.with(|profile| {
        let mut profile = profile.borrow_mut();
        let row = profile.entry(site_pc).or_default();
        match resume_pc {
            Some(0) => row.deopt_bails += 1,
            Some(_) => row.deopt_resumes += 1,
            None => row.normal_completions += 1,
        }
        let total = row
            .deopt_bails
            .saturating_add(row.deopt_resumes)
            .saturating_add(row.normal_completions);
        if total <= 16 || total.is_power_of_two() {
            eprintln!(
                "[lejit-generated-value-deopt] site={} source_entry_pc={} source_end_pc={} normal_completions={} deopt_resumes={} deopt_bails={} last_resume_pc={}",
                site_pc,
                source_entry_pc,
                source_end_pc,
                row.normal_completions,
                row.deopt_resumes,
                row.deopt_bails,
                resume_pc
                    .map(|pc| pc.to_string())
                    .unwrap_or_else(|| "none".to_string())
            );
        }
    });
}

pub(super) fn record_lejit_captured_add_store_shell_outcome(outcome: &'static str) {
    if !lejit_captured_add_store_shell_counters_enabled() {
        return;
    }
    static CALLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static HITS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static SHAPE_MISSES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static SHAPE_PARAMS_UPVALUES: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static SHAPE_LOAD_ARG: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static SHAPE_ADD: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static SHAPE_NEW_TARGET_OR_ARGC: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static SHAPE_LOAD_UPVALUE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static SHAPE_STORE_OR_RETURN: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static SHAPE_OTHER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static DIRECT_TAILCALL_EXEC_HITS: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static INELIGIBLE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static OTHER_MISSES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

    let calls = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    match outcome {
        "hit" => {
            HITS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        outcome if outcome.starts_with("shape") => {
            SHAPE_MISSES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            match outcome {
                "shape:params-upvalues" => {
                    SHAPE_PARAMS_UPVALUES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
                "shape:load-arg" => {
                    SHAPE_LOAD_ARG.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
                "shape:add" => {
                    SHAPE_ADD.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
                "shape:new-target-or-argc" => {
                    SHAPE_NEW_TARGET_OR_ARGC.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
                "shape:load-upvalue" => {
                    SHAPE_LOAD_UPVALUE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
                "shape:store-upvalue-raw" | "shape:return-undef" | "shape:missing-cell" => {
                    SHAPE_STORE_OR_RETURN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
                _ => {
                    SHAPE_OTHER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
            }
        }
        "closure-ineligible" => {
            INELIGIBLE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "direct-tailcall-exec:hit" => {
            DIRECT_TAILCALL_EXEC_HITS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        _ => {
            OTHER_MISSES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    }
    if calls <= 16 || calls.is_power_of_two() {
        eprintln!(
            "[lejit-captured-add-store-shell] calls={} hits={} shape_misses={} shape_params_upvalues={} shape_load_arg={} shape_add={} shape_new_target_or_argc={} shape_load_upvalue={} shape_store_or_return={} shape_other={} direct_tailcall_exec_hits={} ineligible={} other_misses={} last={}",
            calls,
            HITS.load(std::sync::atomic::Ordering::Relaxed),
            SHAPE_MISSES.load(std::sync::atomic::Ordering::Relaxed),
            SHAPE_PARAMS_UPVALUES.load(std::sync::atomic::Ordering::Relaxed),
            SHAPE_LOAD_ARG.load(std::sync::atomic::Ordering::Relaxed),
            SHAPE_ADD.load(std::sync::atomic::Ordering::Relaxed),
            SHAPE_NEW_TARGET_OR_ARGC.load(std::sync::atomic::Ordering::Relaxed),
            SHAPE_LOAD_UPVALUE.load(std::sync::atomic::Ordering::Relaxed),
            SHAPE_STORE_OR_RETURN.load(std::sync::atomic::Ordering::Relaxed),
            SHAPE_OTHER.load(std::sync::atomic::Ordering::Relaxed),
            DIRECT_TAILCALL_EXEC_HITS.load(std::sync::atomic::Ordering::Relaxed),
            INELIGIBLE.load(std::sync::atomic::Ordering::Relaxed),
            OTHER_MISSES.load(std::sync::atomic::Ordering::Relaxed),
            outcome
        );
    }
}

pub(super) fn record_lejit_direct_tailcall_void_leaf_phase_timing(
    outcome: &'static str,
    fact_ns: u128,
    cache_ns: u128,
    invoke_ns: u128,
    total_ns: u128,
) {
    if !lejit_direct_tailcall_void_leaf_phase_timing_enabled() {
        return;
    }
    static CALLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static HITS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static FALLBACKS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static FACT_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static CACHE_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static INVOKE_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static TOTAL_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static HIT_TOTAL_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

    let calls = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    if outcome == "hit" {
        HITS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        HIT_TOTAL_NS.fetch_add(total_ns as u64, std::sync::atomic::Ordering::Relaxed);
    } else {
        FALLBACKS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    FACT_NS.fetch_add(fact_ns as u64, std::sync::atomic::Ordering::Relaxed);
    CACHE_NS.fetch_add(cache_ns as u64, std::sync::atomic::Ordering::Relaxed);
    INVOKE_NS.fetch_add(invoke_ns as u64, std::sync::atomic::Ordering::Relaxed);
    TOTAL_NS.fetch_add(total_ns as u64, std::sync::atomic::Ordering::Relaxed);

    if calls <= 16 || calls.is_power_of_two() {
        let hits = HITS.load(std::sync::atomic::Ordering::Relaxed);
        let avg = |counter: &std::sync::atomic::AtomicU64| {
            counter.load(std::sync::atomic::Ordering::Relaxed) / calls
        };
        let avg_hit_total = if hits == 0 {
            0
        } else {
            HIT_TOTAL_NS.load(std::sync::atomic::Ordering::Relaxed) / hits
        };
        eprintln!(
            "[lejit-direct-tailcall-void-leaf-phase] calls={} hits={} fallbacks={} avg_fact_ns={} avg_cache_ns={} avg_invoke_ns={} avg_total_ns={} avg_hit_total_ns={} last_outcome={} last_fact_ns={} last_cache_ns={} last_invoke_ns={} last_total_ns={}",
            calls,
            hits,
            FALLBACKS.load(std::sync::atomic::Ordering::Relaxed),
            avg(&FACT_NS),
            avg(&CACHE_NS),
            avg(&INVOKE_NS),
            avg(&TOTAL_NS),
            avg_hit_total,
            outcome,
            fact_ns,
            cache_ns,
            invoke_ns,
            total_ns
        );
    }
}

pub(super) fn record_lejit_direct_tailcall_void_leaf_admission(reason: &'static str) {
    if !lejit_direct_tailcall_void_leaf_admission_counters_enabled() {
        return;
    }
    static CALLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static WRAPPER_SHAPE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static WRAPPER_UPVALUE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static TARGET_NOT_CLOSURE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static TARGET_PARAMS_UPVALUES: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static TARGET_INELIGIBLE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static TARGET_BODY_SHAPE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static TARGET_CELL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static OTHER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

    let calls = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    match reason {
        "wrapper-shape" => {
            WRAPPER_SHAPE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "wrapper-missing-upvalue" | "target-not-object" => {
            WRAPPER_UPVALUE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "target-non-closure" => {
            TARGET_NOT_CLOSURE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "reject:params-upvalues" => {
            TARGET_PARAMS_UPVALUES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "reject:target-ineligible" => {
            TARGET_INELIGIBLE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "reject:load-upvalue"
        | "reject:load-arg"
        | "reject:add"
        | "reject:dup"
        | "reject:store-upvalue"
        | "reject:pop"
        | "reject:return"
        | "reject:body-shape" => {
            TARGET_BODY_SHAPE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "target-cell-missing" | "target-argc3-cell-missing" => {
            TARGET_CELL.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        _ => {
            OTHER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    }
    if calls <= 16 || calls.is_power_of_two() {
        eprintln!(
            "[lejit-direct-tailcall-void-leaf-admission] calls={} wrapper_shape={} wrapper_upvalue={} target_not_closure={} target_params_upvalues={} target_ineligible={} target_body_shape={} target_cell={} other={} last={}",
            calls,
            WRAPPER_SHAPE.load(std::sync::atomic::Ordering::Relaxed),
            WRAPPER_UPVALUE.load(std::sync::atomic::Ordering::Relaxed),
            TARGET_NOT_CLOSURE.load(std::sync::atomic::Ordering::Relaxed),
            TARGET_PARAMS_UPVALUES.load(std::sync::atomic::Ordering::Relaxed),
            TARGET_INELIGIBLE.load(std::sync::atomic::Ordering::Relaxed),
            TARGET_BODY_SHAPE.load(std::sync::atomic::Ordering::Relaxed),
            TARGET_CELL.load(std::sync::atomic::Ordering::Relaxed),
            OTHER.load(std::sync::atomic::Ordering::Relaxed),
            reason
        );
    }
}

pub(super) fn record_lejit_pre_root_captured_phase(
    outcome: &'static str,
    argc: usize,
    guard_ns: u128,
    shell_ns: u128,
    total_ns: u128,
) {
    if !lejit_pre_root_captured_phase_counters_enabled() {
        return;
    }
    static CALLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static HITS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static MISSES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static GC_BLOCKED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static ARG0: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static ARG1: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static ARG2: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static ARG3PLUS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static GUARD_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static SHELL_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static TOTAL_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static HIT_SHELL_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static HIT_TOTAL_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static MISS_SHELL_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static MISS_TOTAL_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static GC_TOTAL_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

    let calls = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    match outcome {
        "hit" => {
            HITS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            HIT_SHELL_NS.fetch_add(shell_ns as u64, std::sync::atomic::Ordering::Relaxed);
            HIT_TOTAL_NS.fetch_add(total_ns as u64, std::sync::atomic::Ordering::Relaxed);
        }
        "gc-blocked" => {
            GC_BLOCKED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            GC_TOTAL_NS.fetch_add(total_ns as u64, std::sync::atomic::Ordering::Relaxed);
        }
        _ => {
            MISSES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            MISS_SHELL_NS.fetch_add(shell_ns as u64, std::sync::atomic::Ordering::Relaxed);
            MISS_TOTAL_NS.fetch_add(total_ns as u64, std::sync::atomic::Ordering::Relaxed);
        }
    }
    match argc {
        0 => {
            ARG0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        1 => {
            ARG1.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        2 => {
            ARG2.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        _ => {
            ARG3PLUS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    };
    GUARD_NS.fetch_add(guard_ns as u64, std::sync::atomic::Ordering::Relaxed);
    SHELL_NS.fetch_add(shell_ns as u64, std::sync::atomic::Ordering::Relaxed);
    TOTAL_NS.fetch_add(total_ns as u64, std::sync::atomic::Ordering::Relaxed);

    if calls <= 16 || calls.is_power_of_two() {
        let avg = |counter: &std::sync::atomic::AtomicU64| {
            counter.load(std::sync::atomic::Ordering::Relaxed) / calls
        };
        let hits = HITS.load(std::sync::atomic::Ordering::Relaxed);
        let misses = MISSES.load(std::sync::atomic::Ordering::Relaxed);
        let gc_blocked = GC_BLOCKED.load(std::sync::atomic::Ordering::Relaxed);
        let avg_by = |counter: &std::sync::atomic::AtomicU64, denom: u64| {
            if denom == 0 {
                0
            } else {
                counter.load(std::sync::atomic::Ordering::Relaxed) / denom
            }
        };
        eprintln!(
            "[lejit-pre-root-captured-phase] calls={} hits={} misses={} gc_blocked={} argc0={} argc1={} argc2={} argc3plus={} avg_guard_ns={} avg_shell_ns={} avg_total_ns={} avg_hit_shell_ns={} avg_hit_total_ns={} avg_miss_shell_ns={} avg_miss_total_ns={} avg_gc_total_ns={} last_outcome={} last_argc={}",
            calls,
            hits,
            misses,
            gc_blocked,
            ARG0.load(std::sync::atomic::Ordering::Relaxed),
            ARG1.load(std::sync::atomic::Ordering::Relaxed),
            ARG2.load(std::sync::atomic::Ordering::Relaxed),
            ARG3PLUS.load(std::sync::atomic::Ordering::Relaxed),
            avg(&GUARD_NS),
            avg(&SHELL_NS),
            avg(&TOTAL_NS),
            avg_by(&HIT_SHELL_NS, hits),
            avg_by(&HIT_TOTAL_NS, hits),
            avg_by(&MISS_SHELL_NS, misses),
            avg_by(&MISS_TOTAL_NS, misses),
            avg_by(&GC_TOTAL_NS, gc_blocked),
            outcome,
            argc
        );
    }
}

pub(super) fn record_timer_native_boundary_timing(
    name: &str,
    argc: usize,
    setup_ns: u128,
    call_ns: u128,
    restore_ns: u128,
    total_ns: u128,
    ok: bool,
) {
    use std::sync::atomic::{AtomicU64, Ordering};

    static SET_CALLS: AtomicU64 = AtomicU64::new(0);
    static SET_OK: AtomicU64 = AtomicU64::new(0);
    static SET_ERR: AtomicU64 = AtomicU64::new(0);
    static SET_SETUP_NS: AtomicU64 = AtomicU64::new(0);
    static SET_CALL_NS: AtomicU64 = AtomicU64::new(0);
    static SET_RESTORE_NS: AtomicU64 = AtomicU64::new(0);
    static SET_TOTAL_NS: AtomicU64 = AtomicU64::new(0);
    static CLEAR_CALLS: AtomicU64 = AtomicU64::new(0);
    static CLEAR_OK: AtomicU64 = AtomicU64::new(0);
    static CLEAR_ERR: AtomicU64 = AtomicU64::new(0);
    static CLEAR_SETUP_NS: AtomicU64 = AtomicU64::new(0);
    static CLEAR_CALL_NS: AtomicU64 = AtomicU64::new(0);
    static CLEAR_RESTORE_NS: AtomicU64 = AtomicU64::new(0);
    static CLEAR_TOTAL_NS: AtomicU64 = AtomicU64::new(0);

    let (calls, ok_counter, err_counter, setup, call, restore, total) = match name {
        "setTimeout" => (
            &SET_CALLS,
            &SET_OK,
            &SET_ERR,
            &SET_SETUP_NS,
            &SET_CALL_NS,
            &SET_RESTORE_NS,
            &SET_TOTAL_NS,
        ),
        "clearTimeout" => (
            &CLEAR_CALLS,
            &CLEAR_OK,
            &CLEAR_ERR,
            &CLEAR_SETUP_NS,
            &CLEAR_CALL_NS,
            &CLEAR_RESTORE_NS,
            &CLEAR_TOTAL_NS,
        ),
        _ => return,
    };
    if ok {
        ok_counter.fetch_add(1, Ordering::Relaxed);
    } else {
        err_counter.fetch_add(1, Ordering::Relaxed);
    }
    setup.fetch_add(setup_ns as u64, Ordering::Relaxed);
    call.fetch_add(call_ns as u64, Ordering::Relaxed);
    restore.fetch_add(restore_ns as u64, Ordering::Relaxed);
    total.fetch_add(total_ns as u64, Ordering::Relaxed);
    let calls_now = calls.fetch_add(1, Ordering::Relaxed) + 1;
    if calls_now <= 8 || calls_now.is_power_of_two() {
        let avg = |counter: &AtomicU64| counter.load(Ordering::Relaxed) / calls_now;
        eprintln!(
            "[timer-native-boundary] name={} argc={} calls={} ok={} err={} avg_setup_ns={} avg_call_ns={} avg_restore_ns={} avg_total_ns={}",
            name,
            argc,
            calls_now,
            ok_counter.load(Ordering::Relaxed),
            err_counter.load(Ordering::Relaxed),
            avg(setup),
            avg(call),
            avg(restore),
            avg(total)
        );
    }
}

pub(super) fn record_timer_getprop_timing(name: &str, total_ns: u128) {
    use std::sync::atomic::{AtomicU64, Ordering};

    static SET_CALLS: AtomicU64 = AtomicU64::new(0);
    static SET_TOTAL_NS: AtomicU64 = AtomicU64::new(0);
    static CLEAR_CALLS: AtomicU64 = AtomicU64::new(0);
    static CLEAR_TOTAL_NS: AtomicU64 = AtomicU64::new(0);

    let (calls, total) = match name {
        "setTimeout" => (&SET_CALLS, &SET_TOTAL_NS),
        "clearTimeout" => (&CLEAR_CALLS, &CLEAR_TOTAL_NS),
        _ => return,
    };
    total.fetch_add(total_ns as u64, Ordering::Relaxed);
    let calls_now = calls.fetch_add(1, Ordering::Relaxed) + 1;
    if calls_now <= 8 || calls_now.is_power_of_two() {
        eprintln!(
            "[timer-getprop] name={} calls={} avg_total_ns={}",
            name,
            calls_now,
            total.load(Ordering::Relaxed) / calls_now
        );
    }
}

pub(super) fn record_timer_call_site_timing(
    name: &str,
    pop_ns: u128,
    root_ns: u128,
    dispatch_ns: u128,
    total_ns: u128,
) {
    use std::sync::atomic::{AtomicU64, Ordering};

    static SET_CALLS: AtomicU64 = AtomicU64::new(0);
    static SET_POP_NS: AtomicU64 = AtomicU64::new(0);
    static SET_ROOT_NS: AtomicU64 = AtomicU64::new(0);
    static SET_DISPATCH_NS: AtomicU64 = AtomicU64::new(0);
    static SET_TOTAL_NS: AtomicU64 = AtomicU64::new(0);
    static CLEAR_CALLS: AtomicU64 = AtomicU64::new(0);
    static CLEAR_POP_NS: AtomicU64 = AtomicU64::new(0);
    static CLEAR_ROOT_NS: AtomicU64 = AtomicU64::new(0);
    static CLEAR_DISPATCH_NS: AtomicU64 = AtomicU64::new(0);
    static CLEAR_TOTAL_NS: AtomicU64 = AtomicU64::new(0);

    let (calls, pop, root, dispatch, total) = match name {
        "setTimeout" => (
            &SET_CALLS,
            &SET_POP_NS,
            &SET_ROOT_NS,
            &SET_DISPATCH_NS,
            &SET_TOTAL_NS,
        ),
        "clearTimeout" => (
            &CLEAR_CALLS,
            &CLEAR_POP_NS,
            &CLEAR_ROOT_NS,
            &CLEAR_DISPATCH_NS,
            &CLEAR_TOTAL_NS,
        ),
        _ => return,
    };
    pop.fetch_add(pop_ns as u64, Ordering::Relaxed);
    root.fetch_add(root_ns as u64, Ordering::Relaxed);
    dispatch.fetch_add(dispatch_ns as u64, Ordering::Relaxed);
    total.fetch_add(total_ns as u64, Ordering::Relaxed);
    let calls_now = calls.fetch_add(1, Ordering::Relaxed) + 1;
    if calls_now <= 8 || calls_now.is_power_of_two() {
        let avg = |counter: &AtomicU64| counter.load(Ordering::Relaxed) / calls_now;
        eprintln!(
            "[timer-call-site] name={} calls={} avg_pop_ns={} avg_root_ns={} avg_dispatch_ns={} avg_total_ns={}",
            name,
            calls_now,
            avg(pop),
            avg(root),
            avg(dispatch),
            avg(total)
        );
    }
}

pub(super) fn record_timer_direct_native_call(name: &str, argc: usize) {
    use std::sync::atomic::{AtomicU64, Ordering};

    static SET_CALLS: AtomicU64 = AtomicU64::new(0);
    static CLEAR_CALLS: AtomicU64 = AtomicU64::new(0);

    let calls = match name {
        "setTimeout" => &SET_CALLS,
        "clearTimeout" => &CLEAR_CALLS,
        _ => return,
    };
    let calls_now = calls.fetch_add(1, Ordering::Relaxed) + 1;
    if timer_call_site_timing_enabled() && (calls_now <= 8 || calls_now.is_power_of_two()) {
        eprintln!(
            "[timer-direct-native-call] name={} argc={} calls={}",
            name, argc, calls_now
        );
    }
}

pub(super) fn record_event_emit_native_boundary_timing(
    argc: usize,
    setup_ns: u128,
    call_ns: u128,
    restore_ns: u128,
    total_ns: u128,
    ok: bool,
) {
    if !event_emit_native_boundary_timing_enabled() {
        return;
    }
    static CALLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static OK: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static ERR: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static SETUP_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static CALL_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static RESTORE_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static TOTAL_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

    let calls = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    if ok {
        OK.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    } else {
        ERR.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    SETUP_NS.fetch_add(setup_ns as u64, std::sync::atomic::Ordering::Relaxed);
    CALL_NS.fetch_add(call_ns as u64, std::sync::atomic::Ordering::Relaxed);
    RESTORE_NS.fetch_add(restore_ns as u64, std::sync::atomic::Ordering::Relaxed);
    TOTAL_NS.fetch_add(total_ns as u64, std::sync::atomic::Ordering::Relaxed);
    if calls <= 8 || calls.is_power_of_two() {
        let avg = |counter: &std::sync::atomic::AtomicU64| {
            counter.load(std::sync::atomic::Ordering::Relaxed) / calls
        };
        eprintln!(
            "[event-emit-native-boundary] argc={} calls={} ok={} err={} avg_setup_ns={} avg_call_ns={} avg_restore_ns={} avg_total_ns={}",
            argc,
            calls,
            OK.load(std::sync::atomic::Ordering::Relaxed),
            ERR.load(std::sync::atomic::Ordering::Relaxed),
            avg(&SETUP_NS),
            avg(&CALL_NS),
            avg(&RESTORE_NS),
            avg(&TOTAL_NS)
        );
    }
}

pub(super) fn record_lejit_construct_phase_timing(
    name: &str,
    argc: usize,
    roots_ns: u128,
    proto_ns: u128,
    alloc_ns: u128,
    call_ns: u128,
    total_ns: u128,
    ok: bool,
) {
    if !lejit_construct_phase_timing_enabled() {
        return;
    }
    if name != "EventEmitter" {
        return;
    }
    static CALLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static OK: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static ERR: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static ROOTS_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static PROTO_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static ALLOC_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static CALL_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static TOTAL_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

    let calls = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    if ok {
        OK.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    } else {
        ERR.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    ROOTS_NS.fetch_add(roots_ns as u64, std::sync::atomic::Ordering::Relaxed);
    PROTO_NS.fetch_add(proto_ns as u64, std::sync::atomic::Ordering::Relaxed);
    ALLOC_NS.fetch_add(alloc_ns as u64, std::sync::atomic::Ordering::Relaxed);
    CALL_NS.fetch_add(call_ns as u64, std::sync::atomic::Ordering::Relaxed);
    TOTAL_NS.fetch_add(total_ns as u64, std::sync::atomic::Ordering::Relaxed);
    if calls <= 8 || calls.is_power_of_two() {
        let avg = |counter: &std::sync::atomic::AtomicU64| {
            counter.load(std::sync::atomic::Ordering::Relaxed) / calls
        };
        eprintln!(
            "[lejit-construct-phase] name={} argc={} calls={} ok={} err={} avg_roots_ns={} avg_proto_ns={} avg_alloc_ns={} avg_call_ns={} avg_total_ns={}",
            name,
            argc,
            calls,
            OK.load(std::sync::atomic::Ordering::Relaxed),
            ERR.load(std::sync::atomic::Ordering::Relaxed),
            avg(&ROOTS_NS),
            avg(&PROTO_NS),
            avg(&ALLOC_NS),
            avg(&CALL_NS),
            avg(&TOTAL_NS)
        );
    }
}

pub(super) fn record_lejit_aria_parent_fusion_timing(
    const_ns: u128,
    shape_ns: u128,
    name_ns: u128,
    constraints_ns: u128,
    attributes_ns: u128,
    total_ns: u128,
    outcome: &str,
) {
    if !lejit_aria_parent_fusion_timing_enabled() {
        return;
    }
    static CALLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static CONST_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static SHAPE_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static NAME_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static CONSTRAINTS_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static ATTRIBUTES_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static TOTAL_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

    let calls = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    CONST_NS.fetch_add(const_ns as u64, std::sync::atomic::Ordering::Relaxed);
    SHAPE_NS.fetch_add(shape_ns as u64, std::sync::atomic::Ordering::Relaxed);
    NAME_NS.fetch_add(name_ns as u64, std::sync::atomic::Ordering::Relaxed);
    CONSTRAINTS_NS.fetch_add(constraints_ns as u64, std::sync::atomic::Ordering::Relaxed);
    ATTRIBUTES_NS.fetch_add(attributes_ns as u64, std::sync::atomic::Ordering::Relaxed);
    TOTAL_NS.fetch_add(total_ns as u64, std::sync::atomic::Ordering::Relaxed);
    if calls <= 8 || calls.is_power_of_two() {
        let avg = |counter: &std::sync::atomic::AtomicU64| {
            counter.load(std::sync::atomic::Ordering::Relaxed) / calls
        };
        eprintln!(
            "[aria-parent-fusion-timing] calls={} outcome={} avg_const_ns={} avg_shape_ns={} avg_name_ns={} avg_constraints_ns={} avg_attributes_ns={} avg_total_ns={}",
            calls,
            outcome,
            avg(&CONST_NS),
            avg(&SHAPE_NS),
            avg(&NAME_NS),
            avg(&CONSTRAINTS_NS),
            avg(&ATTRIBUTES_NS),
            avg(&TOTAL_NS)
        );
    }
}

pub(super) fn record_lejit_aria_entry_frame_loop_timing(
    setup_ns: u64,
    call_ns: u64,
    cleanup_ns: u64,
    decode_ns: u64,
    total_ns: u64,
    outcome: &str,
) {
    let fired =
        ARIA_ENTRY_FRAME_LOOP_TIMING_CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    ARIA_ENTRY_FRAME_LOOP_TIMING_SETUP_NS.fetch_add(setup_ns, std::sync::atomic::Ordering::Relaxed);
    ARIA_ENTRY_FRAME_LOOP_TIMING_CALL_NS.fetch_add(call_ns, std::sync::atomic::Ordering::Relaxed);
    ARIA_ENTRY_FRAME_LOOP_TIMING_CLEANUP_NS
        .fetch_add(cleanup_ns, std::sync::atomic::Ordering::Relaxed);
    ARIA_ENTRY_FRAME_LOOP_TIMING_DECODE_NS
        .fetch_add(decode_ns, std::sync::atomic::Ordering::Relaxed);
    ARIA_ENTRY_FRAME_LOOP_TIMING_TOTAL_NS.fetch_add(total_ns, std::sync::atomic::Ordering::Relaxed);
    if fired <= 32 || fired.is_power_of_two() {
        let avg = |counter: &std::sync::atomic::AtomicU64| {
            counter.load(std::sync::atomic::Ordering::Relaxed) / fired
        };
        eprintln!(
            "[aria-entry-frame-loop-timing] fired={} outcome={} avg_setup_ns={} avg_call_ns={} avg_cleanup_ns={} avg_decode_ns={} avg_total_ns={} receiver=P-LEJIT-ARIA-GENERATED-FRAME-LOOP-PROGRESS-WRITEBACK-SPLIT",
            fired,
            outcome,
            avg(&ARIA_ENTRY_FRAME_LOOP_TIMING_SETUP_NS),
            avg(&ARIA_ENTRY_FRAME_LOOP_TIMING_CALL_NS),
            avg(&ARIA_ENTRY_FRAME_LOOP_TIMING_CLEANUP_NS),
            avg(&ARIA_ENTRY_FRAME_LOOP_TIMING_DECODE_NS),
            avg(&ARIA_ENTRY_FRAME_LOOP_TIMING_TOTAL_NS)
        );
    }
}

pub(super) fn record_lejit_prop_predicate_bridge_timing(
    prop: &str,
    get_ns: u128,
    classify_ns: u128,
    fast_ns: u128,
    compiled_ns: u128,
    fallback_ns: u128,
    total_ns: u128,
    outcome: &str,
) {
    if !lejit_prop_predicate_bridge_timing_enabled() {
        return;
    }
    static CALLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static GET_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static CLASSIFY_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static FAST_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static COMPILED_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static FALLBACK_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static TOTAL_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

    let calls = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    GET_NS.fetch_add(get_ns as u64, std::sync::atomic::Ordering::Relaxed);
    CLASSIFY_NS.fetch_add(classify_ns as u64, std::sync::atomic::Ordering::Relaxed);
    FAST_NS.fetch_add(fast_ns as u64, std::sync::atomic::Ordering::Relaxed);
    COMPILED_NS.fetch_add(compiled_ns as u64, std::sync::atomic::Ordering::Relaxed);
    FALLBACK_NS.fetch_add(fallback_ns as u64, std::sync::atomic::Ordering::Relaxed);
    TOTAL_NS.fetch_add(total_ns as u64, std::sync::atomic::Ordering::Relaxed);
    if calls <= 8 || calls.is_power_of_two() {
        let avg = |counter: &std::sync::atomic::AtomicU64| {
            counter.load(std::sync::atomic::Ordering::Relaxed) / calls
        };
        eprintln!(
            "[prop-predicate-bridge-timing] prop={} calls={} outcome={} avg_get_ns={} avg_classify_ns={} avg_fast_ns={} avg_compiled_ns={} avg_fallback_ns={} avg_total_ns={}",
            prop,
            calls,
            outcome,
            avg(&GET_NS),
            avg(&CLASSIFY_NS),
            avg(&FAST_NS),
            avg(&COMPILED_NS),
            avg(&FALLBACK_NS),
            avg(&TOTAL_NS)
        );
    }
}

pub(super) fn record_entry_upvalue_preload_fact_reason(
    reason: &'static str,
    closure: &ClosureInternals,
) {
    if !lejit_entry_upvalue_fact_reason_counters_enabled() {
        return;
    }
    static CALLS: AtomicU64 = AtomicU64::new(0);
    static HITS: AtomicU64 = AtomicU64::new(0);
    static OUTER_NO_LOAD_UPVALUE: AtomicU64 = AtomicU64::new(0);
    static OUTER_NO_STORE: AtomicU64 = AtomicU64::new(0);
    static OUTER_UPVALUE: AtomicU64 = AtomicU64::new(0);
    static CALLEE_NOT_CLOSURE: AtomicU64 = AtomicU64::new(0);
    static CALLEE_ARROW_NO_LEAF: AtomicU64 = AtomicU64::new(0);
    static CALLEE_INELIGIBLE: AtomicU64 = AtomicU64::new(0);
    static CALLEE_NO_LEAF: AtomicU64 = AtomicU64::new(0);
    static BODY_LOAD_LOCAL: AtomicU64 = AtomicU64::new(0);
    static BODY_LOAD_UPVALUE: AtomicU64 = AtomicU64::new(0);
    static BODY_CALL: AtomicU64 = AtomicU64::new(0);
    static BODY_RETURN: AtomicU64 = AtomicU64::new(0);
    static BODY_OTHER: AtomicU64 = AtomicU64::new(0);
    static UPVALUE_NEXT_LOAD_ARG_LOCAL: AtomicU64 = AtomicU64::new(0);
    static UPVALUE_NEXT_ADD: AtomicU64 = AtomicU64::new(0);
    static UPVALUE_NEXT_CALL: AtomicU64 = AtomicU64::new(0);
    static UPVALUE_NEXT_PROP: AtomicU64 = AtomicU64::new(0);
    static UPVALUE_NEXT_STORE: AtomicU64 = AtomicU64::new(0);
    static UPVALUE_NEXT_RETURN: AtomicU64 = AtomicU64::new(0);
    static UPVALUE_NEXT_OTHER: AtomicU64 = AtomicU64::new(0);
    static UPVALUE_OTHER_STACK: AtomicU64 = AtomicU64::new(0);
    static UPVALUE_OTHER_CONST: AtomicU64 = AtomicU64::new(0);
    static UPVALUE_OTHER_OBJECT: AtomicU64 = AtomicU64::new(0);
    static UPVALUE_OTHER_CLOSURE: AtomicU64 = AtomicU64::new(0);
    static UPVALUE_OTHER_CONTROL: AtomicU64 = AtomicU64::new(0);
    static UPVALUE_OTHER_ARITH: AtomicU64 = AtomicU64::new(0);
    static UPVALUE_OTHER_GLOBAL: AtomicU64 = AtomicU64::new(0);
    static UPVALUE_OTHER_INDEX: AtomicU64 = AtomicU64::new(0);
    static UPVALUE_OTHER_NON_OTHER: AtomicU64 = AtomicU64::new(0);
    static UPVALUE_OTHER_UNKNOWN: AtomicU64 = AtomicU64::new(0);
    static OTHER: AtomicU64 = AtomicU64::new(0);
    let bucket = match reason {
        "hit" => &HITS,
        "outer:no-load-upvalue" => &OUTER_NO_LOAD_UPVALUE,
        "outer:no-store-op" | "outer:store-op" => &OUTER_NO_STORE,
        "outer:missing-upvalue-cell" | "outer:upvalue-not-object" => &OUTER_UPVALUE,
        "callee:not-closure" => &CALLEE_NOT_CLOSURE,
        "callee:arrow-no-typeof-leaf" => &CALLEE_ARROW_NO_LEAF,
        "callee:ineligible" => &CALLEE_INELIGIBLE,
        "callee:no-leaf" => &CALLEE_NO_LEAF,
        _ => &OTHER,
    };
    bucket.fetch_add(1, Ordering::Relaxed);
    let body_shape = entry_outer_body_shape(closure.proto.bytecode.as_slice());
    let body_bucket = match body_shape {
        "load-local" => &BODY_LOAD_LOCAL,
        "load-upvalue" => &BODY_LOAD_UPVALUE,
        "call" => &BODY_CALL,
        "return" => &BODY_RETURN,
        _ => &BODY_OTHER,
    };
    body_bucket.fetch_add(1, Ordering::Relaxed);
    let upvalue_next_shape = entry_load_upvalue_next_shape(closure.proto.bytecode.as_slice());
    let upvalue_next_bucket = match upvalue_next_shape {
        "load-arg-local" => &UPVALUE_NEXT_LOAD_ARG_LOCAL,
        "add" => &UPVALUE_NEXT_ADD,
        "call" => &UPVALUE_NEXT_CALL,
        "prop" => &UPVALUE_NEXT_PROP,
        "store-upvalue" => &UPVALUE_NEXT_STORE,
        "return" => &UPVALUE_NEXT_RETURN,
        _ => &UPVALUE_NEXT_OTHER,
    };
    upvalue_next_bucket.fetch_add(1, Ordering::Relaxed);
    let upvalue_other_shape = entry_load_upvalue_other_shape(closure.proto.bytecode.as_slice());
    let upvalue_other_bucket = match upvalue_other_shape {
        "stack" => &UPVALUE_OTHER_STACK,
        "const" => &UPVALUE_OTHER_CONST,
        "object" => &UPVALUE_OTHER_OBJECT,
        "closure" => &UPVALUE_OTHER_CLOSURE,
        "control" => &UPVALUE_OTHER_CONTROL,
        "arith" => &UPVALUE_OTHER_ARITH,
        "global" => &UPVALUE_OTHER_GLOBAL,
        "index" => &UPVALUE_OTHER_INDEX,
        "non-other" => &UPVALUE_OTHER_NON_OTHER,
        _ => &UPVALUE_OTHER_UNKNOWN,
    };
    upvalue_other_bucket.fetch_add(1, Ordering::Relaxed);
    let upvalue_unknown_op = if upvalue_other_shape == "unknown" {
        entry_load_upvalue_next_op(closure.proto.bytecode.as_slice())
    } else {
        None
    };
    let calls = CALLS.fetch_add(1, Ordering::Relaxed) + 1;
    if upvalue_other_shape == "unknown" && calls <= 16 {
        eprintln!(
            "[entry-upvalue-unknown-op] call={} op={:?} seq={} operands={} name={} params={} upvalues={} bytecode_len={}",
            calls,
            upvalue_unknown_op,
            entry_outer_op_sequence(closure.proto.bytecode.as_slice(), 6),
            entry_outer_operand_sequence(&closure.proto, 6),
            closure.proto.display_name,
            closure.proto.params,
            closure.upvalues.len(),
            closure.proto.bytecode.len()
        );
    }
    if calls <= 16 || calls.is_power_of_two() {
        eprintln!(
            "[entry-upvalue-fact-reason] calls={} hits={} outer_no_load_upvalue={} outer_no_store={} outer_upvalue={} callee_not_closure={} callee_arrow_no_leaf={} callee_ineligible={} callee_no_leaf={} body_load_local={} body_load_upvalue={} body_call={} body_return={} body_other={} upvalue_next_load_arg_local={} upvalue_next_add={} upvalue_next_call={} upvalue_next_prop={} upvalue_next_store={} upvalue_next_return={} upvalue_next_other={} upvalue_other_stack={} upvalue_other_const={} upvalue_other_object={} upvalue_other_closure={} upvalue_other_control={} upvalue_other_arith={} upvalue_other_global={} upvalue_other_index={} upvalue_other_non_other={} upvalue_other_unknown={} other={} last_reason={} last_body={} last_upvalue_next={} last_upvalue_other={} last_unknown_op={:?} last_name={} last_params={} last_upvalues={} last_bytecode_len={}",
            calls,
            HITS.load(Ordering::Relaxed),
            OUTER_NO_LOAD_UPVALUE.load(Ordering::Relaxed),
            OUTER_NO_STORE.load(Ordering::Relaxed),
            OUTER_UPVALUE.load(Ordering::Relaxed),
            CALLEE_NOT_CLOSURE.load(Ordering::Relaxed),
            CALLEE_ARROW_NO_LEAF.load(Ordering::Relaxed),
            CALLEE_INELIGIBLE.load(Ordering::Relaxed),
            CALLEE_NO_LEAF.load(Ordering::Relaxed),
            BODY_LOAD_LOCAL.load(Ordering::Relaxed),
            BODY_LOAD_UPVALUE.load(Ordering::Relaxed),
            BODY_CALL.load(Ordering::Relaxed),
            BODY_RETURN.load(Ordering::Relaxed),
            BODY_OTHER.load(Ordering::Relaxed),
            UPVALUE_NEXT_LOAD_ARG_LOCAL.load(Ordering::Relaxed),
            UPVALUE_NEXT_ADD.load(Ordering::Relaxed),
            UPVALUE_NEXT_CALL.load(Ordering::Relaxed),
            UPVALUE_NEXT_PROP.load(Ordering::Relaxed),
            UPVALUE_NEXT_STORE.load(Ordering::Relaxed),
            UPVALUE_NEXT_RETURN.load(Ordering::Relaxed),
            UPVALUE_NEXT_OTHER.load(Ordering::Relaxed),
            UPVALUE_OTHER_STACK.load(Ordering::Relaxed),
            UPVALUE_OTHER_CONST.load(Ordering::Relaxed),
            UPVALUE_OTHER_OBJECT.load(Ordering::Relaxed),
            UPVALUE_OTHER_CLOSURE.load(Ordering::Relaxed),
            UPVALUE_OTHER_CONTROL.load(Ordering::Relaxed),
            UPVALUE_OTHER_ARITH.load(Ordering::Relaxed),
            UPVALUE_OTHER_GLOBAL.load(Ordering::Relaxed),
            UPVALUE_OTHER_INDEX.load(Ordering::Relaxed),
            UPVALUE_OTHER_NON_OTHER.load(Ordering::Relaxed),
            UPVALUE_OTHER_UNKNOWN.load(Ordering::Relaxed),
            OTHER.load(Ordering::Relaxed),
            reason,
            body_shape,
            upvalue_next_shape,
            upvalue_other_shape,
            upvalue_unknown_op,
            closure.proto.display_name,
            closure.proto.params,
            closure.upvalues.len(),
            closure.proto.bytecode.len()
        );
    }
}

fn entry_outer_operand_sequence(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    limit: usize,
) -> String {
    let bc = proto.bytecode.as_slice();
    let mut pc = entry_outer_body_start_after_tdz(bc);
    let mut parts = Vec::new();
    for _ in 0..limit {
        let Some(op) = op_from_byte(*bc.get(pc).unwrap_or(&0)) else {
            break;
        };
        let detail = match op {
            Op::GetProp | Op::GetPropOnObject | Op::GetPropSkipForMethod | Op::PushConst => {
                let idx = decode_u16(bc, pc + 1);
                match proto.constants.get(idx) {
                    Some(rusty_js_bytecode::constants::Constant::String(name)) => {
                        format!("{op:?}:str:{name}")
                    }
                    Some(rusty_js_bytecode::constants::Constant::WtfString(_)) => {
                        format!("{op:?}:wtf:{idx}")
                    }
                    Some(rusty_js_bytecode::constants::Constant::Number(value)) => {
                        format!("{op:?}:num:{value}")
                    }
                    Some(rusty_js_bytecode::constants::Constant::BigInt(value)) => {
                        format!("{op:?}:bigint:{value}")
                    }
                    Some(rusty_js_bytecode::constants::Constant::Regex { body, flags }) => {
                        format!("{op:?}:regex:{body}/{flags}")
                    }
                    Some(rusty_js_bytecode::constants::Constant::Function(function)) => {
                        format!("{op:?}:fn:{}:{}", function.display_name, idx)
                    }
                    Some(rusty_js_bytecode::constants::Constant::LazyFunction(_)) => {
                        format!("{op:?}:lazy-fn:{idx}")
                    }
                    None => format!("{op:?}:const-missing:{idx}"),
                }
            }
            Op::CallMethod
            | Op::CallMethodIcCached
            | Op::Call
            | Op::TailCall
            | Op::TailCallMethod => {
                format!("{op:?}:argc:{}", bc.get(pc + 1).copied().unwrap_or(0))
            }
            Op::New => format!("{op:?}:argc:{}", bc.get(pc + 1).copied().unwrap_or(0)),
            Op::LoadLocal | Op::LoadArg | Op::LoadUpvalue | Op::InitLocal | Op::StoreLocal => {
                format!("{op:?}:slot:{}", decode_u16(bc, pc + 1))
            }
            Op::PushI32 => format!("{op:?}:{}", decode_i32(bc, pc + 1)),
            Op::Jump
            | Op::JumpIfTrue
            | Op::JumpIfFalse
            | Op::JumpIfTrueKeep
            | Op::JumpIfFalseKeep
            | Op::JumpIfNullish => format!("{op:?}:off:{}", decode_u32(bc, pc + 1)),
            _ => format!("{op:?}"),
        };
        parts.push(detail);
        let Some(len) = instruction_len_at(bc, pc) else {
            break;
        };
        if len == 0 {
            break;
        }
        pc += len;
    }
    parts.join(">")
}

pub(super) fn record_lejit_op_call_phase_timing(
    rt: &Runtime,
    callee: &Value,
    argc: usize,
    outcome: &'static str,
    pop_ns: u128,
    roots_ns: u128,
    direct_probe_ns: u128,
    dispatch_ns: u128,
    total_ns: u128,
) {
    let global_enabled = lejit_op_call_phase_timing_enabled();
    let aria_enabled = lejit_aria_caller_loop_body_subphase_timing_enabled();
    if !global_enabled && !aria_enabled {
        return;
    }
    let name = lejit_call_dispatch_name(rt, callee);
    trace_lejit_op_call_receiver_shape(rt, callee, argc, outcome, &name);
    let direct_hit = matches!(
        outcome,
        "stable-preload-direct-hit"
            | "native-helper-direct-hit"
            | "scanner-identifier-predicate-direct-hit"
    );
    if global_enabled {
        LEJIT_OP_CALL_PHASE_TIMING.with(|timing| {
            let mut timing = timing.borrow_mut();
            timing.calls += 1;
            if direct_hit {
                timing.stable_hits += 1;
            } else {
                timing.generic += 1;
            }
            timing.pop_ns += pop_ns;
            timing.roots_ns += roots_ns;
            timing.direct_probe_ns += direct_probe_ns;
            timing.dispatch_ns += dispatch_ns;
            timing.total_ns += total_ns;
            if timing.calls <= 16 || timing.calls.is_power_of_two() {
                let calls = u128::from(timing.calls);
                eprintln!(
                    "[lejit-op-call-phase] name={} argc={} outcome={} calls={} stable_hits={} generic={} last_pop_ns={} last_roots_ns={} last_direct_probe_ns={} last_dispatch_ns={} last_total_ns={} avg_pop_ns={} avg_roots_ns={} avg_direct_probe_ns={} avg_dispatch_ns={} avg_total_ns={}",
                    name,
                    argc,
                    outcome,
                    timing.calls,
                    timing.stable_hits,
                    timing.generic,
                    pop_ns,
                    roots_ns,
                    direct_probe_ns,
                    dispatch_ns,
                    total_ns,
                    timing.pop_ns / calls,
                    timing.roots_ns / calls,
                    timing.direct_probe_ns / calls,
                    timing.dispatch_ns / calls,
                    timing.total_ns / calls
                );
            }
        });
        LEJIT_OP_CALL_PHASE_TIMING_BY_RECEIVER.with(|rows| {
            let key = format!("{name}/{argc}/{outcome}");
            let mut rows = rows.borrow_mut();
            let timing = rows.entry(key).or_insert_with(LejitOpCallPhaseTiming::new);
            timing.calls += 1;
            if direct_hit {
                timing.stable_hits += 1;
            } else {
                timing.generic += 1;
            }
            timing.pop_ns += pop_ns;
            timing.roots_ns += roots_ns;
            timing.direct_probe_ns += direct_probe_ns;
            timing.dispatch_ns += dispatch_ns;
            timing.total_ns += total_ns;
            if timing.calls <= 8 || timing.calls.is_power_of_two() {
                let calls = u128::from(timing.calls);
                eprintln!(
                    "[lejit-op-call-phase-receiver] name={} argc={} outcome={} calls={} direct_hits={} generic={} last_pop_ns={} last_roots_ns={} last_direct_probe_ns={} last_dispatch_ns={} last_total_ns={} avg_pop_ns={} avg_roots_ns={} avg_direct_probe_ns={} avg_dispatch_ns={} avg_total_ns={}",
                    name,
                    argc,
                    outcome,
                    timing.calls,
                    timing.stable_hits,
                    timing.generic,
                    pop_ns,
                    roots_ns,
                    direct_probe_ns,
                    dispatch_ns,
                    total_ns,
                    timing.pop_ns / calls,
                    timing.roots_ns / calls,
                    timing.direct_probe_ns / calls,
                    timing.dispatch_ns / calls,
                    timing.total_ns / calls
                );
            }
        });
    }
    if aria_enabled && name == "ariaRoleRelationConceptEquals" {
        LEJIT_ARIA_CALLER_LOOP_BODY_SUBPHASE_TIMING.with(|timing| {
            let mut timing = timing.borrow_mut();
            timing.calls += 1;
            if direct_hit {
                timing.stable_hits += 1;
            } else {
                timing.generic += 1;
            }
            timing.pop_ns += pop_ns;
            timing.roots_ns += roots_ns;
            timing.direct_probe_ns += direct_probe_ns;
            timing.dispatch_ns += dispatch_ns;
            timing.total_ns += total_ns;
            if timing.calls <= 16 || timing.calls.is_power_of_two() {
                let calls = u128::from(timing.calls);
                eprintln!(
                    "[aria-caller-loop-body-subphase] argc={} outcome={} calls={} stable_hits={} generic={} last_pop_ns={} last_roots_ns={} last_direct_probe_ns={} last_dispatch_ns={} last_total_ns={} avg_pop_ns={} avg_roots_ns={} avg_direct_probe_ns={} avg_dispatch_ns={} avg_total_ns={} receiver=P-LEJIT-ARIA-GENERATED-CALLER-LOOP-BODY-SUBPHASE-SPLIT",
                    argc,
                    outcome,
                    timing.calls,
                    timing.stable_hits,
                    timing.generic,
                    pop_ns,
                    roots_ns,
                    direct_probe_ns,
                    dispatch_ns,
                    total_ns,
                    timing.pop_ns / calls,
                    timing.roots_ns / calls,
                    timing.direct_probe_ns / calls,
                    timing.dispatch_ns / calls,
                    timing.total_ns / calls
                );
            }
        });
    }
}

fn trace_lejit_op_call_receiver_shape(
    rt: &Runtime,
    callee: &Value,
    argc: usize,
    outcome: &'static str,
    name: &str,
) {
    if !lejit_op_call_receiver_shape_trace_enabled() {
        return;
    }
    static ROWS: AtomicU64 = AtomicU64::new(0);
    let row = ROWS.fetch_add(1, Ordering::Relaxed) + 1;
    if row > 64 && !row.is_power_of_two() {
        return;
    }
    let Value::Object(id) = callee else {
        eprintln!(
            "[lejit-op-call-receiver-shape] row={} name={} argc={} outcome={} kind=non-object",
            row, name, argc, outcome
        );
        return;
    };
    let object = rt.obj(*id);
    match &object.internal_kind {
        InternalKind::Closure(c) => {
            let outer_ops = entry_outer_operand_sequence(c.proto.as_ref(), 48);
            eprintln!(
                "[lejit-op-call-receiver-shape] row={} name={} argc={} outcome={} kind=closure params={} upvalues={} bytecode_len={} is_arrow={} is_async={} is_generator={} jit_disabled={} outer_ops={}",
                row,
                name,
                argc,
                outcome,
                c.proto.params,
                c.upvalues.len(),
                c.proto.bytecode.len(),
                c.is_arrow,
                c.proto.is_async,
                c.proto.is_generator,
                c.jit_disabled.get(),
                outer_ops
            );
        }
        InternalKind::Function(f) => {
            eprintln!(
                "[lejit-op-call-receiver-shape] row={} name={} argc={} outcome={} kind=native-function native_name={} creation_realm={}",
                row, name, argc, outcome, f.name, f.creation_realm
            );
        }
        other => {
            eprintln!(
                "[lejit-op-call-receiver-shape] row={} name={} argc={} outcome={} kind={:?}",
                row, name, argc, outcome, other
            );
        }
    }
}

pub(super) fn record_lejit_stable_preload_direct_hit_phase_timing(
    name: &str,
    params: u16,
    precheck_ns: u128,
    lookup_ns: u128,
    guard_ns: u128,
    invoke_ns: u128,
    trace_ns: u128,
    total_ns: u128,
) {
    if !lejit_op_call_phase_timing_enabled() {
        return;
    }
    LEJIT_STABLE_PRELOAD_DIRECT_HIT_PHASE_TIMING.with(|timing| {
        let mut timing = timing.borrow_mut();
        timing.calls += 1;
        timing.precheck_ns += precheck_ns;
        timing.lookup_ns += lookup_ns;
        timing.guard_ns += guard_ns;
        timing.invoke_ns += invoke_ns;
        timing.trace_ns += trace_ns;
        timing.total_ns += total_ns;
        if timing.calls <= 16 || timing.calls.is_power_of_two() {
            let calls = u128::from(timing.calls);
            eprintln!(
                "[lejit-stable-preload-direct-hit-phase] name={} params={} calls={} last_precheck_ns={} last_lookup_ns={} last_guard_ns={} last_invoke_ns={} last_trace_ns={} last_total_ns={} avg_precheck_ns={} avg_lookup_ns={} avg_guard_ns={} avg_invoke_ns={} avg_trace_ns={} avg_total_ns={}",
                name,
                params,
                timing.calls,
                precheck_ns,
                lookup_ns,
                guard_ns,
                invoke_ns,
                trace_ns,
                total_ns,
                timing.precheck_ns / calls,
                timing.lookup_ns / calls,
                timing.guard_ns / calls,
                timing.invoke_ns / calls,
                timing.trace_ns / calls,
                timing.total_ns / calls
            );
        }
    });
}

pub(super) fn record_lejit_entry_compiled_invoke_phase_timing(
    name: &str,
    params: u16,
    outcome: &'static str,
    setup_ns: u128,
    call_ns: u128,
    cleanup_ns: u128,
    decode_ns: u128,
    deopt_ns: u128,
    total_ns: u128,
) {
    if !lejit_op_call_phase_timing_enabled() {
        return;
    }
    LEJIT_ENTRY_COMPILED_INVOKE_PHASE_TIMING.with(|timing| {
        let key = format!("{name}/{params}/{outcome}");
        let mut table = timing.borrow_mut();
        let timing = table
            .entry(key)
            .or_insert_with(LejitEntryCompiledInvokePhaseTiming::new);
        timing.calls += 1;
        match outcome {
            "ok" => timing.ok += 1,
            "deopt" => timing.deopt += 1,
            "no-result" => timing.no_result += 1,
            _ => {}
        }
        timing.setup_ns += setup_ns;
        timing.call_ns += call_ns;
        timing.cleanup_ns += cleanup_ns;
        timing.decode_ns += decode_ns;
        timing.deopt_ns += deopt_ns;
        timing.total_ns += total_ns;
        if timing.calls <= 16 || timing.calls.is_power_of_two() {
            let calls = u128::from(timing.calls);
            eprintln!(
                "[lejit-entry-compiled-invoke-phase] name={} params={} outcome={} calls={} ok={} deopt={} no_result={} last_setup_ns={} last_call_ns={} last_cleanup_ns={} last_decode_ns={} last_deopt_ns={} last_total_ns={} avg_setup_ns={} avg_call_ns={} avg_cleanup_ns={} avg_decode_ns={} avg_deopt_ns={} avg_total_ns={}",
                name,
                params,
                outcome,
                timing.calls,
                timing.ok,
                timing.deopt,
                timing.no_result,
                setup_ns,
                call_ns,
                cleanup_ns,
                decode_ns,
                deopt_ns,
                total_ns,
                timing.setup_ns / calls,
                timing.call_ns / calls,
                timing.cleanup_ns / calls,
                timing.decode_ns / calls,
                timing.deopt_ns / calls,
                timing.total_ns / calls
            );
        }
    });
}

pub(super) fn trace_lejit_op_call_admission_refusal(
    rt: &Runtime,
    callee: &Value,
    argc: usize,
    reason: &'static str,
    detail: &str,
) {
    if !lejit_op_call_admission_trace_enabled() {
        return;
    }
    let name = lejit_call_dispatch_name(rt, callee);
    static BY_RECEIVER: OnceLock<Mutex<HashMap<(String, usize, &'static str), u64>>> =
        OnceLock::new();
    if let Ok(mut by_receiver) = BY_RECEIVER
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
    {
        let count = by_receiver
            .entry((name.clone(), argc, reason))
            .and_modify(|count| *count += 1)
            .or_insert(1);
        if *count <= 8 || count.is_power_of_two() {
            eprintln!(
                "[lejit-op-call-admission-refusal-receiver] name={} argc={} reason={} count={} detail={} next=P-LEJIT-V8-WEBTOOLING-PRETTIER-PARSER-BABYLON-OBJECT-UPVALUE-PRELOAD-THROUGHPUT-LIVENESS-2026-10-08",
                name,
                argc,
                reason,
                count,
                detail
            );
        }
    }
    static ROWS: AtomicU64 = AtomicU64::new(0);
    let row = ROWS.fetch_add(1, Ordering::Relaxed) + 1;
    if row <= 32 || row.is_power_of_two() {
        eprintln!(
            "[lejit-op-call-admission-refusal] row={} name={} argc={} reason={} detail={} next=P-PERF-OPCALL-GENERIC-DISPATCH-DIRECT-CALLEE-ADMISSION-2026-08-23",
            row,
            name,
            argc,
            reason,
            detail
        );
    }
}

pub(super) fn trace_lejit_helper_constant_miss(
    helper: &str,
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    proto_ptr: usize,
    prop_name_idx: i64,
) {
    if cruft_env_var("CRUFT_LEJIT_HELPER_CONSTANT_TRACE").is_err() {
        return;
    }
    let constant_kind = u16::try_from(prop_name_idx)
        .ok()
        .and_then(|idx| proto.constants.get(idx))
        .map(|constant| match constant {
            rusty_js_bytecode::constants::Constant::Number(_) => "number",
            rusty_js_bytecode::constants::Constant::BigInt(_) => "bigint",
            rusty_js_bytecode::constants::Constant::String(_) => "string",
            rusty_js_bytecode::constants::Constant::WtfString(_) => "wtf-string",
            rusty_js_bytecode::constants::Constant::Regex { .. } => "regex",
            rusty_js_bytecode::constants::Constant::Function(_) => "function",
            rusty_js_bytecode::constants::Constant::LazyFunction(_) => "lazy-function",
        })
        .unwrap_or("missing");
    eprintln!(
        "[lejit-helper-constant-miss] helper={} current_proto_ptr=0x{:x} proto_params={} bytecode_len={} constants_len={} requested_idx={} constant_kind={}",
        helper,
        proto_ptr,
        proto.params,
        proto.bytecode.len(),
        proto.constants.len(),
        prop_name_idx,
        constant_kind,
    );
}

pub(super) fn record_entry_upvalue_preload_timing(
    name: &str,
    fact_ns: u128,
    cache_ns: u128,
    guard_ns: u128,
    invoke_ns: u128,
    total_ns: u128,
    outcome: &str,
) {
    if !lejit_entry_upvalue_preload_timing_enabled() {
        return;
    }
    ENTRY_UPVALUE_PRELOAD_TIMING.with(|timing| {
        let mut timing = timing.borrow_mut();
        timing.calls += 1;
        match outcome {
            "hit" => timing.hits += 1,
            "deopt" => timing.deopts += 1,
            _ => timing.misses += 1,
        }
        timing.fact_ns += fact_ns;
        timing.cache_ns += cache_ns;
        timing.guard_ns += guard_ns;
        timing.invoke_ns += invoke_ns;
        timing.total_ns += total_ns;
        if timing.calls <= 8 || timing.calls.is_power_of_two() {
            let calls = u128::from(timing.calls);
            eprintln!(
                "[entry-upvalue-timing] name={} calls={} hits={} misses={} deopts={} last_fact_ns={} last_cache_ns={} last_guard_ns={} last_invoke_ns={} last_total_ns={} avg_fact_ns={} avg_cache_ns={} avg_guard_ns={} avg_invoke_ns={} avg_total_ns={} outcome={}",
                name,
                timing.calls,
                timing.hits,
                timing.misses,
                timing.deopts,
                fact_ns,
                cache_ns,
                guard_ns,
                invoke_ns,
                total_ns,
                timing.fact_ns / calls,
                timing.cache_ns / calls,
                timing.guard_ns / calls,
                timing.invoke_ns / calls,
                timing.total_ns / calls,
                outcome
            );
        }
    });
}

pub(super) fn record_entry_direct_candidate_timing(
    name: &str,
    params: u16,
    candidate_ns: u128,
    cache_ns: u128,
    invoke_ns: u128,
    total_ns: u128,
    outcome: &str,
) {
    if !lejit_entry_direct_candidate_timing_enabled() {
        return;
    }
    ENTRY_DIRECT_CANDIDATE_TIMING.with(|timing| {
        let mut timing = timing.borrow_mut();
        timing.calls += 1;
        match outcome {
            "hit" => timing.hits += 1,
            "deopt" => timing.deopts += 1,
            _ => timing.misses += 1,
        }
        timing.candidate_ns += candidate_ns;
        timing.cache_ns += cache_ns;
        timing.invoke_ns += invoke_ns;
        timing.total_ns += total_ns;
        if timing.calls <= 8 || timing.calls.is_power_of_two() {
            let calls = u128::from(timing.calls);
            eprintln!(
                "[entry-direct-candidate-timing] name={} params={} calls={} hits={} misses={} deopts={} last_candidate_ns={} last_cache_ns={} last_invoke_ns={} last_total_ns={} avg_candidate_ns={} avg_cache_ns={} avg_invoke_ns={} avg_total_ns={} outcome={}",
                name,
                params,
                timing.calls,
                timing.hits,
                timing.misses,
                timing.deopts,
                candidate_ns,
                cache_ns,
                invoke_ns,
                total_ns,
                timing.candidate_ns / calls,
                timing.cache_ns / calls,
                timing.invoke_ns / calls,
                timing.total_ns / calls,
                outcome
            );
        }
    });
}

pub(super) fn record_entry_gc_boundary(
    label: &str,
    before_requested: bool,
    before_owner: Option<usize>,
    after_requested: bool,
    after_owner: Option<usize>,
    outcome: &str,
) {
    if !lejit_entry_gc_boundary_trace_enabled() {
        return;
    }
    ENTRY_GC_BOUNDARY_TRACE.with(|trace| {
        let mut trace = trace.borrow_mut();
        trace.calls += 1;
        match outcome {
            "allowed" => trace.allowed += 1,
            "drained" => trace.drained += 1,
            "drain-disabled" => trace.drain_disabled += 1,
            _ => trace.blocked += 1,
        }
        if before_requested {
            trace.before_requested += 1;
        }
        if before_owner.is_some() {
            trace.before_owner += 1;
        }
        if after_requested {
            trace.after_requested += 1;
        }
        if after_owner.is_some() {
            trace.after_owner += 1;
        }
        if trace.calls <= 8 || trace.calls.is_power_of_two() {
            eprintln!(
                "[entry-gc-boundary] label={} calls={} allowed={} drained={} blocked={} drain_disabled={} before_requested={} before_owner={} after_requested={} after_owner={} last_before_requested={} last_before_owner={:?} last_after_requested={} last_after_owner={:?} outcome={}",
                label,
                trace.calls,
                trace.allowed,
                trace.drained,
                trace.blocked,
                trace.drain_disabled,
                trace.before_requested,
                trace.before_owner,
                trace.after_requested,
                trace.after_owner,
                before_requested,
                before_owner,
                after_requested,
                after_owner,
                outcome
            );
        }
    });
}

pub(super) fn record_pre_root_entry_gc_gate(
    allowed: bool,
    collect_requested: bool,
    active_owner_mark: Option<usize>,
) {
    if !lejit_entry_gc_boundary_trace_enabled() {
        return;
    }
    thread_local! {
        static PRE_ROOT_ENTRY_GC_GATE: std::cell::RefCell<(u64, u64, u64, u64)> =
            const { std::cell::RefCell::new((0, 0, 0, 0)) };
    }
    PRE_ROOT_ENTRY_GC_GATE.with(|gate| {
        let mut gate = gate.borrow_mut();
        gate.0 += 1;
        if allowed {
            gate.1 += 1;
        }
        if collect_requested {
            gate.2 += 1;
        }
        if active_owner_mark.is_some() {
            gate.3 += 1;
        }
        if gate.0 <= 8 || gate.0.is_power_of_two() {
            eprintln!(
                "[pre-root-entry-gc-gate] calls={} allowed={} blocked={} collect_requested={} active_owner_mark={} last_allowed={} last_collect_requested={} last_active_owner_mark={:?}",
                gate.0,
                gate.1,
                gate.0 - gate.1,
                gate.2,
                gate.3,
                allowed,
                collect_requested,
                active_owner_mark,
            );
        }
    });
}

pub(super) fn record_buffer_cached_call_phase(
    method: &'static str,
    outcome: &'static str,
    pop_ns: u64,
    guard_ns: u64,
    fast_ns: u64,
    total_ns: u64,
) {
    static CALLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static POP_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static GUARD_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static FAST_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static TOTAL_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let call = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    POP_NS.fetch_add(pop_ns, std::sync::atomic::Ordering::Relaxed);
    GUARD_NS.fetch_add(guard_ns, std::sync::atomic::Ordering::Relaxed);
    FAST_NS.fetch_add(fast_ns, std::sync::atomic::Ordering::Relaxed);
    TOTAL_NS.fetch_add(total_ns, std::sync::atomic::Ordering::Relaxed);
    if call <= 8 || call.is_power_of_two() {
        let avg = |counter: &std::sync::atomic::AtomicU64| {
            counter.load(std::sync::atomic::Ordering::Relaxed) / call
        };
        eprintln!(
            "[buffer-cached-call-phase] calls={} method={} outcome={} avg_pop_ns={} avg_guard_ns={} avg_fast_ns={} avg_total_ns={}",
            call,
            method,
            outcome,
            avg(&POP_NS),
            avg(&GUARD_NS),
            avg(&FAST_NS),
            avg(&TOTAL_NS)
        );
    }
}

pub(super) fn record_buffer_static_call_direct(path: &'static str, argc: usize) {
    static CALLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    if !buffer_static_call_counters_enabled() {
        return;
    }
    let calls = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    if calls <= 8 || calls.is_power_of_two() {
        eprintln!(
            "[buffer-static-call-direct] calls={} path={} argc={}",
            calls, path, argc
        );
    }
}

pub(super) fn interp_call_profile_stack_push() {
    INTERP_CALL_PROFILE_CHILD_STACK.with(|stack| stack.borrow_mut().push(0));
}

pub(super) fn interp_call_profile_stack_finish(total_ns: u128) -> u128 {
    INTERP_CALL_PROFILE_CHILD_STACK.with(|stack| {
        let mut stack = stack.borrow_mut();
        let child_ns = stack.pop().unwrap_or(0);
        if let Some(parent_child_ns) = stack.last_mut() {
            *parent_child_ns += total_ns;
        }
        total_ns.saturating_sub(child_ns)
    })
}

pub(super) fn clear_interp_call_profile_child_stack() {
    INTERP_CALL_PROFILE_CHILD_STACK.with(|stack| stack.borrow_mut().clear());
}

pub(super) fn trace_lejit_destructuring_iter_helper_direct(name: &str, argc: usize, ok: bool) {
    if !lejit_destructuring_iter_helper_direct_trace_enabled() {
        return;
    }
    static CALLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static OK: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static ERR: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let calls = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    if ok {
        OK.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    } else {
        ERR.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    if calls <= 16 || calls.is_power_of_two() {
        eprintln!(
            "[lejit-destr-iter-helper-direct] calls={} name={} argc={} ok={} err={} receiver=P-LEJIT-DESTRUCTURING-ITERATION-ENGINE-HELPER-DIRECT-CALL-ADMISSION-2026-08-26",
            calls,
            name,
            argc,
            OK.load(std::sync::atomic::Ordering::Relaxed),
            ERR.load(std::sync::atomic::Ordering::Relaxed),
        );
    }
}

pub(super) fn trace_lejit_forof_fastnext(
    outcome: &str,
    iter_slot: usize,
    bind_slot: usize,
    idx: usize,
    len: usize,
) {
    if !lejit_forof_fastnext_trace_enabled() {
        return;
    }
    static CALLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let calls = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    if lejit_forof_fastnext_trace_all_enabled() || calls <= 32 || calls.is_power_of_two() {
        eprintln!(
            "[lejit-forof-fastnext] calls={} outcome={} iter_slot={} bind_slot={} idx={} len={}",
            calls, outcome, iter_slot, bind_slot, idx, len
        );
    }
}

pub(super) fn trace_lejit_forof_collection_pair_safepoint(
    phase: &str,
    idx: usize,
    is_map: bool,
    kind: &str,
) {
    if !lejit_forof_fastnext_trace_enabled() {
        return;
    }
    static CALLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let calls = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    if lejit_forof_fastnext_trace_all_enabled() || calls <= 16 || calls.is_power_of_two() {
        eprintln!(
            "[lejit-forof-collection-pair-safepoint] calls={} phase={} idx={} is_map={} kind={} status=2 action=deopt-without-commit pair_bind_slot=6 destructuring_iter_slot=7 key_slot=9 value_slot=10 next=P-LEJIT-FOROF-FASTNEXT-COLLECTION-PAIR-DESTRUCTURING-SAFEPOINT-2026-10-02",
            calls, phase, idx, is_map, kind
        );
    }
}

pub(super) fn record_json_records_direct_materialize(records: u64) {
    if !json_records_direct_materialize_counters_enabled() {
        return;
    }
    static CALLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static RECORDS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let calls = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    let records_total = RECORDS.fetch_add(records, std::sync::atomic::Ordering::Relaxed) + records;
    if calls <= 3 || calls % 250 == 0 {
        eprintln!(
            "[json-records-direct-materialize] calls={} records={}",
            calls, records_total
        );
    }
}

pub(super) fn record_json_records_proto_prefill(objects: u64) {
    if !json_records_proto_prefill_counters_enabled() {
        return;
    }
    static CALLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static OBJECTS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let calls = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    let objects_total = OBJECTS.fetch_add(objects, std::sync::atomic::Ordering::Relaxed) + objects;
    if calls <= 3 || calls % 250 == 0 {
        eprintln!(
            "[json-records-proto-prefill] calls={} objects={}",
            calls, objects_total
        );
    }
}

pub(super) fn record_json_records_tags_materialize() {
    if !json_records_tags_materialize_counters_enabled() {
        return;
    }
    static TAG_ARRAYS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let arrays = TAG_ARRAYS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    if arrays <= 3 || arrays % 30_000 == 0 {
        eprintln!("[json-records-tags-materialize] arrays={}", arrays);
    }
}

pub(super) fn record_json_fused_byte_output(records: u64, selected: u64) {
    if !json_fused_byte_output_counters_enabled() {
        return;
    }
    static CALLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static RECORDS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static SELECTED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let calls = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    let records_total = RECORDS.fetch_add(records, std::sync::atomic::Ordering::Relaxed) + records;
    let selected_total =
        SELECTED.fetch_add(selected, std::sync::atomic::Ordering::Relaxed) + selected;
    if calls <= 3 || calls % 250 == 0 {
        eprintln!(
            "[json-fused-byte-output] calls={} records={} selected={}",
            calls, records_total, selected_total
        );
    }
}

pub(super) fn record_json_parse_transform_fused_phase(records: u64, selected: u64) {
    if !json_parse_transform_fused_phase_counters_enabled() {
        return;
    }
    static CALLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static RECORDS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static SELECTED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let calls = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    let records_total = RECORDS.fetch_add(records, std::sync::atomic::Ordering::Relaxed) + records;
    let selected_total =
        SELECTED.fetch_add(selected, std::sync::atomic::Ordering::Relaxed) + selected;
    if calls <= 3 || calls % 250 == 0 {
        eprintln!(
            "[json-parse-transform-fused-phase] calls={} records={} selected={}",
            calls, records_total, selected_total
        );
    }
}

pub(super) fn record_json_parse_call_boundary_ns(
    roots_ns: u128,
    inner_ns: u128,
    total_ns: u128,
    ok: bool,
) {
    if !json_parse_call_boundary_counters_enabled() {
        return;
    }
    static CALLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static OK: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static ERR: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static ROOTS_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static INNER_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static TOTAL_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let calls = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    if ok {
        OK.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    } else {
        ERR.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    let roots_total =
        ROOTS_NS.fetch_add(roots_ns as u64, std::sync::atomic::Ordering::Relaxed) + roots_ns as u64;
    let inner_total =
        INNER_NS.fetch_add(inner_ns as u64, std::sync::atomic::Ordering::Relaxed) + inner_ns as u64;
    let total_total =
        TOTAL_NS.fetch_add(total_ns as u64, std::sync::atomic::Ordering::Relaxed) + total_ns as u64;
    if calls <= 3 || calls % 250 == 0 {
        eprintln!(
            "[json-parse-call-boundary] calls={} ok={} err={} avg_roots_ns={} avg_inner_ns={} avg_total_ns={}",
            calls,
            OK.load(std::sync::atomic::Ordering::Relaxed),
            ERR.load(std::sync::atomic::Ordering::Relaxed),
            roots_total / calls,
            inner_total / calls,
            total_total / calls
        );
    }
}

pub(super) fn record_json_parse_native_boundary_ns(
    setup_ns: u128,
    call_ns: u128,
    restore_ns: u128,
    total_ns: u128,
    ok: bool,
) {
    if !json_parse_call_boundary_counters_enabled() {
        return;
    }
    static CALLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static OK: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static ERR: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static SETUP_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static CALL_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static RESTORE_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static TOTAL_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let calls = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    if ok {
        OK.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    } else {
        ERR.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    let setup_total =
        SETUP_NS.fetch_add(setup_ns as u64, std::sync::atomic::Ordering::Relaxed) + setup_ns as u64;
    let call_total =
        CALL_NS.fetch_add(call_ns as u64, std::sync::atomic::Ordering::Relaxed) + call_ns as u64;
    let restore_total = RESTORE_NS
        .fetch_add(restore_ns as u64, std::sync::atomic::Ordering::Relaxed)
        + restore_ns as u64;
    let total_total =
        TOTAL_NS.fetch_add(total_ns as u64, std::sync::atomic::Ordering::Relaxed) + total_ns as u64;
    if calls <= 3 || calls % 250 == 0 {
        eprintln!(
            "[json-parse-native-boundary] calls={} ok={} err={} avg_setup_ns={} avg_call_ns={} avg_restore_ns={} avg_total_ns={}",
            calls,
            OK.load(std::sync::atomic::Ordering::Relaxed),
            ERR.load(std::sync::atomic::Ordering::Relaxed),
            setup_total / calls,
            call_total / calls,
            restore_total / calls,
            total_total / calls
        );
    }
}

pub(super) fn record_json_parse_via_phase_ns(
    text_ns: u128,
    reviver_ns: u128,
    fast_ns: u128,
    generic_ns: u128,
    reviver_walk_ns: u128,
    total_ns: u128,
) {
    if !json_parse_via_phase_counters_enabled() {
        return;
    }
    static CALLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static TEXT_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static REVIVER_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static FAST_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static GENERIC_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static REVIVER_WALK_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static TOTAL_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let calls = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    let text_total =
        TEXT_NS.fetch_add(text_ns as u64, std::sync::atomic::Ordering::Relaxed) + text_ns as u64;
    let reviver_total = REVIVER_NS
        .fetch_add(reviver_ns as u64, std::sync::atomic::Ordering::Relaxed)
        + reviver_ns as u64;
    let fast_total =
        FAST_NS.fetch_add(fast_ns as u64, std::sync::atomic::Ordering::Relaxed) + fast_ns as u64;
    let generic_total = GENERIC_NS
        .fetch_add(generic_ns as u64, std::sync::atomic::Ordering::Relaxed)
        + generic_ns as u64;
    let reviver_walk_total = REVIVER_WALK_NS
        .fetch_add(reviver_walk_ns as u64, std::sync::atomic::Ordering::Relaxed)
        + reviver_walk_ns as u64;
    let total_total =
        TOTAL_NS.fetch_add(total_ns as u64, std::sync::atomic::Ordering::Relaxed) + total_ns as u64;
    if calls <= 3 || calls % 250 == 0 {
        eprintln!(
            "[json-parse-via-phase] calls={} avg_text_ns={} avg_reviver_ns={} avg_fast_ns={} avg_generic_ns={} avg_reviver_walk_ns={} avg_total_ns={}",
            calls,
            text_total / calls,
            reviver_total / calls,
            fast_total / calls,
            generic_total / calls,
            reviver_walk_total / calls,
            total_total / calls
        );
    }
}

pub(super) fn record_json_records_parse_total_ns(ns: u128, records: u64) {
    if !json_records_phase_counters_enabled() {
        return;
    }
    static CALLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static RECORDS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static TOTAL_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let calls = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    let records_total = RECORDS.fetch_add(records, std::sync::atomic::Ordering::Relaxed) + records;
    let total_ns = TOTAL_NS.fetch_add(ns as u64, std::sync::atomic::Ordering::Relaxed) + ns as u64;
    if calls <= 3 || calls % 250 == 0 {
        eprintln!(
            "[json-records-phase] calls={} records={} avg_parse_total_ns={} avg_records_per_call={}",
            calls,
            records_total,
            total_ns / calls,
            records_total / calls
        );
    }
}

pub(super) fn record_json_records_stringify_total_ns(ns: u128, records: u64, bytes: u64) {
    if !json_records_phase_counters_enabled() {
        return;
    }
    static CALLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static RECORDS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static BYTES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static TOTAL_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let calls = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    let records_total = RECORDS.fetch_add(records, std::sync::atomic::Ordering::Relaxed) + records;
    let bytes_total = BYTES.fetch_add(bytes, std::sync::atomic::Ordering::Relaxed) + bytes;
    let total_ns = TOTAL_NS.fetch_add(ns as u64, std::sync::atomic::Ordering::Relaxed) + ns as u64;
    if calls <= 3 || calls % 250 == 0 {
        eprintln!(
            "[json-records-stringify-phase] calls={} records={} bytes={} avg_stringify_total_ns={} avg_records_per_call={} avg_bytes_per_call={}",
            calls,
            records_total,
            bytes_total,
            total_ns / calls,
            records_total / calls,
            bytes_total / calls
        );
    }
}

pub(super) fn record_json_stringify_phase_ns(setup_ns: u128, serialize_ns: u128, total_ns: u128) {
    if !json_stringify_phase_counters_enabled() {
        return;
    }
    static CALLS: AtomicU64 = AtomicU64::new(0);
    static SETUP_NS: AtomicU64 = AtomicU64::new(0);
    static SERIALIZE_NS: AtomicU64 = AtomicU64::new(0);
    static TOTAL_NS: AtomicU64 = AtomicU64::new(0);
    let calls = CALLS.fetch_add(1, Ordering::Relaxed) + 1;
    let setup_total = SETUP_NS.fetch_add(setup_ns as u64, Ordering::Relaxed) + setup_ns as u64;
    let serialize_total =
        SERIALIZE_NS.fetch_add(serialize_ns as u64, Ordering::Relaxed) + serialize_ns as u64;
    let total = TOTAL_NS.fetch_add(total_ns as u64, Ordering::Relaxed) + total_ns as u64;
    if calls <= 3 || calls.is_power_of_two() {
        eprintln!(
            "[json-stringify-phase] calls={calls} avg_setup_ns={} avg_serialize_ns={} avg_total_ns={}",
            setup_total / calls,
            serialize_total / calls,
            total / calls,
        );
    }
}

pub(super) fn record_json_stringify_compound_phase_ns(is_array: bool, ns: u128) {
    if !json_stringify_phase_counters_enabled() {
        return;
    }
    static ARRAY_CALLS: AtomicU64 = AtomicU64::new(0);
    static ARRAY_NS: AtomicU64 = AtomicU64::new(0);
    static OBJECT_CALLS: AtomicU64 = AtomicU64::new(0);
    static OBJECT_NS: AtomicU64 = AtomicU64::new(0);
    let (calls, total) = if is_array {
        let calls = ARRAY_CALLS.fetch_add(1, Ordering::Relaxed) + 1;
        let total = ARRAY_NS.fetch_add(ns as u64, Ordering::Relaxed) + ns as u64;
        (calls, total)
    } else {
        let calls = OBJECT_CALLS.fetch_add(1, Ordering::Relaxed) + 1;
        let total = OBJECT_NS.fetch_add(ns as u64, Ordering::Relaxed) + ns as u64;
        (calls, total)
    };
    if calls <= 3 || calls.is_power_of_two() {
        let kind = if is_array { "array" } else { "object" };
        eprintln!(
            "[json-stringify-compound-phase] kind={kind} calls={calls} avg_total_ns={}",
            total / calls,
        );
    }
}

pub(super) fn record_json_stringify_object_materialization_ns(
    properties: u64,
    fragments_ns: u128,
    body_ns: u128,
) {
    if !json_stringify_phase_counters_enabled() {
        return;
    }
    static CALLS: AtomicU64 = AtomicU64::new(0);
    static PROPERTIES: AtomicU64 = AtomicU64::new(0);
    static FRAGMENTS_NS: AtomicU64 = AtomicU64::new(0);
    static BODY_NS: AtomicU64 = AtomicU64::new(0);
    let calls = CALLS.fetch_add(1, Ordering::Relaxed) + 1;
    let property_total = PROPERTIES.fetch_add(properties, Ordering::Relaxed) + properties;
    let fragments_total =
        FRAGMENTS_NS.fetch_add(fragments_ns as u64, Ordering::Relaxed) + fragments_ns as u64;
    let body_total = BODY_NS.fetch_add(body_ns as u64, Ordering::Relaxed) + body_ns as u64;
    if calls <= 3 || calls.is_power_of_two() {
        eprintln!(
            "[json-stringify-object-materialization] calls={calls} avg_properties={} avg_fragments_ns={} avg_body_ns={}",
            property_total / calls,
            fragments_total / calls,
            body_total / calls,
        );
    }
}

pub(super) fn record_json_stringify_object_property_phase_ns(
    keys: u64,
    fragments: u64,
    enumeration_ns: u128,
    serialize_ns: u128,
    quote_fragment_ns: u128,
) {
    if !json_stringify_phase_counters_enabled() {
        return;
    }
    static CALLS: AtomicU64 = AtomicU64::new(0);
    static KEYS: AtomicU64 = AtomicU64::new(0);
    static FRAGMENTS: AtomicU64 = AtomicU64::new(0);
    static ENUMERATION_NS: AtomicU64 = AtomicU64::new(0);
    static SERIALIZE_NS: AtomicU64 = AtomicU64::new(0);
    static QUOTE_FRAGMENT_NS: AtomicU64 = AtomicU64::new(0);
    let calls = CALLS.fetch_add(1, Ordering::Relaxed) + 1;
    let keys_total = KEYS.fetch_add(keys, Ordering::Relaxed) + keys;
    let fragments_total = FRAGMENTS.fetch_add(fragments, Ordering::Relaxed) + fragments;
    let enumeration_total =
        ENUMERATION_NS.fetch_add(enumeration_ns as u64, Ordering::Relaxed) + enumeration_ns as u64;
    let serialize_total =
        SERIALIZE_NS.fetch_add(serialize_ns as u64, Ordering::Relaxed) + serialize_ns as u64;
    let quote_fragment_total = QUOTE_FRAGMENT_NS
        .fetch_add(quote_fragment_ns as u64, Ordering::Relaxed)
        + quote_fragment_ns as u64;
    if calls <= 3 || calls.is_power_of_two() {
        eprintln!(
            "[json-stringify-object-property-phase] calls={calls} avg_keys={} avg_fragments={} avg_enumeration_ns={} avg_serialize_ns={} avg_quote_fragment_ns={}",
            keys_total / calls,
            fragments_total / calls,
            enumeration_total / calls,
            serialize_total / calls,
            quote_fragment_total / calls,
        );
    }
}

pub(super) fn record_json_serialize_value_kind_ns(kind: &'static str, ns: u128) {
    if !json_stringify_phase_counters_enabled() {
        return;
    }
    static STRING_CALLS: AtomicU64 = AtomicU64::new(0);
    static STRING_NS: AtomicU64 = AtomicU64::new(0);
    static NUMBER_CALLS: AtomicU64 = AtomicU64::new(0);
    static NUMBER_NS: AtomicU64 = AtomicU64::new(0);
    static COMPOUND_CALLS: AtomicU64 = AtomicU64::new(0);
    static COMPOUND_NS: AtomicU64 = AtomicU64::new(0);
    let (calls, total) = match kind {
        "string" => (
            STRING_CALLS.fetch_add(1, Ordering::Relaxed) + 1,
            STRING_NS.fetch_add(ns as u64, Ordering::Relaxed) + ns as u64,
        ),
        "number" => (
            NUMBER_CALLS.fetch_add(1, Ordering::Relaxed) + 1,
            NUMBER_NS.fetch_add(ns as u64, Ordering::Relaxed) + ns as u64,
        ),
        "compound" => (
            COMPOUND_CALLS.fetch_add(1, Ordering::Relaxed) + 1,
            COMPOUND_NS.fetch_add(ns as u64, Ordering::Relaxed) + ns as u64,
        ),
        _ => return,
    };
    if calls <= 3 || calls.is_power_of_two() {
        eprintln!(
            "[json-serialize-value-kind] kind={kind} calls={calls} avg_ns={}",
            total / calls,
        );
    }
}

pub(super) fn record_json_child_property_kind_ns(kind: &'static str, ns: u128) {
    if !json_stringify_phase_counters_enabled() {
        return;
    }
    static NULL_CALLS: AtomicU64 = AtomicU64::new(0);
    static NULL_NS: AtomicU64 = AtomicU64::new(0);
    static BOOLEAN_CALLS: AtomicU64 = AtomicU64::new(0);
    static BOOLEAN_NS: AtomicU64 = AtomicU64::new(0);
    static STRING_CALLS: AtomicU64 = AtomicU64::new(0);
    static STRING_NS: AtomicU64 = AtomicU64::new(0);
    static NUMBER_CALLS: AtomicU64 = AtomicU64::new(0);
    static NUMBER_NS: AtomicU64 = AtomicU64::new(0);
    static BIGINT_CALLS: AtomicU64 = AtomicU64::new(0);
    static BIGINT_NS: AtomicU64 = AtomicU64::new(0);
    static COMPOUND_CALLS: AtomicU64 = AtomicU64::new(0);
    static COMPOUND_NS: AtomicU64 = AtomicU64::new(0);
    static OMITTED_CALLS: AtomicU64 = AtomicU64::new(0);
    static OMITTED_NS: AtomicU64 = AtomicU64::new(0);
    let (calls, total) = match kind {
        "null" => (&NULL_CALLS, &NULL_NS),
        "boolean" => (&BOOLEAN_CALLS, &BOOLEAN_NS),
        "string" => (&STRING_CALLS, &STRING_NS),
        "number" => (&NUMBER_CALLS, &NUMBER_NS),
        "bigint" => (&BIGINT_CALLS, &BIGINT_NS),
        "compound" => (&COMPOUND_CALLS, &COMPOUND_NS),
        "omitted" => (&OMITTED_CALLS, &OMITTED_NS),
        _ => return,
    };
    let calls = calls.fetch_add(1, Ordering::Relaxed) + 1;
    let total = total.fetch_add(ns as u64, Ordering::Relaxed) + ns as u64;
    if calls <= 3 || calls.is_power_of_two() {
        eprintln!(
            "[json-child-property-kind] kind={kind} calls={calls} avg_ns={}",
            total / calls,
        );
    }
}

pub(super) fn record_json_child_compound_boundary_ns(prepare_ns: u128, descent_ns: u128) {
    if !json_stringify_phase_counters_enabled() {
        return;
    }
    static CALLS: AtomicU64 = AtomicU64::new(0);
    static PREPARE_NS: AtomicU64 = AtomicU64::new(0);
    static DESCENT_NS: AtomicU64 = AtomicU64::new(0);
    let calls = CALLS.fetch_add(1, Ordering::Relaxed) + 1;
    let prepare = PREPARE_NS.fetch_add(prepare_ns as u64, Ordering::Relaxed) + prepare_ns as u64;
    let descent = DESCENT_NS.fetch_add(descent_ns as u64, Ordering::Relaxed) + descent_ns as u64;
    if calls <= 3 || calls.is_power_of_two() {
        eprintln!(
            "[json-child-compound-boundary] calls={calls} avg_prepare_ns={} avg_descent_ns={}",
            prepare / calls,
            descent / calls,
        );
    }
}

pub(super) fn record_json_serialize_semantic_phase_ns(kind: &'static str, ns: u128) {
    if !json_stringify_phase_counters_enabled() {
        return;
    }
    static GET_CALLS: AtomicU64 = AtomicU64::new(0);
    static GET_NS: AtomicU64 = AtomicU64::new(0);
    static TO_JSON_CALLS: AtomicU64 = AtomicU64::new(0);
    static TO_JSON_NS: AtomicU64 = AtomicU64::new(0);
    static REPLACER_CALLS: AtomicU64 = AtomicU64::new(0);
    static REPLACER_NS: AtomicU64 = AtomicU64::new(0);
    static UNWRAP_CALLS: AtomicU64 = AtomicU64::new(0);
    static UNWRAP_NS: AtomicU64 = AtomicU64::new(0);
    let (calls, total) = match kind {
        "get" => (&GET_CALLS, &GET_NS),
        "to_json" => (&TO_JSON_CALLS, &TO_JSON_NS),
        "replacer" => (&REPLACER_CALLS, &REPLACER_NS),
        "unwrap" => (&UNWRAP_CALLS, &UNWRAP_NS),
        _ => return,
    };
    let calls = calls.fetch_add(1, Ordering::Relaxed) + 1;
    let total = total.fetch_add(ns as u64, Ordering::Relaxed) + ns as u64;
    if calls <= 3 || calls.is_power_of_two() {
        eprintln!(
            "[json-serialize-semantic-phase] kind={kind} calls={calls} avg_ns={}",
            total / calls
        );
    }
}

pub(super) fn record_json_compound_descent_phase_ns(
    is_array: bool,
    total_ns: u128,
    child_serialize_ns: u128,
) {
    if !json_stringify_phase_counters_enabled() {
        return;
    }
    static ARRAY_CALLS: AtomicU64 = AtomicU64::new(0);
    static ARRAY_TOTAL_NS: AtomicU64 = AtomicU64::new(0);
    static ARRAY_CHILD_NS: AtomicU64 = AtomicU64::new(0);
    static OBJECT_CALLS: AtomicU64 = AtomicU64::new(0);
    static OBJECT_TOTAL_NS: AtomicU64 = AtomicU64::new(0);
    static OBJECT_CHILD_NS: AtomicU64 = AtomicU64::new(0);
    let (calls, total, child) = if is_array {
        (&ARRAY_CALLS, &ARRAY_TOTAL_NS, &ARRAY_CHILD_NS)
    } else {
        (&OBJECT_CALLS, &OBJECT_TOTAL_NS, &OBJECT_CHILD_NS)
    };
    let calls = calls.fetch_add(1, Ordering::Relaxed) + 1;
    let total = total.fetch_add(total_ns as u64, Ordering::Relaxed) + total_ns as u64;
    let child =
        child.fetch_add(child_serialize_ns as u64, Ordering::Relaxed) + child_serialize_ns as u64;
    if calls <= 3 || calls.is_power_of_two() {
        let total_avg = total / calls;
        let child_avg = child / calls;
        eprintln!(
            "[json-compound-descent-phase] kind={} calls={calls} avg_total_ns={total_avg} avg_child_serialize_ns={child_avg} avg_own_ns={}",
            if is_array { "array" } else { "object" },
            total_avg.saturating_sub(child_avg),
        );
    }
}

pub(super) fn record_json_records_generation_total_ns(ns: u128, records: u64) {
    if !json_records_phase_counters_enabled() {
        return;
    }
    static CALLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static RECORDS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static TOTAL_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let calls = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    let records_total = RECORDS.fetch_add(records, std::sync::atomic::Ordering::Relaxed) + records;
    let total_ns = TOTAL_NS.fetch_add(ns as u64, std::sync::atomic::Ordering::Relaxed) + ns as u64;
    if calls <= 3 || calls % 250 == 0 {
        eprintln!(
            "[json-records-generation-phase] calls={} records={} avg_generation_total_ns={} avg_records_per_call={}",
            calls,
            records_total,
            total_ns / calls,
            records_total / calls
        );
    }
}

pub(super) fn record_json_records_record_phase_ns(
    scalar_ns: u128,
    tags_ns: u128,
    meta_ns: u128,
    record_ns: u128,
) {
    if !json_records_phase_counters_enabled() {
        return;
    }
    static RECORDS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static SCALAR_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static TAGS_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static META_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static RECORD_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let records = RECORDS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    let scalar_total = SCALAR_NS.fetch_add(scalar_ns as u64, std::sync::atomic::Ordering::Relaxed)
        + scalar_ns as u64;
    let tags_total =
        TAGS_NS.fetch_add(tags_ns as u64, std::sync::atomic::Ordering::Relaxed) + tags_ns as u64;
    let meta_total =
        META_NS.fetch_add(meta_ns as u64, std::sync::atomic::Ordering::Relaxed) + meta_ns as u64;
    let record_total = RECORD_NS.fetch_add(record_ns as u64, std::sync::atomic::Ordering::Relaxed)
        + record_ns as u64;
    if records <= 3 || records % 5_000 == 0 {
        eprintln!(
            "[json-records-record-phase] records={} avg_scalar_ns={} avg_tags_ns={} avg_meta_ns={} avg_record_ns={}",
            records,
            scalar_total / records,
            tags_total / records,
            meta_total / records,
            record_total / records
        );
    }
}

pub(super) fn record_json_sampled_fnv_string_walk(ns: u128, len: u64, rows: u64, step: u64) {
    if !json_sampled_owner_counters_enabled() {
        return;
    }
    static CALLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static LEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static ROWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static STEP: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static TOTAL_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let calls = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    let len_total = LEN.fetch_add(len, std::sync::atomic::Ordering::Relaxed) + len;
    let rows_total = ROWS.fetch_add(rows, std::sync::atomic::Ordering::Relaxed) + rows;
    let step_total = STEP.fetch_add(step, std::sync::atomic::Ordering::Relaxed) + step;
    let ns_total = TOTAL_NS.fetch_add(ns as u64, std::sync::atomic::Ordering::Relaxed) + ns as u64;
    if calls <= 3 || calls % 250 == 0 {
        eprintln!(
            "[json-sampled-fnv-string-walk] calls={} avg_len={} avg_rows={} avg_step={} avg_total_ns={}",
            calls,
            len_total / calls,
            rows_total / calls,
            step_total / calls,
            ns_total / calls
        );
    }
}

pub(super) fn record_json_sampled_record_array_snapshot(
    ns: u128,
    records: u64,
    json_len: u64,
    samples: u64,
) {
    if !json_sampled_owner_counters_enabled() {
        return;
    }
    static CALLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static RECORDS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static JSON_LEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static SAMPLES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static TOTAL_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let calls = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    let records_total = RECORDS.fetch_add(records, std::sync::atomic::Ordering::Relaxed) + records;
    let len_total = JSON_LEN.fetch_add(json_len, std::sync::atomic::Ordering::Relaxed) + json_len;
    let samples_total = SAMPLES.fetch_add(samples, std::sync::atomic::Ordering::Relaxed) + samples;
    let ns_total = TOTAL_NS.fetch_add(ns as u64, std::sync::atomic::Ordering::Relaxed) + ns as u64;
    if calls <= 3 || calls % 250 == 0 {
        eprintln!(
            "[json-sampled-record-array-snapshot] calls={} avg_records={} avg_json_len={} avg_samples={} avg_total_ns={}",
            calls,
            records_total / calls,
            len_total / calls,
            samples_total / calls,
            ns_total / calls
        );
    }
}

pub(super) static LEJIT_FANNKUCH_WRITEBACK_SUMMARY_ROWS: AtomicU64 = AtomicU64::new(0);
pub(super) static LEJIT_FANNKUCH_WRITEBACK_SUMMARY_FRAME_SLOTS: AtomicU64 = AtomicU64::new(0);
pub(super) static LEJIT_FANNKUCH_WRITEBACK_SUMMARY_CHANGED_SLOTS: AtomicU64 = AtomicU64::new(0);
pub(super) static LEJIT_FANNKUCH_WRITEBACK_SUMMARY_STOREBACK_SLOTS: AtomicU64 = AtomicU64::new(0);
pub(super) static LEJIT_FANNKUCH_WRITEBACK_SUMMARY_CHANGED_STOREBACK_SLOTS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static LEJIT_FANNKUCH_ENVELOPE_SUMMARY_ROWS: AtomicU64 = AtomicU64::new(0);
pub(super) static LEJIT_FANNKUCH_ENVELOPE_SUMMARY_SNAPSHOT_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static LEJIT_FANNKUCH_ENVELOPE_SUMMARY_FRAME_PAYLOAD_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static LEJIT_FANNKUCH_ENVELOPE_SUMMARY_SNAPSHOT_SLOTS: AtomicU64 = AtomicU64::new(0);
pub(super) static LEJIT_FANNKUCH_ENVELOPE_SUMMARY_FRAME_PAYLOAD_SLOTS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static LEJIT_FANNKUCH_ENVELOPE_SUMMARY_MIN_FACT_SLOTS: AtomicU64 = AtomicU64::new(0);
pub(super) static LEJIT_FANNKUCH_ENVELOPE_SUMMARY_STABLE_OVERLAY_SLOTS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static LEJIT_FANNKUCH_FRAME_PAYLOAD_FOOTPRINT_ROWS: AtomicU64 = AtomicU64::new(0);
pub(super) static LEJIT_FANNKUCH_DIRECT_CONTINUATION_CANDIDATE_SITE314_FIRES: AtomicUsize =
    AtomicUsize::new(0);
pub(super) static LEJIT_FANNKUCH_DIRECT_CONTINUATION_CANDIDATE_SITE721_FIRES: AtomicUsize =
    AtomicUsize::new(0);
pub(super) static LEJIT_FANNKUCH_CONTINUATION_COORDINATE_SITE314_FIRES: AtomicUsize =
    AtomicUsize::new(0);
pub(super) static LEJIT_FANNKUCH_CONTINUATION_COORDINATE_SITE721_FIRES: AtomicUsize =
    AtomicUsize::new(0);
pub(super) static LEJIT_FANNKUCH_LOOP_TRIP_OWNER_SITE314_FIRES: AtomicUsize = AtomicUsize::new(0);
pub(super) static LEJIT_FANNKUCH_LOOP_TRIP_OWNER_SITE721_FIRES: AtomicUsize = AtomicUsize::new(0);

pub(super) fn trace_entry_numeric_captured_state_storeback_normalized_suffix_terminal_deopt_trip_harness(
    probe: &EntryNumericCapturedStateProbe,
    contract: &rusty_js_jit::OsrScalarStorebackContract,
    stable_probe: &EntryStablePreloadProbe,
) {
    let scanner_terminal_default_policy =
        cruft_env_var("CRUFT_LEJIT_SCANNER_TERMINAL_DEFAULT_POLICY")
            .map(|value| value == "1" || value.eq_ignore_ascii_case("true"))
            .unwrap_or(false);
    if cruft_env_var("CRUFT_LEJIT_SITE182_TERMINAL_DEOPT_CONSUMER_PROBE").is_err()
        && !scanner_terminal_default_policy
    {
        return;
    }
    let Some(elided_contract) =
        entry_numeric_captured_state_storeback_prefix_owned_elided_contract(probe, contract)
    else {
        eprintln!(
            "[scanner-normalized-suffix-terminal-deopt-trip-harness] status=missing-elided-contract terminal_probe_armed=true invoked=false next=derive-prefix-owned-payload-elision-before-terminal-trip-harness"
        );
        return;
    };
    let (normalized_proto, exit_table, source_entry_pc) =
        match entry_numeric_captured_state_normalized_suffix_proto(probe) {
            Ok(value) => value,
            Err(err) => {
                eprintln!(
                    "[scanner-normalized-suffix-terminal-deopt-trip-harness] status=missing-normalized-proto reason={err} terminal_probe_armed=true invoked=false next=derive-normalized-suffix-proto-before-terminal-trip-harness"
                );
                return;
            }
        };
    match rusty_js_jit::compile_function_osr_mixed_scalar_storeback(
        &normalized_proto,
        &[],
        &elided_contract,
        &stable_probe.stable_callee_preloads,
        &stable_probe.stable_host_global_preloads,
        &[],
        &probe.object_specs,
        &probe.numeric_specs,
        &probe.string_specs,
    ) {
        Ok(compiled) => {
            let resume_sample: Vec<String> = compiled
                .deopt_sites
                .iter()
                .enumerate()
                .take(8)
                .map(|(site_id, site)| {
                    format!(
                        "{}:{}->{}",
                        site_id,
                        site.resume_pc,
                        site.resume_pc.saturating_add(source_entry_pc as u32)
                    )
                })
                .collect();
            eprintln!(
                "[scanner-normalized-suffix-terminal-deopt-trip-harness] status=not-invoked terminal_probe_armed=true focused_entry_probe=compile-remap-only callsite=try_site182_terminal_body_direct_stub callsite_observed=false source_entry_pc={} normalized_byte_len={} deopt_sites={} exit_count={} resume_remap_sample={:?} reason=focused-scanner-entry-probe-does-not-install-or-invoke-terminal-bridge next=derive-scanner-terminal-bridge-invocation-admission",
                source_entry_pc,
                normalized_proto.bytecode.len(),
                compiled.deopt_sites.len(),
                exit_table.len(),
                resume_sample
            );
            eprintln!(
                "[scanner-normalized-suffix-terminal-bridge-invocation-admission] status=refused refused=missing-runtime-frame-owner terminal_probe_armed=true invoked=false source_entry_pc={} source_end_pc={} normalized_byte_len={} invoke_kind=generic-mixed-scalar-return deopt_sites={} payload_slots={:?} i64_payload_slots={:?} object_payload_slots={:?} storeback_slots={:?} callsite=try_site182_terminal_body_direct_stub runtime_frame_owner=missing osr_cache_site=none installer=site135-site182-frame-bound-only next=derive-scanner-normalized-suffix-runtime-frame-owner-and-bridge-installer",
                source_entry_pc,
                source_entry_pc + normalized_proto.bytecode.len(),
                normalized_proto.bytecode.len(),
                compiled.deopt_sites.len(),
                elided_contract.payload_slots,
                elided_contract.i64_payload_slots,
                elided_contract.object_payload_slots,
                compiled.osr_storeback_slots,
            );
            let source_end_pc = source_entry_pc + normalized_proto.bytecode.len();
            eprintln!(
                "[scanner-normalized-suffix-runtime-frame-owner-bridge-installer] status=refused refused=preframe-owner-not-materialized terminal_probe_armed=true runtime_frame_owner=missing owner_phase=call_function-preframe proto_bytecode_len={} source_entry_pc={} source_end_pc={} normalized_byte_len={} osr_cache_sites=[] bridge_install_status=missing scanner_bridge_memo_key=none invoke_kind=generic-mixed-scalar-return deopt_sites={} payload_slots={:?} storeback_slots={:?} next=derive-scanner-function-entry-frame-owner-install-point",
                probe.proto.bytecode.len(),
                source_entry_pc,
                source_end_pc,
                normalized_proto.bytecode.len(),
                compiled.deopt_sites.len(),
                elided_contract.payload_slots,
                compiled.osr_storeback_slots,
            );
            eprintln!(
                "[scanner-normalized-suffix-function-entry-frame-install-point] status=refused refused=focused-probe-does-not-observe-live-frame terminal_probe_armed=true runtime_frame_owner=missing owner_phase=compile-probe-only frame_install_point_observed=false source_entry_pc={} source_end_pc={} normalized_byte_len={} bridge_install_status=missing scanner_bridge_memo_key=none invoke_kind=generic-mixed-scalar-return payload_slots={:?} storeback_slots={:?} next=derive-scanner-live-function-entry-frame-owner-witness",
                source_entry_pc,
                source_end_pc,
                normalized_proto.bytecode.len(),
                elided_contract.payload_slots,
                compiled.osr_storeback_slots,
            );
        }
        Err(err) => eprintln!(
            "[scanner-normalized-suffix-terminal-deopt-trip-harness] status=compile-err reason={err} terminal_probe_armed=true source_entry_pc={} normalized_byte_len={} exit_count={} invoked=false next=derive-normalized-suffix-compile-before-terminal-trip-harness",
            source_entry_pc,
            normalized_proto.bytecode.len(),
            exit_table.len()
        ),
    }
}

pub(super) fn lejit_entry_trace_proto_shape(proto: &rusty_js_bytecode::FunctionProto) -> String {
    let locals = proto
        .locals
        .iter()
        .enumerate()
        .map(|(slot, local)| format!("{slot}:{}", local.name))
        .collect::<Vec<_>>()
        .join(",");
    let upvalues = proto
        .upvalues
        .iter()
        .enumerate()
        .map(|(slot, upvalue)| format!("{slot}:{}:{:?}", upvalue.name, upvalue.source))
        .collect::<Vec<_>>()
        .join(",");
    let mut ops = Vec::new();
    let mut pc = 0usize;
    let op_limit = std::env::var("CRUFT_LEJIT_TRACE_PROTO_OP_LIMIT")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .filter(|limit| *limit > 0)
        .unwrap_or(32);
    while pc < proto.bytecode.len() && ops.len() < op_limit {
        let op_pc = pc;
        let Some(op) = op_from_byte(proto.bytecode[pc]) else {
            ops.push(format!("{op_pc}:<invalid 0x{:02x}>", proto.bytecode[pc]));
            break;
        };
        pc += 1;
        let operand = match op.operand_size() {
            0 => String::new(),
            1 if pc < proto.bytecode.len() => {
                let value = proto.bytecode[pc];
                pc += 1;
                format!(" {value}")
            }
            2 if pc + 1 < proto.bytecode.len() => {
                let value = decode_u16(&proto.bytecode, pc);
                pc += 2;
                format!(" {value}")
            }
            4 if pc + 3 < proto.bytecode.len() => {
                let value = if matches!(op, Op::PushI32) {
                    decode_i32(&proto.bytecode, pc)
                } else {
                    i32::from_le_bytes([
                        proto.bytecode[pc],
                        proto.bytecode[pc + 1],
                        proto.bytecode[pc + 2],
                        proto.bytecode[pc + 3],
                    ])
                };
                pc += 4;
                format!(" {value}")
            }
            size => {
                ops.push(format!("{op_pc}:{op:?} <truncated operand size={size}>"));
                break;
            }
        };
        ops.push(format!("{op_pc}:{op:?}{operand}"));
    }
    if pc < proto.bytecode.len() {
        ops.push(format!("...+{}b", proto.bytecode.len() - pc));
    }
    format!(
        "locals=[{}] upvalues=[{}] ops=[{}]",
        locals,
        upvalues,
        ops.join("; ")
    )
}

pub(super) fn lejit_entry_token_value_store_context(
    closure: &crate::value::ClosureInternals,
    proto: &rusty_js_bytecode::FunctionProto,
) -> String {
    let Some(token_value_slot) = closure
        .proto
        .upvalues
        .iter()
        .position(|desc| desc.name == "tokenValue")
    else {
        return "tokenValue-slot=missing".to_string();
    };
    let mut decoded = Vec::new();
    let mut pc = 0usize;
    while pc < proto.bytecode.len() {
        let op_pc = pc;
        let Some(op) = op_from_byte(proto.bytecode[pc]) else {
            decoded.push((op_pc, format!("<invalid 0x{:02x}>", proto.bytecode[pc])));
            break;
        };
        pc += 1;
        let operand_start = pc;
        let Some(operand_end) = pc.checked_add(op.operand_size()) else {
            decoded.push((op_pc, format!("{op:?} <truncated>")));
            break;
        };
        if operand_end > proto.bytecode.len() {
            decoded.push((op_pc, format!("{op:?} <truncated>")));
            break;
        }
        let rendered = match op.operand_size() {
            0 => format!("{op:?}"),
            1 => format!("{op:?} {}", proto.bytecode[operand_start]),
            2 => format!("{op:?} {}", decode_u16(&proto.bytecode, operand_start)),
            4 if matches!(op, Op::PushI32) => {
                format!("{op:?} {}", decode_i32(&proto.bytecode, operand_start))
            }
            4 => format!(
                "{op:?} {}",
                i32::from_le_bytes([
                    proto.bytecode[operand_start],
                    proto.bytecode[operand_start + 1],
                    proto.bytecode[operand_start + 2],
                    proto.bytecode[operand_start + 3],
                ])
            ),
            size => format!("{op:?} operand_size={size}"),
        };
        let is_token_value_store = matches!(op, Op::StoreUpvalue | Op::StoreUpvalueRaw)
            && op.operand_size() == 2
            && usize::from(decode_u16(&proto.bytecode, operand_start)) == token_value_slot;
        decoded.push((op_pc, rendered));
        pc = operand_end;
        if is_token_value_store {
            let start = decoded.len().saturating_sub(10);
            let window = decoded[start..]
                .iter()
                .map(|(pc, op)| format!("{pc}:{op}"))
                .collect::<Vec<_>>()
                .join(";");
            let mut post = Vec::new();
            let mut suffix_pc = operand_end;
            while suffix_pc < proto.bytecode.len() && post.len() < 6 {
                let post_pc = suffix_pc;
                let Some(post_op) = op_from_byte(proto.bytecode[suffix_pc]) else {
                    post.push((
                        post_pc,
                        format!("<invalid 0x{:02x}>", proto.bytecode[suffix_pc]),
                    ));
                    break;
                };
                suffix_pc += 1;
                let post_operand_start = suffix_pc;
                let Some(post_operand_end) = suffix_pc.checked_add(post_op.operand_size()) else {
                    post.push((post_pc, format!("{post_op:?} <truncated>")));
                    break;
                };
                if post_operand_end > proto.bytecode.len() {
                    post.push((post_pc, format!("{post_op:?} <truncated>")));
                    break;
                }
                let rendered_post = match post_op.operand_size() {
                    0 => format!("{post_op:?}"),
                    1 => format!("{post_op:?} {}", proto.bytecode[post_operand_start]),
                    2 => format!(
                        "{post_op:?} {}",
                        decode_u16(&proto.bytecode, post_operand_start)
                    ),
                    4 if matches!(post_op, Op::PushI32) => {
                        format!(
                            "{post_op:?} {}",
                            decode_i32(&proto.bytecode, post_operand_start)
                        )
                    }
                    4 => format!(
                        "{post_op:?} {}",
                        i32::from_le_bytes([
                            proto.bytecode[post_operand_start],
                            proto.bytecode[post_operand_start + 1],
                            proto.bytecode[post_operand_start + 2],
                            proto.bytecode[post_operand_start + 3],
                        ])
                    ),
                    size => format!("{post_op:?} operand_size={size}"),
                };
                post.push((post_pc, rendered_post));
                suffix_pc = post_operand_end;
            }
            let post_window = post
                .iter()
                .map(|(pc, op)| format!("{pc}:{op}"))
                .collect::<Vec<_>>()
                .join(";");
            return format!(
                "tokenValue-slot={token_value_slot} window=[{window}] post_store=[{post_window}]"
            );
        }
    }
    format!("tokenValue-slot={token_value_slot} store=missing")
}

pub(super) fn lejit_entry_named_upvalue_return_context(
    rt: &Runtime,
    closure: &crate::value::ClosureInternals,
    name: &str,
) -> String {
    let Some(upvalue_slot) = closure
        .proto
        .upvalues
        .iter()
        .position(|desc| desc.name == name)
    else {
        return format!("{name}-slot=missing");
    };
    let Some(cell) = closure.upvalues.get(upvalue_slot) else {
        return format!("{name}-slot={upvalue_slot} cell=missing");
    };
    let value = cell.borrow();
    let Value::Object(object_id) = *value else {
        return format!("{name}-slot={upvalue_slot} value={}", value.type_of());
    };
    let InternalKind::Closure(callee) = &rt.obj(object_id).internal_kind else {
        return format!("{name}-slot={upvalue_slot} value=object-nonclosure");
    };
    lejit_entry_closure_return_context(name, upvalue_slot, callee)
}

pub(super) fn record_lejit_captured_add_store_shape_sample(
    reason: &'static str,
    closure: &crate::value::ClosureInternals,
) {
    if !lejit_captured_add_store_shape_sample_enabled() {
        return;
    }
    static SAMPLES: AtomicU64 = AtomicU64::new(0);
    let sample = SAMPLES.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    if sample > 64 && !sample.is_power_of_two() {
        return;
    }
    let captured_bindings = closure.captured_bindings.len();
    eprintln!(
        "[lejit-captured-add-store-shape-sample] sample={} reason={} name={} params={} upvalues={} captured_bindings={} {}",
        sample,
        reason,
        closure.proto.display_name,
        closure.proto.params,
        closure.upvalues.len(),
        captured_bindings,
        lejit_entry_trace_proto_shape(&closure.proto)
    );
}

pub(super) fn record_lejit_conditional_add_store_numeric_execute_probe() {
    static HITS: AtomicU64 = AtomicU64::new(0);
    let hits = HITS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    if hits <= 16 || hits.is_power_of_two() {
        eprintln!(
            "[lejit-conditional-add-store-numeric-execute-probe] hits={} contract=typeof-number-or-truthy-one-zero;numeric-arm-only result=undefined fallback_for_non_number=true",
            hits
        );
    }
}

pub(super) fn record_lejit_conditional_add_store_call_boundary_probe(
    closure: &crate::value::ClosureInternals,
    args: &[Value],
) {
    if !lejit_conditional_add_store_call_boundary_probe_enabled() {
        return;
    }
    let Ok(contract) = conditional_add_store_contract_for_closure(closure) else {
        return;
    };
    static CALLS: AtomicU64 = AtomicU64::new(0);
    static NUMERIC_ARG0: AtomicU64 = AtomicU64::new(0);
    static NON_NUMERIC_ARG0: AtomicU64 = AtomicU64::new(0);
    static MISSING_ARG0: AtomicU64 = AtomicU64::new(0);
    static NUMERIC_CELL: AtomicU64 = AtomicU64::new(0);
    static NON_NUMERIC_CELL: AtomicU64 = AtomicU64::new(0);

    match args.first() {
        Some(Value::Number(_)) => {
            NUMERIC_ARG0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        Some(_) => {
            NON_NUMERIC_ARG0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        None => {
            MISSING_ARG0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    }
    match closure.upvalues.first().map(|cell| cell.borrow().clone()) {
        Some(Value::Number(_)) => {
            NUMERIC_CELL.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        Some(_) | None => {
            NON_NUMERIC_CELL.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    }
    let calls = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    if calls <= 16 || calls.is_power_of_two() {
        eprintln!(
            "[lejit-conditional-add-store-call-boundary] calls={} numeric_arg0={} non_numeric_arg0={} missing_arg0={} numeric_cell={} non_numeric_cell={} name={} params={} upvalues={} receiver=resolved-closure contract={} arg_publication=arg0:number writeback_owner=upvalue0 writeback=StoreUpvalueRaw0 return=undefined side_effect=captured-cell-add fact_publication=missing:caller-side-module-global-direct-local",
            calls,
            NUMERIC_ARG0.load(std::sync::atomic::Ordering::Relaxed),
            NON_NUMERIC_ARG0.load(std::sync::atomic::Ordering::Relaxed),
            MISSING_ARG0.load(std::sync::atomic::Ordering::Relaxed),
            NUMERIC_CELL.load(std::sync::atomic::Ordering::Relaxed),
            NON_NUMERIC_CELL.load(std::sync::atomic::Ordering::Relaxed),
            closure.proto.display_name,
            closure.proto.params,
            closure.upvalues.len(),
            contract
        );
    }
}

pub(super) fn record_lejit_conditional_add_store_call_boundary_execute_probe(
    outcome: &'static str,
    name: &str,
    params: u16,
    upvalues: usize,
) {
    static CALLS: AtomicU64 = AtomicU64::new(0);
    static HITS: AtomicU64 = AtomicU64::new(0);
    static ARG_FALLBACKS: AtomicU64 = AtomicU64::new(0);
    static CELL_FALLBACKS: AtomicU64 = AtomicU64::new(0);
    let calls = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    match outcome {
        "hit" => {
            HITS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "fallback:arg0-not-number" => {
            ARG_FALLBACKS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "fallback:cell-not-number" => {
            CELL_FALLBACKS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        _ => {}
    }
    if calls <= 16 || calls.is_power_of_two() {
        eprintln!(
            "[lejit-conditional-add-store-call-boundary-execute] calls={} hits={} arg_fallbacks={} cell_fallbacks={} outcome={} name={} params={} upvalues={} contract=typeof-number-or-truthy-one-zero;captured-add-store;return=undefined writeback=StoreUpvalueRaw0 return=undefined",
            calls,
            HITS.load(std::sync::atomic::Ordering::Relaxed),
            ARG_FALLBACKS.load(std::sync::atomic::Ordering::Relaxed),
            CELL_FALLBACKS.load(std::sync::atomic::Ordering::Relaxed),
            outcome,
            name,
            params,
            upvalues
        );
    }
}

pub(super) fn upvalue_closure_summary(
    closure: &crate::value::ClosureInternals,
    slot: usize,
) -> String {
    let Some(cell) = closure.upvalues.get(slot) else {
        return "missing-upvalue".to_string();
    };
    match &*cell.borrow() {
        Value::Object(id) => format!("object:{id:?}"),
        other => format!("{other:?}"),
    }
}

fn conditional_add_store_numeric_leaf_synthetic_proto(
    closure: &crate::value::ClosureInternals,
    cell_ptr: i64,
) -> Result<
    (
        rusty_js_bytecode::compiler::FunctionProto,
        rusty_js_jit::DirectCallLeafSpec,
    ),
    &'static str,
> {
    conditional_add_store_contract_for_closure(closure)?;
    let Some(callee_slot) = u16::try_from(closure.proto.locals.len()).ok() else {
        return Err("too-many-locals");
    };
    let mut proto = closure.proto.as_ref().clone();
    proto
        .locals
        .push(rusty_js_bytecode::compiler::LocalDescriptor {
            name: "<lejit.conditional-add-store.synthetic-callee>".to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: true,
        });
    let mut bytecode = Vec::new();
    bytecode.push(Op::LoadLocal as u8);
    bytecode.extend_from_slice(&callee_slot.to_le_bytes());
    bytecode.push(Op::LoadLocal as u8);
    bytecode.extend_from_slice(&0u16.to_le_bytes());
    bytecode.push(Op::Call as u8);
    bytecode.push(1);
    bytecode.push(Op::Return as u8);
    proto.bytecode = bytecode;
    let spec = rusty_js_jit::DirectCallLeafSpec {
        callee_slot,
        leaf: rusty_js_jit::DirectCallLeaf::CapturedTypeofNumberSinkStore { cell_ptr },
    };
    Ok((proto, spec))
}

fn compile_conditional_add_store_numeric_leaf_probe(
    closure: &crate::value::ClosureInternals,
) -> String {
    let Some(cell) = closure.upvalues.first() else {
        return "err:missing-cell".to_string();
    };
    let cell_ptr = std::rc::Rc::as_ptr(cell) as i64;
    let (proto, spec) = match conditional_add_store_numeric_leaf_synthetic_proto(closure, cell_ptr)
    {
        Ok(parts) => parts,
        Err(reason) => return format!("err:{reason}"),
    };
    let specs = [spec];
    match rusty_js_jit::compile_function_with_direct_call_leafs(&proto, &specs) {
        Ok(_) => "ok:numeric-arm-return=helper-result-not-executed".to_string(),
        Err(err) => format!("err:{}", err.replace(char::is_whitespace, "_")),
    }
}

fn record_lejit_conditional_add_store_contract_probe(
    closure: &crate::value::ClosureInternals,
    class: &'static str,
) {
    if !lejit_conditional_add_store_contract_probe_enabled()
        || class != "conditional-typeof-add-store"
    {
        return;
    }
    static CALLS: AtomicU64 = AtomicU64::new(0);
    static EXACT: AtomicU64 = AtomicU64::new(0);
    static REJECT: AtomicU64 = AtomicU64::new(0);
    static COMPILE_ROWS: AtomicU64 = AtomicU64::new(0);

    let contract = conditional_add_store_contract_for_closure(closure);
    match contract {
        Ok(_) => {
            EXACT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        Err(_) => {
            REJECT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    }
    let calls = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    if calls <= 16 || calls.is_power_of_two() {
        let (status, detail) = match contract {
            Ok(detail) => ("exact", detail),
            Err(detail) => ("reject", detail),
        };
        eprintln!(
            "[lejit-conditional-add-store-contract] calls={} exact={} reject={} status={} detail={} name={} params={} upvalues={} {}",
            calls,
            EXACT.load(std::sync::atomic::Ordering::Relaxed),
            REJECT.load(std::sync::atomic::Ordering::Relaxed),
            status,
            detail,
            closure.proto.display_name,
            closure.proto.params,
            closure.upvalues.len(),
            lejit_entry_trace_proto_shape(&closure.proto)
        );
    }
    if lejit_conditional_add_store_compile_probe_enabled() && contract.is_ok() {
        let row = COMPILE_ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        if row <= 16 || row.is_power_of_two() {
            let compile_status = compile_conditional_add_store_numeric_leaf_probe(closure);
            eprintln!(
                "[lejit-conditional-add-store-compile-probe] row={} leaf_kind=CapturedTypeofNumberSinkStore contract=typeof-number-or-truthy-one-zero;captured-add-store;return=undefined compile_status={} lowering_status=compiled-not-installed execution_refused=true name={} params={} upvalues={}",
                row,
                compile_status,
                closure.proto.display_name,
                closure.proto.params,
                closure.upvalues.len()
            );
        }
    }
}

pub(super) fn record_lejit_shape_add_body_classifier(closure: &crate::value::ClosureInternals) {
    if !lejit_shape_add_body_classifier_enabled() {
        return;
    }
    static CALLS: AtomicU64 = AtomicU64::new(0);
    static DIRECT_TAILCALL: AtomicU64 = AtomicU64::new(0);
    static CONDITIONAL_TYPEOF: AtomicU64 = AtomicU64::new(0);
    static UPVALUE_CHAIN: AtomicU64 = AtomicU64::new(0);
    static PROPERTY_CHAIN: AtomicU64 = AtomicU64::new(0);
    static CALL_CHAIN: AtomicU64 = AtomicU64::new(0);
    static OTHER: AtomicU64 = AtomicU64::new(0);

    let class = shape_add_body_class_for_closure(closure);
    record_lejit_conditional_add_store_contract_probe(closure, class);
    match class {
        "direct-tailcall-mask1" => {
            DIRECT_TAILCALL.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "conditional-typeof-add-store" => {
            CONDITIONAL_TYPEOF.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "captured-object-or-upvalue-chain" => {
            UPVALUE_CHAIN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "property-chain" => {
            PROPERTY_CHAIN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "call-chain" => {
            CALL_CHAIN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        _ => {
            OTHER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    }
    let calls = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    if calls <= 16 || calls.is_power_of_two() {
        eprintln!(
            "[lejit-shape-add-body-classifier] calls={} direct_tailcall={} conditional_typeof_add_store={} upvalue_chain={} property_chain={} call_chain={} other={} last_class={} name={} params={} upvalues={} {}",
            calls,
            DIRECT_TAILCALL.load(std::sync::atomic::Ordering::Relaxed),
            CONDITIONAL_TYPEOF.load(std::sync::atomic::Ordering::Relaxed),
            UPVALUE_CHAIN.load(std::sync::atomic::Ordering::Relaxed),
            PROPERTY_CHAIN.load(std::sync::atomic::Ordering::Relaxed),
            CALL_CHAIN.load(std::sync::atomic::Ordering::Relaxed),
            OTHER.load(std::sync::atomic::Ordering::Relaxed),
            class,
            closure.proto.display_name,
            closure.proto.params,
            closure.upvalues.len(),
            lejit_entry_trace_proto_shape(&closure.proto)
        );
    }
}

fn lejit_entry_closure_return_context(
    name: &str,
    upvalue_slot: usize,
    callee: &crate::value::ClosureInternals,
) -> String {
    let proto = callee.proto.as_ref();
    let mut decoded = Vec::new();
    let mut return_windows = Vec::new();
    let mut pc = 0usize;
    while pc < proto.bytecode.len() {
        let op_pc = pc;
        let Some(op) = op_from_byte(proto.bytecode[pc]) else {
            decoded.push((op_pc, format!("<invalid 0x{:02x}>", proto.bytecode[pc])));
            break;
        };
        pc += 1;
        let operand_start = pc;
        let Some(operand_end) = pc.checked_add(op.operand_size()) else {
            decoded.push((op_pc, format!("{op:?} <truncated>")));
            break;
        };
        if operand_end > proto.bytecode.len() {
            decoded.push((op_pc, format!("{op:?} <truncated>")));
            break;
        }
        let rendered = match op.operand_size() {
            0 => format!("{op:?}"),
            1 => format!("{op:?} {}", proto.bytecode[operand_start]),
            2 => format!("{op:?} {}", decode_u16(&proto.bytecode, operand_start)),
            4 if matches!(op, Op::PushI32) => {
                format!("{op:?} {}", decode_i32(&proto.bytecode, operand_start))
            }
            4 => format!(
                "{op:?} {}",
                i32::from_le_bytes([
                    proto.bytecode[operand_start],
                    proto.bytecode[operand_start + 1],
                    proto.bytecode[operand_start + 2],
                    proto.bytecode[operand_start + 3],
                ])
            ),
            size => format!("{op:?} operand_size={size}"),
        };
        decoded.push((op_pc, rendered));
        if matches!(op, Op::Return | Op::ReturnUndef) {
            let start = decoded.len().saturating_sub(8);
            let window = decoded[start..]
                .iter()
                .map(|(pc, op)| format!("{pc}:{op}"))
                .collect::<Vec<_>>()
                .join(";");
            return_windows.push(window);
            if return_windows.len() >= 6 {
                break;
            }
        }
        pc = operand_end;
    }
    let source_markers = proto
        .source_text
        .as_ref()
        .map(|source| {
            let has_template = source.contains("scanTemplate");
            let has_string = source.contains("scanString");
            let has_token_value = source.contains("tokenValue");
            format!(
                "source_markers=scanString:{has_string},scanTemplate:{has_template},tokenValue:{has_token_value}"
            )
        })
        .unwrap_or_else(|| "source_markers=missing".to_string());
    format!(
        "{name}-slot={upvalue_slot} callee_name={} params={} bytecode_len={} return_windows=[{}] {}",
        proto.display_name,
        proto.params,
        proto.bytecode.len(),
        return_windows.join("|"),
        source_markers
    )
}

pub(super) fn lejit_spectral_array_fact(
    rt: &Runtime,
    value: &Value,
) -> Option<(rusty_js_gc::ObjectId, usize, bool, bool, Option<usize>)> {
    let Value::Object(id) = value else {
        return None;
    };
    let object = rt.obj(*id);
    if !matches!(object.internal_kind, crate::value::InternalKind::Array) {
        return None;
    }
    let own_length = object.get_own("length").and_then(|desc| match desc.value {
        Value::Number(n) if n.is_finite() && n >= 0.0 && n.fract() == 0.0 => Some(n as usize),
        _ => None,
    });
    Some((
        *id,
        object.array_store_len(),
        object.array_dense,
        object.array_packed,
        own_length,
    ))
}

pub(super) fn lejit_spectral_pair_requirements_pass(
    rt: &Runtime,
    frame: &Frame<'_>,
    requirements: &[rusty_js_jit::translator::SpectralPairLengthFactRequirement],
) -> bool {
    if requirements.is_empty() {
        return false;
    }
    requirements.iter().all(|requirement| {
        let bound_slot = usize::from(requirement.bound_receiver_slot);
        let write_slot = usize::from(requirement.write_receiver_slot);
        let Some(bound_value) = frame.locals.get(bound_slot) else {
            return false;
        };
        let Some(write_value) = frame.locals.get(write_slot) else {
            return false;
        };
        let Some((_, bound_store_len, bound_dense, bound_packed, bound_own_len)) =
            lejit_spectral_array_fact(rt, bound_value)
        else {
            return false;
        };
        let Some((_, write_store_len, write_dense, write_packed, write_own_len)) =
            lejit_spectral_array_fact(rt, write_value)
        else {
            return false;
        };
        let packed_pair = bound_dense
            && write_dense
            && bound_packed
            && write_packed
            && bound_store_len == write_store_len
            && bound_own_len == write_own_len;
        let first_fill_probe = cruft_env_var("CRUFT_LEJIT_SPECTRAL_FIRST_FILL_ADMISSION_PROBE")
            .map(|value| value == "1" || value.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
            && bound_dense
            && bound_packed
            && bound_own_len == write_own_len
            && bound_own_len == Some(bound_store_len)
            && write_own_len.is_some()
            && write_store_len == 0
            && !write_dense
            && !write_packed;
        let partial_prefix_probe = lejit_spectral_pair_partial_prefix_candidate(
            frame,
            requirement,
            bound_store_len,
            bound_dense,
            bound_packed,
            bound_own_len,
            write_store_len,
            write_dense,
            write_packed,
            write_own_len,
        );
        packed_pair || first_fill_probe || partial_prefix_probe
    })
}

fn lejit_spectral_pair_partial_prefix_candidate(
    frame: &Frame<'_>,
    requirement: &rusty_js_jit::translator::SpectralPairLengthFactRequirement,
    bound_store_len: usize,
    bound_dense: bool,
    bound_packed: bool,
    bound_own_len: Option<usize>,
    write_store_len: usize,
    write_dense: bool,
    write_packed: bool,
    write_own_len: Option<usize>,
) -> bool {
    let Some(Value::Number(index)) = frame.locals.get(usize::from(requirement.index_slot)) else {
        return false;
    };
    index.is_finite()
        && index.fract() == 0.0
        && *index >= 0.0
        && *index as usize == write_store_len
        && bound_dense
        && bound_packed
        && write_dense
        && write_packed
        && bound_own_len == write_own_len
        && bound_own_len == Some(bound_store_len)
        && write_own_len.is_some()
        && write_store_len > 0
        && write_store_len < bound_store_len
}

pub(super) fn lejit_spectral_pair_first_fill_candidate(
    rt: &Runtime,
    frame: &Frame<'_>,
    requirement: &rusty_js_jit::translator::SpectralPairLengthFactRequirement,
) -> bool {
    let bound_slot = usize::from(requirement.bound_receiver_slot);
    let write_slot = usize::from(requirement.write_receiver_slot);
    let Some(bound_value) = frame.locals.get(bound_slot) else {
        return false;
    };
    let Some(write_value) = frame.locals.get(write_slot) else {
        return false;
    };
    let Some((_, bound_store_len, bound_dense, bound_packed, bound_own_len)) =
        lejit_spectral_array_fact(rt, bound_value)
    else {
        return false;
    };
    let Some((_, write_store_len, write_dense, write_packed, write_own_len)) =
        lejit_spectral_array_fact(rt, write_value)
    else {
        return false;
    };
    bound_dense
        && bound_packed
        && bound_own_len == write_own_len
        && bound_own_len == Some(bound_store_len)
        && write_own_len.is_some()
        && write_store_len == 0
        && !write_dense
        && !write_packed
}

pub(super) fn lejit_spectral_pair_partial_prefix_candidate_for_requirement(
    rt: &Runtime,
    frame: &Frame<'_>,
    requirement: &rusty_js_jit::translator::SpectralPairLengthFactRequirement,
) -> bool {
    let bound_slot = usize::from(requirement.bound_receiver_slot);
    let write_slot = usize::from(requirement.write_receiver_slot);
    let Some(bound_value) = frame.locals.get(bound_slot) else {
        return false;
    };
    let Some(write_value) = frame.locals.get(write_slot) else {
        return false;
    };
    let Some((_, bound_store_len, bound_dense, bound_packed, bound_own_len)) =
        lejit_spectral_array_fact(rt, bound_value)
    else {
        return false;
    };
    let Some((_, write_store_len, write_dense, write_packed, write_own_len)) =
        lejit_spectral_array_fact(rt, write_value)
    else {
        return false;
    };
    lejit_spectral_pair_partial_prefix_candidate(
        frame,
        requirement,
        bound_store_len,
        bound_dense,
        bound_packed,
        bound_own_len,
        write_store_len,
        write_dense,
        write_packed,
        write_own_len,
    )
}

pub(super) fn record_lejit_spectral_pair_admission_fact(
    rt: &Runtime,
    frame: &Frame<'_>,
    site_pc: usize,
    requirement: &rusty_js_jit::translator::SpectralPairLengthFactRequirement,
) {
    let bound_slot = usize::from(requirement.bound_receiver_slot);
    let write_slot = usize::from(requirement.write_receiver_slot);
    if bound_slot >= frame.locals.len() || write_slot >= frame.locals.len() {
        eprintln!(
            "[lejit-spectral-pair-admission] site={} status=missing-local bound_slot={} write_slot={} index_slot={} value_slot={} setindex_site_index={} bound_site_index={} publication=admission-metadata-only",
            site_pc,
            requirement.bound_receiver_slot,
            requirement.write_receiver_slot,
            requirement.index_slot,
            requirement.value_slot,
            requirement.setindex_site_index,
            requirement.bound_site_index
        );
        return;
    }
    let bound_value = frame.read_local(bound_slot);
    let write_value = frame.read_local(write_slot);
    let Some((bound_id, bound_store_len, bound_dense, bound_packed, bound_own_len)) =
        lejit_spectral_array_fact(rt, &bound_value)
    else {
        eprintln!(
            "[lejit-spectral-pair-admission] site={} status=non-array-bound bound_slot={} write_slot={} bound_value={:?} publication=admission-metadata-only",
            site_pc, requirement.bound_receiver_slot, requirement.write_receiver_slot, bound_value
        );
        return;
    };
    let Some((write_id, write_store_len, write_dense, write_packed, write_own_len)) =
        lejit_spectral_array_fact(rt, &write_value)
    else {
        eprintln!(
            "[lejit-spectral-pair-admission] site={} status=non-array-write bound_slot={} write_slot={} write_value={:?} publication=admission-metadata-only",
            site_pc, requirement.bound_receiver_slot, requirement.write_receiver_slot, write_value
        );
        return;
    };
    let pair_equal = bound_store_len == write_store_len && bound_own_len == write_own_len;
    let first_fill_candidate = lejit_spectral_pair_first_fill_candidate(rt, frame, requirement);
    eprintln!(
        "[lejit-spectral-pair-admission] site={} status=validated bound_slot={} write_slot={} index_slot={} value_slot={} setindex_site_index={} bound_site_index={} bound={:?} write={:?} bound_store_len={} write_store_len={} bound_own_len={:?} write_own_len={:?} bound_dense={} write_dense={} bound_packed={} write_packed={} pair_equal={} first_fill_candidate={} publication=admission-metadata-only next={}",
        site_pc,
        requirement.bound_receiver_slot,
        requirement.write_receiver_slot,
        requirement.index_slot,
        requirement.value_slot,
        requirement.setindex_site_index,
        requirement.bound_site_index,
        bound_id,
        write_id,
        bound_store_len,
        write_store_len,
        bound_own_len,
        write_own_len,
        bound_dense,
        write_dense,
        bound_packed,
        write_packed,
        pair_equal,
        first_fill_candidate,
        if first_fill_candidate {
            "derive-first-fill-write-domain-admission"
        } else {
            "derive-spectral-pair-admission-fact"
        }
    );
}

pub(super) fn record_lejit_spectral_pair_fact(rt: &Runtime, callee: &Value, args: &[Value]) {
    if !lejit_spectral_pair_fact_trace_enabled() {
        return;
    }
    let Value::Object(callee_id) = callee else {
        return;
    };
    let object = rt.obj(*callee_id);
    let crate::value::InternalKind::Closure(closure) = &object.internal_kind else {
        return;
    };
    let name = closure.proto.display_name.as_str();
    if name != "Au" && name != "Atu" {
        return;
    }
    if args.len() != 2 {
        return;
    }
    let Some((lhs_id, lhs_store_len, lhs_dense, lhs_packed, lhs_own_len)) =
        lejit_spectral_array_fact(rt, &args[0])
    else {
        return;
    };
    let Some((rhs_id, rhs_store_len, rhs_dense, rhs_packed, rhs_own_len)) =
        lejit_spectral_array_fact(rt, &args[1])
    else {
        return;
    };
    static ROWS: AtomicU64 = AtomicU64::new(0);
    let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    if row > 32 && !row.is_power_of_two() {
        return;
    }
    let pair_equal = lhs_store_len == rhs_store_len && lhs_own_len == rhs_own_len;
    eprintln!(
        "[lejit-spectral-pair-fact] row={} callee={} lhs={:?} rhs={:?} lhs_store_len={} rhs_store_len={} lhs_own_len={:?} rhs_own_len={:?} lhs_dense={} rhs_dense={} lhs_packed={} rhs_packed={} pair_equal={} publication=probe-only",
        row,
        name,
        lhs_id,
        rhs_id,
        lhs_store_len,
        rhs_store_len,
        lhs_own_len,
        rhs_own_len,
        lhs_dense,
        rhs_dense,
        lhs_packed,
        rhs_packed,
        pair_equal,
    );
}
pub(super) static LEJIT_SITE338_TERMINAL_SCALAR_RETURN_ROWS: AtomicU64 = AtomicU64::new(0);

pub(super) enum AriaDictionaryCellClass {
    Shape,
    DictionaryData(usize),
    Refused(&'static str),
}

pub(super) enum AriaGcRootCellClass {
    Shape(&'static str),
    DictionaryData(&'static str),
    Refused(&'static str),
}

pub(super) enum AriaAccessorProxyCellClass {
    Data,
    Proxy,
    Accessor,
    Missing,
}

pub(super) static OSR_SITE135_COMPACT_OUTER_CONTINUATION_PROBE_FIRES: AtomicUsize =
    AtomicUsize::new(0);
pub(super) static OSR_SITE135_TO_SITE182_BYTECODE_EFFECT_DEFAULT_FAST_ARM_ROUTE_COUNT: AtomicUsize =
    AtomicUsize::new(0);
pub(super) static OSR_SITE135_TO_SITE182_BYTECODE_EFFECT_DEFAULT_FAST_ARM_INTERPRETER_SKIP_COUNT:
    AtomicUsize = AtomicUsize::new(0);
pub(super) static OSR_SITE135_TO_SITE182_BYTECODE_EFFECT_DEFAULT_FAST_ARM_FALLBACK_COUNT:
    AtomicUsize = AtomicUsize::new(0);
pub(super) static LEJIT_SETINDEX_TRACE_COUNT: AtomicUsize = AtomicUsize::new(0);

fn lejit_setindex_trace_limit() -> Option<usize> {
    static LIMIT: OnceLock<Option<usize>> = OnceLock::new();
    *LIMIT.get_or_init(|| {
        std::env::var("CRUFT_LEJIT_SETINDEX_HELPER_TRACE")
            .ok()
            .and_then(|v| {
                if v == "1" || v.eq_ignore_ascii_case("true") {
                    Some(64)
                } else if v == "0" || v.eq_ignore_ascii_case("false") {
                    None
                } else {
                    v.parse::<usize>().ok()
                }
            })
    })
}

pub(super) fn trace_lejit_setindex_helper(
    reason: &str,
    receiver_idx: i64,
    index_i64: i64,
    value: f64,
) {
    let Some(limit) = lejit_setindex_trace_limit() else {
        return;
    };
    let n = LEJIT_SETINDEX_TRACE_COUNT.fetch_add(1, Ordering::Relaxed);
    if n < limit {
        eprintln!(
            "[lejit-setindex-helper] reason={reason} receiver={receiver_idx} index={index_i64} value={value}"
        );
    }
}

pub(super) fn trace_lejit_setindex_helper_object(
    rt: &Runtime,
    reason: &str,
    receiver_idx: i64,
    index_i64: i64,
    value: f64,
) {
    let Some(limit) = lejit_setindex_trace_limit() else {
        return;
    };
    let n = LEJIT_SETINDEX_TRACE_COUNT.fetch_add(1, Ordering::Relaxed);
    if n >= limit {
        return;
    }
    let id = rusty_js_gc::ObjectId(receiver_idx as u32);
    let Some(o) = rt.heap.get(id) else {
        eprintln!(
            "[lejit-setindex-helper] reason={reason} receiver={receiver_idx} index={index_i64} value={value} object=missing"
        );
        return;
    };
    eprintln!(
        "[lejit-setindex-helper] reason={reason} receiver={receiver_idx} index={index_i64} value={value} kind={:?} array_dense={} array_packed={} store_len={} dense_elements_len={} dense_doubles_len={} extensible={}",
        o.internal_kind,
        o.array_dense,
        o.array_packed,
        o.array_store_len(),
        o.dense_elements.len(),
        o.dense_doubles.len(),
        o.extensible
    );
}

pub(super) fn trace_osr_gate(
    frame: &Frame<'_>,
    site_pc: usize,
    count: u32,
    reason: Option<&'static str>,
    direct_call_leafs: &[rusty_js_jit::DirectCallLeafSpec],
    typed_array_kind_specs: &[rusty_js_jit::TypedArrayKindSpec],
) {
    if !osr_gate_trace_enabled() {
        return;
    }
    let leaf_slots = direct_call_leafs
        .iter()
        .map(|spec| format!("{}:{:?}", spec.callee_slot, spec.leaf))
        .collect::<Vec<_>>()
        .join("|");
    eprintln!(
        "[osr-gate] site={site_pc} count={count} reason={} cache={} direct_leafs={} typed_specs={:?}",
        reason.unwrap_or("cold"),
        osr_cache_state(frame, site_pc),
        leaf_slots,
        typed_array_kind_specs
    );
}

pub(super) fn trace_osr_upvalue_call0_frontier(
    rt_ptr: *const Runtime,
    frame: &Frame<'_>,
    site_pc: usize,
    entry_pc: usize,
    sub_bytecode: &[u8],
) {
    if !osr_trace_enabled() {
        return;
    }
    let mut pc = 0usize;
    if !matches!(consume_op(sub_bytecode, &mut pc), Some(Op::LoadUpvalue)) {
        return;
    }
    if pc + 1 >= sub_bytecode.len() {
        return;
    }
    let upvalue_slot = usize::from(decode_u16(sub_bytecode, pc));
    pc += 2;
    if !matches!(consume_op(sub_bytecode, &mut pc), Some(Op::Call)) {
        return;
    }
    let Some(argc) = sub_bytecode.get(pc).copied() else {
        return;
    };
    if argc != 0 {
        return;
    }
    let upvalue_name = frame
        .upvalue_names
        .get(upvalue_slot)
        .map(|desc| desc.name.as_str())
        .unwrap_or("<unnamed>");
    let Some(cell) = frame.upvalues.get(upvalue_slot) else {
        eprintln!(
            "[osr-trace] upvalue-call0 frontier site={site_pc} entry={entry_pc} upvalue_slot={upvalue_slot} name={upvalue_name} missing-cell"
        );
        return;
    };
    let value = cell.borrow();
    let Value::Object(id) = &*value else {
        eprintln!(
            "[osr-trace] upvalue-call0 frontier site={site_pc} entry={entry_pc} upvalue_slot={upvalue_slot} name={upvalue_name} non-object={:?}",
            &*value
        );
        return;
    };
    let rt = unsafe { &*rt_ptr };
    let object = rt.obj(*id);
    let InternalKind::Closure(callee) = &object.internal_kind else {
        eprintln!(
            "[osr-trace] upvalue-call0 frontier site={site_pc} entry={entry_pc} upvalue_slot={upvalue_slot} name={upvalue_name} object={:?} non-closure",
            id
        );
        return;
    };
    let callee_name = &callee.proto.display_name;
    let callee_params = callee.proto.params;
    let callee_bytecode_len = callee.proto.bytecode.len();
    let callee_shape = lejit_entry_trace_proto_shape(&callee.proto);
    eprintln!(
        "[osr-trace] upvalue-call0 frontier site={site_pc} entry={entry_pc} upvalue_slot={upvalue_slot} name={upvalue_name} callee={callee_name} params={callee_params} bytecode_len={callee_bytecode_len} {callee_shape}"
    );
}

fn object_bool_flag_slot_state(
    rt: &Runtime,
    receiver_id: rusty_js_gc::ObjectId,
    name: &str,
) -> (&'static str, String) {
    let Some(receiver) = rt.heap.get(receiver_id) else {
        return ("dead-receiver", "dead".to_string());
    };
    let Some((_shape_ptr, slot)) = receiver.shape_ptr_and_slot_for(name) else {
        return ("missing", "missing".to_string());
    };
    let domain = match receiver.shape_values.get(slot as usize) {
        Some(Value::Boolean(true)) => "boolean:true",
        Some(Value::Boolean(false)) => "boolean:false",
        Some(Value::Number(_)) => "number",
        Some(Value::String(_)) => "string",
        Some(Value::Object(_)) => "object",
        Some(Value::Undefined) => "undefined",
        Some(Value::Null) => "null",
        Some(_) => "other",
        None => "slot-oob",
    };
    (domain, slot.to_string())
}

pub(super) fn trace_object_bool_flag_writeback_preservation(
    rt: &Runtime,
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    compiled: &rusty_js_jit::CompiledFn,
    receiver_id: rusty_js_gc::ObjectId,
    result: f64,
) {
    if !object_bool_flag_shape_domain_probe_enabled() {
        return;
    }
    let names = object_bool_flag_expected_names(proto, Some(compiled));
    if !names.iter().any(|name| *name == "_loop") || !names.iter().any(|name| *name == "_errored") {
        return;
    }
    let (loop_domain, loop_slot) = object_bool_flag_slot_state(rt, receiver_id, "_loop");
    let (errored_domain, errored_slot) = object_bool_flag_slot_state(rt, receiver_id, "_errored");
    let loop_written_boolean = matches!(loop_domain, "boolean:true" | "boolean:false");
    let errored_preserved_boolean = matches!(errored_domain, "boolean:true" | "boolean:false");
    eprintln!(
        "[object-bool-flag-writeback-preservation] name={} receiver=obj{} result={} loop_slot={} loop_domain={} loop_written_boolean={} errored_slot={} errored_domain={} errored_preserved_boolean={} preserved={} receiver=P-LEJIT-OBJECT-BOOL-FLAG-LOOP-WRITEBACK-AND-SIBLING-FLAG-PRESERVATION next_receiver=P-LEJIT-OBJECT-BOOL-FLAG-SHAPE-MISMATCH-DEOPT-RESUME",
        proto.display_name,
        receiver_id.0,
        result,
        loop_slot,
        loop_domain,
        loop_written_boolean,
        errored_slot,
        errored_domain,
        errored_preserved_boolean,
        loop_written_boolean && errored_preserved_boolean
    );
}

pub(super) fn trace_object_bool_flag_receiver_payload_abi(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    compiled: &rusty_js_jit::CompiledFn,
    receiver_id: rusty_js_gc::ObjectId,
    published: bool,
    dispatch_path: &str,
) {
    if !object_bool_flag_shape_domain_probe_enabled() {
        return;
    }
    let names = object_bool_flag_expected_names(proto, Some(compiled));
    if names.is_empty() {
        return;
    }
    let mut helper_sites = 0usize;
    let mut site_rows = Vec::new();
    for descriptor in &compiled.ic_site_descriptors {
        let Some(rusty_js_bytecode::constants::Constant::String(name)) =
            proto.constants.get(descriptor.prop_idx)
        else {
            continue;
        };
        if rusty_js_jit::entry_this_bool_slot_lane(name).is_some() {
            helper_sites += 1;
            site_rows.push(format!(
                "pc={}:prop={}:kind={:?}",
                descriptor.pc, name, descriptor.kind
            ));
        }
    }
    let names_text = names.join(",");
    eprintln!(
        "[object-bool-flag-receiver-payload-abi] name={} dispatch={} receiver_payload_i64={} expected_names=[{}] published={} helper_sites={} sites=[{}] receiver=P-LEJIT-OBJECT-BOOL-FLAG-RECEIVER-PAYLOAD-ABI next_receiver=P-LEJIT-OBJECT-BOOL-FLAG-LOOP-WRITEBACK-AND-SIBLING-FLAG-PRESERVATION",
        proto.display_name,
        dispatch_path,
        receiver_id.0,
        names_text,
        published,
        helper_sites,
        site_rows.join(";")
    );
}

pub(super) fn trace_object_bool_flag_shape_domain_probe(
    rt: &Runtime,
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    compiled: &rusty_js_jit::CompiledFn,
    this_object_payload: Option<rusty_js_gc::ObjectId>,
) {
    if !object_bool_flag_shape_domain_probe_enabled() {
        return;
    }
    let Some(receiver_id) = this_object_payload else {
        return;
    };
    let Some(receiver) = rt.heap.get(receiver_id) else {
        eprintln!(
            "[object-bool-flag-shape-domain] name={} receiver=dead published=false first_refusal=dead-receiver next_receiver=P-LEJIT-OBJECT-BOOL-FLAG-SHAPE-SLOT-DOMAIN-PUBLICATION",
            proto.display_name
        );
        return;
    };
    let shape_bits = unsafe {
        *(&receiver.shape as *const Option<std::rc::Rc<rusty_js_shapes::Shape>> as *const usize)
    };
    let mut rows = Vec::new();
    let names = object_bool_flag_expected_names(proto, Some(compiled));
    let mut shaped_boolean = 0usize;
    for name in &names {
        let mut slot_text = "missing".to_string();
        let mut domain = "missing".to_string();
        if let Some((_shape_ptr, slot)) = receiver.shape_ptr_and_slot_for(name) {
            slot_text = slot.to_string();
            domain = match receiver.shape_values.get(slot as usize) {
                Some(Value::Boolean(value)) => {
                    shaped_boolean += 1;
                    if *value {
                        "boolean:true".to_string()
                    } else {
                        "boolean:false".to_string()
                    }
                }
                Some(Value::Number(_)) => "number".to_string(),
                Some(Value::String(_)) => "string".to_string(),
                Some(Value::Object(_)) => "object".to_string(),
                Some(Value::Undefined) => "undefined".to_string(),
                Some(Value::Null) => "null".to_string(),
                Some(_) => "other".to_string(),
                None => "slot-oob".to_string(),
            };
        } else if let Some(desc) = receiver
            .properties
            .get(&crate::value::PropertyKey::String((*name).to_string()))
        {
            slot_text = "dict".to_string();
            domain = if desc.getter.is_some() || desc.setter.is_some() {
                "dict-accessor".to_string()
            } else {
                match &desc.value {
                    Value::Boolean(value) => {
                        if *value {
                            "dict-boolean:true".to_string()
                        } else {
                            "dict-boolean:false".to_string()
                        }
                    }
                    Value::Number(_) => "dict-number".to_string(),
                    Value::String(_) => "dict-string".to_string(),
                    Value::Object(_) => "dict-object".to_string(),
                    Value::Undefined => "dict-undefined".to_string(),
                    Value::Null => "dict-null".to_string(),
                    _ => "dict-other".to_string(),
                }
            };
        }
        rows.push(format!(
            "prop={} slot={} domain={}",
            name, slot_text, domain
        ));
    }
    let expected = names.len();
    let published = expected > 0 && expected == shaped_boolean;
    eprintln!(
        "[object-bool-flag-shape-domain] name={} receiver=obj{} shape_bits=0x{:x} shape_values={} dict_props={} expected={} shaped_boolean={} published={} facts=[{}] receiver=P-LEJIT-OBJECT-BOOL-FLAG-SHAPE-SLOT-DOMAIN-PUBLICATION next_receiver=P-LEJIT-OBJECT-BOOL-FLAG-NEGATIVE-DOMAIN-MOUTH-GATES",
        proto.display_name,
        receiver_id.0,
        shape_bits,
        receiver.shape_values.len(),
        receiver.properties.len(),
        expected,
        shaped_boolean,
        published,
        rows.join(";")
    );
}

pub(super) fn record_lejit_direct_tailcall_wrapper_candidate(
    source: &'static str,
    closure: &crate::value::ClosureInternals,
) {
    if !lejit_direct_tailcall_candidate_trace_enabled() {
        return;
    }
    let Some(mask) = direct_tailcall_wrapper_mask_for_closure(closure) else {
        return;
    };
    static CANDIDATES: AtomicU64 = AtomicU64::new(0);
    let count = CANDIDATES.fetch_add(1, Ordering::Relaxed) + 1;
    if count <= 16 || count.is_power_of_two() {
        eprintln!(
            "[lejit-direct-tailcall-wrapper-candidate] count={} source={} name={} params={} upvalues={} mask={} {}",
            count,
            source,
            closure.proto.display_name,
            closure.proto.params,
            closure.upvalues.len(),
            mask,
            lejit_entry_trace_proto_shape(&closure.proto)
        );
    }
}

pub(super) fn record_lejit_call_fast_admission(
    rt: &Runtime,
    callee: &Value,
    argc: usize,
    outcome: &'static str,
) {
    if cruft_env_var("CRUFT_LEJIT_CALL_FAST_ADMISSION_TRACE")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    {
        let callee_shape = match callee {
            Value::Object(id) => match &rt.obj(*id).internal_kind {
                InternalKind::Closure(c) => format!(
                    "closure:{}:params={}:jit_disabled={}:bytecode_len={}",
                    c.proto.display_name,
                    c.proto.params,
                    c.jit_disabled.get(),
                    c.proto.bytecode.len(),
                ),
                other => format!("{other:?}"),
            },
            _ => "non-object".to_string(),
        };
        eprintln!(
            "[lejit-call-fast-admission] outcome={} argc={} callee_shape={} callee={} next=P-LEJIT-ACORN-MICRO-RECURSIVE-DESCENT-GENERIC-CALL-ENTRY-STATE-MUTATION-2026-09-16",
            outcome,
            argc,
            callee_shape,
            describe_value_for_diag(rt, callee),
        );
    }
    if !lejit_call_fast_admission_counters_enabled() {
        return;
    }
    static CALLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static PRE_ROOT_CAPTURED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static PRE_ROOT_NUMERIC_LEAF: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static UPVALUE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static POST_ROOT_CAPTURED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static NUMERIC_LEAF: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static NUMERIC_PREDICATE_LEAF: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static SCANNER_LINEBREAK_PREDICATE_LEAF: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static NUMERIC_MULTI_ARG_PREDICATE_LEAF: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static NUMERIC_CONTROL_LEAF: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static STATIC_PROP_STORE_RETURN: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static COMPOSED_STATIC_PROP_STORE_RETURN: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static TRUTHY_GUARD_UNDEFINED: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static CAPTURED_FALSY_GUARD_UNDEFINED: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static STATIC_PROP_TRUTHY_PREDICATE: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static FIXED_FIELD_CONSTRUCTOR: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static CACHED_CONSTRUCTOR_ARG_NEG1_NEG1: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static COUNTED_CONSTRUCTOR_ARG_ZERO_ZERO: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static FORWARD_CREATE_BASE_NODE: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static FINISH_NODE_FLAGS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static STRING_GUARD_FORWARD_OR_RETURN: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static LEADING_PAIR_STRING_ESCAPE: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static CAPTURED_MAP_INTERN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static CAPTURED_STRING_KEYWORD_MAP_CLASSIFIER: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static CAPTURED_METHOD_CONST_OBJECT_FIELDS: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static CAPTURED_CONST_FORWARD1: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static CAPTURED_CONST_ARG0_FORWARD2: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static CAPTURED_INCREMENT_RETURN_ARG: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static CAPTURED_METHOD0_ASSIGN_UPVALUE: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static CAPTURED_NUMERIC_FALSE_GUARD_FORWARD0: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static CAPTURED_JSDOC_TOKEN_ASCII: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static CAPTURED_SCAN_IDENTIFIER_ASCII: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static CAPTURED_SPECULATION_TRANSACTION: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static CAPTURED_CONTEXT_FLAG_OUTSIDE: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static CAPTURED_CREATE_NODE_ARRAY: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static CAPTURED_AS_NODE_ARRAY: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static CAPTURED_FACTORY_NODE_ARRAY: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static CAPTURED_AGGREGATE_CHILDREN_FLAGS: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static CAPTURED_BASE_DECLARATION: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static CAPTURED_TYPE_REFERENCE_NODE: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static CAPTURED_PARSE_NON_ARRAY_TYPE: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static CAPTURED_PARSE_POSTFIX_TYPE_OR_HIGHER: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static CAPTURED_CREATE_TOKEN: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static CAPTURED_BASE_TOKEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static CAPTURED_CREATE_IDENTIFIER: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static CAPTURED_PARSE_IDENTIFIER_NAME: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static CAPTURED_PARSE_IDENTIFIER: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static CAPTURED_UNION_OR_INTERSECTION_TYPE: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static CAPTURED_UNION_INTERSECTION_WRAPPER: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static CAPTURED_TYPE_OPERATOR_OR_HIGHER: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static CAPTURED_CONFLICT_MARKER_TRIVIA: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static CAPTURED_LIST_TERMINATOR: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static CAPTURED_PARSE_LIST_ELEMENT: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static CAPTURED_CURRENT_NODE: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static CAPTURED_FUNCTION_TYPE_START: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static CAPTURED_LOOK_AHEAD: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static CAPTURED_SPECULATION_HELPER: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static CAPTURED_METHOD0_RETURN: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static CAPTURED_METHOD2_RETURN: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static OPTIONAL_TOKEN_ADVANCE: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static CAPTURED_PARSE_TOKEN_NODE: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static CAPTURED_PARSE_EXPECTED_SUCCESS: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static CAPTURED_IDENTIFIER_TOKEN_PREDICATE: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static CAPTURED_UPVALUE_RETURN: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static CAPTURED_UPVALUE_BITMASK_PREDICATE: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static CAPTURED_UPVALUE_NUMERIC_PREDICATE: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static HAS_OWN_PROPERTY_CALL: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static CAPTURED_HAS_PROPERTY_PAIR_PREDICATE: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static CAPTURED_CHILD_FLAG_REDUCER: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static CAPTURED_STRING_CHAR_CODE_AT: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static CAPTURED_CHARCODE_EQ_ADVANCE: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static CAPTURED_STRING_CODE_POINT_AT: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static STRING_CODE_POINT_AT: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static PLAIN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static CONDITIONAL_BOUNDARY: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static MISS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static CLOSURE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static NATIVE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static ARROW: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

    let mut kind = "non-object";
    let name = lejit_call_dispatch_name(rt, callee);
    if let Value::Object(id) = callee {
        match &rt.obj(*id).internal_kind {
            crate::value::InternalKind::Closure(c) => {
                kind = "closure";
                CLOSURE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if c.is_arrow {
                    ARROW.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
            }
            crate::value::InternalKind::Function(_) => {
                kind = "native";
                NATIVE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
            _ => kind = "object-non-callable",
        }
    }

    let calls = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    match outcome {
        "pre-root-captured" => {
            PRE_ROOT_CAPTURED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "pre-root-numeric-leaf" => {
            PRE_ROOT_NUMERIC_LEAF.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "upvalue" => {
            UPVALUE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "post-root-captured" => {
            POST_ROOT_CAPTURED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "numeric-leaf" => {
            NUMERIC_LEAF.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "numeric-predicate-leaf" | "pre-root-numeric-predicate-leaf" => {
            NUMERIC_PREDICATE_LEAF.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "scanner-linebreak-predicate-leaf" | "pre-root-scanner-linebreak-predicate-leaf" => {
            SCANNER_LINEBREAK_PREDICATE_LEAF.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "numeric-multi-arg-predicate-leaf" | "pre-root-numeric-multi-arg-predicate-leaf" => {
            NUMERIC_MULTI_ARG_PREDICATE_LEAF.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "numeric-control-leaf" | "pre-root-numeric-control-leaf" => {
            NUMERIC_CONTROL_LEAF.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "static-prop-store-return" | "pre-root-static-prop-store-return" => {
            STATIC_PROP_STORE_RETURN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "composed-static-prop-store-return" | "pre-root-composed-static-prop-store-return" => {
            COMPOSED_STATIC_PROP_STORE_RETURN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "truthy-guard-undefined" | "pre-root-truthy-guard-undefined" => {
            TRUTHY_GUARD_UNDEFINED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "captured-falsy-guard-undefined" | "pre-root-captured-falsy-guard-undefined" => {
            CAPTURED_FALSY_GUARD_UNDEFINED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "static-prop-truthy-predicate" | "pre-root-static-prop-truthy-predicate" => {
            STATIC_PROP_TRUTHY_PREDICATE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "fixed-field-constructor" => {
            FIXED_FIELD_CONSTRUCTOR.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "cached-constructor-arg-neg1-neg1" | "pre-root-cached-constructor-arg-neg1-neg1" => {
            CACHED_CONSTRUCTOR_ARG_NEG1_NEG1.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "counted-constructor-arg-zero-zero" | "pre-root-counted-constructor-arg-zero-zero" => {
            COUNTED_CONSTRUCTOR_ARG_ZERO_ZERO.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "forward-create-base-node" | "pre-root-forward-create-base-node" => {
            FORWARD_CREATE_BASE_NODE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "finish-node-flags" | "pre-root-finish-node-flags" => {
            FINISH_NODE_FLAGS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "string-guard-forward-or-return" | "pre-root-string-guard-forward-or-return" => {
            STRING_GUARD_FORWARD_OR_RETURN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "leading-pair-string-escape" | "pre-root-leading-pair-string-escape" => {
            LEADING_PAIR_STRING_ESCAPE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "captured-map-intern" | "pre-root-captured-map-intern" => {
            CAPTURED_MAP_INTERN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "captured-string-keyword-map-classifier"
        | "pre-root-captured-string-keyword-map-classifier" => {
            CAPTURED_STRING_KEYWORD_MAP_CLASSIFIER
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "captured-method-const-object-fields" | "pre-root-captured-method-const-object-fields" => {
            CAPTURED_METHOD_CONST_OBJECT_FIELDS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "captured-const-forward1" | "pre-root-captured-const-forward1" => {
            CAPTURED_CONST_FORWARD1.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "captured-const-arg0-forward2" | "pre-root-captured-const-arg0-forward2" => {
            CAPTURED_CONST_ARG0_FORWARD2.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "captured-increment-return-arg" | "pre-root-captured-increment-return-arg" => {
            CAPTURED_INCREMENT_RETURN_ARG.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "captured-method0-assign-upvalue" | "pre-root-captured-method0-assign-upvalue" => {
            CAPTURED_METHOD0_ASSIGN_UPVALUE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "captured-numeric-false-guard-forward0"
        | "pre-root-captured-numeric-false-guard-forward0" => {
            CAPTURED_NUMERIC_FALSE_GUARD_FORWARD0
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "captured-jsdoc-token-ascii" | "pre-root-captured-jsdoc-token-ascii" => {
            CAPTURED_JSDOC_TOKEN_ASCII.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "captured-scan-identifier-ascii" | "pre-root-captured-scan-identifier-ascii" => {
            CAPTURED_SCAN_IDENTIFIER_ASCII.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "captured-speculation-transaction" | "pre-root-captured-speculation-transaction" => {
            CAPTURED_SPECULATION_TRANSACTION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "captured-context-flag-outside" | "pre-root-captured-context-flag-outside" => {
            CAPTURED_CONTEXT_FLAG_OUTSIDE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "captured-create-node-array" | "pre-root-captured-create-node-array" => {
            CAPTURED_CREATE_NODE_ARRAY.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "captured-as-node-array" | "pre-root-captured-as-node-array" => {
            CAPTURED_AS_NODE_ARRAY.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "captured-factory-node-array" | "pre-root-captured-factory-node-array" => {
            CAPTURED_FACTORY_NODE_ARRAY.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "captured-aggregate-children-flags" | "pre-root-captured-aggregate-children-flags" => {
            CAPTURED_AGGREGATE_CHILDREN_FLAGS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "captured-base-declaration" | "pre-root-captured-base-declaration" => {
            CAPTURED_BASE_DECLARATION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "captured-type-reference-node" | "pre-root-captured-type-reference-node" => {
            CAPTURED_TYPE_REFERENCE_NODE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "captured-parse-non-array-type" | "pre-root-captured-parse-non-array-type" => {
            CAPTURED_PARSE_NON_ARRAY_TYPE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "captured-parse-postfix-type-or-higher"
        | "pre-root-captured-parse-postfix-type-or-higher" => {
            CAPTURED_PARSE_POSTFIX_TYPE_OR_HIGHER
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "captured-create-token" | "pre-root-captured-create-token" => {
            CAPTURED_CREATE_TOKEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "captured-base-token" | "pre-root-captured-base-token" => {
            CAPTURED_BASE_TOKEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "captured-create-identifier" | "pre-root-captured-create-identifier" => {
            CAPTURED_CREATE_IDENTIFIER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "captured-parse-identifier-name" | "pre-root-captured-parse-identifier-name" => {
            CAPTURED_PARSE_IDENTIFIER_NAME.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "captured-parse-identifier" | "pre-root-captured-parse-identifier" => {
            CAPTURED_PARSE_IDENTIFIER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "captured-union-or-intersection-type" | "pre-root-captured-union-or-intersection-type" => {
            CAPTURED_UNION_OR_INTERSECTION_TYPE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "captured-union-intersection-wrapper" | "pre-root-captured-union-intersection-wrapper" => {
            CAPTURED_UNION_INTERSECTION_WRAPPER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "captured-type-operator-or-higher" | "pre-root-captured-type-operator-or-higher" => {
            CAPTURED_TYPE_OPERATOR_OR_HIGHER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "captured-conflict-marker-trivia" | "pre-root-captured-conflict-marker-trivia" => {
            CAPTURED_CONFLICT_MARKER_TRIVIA.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "captured-list-terminator" | "pre-root-captured-list-terminator" => {
            CAPTURED_LIST_TERMINATOR.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "captured-parse-list-element" | "pre-root-captured-parse-list-element" => {
            CAPTURED_PARSE_LIST_ELEMENT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "captured-current-node" | "pre-root-captured-current-node" => {
            CAPTURED_CURRENT_NODE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "captured-function-type-start" | "pre-root-captured-function-type-start" => {
            CAPTURED_FUNCTION_TYPE_START.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "captured-look-ahead" | "pre-root-captured-look-ahead" => {
            CAPTURED_LOOK_AHEAD.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "captured-speculation-helper" | "pre-root-captured-speculation-helper" => {
            CAPTURED_SPECULATION_HELPER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "captured-method0-return" | "pre-root-captured-method0-return" => {
            CAPTURED_METHOD0_RETURN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "captured-method2-return" | "pre-root-captured-method2-return" => {
            CAPTURED_METHOD2_RETURN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "optional-token-advance" | "pre-root-optional-token-advance" => {
            OPTIONAL_TOKEN_ADVANCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "captured-parse-token-node" | "pre-root-captured-parse-token-node" => {
            CAPTURED_PARSE_TOKEN_NODE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "captured-parse-expected-success" | "pre-root-captured-parse-expected-success" => {
            CAPTURED_PARSE_EXPECTED_SUCCESS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "captured-identifier-token-predicate" | "pre-root-captured-identifier-token-predicate" => {
            CAPTURED_IDENTIFIER_TOKEN_PREDICATE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "captured-upvalue-return" | "pre-root-captured-upvalue-return" => {
            CAPTURED_UPVALUE_RETURN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "captured-upvalue-bitmask-predicate" | "pre-root-captured-upvalue-bitmask-predicate" => {
            CAPTURED_UPVALUE_BITMASK_PREDICATE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "captured-upvalue-numeric-predicate" | "pre-root-captured-upvalue-numeric-predicate" => {
            CAPTURED_UPVALUE_NUMERIC_PREDICATE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "has-own-property-call" | "pre-root-has-own-property-call" => {
            HAS_OWN_PROPERTY_CALL.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "captured-has-property-pair-predicate"
        | "pre-root-captured-has-property-pair-predicate" => {
            CAPTURED_HAS_PROPERTY_PAIR_PREDICATE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "captured-child-flag-reducer" | "pre-root-captured-child-flag-reducer" => {
            CAPTURED_CHILD_FLAG_REDUCER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "captured-string-char-code-at" | "pre-root-captured-string-char-code-at" => {
            CAPTURED_STRING_CHAR_CODE_AT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "captured-charcode-eq-advance" | "pre-root-captured-charcode-eq-advance" => {
            CAPTURED_CHARCODE_EQ_ADVANCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "captured-string-code-point-at" | "pre-root-captured-string-code-point-at" => {
            CAPTURED_STRING_CODE_POINT_AT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "string-code-point-at" | "pre-root-string-code-point-at" => {
            STRING_CODE_POINT_AT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "plain" => {
            PLAIN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        "conditional-boundary" => {
            CONDITIONAL_BOUNDARY.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        _ => {
            MISS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    }
    if cruft_env_var_os("CRUFT_LEJIT_SCANNER_CODE_UNIT_PREDICATE_CALL_FAST_PROBE").is_some() {
        let scanner_source_text = if let Value::Object(id) = callee {
            match &rt.obj(*id).internal_kind {
                crate::value::InternalKind::Closure(c) => {
                    c.proto.source_text.as_ref().map(|source| source.as_str())
                }
                _ => None,
            }
        } else {
            None
        };
        record_scanner_code_unit_predicate_callfast(
            scanner_source_text,
            outcome,
            kind,
            &name,
            argc,
        );
    }
    if outcome == "miss"
        && kind == "closure"
        && cruft_env_var_os("CRUFT_LEJIT_CALL_FAST_MISS_TRACE").is_some()
    {
        eprintln!("[lejit-call-fast-miss] name={} argc={}", name, argc);
    }
    if calls <= 16 || calls.is_power_of_two() {
        eprintln!(
            "[lejit-call-fast-admission] calls={} pre_root_captured={} pre_root_numeric_leaf={} upvalue={} post_root_captured={} numeric_leaf={} numeric_predicate_leaf={} scanner_linebreak_predicate_leaf={} numeric_multi_arg_predicate_leaf={} numeric_control_leaf={} static_prop_store_return={} composed_static_prop_store_return={} truthy_guard_undefined={} captured_falsy_guard_undefined={} static_prop_truthy_predicate={} fixed_field_constructor={} cached_constructor_arg_neg1_neg1={} counted_constructor_arg_zero_zero={} forward_create_base_node={} finish_node_flags={} string_guard_forward_or_return={} leading_pair_string_escape={} captured_map_intern={} captured_string_keyword_map_classifier={} captured_method_const_object_fields={} captured_const_forward1={} captured_const_arg0_forward2={} captured_increment_return_arg={} captured_method0_assign_upvalue={} captured_numeric_false_guard_forward0={} captured_jsdoc_token_ascii={} captured_scan_identifier_ascii={} captured_speculation_transaction={} captured_context_flag_outside={} captured_create_node_array={} captured_as_node_array={} captured_factory_node_array={} captured_aggregate_children_flags={} captured_base_declaration={} captured_type_reference_node={} captured_parse_non_array_type={} captured_parse_postfix_type_or_higher={} captured_create_token={} captured_base_token={} captured_create_identifier={} captured_parse_identifier_name={} captured_parse_identifier={} captured_union_or_intersection_type={} captured_union_intersection_wrapper={} captured_type_operator_or_higher={} captured_conflict_marker_trivia={} captured_list_terminator={} captured_parse_list_element={} captured_current_node={} captured_function_type_start={} captured_look_ahead={} captured_speculation_helper={} captured_method0_return={} captured_method2_return={} optional_token_advance={} captured_parse_token_node={} captured_parse_expected_success={} captured_identifier_token_predicate={} captured_upvalue_return={} captured_upvalue_bitmask_predicate={} captured_upvalue_numeric_predicate={} has_own_property_call={} captured_has_property_pair_predicate={} captured_child_flag_reducer={} captured_string_char_code_at={} captured_charcode_eq_advance={} scanner_charcode_isdigit_pair_attempt={} scanner_charcode_isdigit_pair_fused={} scanner_charcode_isdigit_pair_fail_closed={} captured_string_code_point_at={} string_code_point_at={} plain={} conditional_boundary={} miss={} closure={} native={} arrow={} last_outcome={} last_kind={} last_name={} last_argc={}",
            calls,
            PRE_ROOT_CAPTURED.load(std::sync::atomic::Ordering::Relaxed),
            PRE_ROOT_NUMERIC_LEAF.load(std::sync::atomic::Ordering::Relaxed),
            UPVALUE.load(std::sync::atomic::Ordering::Relaxed),
            POST_ROOT_CAPTURED.load(std::sync::atomic::Ordering::Relaxed),
            NUMERIC_LEAF.load(std::sync::atomic::Ordering::Relaxed),
            NUMERIC_PREDICATE_LEAF.load(std::sync::atomic::Ordering::Relaxed),
            SCANNER_LINEBREAK_PREDICATE_LEAF.load(std::sync::atomic::Ordering::Relaxed),
            NUMERIC_MULTI_ARG_PREDICATE_LEAF.load(std::sync::atomic::Ordering::Relaxed),
            NUMERIC_CONTROL_LEAF.load(std::sync::atomic::Ordering::Relaxed),
            STATIC_PROP_STORE_RETURN.load(std::sync::atomic::Ordering::Relaxed),
            COMPOSED_STATIC_PROP_STORE_RETURN.load(std::sync::atomic::Ordering::Relaxed),
            TRUTHY_GUARD_UNDEFINED.load(std::sync::atomic::Ordering::Relaxed),
            CAPTURED_FALSY_GUARD_UNDEFINED.load(std::sync::atomic::Ordering::Relaxed),
            STATIC_PROP_TRUTHY_PREDICATE.load(std::sync::atomic::Ordering::Relaxed),
            FIXED_FIELD_CONSTRUCTOR.load(std::sync::atomic::Ordering::Relaxed),
            CACHED_CONSTRUCTOR_ARG_NEG1_NEG1.load(std::sync::atomic::Ordering::Relaxed),
            COUNTED_CONSTRUCTOR_ARG_ZERO_ZERO.load(std::sync::atomic::Ordering::Relaxed),
            FORWARD_CREATE_BASE_NODE.load(std::sync::atomic::Ordering::Relaxed),
            FINISH_NODE_FLAGS.load(std::sync::atomic::Ordering::Relaxed),
            STRING_GUARD_FORWARD_OR_RETURN.load(std::sync::atomic::Ordering::Relaxed),
            LEADING_PAIR_STRING_ESCAPE.load(std::sync::atomic::Ordering::Relaxed),
            CAPTURED_MAP_INTERN.load(std::sync::atomic::Ordering::Relaxed),
            CAPTURED_STRING_KEYWORD_MAP_CLASSIFIER.load(std::sync::atomic::Ordering::Relaxed),
            CAPTURED_METHOD_CONST_OBJECT_FIELDS.load(std::sync::atomic::Ordering::Relaxed),
            CAPTURED_CONST_FORWARD1.load(std::sync::atomic::Ordering::Relaxed),
            CAPTURED_CONST_ARG0_FORWARD2.load(std::sync::atomic::Ordering::Relaxed),
            CAPTURED_INCREMENT_RETURN_ARG.load(std::sync::atomic::Ordering::Relaxed),
            CAPTURED_METHOD0_ASSIGN_UPVALUE.load(std::sync::atomic::Ordering::Relaxed),
            CAPTURED_NUMERIC_FALSE_GUARD_FORWARD0.load(std::sync::atomic::Ordering::Relaxed),
            CAPTURED_JSDOC_TOKEN_ASCII.load(std::sync::atomic::Ordering::Relaxed),
            CAPTURED_SCAN_IDENTIFIER_ASCII.load(std::sync::atomic::Ordering::Relaxed),
            CAPTURED_SPECULATION_TRANSACTION.load(std::sync::atomic::Ordering::Relaxed),
            CAPTURED_CONTEXT_FLAG_OUTSIDE.load(std::sync::atomic::Ordering::Relaxed),
            CAPTURED_CREATE_NODE_ARRAY.load(std::sync::atomic::Ordering::Relaxed),
            CAPTURED_AS_NODE_ARRAY.load(std::sync::atomic::Ordering::Relaxed),
            CAPTURED_FACTORY_NODE_ARRAY.load(std::sync::atomic::Ordering::Relaxed),
            CAPTURED_AGGREGATE_CHILDREN_FLAGS.load(std::sync::atomic::Ordering::Relaxed),
            CAPTURED_BASE_DECLARATION.load(std::sync::atomic::Ordering::Relaxed),
            CAPTURED_TYPE_REFERENCE_NODE.load(std::sync::atomic::Ordering::Relaxed),
            CAPTURED_PARSE_NON_ARRAY_TYPE.load(std::sync::atomic::Ordering::Relaxed),
            CAPTURED_PARSE_POSTFIX_TYPE_OR_HIGHER.load(std::sync::atomic::Ordering::Relaxed),
            CAPTURED_CREATE_TOKEN.load(std::sync::atomic::Ordering::Relaxed),
            CAPTURED_BASE_TOKEN.load(std::sync::atomic::Ordering::Relaxed),
            CAPTURED_CREATE_IDENTIFIER.load(std::sync::atomic::Ordering::Relaxed),
            CAPTURED_PARSE_IDENTIFIER_NAME.load(std::sync::atomic::Ordering::Relaxed),
            CAPTURED_PARSE_IDENTIFIER.load(std::sync::atomic::Ordering::Relaxed),
            CAPTURED_UNION_OR_INTERSECTION_TYPE.load(std::sync::atomic::Ordering::Relaxed),
            CAPTURED_UNION_INTERSECTION_WRAPPER.load(std::sync::atomic::Ordering::Relaxed),
            CAPTURED_TYPE_OPERATOR_OR_HIGHER.load(std::sync::atomic::Ordering::Relaxed),
            CAPTURED_CONFLICT_MARKER_TRIVIA.load(std::sync::atomic::Ordering::Relaxed),
            CAPTURED_LIST_TERMINATOR.load(std::sync::atomic::Ordering::Relaxed),
            CAPTURED_PARSE_LIST_ELEMENT.load(std::sync::atomic::Ordering::Relaxed),
            CAPTURED_CURRENT_NODE.load(std::sync::atomic::Ordering::Relaxed),
            CAPTURED_FUNCTION_TYPE_START.load(std::sync::atomic::Ordering::Relaxed),
            CAPTURED_LOOK_AHEAD.load(std::sync::atomic::Ordering::Relaxed),
            CAPTURED_SPECULATION_HELPER.load(std::sync::atomic::Ordering::Relaxed),
            CAPTURED_METHOD0_RETURN.load(std::sync::atomic::Ordering::Relaxed),
            CAPTURED_METHOD2_RETURN.load(std::sync::atomic::Ordering::Relaxed),
            OPTIONAL_TOKEN_ADVANCE.load(std::sync::atomic::Ordering::Relaxed),
            CAPTURED_PARSE_TOKEN_NODE.load(std::sync::atomic::Ordering::Relaxed),
            CAPTURED_PARSE_EXPECTED_SUCCESS.load(std::sync::atomic::Ordering::Relaxed),
            CAPTURED_IDENTIFIER_TOKEN_PREDICATE.load(std::sync::atomic::Ordering::Relaxed),
            CAPTURED_UPVALUE_RETURN.load(std::sync::atomic::Ordering::Relaxed),
            CAPTURED_UPVALUE_BITMASK_PREDICATE.load(std::sync::atomic::Ordering::Relaxed),
            CAPTURED_UPVALUE_NUMERIC_PREDICATE.load(std::sync::atomic::Ordering::Relaxed),
            HAS_OWN_PROPERTY_CALL.load(std::sync::atomic::Ordering::Relaxed),
            CAPTURED_HAS_PROPERTY_PAIR_PREDICATE
                .load(std::sync::atomic::Ordering::Relaxed),
            CAPTURED_CHILD_FLAG_REDUCER.load(std::sync::atomic::Ordering::Relaxed),
            CAPTURED_STRING_CHAR_CODE_AT.load(std::sync::atomic::Ordering::Relaxed),
            CAPTURED_CHARCODE_EQ_ADVANCE.load(std::sync::atomic::Ordering::Relaxed),
            SCANNER_CHARCODE_ISDIGIT_PAIR_ATTEMPT.load(std::sync::atomic::Ordering::Relaxed),
            SCANNER_CHARCODE_ISDIGIT_PAIR_FUSED.load(std::sync::atomic::Ordering::Relaxed),
            SCANNER_CHARCODE_ISDIGIT_PAIR_FAIL_CLOSED.load(std::sync::atomic::Ordering::Relaxed),
            CAPTURED_STRING_CODE_POINT_AT.load(std::sync::atomic::Ordering::Relaxed),
            STRING_CODE_POINT_AT.load(std::sync::atomic::Ordering::Relaxed),
            PLAIN.load(std::sync::atomic::Ordering::Relaxed),
            CONDITIONAL_BOUNDARY.load(std::sync::atomic::Ordering::Relaxed),
            MISS.load(std::sync::atomic::Ordering::Relaxed),
            CLOSURE.load(std::sync::atomic::Ordering::Relaxed),
            NATIVE.load(std::sync::atomic::Ordering::Relaxed),
            ARROW.load(std::sync::atomic::Ordering::Relaxed),
            outcome,
            kind,
            name,
            argc
        );
    }
}

pub(super) fn record_callfunction_no_root_fast_shell_hit(
    rt: &Runtime,
    callee: &Value,
    argc: usize,
    outcome: &'static str,
    async_resume_call_pre_root_t0: Option<std::time::Instant>,
    async_resume_call_total_t0: Option<std::time::Instant>,
) {
    if let Some(total_t0) = async_resume_call_total_t0 {
        record_async_await_resume_call_timing(
            async_resume_call_pre_root_t0
                .map(|t| t.elapsed().as_nanos() as u64)
                .unwrap_or(0),
            0,
            0,
            0,
            total_t0.elapsed().as_nanos() as u64,
        );
    }
    record_lejit_call_fast_admission(rt, callee, argc, outcome);
}

pub(super) fn record_callfunction_pre_root_phase_fast_shell_hit(
    rt: &Runtime,
    callee: &Value,
    argc: usize,
    outcome: &'static str,
    pre_root_guard_ns: u128,
    pre_root_shell_t0: Option<std::time::Instant>,
    pre_root_phase_t0: Option<std::time::Instant>,
    async_resume_call_pre_root_t0: Option<std::time::Instant>,
    async_resume_call_total_t0: Option<std::time::Instant>,
) {
    if runtime_env_truthy("CRUFT_LEJIT_PACKED_RANGE_MEMBERSHIP_GATE_TRACE")
        && matches!(
            callee,
            Value::Object(id)
                if matches!(&rt.obj(*id).internal_kind, InternalKind::Closure(c)
                    if c.proto.display_name == "isInAstralSet")
        )
    {
        static ROUTER_TRACE_CALLS: AtomicU64 = AtomicU64::new(0);
        let call = ROUTER_TRACE_CALLS.fetch_add(1, Ordering::Relaxed) + 1;
        if call <= 4 || call.is_power_of_two() {
            eprintln!(
                "[packed-range-membership-router] call={} selected_outcome={}",
                call, outcome,
            );
        }
    }
    let shell_ns = pre_root_shell_t0
        .map(|t| t.elapsed().as_nanos())
        .unwrap_or(0);
    let total_ns = pre_root_phase_t0
        .map(|t| t.elapsed().as_nanos())
        .unwrap_or(0);
    record_lejit_pre_root_captured_phase("hit", argc, pre_root_guard_ns, shell_ns, total_ns);
    record_callfunction_no_root_fast_shell_hit(
        rt,
        callee,
        argc,
        outcome,
        async_resume_call_pre_root_t0,
        async_resume_call_total_t0,
    );
}

pub(super) fn record_lejit_callmethod_candidate_trace(
    rt: &Runtime,
    frame: &Frame<'_>,
    site_pc: usize,
    argc: usize,
    method_name: Option<&str>,
    getprop_site_pc: Option<usize>,
    method: &Value,
    receiver: &Value,
    args: &[Value],
) {
    if !lejit_callmethod_candidate_trace_enabled() {
        return;
    }
    let interesting_site = matches!(site_pc, 3010 | 3220 | 3222 | 3223)
        || matches!(getprop_site_pc, Some(3001 | 3217 | 3219 | 3220))
        || matches!(method_name, Some("slice" | "exec" | "trimStart" | "test"));
    if !scanner_jump_window_is_scan_frame(rt, frame)
        && !matches!(method_name, Some("exec" | "trimStart" | "test"))
    {
        return;
    }
    if !interesting_site {
        return;
    }
    static ROWS: AtomicU64 = AtomicU64::new(0);
    let row = ROWS.fetch_add(1, Ordering::Relaxed) + 1;
    if row > 128 && !row.is_power_of_two() {
        return;
    }
    let arg_tags = args
        .iter()
        .take(4)
        .map(|v| describe_value_for_diag(rt, v))
        .collect::<Vec<_>>()
        .join(",");
    let method_kind = match method {
        Value::Object(id) => rt.obj(*id).internal_kind.kind_name(),
        Value::Undefined => "undefined",
        Value::Null => "null",
        Value::Boolean(_) => "boolean",
        Value::Number(_) => "number",
        Value::BigInt(_) => "bigint",
        Value::Symbol(_) => "symbol",
        Value::String(_) => "string",
    };
    let op = op_trace_detail(frame.bytecode, site_pc).unwrap_or_else(|| "op=<unknown>".into());
    let window = op_window_trace(frame.bytecode, site_pc, 10).join("|");
    eprintln!(
        "[lejit-callmethod-candidate] row={} frame={} site_pc={} getprop_site_pc={:?} op={} argc={} method_name={} method_kind={} method={} receiver={} args=[{}] stack_len={} window=[{}]",
        row,
        frame
            .executing_function
            .and_then(|id| match &rt.obj(id).internal_kind {
                crate::value::InternalKind::Closure(c) => Some(c.proto.display_name.as_str()),
                crate::value::InternalKind::Function(f) => Some(f.name.as_str()),
                _ => None,
            })
            .unwrap_or("<module>"),
        site_pc,
        getprop_site_pc,
        op,
        argc,
        method_name.unwrap_or("<unknown>"),
        method_kind,
        describe_value_for_diag(rt, method),
        describe_value_for_diag(rt, receiver),
        arg_tags,
        frame.operand_stack.len(),
        window
    );
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct CallMethodSiteStabilityKey {
    proto_ptr: usize,
    site_pc: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CallMethodSiteStabilityShape {
    receiver_kind: &'static str,
    receiver_shape: usize,
    method_kind: &'static str,
    method_id: usize,
    callee_proto: usize,
    argc: usize,
}

#[derive(Clone, Copy, Debug)]
struct CallMethodSiteStabilityState {
    first: CallMethodSiteStabilityShape,
    last: CallMethodSiteStabilityShape,
    hits: u64,
    changes: u64,
}

pub(super) fn record_lejit_callmethod_site_stability_trace(
    rt: &Runtime,
    frame: &Frame<'_>,
    site_pc: usize,
    argc: usize,
    method_name: Option<&str>,
    method: &Value,
    receiver: &Value,
) {
    if !lejit_callmethod_site_stability_trace_enabled() {
        return;
    }

    let receiver_kind = match receiver {
        Value::Object(id) => rt.obj(*id).internal_kind.kind_name(),
        Value::Undefined => "undefined",
        Value::Null => "null",
        Value::Boolean(_) => "boolean",
        Value::Number(_) => "number",
        Value::BigInt(_) => "bigint",
        Value::Symbol(_) => "symbol",
        Value::String(_) => "string",
    };
    let receiver_shape = match receiver {
        Value::Object(id) => rt
            .obj(*id)
            .shape
            .as_ref()
            .map(|shape| std::rc::Rc::as_ptr(shape) as usize)
            .unwrap_or(0),
        _ => 0,
    };
    let (method_kind, method_id, callee_proto) = match method {
        Value::Object(id) => {
            let object = rt.obj(*id);
            let proto = match &object.internal_kind {
                InternalKind::Closure(c) => std::rc::Rc::as_ptr(&c.proto) as usize,
                _ => 0,
            };
            (object.internal_kind.kind_name(), id.0, proto)
        }
        Value::Undefined => ("undefined", 0, 0),
        Value::Null => ("null", 0, 0),
        Value::Boolean(_) => ("boolean", 0, 0),
        Value::Number(_) => ("number", 0, 0),
        Value::BigInt(_) => ("bigint", 0, 0),
        Value::Symbol(_) => ("symbol", 0, 0),
        Value::String(_) => ("string", 0, 0),
    };
    let sample = CallMethodSiteStabilityShape {
        receiver_kind,
        receiver_shape,
        method_kind,
        method_id: method_id as usize,
        callee_proto,
        argc,
    };
    let key = CallMethodSiteStabilityKey {
        proto_ptr: frame.bytecode.as_ptr() as usize,
        site_pc,
    };
    static SITES: OnceLock<
        Mutex<HashMap<CallMethodSiteStabilityKey, CallMethodSiteStabilityState>>,
    > = OnceLock::new();
    let sites = SITES.get_or_init(|| Mutex::new(HashMap::new()));
    let Ok(mut sites) = sites.lock() else {
        return;
    };
    let state = sites.entry(key).or_insert(CallMethodSiteStabilityState {
        first: sample,
        last: sample,
        hits: 0,
        changes: 0,
    });
    state.hits += 1;
    let changed = state.last != sample;
    if changed {
        state.changes += 1;
        state.last = sample;
    }
    let should_emit = state.hits <= 3 || changed || state.hits.is_power_of_two();
    if !should_emit {
        return;
    }
    eprintln!(
        "[lejit-callmethod-site-stability] proto=0x{:x} site_pc={} hits={} changes={} stable={} argc={} method_label={} receiver_kind={} receiver_shape=0x{:x} method_kind={} method_id={} callee_proto=0x{:x} first_receiver_shape=0x{:x} first_method_id={} first_callee_proto=0x{:x}",
        key.proto_ptr,
        site_pc,
        state.hits,
        state.changes,
        state.changes == 0,
        argc,
        method_name.unwrap_or("<unknown>"),
        receiver_kind,
        receiver_shape,
        method_kind,
        method_id,
        callee_proto,
        state.first.receiver_shape,
        state.first.method_id,
        state.first.callee_proto,
    );
}

pub(super) fn record_lejit_call_arity_shape(rt: &Runtime, callee: &Value, argc: usize) {
    if !lejit_call_arity_shape_counters_enabled() {
        return;
    }
    static CALLS: AtomicU64 = AtomicU64::new(0);
    static CLOSURE_CALLS: AtomicU64 = AtomicU64::new(0);
    static NATIVE_CALLS: AtomicU64 = AtomicU64::new(0);
    static PARAMS_EQ_ARGC: AtomicU64 = AtomicU64::new(0);
    static PARAMS_LT_ARGC: AtomicU64 = AtomicU64::new(0);
    static PARAMS_GT_ARGC: AtomicU64 = AtomicU64::new(0);
    static ARG0: AtomicU64 = AtomicU64::new(0);
    static ARG1: AtomicU64 = AtomicU64::new(0);
    static ARG2: AtomicU64 = AtomicU64::new(0);
    static ARG3PLUS: AtomicU64 = AtomicU64::new(0);
    static ARROW: AtomicU64 = AtomicU64::new(0);
    static DYNAMIC_THIS: AtomicU64 = AtomicU64::new(0);
    static INELIGIBLE: AtomicU64 = AtomicU64::new(0);
    static NON_CALLABLE: AtomicU64 = AtomicU64::new(0);
    static NON_CALLABLE_TRACE_ROWS: AtomicU64 = AtomicU64::new(0);

    let mut last_kind = "non-object";
    let mut last_name = String::new();
    let mut last_params = 0usize;
    let mut non_callable_detail = String::new();
    match callee {
        Value::Object(id) => match &rt.obj(*id).internal_kind {
            crate::value::InternalKind::Closure(c) => {
                last_kind = "closure";
                last_name = c.proto.display_name.to_string();
                last_params = c.proto.params as usize;
                CLOSURE_CALLS.fetch_add(1, Ordering::Relaxed);
                match last_params.cmp(&argc) {
                    std::cmp::Ordering::Equal => {
                        PARAMS_EQ_ARGC.fetch_add(1, Ordering::Relaxed);
                    }
                    std::cmp::Ordering::Less => {
                        PARAMS_LT_ARGC.fetch_add(1, Ordering::Relaxed);
                    }
                    std::cmp::Ordering::Greater => {
                        PARAMS_GT_ARGC.fetch_add(1, Ordering::Relaxed);
                    }
                }
                if c.is_arrow {
                    ARROW.fetch_add(1, Ordering::Relaxed);
                }
                if proto_reads_dynamic_this(c.proto.as_ref())
                    || proto_is_accessor_tearoff(c.proto.as_ref())
                {
                    DYNAMIC_THIS.fetch_add(1, Ordering::Relaxed);
                }
                if c.proto.is_class_constructor
                    || c.proto.is_async
                    || c.proto.is_generator
                    || c.jit_disabled.get()
                {
                    INELIGIBLE.fetch_add(1, Ordering::Relaxed);
                }
            }
            crate::value::InternalKind::Function(f) => {
                last_kind = "native";
                last_name = f.name.clone();
                NATIVE_CALLS.fetch_add(1, Ordering::Relaxed);
            }
            _ => {
                last_kind = "object-non-callable";
                if lejit_object_non_callable_call_trace_enabled() {
                    let object = rt.obj(*id);
                    let keys: Vec<String> = object
                        .properties
                        .keys()
                        .take(8)
                        .map(|k| k.as_str().to_string())
                        .collect();
                    let tail = if object.properties.len() > keys.len() {
                        ",..."
                    } else {
                        ""
                    };
                    non_callable_detail = format!(
                        "kind={} keys=[{}{}] nkeys={}",
                        object.internal_kind.kind_name(),
                        keys.join(","),
                        tail,
                        object.properties.len()
                    );
                    if let Some(frame_detail) = lejit_active_frame_callsite_detail(rt) {
                        non_callable_detail.push(' ');
                        non_callable_detail.push_str(&frame_detail);
                    }
                }
                NON_CALLABLE.fetch_add(1, Ordering::Relaxed);
            }
        },
        _ => {
            if lejit_object_non_callable_call_trace_enabled() {
                let tag = match callee {
                    Value::Undefined => "undefined",
                    Value::Null => "null",
                    Value::Boolean(_) => "boolean",
                    Value::Number(_) => "number",
                    Value::String(_) => "string",
                    Value::BigInt(_) => "bigint",
                    Value::Symbol(_) => "symbol",
                    Value::Object(_) => "object",
                };
                non_callable_detail = format!("primitive={tag}");
            }
            NON_CALLABLE.fetch_add(1, Ordering::Relaxed);
        }
    }
    match argc {
        0 => ARG0.fetch_add(1, Ordering::Relaxed),
        1 => ARG1.fetch_add(1, Ordering::Relaxed),
        2 => ARG2.fetch_add(1, Ordering::Relaxed),
        _ => ARG3PLUS.fetch_add(1, Ordering::Relaxed),
    };

    let calls = CALLS.fetch_add(1, Ordering::Relaxed) + 1;
    if calls <= 16 || calls.is_power_of_two() {
        eprintln!(
            "[lejit-call-arity-shape] calls={} closures={} natives={} params_eq_argc={} params_lt_argc={} params_gt_argc={} argc0={} argc1={} argc2={} argc3plus={} arrow={} dynamic_this={} ineligible={} non_callable={} last_kind={} last_name={} last_params={} last_argc={}",
            calls,
            CLOSURE_CALLS.load(Ordering::Relaxed),
            NATIVE_CALLS.load(Ordering::Relaxed),
            PARAMS_EQ_ARGC.load(Ordering::Relaxed),
            PARAMS_LT_ARGC.load(Ordering::Relaxed),
            PARAMS_GT_ARGC.load(Ordering::Relaxed),
            ARG0.load(Ordering::Relaxed),
            ARG1.load(Ordering::Relaxed),
            ARG2.load(Ordering::Relaxed),
            ARG3PLUS.load(Ordering::Relaxed),
            ARROW.load(Ordering::Relaxed),
            DYNAMIC_THIS.load(Ordering::Relaxed),
            INELIGIBLE.load(Ordering::Relaxed),
            NON_CALLABLE.load(Ordering::Relaxed),
            last_kind,
            last_name,
            last_params,
            argc
        );
    }
    if !non_callable_detail.is_empty() {
        let row = NON_CALLABLE_TRACE_ROWS.fetch_add(1, Ordering::Relaxed) + 1;
        if row <= 64 || row.is_power_of_two() {
            eprintln!(
                "[lejit-object-noncallable-call] row={} calls={} argc={} detail={}",
                row, calls, argc, non_callable_detail
            );
        }
    }
}

fn lejit_active_frame_callsite_detail(rt: &Runtime) -> Option<String> {
    ACTIVE_FRAME_ALIASES.with(|frames| {
        let ptr = *frames.borrow().last()?;
        let frame: &Frame = unsafe { &*ptr.cast::<Frame<'_>>() };
        let function_name = frame
            .executing_function
            .and_then(|id| match &rt.obj(id).internal_kind {
                crate::value::InternalKind::Closure(c) => Some(c.proto.display_name.to_string()),
                crate::value::InternalKind::Function(f) => Some(f.name.clone()),
                _ => None,
            })
            .unwrap_or_else(|| "<module>".to_string());
        let url = if frame.source_url.is_empty() {
            "<unknown>"
        } else {
            frame.source_url
        };
        let loc = if frame.source_map.is_empty() || frame.line_starts.is_empty() {
            "loc=<unknown>".to_string()
        } else if let Some(i) = frame
            .source_map
            .iter()
            .rposition(|&(off, _)| off <= frame.pc)
        {
            let (_, span) = frame.source_map[i];
            let (line, col) =
                rusty_js_bytecode::byte_offset_to_line_col(frame.line_starts, span.start() as u32);
            format!("loc={line}:{col}")
        } else {
            "loc=<unknown>".to_string()
        };
        let op = op_trace_detail(frame.bytecode, frame.pc).unwrap_or_else(|| "op=<unknown>".into());
        let window = op_window_trace(frame.bytecode, frame.pc, 12).join("|");
        let local_names = [39usize]
            .into_iter()
            .map(|slot| {
                let name = frame
                    .locals_names
                    .get(slot)
                    .map(|d| d.name.as_str())
                    .unwrap_or("<missing>");
                format!("{slot}:{name}")
            })
            .collect::<Vec<_>>()
            .join(",");
        let upvalue_names = [0usize, 8, 20, 21, 24]
            .into_iter()
            .map(|slot| {
                let name = frame
                    .upvalue_names
                    .get(slot)
                    .map(|d| d.name.as_str())
                    .unwrap_or("<missing>");
                format!("{slot}:{name}")
            })
            .collect::<Vec<_>>()
            .join(",");
        Some(format!(
            "frame={} pc={} {} url={} stack_len={} op={} locals=[{}] upvalues=[{}] window=[{}]",
            function_name,
            frame.pc,
            loc,
            url,
            frame.operand_stack.len(),
            op,
            local_names,
            upvalue_names,
            window
        ))
    })
}

pub(super) fn trace_entry_ic_shape_guard_fact_probe(
    rt: &Runtime,
    compiled: &rusty_js_jit::CompiledFn,
    args: &[Value],
    ic_id: u32,
) {
    if !entry_ic_shape_guard_fact_probe_enabled() {
        return;
    }
    static EMITTED: AtomicBool = AtomicBool::new(false);
    if EMITTED.swap(true, Ordering::Relaxed) {
        return;
    }
    let descriptor = compiled
        .ic_site_descriptors
        .iter()
        .find(|descriptor| descriptor.site_id == ic_id);
    let descriptor_text = descriptor
        .map(|descriptor| {
            format!(
                "desc_kind={:?} desc_parse_index={} desc_pc={} desc_prop_idx={}",
                descriptor.kind, descriptor.parse_index, descriptor.pc, descriptor.prop_idx
            )
        })
        .unwrap_or_else(|| "desc=missing".to_string());
    let arg_shapes = args
        .iter()
        .enumerate()
        .map(|(idx, value)| match value {
            Value::Object(id) => {
                let obj = rt.obj(*id);
                let shape_ptr = obj
                    .shape
                    .as_ref()
                    .map(|shape| std::rc::Rc::as_ptr(shape) as usize)
                    .unwrap_or(0);
                format!(
                    "arg{idx}=obj{} shape=0x{shape_ptr:x} shape_slots={} dict_props={} array_dense={} array_packed={}",
                    id.0,
                    obj.shape_values.len(),
                    obj.properties.len(),
                    obj.array_dense,
                    obj.array_packed
                )
            }
            other => format!("arg{idx}={}", rt.type_of_value(other)),
        })
        .collect::<Vec<_>>()
        .join(";");
    eprintln!(
        "[entry-ic-shape-guard-fact] ic_id={} {} args=[{}] next=classify-entry-receiver-payload-domain-before-ic-publication",
        ic_id,
        descriptor_text,
        arg_shapes
    );
}

pub(super) fn trace_ic_shape_mismatch_deopt(
    frame: &Frame<'_>,
    rt_ptr: usize,
    site_pc: usize,
    ic_id: u32,
    ic_site_descriptors: &[rusty_js_jit::IcSiteDescriptor],
) {
    let snapshot = rusty_js_jit::stub_aarch64::ic_site_snapshot(ic_id);
    let site_count = rusty_js_jit::stub_aarch64::ic_site_count();
    let descriptor = ic_site_descriptors
        .iter()
        .find(|descriptor| descriptor.site_id == ic_id);
    let descriptor_text = descriptor
        .map(|descriptor| {
            format!(
                "desc_kind={:?} desc_parse_index={} desc_pc={} desc_prop_idx={}",
                descriptor.kind, descriptor.parse_index, descriptor.pc, descriptor.prop_idx
            )
        })
        .unwrap_or_else(|| "desc=missing".to_string());
    let rt = (rt_ptr != 0).then(|| unsafe { &*(rt_ptr as *const Runtime) });
    let mut object_locals = Vec::new();
    if let Some(rt) = rt {
        for (slot, value) in frame.locals.iter().enumerate() {
            let Value::Object(id) = value else {
                continue;
            };
            let name = frame
                .locals_names
                .get(slot)
                .map(|d| d.name.as_str())
                .unwrap_or("<missing>");
            let obj = rt.obj(*id);
            let shape_ptr = obj
                .shape
                .as_ref()
                .map(|shape| std::rc::Rc::as_ptr(shape) as usize)
                .unwrap_or(0);
            object_locals.push(format!(
                "{slot}:{name}=obj{} shape=0x{shape_ptr:x} shape_slots={} dict_props={} array_dense={} array_packed={}",
                id.0,
                obj.shape_values.len(),
                obj.properties.len(),
                obj.array_dense,
                obj.array_packed
            ));
            if object_locals.len() >= 12 {
                break;
            }
        }
    }
    let locals = if object_locals.is_empty() {
        "none".to_string()
    } else {
        object_locals.join(";")
    };
    match snapshot {
        Some(snapshot) => eprintln!(
            "[binary-trees-ic-shape-mismatch] site={site_pc} ic_id={ic_id} {descriptor_text} ic_sites={} state={:?} cached_shape=0x{:x} cached_slot={} miss_count={} degraded={} object_locals=[{}] next=classify-publication-vs-shape-churn",
            snapshot.site_count,
            snapshot.state,
            snapshot.cached_shape,
            snapshot.cached_slot,
            snapshot.miss_count,
            snapshot.degraded,
            locals
        ),
        None => eprintln!(
            "[binary-trees-ic-shape-mismatch] site={site_pc} ic_id={ic_id} {descriptor_text} ic_sites={site_count} state=Missing object_locals=[{}] next=classify-wrong-site-or-absent-publication",
            locals
        ),
    }
}

pub(super) static OSR_MIXED_DOMAIN_SLOT_SUMMARY_PRINTED: AtomicBool = AtomicBool::new(false);
pub(super) static OSR_SITE135_CONTINUATION_LIVE_LOCAL_PROBE_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static OSR_SITE135_COMPACT_FRAME_WRITEBACK_PROBE_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static OSR_SITE135_COMPACT_SUFFIX_OWNERSHIP_PROBE_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static OSR_SITE135_COMPACT_INTERPRETER_HANDOFF_PROBE_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static OSR_SITE135_COMPACT_REENTRY_CONTRACT_PROBE_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static OSR_SITE135_COMPACT_DIRECT_BRIDGE_SIM_PROBE_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static OSR_SITE135_COMPACT_ADMISSION_SUPPRESSION_PROBE_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static OSR_SITE135_COMPACT_BRIDGE_OWNER_PROBE_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static OSR_SITE135_COMPACT_OWNER_SURFACE_INVENTORY_PROBE_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static OSR_SITE135_COMPACT_SCALAR_TRANSACTION_PLAN_PROBE_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static OSR_SITE135_SCALAR_COMMIT_TRANSACTION_EXECUTE_PROBE_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static OSR_SITE135_SCALAR_COMMIT_TRANSACTION_CLEAR_TOKEN_PROBE_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static OSR_SITE135_OUTER_SLICE_BYPASS_WITNESS_PROBE_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static OSR_SITE135_TO_SITE182_HANDOFF_ADMISSION_PROBE_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static OSR_SITE135_TO_SITE182_BRIDGE_PUBLICATION_PROBE_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static OSR_SITE135_TO_SITE182_BRIDGE_INVOKE_EFFECT_WITNESS_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static OSR_SITE135_TO_SITE182_BRIDGE_INVOKE_NONZERO_SAME_EFFECT_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static OSR_SITE135_TO_SITE182_BRIDGE_INVOKE_EFFECT_ATTEMPTS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_SITE135_TO_SITE182_BRIDGE_INVOKE_NONZERO_EXPECTED: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_SITE135_TO_SITE182_BRIDGE_INVOKE_CHANGED_HEAP: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_SITE135_COMPACT_SLOT10_PAYLOAD_PROBE_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static OSR_SITE135_SLOT10_PUBLICATION_FRAME_MAP_PROBE_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static OSR_SITE135_CALLABLE_PUBLICATION_FRAME_MAP_PROBE_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static OSR_SITE135_COMPACT_FRAME_ARRAY_ROUTE_PROBE_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static OSR_SITE135_COMPACT_FRAME_ARRAY_TOKEN_POLICY_PROBE_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static OSR_SITE135_COMPACT_SCALAR_DEFAULT_GATE_PROBE_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static OSR_SITE135_COMPACT_GENERATED_ENTRY_EXECUTE_RETIRED_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static OSR_SITE135_COMPACT_INDEX_MAPPED_ENTRY_DISPATCH_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static OSR_SITE135_COMPACT_SCALAR_CALLABLE_PAYLOAD_CONTRACT_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static OSR_SITE135_RUNTIME_COMPOSED_COMPACT_ENTRY_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static OSR_SITE135_RUNTIME_COMPOSED_COMPACT_ENTRY_FIRED_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static OSR_SITE135_DIRECT_ENTRY_NON_ARRAY_ABI_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static OSR_SITE135_DIRECT_ENTRY_METADATA_MAPPED_STUB_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static OSR_SITE135_DIRECT_ENTRY_FIXED_PUBLICATION_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static OSR_SITE135_GENERATED_FIXED_PUBLICATION_CONSUMER_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static OSR_SITE135_GENERATED_FIXED_FAST_ENVELOPE_ADMISSION_CLASSIFIER_PRINTED:
    AtomicBool = AtomicBool::new(false);
pub(super) static OSR_SITE135_SITE182_GENERATED_HOT_PATH_TRANSFER_CONSUMER_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static OSR_SITE135_DIRECT_GENERATED_LOOP_BODY_CONTINUATION_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static LEJIT_SITE182_SUFFIX_STOREBACK_WRITEBACK_GENERATED_CONSUMER_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static LEJIT_SITE182_SUFFIX_BACKEDGE_GENERATED_CONSUMER_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static LEJIT_SITE182_SUFFIX_BACKEDGE_GENERATED_CONSUMER_ADMISSION_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static OSR_SITE135_GENERATED_CONTINUATION_PLAN_PROBE_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static OSR_SITE135_DIRECT_INDEX_MAP_CONTRACT_PROBE_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static OSR_SITE135_GENERATED_BODY_LOWERING_CONTRACT_PROBE_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static OSR_SITE135_FINAL_WRITE_SLICE_OWNER_PROBE_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static OSR_SITE135_HEAP_CONTINUATION_ABI_PROBE_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static OSR_SITE135_RUNTIME_DIRECT_CONTINUATION_STUB_PROBE_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static OSR_SITE135_COMPACT_RECEIVER_DIRECT_PROBE_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static LEJIT_SITE182_DEFAULT_POLICY_READINESS_PROBE_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static LEJIT_SITE182_SELECTOR_RESUME_CONTRACT_PROBE_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static LEJIT_SITE182_GENERATED_SUFFIX_SELECTOR_FACT_PROBE_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static LEJIT_SITE182_DEFAULT_OWNER_ORDERING_PROBE_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static OSR_SITE135_DEFAULT_OWNER_ROUTE_PROBE_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static OSR_SITE135_RUNTIME_BOUNDARY_WRITEBACK_PROBE_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static OSR_SITE135_DIRECT_ENTRY_ENVELOPE_WITNESS_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static OSR_SITE135_COMPACT_FRAME_INDEX_MAP_BOUND_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static OSR_SITE135_FRAME_PAYLOAD_FOOTPRINT_PRINTED: AtomicBool = AtomicBool::new(false);
pub(super) static OSR_FRAME_ARRAY_BOUNDARY_FACT_SUMMARY_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static OSR_SITE135_PREVALIDATED_SUMMARY_CONSUMER_PROBE_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static OSR_SITE135_MONO_PROP_COMPACT_METADATA_PROBE_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static LEJIT_HELPER_COERCION_VALUE_NUMBER_REFUSAL_PROBE_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static LEJIT_HELPER_COERCION_ADMISSION_SUPPRESSION_PROBE_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static LEJIT_HELPER_COERCION_ADMISSION_SUPPRESSION_POLICY_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static LEJIT_HELPER_COERCION_BOUNDARY_ABI_WITNESS_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static LEJIT_HELPER_COERCION_RUNTIME_INVOKE_HOOK_WITNESS_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static LEJIT_HELPER_COERCION_HOT_SLICE_CACHE_INSTALLER_WITNESS_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static LEJIT_HELPER_COERCION_RUNTIME_CACHE_INSTALL_WITNESS_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static LEJIT_HELPER_COERCION_RUNTIME_INVOKE_PREFLIGHT_WITNESS_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static LEJIT_HELPER_COERCION_OPTIN_INVOKE_PARITY_WITNESS_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static LEJIT_HELPER_COERCION_LOOP_BACKEDGE_CADENCE_WITNESS_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static LEJIT_HELPER_COERCION_BOUNDED_LOOP_TRAMPOLINE_WITNESS_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static LEJIT_NUMERIC_CONTROL_BRANCH_OPERAND_REFUSAL_PROBE_PRINTED: AtomicBool =
    AtomicBool::new(false);
pub(super) static OSR_SITE135_LIVE_RECEIVER_STATE_TRACE_ROWS: AtomicU64 = AtomicU64::new(0);

pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_ROWS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_CLONE_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_PRELOAD_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_PRELOAD_SETUP_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_STABLE_CALLEE_PRELOAD_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_STABLE_HOST_GLOBAL_PRELOAD_NS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_STABLE_HOST_OBJECT_PRELOAD_NS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_STABLE_OBJECT_UPVALUE_PRELOAD_NS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_STABLE_NUMERIC_PRELOAD_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_STABLE_STRING_PRELOAD_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_REGEXP_PLAN_PRELOAD_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_PRELOAD_CLOSURE_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_PRELOAD_UNCLASSIFIED_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_PRELOAD_EMPTY_OPTIONAL_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_PRELOAD_EMPTY_OPTIONAL_FAMILIES: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_PRELOAD_UNCLASSIFIED_AFTER_EMPTY_OPTIONAL_NS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_SCALAR_PROBE_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_SCALAR_CONTRACT_PROBE_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_SCALAR_PROBE_UNCLASSIFIED_NS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_SCALAR_PROBE_DISABLED_SCAFFOLDING_NS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_SCALAR_TRACE_DISABLED_ROWS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_OUTER_SLICE_GATE_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_OUTER_SLICE_PROBE_DISABLED_ROWS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_ENTRY_GUARD_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_METADATA_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_CLOSED_FORM_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_TOTAL_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_STABLE_SLOT_VECTOR_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_OUTER_SLICE_PROBE_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_POST_METADATA_SETUP_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_PACKED_READ_GUARD_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_MIXED_DOMAIN_GUARD_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_MIXED_DOMAIN_POLICY_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_MIXED_OBJECT_OWNERSHIP_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_MIXED_OBJECT_GUARD_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_MIXED_NUMERIC_OWNERSHIP_NS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_MIXED_I64_GUARD_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_MIXED_F64_GUARD_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_MIXED_STRING_GUARD_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_MIXED_DOMAIN_UNCLASSIFIED_NS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_MIXED_SLOT_SUMMARY_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_MIXED_BITCAST_SLOT_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_MIXED_F64_SLOT_MERGE_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_METADATA_ENV_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_TYPED_ARRAY_META_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_BUFFER_META_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_STRING_DIRECT_META_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_MULTI_WRITE_META_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_MONO_PROP_META_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_CWC_PROBE_META_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_CWC_SUFFIX_META_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_INDEXED_POST_WRITE_META_NS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_METADATA_UNCLASSIFIED_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_DIRECT_CALL_PACKED_SUM_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_FRAME_ARRAY_PACKED_META_NS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_DIRECT_CALL_PACKED_SUM_PUBLISH_NS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_REGEXP_EXECUTE_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_CLOSED_FORM_RELEVANCE_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_CLOSED_FORM_ATTEMPT_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_CLOSED_FORM_RELEVANT_ROWS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_CLOSED_FORM_IRRELEVANT_ROWS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_CLOSED_FORM_IRRELEVANT_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_POST_METADATA_EMPTY_GATE_NS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_POST_METADATA_EMPTY_PREDICATE_NS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_POST_METADATA_UNCLASSIFIED_NS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_POST_METADATA_ENVELOPE_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_POST_METADATA_CLASSIFIED_NS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_POST_METADATA_REMAINDER_NS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_POST_METADATA_TAIL_ACCOUNTING_NS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_POST_METADATA_PRE_BODY_ENVELOPE_NS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_POST_METADATA_BODY_ENVELOPE_NS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_POST_METADATA_BODY_CLASSIFIED_NS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_POST_METADATA_BODY_REMAINDER_NS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_POST_METADATA_SCAFFOLDING_REMAINDER_NS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_POST_METADATA_EMPTY_ENVELOPE_ROWS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_POST_METADATA_EMPTY_SCAFFOLDING_REMAINDER_NS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_PACKED_READ_SLOTS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_PACKED_READ_ALL_SAFE_I64_SLOTS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_PACKED_READ_BOUNDED_SITES: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_PACKED_READ_MASKED_REQUIREMENTS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_MASKED_ACCUMULATOR_GUARDS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_PACKED_READ_ACCUMULATOR_GUARDS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_MIXED_OBJECT_SLOTS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_MIXED_I64_SLOTS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_MIXED_F64_SLOTS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_MIXED_STRING_SLOTS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_MIXED_OBJECT_GUARD_SKIPPED_ROWS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_MIXED_NUMERIC_GUARD_SKIPPED_ROWS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_MIXED_COMPACT_GUARD_BODY_EMPTY_ROWS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_MIXED_COMPACT_GUARD_BODY_EMPTY_UNCLASSIFIED_NS:
    AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_SITE135_ALL_EMPTY_SCAFFOLD_ROWS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_MIXED_OBJECT_CHECKED_SLOTS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_MIXED_I64_CHECKED_SLOTS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_PRE_SNAPSHOT_SUMMARY_MIXED_F64_CHECKED_SLOTS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_ROWS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_PRE_SNAPSHOT_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_MARSHAL_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_MARSHAL_PER_LOCAL_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_MARSHAL_PER_STOREBACK_SLOT_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_SETUP_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_CALL_REGION_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_FRAME_PAYLOAD_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_FRAME_PAYLOAD_PER_LOCAL_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_FRAME_PAYLOAD_PER_STOREBACK_SLOT_NS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_MARSHAL_PAYLOAD_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_MARSHAL_PAYLOAD_PER_LOCAL_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_MARSHAL_PAYLOAD_PER_STOREBACK_SLOT_NS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_FRAME_JIT_CALL_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_POST_CALL_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_POST_DEOPT_CLEAR_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_POST_DEOPT_ROUTE_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_POST_SCALAR_ROUTE_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_POST_FRAME_POLICY_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_POST_FRAME_MIDDLE_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_POST_FRAME_MIDDLE_UNCLASSIFIED_NS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_POST_FRAME_MIDDLE_AFTER_SUFFIX_IRRELEVANT_NS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_POST_FRAME_SETUP_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_POST_FRAME_BRANCH_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_POST_FRAME_BRANCH_UNCLASSIFIED_NS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_POST_FRAME_BRANCH_AFTER_SUFFIX_IRRELEVANT_NS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_POST_FRAME_BRANCH_TAIL_ACCOUNTING_NS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_POST_FRAME_BRANCH_AFTER_SUFFIX_AND_TAIL_NS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_POST_FRAME_BRANCH_RESIDUAL_AFTER_TAIL_NS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_POST_FRAME_COMPACT_GATE_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_POST_FRAME_SUFFIX_TRACE_GATE_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_POST_FRAME_SUFFIX_TRACE_IRRELEVANT_NS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_POST_FRAME_SUFFIX_TRACE_RESIDUAL_NS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_POST_FRAME_SUFFIX_BINDING_GATE_NS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_POST_FRAME_RAW_SUFFIX_GATE_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_POST_FRAME_TRACE_OUTPUT_GATE_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_POST_FRAME_SMALL_GATELETS_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_POST_FRAME_EMPTY_SUFFIX_ROWS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_POST_FRAME_EMPTY_SUFFIX_SCAFFOLDING_NS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_POST_SUFFIX_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_POST_SUFFIX_BINDING_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_POST_SUFFIX_FACT_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_POST_SUFFIX_EXECUTE_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_POST_COMPACT_DIRECT_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_POST_COMPACT_VALIDATION_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_POST_COMPACT_HEAP_STORE_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_POST_COMPACT_TEMP_STORE_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_POST_STABLE_WRITEBACK_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_POST_LOCALS_WRITEBACK_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_POST_HANDOFF_PROBE_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_POST_REENTRANT_PROBE_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_POST_TAIL_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_POST_TAIL_ACCOUNTING_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_POST_TAIL_ACCOUNTING_PER_LOCAL_NS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_POST_TAIL_ACCOUNTING_PER_STOREBACK_SLOT_NS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_POST_UNCLASSIFIED_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_POST_UNCLASSIFIED_ACCOUNTING_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_POST_ACCOUNTING_ELAPSED_READ_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_POST_ACCOUNTING_KNOWN_SUM_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_POST_UNCLASSIFIED_RESIDUAL_AFTER_ACCOUNTING_NS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_POST_UNCLASSIFIED_RESIDUAL_AFTER_ACCOUNTING_SPLIT_NS:
    AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_POST_PRE_TAIL_UNCLASSIFIED_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_POST_PRE_TAIL_ACCOUNTING_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_POST_PRE_TAIL_ACCOUNTING_PER_LOCAL_NS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_POST_PRE_TAIL_ACCOUNTING_PER_STOREBACK_SLOT_NS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_POST_PRE_TAIL_RESIDUAL_AFTER_ACCOUNTING_NS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_POST_PRE_TAIL_AFTER_FRAME_AND_TAIL_NS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_TOTAL_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_LOCALS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_STOREBACK_SLOTS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_SUFFIX_BINDINGS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_INVOKE_SUMMARY_FRAME_PC_OVERRIDES: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_SITE135_GENERATED_FIXED_CONSUMER_SUMMARY_ROWS: AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_SITE135_GENERATED_FIXED_CONSUMER_SUMMARY_VALIDATION_NS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_SITE135_GENERATED_FIXED_CONSUMER_SUMMARY_HEAP_STORE_NS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_SITE135_GENERATED_FIXED_CONSUMER_SUMMARY_OBJECT_PAYLOAD_LOOKUP_NS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_SITE135_GENERATED_FIXED_CONSUMER_SUMMARY_PUBLISH_NS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_SITE135_GENERATED_FIXED_CONSUMER_SUMMARY_RESIDUAL_ENVELOPE_NS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_SITE135_GENERATED_FIXED_CONSUMER_SUMMARY_PRE_PUBLISH_OVERHEAD_NS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_SITE135_GENERATED_FIXED_CONSUMER_SUMMARY_POST_PUBLISH_TRANSFER_GATE_NS:
    AtomicU64 = AtomicU64::new(0);
pub(super) static OSR_SITE135_GENERATED_FIXED_CONSUMER_SUMMARY_DIRECT_LOOP_CHECK_NS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_SITE135_GENERATED_FIXED_CONSUMER_SUMMARY_BRIDGE_PROBE_NS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_SITE135_GENERATED_FIXED_CONSUMER_SUMMARY_UNCLASSIFIED_RESIDUAL_NS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_SITE135_GENERATED_FIXED_CONSUMER_SUMMARY_TOTAL_NS: AtomicU64 =
    AtomicU64::new(0);
pub(super) static OSR_SITE135_GENERATED_FIXED_CONSUMER_SUMMARY_DIRECT_LOOP_BODY_ENTRY_ROWS:
    AtomicU64 = AtomicU64::new(0);

pub(super) fn trace_osr_backedge_phase_timing(
    site_pc: usize,
    count: u32,
    hot: bool,
    fired: bool,
    elapsed_ns: u128,
) {
    if !hot && !fired {
        return;
    }
    eprintln!(
        "[osr-backedge-phase-timing] site={site_pc} count={count} hot={hot} fired={fired} total_ns={elapsed_ns}"
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) fn trace_osr_backedge_phase_detail(
    site_pc: usize,
    count: u32,
    hot: bool,
    fired: bool,
    total_ns: u128,
    typed_specs_ns: u128,
    direct_leafs_ns: u128,
    hot_reason_ns: u128,
    gate_trace_ns: u128,
    compile_or_closed_form_ns: u128,
    cache_lookup_ns: u128,
    invoke_ns: u128,
) {
    if !osr_backedge_phase_detail_enabled() || (!hot && !fired) {
        return;
    }
    eprintln!(
        "[osr-backedge-phase-detail] site={site_pc} count={count} hot={hot} fired={fired} total_ns={total_ns} typed_specs_ns={typed_specs_ns} direct_leafs_ns={direct_leafs_ns} hot_reason_ns={hot_reason_ns} gate_trace_ns={gate_trace_ns} compile_or_closed_form_ns={compile_or_closed_form_ns} cache_lookup_ns={cache_lookup_ns} invoke_ns={invoke_ns}"
    );
}

pub(super) fn add_osr_pre_snapshot_summary(counter: &std::sync::atomic::AtomicU64, value: u128) {
    counter.fetch_add(
        value.min(u128::from(u64::MAX)) as u64,
        std::sync::atomic::Ordering::Relaxed,
    );
}

pub(super) fn add_osr_pre_snapshot_summary_count(
    counter: &std::sync::atomic::AtomicU64,
    value: usize,
) {
    counter.fetch_add(value as u64, std::sync::atomic::Ordering::Relaxed);
}

pub(super) fn record_osr_site135_generated_fixed_consumer_summary(
    site_pc: usize,
    validation_ns: u128,
    heap_store_ns: u128,
    object_payload_lookup_ns: u128,
    publish_ns: u128,
    residual_envelope_ns: u128,
    pre_publish_overhead_ns: u128,
    post_publish_transfer_gate_ns: u128,
    direct_loop_check_ns: u128,
    bridge_probe_ns: u128,
    total_ns: u128,
    direct_loop_body_entry: bool,
) {
    let Some(every) = osr_invoke_summary_every() else {
        return;
    };
    add_osr_pre_snapshot_summary(
        &OSR_SITE135_GENERATED_FIXED_CONSUMER_SUMMARY_VALIDATION_NS,
        validation_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_SITE135_GENERATED_FIXED_CONSUMER_SUMMARY_HEAP_STORE_NS,
        heap_store_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_SITE135_GENERATED_FIXED_CONSUMER_SUMMARY_OBJECT_PAYLOAD_LOOKUP_NS,
        object_payload_lookup_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_SITE135_GENERATED_FIXED_CONSUMER_SUMMARY_PUBLISH_NS,
        publish_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_SITE135_GENERATED_FIXED_CONSUMER_SUMMARY_RESIDUAL_ENVELOPE_NS,
        residual_envelope_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_SITE135_GENERATED_FIXED_CONSUMER_SUMMARY_PRE_PUBLISH_OVERHEAD_NS,
        pre_publish_overhead_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_SITE135_GENERATED_FIXED_CONSUMER_SUMMARY_POST_PUBLISH_TRANSFER_GATE_NS,
        post_publish_transfer_gate_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_SITE135_GENERATED_FIXED_CONSUMER_SUMMARY_DIRECT_LOOP_CHECK_NS,
        direct_loop_check_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_SITE135_GENERATED_FIXED_CONSUMER_SUMMARY_BRIDGE_PROBE_NS,
        bridge_probe_ns,
    );
    let unclassified_residual_ns = residual_envelope_ns.saturating_sub(
        pre_publish_overhead_ns
            + post_publish_transfer_gate_ns
            + direct_loop_check_ns
            + bridge_probe_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_SITE135_GENERATED_FIXED_CONSUMER_SUMMARY_UNCLASSIFIED_RESIDUAL_NS,
        unclassified_residual_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_SITE135_GENERATED_FIXED_CONSUMER_SUMMARY_TOTAL_NS,
        total_ns,
    );
    if direct_loop_body_entry {
        add_osr_pre_snapshot_summary_count(
            &OSR_SITE135_GENERATED_FIXED_CONSUMER_SUMMARY_DIRECT_LOOP_BODY_ENTRY_ROWS,
            1,
        );
    }
    let rows = OSR_SITE135_GENERATED_FIXED_CONSUMER_SUMMARY_ROWS
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1;
    if rows % every != 0 {
        return;
    }
    let load =
        |counter: &std::sync::atomic::AtomicU64| counter.load(std::sync::atomic::Ordering::Relaxed);
    let validation_total = load(&OSR_SITE135_GENERATED_FIXED_CONSUMER_SUMMARY_VALIDATION_NS);
    let heap_store_total = load(&OSR_SITE135_GENERATED_FIXED_CONSUMER_SUMMARY_HEAP_STORE_NS);
    let object_payload_lookup_total =
        load(&OSR_SITE135_GENERATED_FIXED_CONSUMER_SUMMARY_OBJECT_PAYLOAD_LOOKUP_NS);
    let publish_total = load(&OSR_SITE135_GENERATED_FIXED_CONSUMER_SUMMARY_PUBLISH_NS);
    let residual_envelope_total =
        load(&OSR_SITE135_GENERATED_FIXED_CONSUMER_SUMMARY_RESIDUAL_ENVELOPE_NS);
    let pre_publish_overhead_total =
        load(&OSR_SITE135_GENERATED_FIXED_CONSUMER_SUMMARY_PRE_PUBLISH_OVERHEAD_NS);
    let post_publish_transfer_gate_total =
        load(&OSR_SITE135_GENERATED_FIXED_CONSUMER_SUMMARY_POST_PUBLISH_TRANSFER_GATE_NS);
    let direct_loop_check_total =
        load(&OSR_SITE135_GENERATED_FIXED_CONSUMER_SUMMARY_DIRECT_LOOP_CHECK_NS);
    let bridge_probe_total = load(&OSR_SITE135_GENERATED_FIXED_CONSUMER_SUMMARY_BRIDGE_PROBE_NS);
    let unclassified_residual_total =
        load(&OSR_SITE135_GENERATED_FIXED_CONSUMER_SUMMARY_UNCLASSIFIED_RESIDUAL_NS);
    let total = load(&OSR_SITE135_GENERATED_FIXED_CONSUMER_SUMMARY_TOTAL_NS);
    let direct_loop_body_entry_rows =
        load(&OSR_SITE135_GENERATED_FIXED_CONSUMER_SUMMARY_DIRECT_LOOP_BODY_ENTRY_ROWS);
    let avg = |value: u64| if rows == 0 { 0 } else { value / rows };
    let pct = |value: u64| {
        if total == 0 {
            0
        } else {
            value.saturating_mul(100) / total
        }
    };
    let mut dominant_phase = "validation";
    let mut dominant_ns = validation_total;
    for (name, value) in [
        ("heap-store", heap_store_total),
        ("object-payload-lookup", object_payload_lookup_total),
        ("publish-writeback", publish_total),
        ("pre-publish-overhead", pre_publish_overhead_total),
        (
            "post-publish-transfer-gate",
            post_publish_transfer_gate_total,
        ),
        ("direct-loop-check", direct_loop_check_total),
        ("bridge-probe", bridge_probe_total),
        ("unclassified-residual", unclassified_residual_total),
    ] {
        if value > dominant_ns {
            dominant_phase = name;
            dominant_ns = value;
        }
    }
    eprintln!(
        "[osr-site135-generated-fixed-consumer-summary] site={site_pc} rows={rows} validation_ns={validation_total} heap_store_ns={heap_store_total} object_payload_lookup_ns={object_payload_lookup_total} publish_ns={publish_total} residual_envelope_ns={residual_envelope_total} pre_publish_overhead_ns={pre_publish_overhead_total} post_publish_transfer_gate_ns={post_publish_transfer_gate_total} direct_loop_check_ns={direct_loop_check_total} bridge_probe_ns={bridge_probe_total} unclassified_residual_ns={unclassified_residual_total} total_ns={total} direct_loop_body_entry_rows={direct_loop_body_entry_rows} avg_validation_ns={} avg_heap_store_ns={} avg_object_payload_lookup_ns={} avg_publish_ns={} avg_residual_envelope_ns={} avg_pre_publish_overhead_ns={} avg_post_publish_transfer_gate_ns={} avg_direct_loop_check_ns={} avg_bridge_probe_ns={} avg_unclassified_residual_ns={} avg_total_ns={} validation_pct={} heap_store_pct={} object_payload_lookup_pct={} publish_pct={} residual_envelope_pct={} pre_publish_overhead_pct={} post_publish_transfer_gate_pct={} direct_loop_check_pct={} bridge_probe_pct={} unclassified_residual_pct={} dominant_phase={dominant_phase} dominant_ns={dominant_ns} next={}",
        avg(validation_total),
        avg(heap_store_total),
        avg(object_payload_lookup_total),
        avg(publish_total),
        avg(residual_envelope_total),
        avg(pre_publish_overhead_total),
        avg(post_publish_transfer_gate_total),
        avg(direct_loop_check_total),
        avg(bridge_probe_total),
        avg(unclassified_residual_total),
        avg(total),
        pct(validation_total),
        pct(heap_store_total),
        pct(object_payload_lookup_total),
        pct(publish_total),
        pct(residual_envelope_total),
        pct(pre_publish_overhead_total),
        pct(post_publish_transfer_gate_total),
        pct(direct_loop_check_total),
        pct(bridge_probe_total),
        pct(unclassified_residual_total),
        match dominant_phase {
            "unclassified-residual" => "derive-generated-fixed-consumer-unclassified-residual",
            "pre-publish-overhead" => "derive-generated-fixed-consumer-pre-publish-overhead",
            "post-publish-transfer-gate" => {
                "derive-generated-fixed-consumer-post-publish-transfer-gate"
            }
            "direct-loop-check" => "derive-generated-fixed-consumer-direct-loop-check-elision",
            "bridge-probe" => "derive-generated-fixed-consumer-bridge-probe-elision",
            "residual-envelope" => "derive-generated-fixed-consumer-residual-envelope-elision-or-split",
            "publish-writeback" => "derive-generated-fixed-consumer-publish-collapse",
            "object-payload-lookup" => {
                "derive-generated-fixed-consumer-object-payload-lookup-collapse"
            }
            "heap-store" => "derive-generated-fixed-consumer-heap-store-collapse",
            _ => "route-generated-fixed-consumer-validation-cost",
        },
    );
}

pub(super) fn record_osr_invoke_summary(
    site_pc: usize,
    pre_snapshot_ns: u128,
    marshal_ns: u128,
    setup_ns: u128,
    call_ns: u128,
    frame_payload_ns: u128,
    frame_jit_call_ns: u128,
    post_call_ns: u128,
    post_call_deopt_clear_ns: u128,
    post_call_deopt_route_ns: u128,
    post_call_scalar_route_ns: u128,
    post_call_frame_policy_ns: u128,
    post_call_frame_middle_ns: u128,
    post_call_frame_setup_ns: u128,
    post_call_frame_branch_ns: u128,
    post_call_frame_branch_tail_accounting_ns: u128,
    post_call_frame_compact_gate_ns: u128,
    post_call_frame_suffix_trace_gate_ns: u128,
    post_call_frame_suffix_trace_irrelevant_ns: u128,
    post_call_frame_suffix_binding_gate_ns: u128,
    post_call_frame_raw_suffix_gate_ns: u128,
    post_call_frame_trace_output_gate_ns: u128,
    post_call_suffix_ns: u128,
    post_call_suffix_binding_ns: u128,
    post_call_suffix_fact_ns: u128,
    post_call_suffix_execute_ns: u128,
    post_call_compact_direct_ns: u128,
    post_call_compact_validation_ns: u128,
    post_call_compact_heap_store_ns: u128,
    post_call_compact_temp_store_ns: u128,
    post_call_stable_writeback_ns: u128,
    post_call_locals_writeback_ns: u128,
    post_call_handoff_probe_ns: u128,
    post_call_reentrant_probe_ns: u128,
    post_call_tail_ns: u128,
    post_call_tail_accounting_ns: u128,
    post_call_unclassified_ns: u128,
    post_call_unclassified_accounting_ns: u128,
    post_call_accounting_elapsed_read_ns: u128,
    post_call_accounting_known_sum_ns: u128,
    post_call_pre_tail_unclassified_ns: u128,
    post_call_pre_tail_accounting_ns: u128,
    total_ns: u128,
    n_locals: usize,
    storeback_slots: usize,
    suffix_bindings: usize,
    frame_pc_override: bool,
) {
    let Some(every) = osr_invoke_summary_every() else {
        return;
    };
    add_osr_pre_snapshot_summary(&OSR_INVOKE_SUMMARY_PRE_SNAPSHOT_NS, pre_snapshot_ns);
    add_osr_pre_snapshot_summary(&OSR_INVOKE_SUMMARY_MARSHAL_NS, marshal_ns);
    if n_locals != 0 {
        add_osr_pre_snapshot_summary(
            &OSR_INVOKE_SUMMARY_MARSHAL_PER_LOCAL_NS,
            marshal_ns / n_locals as u128,
        );
    }
    if storeback_slots != 0 {
        add_osr_pre_snapshot_summary(
            &OSR_INVOKE_SUMMARY_MARSHAL_PER_STOREBACK_SLOT_NS,
            marshal_ns / storeback_slots as u128,
        );
    }
    add_osr_pre_snapshot_summary(&OSR_INVOKE_SUMMARY_SETUP_NS, setup_ns);
    add_osr_pre_snapshot_summary(&OSR_INVOKE_SUMMARY_CALL_REGION_NS, call_ns);
    add_osr_pre_snapshot_summary(&OSR_INVOKE_SUMMARY_FRAME_PAYLOAD_NS, frame_payload_ns);
    if n_locals != 0 {
        add_osr_pre_snapshot_summary(
            &OSR_INVOKE_SUMMARY_FRAME_PAYLOAD_PER_LOCAL_NS,
            frame_payload_ns / n_locals as u128,
        );
    }
    if storeback_slots != 0 {
        add_osr_pre_snapshot_summary(
            &OSR_INVOKE_SUMMARY_FRAME_PAYLOAD_PER_STOREBACK_SLOT_NS,
            frame_payload_ns / storeback_slots as u128,
        );
    }
    let marshal_payload_ns = marshal_ns.saturating_add(frame_payload_ns);
    add_osr_pre_snapshot_summary(&OSR_INVOKE_SUMMARY_MARSHAL_PAYLOAD_NS, marshal_payload_ns);
    if n_locals != 0 {
        add_osr_pre_snapshot_summary(
            &OSR_INVOKE_SUMMARY_MARSHAL_PAYLOAD_PER_LOCAL_NS,
            marshal_payload_ns / n_locals as u128,
        );
    }
    if storeback_slots != 0 {
        add_osr_pre_snapshot_summary(
            &OSR_INVOKE_SUMMARY_MARSHAL_PAYLOAD_PER_STOREBACK_SLOT_NS,
            marshal_payload_ns / storeback_slots as u128,
        );
    }
    add_osr_pre_snapshot_summary(&OSR_INVOKE_SUMMARY_FRAME_JIT_CALL_NS, frame_jit_call_ns);
    add_osr_pre_snapshot_summary(&OSR_INVOKE_SUMMARY_POST_CALL_NS, post_call_ns);
    add_osr_pre_snapshot_summary(
        &OSR_INVOKE_SUMMARY_POST_DEOPT_CLEAR_NS,
        post_call_deopt_clear_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_INVOKE_SUMMARY_POST_DEOPT_ROUTE_NS,
        post_call_deopt_route_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_INVOKE_SUMMARY_POST_SCALAR_ROUTE_NS,
        post_call_scalar_route_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_INVOKE_SUMMARY_POST_FRAME_POLICY_NS,
        post_call_frame_policy_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_INVOKE_SUMMARY_POST_FRAME_MIDDLE_NS,
        post_call_frame_middle_ns,
    );
    let post_call_frame_middle_unclassified_ns = post_call_frame_middle_ns
        .saturating_sub(post_call_frame_setup_ns.saturating_add(post_call_frame_branch_ns));
    add_osr_pre_snapshot_summary(
        &OSR_INVOKE_SUMMARY_POST_FRAME_MIDDLE_UNCLASSIFIED_NS,
        post_call_frame_middle_unclassified_ns,
    );
    let post_call_frame_middle_after_suffix_irrelevant_ns =
        post_call_frame_middle_ns.saturating_sub(post_call_frame_suffix_trace_irrelevant_ns);
    add_osr_pre_snapshot_summary(
        &OSR_INVOKE_SUMMARY_POST_FRAME_MIDDLE_AFTER_SUFFIX_IRRELEVANT_NS,
        post_call_frame_middle_after_suffix_irrelevant_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_INVOKE_SUMMARY_POST_FRAME_SETUP_NS,
        post_call_frame_setup_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_INVOKE_SUMMARY_POST_FRAME_BRANCH_NS,
        post_call_frame_branch_ns,
    );
    let post_call_frame_branch_unclassified_ns = post_call_frame_branch_ns.saturating_sub(
        post_call_frame_compact_gate_ns.saturating_add(post_call_frame_suffix_trace_gate_ns),
    );
    add_osr_pre_snapshot_summary(
        &OSR_INVOKE_SUMMARY_POST_FRAME_BRANCH_UNCLASSIFIED_NS,
        post_call_frame_branch_unclassified_ns,
    );
    let post_call_frame_branch_after_suffix_irrelevant_ns =
        post_call_frame_branch_ns.saturating_sub(post_call_frame_suffix_trace_irrelevant_ns);
    add_osr_pre_snapshot_summary(
        &OSR_INVOKE_SUMMARY_POST_FRAME_BRANCH_AFTER_SUFFIX_IRRELEVANT_NS,
        post_call_frame_branch_after_suffix_irrelevant_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_INVOKE_SUMMARY_POST_FRAME_BRANCH_TAIL_ACCOUNTING_NS,
        post_call_frame_branch_tail_accounting_ns,
    );
    let post_call_frame_branch_after_suffix_and_tail_ns =
        post_call_frame_branch_after_suffix_irrelevant_ns
            .saturating_sub(post_call_frame_branch_tail_accounting_ns);
    add_osr_pre_snapshot_summary(
        &OSR_INVOKE_SUMMARY_POST_FRAME_BRANCH_AFTER_SUFFIX_AND_TAIL_NS,
        post_call_frame_branch_after_suffix_and_tail_ns,
    );
    let post_call_frame_branch_residual_after_tail_ns = post_call_frame_branch_unclassified_ns
        .saturating_sub(post_call_frame_branch_tail_accounting_ns);
    add_osr_pre_snapshot_summary(
        &OSR_INVOKE_SUMMARY_POST_FRAME_BRANCH_RESIDUAL_AFTER_TAIL_NS,
        post_call_frame_branch_residual_after_tail_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_INVOKE_SUMMARY_POST_FRAME_COMPACT_GATE_NS,
        post_call_frame_compact_gate_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_INVOKE_SUMMARY_POST_FRAME_SUFFIX_TRACE_GATE_NS,
        post_call_frame_suffix_trace_gate_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_INVOKE_SUMMARY_POST_FRAME_SUFFIX_TRACE_IRRELEVANT_NS,
        post_call_frame_suffix_trace_irrelevant_ns,
    );
    let post_call_frame_suffix_trace_residual_ns = post_call_frame_suffix_trace_gate_ns
        .saturating_sub(post_call_frame_suffix_trace_irrelevant_ns);
    add_osr_pre_snapshot_summary(
        &OSR_INVOKE_SUMMARY_POST_FRAME_SUFFIX_TRACE_RESIDUAL_NS,
        post_call_frame_suffix_trace_residual_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_INVOKE_SUMMARY_POST_FRAME_SUFFIX_BINDING_GATE_NS,
        post_call_frame_suffix_binding_gate_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_INVOKE_SUMMARY_POST_FRAME_RAW_SUFFIX_GATE_NS,
        post_call_frame_raw_suffix_gate_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_INVOKE_SUMMARY_POST_FRAME_TRACE_OUTPUT_GATE_NS,
        post_call_frame_trace_output_gate_ns,
    );
    let post_call_frame_small_gatelets_ns = post_call_frame_compact_gate_ns
        .saturating_add(post_call_frame_suffix_binding_gate_ns)
        .saturating_add(post_call_frame_raw_suffix_gate_ns)
        .saturating_add(post_call_frame_trace_output_gate_ns);
    add_osr_pre_snapshot_summary(
        &OSR_INVOKE_SUMMARY_POST_FRAME_SMALL_GATELETS_NS,
        post_call_frame_small_gatelets_ns,
    );
    if suffix_bindings == 0 {
        add_osr_pre_snapshot_summary_count(&OSR_INVOKE_SUMMARY_POST_FRAME_EMPTY_SUFFIX_ROWS, 1);
        let post_call_frame_empty_suffix_scaffolding_ns =
            post_call_frame_suffix_trace_irrelevant_ns
                .saturating_add(post_call_frame_suffix_binding_gate_ns)
                .saturating_add(post_call_frame_raw_suffix_gate_ns)
                .saturating_add(post_call_frame_trace_output_gate_ns);
        add_osr_pre_snapshot_summary(
            &OSR_INVOKE_SUMMARY_POST_FRAME_EMPTY_SUFFIX_SCAFFOLDING_NS,
            post_call_frame_empty_suffix_scaffolding_ns,
        );
    }
    add_osr_pre_snapshot_summary(&OSR_INVOKE_SUMMARY_POST_SUFFIX_NS, post_call_suffix_ns);
    add_osr_pre_snapshot_summary(
        &OSR_INVOKE_SUMMARY_POST_SUFFIX_BINDING_NS,
        post_call_suffix_binding_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_INVOKE_SUMMARY_POST_SUFFIX_FACT_NS,
        post_call_suffix_fact_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_INVOKE_SUMMARY_POST_SUFFIX_EXECUTE_NS,
        post_call_suffix_execute_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_INVOKE_SUMMARY_POST_COMPACT_DIRECT_NS,
        post_call_compact_direct_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_INVOKE_SUMMARY_POST_COMPACT_VALIDATION_NS,
        post_call_compact_validation_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_INVOKE_SUMMARY_POST_COMPACT_HEAP_STORE_NS,
        post_call_compact_heap_store_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_INVOKE_SUMMARY_POST_COMPACT_TEMP_STORE_NS,
        post_call_compact_temp_store_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_INVOKE_SUMMARY_POST_STABLE_WRITEBACK_NS,
        post_call_stable_writeback_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_INVOKE_SUMMARY_POST_LOCALS_WRITEBACK_NS,
        post_call_locals_writeback_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_INVOKE_SUMMARY_POST_HANDOFF_PROBE_NS,
        post_call_handoff_probe_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_INVOKE_SUMMARY_POST_REENTRANT_PROBE_NS,
        post_call_reentrant_probe_ns,
    );
    add_osr_pre_snapshot_summary(&OSR_INVOKE_SUMMARY_POST_TAIL_NS, post_call_tail_ns);
    add_osr_pre_snapshot_summary(
        &OSR_INVOKE_SUMMARY_POST_TAIL_ACCOUNTING_NS,
        post_call_tail_accounting_ns,
    );
    if n_locals != 0 {
        add_osr_pre_snapshot_summary(
            &OSR_INVOKE_SUMMARY_POST_TAIL_ACCOUNTING_PER_LOCAL_NS,
            post_call_tail_accounting_ns / n_locals as u128,
        );
    }
    if storeback_slots != 0 {
        add_osr_pre_snapshot_summary(
            &OSR_INVOKE_SUMMARY_POST_TAIL_ACCOUNTING_PER_STOREBACK_SLOT_NS,
            post_call_tail_accounting_ns / storeback_slots as u128,
        );
    }
    add_osr_pre_snapshot_summary(
        &OSR_INVOKE_SUMMARY_POST_UNCLASSIFIED_NS,
        post_call_unclassified_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_INVOKE_SUMMARY_POST_UNCLASSIFIED_ACCOUNTING_NS,
        post_call_unclassified_accounting_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_INVOKE_SUMMARY_POST_ACCOUNTING_ELAPSED_READ_NS,
        post_call_accounting_elapsed_read_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_INVOKE_SUMMARY_POST_ACCOUNTING_KNOWN_SUM_NS,
        post_call_accounting_known_sum_ns,
    );
    let post_call_unclassified_residual_after_accounting_ns =
        post_call_unclassified_ns.saturating_sub(post_call_unclassified_accounting_ns);
    add_osr_pre_snapshot_summary(
        &OSR_INVOKE_SUMMARY_POST_UNCLASSIFIED_RESIDUAL_AFTER_ACCOUNTING_NS,
        post_call_unclassified_residual_after_accounting_ns,
    );
    let post_call_unclassified_residual_after_accounting_split_ns =
        post_call_unclassified_residual_after_accounting_ns
            .saturating_sub(post_call_accounting_elapsed_read_ns)
            .saturating_sub(post_call_accounting_known_sum_ns);
    add_osr_pre_snapshot_summary(
        &OSR_INVOKE_SUMMARY_POST_UNCLASSIFIED_RESIDUAL_AFTER_ACCOUNTING_SPLIT_NS,
        post_call_unclassified_residual_after_accounting_split_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_INVOKE_SUMMARY_POST_PRE_TAIL_UNCLASSIFIED_NS,
        post_call_pre_tail_unclassified_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_INVOKE_SUMMARY_POST_PRE_TAIL_ACCOUNTING_NS,
        post_call_pre_tail_accounting_ns,
    );
    if n_locals != 0 {
        add_osr_pre_snapshot_summary(
            &OSR_INVOKE_SUMMARY_POST_PRE_TAIL_ACCOUNTING_PER_LOCAL_NS,
            post_call_pre_tail_accounting_ns / n_locals as u128,
        );
    }
    if storeback_slots != 0 {
        add_osr_pre_snapshot_summary(
            &OSR_INVOKE_SUMMARY_POST_PRE_TAIL_ACCOUNTING_PER_STOREBACK_SLOT_NS,
            post_call_pre_tail_accounting_ns / storeback_slots as u128,
        );
    }
    let post_call_pre_tail_residual_after_accounting_ns =
        post_call_pre_tail_unclassified_ns.saturating_sub(post_call_pre_tail_accounting_ns);
    add_osr_pre_snapshot_summary(
        &OSR_INVOKE_SUMMARY_POST_PRE_TAIL_RESIDUAL_AFTER_ACCOUNTING_NS,
        post_call_pre_tail_residual_after_accounting_ns,
    );
    let post_call_pre_tail_after_frame_and_tail_ns =
        post_call_pre_tail_residual_after_accounting_ns
            .saturating_sub(post_call_frame_middle_after_suffix_irrelevant_ns)
            .saturating_sub(post_call_tail_accounting_ns);
    add_osr_pre_snapshot_summary(
        &OSR_INVOKE_SUMMARY_POST_PRE_TAIL_AFTER_FRAME_AND_TAIL_NS,
        post_call_pre_tail_after_frame_and_tail_ns,
    );
    add_osr_pre_snapshot_summary(&OSR_INVOKE_SUMMARY_TOTAL_NS, total_ns);
    add_osr_pre_snapshot_summary_count(&OSR_INVOKE_SUMMARY_LOCALS, n_locals);
    add_osr_pre_snapshot_summary_count(&OSR_INVOKE_SUMMARY_STOREBACK_SLOTS, storeback_slots);
    add_osr_pre_snapshot_summary_count(&OSR_INVOKE_SUMMARY_SUFFIX_BINDINGS, suffix_bindings);
    if frame_pc_override {
        OSR_INVOKE_SUMMARY_FRAME_PC_OVERRIDES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    let rows = OSR_INVOKE_SUMMARY_ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    if rows % every != 0 {
        return;
    }
    let load =
        |counter: &std::sync::atomic::AtomicU64| counter.load(std::sync::atomic::Ordering::Relaxed);
    eprintln!(
        "[osr-invoke-summary] site={site_pc} rows={rows} pre_snapshot_ns={} marshal_ns={} marshal_per_local_ns={} marshal_per_storeback_slot_ns={} setup_ns={} call_region_ns={} frame_payload_ns={} frame_payload_per_local_ns={} frame_payload_per_storeback_slot_ns={} marshal_payload_ns={} marshal_payload_per_local_ns={} marshal_payload_per_storeback_slot_ns={} frame_jit_call_ns={} post_call_ns={} post_deopt_clear_ns={} post_deopt_route_ns={} post_scalar_route_ns={} post_frame_policy_ns={} post_frame_middle_ns={} post_frame_middle_unclassified_ns={} post_frame_middle_after_suffix_irrelevant_ns={} post_frame_setup_ns={} post_frame_branch_ns={} post_frame_branch_unclassified_ns={} post_frame_branch_after_suffix_irrelevant_ns={} post_frame_branch_tail_accounting_ns={} post_frame_branch_after_suffix_and_tail_ns={} post_frame_branch_residual_after_tail_ns={} post_frame_compact_gate_ns={} post_frame_suffix_trace_gate_ns={} post_frame_suffix_trace_irrelevant_ns={} post_frame_suffix_trace_residual_ns={} post_frame_suffix_binding_gate_ns={} post_frame_raw_suffix_gate_ns={} post_frame_trace_output_gate_ns={} post_frame_small_gatelets_ns={} post_frame_empty_suffix_rows={} post_frame_empty_suffix_scaffolding_ns={} post_suffix_ns={} post_suffix_binding_ns={} post_suffix_fact_ns={} post_suffix_execute_ns={} post_compact_direct_ns={} post_compact_validation_ns={} post_compact_heap_store_ns={} post_compact_temp_store_ns={} post_stable_writeback_ns={} post_locals_writeback_ns={} post_handoff_probe_ns={} post_reentrant_probe_ns={} post_tail_ns={} post_tail_accounting_ns={} post_tail_accounting_per_local_ns={} post_tail_accounting_per_storeback_slot_ns={} post_unclassified_ns={} post_unclassified_accounting_ns={} post_accounting_elapsed_read_ns={} post_accounting_known_sum_ns={} post_unclassified_residual_after_accounting_ns={} post_unclassified_residual_after_accounting_split_ns={} post_pre_tail_unclassified_ns={} post_pre_tail_accounting_ns={} post_pre_tail_accounting_per_local_ns={} post_pre_tail_accounting_per_storeback_slot_ns={} post_pre_tail_residual_after_accounting_ns={} post_pre_tail_after_frame_and_tail_ns={} total_ns={} locals={} storeback_slots={} suffix_bindings={} frame_pc_overrides={}",
        load(&OSR_INVOKE_SUMMARY_PRE_SNAPSHOT_NS),
        load(&OSR_INVOKE_SUMMARY_MARSHAL_NS),
        load(&OSR_INVOKE_SUMMARY_MARSHAL_PER_LOCAL_NS),
        load(&OSR_INVOKE_SUMMARY_MARSHAL_PER_STOREBACK_SLOT_NS),
        load(&OSR_INVOKE_SUMMARY_SETUP_NS),
        load(&OSR_INVOKE_SUMMARY_CALL_REGION_NS),
        load(&OSR_INVOKE_SUMMARY_FRAME_PAYLOAD_NS),
        load(&OSR_INVOKE_SUMMARY_FRAME_PAYLOAD_PER_LOCAL_NS),
        load(&OSR_INVOKE_SUMMARY_FRAME_PAYLOAD_PER_STOREBACK_SLOT_NS),
        load(&OSR_INVOKE_SUMMARY_MARSHAL_PAYLOAD_NS),
        load(&OSR_INVOKE_SUMMARY_MARSHAL_PAYLOAD_PER_LOCAL_NS),
        load(&OSR_INVOKE_SUMMARY_MARSHAL_PAYLOAD_PER_STOREBACK_SLOT_NS),
        load(&OSR_INVOKE_SUMMARY_FRAME_JIT_CALL_NS),
        load(&OSR_INVOKE_SUMMARY_POST_CALL_NS),
        load(&OSR_INVOKE_SUMMARY_POST_DEOPT_CLEAR_NS),
        load(&OSR_INVOKE_SUMMARY_POST_DEOPT_ROUTE_NS),
        load(&OSR_INVOKE_SUMMARY_POST_SCALAR_ROUTE_NS),
        load(&OSR_INVOKE_SUMMARY_POST_FRAME_POLICY_NS),
        load(&OSR_INVOKE_SUMMARY_POST_FRAME_MIDDLE_NS),
        load(&OSR_INVOKE_SUMMARY_POST_FRAME_MIDDLE_UNCLASSIFIED_NS),
        load(&OSR_INVOKE_SUMMARY_POST_FRAME_MIDDLE_AFTER_SUFFIX_IRRELEVANT_NS),
        load(&OSR_INVOKE_SUMMARY_POST_FRAME_SETUP_NS),
        load(&OSR_INVOKE_SUMMARY_POST_FRAME_BRANCH_NS),
        load(&OSR_INVOKE_SUMMARY_POST_FRAME_BRANCH_UNCLASSIFIED_NS),
        load(&OSR_INVOKE_SUMMARY_POST_FRAME_BRANCH_AFTER_SUFFIX_IRRELEVANT_NS),
        load(&OSR_INVOKE_SUMMARY_POST_FRAME_BRANCH_TAIL_ACCOUNTING_NS),
        load(&OSR_INVOKE_SUMMARY_POST_FRAME_BRANCH_AFTER_SUFFIX_AND_TAIL_NS),
        load(&OSR_INVOKE_SUMMARY_POST_FRAME_BRANCH_RESIDUAL_AFTER_TAIL_NS),
        load(&OSR_INVOKE_SUMMARY_POST_FRAME_COMPACT_GATE_NS),
        load(&OSR_INVOKE_SUMMARY_POST_FRAME_SUFFIX_TRACE_GATE_NS),
        load(&OSR_INVOKE_SUMMARY_POST_FRAME_SUFFIX_TRACE_IRRELEVANT_NS),
        load(&OSR_INVOKE_SUMMARY_POST_FRAME_SUFFIX_TRACE_RESIDUAL_NS),
        load(&OSR_INVOKE_SUMMARY_POST_FRAME_SUFFIX_BINDING_GATE_NS),
        load(&OSR_INVOKE_SUMMARY_POST_FRAME_RAW_SUFFIX_GATE_NS),
        load(&OSR_INVOKE_SUMMARY_POST_FRAME_TRACE_OUTPUT_GATE_NS),
        load(&OSR_INVOKE_SUMMARY_POST_FRAME_SMALL_GATELETS_NS),
        load(&OSR_INVOKE_SUMMARY_POST_FRAME_EMPTY_SUFFIX_ROWS),
        load(&OSR_INVOKE_SUMMARY_POST_FRAME_EMPTY_SUFFIX_SCAFFOLDING_NS),
        load(&OSR_INVOKE_SUMMARY_POST_SUFFIX_NS),
        load(&OSR_INVOKE_SUMMARY_POST_SUFFIX_BINDING_NS),
        load(&OSR_INVOKE_SUMMARY_POST_SUFFIX_FACT_NS),
        load(&OSR_INVOKE_SUMMARY_POST_SUFFIX_EXECUTE_NS),
        load(&OSR_INVOKE_SUMMARY_POST_COMPACT_DIRECT_NS),
        load(&OSR_INVOKE_SUMMARY_POST_COMPACT_VALIDATION_NS),
        load(&OSR_INVOKE_SUMMARY_POST_COMPACT_HEAP_STORE_NS),
        load(&OSR_INVOKE_SUMMARY_POST_COMPACT_TEMP_STORE_NS),
        load(&OSR_INVOKE_SUMMARY_POST_STABLE_WRITEBACK_NS),
        load(&OSR_INVOKE_SUMMARY_POST_LOCALS_WRITEBACK_NS),
        load(&OSR_INVOKE_SUMMARY_POST_HANDOFF_PROBE_NS),
        load(&OSR_INVOKE_SUMMARY_POST_REENTRANT_PROBE_NS),
        load(&OSR_INVOKE_SUMMARY_POST_TAIL_NS),
        load(&OSR_INVOKE_SUMMARY_POST_TAIL_ACCOUNTING_NS),
        load(&OSR_INVOKE_SUMMARY_POST_TAIL_ACCOUNTING_PER_LOCAL_NS),
        load(&OSR_INVOKE_SUMMARY_POST_TAIL_ACCOUNTING_PER_STOREBACK_SLOT_NS),
        load(&OSR_INVOKE_SUMMARY_POST_UNCLASSIFIED_NS),
        load(&OSR_INVOKE_SUMMARY_POST_UNCLASSIFIED_ACCOUNTING_NS),
        load(&OSR_INVOKE_SUMMARY_POST_ACCOUNTING_ELAPSED_READ_NS),
        load(&OSR_INVOKE_SUMMARY_POST_ACCOUNTING_KNOWN_SUM_NS),
        load(&OSR_INVOKE_SUMMARY_POST_UNCLASSIFIED_RESIDUAL_AFTER_ACCOUNTING_NS),
        load(&OSR_INVOKE_SUMMARY_POST_UNCLASSIFIED_RESIDUAL_AFTER_ACCOUNTING_SPLIT_NS),
        load(&OSR_INVOKE_SUMMARY_POST_PRE_TAIL_UNCLASSIFIED_NS),
        load(&OSR_INVOKE_SUMMARY_POST_PRE_TAIL_ACCOUNTING_NS),
        load(&OSR_INVOKE_SUMMARY_POST_PRE_TAIL_ACCOUNTING_PER_LOCAL_NS),
        load(&OSR_INVOKE_SUMMARY_POST_PRE_TAIL_ACCOUNTING_PER_STOREBACK_SLOT_NS),
        load(&OSR_INVOKE_SUMMARY_POST_PRE_TAIL_RESIDUAL_AFTER_ACCOUNTING_NS),
        load(&OSR_INVOKE_SUMMARY_POST_PRE_TAIL_AFTER_FRAME_AND_TAIL_NS),
        load(&OSR_INVOKE_SUMMARY_TOTAL_NS),
        load(&OSR_INVOKE_SUMMARY_LOCALS),
        load(&OSR_INVOKE_SUMMARY_STOREBACK_SLOTS),
        load(&OSR_INVOKE_SUMMARY_SUFFIX_BINDINGS),
        load(&OSR_INVOKE_SUMMARY_FRAME_PC_OVERRIDES),
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) fn record_osr_pre_snapshot_summary(
    site_pc: usize,
    clone_ns: u128,
    preload_ns: u128,
    preload_setup_ns: u128,
    scalar_probe_ns: u128,
    scalar_contract_probe_ns: u128,
    scalar_probe_unclassified_ns: u128,
    scalar_trace_disabled: bool,
    outer_slice_gate_ns: u128,
    outer_slice_probe_disabled: bool,
    entry_guard_ns: u128,
    metadata_ns: u128,
    closed_form_ns: u128,
    total_pre_snapshot_ns: u128,
    stable_callee_preload_ns: u128,
    stable_host_global_preload_ns: u128,
    stable_host_object_preload_ns: u128,
    stable_object_upvalue_preload_ns: u128,
    stable_slot_vector_ns: u128,
    stable_numeric_preload_ns: u128,
    stable_string_preload_ns: u128,
    regexp_plan_preload_ns: u128,
    preload_closure_ns: u128,
    preload_unclassified_ns: u128,
    preload_empty_optional_ns: u128,
    preload_empty_optional_families: usize,
    outer_slice_probe_ns: u128,
    post_metadata_setup_ns: u128,
    packed_read_guard_ns: u128,
    mixed_domain_guard_ns: u128,
    mixed_domain_policy_ns: u128,
    mixed_object_ownership_ns: u128,
    mixed_object_guard_ns: u128,
    mixed_numeric_ownership_ns: u128,
    mixed_i64_guard_ns: u128,
    mixed_f64_guard_ns: u128,
    mixed_string_guard_ns: u128,
    mixed_domain_unclassified_ns: u128,
    mixed_slot_summary_ns: u128,
    mixed_bitcast_slot_ns: u128,
    mixed_f64_slot_merge_ns: u128,
    metadata_env_ns: u128,
    typed_array_meta_ns: u128,
    buffer_meta_ns: u128,
    string_direct_meta_ns: u128,
    multi_write_meta_ns: u128,
    mono_prop_meta_ns: u128,
    cwc_probe_meta_ns: u128,
    cwc_suffix_meta_ns: u128,
    indexed_post_write_meta_ns: u128,
    metadata_unclassified_ns: u128,
    direct_call_packed_sum_ns: u128,
    frame_array_packed_meta_ns: u128,
    direct_call_packed_sum_publish_ns: u128,
    regexp_execute_ns: u128,
    closed_form_relevance_ns: u128,
    closed_form_attempt_ns: u128,
    closed_form_attempts_relevant: bool,
    post_metadata_empty_gate_ns: u128,
    post_metadata_empty_predicate_ns: u128,
    post_metadata_unclassified_ns: u128,
    post_metadata_envelope_ns: u128,
    post_metadata_classified_ns: u128,
    post_metadata_remainder_ns: u128,
    post_metadata_tail_accounting_ns: u128,
    post_metadata_pre_body_envelope_ns: u128,
    post_metadata_body_envelope_ns: u128,
    post_metadata_body_classified_ns: u128,
    post_metadata_body_remainder_ns: u128,
    post_metadata_scaffolding_remainder_ns: u128,
    post_metadata_empty_envelope: bool,
    packed_read_slots: usize,
    packed_read_all_safe_i64_slots: usize,
    packed_read_bounded_sites: usize,
    packed_read_masked_requirements: usize,
    masked_accumulator_guards: usize,
    packed_read_accumulator_guards: usize,
    mixed_object_slots: usize,
    mixed_i64_slots: usize,
    mixed_f64_slots: usize,
    mixed_string_slots: usize,
    mixed_object_guard_skipped: bool,
    mixed_numeric_guard_skipped: bool,
    mixed_compact_guard_body_empty: bool,
    site135_all_empty_scaffold: bool,
    mixed_object_checked_slots: usize,
    mixed_i64_checked_slots: usize,
    mixed_f64_checked_slots: usize,
) {
    let Some(every) = osr_pre_snapshot_summary_every() else {
        return;
    };
    add_osr_pre_snapshot_summary(&OSR_PRE_SNAPSHOT_SUMMARY_CLONE_NS, clone_ns);
    add_osr_pre_snapshot_summary(&OSR_PRE_SNAPSHOT_SUMMARY_PRELOAD_NS, preload_ns);
    add_osr_pre_snapshot_summary(&OSR_PRE_SNAPSHOT_SUMMARY_PRELOAD_SETUP_NS, preload_setup_ns);
    add_osr_pre_snapshot_summary(&OSR_PRE_SNAPSHOT_SUMMARY_SCALAR_PROBE_NS, scalar_probe_ns);
    add_osr_pre_snapshot_summary(
        &OSR_PRE_SNAPSHOT_SUMMARY_SCALAR_CONTRACT_PROBE_NS,
        scalar_contract_probe_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_PRE_SNAPSHOT_SUMMARY_SCALAR_PROBE_UNCLASSIFIED_NS,
        scalar_probe_unclassified_ns,
    );
    if scalar_trace_disabled && outer_slice_probe_disabled {
        add_osr_pre_snapshot_summary(
            &OSR_PRE_SNAPSHOT_SUMMARY_SCALAR_PROBE_DISABLED_SCAFFOLDING_NS,
            scalar_probe_unclassified_ns,
        );
    }
    if scalar_trace_disabled {
        add_osr_pre_snapshot_summary_count(&OSR_PRE_SNAPSHOT_SUMMARY_SCALAR_TRACE_DISABLED_ROWS, 1);
    }
    add_osr_pre_snapshot_summary(
        &OSR_PRE_SNAPSHOT_SUMMARY_OUTER_SLICE_GATE_NS,
        outer_slice_gate_ns,
    );
    if outer_slice_probe_disabled {
        add_osr_pre_snapshot_summary_count(
            &OSR_PRE_SNAPSHOT_SUMMARY_OUTER_SLICE_PROBE_DISABLED_ROWS,
            1,
        );
    }
    add_osr_pre_snapshot_summary(&OSR_PRE_SNAPSHOT_SUMMARY_ENTRY_GUARD_NS, entry_guard_ns);
    add_osr_pre_snapshot_summary(&OSR_PRE_SNAPSHOT_SUMMARY_METADATA_NS, metadata_ns);
    add_osr_pre_snapshot_summary(&OSR_PRE_SNAPSHOT_SUMMARY_CLOSED_FORM_NS, closed_form_ns);
    add_osr_pre_snapshot_summary(&OSR_PRE_SNAPSHOT_SUMMARY_TOTAL_NS, total_pre_snapshot_ns);
    add_osr_pre_snapshot_summary(
        &OSR_PRE_SNAPSHOT_SUMMARY_STABLE_CALLEE_PRELOAD_NS,
        stable_callee_preload_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_PRE_SNAPSHOT_SUMMARY_STABLE_HOST_GLOBAL_PRELOAD_NS,
        stable_host_global_preload_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_PRE_SNAPSHOT_SUMMARY_STABLE_HOST_OBJECT_PRELOAD_NS,
        stable_host_object_preload_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_PRE_SNAPSHOT_SUMMARY_STABLE_OBJECT_UPVALUE_PRELOAD_NS,
        stable_object_upvalue_preload_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_PRE_SNAPSHOT_SUMMARY_STABLE_SLOT_VECTOR_NS,
        stable_slot_vector_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_PRE_SNAPSHOT_SUMMARY_STABLE_NUMERIC_PRELOAD_NS,
        stable_numeric_preload_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_PRE_SNAPSHOT_SUMMARY_STABLE_STRING_PRELOAD_NS,
        stable_string_preload_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_PRE_SNAPSHOT_SUMMARY_REGEXP_PLAN_PRELOAD_NS,
        regexp_plan_preload_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_PRE_SNAPSHOT_SUMMARY_PRELOAD_CLOSURE_NS,
        preload_closure_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_PRE_SNAPSHOT_SUMMARY_PRELOAD_UNCLASSIFIED_NS,
        preload_unclassified_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_PRE_SNAPSHOT_SUMMARY_PRELOAD_EMPTY_OPTIONAL_NS,
        preload_empty_optional_ns,
    );
    add_osr_pre_snapshot_summary_count(
        &OSR_PRE_SNAPSHOT_SUMMARY_PRELOAD_EMPTY_OPTIONAL_FAMILIES,
        preload_empty_optional_families,
    );
    let preload_unclassified_after_empty_optional_ns =
        preload_unclassified_ns.saturating_sub(preload_empty_optional_ns);
    add_osr_pre_snapshot_summary(
        &OSR_PRE_SNAPSHOT_SUMMARY_PRELOAD_UNCLASSIFIED_AFTER_EMPTY_OPTIONAL_NS,
        preload_unclassified_after_empty_optional_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_PRE_SNAPSHOT_SUMMARY_OUTER_SLICE_PROBE_NS,
        outer_slice_probe_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_PRE_SNAPSHOT_SUMMARY_POST_METADATA_SETUP_NS,
        post_metadata_setup_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_PRE_SNAPSHOT_SUMMARY_PACKED_READ_GUARD_NS,
        packed_read_guard_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_PRE_SNAPSHOT_SUMMARY_MIXED_DOMAIN_GUARD_NS,
        mixed_domain_guard_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_PRE_SNAPSHOT_SUMMARY_MIXED_DOMAIN_POLICY_NS,
        mixed_domain_policy_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_PRE_SNAPSHOT_SUMMARY_MIXED_OBJECT_OWNERSHIP_NS,
        mixed_object_ownership_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_PRE_SNAPSHOT_SUMMARY_MIXED_OBJECT_GUARD_NS,
        mixed_object_guard_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_PRE_SNAPSHOT_SUMMARY_MIXED_NUMERIC_OWNERSHIP_NS,
        mixed_numeric_ownership_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_PRE_SNAPSHOT_SUMMARY_MIXED_I64_GUARD_NS,
        mixed_i64_guard_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_PRE_SNAPSHOT_SUMMARY_MIXED_F64_GUARD_NS,
        mixed_f64_guard_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_PRE_SNAPSHOT_SUMMARY_MIXED_STRING_GUARD_NS,
        mixed_string_guard_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_PRE_SNAPSHOT_SUMMARY_MIXED_DOMAIN_UNCLASSIFIED_NS,
        mixed_domain_unclassified_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_PRE_SNAPSHOT_SUMMARY_MIXED_SLOT_SUMMARY_NS,
        mixed_slot_summary_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_PRE_SNAPSHOT_SUMMARY_MIXED_BITCAST_SLOT_NS,
        mixed_bitcast_slot_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_PRE_SNAPSHOT_SUMMARY_MIXED_F64_SLOT_MERGE_NS,
        mixed_f64_slot_merge_ns,
    );
    add_osr_pre_snapshot_summary(&OSR_PRE_SNAPSHOT_SUMMARY_METADATA_ENV_NS, metadata_env_ns);
    add_osr_pre_snapshot_summary(
        &OSR_PRE_SNAPSHOT_SUMMARY_TYPED_ARRAY_META_NS,
        typed_array_meta_ns,
    );
    add_osr_pre_snapshot_summary(&OSR_PRE_SNAPSHOT_SUMMARY_BUFFER_META_NS, buffer_meta_ns);
    add_osr_pre_snapshot_summary(
        &OSR_PRE_SNAPSHOT_SUMMARY_STRING_DIRECT_META_NS,
        string_direct_meta_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_PRE_SNAPSHOT_SUMMARY_MULTI_WRITE_META_NS,
        multi_write_meta_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_PRE_SNAPSHOT_SUMMARY_MONO_PROP_META_NS,
        mono_prop_meta_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_PRE_SNAPSHOT_SUMMARY_CWC_PROBE_META_NS,
        cwc_probe_meta_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_PRE_SNAPSHOT_SUMMARY_CWC_SUFFIX_META_NS,
        cwc_suffix_meta_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_PRE_SNAPSHOT_SUMMARY_INDEXED_POST_WRITE_META_NS,
        indexed_post_write_meta_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_PRE_SNAPSHOT_SUMMARY_METADATA_UNCLASSIFIED_NS,
        metadata_unclassified_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_PRE_SNAPSHOT_SUMMARY_DIRECT_CALL_PACKED_SUM_NS,
        direct_call_packed_sum_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_PRE_SNAPSHOT_SUMMARY_FRAME_ARRAY_PACKED_META_NS,
        frame_array_packed_meta_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_PRE_SNAPSHOT_SUMMARY_DIRECT_CALL_PACKED_SUM_PUBLISH_NS,
        direct_call_packed_sum_publish_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_PRE_SNAPSHOT_SUMMARY_REGEXP_EXECUTE_NS,
        regexp_execute_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_PRE_SNAPSHOT_SUMMARY_CLOSED_FORM_RELEVANCE_NS,
        closed_form_relevance_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_PRE_SNAPSHOT_SUMMARY_CLOSED_FORM_ATTEMPT_NS,
        closed_form_attempt_ns,
    );
    if closed_form_attempts_relevant {
        add_osr_pre_snapshot_summary_count(&OSR_PRE_SNAPSHOT_SUMMARY_CLOSED_FORM_RELEVANT_ROWS, 1);
    } else {
        add_osr_pre_snapshot_summary_count(
            &OSR_PRE_SNAPSHOT_SUMMARY_CLOSED_FORM_IRRELEVANT_ROWS,
            1,
        );
        add_osr_pre_snapshot_summary(
            &OSR_PRE_SNAPSHOT_SUMMARY_CLOSED_FORM_IRRELEVANT_NS,
            closed_form_ns,
        );
    }
    add_osr_pre_snapshot_summary(
        &OSR_PRE_SNAPSHOT_SUMMARY_POST_METADATA_EMPTY_GATE_NS,
        post_metadata_empty_gate_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_PRE_SNAPSHOT_SUMMARY_POST_METADATA_EMPTY_PREDICATE_NS,
        post_metadata_empty_predicate_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_PRE_SNAPSHOT_SUMMARY_POST_METADATA_UNCLASSIFIED_NS,
        post_metadata_unclassified_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_PRE_SNAPSHOT_SUMMARY_POST_METADATA_ENVELOPE_NS,
        post_metadata_envelope_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_PRE_SNAPSHOT_SUMMARY_POST_METADATA_CLASSIFIED_NS,
        post_metadata_classified_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_PRE_SNAPSHOT_SUMMARY_POST_METADATA_REMAINDER_NS,
        post_metadata_remainder_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_PRE_SNAPSHOT_SUMMARY_POST_METADATA_TAIL_ACCOUNTING_NS,
        post_metadata_tail_accounting_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_PRE_SNAPSHOT_SUMMARY_POST_METADATA_PRE_BODY_ENVELOPE_NS,
        post_metadata_pre_body_envelope_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_PRE_SNAPSHOT_SUMMARY_POST_METADATA_BODY_ENVELOPE_NS,
        post_metadata_body_envelope_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_PRE_SNAPSHOT_SUMMARY_POST_METADATA_BODY_CLASSIFIED_NS,
        post_metadata_body_classified_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_PRE_SNAPSHOT_SUMMARY_POST_METADATA_BODY_REMAINDER_NS,
        post_metadata_body_remainder_ns,
    );
    add_osr_pre_snapshot_summary(
        &OSR_PRE_SNAPSHOT_SUMMARY_POST_METADATA_SCAFFOLDING_REMAINDER_NS,
        post_metadata_scaffolding_remainder_ns,
    );
    if post_metadata_empty_envelope {
        add_osr_pre_snapshot_summary_count(
            &OSR_PRE_SNAPSHOT_SUMMARY_POST_METADATA_EMPTY_ENVELOPE_ROWS,
            1,
        );
        add_osr_pre_snapshot_summary(
            &OSR_PRE_SNAPSHOT_SUMMARY_POST_METADATA_EMPTY_SCAFFOLDING_REMAINDER_NS,
            post_metadata_scaffolding_remainder_ns,
        );
    }
    add_osr_pre_snapshot_summary_count(
        &OSR_PRE_SNAPSHOT_SUMMARY_PACKED_READ_SLOTS,
        packed_read_slots,
    );
    add_osr_pre_snapshot_summary_count(
        &OSR_PRE_SNAPSHOT_SUMMARY_PACKED_READ_ALL_SAFE_I64_SLOTS,
        packed_read_all_safe_i64_slots,
    );
    add_osr_pre_snapshot_summary_count(
        &OSR_PRE_SNAPSHOT_SUMMARY_PACKED_READ_BOUNDED_SITES,
        packed_read_bounded_sites,
    );
    add_osr_pre_snapshot_summary_count(
        &OSR_PRE_SNAPSHOT_SUMMARY_PACKED_READ_MASKED_REQUIREMENTS,
        packed_read_masked_requirements,
    );
    add_osr_pre_snapshot_summary_count(
        &OSR_PRE_SNAPSHOT_SUMMARY_MASKED_ACCUMULATOR_GUARDS,
        masked_accumulator_guards,
    );
    add_osr_pre_snapshot_summary_count(
        &OSR_PRE_SNAPSHOT_SUMMARY_PACKED_READ_ACCUMULATOR_GUARDS,
        packed_read_accumulator_guards,
    );
    add_osr_pre_snapshot_summary_count(
        &OSR_PRE_SNAPSHOT_SUMMARY_MIXED_OBJECT_SLOTS,
        mixed_object_slots,
    );
    add_osr_pre_snapshot_summary_count(&OSR_PRE_SNAPSHOT_SUMMARY_MIXED_I64_SLOTS, mixed_i64_slots);
    add_osr_pre_snapshot_summary_count(&OSR_PRE_SNAPSHOT_SUMMARY_MIXED_F64_SLOTS, mixed_f64_slots);
    add_osr_pre_snapshot_summary_count(
        &OSR_PRE_SNAPSHOT_SUMMARY_MIXED_STRING_SLOTS,
        mixed_string_slots,
    );
    if mixed_object_guard_skipped {
        add_osr_pre_snapshot_summary_count(
            &OSR_PRE_SNAPSHOT_SUMMARY_MIXED_OBJECT_GUARD_SKIPPED_ROWS,
            1,
        );
    }
    if mixed_numeric_guard_skipped {
        add_osr_pre_snapshot_summary_count(
            &OSR_PRE_SNAPSHOT_SUMMARY_MIXED_NUMERIC_GUARD_SKIPPED_ROWS,
            1,
        );
    }
    if mixed_compact_guard_body_empty {
        add_osr_pre_snapshot_summary_count(
            &OSR_PRE_SNAPSHOT_SUMMARY_MIXED_COMPACT_GUARD_BODY_EMPTY_ROWS,
            1,
        );
        add_osr_pre_snapshot_summary(
            &OSR_PRE_SNAPSHOT_SUMMARY_MIXED_COMPACT_GUARD_BODY_EMPTY_UNCLASSIFIED_NS,
            mixed_domain_unclassified_ns,
        );
    }
    if site135_all_empty_scaffold {
        add_osr_pre_snapshot_summary_count(
            &OSR_PRE_SNAPSHOT_SUMMARY_SITE135_ALL_EMPTY_SCAFFOLD_ROWS,
            1,
        );
    }
    add_osr_pre_snapshot_summary_count(
        &OSR_PRE_SNAPSHOT_SUMMARY_MIXED_OBJECT_CHECKED_SLOTS,
        mixed_object_checked_slots,
    );
    add_osr_pre_snapshot_summary_count(
        &OSR_PRE_SNAPSHOT_SUMMARY_MIXED_I64_CHECKED_SLOTS,
        mixed_i64_checked_slots,
    );
    add_osr_pre_snapshot_summary_count(
        &OSR_PRE_SNAPSHOT_SUMMARY_MIXED_F64_CHECKED_SLOTS,
        mixed_f64_checked_slots,
    );
    let rows = OSR_PRE_SNAPSHOT_SUMMARY_ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    if rows % every != 0 {
        return;
    }
    let load =
        |counter: &std::sync::atomic::AtomicU64| counter.load(std::sync::atomic::Ordering::Relaxed);
    eprintln!(
        "[osr-pre-snapshot-summary] site={site_pc} rows={rows} clone_ns={} preload_ns={} preload_setup_ns={} scalar_probe_ns={} scalar_contract_probe_ns={} scalar_probe_unclassified_ns={} scalar_probe_disabled_scaffolding_ns={} scalar_trace_disabled_rows={} outer_slice_gate_ns={} outer_slice_probe_disabled_rows={} entry_guard_ns={} metadata_ns={} closed_form_ns={} total_pre_snapshot_ns={} stable_callee_preload_ns={} stable_host_global_preload_ns={} stable_host_object_preload_ns={} stable_object_upvalue_preload_ns={} stable_slot_vector_ns={} stable_numeric_preload_ns={} stable_string_preload_ns={} regexp_plan_preload_ns={} preload_closure_ns={} preload_unclassified_ns={} preload_empty_optional_ns={} preload_empty_optional_families={} preload_unclassified_after_empty_optional_ns={} outer_slice_probe_ns={} post_metadata_setup_ns={} packed_read_guard_ns={} mixed_domain_guard_ns={} mixed_domain_policy_ns={} mixed_object_ownership_ns={} mixed_object_guard_ns={} mixed_numeric_ownership_ns={} mixed_i64_guard_ns={} mixed_f64_guard_ns={} mixed_string_guard_ns={} mixed_domain_unclassified_ns={} mixed_slot_summary_ns={} mixed_bitcast_slot_ns={} mixed_f64_slot_merge_ns={} metadata_env_ns={} typed_array_meta_ns={} buffer_meta_ns={} string_direct_meta_ns={} multi_write_meta_ns={} mono_prop_meta_ns={} cwc_probe_meta_ns={} cwc_suffix_meta_ns={} indexed_post_write_meta_ns={} metadata_unclassified_ns={} direct_call_packed_sum_ns={} frame_array_packed_meta_ns={} direct_call_packed_sum_publish_ns={} regexp_execute_ns={} closed_form_relevance_ns={} closed_form_attempt_ns={} closed_form_relevant_rows={} closed_form_irrelevant_rows={} closed_form_irrelevant_ns={} post_metadata_empty_gate_ns={} post_metadata_empty_predicate_ns={} post_metadata_unclassified_ns={} post_metadata_envelope_ns={} post_metadata_classified_ns={} post_metadata_remainder_ns={} post_metadata_tail_accounting_ns={} post_metadata_pre_body_envelope_ns={} post_metadata_body_envelope_ns={} post_metadata_body_classified_ns={} post_metadata_body_remainder_ns={} post_metadata_scaffolding_remainder_ns={} post_metadata_empty_envelope_rows={} post_metadata_empty_scaffolding_remainder_ns={} packed_read_slots={} packed_read_all_safe_i64_slots={} packed_read_bounded_sites={} packed_read_masked_requirements={} masked_accumulator_guards={} packed_read_accumulator_guards={} mixed_object_slots={} mixed_i64_slots={} mixed_f64_slots={} mixed_string_slots={} mixed_object_guard_skipped_rows={} mixed_numeric_guard_skipped_rows={} mixed_compact_guard_body_empty_rows={} mixed_compact_guard_body_empty_unclassified_ns={} site135_all_empty_scaffold_rows={} mixed_object_checked_slots={} mixed_i64_checked_slots={} mixed_f64_checked_slots={}",
        load(&OSR_PRE_SNAPSHOT_SUMMARY_CLONE_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_PRELOAD_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_PRELOAD_SETUP_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_SCALAR_PROBE_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_SCALAR_CONTRACT_PROBE_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_SCALAR_PROBE_UNCLASSIFIED_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_SCALAR_PROBE_DISABLED_SCAFFOLDING_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_SCALAR_TRACE_DISABLED_ROWS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_OUTER_SLICE_GATE_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_OUTER_SLICE_PROBE_DISABLED_ROWS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_ENTRY_GUARD_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_METADATA_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_CLOSED_FORM_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_TOTAL_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_STABLE_CALLEE_PRELOAD_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_STABLE_HOST_GLOBAL_PRELOAD_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_STABLE_HOST_OBJECT_PRELOAD_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_STABLE_OBJECT_UPVALUE_PRELOAD_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_STABLE_SLOT_VECTOR_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_STABLE_NUMERIC_PRELOAD_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_STABLE_STRING_PRELOAD_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_REGEXP_PLAN_PRELOAD_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_PRELOAD_CLOSURE_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_PRELOAD_UNCLASSIFIED_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_PRELOAD_EMPTY_OPTIONAL_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_PRELOAD_EMPTY_OPTIONAL_FAMILIES),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_PRELOAD_UNCLASSIFIED_AFTER_EMPTY_OPTIONAL_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_OUTER_SLICE_PROBE_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_POST_METADATA_SETUP_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_PACKED_READ_GUARD_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_MIXED_DOMAIN_GUARD_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_MIXED_DOMAIN_POLICY_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_MIXED_OBJECT_OWNERSHIP_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_MIXED_OBJECT_GUARD_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_MIXED_NUMERIC_OWNERSHIP_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_MIXED_I64_GUARD_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_MIXED_F64_GUARD_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_MIXED_STRING_GUARD_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_MIXED_DOMAIN_UNCLASSIFIED_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_MIXED_SLOT_SUMMARY_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_MIXED_BITCAST_SLOT_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_MIXED_F64_SLOT_MERGE_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_METADATA_ENV_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_TYPED_ARRAY_META_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_BUFFER_META_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_STRING_DIRECT_META_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_MULTI_WRITE_META_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_MONO_PROP_META_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_CWC_PROBE_META_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_CWC_SUFFIX_META_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_INDEXED_POST_WRITE_META_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_METADATA_UNCLASSIFIED_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_DIRECT_CALL_PACKED_SUM_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_FRAME_ARRAY_PACKED_META_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_DIRECT_CALL_PACKED_SUM_PUBLISH_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_REGEXP_EXECUTE_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_CLOSED_FORM_RELEVANCE_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_CLOSED_FORM_ATTEMPT_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_CLOSED_FORM_RELEVANT_ROWS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_CLOSED_FORM_IRRELEVANT_ROWS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_CLOSED_FORM_IRRELEVANT_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_POST_METADATA_EMPTY_GATE_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_POST_METADATA_EMPTY_PREDICATE_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_POST_METADATA_UNCLASSIFIED_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_POST_METADATA_ENVELOPE_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_POST_METADATA_CLASSIFIED_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_POST_METADATA_REMAINDER_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_POST_METADATA_TAIL_ACCOUNTING_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_POST_METADATA_PRE_BODY_ENVELOPE_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_POST_METADATA_BODY_ENVELOPE_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_POST_METADATA_BODY_CLASSIFIED_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_POST_METADATA_BODY_REMAINDER_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_POST_METADATA_SCAFFOLDING_REMAINDER_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_POST_METADATA_EMPTY_ENVELOPE_ROWS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_POST_METADATA_EMPTY_SCAFFOLDING_REMAINDER_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_PACKED_READ_SLOTS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_PACKED_READ_ALL_SAFE_I64_SLOTS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_PACKED_READ_BOUNDED_SITES),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_PACKED_READ_MASKED_REQUIREMENTS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_MASKED_ACCUMULATOR_GUARDS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_PACKED_READ_ACCUMULATOR_GUARDS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_MIXED_OBJECT_SLOTS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_MIXED_I64_SLOTS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_MIXED_F64_SLOTS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_MIXED_STRING_SLOTS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_MIXED_OBJECT_GUARD_SKIPPED_ROWS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_MIXED_NUMERIC_GUARD_SKIPPED_ROWS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_MIXED_COMPACT_GUARD_BODY_EMPTY_ROWS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_MIXED_COMPACT_GUARD_BODY_EMPTY_UNCLASSIFIED_NS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_SITE135_ALL_EMPTY_SCAFFOLD_ROWS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_MIXED_OBJECT_CHECKED_SLOTS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_MIXED_I64_CHECKED_SLOTS),
        load(&OSR_PRE_SNAPSHOT_SUMMARY_MIXED_F64_CHECKED_SLOTS),
    );
}

thread_local! {
    static LEJIT_SITE338_PREHOT_PREFIX_START: RefCell<Option<std::time::Instant>> =
        const { RefCell::new(None) };
    static LEJIT_SITE338_PREHOT_PREFIX_REPORTED: RefCell<bool> = const { RefCell::new(false) };
    static LEJIT_SITE338_OSR_COUNTER_DISPATCH_SUMMARY: RefCell<Site338OsrCounterDispatchSummary> =
        const { RefCell::new(Site338OsrCounterDispatchSummary::new()) };
}

#[derive(Clone, Copy)]
struct Site338OsrCounterDispatchSummary {
    first_count: u32,
    last_count: u32,
    visits: u32,
    cold_visits: u32,
    hot_visits: u32,
    fired_visits: u32,
    total_ns: u128,
    cold_ns: u128,
    hot_ns: u128,
    fired_ns: u128,
}

impl Site338OsrCounterDispatchSummary {
    const fn new() -> Self {
        Self {
            first_count: 0,
            last_count: 0,
            visits: 0,
            cold_visits: 0,
            hot_visits: 0,
            fired_visits: 0,
            total_ns: 0,
            cold_ns: 0,
            hot_ns: 0,
            fired_ns: 0,
        }
    }

    fn reset(&mut self, first_count: u32) {
        *self = Self::new();
        self.first_count = first_count;
        self.last_count = first_count;
    }

    fn record(&mut self, count: u32, hot: bool, fired: bool, total_ns: u128) {
        if self.visits == 0 {
            self.first_count = count;
        }
        self.last_count = count;
        self.visits = self.visits.saturating_add(1);
        self.total_ns = self.total_ns.saturating_add(total_ns);
        if fired {
            self.fired_visits = self.fired_visits.saturating_add(1);
            self.fired_ns = self.fired_ns.saturating_add(total_ns);
        } else if hot {
            self.hot_visits = self.hot_visits.saturating_add(1);
            self.hot_ns = self.hot_ns.saturating_add(total_ns);
        } else {
            self.cold_visits = self.cold_visits.saturating_add(1);
            self.cold_ns = self.cold_ns.saturating_add(total_ns);
        }
    }
}

pub(super) fn trace_site338_prehot_prefix_start(site_pc: usize, count: u32) {
    if site_pc != 338 || !lejit_site338_prehot_prefix_timing_witness() {
        return;
    }
    let already_started = LEJIT_SITE338_PREHOT_PREFIX_START.with(|slot| slot.borrow().is_some());
    if already_started {
        return;
    }
    LEJIT_SITE338_PREHOT_PREFIX_START.with(|slot| {
        *slot.borrow_mut() = Some(std::time::Instant::now());
    });
    LEJIT_SITE338_PREHOT_PREFIX_REPORTED.with(|slot| {
        *slot.borrow_mut() = false;
    });
    LEJIT_SITE338_OSR_COUNTER_DISPATCH_SUMMARY.with(|slot| {
        slot.borrow_mut().reset(count);
    });
    eprintln!(
        "[site338-prehot-prefix-start] site={site_pc} first_observed_count={count} next=P-RUNTIME-MANDELBROT-PREHOT-PREFIX-PHASE-SPLIT"
    );
}

pub(super) fn trace_site338_prehot_prefix_fire(
    site_pc: usize,
    count: u32,
    osr_hot: bool,
    osr_fired: bool,
    osr_phase_ns: u128,
) {
    if site_pc != 338 || !osr_hot || !osr_fired || !lejit_site338_prehot_prefix_timing_witness() {
        return;
    }
    let already_reported = LEJIT_SITE338_PREHOT_PREFIX_REPORTED.with(|slot| *slot.borrow());
    if already_reported {
        return;
    }
    let prehot_ns = LEJIT_SITE338_PREHOT_PREFIX_START.with(|slot| {
        slot.borrow()
            .as_ref()
            .map(std::time::Instant::elapsed)
            .map(|elapsed| elapsed.as_nanos())
    });
    LEJIT_SITE338_PREHOT_PREFIX_REPORTED.with(|slot| {
        *slot.borrow_mut() = true;
    });
    eprintln!(
        "[site338-prehot-prefix-timing] site={site_pc} count={count} hot={osr_hot} fired={osr_fired} first_backedge_to_fire_ns={} osr_phase_ns={osr_phase_ns} next=P-RUNTIME-MANDELBROT-PREHOT-OSR-COUNTER-DISPATCH-COST",
        prehot_ns
            .map(|value| value.to_string())
            .unwrap_or_else(|| "missing".to_string())
    );
}

pub(super) fn trace_site338_osr_counter_dispatch_cost(
    site_pc: usize,
    count: u32,
    osr_hot: bool,
    osr_fired: bool,
    total_ns: u128,
) {
    if site_pc != 338 || !lejit_site338_prehot_prefix_timing_witness() {
        return;
    }
    LEJIT_SITE338_OSR_COUNTER_DISPATCH_SUMMARY.with(|slot| {
        let mut summary = slot.borrow_mut();
        summary.record(count, osr_hot, osr_fired, total_ns);
        if !osr_fired {
            return;
        }
        let avg_ns = if summary.visits == 0 {
            0
        } else {
            summary.total_ns / u128::from(summary.visits)
        };
        let cold_avg_ns = if summary.cold_visits == 0 {
            0
        } else {
            summary.cold_ns / u128::from(summary.cold_visits)
        };
        eprintln!(
            "[site338-osr-counter-dispatch-cost] site={site_pc} first_count={} last_count={} visits={} cold_visits={} hot_visits={} fired_visits={} total_ns={} cold_ns={} hot_ns={} fired_ns={} avg_ns={} cold_avg_ns={} next=P-RUNTIME-MANDELBROT-PREHOT-INTERPRETER-OP-MIX-OR-ROUTE-AWAY",
            summary.first_count,
            summary.last_count,
            summary.visits,
            summary.cold_visits,
            summary.hot_visits,
            summary.fired_visits,
            summary.total_ns,
            summary.cold_ns,
            summary.hot_ns,
            summary.fired_ns,
            avg_ns,
            cold_avg_ns
        );
    });
}
