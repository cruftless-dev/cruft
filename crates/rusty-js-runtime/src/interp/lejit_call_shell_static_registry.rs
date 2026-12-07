use rusty_js_bytecode::compiler::FunctionProto;

use super::lejit_captured_binding_facts::{
    captured_method0_assign_upvalue_static_facts_for_proto,
    captured_numeric_false_guard_forward0_static_facts_for_proto,
};
use super::lejit_captured_bytecode_facts::{
    cached_constructor_arg_neg1_neg1_static_facts_for_proto,
    captured_base_token_static_facts_for_proto, captured_child_flag_reducer_static_facts_for_proto,
    captured_const_arg0_forward2_static_facts_for_proto,
    captured_const_forward1_static_facts_for_proto,
    captured_falsy_guard_undefined_static_facts_for_proto,
    captured_has_own_property_call_wrapper_static_facts_for_proto,
    captured_has_property_pair_predicate_static_facts_for_proto,
    captured_map_intern_receiver_static_facts_for_proto,
    captured_method0_return_static_facts_for_proto, captured_method2_return_static_facts_for_proto,
    captured_method_const_object_fields_static_facts_for_proto,
    captured_string_keyword_map_classifier_static_facts_for_proto,
    composed_static_prop_store_return_static_facts_for_proto,
    counted_constructor_arg_zero_zero_static_facts_for_proto,
    finish_node_flags_static_facts_for_proto, forward_create_base_node_static_facts_for_proto,
    leading_pair_string_escape_static_facts_for_proto,
    optional_token_advance_static_facts_for_proto, static_prop_store_return_static_facts_for_proto,
    static_prop_truthy_predicate_static_facts_for_proto,
    string_guard_forward_or_return_static_facts_for_proto,
    truthy_guard_undefined_static_facts_for_proto,
};
use super::lejit_captured_source_text_facts::{
    captured_aggregate_children_flags_static_facts_for_proto,
    captured_as_node_array_static_facts_for_proto,
    captured_base_declaration_static_facts_for_proto,
    captured_conflict_marker_trivia_static_facts_for_proto,
    captured_context_flag_outside_static_facts_for_proto,
    captured_create_identifier_static_facts_for_proto,
    captured_create_node_array_static_facts_for_proto,
    captured_create_token_static_facts_for_proto, captured_current_node_static_facts_for_proto,
    captured_factory_node_array_static_facts_for_proto,
    captured_function_type_start_static_facts_for_proto,
    captured_identifier_token_predicate_static_facts_for_proto,
    captured_jsdoc_token_ascii_static_facts_for_proto,
    captured_list_terminator_static_facts_for_proto, captured_look_ahead_static_facts_for_proto,
    captured_parse_expected_success_static_facts_for_proto,
    captured_parse_identifier_name_static_facts_for_proto,
    captured_parse_identifier_static_facts_for_proto,
    captured_parse_list_element_static_facts_for_proto,
    captured_parse_postfix_type_or_higher_static_facts_for_proto,
    captured_parse_token_node_static_facts_for_proto,
    captured_scan_identifier_ascii_static_facts_for_proto,
    captured_speculation_helper_static_facts_for_proto,
    captured_speculation_transaction_static_facts_for_proto,
    captured_type_operator_or_higher_static_facts_for_proto,
    captured_type_reference_node_static_facts_for_proto,
    captured_union_intersection_wrapper_static_facts_for_proto,
    captured_union_or_intersection_type_static_facts_for_proto,
};
use super::lejit_captured_upvalue_predicates::{
    captured_upvalue_bitmask_predicate_static_facts_for_proto,
    captured_upvalue_numeric_predicate_static_facts_for_proto,
    captured_upvalue_return_static_facts_for_proto,
};
use super::lejit_direct_call_helpers::{
    captured_add_arg_store_void_nonempty_call_proto_may_match,
    captured_add_arg_store_void_proto_may_match,
    captured_charcode_eq_advance_wrapper_static_facts_for_proto,
    captured_increment_return_arg_static_facts_for_proto,
    captured_string_char_code_at_leaf_slot_for_proto,
    captured_string_char_code_at_upvalue_index_slots_for_proto,
    captured_string_code_point_at_forward_leaf_static_facts_for_proto,
    direct_call_arity2_packed_range_membership_numret_shape, direct_call_leaf_for_proto,
    numeric_control_leaf_proto_abstract_return, numeric_predicate_leaf_is_scanner_linebreak_proto,
    numeric_predicate_leaf_proto_is_abstractly_admissible, numeric_recursive_leaf_proto_may_match,
    string_code_point_at_direct_leaf_proto, NumericControlAbstractReturn,
};

#[derive(Clone, Copy, Debug)]
pub(super) struct CallShellStaticFacts<'a> {

    pub(super) proto: &'a FunctionProto,
    pub(super) params: u16,
    pub(super) bytecode_len: usize,
    pub(super) constants: usize,
    pub(super) locals: usize,
    pub(super) upvalues: usize,
}

impl<'a> From<&'a FunctionProto> for CallShellStaticFacts<'a> {
    fn from(proto: &'a FunctionProto) -> Self {
        Self {
            proto,
            params: proto.params,
            bytecode_len: proto.bytecode.len(),
            constants: proto.constants.len(),
            locals: proto.locals.len(),
            upvalues: proto.upvalues.len(),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum LongPreRootShellEligibility {
    MayMatch,
    CannotMatchAny,
}

pub(super) const LONG_PRE_ROOT_SHELL_COUNT: usize = 69;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum LongPreRootShellStaticBinding {
    Bound,
    Unbound,
    NativeOnly,
}

pub(super) const LONG_PRE_ROOT_NATIVE_ONLY_SHELL: &str = "try_object_has_own_property_call_shell";

pub(super) const LONG_PRE_ROOT_SHELLS: [&str; LONG_PRE_ROOT_SHELL_COUNT] = [
    "try_cached_scanner_codeunit_leaf_shell",
    "try_lejit_entry_captured_add_store_void_shell",
    "try_numeric_direct_call_leaf_shell",
    "try_packed_range_membership_obj_numret_shell",
    "try_scanner_linebreak_predicate_leaf_shell",
    "try_numeric_predicate_leaf_shell",
    "try_numeric_multi_arg_predicate_leaf_shell",
    "try_numeric_control_leaf_shell",
    "try_static_prop_store_return_shell",
    "try_composed_static_prop_store_return_shell",
    "try_truthy_guard_undefined_shell",
    "try_captured_falsy_guard_undefined_shell",
    "try_static_prop_truthy_predicate_shell",
    "try_cached_constructor_arg_neg1_neg1_shell",
    "try_counted_constructor_arg_zero_zero_shell",
    "try_forward_create_base_node_shell",
    "try_finish_node_flags_shell",
    "try_string_guard_forward_or_return_shell",
    "try_leading_pair_string_escape_shell",
    "try_captured_map_intern_shell",
    "try_captured_string_keyword_map_classifier_shell",
    "try_captured_method_const_object_fields_shell",
    "try_captured_const_forward1_shell",
    "try_captured_const_arg0_forward2_shell",
    "try_captured_increment_return_arg_shell",
    "try_captured_method0_assign_upvalue_shell",
    "try_captured_numeric_false_guard_forward0_shell",
    "try_captured_jsdoc_token_ascii_shell",
    "try_captured_scan_identifier_ascii_shell",
    "try_captured_speculation_transaction_shell",
    "try_captured_context_flag_outside_shell",
    "try_captured_create_node_array_shell",
    "try_captured_as_node_array_shell",
    "try_captured_factory_node_array_shell",
    "try_captured_aggregate_children_flags_shell",
    "try_captured_base_declaration_shell",
    "try_captured_type_reference_node_shell",
    "try_captured_parse_postfix_type_or_higher_shell",
    "try_captured_create_token_shell",
    "try_captured_base_token_shell",
    "try_captured_create_identifier_shell",
    "try_captured_parse_identifier_name_shell",
    "try_captured_parse_identifier_shell",
    "try_captured_union_or_intersection_type_shell",
    "try_captured_union_intersection_wrapper_shell",
    "try_captured_type_operator_or_higher_shell",
    "try_captured_conflict_marker_trivia_shell",
    "try_captured_list_terminator_shell",
    "try_captured_parse_list_element_shell",
    "try_captured_current_node_shell",
    "try_captured_function_type_start_shell",
    "try_captured_look_ahead_shell",
    "try_captured_speculation_helper_shell",
    "try_captured_method0_return_shell",
    "try_captured_method2_return_shell",
    "try_optional_token_advance_shell",
    "try_captured_parse_token_node_shell",
    "try_captured_parse_expected_success_shell",
    "try_captured_identifier_token_predicate_shell",
    "try_captured_upvalue_return_shell",
    "try_captured_upvalue_bitmask_predicate_shell",
    "try_captured_upvalue_numeric_predicate_shell",
    "try_object_has_own_property_call_shell",
    "try_captured_has_own_property_call_wrapper_shell",
    "try_captured_has_property_pair_predicate_shell",
    "try_captured_child_flag_reducer_shell",
    "try_captured_charcode_eq_advance_wrapper_shell",
    "try_captured_string_char_code_at_leaf_shell",
    "try_string_code_point_at_direct_leaf_shell",
];

pub(super) const LONG_PRE_ROOT_SHELL_STATIC_BINDINGS: [LongPreRootShellStaticBinding;
    LONG_PRE_ROOT_SHELL_COUNT] = [
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::NativeOnly,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
    LongPreRootShellStaticBinding::Bound,
];

pub(super) fn long_pre_root_shell_static_proto_may_match(
    shell: &str,
    proto: &FunctionProto,
) -> Option<bool> {
    match shell {
        "try_cached_scanner_codeunit_leaf_shell" => Some(
            captured_string_char_code_at_leaf_slot_for_proto(proto).is_some()
                || captured_string_char_code_at_upvalue_index_slots_for_proto(proto).is_some()
                || captured_string_code_point_at_forward_leaf_static_facts_for_proto(proto)
                    .is_some(),
        ),
        "try_numeric_direct_call_leaf_shell" => Some(matches!(
            direct_call_leaf_for_proto(proto),
            Some(
                rusty_js_jit::DirectCallLeaf::Arg0AddConst(_)
                    | rusty_js_jit::DirectCallLeaf::Arg0SubConst(_)
                    | rusty_js_jit::DirectCallLeaf::Arg0MulConst(_)
            )
        )),
        "try_lejit_entry_captured_add_store_void_shell" => {
            Some(captured_add_arg_store_void_proto_may_match(proto))
        }
        "try_packed_range_membership_obj_numret_shell" => Some(
            direct_call_arity2_packed_range_membership_numret_shape(proto),
        ),
        "try_scanner_linebreak_predicate_leaf_shell" => {
            Some(numeric_predicate_leaf_is_scanner_linebreak_proto(proto))
        }
        "try_numeric_predicate_leaf_shell" => {
            Some(numeric_predicate_leaf_proto_is_abstractly_admissible(proto))
        }
        "try_numeric_multi_arg_predicate_leaf_shell" => {
            Some(numeric_recursive_leaf_proto_may_match(proto))
        }
        "try_numeric_control_leaf_shell" => Some(matches!(
            numeric_control_leaf_proto_abstract_return(proto),
            Some(NumericControlAbstractReturn::Boolean | NumericControlAbstractReturn::Number)
        )),
        "try_static_prop_store_return_shell" => {
            Some(static_prop_store_return_static_facts_for_proto(proto).is_some())
        }
        "try_composed_static_prop_store_return_shell" => {
            Some(composed_static_prop_store_return_static_facts_for_proto(proto).is_some())
        }
        "try_truthy_guard_undefined_shell" => {
            Some(truthy_guard_undefined_static_facts_for_proto(proto))
        }
        "try_captured_falsy_guard_undefined_shell" => {
            Some(captured_falsy_guard_undefined_static_facts_for_proto(proto).is_some())
        }
        "try_static_prop_truthy_predicate_shell" => {
            Some(static_prop_truthy_predicate_static_facts_for_proto(proto).is_some())
        }
        "try_cached_constructor_arg_neg1_neg1_shell" => {
            Some(cached_constructor_arg_neg1_neg1_static_facts_for_proto(proto).is_some())
        }
        "try_counted_constructor_arg_zero_zero_shell" => {
            Some(counted_constructor_arg_zero_zero_static_facts_for_proto(proto).is_some())
        }
        "try_forward_create_base_node_shell" => {
            Some(forward_create_base_node_static_facts_for_proto(proto).is_some())
        }
        "try_finish_node_flags_shell" => {
            Some(finish_node_flags_static_facts_for_proto(proto).is_some())
        }
        "try_string_guard_forward_or_return_shell" => {
            Some(string_guard_forward_or_return_static_facts_for_proto(proto).is_some())
        }
        "try_leading_pair_string_escape_shell" => {
            Some(leading_pair_string_escape_static_facts_for_proto(proto))
        }
        "try_captured_string_keyword_map_classifier_shell" => {
            Some(captured_string_keyword_map_classifier_static_facts_for_proto(proto).is_some())
        }
        "try_captured_map_intern_shell" => {
            Some(captured_map_intern_receiver_static_facts_for_proto(proto).is_some())
        }
        "try_captured_method_const_object_fields_shell" => {
            Some(captured_method_const_object_fields_static_facts_for_proto(proto).is_some())
        }
        "try_captured_const_forward1_shell" => {
            Some(captured_const_forward1_static_facts_for_proto(proto).is_some())
        }
        "try_captured_const_arg0_forward2_shell" => {
            Some(captured_const_arg0_forward2_static_facts_for_proto(proto).is_some())
        }
        "try_captured_increment_return_arg_shell" => {
            Some(captured_increment_return_arg_static_facts_for_proto(proto).is_some())
        }
        "try_captured_method0_assign_upvalue_shell" => {
            Some(captured_method0_assign_upvalue_static_facts_for_proto(proto).is_some())
        }
        "try_captured_numeric_false_guard_forward0_shell" => {
            Some(captured_numeric_false_guard_forward0_static_facts_for_proto(proto).is_some())
        }
        "try_captured_upvalue_return_shell" => {
            Some(captured_upvalue_return_static_facts_for_proto(proto).is_some())
        }
        "try_captured_upvalue_bitmask_predicate_shell" => {
            Some(captured_upvalue_bitmask_predicate_static_facts_for_proto(proto).is_some())
        }
        "try_captured_upvalue_numeric_predicate_shell" => Some(
            captured_upvalue_numeric_predicate_static_facts_for_proto(proto),
        ),
        "try_captured_jsdoc_token_ascii_shell" => {
            Some(captured_jsdoc_token_ascii_static_facts_for_proto(proto).is_some())
        }
        "try_captured_scan_identifier_ascii_shell" => {
            Some(captured_scan_identifier_ascii_static_facts_for_proto(proto).is_some())
        }
        "try_captured_speculation_transaction_shell" => {
            Some(captured_speculation_transaction_static_facts_for_proto(proto).is_some())
        }
        "try_captured_context_flag_outside_shell" => {
            Some(captured_context_flag_outside_static_facts_for_proto(proto).is_some())
        }
        "try_captured_create_node_array_shell" => {
            Some(captured_create_node_array_static_facts_for_proto(proto).is_some())
        }
        "try_captured_as_node_array_shell" => {
            Some(captured_as_node_array_static_facts_for_proto(proto).is_some())
        }
        "try_captured_factory_node_array_shell" => {
            Some(captured_factory_node_array_static_facts_for_proto(proto).is_some())
        }
        "try_captured_aggregate_children_flags_shell" => {
            Some(captured_aggregate_children_flags_static_facts_for_proto(proto).is_some())
        }
        "try_captured_base_declaration_shell" => {
            Some(captured_base_declaration_static_facts_for_proto(proto).is_some())
        }
        "try_captured_type_reference_node_shell" => {
            Some(captured_type_reference_node_static_facts_for_proto(proto).is_some())
        }
        "try_captured_parse_postfix_type_or_higher_shell" => {
            Some(captured_parse_postfix_type_or_higher_static_facts_for_proto(proto).is_some())
        }
        "try_captured_create_token_shell" => {
            Some(captured_create_token_static_facts_for_proto(proto).is_some())
        }
        "try_captured_base_token_shell" => {
            Some(captured_base_token_static_facts_for_proto(proto).is_some())
        }
        "try_captured_create_identifier_shell" => {
            Some(captured_create_identifier_static_facts_for_proto(proto).is_some())
        }
        "try_captured_parse_identifier_name_shell" => {
            Some(captured_parse_identifier_name_static_facts_for_proto(proto).is_some())
        }
        "try_captured_parse_identifier_shell" => {
            Some(captured_parse_identifier_static_facts_for_proto(proto).is_some())
        }
        "try_captured_union_or_intersection_type_shell" => {
            Some(captured_union_or_intersection_type_static_facts_for_proto(proto).is_some())
        }
        "try_captured_union_intersection_wrapper_shell" => {
            Some(captured_union_intersection_wrapper_static_facts_for_proto(proto).is_some())
        }
        "try_captured_type_operator_or_higher_shell" => {
            Some(captured_type_operator_or_higher_static_facts_for_proto(proto).is_some())
        }
        "try_captured_conflict_marker_trivia_shell" => Some(
            captured_conflict_marker_trivia_static_facts_for_proto(proto),
        ),
        "try_captured_list_terminator_shell" => {
            Some(captured_list_terminator_static_facts_for_proto(proto).is_some())
        }
        "try_captured_parse_list_element_shell" => {
            Some(captured_parse_list_element_static_facts_for_proto(proto).is_some())
        }
        "try_captured_current_node_shell" => {
            Some(captured_current_node_static_facts_for_proto(proto).is_some())
        }
        "try_captured_function_type_start_shell" => {
            Some(captured_function_type_start_static_facts_for_proto(proto).is_some())
        }
        "try_captured_look_ahead_shell" => {
            Some(captured_look_ahead_static_facts_for_proto(proto).is_some())
        }
        "try_captured_speculation_helper_shell" => {
            Some(captured_speculation_helper_static_facts_for_proto(proto).is_some())
        }
        "try_captured_method0_return_shell" => {
            Some(captured_method0_return_static_facts_for_proto(proto).is_some())
        }
        "try_captured_method2_return_shell" => {
            Some(captured_method2_return_static_facts_for_proto(proto).is_some())
        }
        "try_optional_token_advance_shell" => {
            Some(optional_token_advance_static_facts_for_proto(proto).is_some())
        }
        "try_captured_parse_token_node_shell" => {
            Some(captured_parse_token_node_static_facts_for_proto(proto))
        }
        "try_captured_parse_expected_success_shell" => Some(
            captured_parse_expected_success_static_facts_for_proto(proto),
        ),
        "try_captured_identifier_token_predicate_shell" => Some(
            captured_identifier_token_predicate_static_facts_for_proto(proto),
        ),
        "try_captured_has_own_property_call_wrapper_shell" => {
            Some(captured_has_own_property_call_wrapper_static_facts_for_proto(proto).is_some())
        }
        "try_captured_has_property_pair_predicate_shell" => {
            Some(captured_has_property_pair_predicate_static_facts_for_proto(proto).is_some())
        }
        "try_captured_child_flag_reducer_shell" => {
            Some(captured_child_flag_reducer_static_facts_for_proto(proto).is_some())
        }
        "try_captured_charcode_eq_advance_wrapper_shell" => {
            Some(captured_charcode_eq_advance_wrapper_static_facts_for_proto(proto).is_some())
        }
        "try_captured_string_char_code_at_leaf_shell" => Some(
            captured_string_char_code_at_leaf_slot_for_proto(proto).is_some()
                || captured_string_char_code_at_upvalue_index_slots_for_proto(proto).is_some(),
        ),
        "try_string_code_point_at_direct_leaf_shell" => {
            Some(string_code_point_at_direct_leaf_proto(proto))
        }
        _ => None,
    }
}

pub(super) fn long_pre_root_shell_static_union_may_match(proto: &FunctionProto) -> bool {
    LONG_PRE_ROOT_SHELLS
        .iter()
        .zip(LONG_PRE_ROOT_SHELL_STATIC_BINDINGS)
        .filter(|(_, binding)| *binding == LongPreRootShellStaticBinding::Bound)
        .any(|(shell, _)| long_pre_root_shell_static_proto_may_match(shell, proto) != Some(false))
}

pub(super) fn long_pre_root_shell_is_closure_proto_member(shell: &str) -> bool {
    shell != LONG_PRE_ROOT_NATIVE_ONLY_SHELL
}

pub(super) fn long_pre_root_prefix_before_packed_range_is_ineligible(
    facts: CallShellStaticFacts<'_>,
    args_len: usize,
) -> bool {
    args_len != 0
        && matches!(
            long_pre_root_shell_static_proto_may_match(
                "try_cached_scanner_codeunit_leaf_shell",
                facts.proto,
            ),
            Some(false)
        )
        && !captured_add_arg_store_void_nonempty_call_proto_may_match(facts.proto)
        && matches!(
            long_pre_root_shell_static_proto_may_match(
                "try_numeric_direct_call_leaf_shell",
                facts.proto,
            ),
            Some(false)
        )
}

pub(super) fn long_pre_root_shell_eligibility(
    facts: CallShellStaticFacts<'_>,
) -> LongPreRootShellEligibility {

    if facts.proto.is_class_constructor
        || facts.proto.is_async
        || facts.proto.is_generator
        || super::proto_is_accessor_tearoff(facts.proto)
        || super::proto_reads_dynamic_this(facts.proto)
        || !long_pre_root_shell_static_union_may_match(facts.proto)
    {
        return LongPreRootShellEligibility::CannotMatchAny;
    }
    LongPreRootShellEligibility::MayMatch
}

#[cfg(test)]
mod tests {
    use super::{
        long_pre_root_prefix_before_packed_range_is_ineligible,
        long_pre_root_shell_is_closure_proto_member, CallShellStaticFacts,
        LongPreRootShellStaticBinding, LONG_PRE_ROOT_NATIVE_ONLY_SHELL, LONG_PRE_ROOT_SHELLS,
        LONG_PRE_ROOT_SHELL_COUNT, LONG_PRE_ROOT_SHELL_STATIC_BINDINGS,
    };
    use crate::{Runtime, Value};
    use rusty_js_bytecode::{compile_script_goal_with_url, Constant, FunctionProto};
    use std::rc::Rc;

    fn compile_proto(source: &str) -> Rc<FunctionProto> {
        let module = compile_script_goal_with_url(source, "file://pre-root-prefix.js")
            .expect("fixture compiles");
        module
            .constants
            .entries()
            .iter()
            .find_map(|constant| match constant {
                Constant::Function(proto) => Some(Rc::clone(proto)),
                Constant::LazyFunction(lazy) => lazy.proto_result().ok(),
                _ => None,
            })
            .expect("function proto")
    }

    #[test]
    fn static_prefix_skips_only_proven_dead_nonempty_shells() {
        let range = compile_proto(
            "function f(code, set) { var pos = 0x10000; for (var i = 0; i < set.length; i += 2) { pos += set[i]; if (pos > code) return 0; pos += set[i + 1]; if (pos > code) return 1; } return 0; }",
        );
        assert!(long_pre_root_prefix_before_packed_range_is_ineligible(
            CallShellStaticFacts::from(range.as_ref()),
            2,
        ));

        let numeric_direct = compile_proto("function f(value) { return value + 1; }");
        assert!(!long_pre_root_prefix_before_packed_range_is_ineligible(
            CallShellStaticFacts::from(numeric_direct.as_ref()),
            1,
        ));
    }

    #[test]
    fn long_pre_root_shell_ladder_count_is_explicitly_accounted_for() {
        let source = include_str!("../interp.rs");
        let start = source
            .find("self.try_cached_scanner_codeunit_leaf_shell(&callee, args.as_slice())")
            .expect("long pre-root ladder start");
        let end = source[start..]
            .find("self.record_call_probe_negative_cost_miss(")
            .map(|offset| start + offset)
            .expect("long pre-root ladder end");
        let ladder = &source[start..end];
        let count = ladder.matches("self.try_").count();

        assert_eq!(count, LONG_PRE_ROOT_SHELL_COUNT);

        for shell in LONG_PRE_ROOT_SHELLS {
            assert_eq!(
                ladder.matches(shell).count(),
                1,
                "catalog entry must occur exactly once in the long pre-root ladder: {shell}",
            );
        }

        assert!(LONG_PRE_ROOT_SHELLS.contains(&LONG_PRE_ROOT_NATIVE_ONLY_SHELL));
        assert!(!long_pre_root_shell_is_closure_proto_member(
            LONG_PRE_ROOT_NATIVE_ONLY_SHELL
        ));
        assert_eq!(
            LONG_PRE_ROOT_SHELLS
                .iter()
                .filter(|shell| long_pre_root_shell_is_closure_proto_member(shell))
                .count(),
            LONG_PRE_ROOT_SHELL_COUNT - 1,
        );
        assert_eq!(
            LONG_PRE_ROOT_SHELL_STATIC_BINDINGS.len(),
            LONG_PRE_ROOT_SHELLS.len()
        );
        assert_eq!(
            LONG_PRE_ROOT_SHELL_STATIC_BINDINGS
                .iter()
                .filter(|binding| **binding == LongPreRootShellStaticBinding::Bound)
                .count(),
            68,
        );
        assert_eq!(
            LONG_PRE_ROOT_SHELL_STATIC_BINDINGS
                .iter()
                .filter(|binding| **binding == LongPreRootShellStaticBinding::Unbound)
                .count(),
            0,
        );
        assert_eq!(
            LONG_PRE_ROOT_SHELL_STATIC_BINDINGS
                .iter()
                .filter(|binding| **binding == LongPreRootShellStaticBinding::NativeOnly)
                .count(),
            1,
        );
        let native_index = LONG_PRE_ROOT_SHELLS
            .iter()
            .position(|shell| *shell == LONG_PRE_ROOT_NATIVE_ONLY_SHELL)
            .expect("native-only row remains catalogued");
        assert_eq!(
            LONG_PRE_ROOT_SHELL_STATIC_BINDINGS[native_index],
            LongPreRootShellStaticBinding::NativeOnly,
        );
        let generic_proto = compile_proto("function f() {}");
        for (shell, binding) in LONG_PRE_ROOT_SHELLS
            .iter()
            .zip(LONG_PRE_ROOT_SHELL_STATIC_BINDINGS)
        {
            if binding == LongPreRootShellStaticBinding::Bound {
                assert!(
                    super::long_pre_root_shell_static_proto_may_match(
                        shell,
                        generic_proto.as_ref()
                    )
                    .is_some(),
                    "bound shell must expose an immutable registry adapter: {shell}",
                );
            }
        }
        for shell in [
            "try_cached_scanner_codeunit_leaf_shell",
            "try_lejit_entry_captured_add_store_void_shell",
            "try_numeric_direct_call_leaf_shell",
            "try_packed_range_membership_obj_numret_shell",
            "try_scanner_linebreak_predicate_leaf_shell",
            "try_numeric_predicate_leaf_shell",
            "try_numeric_multi_arg_predicate_leaf_shell",
            "try_numeric_control_leaf_shell",
            "try_captured_string_char_code_at_leaf_shell",
            "try_string_code_point_at_direct_leaf_shell",
        ] {
            let index = LONG_PRE_ROOT_SHELLS
                .iter()
                .position(|candidate| *candidate == shell)
                .expect("proto-only publisher remains catalogued");
            assert_eq!(
                LONG_PRE_ROOT_SHELL_STATIC_BINDINGS[index],
                LongPreRootShellStaticBinding::Bound,
                "proto-only publisher must remain bound: {shell}",
            );
        }

        for shell in LONG_PRE_ROOT_SHELLS
            .iter()
            .copied()
            .filter(|shell| long_pre_root_shell_is_closure_proto_member(shell))
        {
            let function_start = source
                .find(&format!("fn {shell}("))
                .expect("catalogued shell definition");
            let function_end = source[function_start + 1..]
                .find("\n    fn ")
                .map(|offset| function_start + offset + 1)
                .unwrap_or(source.len());
            let function = &source[function_start..function_end];
            let gate_owner = if shell == "try_packed_range_membership_obj_numret_shell" {
                assert!(
                    function.contains(
                        "self.try_packed_range_membership_obj_shell(callee, args, false)"
                    ),
                    "packed-range numeric wrapper must delegate to the shared gate owner",
                );
                let helper = "try_packed_range_membership_obj_shell";
                let helper_start = source
                    .find(&format!("fn {helper}("))
                    .expect("packed-range shared helper definition");
                let helper_end = source[helper_start + 1..]
                    .find("\n    fn ")
                    .map(|offset| helper_start + offset + 1)
                    .unwrap_or(source.len());
                &source[helper_start..helper_end]
            } else {
                function
            };
            for gate in [
                "is_class_constructor",
                "is_async",
                "is_generator",
                "proto_is_accessor_tearoff",
                "proto_reads_dynamic_this",
            ] {
                assert!(
                    gate_owner.contains(gate),
                    "closure shell must retain the shared immutable rejection gate: {shell} missing {gate}",
                );
            }
        }
    }

    #[test]
    fn recursive_numeric_shell_publishes_only_its_static_envelope() {
        let one_arg = compile_proto("function f(value) { return value > 0; }");
        assert_eq!(
            super::long_pre_root_shell_static_proto_may_match(
                "try_numeric_multi_arg_predicate_leaf_shell",
                one_arg.as_ref(),
            ),
            Some(true),
        );

        let no_args = compile_proto("function f() { return true; }");
        assert_eq!(
            super::long_pre_root_shell_static_proto_may_match(
                "try_numeric_multi_arg_predicate_leaf_shell",
                no_args.as_ref(),
            ),
            Some(false),
        );
    }

    #[test]
    fn total_static_union_preserves_positive_and_negative_phase_witnesses() {
        let generic_source = format!(
            "function f(value) {{ {} return 'no'; }}",
            "var ignored = 0;".repeat(32),
        );
        let generic = compile_proto(&generic_source);
        let generic_matches: Vec<_> = LONG_PRE_ROOT_SHELLS
            .iter()
            .zip(LONG_PRE_ROOT_SHELL_STATIC_BINDINGS)
            .filter_map(|(shell, binding)| {
                (binding == LongPreRootShellStaticBinding::Bound
                    && super::long_pre_root_shell_static_proto_may_match(shell, generic.as_ref())
                        == Some(true))
                .then_some(*shell)
            })
            .collect();
        assert!(
            !super::long_pre_root_shell_static_union_may_match(generic.as_ref()),
            "a long one-parameter string-return closure has no pre-root shell static signature: {generic_matches:?}",
        );

        let numeric_direct = compile_proto("function f(value) { return value + 1; }");
        assert!(
            super::long_pre_root_shell_static_union_may_match(numeric_direct.as_ref()),
            "a known numeric-direct shell remains dynamically eligible",
        );
    }

    #[test]
    fn total_static_union_only_rejects_proven_dead_ladder_packets() {
        let dead_source = format!(
            "function f(value) {{ {} return 'no'; }}",
            "var ignored = 0;".repeat(32),
        );
        let dead = compile_proto(&dead_source);
        assert_eq!(
            super::long_pre_root_shell_eligibility(CallShellStaticFacts::from(dead.as_ref())),
            super::LongPreRootShellEligibility::CannotMatchAny,
        );

        let numeric_direct = compile_proto("function f(value) { return value + 1; }");
        assert_eq!(
            super::long_pre_root_shell_eligibility(CallShellStaticFacts::from(
                numeric_direct.as_ref()
            )),
            super::LongPreRootShellEligibility::MayMatch,
        );
    }

    #[test]
    fn total_static_union_preserves_rejected_closure_execution() {
        let source = format!(
            "function f(value) {{ {} return 'no'; }} globalThis.callShellProbe = f(7);",
            "var ignored = 0;".repeat(32),
        );
        let result = std::thread::Builder::new()
            .stack_size(16 * 1024 * 1024)
            .spawn(move || {
                let module = rusty_js_bytecode::compile_module(&source).expect("probe compiles");
                let mut runtime = Runtime::new();
                runtime.install_intrinsics();
                runtime.run_module(&module).expect("probe executes");
                matches!(
                    runtime.global_get("callShellProbe"),
                    Value::String(value) if value.as_str() == "no"
                )
            })
            .expect("large-stack probe worker spawns")
            .join()
            .expect("large-stack probe worker completes");
        assert!(
            result,
            "all-false eligibility preserves the observable result"
        );
    }
}
