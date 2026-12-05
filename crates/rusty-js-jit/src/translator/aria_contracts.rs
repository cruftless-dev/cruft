use rusty_js_bytecode::constants::{Constant, ConstantsPool};

use super::direct_call_facts::AriaCallsiteDirectEntryContract;
use super::policy::{
    aria_entry_table_consumption_contract_enabled,
    aria_generated_child_predicate_comparison_contract_enabled,
    aria_generated_constraints_dense_string_array_comparison_enabled,
    aria_generated_constraints_element_string_comparison_enabled,
    aria_generated_constraints_element_string_content_comparison_enabled,
    aria_generated_constraints_element_string_payload_comparison_enabled,
    aria_generated_constraints_element_value_dereference_enabled,
    aria_generated_entry_table_load_opcode_enabled,
    aria_generated_entry_table_prebody_publication_contract_enabled,
    aria_generated_predicate_body_consumption_enabled,
    aria_generated_tag_payload_dereference_enabled, aria_heap_property_load_contract_enabled,
    aria_inline_consumption_classifier_enabled, aria_inline_emitter_feasibility_enabled,
};
use super::ParsedOp;

pub(super) fn aria_callsite_direct_entry_contracts(
    parsed: &[(usize, ParsedOp)],
) -> Vec<AriaCallsiteDirectEntryContract> {
    parsed
        .iter()
        .filter_map(|(_, op)| match op {
            ParsedOp::AriaParentPredicateFusion {
                constraints_callee_slot,
                attributes_callee_slot,
                lhs_slot,
                rhs_slot,
                name_prop_idx,
                constraints_prop_idx,
                attributes_prop_idx,
            } => Some(AriaCallsiteDirectEntryContract {
                constraints_callee_slot: *constraints_callee_slot,
                attributes_callee_slot: *attributes_callee_slot,
                lhs_slot: *lhs_slot,
                rhs_slot: *rhs_slot,
                name_prop_idx: *name_prop_idx,
                constraints_prop_idx: *constraints_prop_idx,
                attributes_prop_idx: *attributes_prop_idx,
            }),
            _ => None,
        })
        .collect()
}

fn constant_string<'a>(constants: &'a ConstantsPool, idx: u16) -> Option<&'a str> {
    match constants.get(idx) {
        Some(Constant::String(s)) => Some(s.as_str()),
        _ => None,
    }
}

pub(super) fn report_aria_inline_consumption_classifier(
    parsed: &[(usize, ParsedOp)],
    constants: &ConstantsPool,
) {
    if !aria_inline_consumption_classifier_enabled() {
        return;
    }
    for (pc, op) in parsed {
        let ParsedOp::AriaParentPredicateFusion {
            constraints_callee_slot,
            attributes_callee_slot,
            lhs_slot,
            rhs_slot,
            name_prop_idx,
            constraints_prop_idx,
            attributes_prop_idx,
        } = op
        else {
            continue;
        };
        let name_prop = constant_string(constants, *name_prop_idx).unwrap_or("<non-string>");
        let constraints_prop =
            constant_string(constants, *constraints_prop_idx).unwrap_or("<non-string>");
        let attributes_prop =
            constant_string(constants, *attributes_prop_idx).unwrap_or("<non-string>");
        let expected_props = name_prop == "name"
            && constraints_prop == "constraints"
            && attributes_prop == "attributes";
        let stable_slots_distinct = constraints_callee_slot != attributes_callee_slot;
        let receiver_slots_distinct = lhs_slot != rhs_slot;
        let inline_fact_ready = expected_props && stable_slots_distinct && receiver_slots_distinct;
        let first_missing = if !expected_props {
            "expected-property-triple"
        } else if !stable_slots_distinct {
            "distinct-stable-callee-slots"
        } else if !receiver_slots_distinct {
            "distinct-receiver-slots"
        } else {
            "inline-emitter-consumes-fact"
        };
        eprintln!(
            "[aria-inline-consumption-classifier] pc={} lhs_slot={} rhs_slot={} constraints_callee_slot={} attributes_callee_slot={} name_prop={} constraints_prop={} attributes_prop={} expected_props={} stable_slots_distinct={} receiver_slots_distinct={} inline_fact_ready={} current_lowering=runtime-helper-callout first_missing={} receiver=P-LEJIT-ARIA-GENERATED-PARENT-PREDICATE-INLINE-CONSUMPTION",
            pc,
            lhs_slot,
            rhs_slot,
            constraints_callee_slot,
            attributes_callee_slot,
            name_prop,
            constraints_prop,
            attributes_prop,
            expected_props,
            stable_slots_distinct,
            receiver_slots_distinct,
            inline_fact_ready,
            first_missing
        );
    }
}

pub(super) fn report_aria_inline_emitter_feasibility(
    parsed: &[(usize, ParsedOp)],
    constants: &ConstantsPool,
) {
    if !aria_inline_emitter_feasibility_enabled() {
        return;
    }
    for (pc, op) in parsed {
        let ParsedOp::AriaParentPredicateFusion {
            constraints_callee_slot,
            attributes_callee_slot,
            lhs_slot,
            rhs_slot,
            name_prop_idx,
            constraints_prop_idx,
            attributes_prop_idx,
        } = op
        else {
            continue;
        };
        let name_prop = constant_string(constants, *name_prop_idx).unwrap_or("<non-string>");
        let constraints_prop =
            constant_string(constants, *constraints_prop_idx).unwrap_or("<non-string>");
        let attributes_prop =
            constant_string(constants, *attributes_prop_idx).unwrap_or("<non-string>");
        let expected_props = name_prop == "name"
            && constraints_prop == "constraints"
            && attributes_prop == "attributes";
        let stable_slots_distinct = constraints_callee_slot != attributes_callee_slot;
        let receiver_slots_distinct = lhs_slot != rhs_slot;
        let inline_fact_ready = expected_props && stable_slots_distinct && receiver_slots_distinct;

        let numeric_inline_ic_available = true;
        let string_object_property_load_contract = false;
        let generated_predicate_deopt_contract = false;
        let can_emit_inline_parent_predicate = inline_fact_ready
            && string_object_property_load_contract
            && generated_predicate_deopt_contract;
        let first_missing = if !inline_fact_ready {
            "inline-consumption-fact"
        } else if !string_object_property_load_contract {
            "string-object-property-load-contract"
        } else if !generated_predicate_deopt_contract {
            "generated-predicate-deopt-contract"
        } else {
            "none"
        };
        eprintln!(
            "[aria-inline-emitter-feasibility] pc={} lhs_slot={} rhs_slot={} constraints_callee_slot={} attributes_callee_slot={} expected_props={} stable_slots_distinct={} receiver_slots_distinct={} inline_fact_ready={} numeric_inline_ic_available={} string_object_property_load_contract={} generated_predicate_deopt_contract={} current_lowering=runtime-helper-callout can_emit_inline_parent_predicate={} first_missing={} receiver=P-LEJIT-ARIA-GENERATED-PARENT-PREDICATE-INLINE-EMITTER next_receiver=P-LEJIT-ARIA-GENERATED-PARENT-PREDICATE-HEAP-PROPERTY-LOAD-CONTRACT",
            pc,
            lhs_slot,
            rhs_slot,
            constraints_callee_slot,
            attributes_callee_slot,
            expected_props,
            stable_slots_distinct,
            receiver_slots_distinct,
            inline_fact_ready,
            numeric_inline_ic_available,
            string_object_property_load_contract,
            generated_predicate_deopt_contract,
            can_emit_inline_parent_predicate,
            first_missing
        );
    }
}

pub(super) fn report_aria_heap_property_load_contract(
    parsed: &[(usize, ParsedOp)],
    constants: &ConstantsPool,
) {
    if !aria_heap_property_load_contract_enabled() {
        return;
    }
    let layout = crate::deopt::inline_ic_layout();
    let mixed_value_layout_ready = layout.verified
        && layout.value_payload_off == layout.value_number_payload_off
        && layout.value_tag_number == 3
        && layout.value_tag_string == 4
        && layout.value_tag_object == 7;
    for (pc, op) in parsed {
        let ParsedOp::AriaParentPredicateFusion {
            constraints_callee_slot,
            attributes_callee_slot,
            lhs_slot,
            rhs_slot,
            name_prop_idx,
            constraints_prop_idx,
            attributes_prop_idx,
        } = op
        else {
            continue;
        };
        let name_prop = constant_string(constants, *name_prop_idx).unwrap_or("<non-string>");
        let constraints_prop =
            constant_string(constants, *constraints_prop_idx).unwrap_or("<non-string>");
        let attributes_prop =
            constant_string(constants, *attributes_prop_idx).unwrap_or("<non-string>");
        let expected_props = name_prop == "name"
            && constraints_prop == "constraints"
            && attributes_prop == "attributes";
        let inline_fact_ready = expected_props
            && constraints_callee_slot != attributes_callee_slot
            && lhs_slot != rhs_slot;

        let shape_value_cell_contract = false;
        let dictionary_value_cell_contract = false;
        let accessor_proxy_refusal_contract = false;
        let gc_root_validity_contract = false;
        let generated_load_contract_ready = inline_fact_ready
            && mixed_value_layout_ready
            && shape_value_cell_contract
            && dictionary_value_cell_contract
            && accessor_proxy_refusal_contract
            && gc_root_validity_contract;
        let first_missing = if !inline_fact_ready {
            "inline-consumption-fact"
        } else if !mixed_value_layout_ready {
            "mixed-value-layout-contract"
        } else if !shape_value_cell_contract {
            "shape-value-cell-contract"
        } else if !dictionary_value_cell_contract {
            "dictionary-value-cell-contract"
        } else if !accessor_proxy_refusal_contract {
            "accessor-proxy-refusal-contract"
        } else if !gc_root_validity_contract {
            "gc-root-validity-contract"
        } else {
            "none"
        };
        eprintln!(
            "[aria-heap-property-load-contract] pc={} lhs_slot={} rhs_slot={} constraints_callee_slot={} attributes_callee_slot={} expected_props={} inline_fact_ready={} layout_verified={} value_payload_off={} value_number_payload_off={} value_tag_number={} value_tag_string={} value_tag_object={} mixed_value_layout_ready={} shape_value_cell_contract={} dictionary_value_cell_contract={} accessor_proxy_refusal_contract={} gc_root_validity_contract={} generated_load_contract_ready={} first_missing={} receiver=P-LEJIT-ARIA-GENERATED-PARENT-PREDICATE-HEAP-PROPERTY-LOAD-CONTRACT next_receiver=P-LEJIT-ARIA-GENERATED-PARENT-PREDICATE-SHAPE-VALUE-CELL-CONTRACT",
            pc,
            lhs_slot,
            rhs_slot,
            constraints_callee_slot,
            attributes_callee_slot,
            expected_props,
            inline_fact_ready,
            layout.verified,
            layout.value_payload_off,
            layout.value_number_payload_off,
            layout.value_tag_number,
            layout.value_tag_string,
            layout.value_tag_object,
            mixed_value_layout_ready,
            shape_value_cell_contract,
            dictionary_value_cell_contract,
            accessor_proxy_refusal_contract,
            gc_root_validity_contract,
            generated_load_contract_ready,
            first_missing
        );
    }
}

pub(super) fn report_aria_entry_table_consumption_contract(
    parsed: &[(usize, ParsedOp)],
    constants: &ConstantsPool,
) {
    if !aria_entry_table_consumption_contract_enabled() {
        return;
    }
    for (pc, op) in parsed {
        let ParsedOp::AriaParentPredicateFusion {
            constraints_callee_slot,
            attributes_callee_slot,
            lhs_slot,
            rhs_slot,
            name_prop_idx,
            constraints_prop_idx,
            attributes_prop_idx,
        } = op
        else {
            continue;
        };
        let name_prop = constant_string(constants, *name_prop_idx).unwrap_or("<non-string>");
        let constraints_prop =
            constant_string(constants, *constraints_prop_idx).unwrap_or("<non-string>");
        let attributes_prop =
            constant_string(constants, *attributes_prop_idx).unwrap_or("<non-string>");
        let expected_props = name_prop == "name"
            && constraints_prop == "constraints"
            && attributes_prop == "attributes";
        let inline_fact_ready = expected_props
            && constraints_callee_slot != attributes_callee_slot
            && lhs_slot != rhs_slot;
        let entry_table_base_addr = crate::deopt::aria_shape_value_cell_base_addr();
        let entry_table_base_available = entry_table_base_addr != 0;

        let generated_entry_table_load_opcode_enabled =
            aria_generated_entry_table_load_opcode_enabled();
        let generated_entry_table_load_ops =
            if generated_entry_table_load_opcode_enabled && entry_table_base_available {
                crate::deopt::ARIA_SHAPE_CELL_COUNT
            } else {
                0
            };
        let generated_entry_table_zero_guard_ops = generated_entry_table_load_ops;
        let generated_tag_payload_dereference_enabled =
            aria_generated_tag_payload_dereference_enabled();
        let generated_predicate_body_consumption_enabled =
            aria_generated_predicate_body_consumption_enabled();
        let generated_child_predicate_comparison_contract_enabled =
            aria_generated_child_predicate_comparison_contract_enabled();
        let generated_constraints_dense_string_array_comparison_enabled =
            aria_generated_constraints_dense_string_array_comparison_enabled();
        let generated_constraints_element_string_comparison_enabled =
            aria_generated_constraints_element_string_comparison_enabled();
        let generated_constraints_element_value_dereference_enabled =
            aria_generated_constraints_element_value_dereference_enabled();
        let generated_constraints_element_string_payload_comparison_enabled =
            aria_generated_constraints_element_string_payload_comparison_enabled();
        let generated_constraints_element_string_content_comparison_enabled =
            aria_generated_constraints_element_string_content_comparison_enabled();
        let generated_entry_table_prebody_publication_contract =
            aria_generated_entry_table_prebody_publication_contract_enabled();
        let generated_entry_table_load_opcode_contract = inline_fact_ready
            && entry_table_base_available
            && generated_entry_table_load_ops == crate::deopt::ARIA_SHAPE_CELL_COUNT
            && generated_entry_table_zero_guard_ops == crate::deopt::ARIA_SHAPE_CELL_COUNT;
        let generated_entry_table_tag_load_ops = if generated_entry_table_load_opcode_contract
            && generated_entry_table_prebody_publication_contract
            && generated_tag_payload_dereference_enabled
        {
            crate::deopt::ARIA_SHAPE_CELL_COUNT
        } else {
            0
        };
        let generated_entry_table_payload_load_ops = generated_entry_table_tag_load_ops;
        let generated_predicate_body_tag_guard_ops = if generated_entry_table_tag_load_ops
            == crate::deopt::ARIA_SHAPE_CELL_COUNT
            && generated_predicate_body_consumption_enabled
        {
            crate::deopt::ARIA_SHAPE_CELL_COUNT
        } else {
            0
        };
        let generated_predicate_body_name_eq_ops =
            if generated_predicate_body_tag_guard_ops == crate::deopt::ARIA_SHAPE_CELL_COUNT {
                1
            } else {
                0
            };
        let generated_predicate_body_candidate_ops =
            generated_predicate_body_tag_guard_ops + generated_predicate_body_name_eq_ops;
        let runtime_helper_callout_ops = 1usize;
        let generated_predicate_body_scalar_prefix_contract =
            generated_predicate_body_candidate_ops == crate::deopt::ARIA_SHAPE_CELL_COUNT + 1;
        let generated_constraints_dense_metadata_ops =
            if generated_constraints_dense_string_array_comparison_enabled
                && generated_predicate_body_scalar_prefix_contract
                && crate::deopt::inline_ic_layout().array_verified
            {
                5
            } else {
                0
            };
        let generated_constraints_dense_string_array_compare_ops =
            usize::from(generated_constraints_dense_metadata_ops == 5);
        let generated_constraints_dense_elements_storage_load_ops =
            if generated_constraints_element_string_comparison_enabled
                && generated_constraints_dense_metadata_ops == 5
            {
                2
            } else {
                0
            };
        let generated_constraints_dense_elements_storage_guard_ops =
            generated_constraints_dense_elements_storage_load_ops;
        let generated_constraints_element_value_tag_load_ops =
            if generated_constraints_element_value_dereference_enabled
                && generated_constraints_dense_elements_storage_load_ops == 2
            {
                2
            } else {
                0
            };
        let generated_constraints_element_value_payload_load_ops =
            generated_constraints_element_value_tag_load_ops;
        let generated_constraints_element_value_tag_guard_ops =
            generated_constraints_element_value_tag_load_ops;
        let generated_constraints_element_value_dereference_ops =
            generated_constraints_element_value_tag_load_ops
                + generated_constraints_element_value_payload_load_ops;
        let generated_constraints_element_string_payload_compare_ops =
            if generated_constraints_element_string_payload_comparison_enabled
                && generated_constraints_element_value_dereference_ops == 4
            {
                1
            } else {
                0
            };
        let generated_constraints_element_string_compare_ops =
            generated_constraints_element_string_payload_compare_ops;
        let generated_constraints_element_string_content_helper_call_ops =
            if generated_constraints_element_string_content_comparison_enabled
                && generated_constraints_element_string_payload_compare_ops == 1
            {
                1
            } else {
                0
            };
        let generated_attributes_name_value_object_compare_ops = 0usize;
        let generated_child_predicate_compare_ops =
            generated_constraints_dense_string_array_compare_ops
                + generated_attributes_name_value_object_compare_ops;
        let generated_child_predicate_comparison_split_contract =
            generated_child_predicate_comparison_contract_enabled
                && generated_predicate_body_scalar_prefix_contract
                && generated_constraints_dense_string_array_compare_ops == 0
                && generated_attributes_name_value_object_compare_ops == 0;
        let generated_constraints_dense_string_array_metadata_contract =
            generated_constraints_dense_string_array_comparison_enabled
                && generated_constraints_dense_metadata_ops == 5;
        let generated_constraints_element_string_storage_contract =
            generated_constraints_element_string_comparison_enabled
                && generated_constraints_dense_elements_storage_load_ops == 2
                && generated_constraints_dense_elements_storage_guard_ops == 2;
        let generated_constraints_element_value_dereference_contract =
            generated_constraints_element_value_dereference_enabled
                && generated_constraints_element_value_tag_load_ops == 2
                && generated_constraints_element_value_payload_load_ops == 2
                && generated_constraints_element_value_tag_guard_ops == 2;
        let generated_constraints_element_string_payload_comparison_contract =
            generated_constraints_element_string_payload_comparison_enabled
                && generated_constraints_element_string_payload_compare_ops == 1;
        let generated_constraints_element_string_content_comparison_contract =
            generated_constraints_element_string_content_comparison_enabled
                && generated_constraints_element_string_content_helper_call_ops == 1;
        let generated_predicate_body_consumption_contract =
            generated_predicate_body_scalar_prefix_contract
                && generated_child_predicate_compare_ops == 2;
        let generated_entry_table_consumption_contract = inline_fact_ready
            && entry_table_base_available
            && generated_entry_table_load_opcode_contract
            && generated_entry_table_tag_load_ops == crate::deopt::ARIA_SHAPE_CELL_COUNT
            && generated_entry_table_payload_load_ops == crate::deopt::ARIA_SHAPE_CELL_COUNT
            && generated_predicate_body_scalar_prefix_contract
            && generated_child_predicate_compare_ops == 2
            && runtime_helper_callout_ops == 0;
        let generated_parent_predicate_mouth_gate = !generated_entry_table_consumption_contract;
        let first_refusal = if !inline_fact_ready {
            "inline-consumption-fact"
        } else if !entry_table_base_available {
            "entry-table-base"
        } else if !generated_entry_table_load_opcode_contract {
            "generated-entry-table-load-opcode"
        } else if generated_entry_table_tag_load_ops != crate::deopt::ARIA_SHAPE_CELL_COUNT
            || generated_entry_table_payload_load_ops != crate::deopt::ARIA_SHAPE_CELL_COUNT
        {
            "generated-tag-payload-dereference"
        } else if !generated_predicate_body_scalar_prefix_contract {
            "generated-predicate-body-consumption"
        } else if generated_constraints_dense_string_array_comparison_enabled
            && !crate::deopt::inline_ic_layout().array_verified
        {
            "generated-constraints-dense-array-layout-contract"
        } else if generated_constraints_dense_string_array_comparison_enabled
            && generated_constraints_dense_metadata_ops != 5
        {
            "generated-constraints-dense-array-metadata"
        } else if generated_constraints_dense_string_array_comparison_enabled
            && generated_constraints_element_string_compare_ops == 0
            && !generated_constraints_element_string_comparison_enabled
        {
            "generated-constraints-element-string-comparison"
        } else if generated_constraints_element_string_comparison_enabled
            && generated_constraints_dense_elements_storage_load_ops != 2
        {
            "generated-constraints-dense-elements-storage-pointer"
        } else if generated_constraints_element_string_comparison_enabled
            && generated_constraints_element_value_dereference_ops == 0
        {
            "generated-constraints-element-value-dereference"
        } else if generated_constraints_element_value_dereference_enabled
            && generated_constraints_element_string_compare_ops == 0
        {
            "generated-constraints-element-string-payload-comparison"
        } else if generated_constraints_element_string_payload_comparison_enabled
            && generated_constraints_element_string_payload_compare_ops == 1
            && !generated_constraints_element_string_content_comparison_enabled
        {
            "generated-constraints-element-string-content-comparison"
        } else if generated_constraints_element_string_content_comparison_enabled
            && generated_constraints_element_string_content_helper_call_ops == 1
        {
            "generated-constraints-dense-string-array-iteration"
        } else if generated_child_predicate_comparison_contract_enabled
            && generated_constraints_dense_string_array_compare_ops == 0
        {
            "generated-constraints-dense-string-array-comparison"
        } else if generated_child_predicate_comparison_contract_enabled
            && generated_attributes_name_value_object_compare_ops == 0
        {
            "generated-attributes-name-value-object-comparison"
        } else if generated_child_predicate_compare_ops != 2 {
            "generated-child-predicate-comparison"
        } else if runtime_helper_callout_ops != 0 {
            "helper-result-deopt-ownership"
        } else {
            "none"
        };
        eprintln!(
            "[aria-entry-table-consumption-contract] pc={} lhs_slot={} rhs_slot={} constraints_callee_slot={} attributes_callee_slot={} expected_props={} inline_fact_ready={} entry_table_base_available={} entry_table_base_addr={} cell_count={} generated_entry_table_load_opcode_enabled={} generated_entry_table_prebody_publication_contract={} generated_tag_payload_dereference_enabled={} generated_predicate_body_consumption_enabled={} generated_child_predicate_comparison_contract_enabled={} generated_constraints_dense_string_array_comparison_enabled={} generated_constraints_element_string_comparison_enabled={} generated_constraints_element_value_dereference_enabled={} generated_constraints_element_string_payload_comparison_enabled={} generated_constraints_element_string_content_comparison_enabled={} generated_entry_table_load_ops={} generated_entry_table_zero_guard_ops={} generated_entry_table_tag_load_ops={} generated_entry_table_payload_load_ops={} generated_predicate_body_tag_guard_ops={} generated_predicate_body_name_eq_ops={} generated_predicate_body_candidate_ops={} generated_constraints_dense_metadata_ops={} generated_constraints_dense_string_array_compare_ops={} generated_constraints_dense_elements_storage_load_ops={} generated_constraints_dense_elements_storage_guard_ops={} generated_constraints_element_value_tag_load_ops={} generated_constraints_element_value_payload_load_ops={} generated_constraints_element_value_tag_guard_ops={} generated_constraints_element_value_dereference_ops={} generated_constraints_element_string_payload_compare_ops={} generated_constraints_element_string_content_helper_call_ops={} generated_constraints_element_string_compare_ops={} generated_attributes_name_value_object_compare_ops={} generated_child_predicate_compare_ops={} generated_child_predicate_comparison_split_contract={} generated_constraints_dense_string_array_metadata_contract={} generated_constraints_element_string_storage_contract={} generated_constraints_element_value_dereference_contract={} generated_constraints_element_string_payload_comparison_contract={} generated_constraints_element_string_content_comparison_contract={} generated_entry_table_load_opcode_contract={} generated_predicate_body_scalar_prefix_contract={} generated_predicate_body_consumption_contract={} runtime_helper_callout_ops={} current_lowering=runtime-helper-callout generated_entry_table_consumption_contract={} generated_parent_predicate_mouth_gate={} first_refusal={} rule13_negative=raw-tag-payload-loads-segfaulted-status-139 receiver={} next_receiver={}",
            pc,
            lhs_slot,
            rhs_slot,
            constraints_callee_slot,
            attributes_callee_slot,
            expected_props,
            inline_fact_ready,
            entry_table_base_available,
            entry_table_base_addr,
            crate::deopt::ARIA_SHAPE_CELL_COUNT,
            generated_entry_table_load_opcode_enabled,
            generated_entry_table_prebody_publication_contract,
            generated_tag_payload_dereference_enabled,
            generated_predicate_body_consumption_enabled,
            generated_child_predicate_comparison_contract_enabled,
            generated_constraints_dense_string_array_comparison_enabled,
            generated_constraints_element_string_comparison_enabled,
            generated_constraints_element_value_dereference_enabled,
            generated_constraints_element_string_payload_comparison_enabled,
            generated_constraints_element_string_content_comparison_enabled,
            generated_entry_table_load_ops,
            generated_entry_table_zero_guard_ops,
            generated_entry_table_tag_load_ops,
            generated_entry_table_payload_load_ops,
            generated_predicate_body_tag_guard_ops,
            generated_predicate_body_name_eq_ops,
            generated_predicate_body_candidate_ops,
            generated_constraints_dense_metadata_ops,
            generated_constraints_dense_string_array_compare_ops,
            generated_constraints_dense_elements_storage_load_ops,
            generated_constraints_dense_elements_storage_guard_ops,
            generated_constraints_element_value_tag_load_ops,
            generated_constraints_element_value_payload_load_ops,
            generated_constraints_element_value_tag_guard_ops,
            generated_constraints_element_value_dereference_ops,
            generated_constraints_element_string_payload_compare_ops,
            generated_constraints_element_string_content_helper_call_ops,
            generated_constraints_element_string_compare_ops,
            generated_attributes_name_value_object_compare_ops,
            generated_child_predicate_compare_ops,
            generated_child_predicate_comparison_split_contract,
            generated_constraints_dense_string_array_metadata_contract,
            generated_constraints_element_string_storage_contract,
            generated_constraints_element_value_dereference_contract,
            generated_constraints_element_string_payload_comparison_contract,
            generated_constraints_element_string_content_comparison_contract,
            generated_entry_table_load_opcode_contract,
            generated_predicate_body_scalar_prefix_contract,
            generated_predicate_body_consumption_contract,
            runtime_helper_callout_ops,
            generated_entry_table_consumption_contract,
            generated_parent_predicate_mouth_gate,
            first_refusal,
            if generated_constraints_element_string_content_comparison_enabled {
                "P-LEJIT-ARIA-GENERATED-PARENT-PREDICATE-GENERATED-CONSTRAINTS-ELEMENT-STRING-CONTENT-COMPARISON"
            } else if generated_constraints_element_string_payload_comparison_enabled {
                "P-LEJIT-ARIA-GENERATED-PARENT-PREDICATE-GENERATED-CONSTRAINTS-ELEMENT-STRING-PAYLOAD-COMPARISON"
            } else if generated_constraints_element_value_dereference_enabled {
                "P-LEJIT-ARIA-GENERATED-PARENT-PREDICATE-GENERATED-CONSTRAINTS-ELEMENT-VALUE-DEREFERENCE"
            } else if generated_constraints_element_string_comparison_enabled {
                "P-LEJIT-ARIA-GENERATED-PARENT-PREDICATE-GENERATED-CONSTRAINTS-ELEMENT-STRING-COMPARISON"
            } else if generated_constraints_dense_string_array_comparison_enabled {
                "P-LEJIT-ARIA-GENERATED-PARENT-PREDICATE-GENERATED-CONSTRAINTS-DENSE-STRING-ARRAY-COMPARISON"
            } else if generated_child_predicate_comparison_contract_enabled {
                "P-LEJIT-ARIA-GENERATED-PARENT-PREDICATE-GENERATED-CHILD-PREDICATE-COMPARISON"
            } else {
                "P-LEJIT-ARIA-GENERATED-PARENT-PREDICATE-GENERATED-PREDICATE-BODY-CONSUMPTION"
            },
            if generated_constraints_element_string_content_comparison_enabled {
                "P-LEJIT-ARIA-GENERATED-PARENT-PREDICATE-GENERATED-CONSTRAINTS-DENSE-STRING-ARRAY-ITERATION"
            } else if generated_constraints_element_string_payload_comparison_enabled {
                "P-LEJIT-ARIA-GENERATED-PARENT-PREDICATE-GENERATED-CONSTRAINTS-ELEMENT-STRING-CONTENT-COMPARISON"
            } else if generated_constraints_element_value_dereference_enabled {
                "P-LEJIT-ARIA-GENERATED-PARENT-PREDICATE-GENERATED-CONSTRAINTS-ELEMENT-STRING-PAYLOAD-COMPARISON"
            } else if generated_constraints_element_string_comparison_enabled {
                "P-LEJIT-ARIA-GENERATED-PARENT-PREDICATE-GENERATED-CONSTRAINTS-ELEMENT-VALUE-DEREFERENCE"
            } else if generated_constraints_dense_string_array_comparison_enabled {
                "P-LEJIT-ARIA-GENERATED-PARENT-PREDICATE-GENERATED-CONSTRAINTS-ELEMENT-STRING-COMPARISON"
            } else if generated_child_predicate_comparison_contract_enabled {
                "P-LEJIT-ARIA-GENERATED-PARENT-PREDICATE-GENERATED-CONSTRAINTS-DENSE-STRING-ARRAY-COMPARISON"
            } else {
                "P-LEJIT-ARIA-GENERATED-PARENT-PREDICATE-GENERATED-CHILD-PREDICATE-COMPARISON"
            }
        );
    }
}
