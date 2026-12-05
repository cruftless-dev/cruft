use super::*;

pub(super) fn apply_post_parse_rewrites(
    mut out: &mut Vec<(usize, ParsedOp)>,
    constants: &ConstantsPool,
    locals: &[rusty_js_bytecode::compiler::LocalDescriptor],
) -> Result<(), String> {
    if let Some((keep_pc, keep_target)) = negated_conjunction_keep_admission_gap(&out) {
        return Err(format!(
            "negated conjunction keep at pc={keep_pc} target={keep_target}: generated lowering is not yet derived"
        ));
    }
    if env_flag_enabled_by_default("CRUFT_LEJIT_STRING_COMMA_TERNARY_REWRITE") {
        rewrite_string_comma_ternary(&mut out);
    }
    if string_builder_index_reads_enabled() {
        rewrite_getindex_string_feeding_concat(&mut out);
    }
    rewrite_string_append_primitive_code_unit(&mut out);
    rewrite_path_parse_name_fusion(&mut out, constants);
    if scanner_predicate_envelope_rewrite_enabled() {
        if scanner_charcode_isdigit_pair_executable_lowering_enabled() {
            rewrite_scanner_charcode_isdigit_pair(&mut out, locals);
        }
        rewrite_scanner_ascii_word_predicate(&mut out);
        rewrite_scanner_ascii_identifier_start_predicate(&mut out);
        rewrite_scanner_ascii_linebreak_predicate(&mut out);
        rewrite_scanner_ascii_word_predicate_branch(&mut out, locals);
        rewrite_scanner_ascii_word_predicate_stack_branch(&mut out);
        rewrite_scanner_ascii_ident_predicate_branch(&mut out, locals);
        rewrite_scanner_tokenvalue_duplicate_truthiness_branch(&mut out, locals);
    }
    rewrite_static_math_imul_receiver_sentinel(&mut out);
    rewrite_dead_postinc_publication(&mut out);
    report_acorn_micro_charcode_scan_body_probe(&out, locals, "pre");
    rewrite_whitespace_comment_scanner_body_production(&mut out, locals);
    rewrite_identifier_keyword_continuation_production(&mut out);
    rewrite_numeric_literal_continuation_production(&mut out, locals);
    report_acorn_micro_charcode_scan_body_probe(&out, locals, "post");
    rewrite_css_identifier_mapped_ternary_store(&mut out);
    rewrite_local_ternary_store(&mut out);
    rewrite_entry_this_string_prop_const_strict_eq(&mut out);
    rewrite_object_string_prop_const_strict_eq(&mut out);
    rewrite_stable_helper_parent_string_prop_stricteq(&mut out, constants);
    rewrite_stable_helper_parent_object_prop_direct_call_args(&mut out, constants);
    rewrite_stable_helper_parent_prop_predicate_calls(&mut out);
    rewrite_aria_parent_predicate_fusion(&mut out, constants);
    report_site874_token_literal_eq_rewrite_probe(&out, locals);
    report_site874_token_finalization_body_probe(&out, locals);
    report_site874_token_finalization_lowering_prereq_probe(&out, locals);
    report_site874_generated_aggregate_production_contract_probe(&out, locals);
    rewrite_site874_word_run_continuation_production(&mut out);
    validate_site874_token_finalization_mouth_gate(&out, locals)?;
    rewrite_site874_generated_aggregate_production(&mut out);
    validate_site874_generated_aggregate_full_loop_gate(&out)?;
    report_aria_inline_consumption_classifier(&out, constants);
    report_aria_inline_emitter_feasibility(&out, constants);
    report_aria_heap_property_load_contract(&out, constants);
    report_aria_entry_table_consumption_contract(&out, constants);
    if let Some(reason) =
        stable_helper_predicate_parent_value_polymorphic_getprop_gap(&out, constants)
    {
        return Err(reason);
    }
    rewrite_stable_helper_predicate_keep_chain(&mut out);
    rewrite_scanner_shebang_helper_predicate_keep(&mut out);
    rewrite_scanner_shebang_helper_call_alignment(&mut out);
    rewrite_scanner_crlf_predicate_keep_chain(&mut out);
    rewrite_scanner_whitespace_predicate_keep(&mut out);
    rewrite_scanner_boolean_tokenflags_keep_chain(&mut out);
    rewrite_scanner_affine_helper_const_keep_chain(&mut out);
    rewrite_scanner_jsdoc_comment_keep_chain(&mut out);
    rewrite_scanner_jsdoc_comment_closed_keep_chain(&mut out);
    rewrite_scanner_jsdoc_token_return_keep_chain(&mut out);
    rewrite_scanner_numeric_prefix_keep_chain(&mut out);
    rewrite_scanner_languagevariant_regex_comment_keep_chain(&mut out);
    rewrite_scanner_dot_nondigit_keep_chain(&mut out);
    rewrite_scanner_extended_unicode_identifier_keep_chain(&mut out);
    rewrite_scanner_peek_unicode_identifier_keep_chain(&mut out);
    rewrite_regexp_indexed_capture_true_keep_compare_materialization(&mut out);
    rewrite_local_origin_true_keep_materialization(&mut out);
    rewrite_object_property_or_null_true_keep_setprop(&mut out);
    rewrite_scanner_method_result_or_chain_true_keep(&mut out);
    rewrite_and_chain_short_circuit(&mut out)?;
    rewrite_kept_stack_plain_branch_target_dup(&mut out);
    rewrite_stable_string_upvalue_eq_or_chain_true_keep(&mut out);
    rewrite_stable_call_tail_false_keep_value_return(&mut out);
    rewrite_predicate_leaf_terminal_keep_return(&mut out);
    rewrite_call_direct1_value_store_dead_publication_suffix(&mut out);
    rewrite_call_direct2_value_store_dead_publication_suffix(&mut out);
    rewrite_call_direct3_value_store_dead_publication_suffix(&mut out);
    rewrite_call_direct3_numret_store_local_dead_publication_suffix(&mut out);
    rewrite_call_direct4_value_store_dead_publication_suffix(&mut out);
    rewrite_call_direct1_void_object_prop_arg(&mut out);
    rewrite_scanner_predicate_envelope_probe(&mut out);
    let direct_call_string_return_slot_hints =
        direct_call_string_return_slot_hints(constants, locals);
    with_direct_call_string_return_slot_hints(&direct_call_string_return_slot_hints, || {
        rewrite_string_concat_adds(&mut out)
    })?;
    rewrite_string_builder_row_literal_local_mod_literal_local(&mut out);
    rewrite_string_fnv1a_update_owned_value_loops(&mut out);
    report_string_builder_row_width_candidates(&out);
    report_css_cjs_wrapper_scanner_hash_probe(&out);
    rewrite_fresh_array_length_only_literal_concat_push_nostore(&mut out);
    rewrite_substr_store_length_carrier(&mut out, constants);
    rewrite_host_native_dead_method_placeholders(&mut out, constants);
    rewrite_map_get_or_zero_numeric_short_circuit(&mut out, constants);
    rewrite_map_string_key_count_increment(&mut out, constants);
    report_fresh_array_nostore_writeback_candidates(&out);
    validate_string_concat_writebacks(&out)?;
    report_css_site813_mapped_string_eq_probe(&out, locals);
    report_css_site813_mapped_branch_body_coverage_probe(&out, locals);
    if env_flag_truthy("CRUFT_SBRT_TRACE") {
        for (pc, op) in out.iter() {
            eprintln!("[sbrt-parsed] pc={pc} op={op:?}");
        }
    }
    Ok(())
}

fn negated_conjunction_keep_admission_gap(parsed: &[(usize, ParsedOp)]) -> Option<(usize, usize)> {
    parsed.iter().enumerate().find_map(|(idx, (keep_pc, op))| {
        let ParsedOp::JumpIfFalseKeep(keep_target) = *op else {
            return None;
        };
        if !matches!(parsed.get(idx + 1).map(|(_, op)| op), Some(ParsedOp::Pop)) {
            return None;
        }
        let target_idx = parsed.iter().position(|(pc, _)| *pc == keep_target)?;
        matches!(
            (
                parsed.get(target_idx).map(|(_, op)| op),
                parsed.get(target_idx + 1).map(|(_, op)| op),
            ),
            (Some(ParsedOp::Not), Some(ParsedOp::JumpIfFalse(_)))
        )
        .then_some((*keep_pc, keep_target))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_kept_false_arm_that_targets_negation_continuation() {
        let parsed = vec![
            (0, ParsedOp::LoadLocal(7)),
            (3, ParsedOp::JumpIfFalseKeep(20)),
            (8, ParsedOp::Pop),
            (20, ParsedOp::Not),
            (21, ParsedOp::JumpIfFalse(40)),
            (26, ParsedOp::Jump(0)),
            (40, ParsedOp::ReturnUndef),
        ];

        assert_eq!(
            negated_conjunction_keep_admission_gap(&parsed),
            Some((3, 20))
        );
    }
}
