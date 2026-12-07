use super::lejit_direct_call_helpers::{
    cached_predicate_child_object_string_props_compare_candidate,
    cached_predicate_child_string_array_compare_candidate, dense_string_array_compare_fast_path,
    object_name_value_string_compare_fast_path,
};
use super::lejit_env::{
    lejit_aria_accessor_proxy_refusal_contract_enabled,
    lejit_aria_admission_time_cell_publication_contract_enabled,
    lejit_aria_callsite_direct_entry_execute_probe_enabled,
    lejit_aria_callsite_direct_entry_execute_timing_enabled,
    lejit_aria_callsite_direct_entry_summary_every, lejit_aria_callsite_direct_entry_trace_enabled,
    lejit_aria_dictionary_value_cell_contract_enabled,
    lejit_aria_gc_root_validity_contract_enabled,
    lejit_aria_generated_entry_table_prebody_publication_contract_enabled,
    lejit_aria_generated_tag_payload_consumption_contract_enabled,
    lejit_aria_parent_fusion_timing_enabled, lejit_aria_runtime_direct_continuation_timing_enabled,
    lejit_aria_shape_value_cell_contract_enabled,
};
use super::lejit_osr_types::EntryStablePreloadGuard;
use super::lejit_telemetry::{
    record_lejit_aria_parent_fusion_timing, AriaAccessorProxyCellClass, AriaDictionaryCellClass,
    AriaGcRootCellClass,
};
use super::object_property_ops::cwc_own_data_value;
use super::runtime_profiles::{
    ARIA_CALLSITE_DIRECT_ENTRY_CANDIDATES, ARIA_CALLSITE_DIRECT_ENTRY_EXECUTE_FIRED,
    ARIA_CALLSITE_DIRECT_ENTRY_EXECUTE_PRECHECK_NS, ARIA_CALLSITE_DIRECT_ENTRY_EXECUTE_RUNTIME_NS,
    ARIA_CALLSITE_DIRECT_ENTRY_EXECUTE_TOTAL_NS, ARIA_CALLSITE_RUNTIME_DIRECT_CONTINUATION_FIRED,
    ARIA_CALLSITE_RUNTIME_DIRECT_CONTINUATION_TIMING_CONTRACT_NS,
    ARIA_CALLSITE_RUNTIME_DIRECT_CONTINUATION_TIMING_GUARD_NS,
    ARIA_CALLSITE_RUNTIME_DIRECT_CONTINUATION_TIMING_LOOKUP_NS,
    ARIA_CALLSITE_RUNTIME_DIRECT_CONTINUATION_TIMING_PAYLOAD_NS,
    ARIA_CALLSITE_RUNTIME_DIRECT_CONTINUATION_TIMING_RUNTIME_NS,
    ARIA_CALLSITE_RUNTIME_DIRECT_CONTINUATION_TIMING_TOTAL_NS,
};
use super::runtime_types::value_kind_name;
use super::{
    current_runtime_for_jit_helper, entry_stable_preload_guards_valid, record_synthetic_deopt,
    Runtime,
};
use crate::value::{InternalKind, PropertyKey, Value};

pub(super) fn aria_parent_own_data_value(
    rt: &Runtime,
    receiver_id: rusty_js_gc::ObjectId,
    prop: &str,
) -> Option<Value> {
    cwc_own_data_value(rt.obj(receiver_id), prop).cloned()
}

pub(super) fn trace_aria_callsite_direct_entry_candidate(
    display_name: &str,
    params: u16,
    guards: &[EntryStablePreloadGuard],
    direct_call_leaf_specs: &[rusty_js_jit::DirectCallLeafSpec],
    aria_contracts: &[rusty_js_jit::AriaCallsiteDirectEntryContract],
    source: &str,
) {
    if !lejit_aria_callsite_direct_entry_trace_enabled()
        || display_name != "ariaRoleRelationConceptEquals"
        || params != 2
    {
        return;
    }
    let predicate_leafs = direct_call_leaf_specs
        .iter()
        .filter(|spec| matches!(spec.leaf, rusty_js_jit::DirectCallLeaf::PredicateObjObj))
        .count();
    if predicate_leafs != 2 || direct_call_leaf_specs.len() != 2 {
        return;
    }
    let candidate_count = ARIA_CALLSITE_DIRECT_ENTRY_CANDIDATES
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1;
    eprintln!(
        "[entry-jit-trace] aria-callsite-direct-entry-candidate source={source} name={display_name} params={params} guards={guards:?} direct_leafs={direct_call_leaf_specs:?} aria_contracts={aria_contracts:?} doc750_tier=C/E/F receiver=P-LEJIT-ARIA-CALLER-LOOP-CALLSITE-DIRECT-ENTRY"
    );
    let every = lejit_aria_callsite_direct_entry_summary_every();
    if every != 0 && candidate_count % every == 0 {
        eprintln!(
            "[entry-jit-trace] aria-callsite-direct-entry-summary candidates={candidate_count} source={source} name={display_name} params={params} predicate_leafs={predicate_leafs} aria_contracts={} receiver=P-LEJIT-ARIA-CALLER-LOOP-CALLSITE-DIRECT-ENTRY-CONSUMPTION",
            aria_contracts.len()
        );
    }
}

fn aria_shape_value_cell_ptr(
    rt: &Runtime,
    receiver_id: rusty_js_gc::ObjectId,
    prop: &str,
) -> Option<usize> {
    let receiver = rt.heap.get(receiver_id)?;
    if matches!(receiver.internal_kind, crate::value::InternalKind::Proxy(_)) {
        return None;
    }
    let (_shape_ptr, slot) = receiver.shape_ptr_and_slot_for(prop)?;
    let value = receiver.shape_values.get(slot as usize)?;
    Some(value as *const Value as usize)
}

pub(super) fn publish_aria_shape_value_cell_contract(
    rt: &Runtime,
    lhs_id: rusty_js_gc::ObjectId,
    rhs_id: rusty_js_gc::ObjectId,
    name_prop: &str,
    constraints_prop: &str,
    attributes_prop: &str,
) -> bool {
    let specs = [
        (
            rusty_js_jit::deopt::ARIA_SHAPE_CELL_LHS_NAME,
            lhs_id,
            name_prop,
        ),
        (
            rusty_js_jit::deopt::ARIA_SHAPE_CELL_RHS_NAME,
            rhs_id,
            name_prop,
        ),
        (
            rusty_js_jit::deopt::ARIA_SHAPE_CELL_LHS_CONSTRAINTS,
            lhs_id,
            constraints_prop,
        ),
        (
            rusty_js_jit::deopt::ARIA_SHAPE_CELL_RHS_CONSTRAINTS,
            rhs_id,
            constraints_prop,
        ),
        (
            rusty_js_jit::deopt::ARIA_SHAPE_CELL_LHS_ATTRIBUTES,
            lhs_id,
            attributes_prop,
        ),
        (
            rusty_js_jit::deopt::ARIA_SHAPE_CELL_RHS_ATTRIBUTES,
            rhs_id,
            attributes_prop,
        ),
    ];
    let mut ptrs = [0usize; rusty_js_jit::deopt::ARIA_SHAPE_CELL_COUNT];
    for (cell, receiver_id, prop) in specs {
        let Some(ptr) = aria_shape_value_cell_ptr(rt, receiver_id, prop) else {
            rusty_js_jit::deopt::aria_shape_value_cell_clear();
            return false;
        };
        ptrs[cell] = ptr;
    }
    rusty_js_jit::deopt::aria_shape_value_cell_clear();
    for (cell, ptr) in ptrs.into_iter().enumerate() {
        rusty_js_jit::deopt::aria_shape_value_cell_set(cell, ptr);
    }
    true
}

pub(super) fn report_aria_shape_value_cell_contract_once(
    rt: &Runtime,
    lhs_id: rusty_js_gc::ObjectId,
    rhs_id: rusty_js_gc::ObjectId,
    name_prop: &str,
    constraints_prop: &str,
    attributes_prop: &str,
) {
    static REPORTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !lejit_aria_shape_value_cell_contract_enabled()
        || REPORTED.swap(true, std::sync::atomic::Ordering::Relaxed)
    {
        return;
    }
    let published = publish_aria_shape_value_cell_contract(
        rt,
        lhs_id,
        rhs_id,
        name_prop,
        constraints_prop,
        attributes_prop,
    );
    let ptrs: Vec<usize> = (0..rusty_js_jit::deopt::ARIA_SHAPE_CELL_COUNT)
        .map(rusty_js_jit::deopt::aria_shape_value_cell_for_test)
        .collect();
    let all_nonzero = ptrs.iter().all(|ptr| *ptr != 0);
    eprintln!(
        "[aria-shape-value-cell-contract] lhs={} rhs={} name_prop={} constraints_prop={} attributes_prop={} cell_count={} published={} all_nonzero={} ptrs={:?} receiver=P-LEJIT-ARIA-GENERATED-PARENT-PREDICATE-SHAPE-VALUE-CELL-CONTRACT next_receiver=P-LEJIT-ARIA-GENERATED-PARENT-PREDICATE-DICTIONARY-VALUE-CELL-CONTRACT",
        lhs_id.0,
        rhs_id.0,
        name_prop,
        constraints_prop,
        attributes_prop,
        rusty_js_jit::deopt::ARIA_SHAPE_CELL_COUNT,
        published,
        all_nonzero,
        ptrs
    );
}

fn aria_dictionary_value_cell_class(
    rt: &Runtime,
    receiver_id: rusty_js_gc::ObjectId,
    prop: &str,
) -> AriaDictionaryCellClass {
    let Some(receiver) = rt.heap.get(receiver_id) else {
        return AriaDictionaryCellClass::Refused("missing-receiver");
    };
    if matches!(receiver.internal_kind, crate::value::InternalKind::Proxy(_)) {
        return AriaDictionaryCellClass::Refused("proxy");
    }
    if receiver.shape_ptr_and_slot_for(prop).is_some() {
        return AriaDictionaryCellClass::Shape;
    }
    let Some(desc) = receiver
        .properties
        .iter()
        .find_map(|(key, desc)| match key {
            crate::value::PropertyKey::String(name) if name == prop => Some(desc),
            _ => None,
        })
    else {
        return AriaDictionaryCellClass::Refused("missing-property");
    };
    if desc.getter.is_some() || desc.setter.is_some() {
        return AriaDictionaryCellClass::Refused("accessor");
    }
    AriaDictionaryCellClass::DictionaryData(&desc.value as *const Value as usize)
}

pub(super) fn report_aria_dictionary_value_cell_contract_once(
    rt: &Runtime,
    lhs_id: rusty_js_gc::ObjectId,
    rhs_id: rusty_js_gc::ObjectId,
    name_prop: &str,
    constraints_prop: &str,
    attributes_prop: &str,
) {
    static REPORTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !lejit_aria_dictionary_value_cell_contract_enabled()
        || REPORTED.swap(true, std::sync::atomic::Ordering::Relaxed)
    {
        return;
    }
    let specs = [
        (
            rusty_js_jit::deopt::ARIA_SHAPE_CELL_LHS_NAME,
            lhs_id,
            name_prop,
        ),
        (
            rusty_js_jit::deopt::ARIA_SHAPE_CELL_RHS_NAME,
            rhs_id,
            name_prop,
        ),
        (
            rusty_js_jit::deopt::ARIA_SHAPE_CELL_LHS_CONSTRAINTS,
            lhs_id,
            constraints_prop,
        ),
        (
            rusty_js_jit::deopt::ARIA_SHAPE_CELL_RHS_CONSTRAINTS,
            rhs_id,
            constraints_prop,
        ),
        (
            rusty_js_jit::deopt::ARIA_SHAPE_CELL_LHS_ATTRIBUTES,
            lhs_id,
            attributes_prop,
        ),
        (
            rusty_js_jit::deopt::ARIA_SHAPE_CELL_RHS_ATTRIBUTES,
            rhs_id,
            attributes_prop,
        ),
    ];
    let mut ptrs = [0usize; rusty_js_jit::deopt::ARIA_SHAPE_CELL_COUNT];
    let mut shape_cells = 0usize;
    let mut dictionary_cells = 0usize;
    let mut refused_cells = 0usize;
    let mut first_refusal = "none";
    for (cell, receiver_id, prop) in specs {
        match aria_dictionary_value_cell_class(rt, receiver_id, prop) {
            AriaDictionaryCellClass::Shape => {
                shape_cells += 1;
            }
            AriaDictionaryCellClass::DictionaryData(ptr) => {
                dictionary_cells += 1;
                ptrs[cell] = ptr;
            }
            AriaDictionaryCellClass::Refused(reason) => {
                refused_cells += 1;
                if first_refusal == "none" {
                    first_refusal = reason;
                }
            }
        }
    }
    let published = dictionary_cells == rusty_js_jit::deopt::ARIA_SHAPE_CELL_COUNT;
    if !published && first_refusal == "none" && shape_cells > 0 {
        first_refusal = "shape-backed-active";
    }
    rusty_js_jit::deopt::aria_dictionary_value_cell_clear();
    if published {
        for (cell, ptr) in ptrs.into_iter().enumerate() {
            rusty_js_jit::deopt::aria_dictionary_value_cell_set(cell, ptr);
        }
    }
    let published_ptrs: Vec<usize> = (0..rusty_js_jit::deopt::ARIA_SHAPE_CELL_COUNT)
        .map(rusty_js_jit::deopt::aria_dictionary_value_cell_for_test)
        .collect();
    let all_nonzero = published_ptrs.iter().all(|ptr| *ptr != 0);
    let mouth_gate_refusal = !published;
    let next_receiver = if published {
        "P-LEJIT-ARIA-GENERATED-PARENT-PREDICATE-ACCESSOR-PROXY-REFUSAL-CONTRACT"
    } else {
        "P-LEJIT-ARIA-GENERATED-PARENT-PREDICATE-ACCESSOR-PROXY-REFUSAL-CONTRACT"
    };
    eprintln!(
        "[aria-dictionary-value-cell-contract] lhs={} rhs={} name_prop={} constraints_prop={} attributes_prop={} cell_count={} shape_cells={} dictionary_cells={} refused_cells={} published={} all_nonzero={} mouth_gate_refusal={} first_refusal={} ptrs={:?} receiver=P-LEJIT-ARIA-GENERATED-PARENT-PREDICATE-DICTIONARY-VALUE-CELL-CONTRACT next_receiver={}",
        lhs_id.0,
        rhs_id.0,
        name_prop,
        constraints_prop,
        attributes_prop,
        rusty_js_jit::deopt::ARIA_SHAPE_CELL_COUNT,
        shape_cells,
        dictionary_cells,
        refused_cells,
        published,
        all_nonzero,
        mouth_gate_refusal,
        first_refusal,
        published_ptrs,
        next_receiver
    );
}

fn aria_contract_prop_names<'a>(
    proto: &'a rusty_js_bytecode::compiler::FunctionProto,
    contract: &rusty_js_jit::translator::AriaCallsiteDirectEntryContract,
) -> Option<(&'a str, &'a str, &'a str)> {
    let Some(rusty_js_bytecode::constants::Constant::String(name_prop)) =
        proto.constants.get(contract.name_prop_idx)
    else {
        return None;
    };
    let Some(rusty_js_bytecode::constants::Constant::String(constraints_prop)) =
        proto.constants.get(contract.constraints_prop_idx)
    else {
        return None;
    };
    let Some(rusty_js_bytecode::constants::Constant::String(attributes_prop)) =
        proto.constants.get(contract.attributes_prop_idx)
    else {
        return None;
    };
    Some((name_prop, constraints_prop, attributes_prop))
}

fn aria_value_cell_table_all_nonzero() -> bool {
    (0..rusty_js_jit::deopt::ARIA_SHAPE_CELL_COUNT)
        .map(rusty_js_jit::deopt::aria_shape_value_cell_for_test)
        .all(|ptr| ptr != 0)
}

fn aria_value_cell_tag_and_payload(ptr: usize) -> Option<(u8, usize)> {
    if ptr == 0 {
        return None;
    }
    let value_ptr = ptr as *const Value;
    let tag = unsafe { *(value_ptr as *const u8) };
    let payload = unsafe {
        *((value_ptr as *const u8).add(crate::value::VALUE_NUMBER_PAYLOAD_OFFSET) as *const usize)
    };
    Some((tag, payload))
}

pub(super) fn report_aria_generated_tag_payload_consumption_contract_once(
    rt: &Runtime,
    lhs_id: rusty_js_gc::ObjectId,
    rhs_id: rusty_js_gc::ObjectId,
    name_prop: &str,
    constraints_prop: &str,
    attributes_prop: &str,
) {
    static REPORTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !lejit_aria_generated_tag_payload_consumption_contract_enabled()
        || REPORTED.swap(true, std::sync::atomic::Ordering::Relaxed)
    {
        return;
    }
    let preentry_cells_available = aria_value_cell_table_all_nonzero();
    let helper_published = publish_aria_shape_value_cell_contract(
        rt,
        lhs_id,
        rhs_id,
        name_prop,
        constraints_prop,
        attributes_prop,
    );
    let expected_tags = [
        crate::value::VALUE_TAG_STRING,
        crate::value::VALUE_TAG_STRING,
        crate::value::VALUE_TAG_OBJECT,
        crate::value::VALUE_TAG_OBJECT,
        crate::value::VALUE_TAG_OBJECT,
        crate::value::VALUE_TAG_OBJECT,
    ];
    let mut tag_cells = 0usize;
    let mut payload_cells = 0usize;
    let mut string_tag_cells = 0usize;
    let mut object_tag_cells = 0usize;
    let mut tag_mismatch_cells = 0usize;
    let mut zero_payload_cells = 0usize;
    let mut first_refusal = "none";
    let mut observed_tags = Vec::with_capacity(rusty_js_jit::deopt::ARIA_SHAPE_CELL_COUNT);
    let mut observed_payloads = Vec::with_capacity(rusty_js_jit::deopt::ARIA_SHAPE_CELL_COUNT);
    for (cell, expected_tag) in expected_tags.into_iter().enumerate() {
        let ptr = rusty_js_jit::deopt::aria_shape_value_cell_for_test(cell);
        match aria_value_cell_tag_and_payload(ptr) {
            Some((tag, payload)) => {
                tag_cells += 1;
                payload_cells += 1;
                observed_tags.push(tag);
                observed_payloads.push(payload);
                if tag == crate::value::VALUE_TAG_STRING {
                    string_tag_cells += 1;
                } else if tag == crate::value::VALUE_TAG_OBJECT {
                    object_tag_cells += 1;
                }
                if tag != expected_tag {
                    tag_mismatch_cells += 1;
                    if first_refusal == "none" {
                        first_refusal = "tag-mismatch";
                    }
                }
                if payload == 0 {
                    zero_payload_cells += 1;
                    if first_refusal == "none" {
                        first_refusal = "zero-payload";
                    }
                }
            }
            None => {
                if first_refusal == "none" {
                    first_refusal = "missing-cell";
                }
            }
        }
    }
    let cell_count = rusty_js_jit::deopt::ARIA_SHAPE_CELL_COUNT;
    let helper_side_tag_payload_loads_valid = helper_published
        && tag_cells == cell_count
        && payload_cells == cell_count
        && string_tag_cells == 2
        && object_tag_cells == 4
        && tag_mismatch_cells == 0
        && zero_payload_cells == 0;
    let generated_tag_payload_consumption_contract =
        preentry_cells_available && helper_side_tag_payload_loads_valid;
    let generated_parent_predicate_mouth_gate = !generated_tag_payload_consumption_contract;
    if first_refusal == "none" && !preentry_cells_available {
        first_refusal = "admission-time-cell-publication-missing";
    }
    eprintln!(
        "[aria-generated-tag-payload-consumption-contract] lhs={} rhs={} name_prop={} constraints_prop={} attributes_prop={} cell_count={} preentry_cells_available={} helper_published={} tag_cells={} payload_cells={} string_tag_cells={} object_tag_cells={} tag_mismatch_cells={} zero_payload_cells={} value_tag_offset=0 value_payload_offset={} observed_tags={:?} observed_payloads={:?} helper_side_tag_payload_loads_valid={} generated_tag_payload_consumption_contract={} generated_parent_predicate_mouth_gate={} first_refusal={} receiver=P-LEJIT-ARIA-GENERATED-PARENT-PREDICATE-GENERATED-TAG-PAYLOAD-CONSUMPTION next_receiver=P-LEJIT-ARIA-GENERATED-PARENT-PREDICATE-ADMISSION-TIME-CELL-PUBLICATION",
        lhs_id.0,
        rhs_id.0,
        name_prop,
        constraints_prop,
        attributes_prop,
        cell_count,
        preentry_cells_available,
        helper_published,
        tag_cells,
        payload_cells,
        string_tag_cells,
        object_tag_cells,
        tag_mismatch_cells,
        zero_payload_cells,
        crate::value::VALUE_NUMBER_PAYLOAD_OFFSET,
        observed_tags,
        observed_payloads,
        helper_side_tag_payload_loads_valid,
        generated_tag_payload_consumption_contract,
        generated_parent_predicate_mouth_gate,
        first_refusal
    );
}

pub(super) fn report_aria_admission_time_cell_publication_contract_once(
    rt: &Runtime,
    lhs_id: rusty_js_gc::ObjectId,
    rhs_id: rusty_js_gc::ObjectId,
    stable_proto: &rusty_js_bytecode::compiler::FunctionProto,
    contract: &rusty_js_jit::translator::AriaCallsiteDirectEntryContract,
    seam: &'static str,
) {
    static REPORTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !lejit_aria_admission_time_cell_publication_contract_enabled()
        || REPORTED.swap(true, std::sync::atomic::Ordering::Relaxed)
    {
        return;
    }
    let preentry_cells_available = aria_value_cell_table_all_nonzero();
    let Some((name_prop, constraints_prop, attributes_prop)) =
        aria_contract_prop_names(stable_proto, contract)
    else {
        eprintln!(
            "[aria-admission-time-cell-publication-contract] lhs={} rhs={} seam={} constants_resolved=false expected_props=false preentry_cells_available={} admission_published=false postentry_cells_available=false admission_time_cell_publication_contract=false generated_parent_predicate_mouth_gate=true first_refusal=constant-resolution receiver=P-LEJIT-ARIA-GENERATED-PARENT-PREDICATE-ADMISSION-TIME-CELL-PUBLICATION next_receiver=P-LEJIT-ARIA-GENERATED-PARENT-PREDICATE-ENTRY-TABLE-CONSUMPTION",
            lhs_id.0,
            rhs_id.0,
            seam,
            preentry_cells_available
        );
        return;
    };
    let expected_props =
        name_prop == "name" && constraints_prop == "constraints" && attributes_prop == "attributes";
    let admission_published = if expected_props {
        publish_aria_shape_value_cell_contract(
            rt,
            lhs_id,
            rhs_id,
            name_prop,
            constraints_prop,
            attributes_prop,
        )
    } else {
        rusty_js_jit::deopt::aria_shape_value_cell_clear();
        false
    };
    let ptrs: Vec<usize> = (0..rusty_js_jit::deopt::ARIA_SHAPE_CELL_COUNT)
        .map(rusty_js_jit::deopt::aria_shape_value_cell_for_test)
        .collect();
    let postentry_cells_available = ptrs.iter().all(|ptr| *ptr != 0);
    let admission_time_cell_publication_contract =
        expected_props && admission_published && postentry_cells_available;
    let generated_parent_predicate_mouth_gate = !admission_time_cell_publication_contract;
    let first_refusal = if !expected_props {
        "expected-property-triple"
    } else if !admission_published {
        "admission-publication-failed"
    } else if !postentry_cells_available {
        "postentry-cells-missing"
    } else {
        "none"
    };
    eprintln!(
        "[aria-admission-time-cell-publication-contract] lhs={} rhs={} seam={} name_prop={} constraints_prop={} attributes_prop={} cell_count={} constants_resolved=true expected_props={} preentry_cells_available={} admission_published={} postentry_cells_available={} ptrs={:?} admission_time_cell_publication_contract={} generated_parent_predicate_mouth_gate={} first_refusal={} receiver=P-LEJIT-ARIA-GENERATED-PARENT-PREDICATE-ADMISSION-TIME-CELL-PUBLICATION next_receiver=P-LEJIT-ARIA-GENERATED-PARENT-PREDICATE-ENTRY-TABLE-CONSUMPTION",
        lhs_id.0,
        rhs_id.0,
        seam,
        name_prop,
        constraints_prop,
        attributes_prop,
        rusty_js_jit::deopt::ARIA_SHAPE_CELL_COUNT,
        expected_props,
        preentry_cells_available,
        admission_published,
        postentry_cells_available,
        ptrs,
        admission_time_cell_publication_contract,
        generated_parent_predicate_mouth_gate,
        first_refusal
    );
}

pub(super) fn publish_aria_generated_entry_table_prebody_publication_contract(
    rt: &Runtime,
    lhs_id: rusty_js_gc::ObjectId,
    rhs_id: rusty_js_gc::ObjectId,
    stable_proto: &rusty_js_bytecode::compiler::FunctionProto,
    contract: &rusty_js_jit::translator::AriaCallsiteDirectEntryContract,
    seam: &'static str,
) -> bool {
    if !lejit_aria_generated_entry_table_prebody_publication_contract_enabled() {
        return false;
    }
    let prebody_cells_before = aria_value_cell_table_all_nonzero();
    let Some((name_prop, constraints_prop, attributes_prop)) =
        aria_contract_prop_names(stable_proto, contract)
    else {
        static REPORTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if !REPORTED.swap(true, std::sync::atomic::Ordering::Relaxed) {
            eprintln!(
                "[aria-generated-entry-table-prebody-publication-contract] lhs={} rhs={} seam={} constants_resolved=false expected_props=false prebody_cells_before={} prebody_published=false prebody_cells_after=false generated_entry_table_prebody_publication_contract=false generated_parent_predicate_mouth_gate=true first_refusal=constant-resolution receiver=P-LEJIT-ARIA-GENERATED-PARENT-PREDICATE-GENERATED-ENTRY-TABLE-PREBODY-PUBLICATION next_receiver=P-LEJIT-ARIA-GENERATED-PARENT-PREDICATE-GENERATED-TAG-PAYLOAD-DEREFERENCE",
                lhs_id.0,
                rhs_id.0,
                seam,
                prebody_cells_before
            );
        }
        return false;
    };
    let expected_props =
        name_prop == "name" && constraints_prop == "constraints" && attributes_prop == "attributes";
    let prebody_published = if expected_props {
        publish_aria_shape_value_cell_contract(
            rt,
            lhs_id,
            rhs_id,
            name_prop,
            constraints_prop,
            attributes_prop,
        )
    } else {
        rusty_js_jit::deopt::aria_shape_value_cell_clear();
        false
    };
    let ptrs: Vec<usize> = (0..rusty_js_jit::deopt::ARIA_SHAPE_CELL_COUNT)
        .map(rusty_js_jit::deopt::aria_shape_value_cell_for_test)
        .collect();
    let prebody_cells_after = ptrs.iter().all(|ptr| *ptr != 0);
    let generated_entry_table_prebody_publication_contract =
        expected_props && prebody_published && prebody_cells_after;
    let generated_parent_predicate_mouth_gate = !generated_entry_table_prebody_publication_contract;
    let first_refusal = if !expected_props {
        "expected-property-triple"
    } else if !prebody_published {
        "prebody-publication-failed"
    } else if !prebody_cells_after {
        "prebody-cells-missing"
    } else {
        "none"
    };
    static REPORTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !REPORTED.swap(true, std::sync::atomic::Ordering::Relaxed) {
        eprintln!(
            "[aria-generated-entry-table-prebody-publication-contract] lhs={} rhs={} seam={} name_prop={} constraints_prop={} attributes_prop={} cell_count={} constants_resolved=true expected_props={} prebody_cells_before={} prebody_published={} prebody_cells_after={} ptrs={:?} generated_entry_table_prebody_publication_contract={} generated_parent_predicate_mouth_gate={} first_refusal={} receiver=P-LEJIT-ARIA-GENERATED-PARENT-PREDICATE-GENERATED-ENTRY-TABLE-PREBODY-PUBLICATION next_receiver=P-LEJIT-ARIA-GENERATED-PARENT-PREDICATE-GENERATED-TAG-PAYLOAD-DEREFERENCE",
            lhs_id.0,
            rhs_id.0,
            seam,
            name_prop,
            constraints_prop,
            attributes_prop,
            rusty_js_jit::deopt::ARIA_SHAPE_CELL_COUNT,
            expected_props,
            prebody_cells_before,
            prebody_published,
            prebody_cells_after,
            ptrs,
            generated_entry_table_prebody_publication_contract,
            generated_parent_predicate_mouth_gate,
            first_refusal
        );
    }
    generated_entry_table_prebody_publication_contract
}

fn aria_gc_root_cell_class(
    rt: &Runtime,
    receiver_id: rusty_js_gc::ObjectId,
    prop: &str,
) -> AriaGcRootCellClass {
    let Some(receiver) = rt.heap.get(receiver_id) else {
        return AriaGcRootCellClass::Refused("missing-receiver");
    };
    if matches!(receiver.internal_kind, crate::value::InternalKind::Proxy(_)) {
        return AriaGcRootCellClass::Refused("proxy");
    }
    if let Some((_shape_ptr, slot)) = receiver.shape_ptr_and_slot_for(prop) {
        let Some(value) = receiver.shape_values.get(slot as usize) else {
            return AriaGcRootCellClass::Refused("missing-shape-value");
        };
        return AriaGcRootCellClass::Shape(value_kind_name(value));
    }
    let Some(desc) = receiver
        .properties
        .iter()
        .find_map(|(key, desc)| match key {
            crate::value::PropertyKey::String(name) if name == prop => Some(desc),
            _ => None,
        })
    else {
        return AriaGcRootCellClass::Refused("missing-property");
    };
    if desc.getter.is_some() || desc.setter.is_some() {
        return AriaGcRootCellClass::Refused("accessor");
    }
    AriaGcRootCellClass::DictionaryData(value_kind_name(&desc.value))
}

pub(super) fn report_aria_gc_root_validity_contract_once(
    rt: &Runtime,
    lhs_id: rusty_js_gc::ObjectId,
    rhs_id: rusty_js_gc::ObjectId,
    name_prop: &str,
    constraints_prop: &str,
    attributes_prop: &str,
) {
    static REPORTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !lejit_aria_gc_root_validity_contract_enabled()
        || REPORTED.swap(true, std::sync::atomic::Ordering::Relaxed)
    {
        return;
    }
    let specs = [
        (lhs_id, name_prop),
        (rhs_id, name_prop),
        (lhs_id, constraints_prop),
        (rhs_id, constraints_prop),
        (lhs_id, attributes_prop),
        (rhs_id, attributes_prop),
    ];
    let receivers_live = rt.heap.get(lhs_id).is_some() && rt.heap.get(rhs_id).is_some();
    let mut shape_cells = 0usize;
    let mut dictionary_cells = 0usize;
    let mut refused_cells = 0usize;
    let mut string_cells = 0usize;
    let mut object_cells = 0usize;
    let mut other_cells = 0usize;
    let mut first_refusal = "none";
    for (receiver_id, prop) in specs {
        match aria_gc_root_cell_class(rt, receiver_id, prop) {
            AriaGcRootCellClass::Shape(kind) => {
                shape_cells += 1;
                match kind {
                    "string" => string_cells += 1,
                    "object" => object_cells += 1,
                    _ => other_cells += 1,
                }
            }
            AriaGcRootCellClass::DictionaryData(kind) => {
                dictionary_cells += 1;
                match kind {
                    "string" => string_cells += 1,
                    "object" => object_cells += 1,
                    _ => other_cells += 1,
                }
            }
            AriaGcRootCellClass::Refused(reason) => {
                refused_cells += 1;
                if first_refusal == "none" {
                    first_refusal = reason;
                }
            }
        }
    }
    let cell_count = rusty_js_jit::deopt::ARIA_SHAPE_CELL_COUNT;
    let data_cells = shape_cells + dictionary_cells;
    let gc_root_validity_contract =
        receivers_live && data_cells == cell_count && refused_cells == 0;
    let generated_parent_predicate_mouth_gate = !gc_root_validity_contract;
    eprintln!(
        "[aria-gc-root-validity-contract] lhs={} rhs={} name_prop={} constraints_prop={} attributes_prop={} cell_count={} shape_cells={} dictionary_cells={} data_cells={} string_cells={} object_cells={} other_cells={} refused_cells={} receiver_roots=2 receivers_live={} moving_gc=false trace_shape_values=true trace_dictionary_values=true pointer_scope=no-allocation-no-mutation-generated-envelope gc_root_validity_contract={} generated_parent_predicate_mouth_gate={} first_refusal={} receiver=P-LEJIT-ARIA-GENERATED-PARENT-PREDICATE-GC-ROOT-VALIDITY-CONTRACT next_receiver=P-LEJIT-ARIA-GENERATED-PARENT-PREDICATE-GENERATED-TAG-PAYLOAD-CONSUMPTION",
        lhs_id.0,
        rhs_id.0,
        name_prop,
        constraints_prop,
        attributes_prop,
        cell_count,
        shape_cells,
        dictionary_cells,
        data_cells,
        string_cells,
        object_cells,
        other_cells,
        refused_cells,
        receivers_live,
        gc_root_validity_contract,
        generated_parent_predicate_mouth_gate,
        first_refusal
    );
}

fn aria_accessor_proxy_cell_class(
    rt: &Runtime,
    receiver_id: rusty_js_gc::ObjectId,
    prop: &str,
) -> AriaAccessorProxyCellClass {
    let Some(receiver) = rt.heap.get(receiver_id) else {
        return AriaAccessorProxyCellClass::Missing;
    };
    if matches!(receiver.internal_kind, crate::value::InternalKind::Proxy(_)) {
        return AriaAccessorProxyCellClass::Proxy;
    }
    if receiver.shape_ptr_and_slot_for(prop).is_some() {
        return AriaAccessorProxyCellClass::Data;
    }
    let Some(desc) = receiver
        .properties
        .iter()
        .find_map(|(key, desc)| match key {
            crate::value::PropertyKey::String(name) if name == prop => Some(desc),
            _ => None,
        })
    else {
        return AriaAccessorProxyCellClass::Missing;
    };
    if desc.getter.is_some() || desc.setter.is_some() {
        AriaAccessorProxyCellClass::Accessor
    } else {
        AriaAccessorProxyCellClass::Data
    }
}

pub(super) fn report_aria_accessor_proxy_refusal_contract_once(
    rt: &Runtime,
    lhs_id: rusty_js_gc::ObjectId,
    rhs_id: rusty_js_gc::ObjectId,
    name_prop: &str,
    constraints_prop: &str,
    attributes_prop: &str,
) {
    static REPORTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !lejit_aria_accessor_proxy_refusal_contract_enabled()
        || REPORTED.swap(true, std::sync::atomic::Ordering::Relaxed)
    {
        return;
    }
    let specs = [
        (lhs_id, name_prop),
        (rhs_id, name_prop),
        (lhs_id, constraints_prop),
        (rhs_id, constraints_prop),
        (lhs_id, attributes_prop),
        (rhs_id, attributes_prop),
    ];
    let mut data_cells = 0usize;
    let mut proxy_cells = 0usize;
    let mut accessor_cells = 0usize;
    let mut missing_cells = 0usize;
    let mut first_refusal = "none";
    for (receiver_id, prop) in specs {
        match aria_accessor_proxy_cell_class(rt, receiver_id, prop) {
            AriaAccessorProxyCellClass::Data => data_cells += 1,
            AriaAccessorProxyCellClass::Proxy => {
                proxy_cells += 1;
                if first_refusal == "none" {
                    first_refusal = "proxy";
                }
            }
            AriaAccessorProxyCellClass::Accessor => {
                accessor_cells += 1;
                if first_refusal == "none" {
                    first_refusal = "accessor";
                }
            }
            AriaAccessorProxyCellClass::Missing => {
                missing_cells += 1;
                if first_refusal == "none" {
                    first_refusal = "missing";
                }
            }
        }
    }
    let accessor_proxy_refusal_contract = data_cells == rusty_js_jit::deopt::ARIA_SHAPE_CELL_COUNT
        && proxy_cells == 0
        && accessor_cells == 0
        && missing_cells == 0;
    let generated_parent_predicate_mouth_gate =
        proxy_cells > 0 || accessor_cells > 0 || missing_cells > 0;
    eprintln!(
        "[aria-accessor-proxy-refusal-contract] lhs={} rhs={} name_prop={} constraints_prop={} attributes_prop={} cell_count={} data_cells={} proxy_cells={} accessor_cells={} missing_cells={} accessor_proxy_refusal_contract={} generated_parent_predicate_mouth_gate={} first_refusal={} receiver=P-LEJIT-ARIA-GENERATED-PARENT-PREDICATE-ACCESSOR-PROXY-REFUSAL-CONTRACT next_receiver=P-LEJIT-ARIA-GENERATED-PARENT-PREDICATE-GC-ROOT-VALIDITY-CONTRACT",
        lhs_id.0,
        rhs_id.0,
        name_prop,
        constraints_prop,
        attributes_prop,
        rusty_js_jit::deopt::ARIA_SHAPE_CELL_COUNT,
        data_cells,
        proxy_cells,
        accessor_cells,
        missing_cells,
        accessor_proxy_refusal_contract,
        generated_parent_predicate_mouth_gate,
        first_refusal
    );
}

pub(super) extern "C" fn runtime_aria_parent_predicate_fusion(
    constraints_callee_payload: i64,
    attributes_callee_payload: i64,
    arg0_receiver_payload: i64,
    arg1_receiver_payload: i64,
    name_prop_idx: i64,
    constraints_prop_idx: i64,
    attributes_prop_idx: i64,
) -> i64 {
    let timing_enabled = lejit_aria_parent_fusion_timing_enabled();
    let total_t0 = timing_enabled.then(std::time::Instant::now);
    let mut const_ns = 0u128;
    let mut shape_ns = 0u128;
    let mut name_ns = 0u128;
    let mut constraints_ns = 0u128;
    let mut attributes_ns = 0u128;
    let Some(rt) = current_runtime_for_jit_helper("runtime_aria_parent_predicate_fusion") else {
        record_synthetic_deopt(name_prop_idx as u32);
        record_lejit_aria_parent_fusion_timing(0, 0, 0, 0, 0, 0, "no-runtime");
        return -1;
    };
    let proto_ptr = rusty_js_jit::get_current_proto();
    if proto_ptr == 0 {
        record_synthetic_deopt(name_prop_idx as u32);
        record_lejit_aria_parent_fusion_timing(0, 0, 0, 0, 0, 0, "no-proto");
        return -1;
    }
    let proto: &rusty_js_bytecode::compiler::FunctionProto =
        unsafe { &*(proto_ptr as *const rusty_js_bytecode::compiler::FunctionProto) };
    let const_t0 = timing_enabled.then(std::time::Instant::now);
    let Some(rusty_js_bytecode::constants::Constant::String(name_prop)) =
        proto.constants.get(name_prop_idx as u16)
    else {
        record_synthetic_deopt(name_prop_idx as u32);
        record_lejit_aria_parent_fusion_timing(0, 0, 0, 0, 0, 0, "bad-name-const");
        return -1;
    };
    let Some(rusty_js_bytecode::constants::Constant::String(constraints_prop)) =
        proto.constants.get(constraints_prop_idx as u16)
    else {
        record_synthetic_deopt(constraints_prop_idx as u32);
        record_lejit_aria_parent_fusion_timing(0, 0, 0, 0, 0, 0, "bad-constraints-const");
        return -1;
    };
    let Some(rusty_js_bytecode::constants::Constant::String(attributes_prop)) =
        proto.constants.get(attributes_prop_idx as u16)
    else {
        record_synthetic_deopt(attributes_prop_idx as u32);
        record_lejit_aria_parent_fusion_timing(0, 0, 0, 0, 0, 0, "bad-attributes-const");
        return -1;
    };
    if name_prop != "name" || constraints_prop != "constraints" || attributes_prop != "attributes" {
        record_synthetic_deopt(name_prop_idx as u32);
        record_lejit_aria_parent_fusion_timing(0, 0, 0, 0, 0, 0, "const-mismatch");
        return -1;
    }
    if let Some(t0) = const_t0 {
        const_ns = t0.elapsed().as_nanos();
    }

    let constraints_callee_id = rusty_js_gc::ObjectId(constraints_callee_payload as u32);
    let attributes_callee_id = rusty_js_gc::ObjectId(attributes_callee_payload as u32);
    let shape_t0 = timing_enabled.then(std::time::Instant::now);
    let constraints_shape_ok = match &rt.obj(constraints_callee_id).internal_kind {
        InternalKind::Closure(closure) => {
            cached_predicate_child_string_array_compare_candidate(&closure.proto)
        }
        _ => false,
    };
    if !constraints_shape_ok {
        record_synthetic_deopt(constraints_prop_idx as u32);
        record_lejit_aria_parent_fusion_timing(
            const_ns,
            shape_t0.map(|t0| t0.elapsed().as_nanos()).unwrap_or(0),
            0,
            0,
            0,
            total_t0.map(|t0| t0.elapsed().as_nanos()).unwrap_or(0),
            "constraints-shape",
        );
        return -1;
    }
    let attributes_shape_ok = match &rt.obj(attributes_callee_id).internal_kind {
        InternalKind::Closure(closure) => {
            match cached_predicate_child_object_string_props_compare_candidate(&closure.proto) {
                Some(indices) => {
                    indices.len() == 2
                        && indices.iter().any(|idx| {
                            matches!(
                                closure.proto.constants.get(*idx),
                                Some(rusty_js_bytecode::constants::Constant::String(name))
                                    if name == "name"
                            )
                        })
                        && indices.iter().any(|idx| {
                            matches!(
                                closure.proto.constants.get(*idx),
                                Some(rusty_js_bytecode::constants::Constant::String(name))
                                    if name == "value"
                            )
                        })
                }
                None => false,
            }
        }
        _ => {
            record_synthetic_deopt(attributes_prop_idx as u32);
            record_lejit_aria_parent_fusion_timing(
                const_ns,
                shape_t0.map(|t0| t0.elapsed().as_nanos()).unwrap_or(0),
                0,
                0,
                0,
                total_t0.map(|t0| t0.elapsed().as_nanos()).unwrap_or(0),
                "attributes-not-closure",
            );
            return -1;
        }
    };
    if !attributes_shape_ok {
        record_synthetic_deopt(attributes_prop_idx as u32);
        record_lejit_aria_parent_fusion_timing(
            const_ns,
            shape_t0.map(|t0| t0.elapsed().as_nanos()).unwrap_or(0),
            0,
            0,
            0,
            total_t0.map(|t0| t0.elapsed().as_nanos()).unwrap_or(0),
            "attributes-shape",
        );
        return -1;
    }
    if let Some(t0) = shape_t0 {
        shape_ns = t0.elapsed().as_nanos();
    }
    let lhs_id = rusty_js_gc::ObjectId(arg0_receiver_payload as u32);
    let rhs_id = rusty_js_gc::ObjectId(arg1_receiver_payload as u32);
    report_aria_shape_value_cell_contract_once(
        rt,
        lhs_id,
        rhs_id,
        name_prop,
        constraints_prop,
        attributes_prop,
    );
    report_aria_dictionary_value_cell_contract_once(
        rt,
        lhs_id,
        rhs_id,
        name_prop,
        constraints_prop,
        attributes_prop,
    );
    report_aria_accessor_proxy_refusal_contract_once(
        rt,
        lhs_id,
        rhs_id,
        name_prop,
        constraints_prop,
        attributes_prop,
    );
    report_aria_gc_root_validity_contract_once(
        rt,
        lhs_id,
        rhs_id,
        name_prop,
        constraints_prop,
        attributes_prop,
    );
    report_aria_generated_tag_payload_consumption_contract_once(
        rt,
        lhs_id,
        rhs_id,
        name_prop,
        constraints_prop,
        attributes_prop,
    );
    let name_t0 = timing_enabled.then(std::time::Instant::now);
    let Some(lhs_name) = aria_parent_own_data_value(rt, lhs_id, name_prop) else {
        record_synthetic_deopt(name_prop_idx as u32);
        record_lejit_aria_parent_fusion_timing(
            const_ns,
            shape_ns,
            name_t0.map(|t0| t0.elapsed().as_nanos()).unwrap_or(0),
            0,
            0,
            total_t0.map(|t0| t0.elapsed().as_nanos()).unwrap_or(0),
            "lhs-name-deopt",
        );
        return -1;
    };
    let Some(rhs_name) = aria_parent_own_data_value(rt, rhs_id, name_prop) else {
        record_synthetic_deopt(name_prop_idx as u32);
        record_lejit_aria_parent_fusion_timing(
            const_ns,
            shape_ns,
            name_t0.map(|t0| t0.elapsed().as_nanos()).unwrap_or(0),
            0,
            0,
            total_t0.map(|t0| t0.elapsed().as_nanos()).unwrap_or(0),
            "rhs-name-deopt",
        );
        return -1;
    };
    if let Some(t0) = name_t0 {
        name_ns = t0.elapsed().as_nanos();
    }
    if !crate::abstract_ops::is_strictly_equal(&lhs_name, &rhs_name) {
        record_lejit_aria_parent_fusion_timing(
            const_ns,
            shape_ns,
            name_ns,
            0,
            0,
            total_t0.map(|t0| t0.elapsed().as_nanos()).unwrap_or(0),
            "name-false",
        );
        return 0;
    }
    let constraints_t0 = timing_enabled.then(std::time::Instant::now);
    let Some(lhs_constraints) = aria_parent_own_data_value(rt, lhs_id, constraints_prop) else {
        record_synthetic_deopt(constraints_prop_idx as u32);
        record_lejit_aria_parent_fusion_timing(
            const_ns,
            shape_ns,
            name_ns,
            constraints_t0
                .map(|t0| t0.elapsed().as_nanos())
                .unwrap_or(0),
            0,
            total_t0.map(|t0| t0.elapsed().as_nanos()).unwrap_or(0),
            "lhs-constraints-deopt",
        );
        return -1;
    };
    let Some(rhs_constraints) = aria_parent_own_data_value(rt, rhs_id, constraints_prop) else {
        record_synthetic_deopt(constraints_prop_idx as u32);
        record_lejit_aria_parent_fusion_timing(
            const_ns,
            shape_ns,
            name_ns,
            constraints_t0
                .map(|t0| t0.elapsed().as_nanos())
                .unwrap_or(0),
            0,
            total_t0.map(|t0| t0.elapsed().as_nanos()).unwrap_or(0),
            "rhs-constraints-deopt",
        );
        return -1;
    };
    let Some(constraints_ok) =
        dense_string_array_compare_fast_path(rt, &lhs_constraints, &rhs_constraints)
    else {
        record_synthetic_deopt(constraints_prop_idx as u32);
        record_lejit_aria_parent_fusion_timing(
            const_ns,
            shape_ns,
            name_ns,
            constraints_t0
                .map(|t0| t0.elapsed().as_nanos())
                .unwrap_or(0),
            0,
            total_t0.map(|t0| t0.elapsed().as_nanos()).unwrap_or(0),
            "constraints-deopt",
        );
        return -1;
    };
    if let Some(t0) = constraints_t0 {
        constraints_ns = t0.elapsed().as_nanos();
    }
    if !constraints_ok {
        record_lejit_aria_parent_fusion_timing(
            const_ns,
            shape_ns,
            name_ns,
            constraints_ns,
            0,
            total_t0.map(|t0| t0.elapsed().as_nanos()).unwrap_or(0),
            "constraints-false",
        );
        return 0;
    }
    let attributes_t0 = timing_enabled.then(std::time::Instant::now);
    let Some(lhs_attributes) = aria_parent_own_data_value(rt, lhs_id, attributes_prop) else {
        record_synthetic_deopt(attributes_prop_idx as u32);
        record_lejit_aria_parent_fusion_timing(
            const_ns,
            shape_ns,
            name_ns,
            constraints_ns,
            attributes_t0.map(|t0| t0.elapsed().as_nanos()).unwrap_or(0),
            total_t0.map(|t0| t0.elapsed().as_nanos()).unwrap_or(0),
            "lhs-attributes-deopt",
        );
        return -1;
    };
    let Some(rhs_attributes) = aria_parent_own_data_value(rt, rhs_id, attributes_prop) else {
        record_synthetic_deopt(attributes_prop_idx as u32);
        record_lejit_aria_parent_fusion_timing(
            const_ns,
            shape_ns,
            name_ns,
            constraints_ns,
            attributes_t0.map(|t0| t0.elapsed().as_nanos()).unwrap_or(0),
            total_t0.map(|t0| t0.elapsed().as_nanos()).unwrap_or(0),
            "rhs-attributes-deopt",
        );
        return -1;
    };
    let Some(attributes_ok) =
        object_name_value_string_compare_fast_path(rt, &lhs_attributes, &rhs_attributes)
    else {
        record_synthetic_deopt(attributes_prop_idx as u32);
        record_lejit_aria_parent_fusion_timing(
            const_ns,
            shape_ns,
            name_ns,
            constraints_ns,
            attributes_t0.map(|t0| t0.elapsed().as_nanos()).unwrap_or(0),
            total_t0.map(|t0| t0.elapsed().as_nanos()).unwrap_or(0),
            "attributes-deopt",
        );
        return -1;
    };
    if let Some(t0) = attributes_t0 {
        attributes_ns = t0.elapsed().as_nanos();
    }
    record_lejit_aria_parent_fusion_timing(
        const_ns,
        shape_ns,
        name_ns,
        constraints_ns,
        attributes_ns,
        total_t0.map(|t0| t0.elapsed().as_nanos()).unwrap_or(0),
        if attributes_ok {
            "true"
        } else {
            "attributes-false"
        },
    );
    i64::from(attributes_ok)
}

pub(super) fn try_aria_callsite_runtime_direct_continuation(
    rt: &mut Runtime,
    callee_id: rusty_js_gc::ObjectId,
    arg0_payload: i64,
    arg1_payload: i64,
) -> Option<i64> {
    let timing_enabled = lejit_aria_runtime_direct_continuation_timing_enabled();
    let total_t0 = timing_enabled.then(std::time::Instant::now);
    let proto_key = {
        let object = rt.obj(callee_id);
        let InternalKind::Closure(closure) = &object.internal_kind else {
            return None;
        };
        if closure.proto.display_name != "ariaRoleRelationConceptEquals"
            || closure.proto.params != 2
        {
            return None;
        }
        std::rc::Rc::as_ptr(&closure.proto) as usize
    };
    let lookup_t0 = timing_enabled.then(std::time::Instant::now);
    let (guards_ptr, direct_leafs_ptr, stable_proto_ptr, compiled_ptr) = rt
        .entry_stable_preload_cache
        .get(&proto_key)
        .and_then(|entry| entry.as_ref())
        .map(|entry| {
            (
                &entry.guards as *const Vec<EntryStablePreloadGuard>,
                &entry.direct_call_leaf_specs as *const Vec<rusty_js_jit::DirectCallLeafSpec>,
                &*entry.proto as *const rusty_js_bytecode::compiler::FunctionProto,
                &*entry.compiled as *const rusty_js_jit::CompiledFn,
            )
        })?;
    let lookup_ns = lookup_t0
        .map(|t0| t0.elapsed().as_nanos() as u64)
        .unwrap_or(0);
    let guards = unsafe { &*guards_ptr };
    let guard_t0 = timing_enabled.then(std::time::Instant::now);
    if !entry_stable_preload_guards_valid(rt, callee_id, guards) {
        return None;
    }
    let guard_ns = guard_t0
        .map(|t0| t0.elapsed().as_nanos() as u64)
        .unwrap_or(0);
    let contract_t0 = timing_enabled.then(std::time::Instant::now);
    let direct_leafs = unsafe { &*direct_leafs_ptr };
    let stable_proto = unsafe { &*stable_proto_ptr };
    let compiled = unsafe { &*compiled_ptr };
    let [contract] = compiled.aria_callsite_direct_entry_contracts.as_slice() else {
        return None;
    };
    let predicate_slots: Vec<u16> = direct_leafs
        .iter()
        .filter_map(|spec| {
            matches!(spec.leaf, rusty_js_jit::DirectCallLeaf::PredicateObjObj)
                .then_some(spec.callee_slot)
        })
        .collect();
    if predicate_slots.len() != 2
        || !predicate_slots.contains(&contract.constraints_callee_slot)
        || !predicate_slots.contains(&contract.attributes_callee_slot)
    {
        return None;
    }
    let contract_ns = contract_t0
        .map(|t0| t0.elapsed().as_nanos() as u64)
        .unwrap_or(0);
    let payload_t0 = timing_enabled.then(std::time::Instant::now);
    let guard_payload = |slot: u16| -> Option<i64> {
        guards.iter().find_map(|guard| match *guard {
            EntryStablePreloadGuard::Callee {
                local_slot,
                callee_id,
                ..
            } if local_slot == slot => Some(i64::from(callee_id.0)),
            _ => None,
        })
    };
    let constraints_payload = guard_payload(contract.constraints_callee_slot)?;
    let attributes_payload = guard_payload(contract.attributes_callee_slot)?;
    let payload_ns = payload_t0
        .map(|t0| t0.elapsed().as_nanos() as u64)
        .unwrap_or(0);

    let prior_proto = rusty_js_jit::get_current_proto();
    rusty_js_jit::set_current_proto(stable_proto as *const _ as usize);
    let runtime_t0 = timing_enabled.then(std::time::Instant::now);
    report_aria_admission_time_cell_publication_contract_once(
        rt,
        rusty_js_gc::ObjectId(arg0_payload as u32),
        rusty_js_gc::ObjectId(arg1_payload as u32),
        stable_proto,
        contract,
        "runtime-direct-continuation",
    );
    let raw = runtime_aria_parent_predicate_fusion(
        constraints_payload,
        attributes_payload,
        arg0_payload,
        arg1_payload,
        i64::from(contract.name_prop_idx),
        i64::from(contract.constraints_prop_idx),
        i64::from(contract.attributes_prop_idx),
    );
    let runtime_ns = runtime_t0
        .map(|t0| t0.elapsed().as_nanos() as u64)
        .unwrap_or(0);
    rusty_js_jit::set_current_proto(prior_proto);
    if raw == -1 {
        return None;
    }
    let trace_enabled = lejit_aria_callsite_direct_entry_trace_enabled();
    let fired = if trace_enabled || timing_enabled {
        ARIA_CALLSITE_RUNTIME_DIRECT_CONTINUATION_FIRED
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            + 1
    } else {
        0
    };
    if timing_enabled {
        let total_ns = total_t0
            .map(|t0| t0.elapsed().as_nanos() as u64)
            .unwrap_or(0);
        ARIA_CALLSITE_RUNTIME_DIRECT_CONTINUATION_TIMING_TOTAL_NS
            .fetch_add(total_ns, std::sync::atomic::Ordering::Relaxed);
        ARIA_CALLSITE_RUNTIME_DIRECT_CONTINUATION_TIMING_LOOKUP_NS
            .fetch_add(lookup_ns, std::sync::atomic::Ordering::Relaxed);
        ARIA_CALLSITE_RUNTIME_DIRECT_CONTINUATION_TIMING_GUARD_NS
            .fetch_add(guard_ns, std::sync::atomic::Ordering::Relaxed);
        ARIA_CALLSITE_RUNTIME_DIRECT_CONTINUATION_TIMING_CONTRACT_NS
            .fetch_add(contract_ns, std::sync::atomic::Ordering::Relaxed);
        ARIA_CALLSITE_RUNTIME_DIRECT_CONTINUATION_TIMING_PAYLOAD_NS
            .fetch_add(payload_ns, std::sync::atomic::Ordering::Relaxed);
        ARIA_CALLSITE_RUNTIME_DIRECT_CONTINUATION_TIMING_RUNTIME_NS
            .fetch_add(runtime_ns, std::sync::atomic::Ordering::Relaxed);
    }
    if trace_enabled {
        if fired <= 32 || fired.is_power_of_two() {
            eprintln!(
                "[entry-jit-trace] aria-callsite-runtime-direct-continuation fired={fired} result={} contract={contract:?} receiver=P-LEJIT-ARIA-CALLER-LOOP-GENERATED-ENTRY-CONTRACT-CONSUMPTION",
                raw != 0
            );
        }
        let cadence = lejit_aria_callsite_direct_entry_summary_every();
        if cadence > 0 && fired % cadence == 0 {
            eprintln!(
                "[entry-jit-trace] aria-callsite-runtime-direct-continuation-summary fired={fired} result={} receiver=P-LEJIT-ARIA-CALLER-LOOP-GENERATED-ENTRY-CONTRACT-CONSUMPTION",
                raw != 0
            );
        }
    }
    if timing_enabled && (fired <= 32 || fired.is_power_of_two()) {
        let total_sum = ARIA_CALLSITE_RUNTIME_DIRECT_CONTINUATION_TIMING_TOTAL_NS
            .load(std::sync::atomic::Ordering::Relaxed);
        let lookup_sum = ARIA_CALLSITE_RUNTIME_DIRECT_CONTINUATION_TIMING_LOOKUP_NS
            .load(std::sync::atomic::Ordering::Relaxed);
        let guard_sum = ARIA_CALLSITE_RUNTIME_DIRECT_CONTINUATION_TIMING_GUARD_NS
            .load(std::sync::atomic::Ordering::Relaxed);
        let contract_sum = ARIA_CALLSITE_RUNTIME_DIRECT_CONTINUATION_TIMING_CONTRACT_NS
            .load(std::sync::atomic::Ordering::Relaxed);
        let payload_sum = ARIA_CALLSITE_RUNTIME_DIRECT_CONTINUATION_TIMING_PAYLOAD_NS
            .load(std::sync::atomic::Ordering::Relaxed);
        let runtime_sum = ARIA_CALLSITE_RUNTIME_DIRECT_CONTINUATION_TIMING_RUNTIME_NS
            .load(std::sync::atomic::Ordering::Relaxed);
        eprintln!(
            "[aria-runtime-direct-continuation-timing] fired={fired} avg_total_ns={} avg_lookup_ns={} avg_guard_ns={} avg_contract_ns={} avg_payload_ns={} avg_runtime_ns={} receiver=P-LEJIT-ARIA-GENERATED-CALLSITE-INLINE-FUSION-OR-LOOP-BODY-PHASE-SPLIT",
            total_sum / fired,
            lookup_sum / fired,
            guard_sum / fired,
            contract_sum / fired,
            payload_sum / fired,
            runtime_sum / fired
        );
    }
    Some(raw)
}

pub(super) fn try_aria_callsite_direct_entry_execute_probe(
    rt: &mut Runtime,
    display_name: &str,
    stable_proto: &rusty_js_bytecode::compiler::FunctionProto,
    compiled: &rusty_js_jit::CompiledFn,
    guards: &[EntryStablePreloadGuard],
    direct_call_leaf_specs: &[rusty_js_jit::DirectCallLeafSpec],
    args: &[Value],
) -> Option<Value> {
    if !lejit_aria_callsite_direct_entry_execute_probe_enabled()
        || display_name != "ariaRoleRelationConceptEquals"
        || stable_proto.params != 2
        || args.len() != 2
    {
        return None;
    }
    let timing_enabled = lejit_aria_callsite_direct_entry_execute_timing_enabled();
    let total_t0 = timing_enabled.then(std::time::Instant::now);
    let precheck_t0 = timing_enabled.then(std::time::Instant::now);
    let [contract] = compiled.aria_callsite_direct_entry_contracts.as_slice() else {
        if lejit_aria_callsite_direct_entry_trace_enabled() {
            eprintln!(
                "[entry-jit-trace] aria-callsite-direct-entry-execute rejected reason=contract-count count={}",
                compiled.aria_callsite_direct_entry_contracts.len()
            );
        }
        return None;
    };
    let predicate_slots: Vec<u16> = direct_call_leaf_specs
        .iter()
        .filter_map(|spec| {
            matches!(spec.leaf, rusty_js_jit::DirectCallLeaf::PredicateObjObj)
                .then_some(spec.callee_slot)
        })
        .collect();
    if predicate_slots.len() != 2
        || !predicate_slots.contains(&contract.constraints_callee_slot)
        || !predicate_slots.contains(&contract.attributes_callee_slot)
    {
        if lejit_aria_callsite_direct_entry_trace_enabled() {
            eprintln!(
                "[entry-jit-trace] aria-callsite-direct-entry-execute rejected reason=leaf-contract-mismatch predicate_slots={predicate_slots:?} contract={contract:?}"
            );
        }
        return None;
    }
    let guard_payload = |slot: u16| -> Option<i64> {
        guards.iter().find_map(|guard| match *guard {
            EntryStablePreloadGuard::Callee {
                local_slot,
                callee_id,
                ..
            } if local_slot == slot => Some(i64::from(callee_id.0)),
            _ => None,
        })
    };
    let constraints_payload = guard_payload(contract.constraints_callee_slot)?;
    let attributes_payload = guard_payload(contract.attributes_callee_slot)?;
    let (Value::Object(lhs_id), Value::Object(rhs_id)) = (&args[0], &args[1]) else {
        if lejit_aria_callsite_direct_entry_trace_enabled() {
            eprintln!(
                "[entry-jit-trace] aria-callsite-direct-entry-execute rejected reason=non-object-args arg0={} arg1={}",
                rt.type_of_value(&args[0]),
                rt.type_of_value(&args[1])
            );
        }
        return None;
    };
    let precheck_ns = precheck_t0.map(|t0| t0.elapsed().as_nanos() as u64);
    let rt_ptr_usize = rt as *mut Runtime as usize;
    let proto_ptr_usize = stable_proto as *const _ as usize;
    let runtime_t0 = timing_enabled.then(std::time::Instant::now);
    rusty_js_jit::set_current_runtime(rt_ptr_usize);
    rusty_js_jit::set_current_proto(proto_ptr_usize);
    report_aria_admission_time_cell_publication_contract_once(
        rt,
        *lhs_id,
        *rhs_id,
        stable_proto,
        contract,
        "callsite-direct-entry-execute-probe",
    );
    let raw = runtime_aria_parent_predicate_fusion(
        constraints_payload,
        attributes_payload,
        i64::from(lhs_id.0),
        i64::from(rhs_id.0),
        i64::from(contract.name_prop_idx),
        i64::from(contract.constraints_prop_idx),
        i64::from(contract.attributes_prop_idx),
    );
    rusty_js_jit::clear_current_runtime();
    rusty_js_jit::clear_current_proto();
    let runtime_ns = runtime_t0.map(|t0| t0.elapsed().as_nanos() as u64);
    if raw == -1 {
        if lejit_aria_callsite_direct_entry_trace_enabled() {
            eprintln!(
                "[entry-jit-trace] aria-callsite-direct-entry-execute fallback reason=helper-deopt contract={contract:?}"
            );
        }
        return None;
    }
    let result = Value::Boolean(raw != 0);
    if lejit_aria_callsite_direct_entry_trace_enabled() {
        let fired = ARIA_CALLSITE_DIRECT_ENTRY_EXECUTE_FIRED
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            + 1;
        if timing_enabled {
            let total_ns = total_t0
                .map(|t0| t0.elapsed().as_nanos() as u64)
                .unwrap_or(0);
            let precheck_ns = precheck_ns.unwrap_or(0);
            let runtime_ns = runtime_ns.unwrap_or(0);
            ARIA_CALLSITE_DIRECT_ENTRY_EXECUTE_TOTAL_NS
                .fetch_add(total_ns, std::sync::atomic::Ordering::Relaxed);
            ARIA_CALLSITE_DIRECT_ENTRY_EXECUTE_PRECHECK_NS
                .fetch_add(precheck_ns, std::sync::atomic::Ordering::Relaxed);
            ARIA_CALLSITE_DIRECT_ENTRY_EXECUTE_RUNTIME_NS
                .fetch_add(runtime_ns, std::sync::atomic::Ordering::Relaxed);
        }
        let cadence = lejit_aria_callsite_direct_entry_summary_every();
        if fired <= 32 || fired.is_power_of_two() {
            eprintln!(
                "[entry-jit-trace] aria-callsite-direct-entry-execute fired count={fired} result={} contract={contract:?}",
                raw != 0
            );
        }
        if cadence > 0 && fired % cadence == 0 {
            eprintln!(
                "[entry-jit-trace] aria-callsite-direct-entry-execute-summary fired={fired} result={} receiver=P-LEJIT-ARIA-CALLER-LOOP-CALLSITE-DIRECT-ENTRY-CONSUMPTION",
                raw != 0
            );
            if timing_enabled {
                let total_sum = ARIA_CALLSITE_DIRECT_ENTRY_EXECUTE_TOTAL_NS
                    .load(std::sync::atomic::Ordering::Relaxed);
                let precheck_sum = ARIA_CALLSITE_DIRECT_ENTRY_EXECUTE_PRECHECK_NS
                    .load(std::sync::atomic::Ordering::Relaxed);
                let runtime_sum = ARIA_CALLSITE_DIRECT_ENTRY_EXECUTE_RUNTIME_NS
                    .load(std::sync::atomic::Ordering::Relaxed);
                eprintln!(
                    "[entry-jit-trace] aria-callsite-direct-entry-execute-timing fired={fired} avg_total_ns={} avg_precheck_ns={} avg_runtime_ns={} receiver=P-LEJIT-ARIA-LOW-OVERHEAD-DIRECT-CONTINUATION-STOREBACK-BOUNDARY",
                    total_sum / fired,
                    precheck_sum / fired,
                    runtime_sum / fired
                );
            }
        }
    }
    Some(result)
}
