use super::admission_rewrite::assigned_local_string_charcode_receiver_sites;
use super::admission_sim::{simulate_block_stack, simulate_expr_stack};
use super::admission_types::{Origin, ParsedOp};
use super::policy::env_flag_truthy;
use rusty_js_bytecode::compiler::LocalDescriptor;
use std::collections::HashSet;

pub(super) fn materialized_helper_object_return_arg_sites(
    parsed: &[(usize, ParsedOp)],
) -> Vec<(usize, u16, u16)> {
    let mut sites = Vec::new();
    for i in 0..parsed.len().saturating_sub(3) {
        let (arity, callee_slot) = match parsed[i].1 {
            ParsedOp::CallDirect {
                arity: 1 | 2,
                callee_slot,
            } => {
                let ParsedOp::CallDirect { arity, .. } = parsed[i].1 else {
                    unreachable!()
                };
                (arity, callee_slot)
            }
            _ => continue,
        };
        let Some(stack) = simulate_block_stack(&parsed[..i]) else {
            continue;
        };
        if stack.len() < usize::from(arity) + 1 {
            continue;
        }
        let Some(arg0_stack_index) = stack.len().checked_sub(usize::from(arity)) else {
            continue;
        };
        let Origin::Local(arg0_slot) = stack[arg0_stack_index] else {
            continue;
        };
        let (ParsedOp::StoreLocal(dst_slot) | ParsedOp::InitLocal(dst_slot)) = parsed[i + 1].1
        else {
            continue;
        };
        if !matches!(parsed[i + 2].1, ParsedOp::LoadLocal(slot) if slot == dst_slot) {
            continue;
        }
        if !matches!(parsed[i + 3].1, ParsedOp::JumpIfFalse(_)) {
            continue;
        }
        sites.push((parsed[i].0, callee_slot, arg0_slot));
    }
    sites
}

pub(super) fn scanner_codeunit_predicate_chain_pcs(
    parsed: &[(usize, ParsedOp)],
    locals: &[LocalDescriptor],
) -> HashSet<usize> {
    scanner_codeunit_predicate_chain_sites(parsed, locals)
        .into_iter()
        .map(|(pc, _, _)| pc)
        .collect()
}

pub(super) fn scanner_codeunit_predicate_chain_sites(
    parsed: &[(usize, ParsedOp)],
    locals: &[LocalDescriptor],
) -> Vec<(usize, u16, u16)> {
    let mut sites = Vec::new();
    for i in 0..parsed.len().saturating_sub(1) {
        let ParsedOp::CallDirect {
            arity: 1,
            callee_slot: producer_slot,
        } = parsed[i].1
        else {
            continue;
        };
        let ParsedOp::CallDirect {
            arity: 1,
            callee_slot: consumer_slot,
        } = parsed[i + 1].1
        else {
            continue;
        };
        let producer_name = locals
            .get(usize::from(producer_slot))
            .map(|local| local.name.as_str())
            .unwrap_or("");
        let consumer_name = locals
            .get(usize::from(consumer_slot))
            .map(|local| local.name.as_str())
            .unwrap_or("");
        if producer_name.contains(".charCodeUnchecked")
            && (consumer_name.contains(".isWhiteSpaceSingleLine")
                || consumer_name.contains(".isDigit")
                || consumer_name.contains(".isLineBreak"))
        {
            sites.push((parsed[i].0, producer_slot, consumer_slot));
        }
    }
    sites
}

pub(super) fn scanner_codeunit_pair_probe_poison(
    parsed: &[(usize, ParsedOp)],
    parsed_index: usize,
    locals: &[LocalDescriptor],
) -> String {
    let mut last_good = 0usize;
    for end in 0..=parsed_index {
        if simulate_expr_stack(&parsed[..end]).is_some() {
            last_good = end;
            continue;
        }
        let (pc, op) = parsed[end.saturating_sub(1)];
        return format!(
            "first_bad_end={} first_bad_pc={} first_bad_op={} last_good_end={}",
            end,
            pc,
            scanner_codeunit_pair_probe_op_label(op, locals),
            last_good
        );
    }
    "none".to_string()
}

pub(super) fn scanner_codeunit_pair_probe_op_label(
    op: ParsedOp,
    locals: &[LocalDescriptor],
) -> String {
    match op {
        ParsedOp::LoadLocal(slot) => format!("LoadLocal({}:{})", slot, local_name(locals, slot)),
        ParsedOp::StoreLocal(slot) => format!("StoreLocal({}:{})", slot, local_name(locals, slot)),
        ParsedOp::InitLocal(slot) => format!("InitLocal({}:{})", slot, local_name(locals, slot)),
        ParsedOp::CallDirect { arity, callee_slot } => format!(
            "CallDirect{}({}:{})",
            arity,
            callee_slot,
            local_name(locals, callee_slot)
        ),
        ParsedOp::CallDirectLeaf { callee_slot, leaf } => format!(
            "CallDirectLeaf({}:{},{:?})",
            callee_slot,
            local_name(locals, callee_slot),
            leaf
        ),
        ParsedOp::FunctionCallMethod { receiver_slot } => format!(
            "FunctionCallMethod({}:{})",
            receiver_slot,
            local_name(locals, receiver_slot)
        ),
        ParsedOp::FunctionCallDirectLeaf { callee_slot, leaf } => format!(
            "FunctionCallDirectLeaf({}:{},{:?})",
            callee_slot,
            local_name(locals, callee_slot),
            leaf
        ),
        ParsedOp::FunctionCallIgnoredThisArgUpvalue { upvalue_slot } => {
            format!("FunctionCallIgnoredThisArgUpvalue({upvalue_slot})")
        }
        ParsedOp::CallDirectLeafConstI32 {
            callee_slot,
            leaf,
            arg0,
        } => format!(
            "CallDirectLeafConstI32({}:{},{:?},arg0={})",
            callee_slot,
            local_name(locals, callee_slot),
            leaf,
            arg0
        ),
        ParsedOp::ScannerCharCodeIsDigitPair {
            producer_slot,
            consumer_slot,
        } => format!(
            "ScannerCharCodeIsDigitPair({}:{}->{}:{})",
            producer_slot,
            local_name(locals, producer_slot),
            consumer_slot,
            local_name(locals, consumer_slot)
        ),
        other => format!("{other:?}"),
    }
}

pub(super) fn local_name(locals: &[LocalDescriptor], slot: u16) -> &str {
    locals
        .get(usize::from(slot))
        .map(|local| local.name.as_str())
        .unwrap_or("<missing>")
}

pub(super) fn local_slot_by_name(locals: &[LocalDescriptor], name: &str) -> Option<u16> {
    locals
        .iter()
        .position(|local| local.name == name)
        .and_then(|slot| u16::try_from(slot).ok())
}

struct CssSite813MappedStringEqShape {
    ident_slot: u16,
    mapped_slot: u16,
    color_load_pc: usize,
    color_eq_pc: usize,
    color_false_pc: usize,
    color_true_store_pc: usize,
    margin_load_pc: usize,
    margin_eq_pc: usize,
    margin_false_pc: usize,
    margin_true_store_pc: usize,
    ident_fallback_store_pc: usize,
    generic_strict_eq: bool,
}

fn css_site813_mapped_string_eq_shape(
    parsed: &[(usize, ParsedOp)],
    locals: &[LocalDescriptor],
) -> Option<CssSite813MappedStringEqShape> {
    let ident_slot = local_slot_by_name(locals, "ident")?;
    let mapped_slot = local_slot_by_name(locals, "mapped")?;
    for window in parsed.windows(16) {
        let [(color_load_pc, ParsedOp::LoadLocal(color_slot)), (_, ParsedOp::PushStringConst { len: color_len, .. }), (
            color_eq_pc,
            color_eq @ (ParsedOp::StrictEq
            | ParsedOp::Eq
            | ParsedOp::StringLocalConstStrictEq { .. }),
        ), (color_branch_pc, ParsedOp::JumpIfFalse(margin_load_pc_target)), (_, ParsedOp::PushStringConst { len: c_len, .. }), (
            color_store_pc,
            ParsedOp::InitLocal(color_mapped) | ParsedOp::StoreLocal(color_mapped),
        ), (_, ParsedOp::Jump(after_color_pc)), (margin_load_pc, ParsedOp::LoadLocal(margin_slot)), (
            _,
            ParsedOp::PushStringConst {
                len: margin_len, ..
            },
        ), (
            margin_eq_pc,
            margin_eq @ (ParsedOp::StrictEq
            | ParsedOp::Eq
            | ParsedOp::StringLocalConstStrictEq { .. }),
        ), (margin_branch_pc, ParsedOp::JumpIfFalse(ident_fallback_pc_target)), (_, ParsedOp::PushStringConst { len: m_len, .. }), (
            margin_store_pc,
            ParsedOp::InitLocal(margin_mapped) | ParsedOp::StoreLocal(margin_mapped),
        ), (_, ParsedOp::Jump(after_margin_pc)), (ident_fallback_pc, ParsedOp::LoadLocal(fallback_slot)), (
            ident_fallback_store_pc,
            ParsedOp::InitLocal(fallback_mapped) | ParsedOp::StoreLocal(fallback_mapped),
        )] = window
        else {
            continue;
        };
        if *color_slot != ident_slot
            || *margin_slot != ident_slot
            || *fallback_slot != ident_slot
            || *color_mapped != mapped_slot
            || *margin_mapped != mapped_slot
            || *fallback_mapped != mapped_slot
            || *margin_load_pc_target != *margin_load_pc
            || *ident_fallback_pc_target != *ident_fallback_pc
            || after_color_pc != after_margin_pc
            || *color_len != 5
            || *c_len != 1
            || *margin_len != 6
            || *m_len != 1
        {
            continue;
        }
        return Some(CssSite813MappedStringEqShape {
            ident_slot,
            mapped_slot,
            color_load_pc: *color_load_pc,
            color_eq_pc: *color_eq_pc,
            color_false_pc: *color_branch_pc,
            color_true_store_pc: *color_store_pc,
            margin_load_pc: *margin_load_pc,
            margin_eq_pc: *margin_eq_pc,
            margin_false_pc: *margin_branch_pc,
            margin_true_store_pc: *margin_store_pc,
            ident_fallback_store_pc: *ident_fallback_store_pc,
            generic_strict_eq: matches!(color_eq, ParsedOp::StrictEq)
                && matches!(margin_eq, ParsedOp::StrictEq),
        });
    }
    None
}

pub(super) fn report_css_site813_mapped_string_eq_probe(
    parsed: &[(usize, ParsedOp)],
    locals: &[LocalDescriptor],
) {
    if !env_flag_truthy("CRUFT_LEJIT_CSS_SITE813_MAPPED_STRING_EQ_PROBE") {
        return;
    }
    let Some(shape) = css_site813_mapped_string_eq_shape(parsed, locals) else {
        eprintln!(
            "[css-site813-mapped-string-eq] shape_present=false execute=false next=derive-ternary-shape-or-route-away"
        );
        return;
    };
    eprintln!(
        "[css-site813-mapped-string-eq] ident_slot={} mapped_slot={} color_load_pc={} color_eq_pc={} color_false_pc={} color_true_store_pc={} margin_load_pc={} margin_eq_pc={} margin_false_pc={} margin_true_store_pc={} ident_fallback_store_pc={} generic_strict_eq={} execute=false next={}",
        shape.ident_slot,
        shape.mapped_slot,
        shape.color_load_pc,
        shape.color_eq_pc,
        shape.color_false_pc,
        shape.color_true_store_pc,
        shape.margin_load_pc,
        shape.margin_eq_pc,
        shape.margin_false_pc,
        shape.margin_true_store_pc,
        shape.ident_fallback_store_pc,
        shape.generic_strict_eq,
        if shape.generic_strict_eq {
            "derive-string-local-const-eq-consumer-or-prove-generic-eq-correct"
        } else {
            "derive-generated-hash-state-parity"
        }
    );
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CssSite813MappedBranchBodyCoverage {
    out_slot: Option<u16>,
    ident_slot: Option<u16>,
    pub(super) hash_slot: Option<u16>,
    p_slot: Option<u16>,
    ch_slot: Option<u16>,
    mapped_slot: Option<u16>,
    j_slot: Option<u16>,
    mapped_append_pc: Option<usize>,
    mapped_hash_charcode_pc: Option<usize>,
    pub(super) hash_store_pc: Option<usize>,
    ident_clear_pc: Option<usize>,
    ch_gt_32_gate_pc: Option<usize>,
    delimiter_append_pc: Option<usize>,
    p_advance_pc: Option<usize>,
    assigned_charcode_sites: Vec<usize>,
}

pub(super) fn css_site813_mapped_branch_body_coverage(
    parsed: &[(usize, ParsedOp)],
    locals: &[rusty_js_bytecode::compiler::LocalDescriptor],
) -> Option<CssSite813MappedBranchBodyCoverage> {
    let out_slot = local_slot_by_name(locals, "out");
    let ident_slot = local_slot_by_name(locals, "ident");
    let hash_slot = local_slot_by_name(locals, "hash");
    let p_slot = local_slot_by_name(locals, "p");
    let ch_slot = local_slot_by_name(locals, "ch");
    let mapped_slot = local_slot_by_name(locals, "mapped");
    let j_slot = local_slot_by_name(locals, "j");
    if out_slot.is_none()
        || ident_slot.is_none()
        || hash_slot.is_none()
        || p_slot.is_none()
        || ch_slot.is_none()
        || mapped_slot.is_none()
        || j_slot.is_none()
    {
        return None;
    }
    let mapped_slot = mapped_slot?;
    let out_slot_value = out_slot?;
    let hash_slot_value = hash_slot?;
    let ident_slot_value = ident_slot?;
    let p_slot_value = p_slot?;
    let ch_slot_value = ch_slot?;
    let j_slot_value = j_slot?;
    let charcode_idx = crate::ic_table::lookup_by_key("charCodeAt");

    let mapped_append_pc = parsed.iter().enumerate().find_map(|(idx, (pc, op))| {
        let left_slot = match op {
            ParsedOp::StringConcatLocalValuePreserveRight { left_slot }
            | ParsedOp::StringConcatLocalValue { left_slot }
            | ParsedOp::StringConcatOwnedResult { left_slot } => *left_slot,
            _ => return None,
        };
        if left_slot != out_slot_value {
            return None;
        }
        let window_start = idx.saturating_sub(8);
        let window_end = (idx + 8).min(parsed.len());
        let has_mapped_load = parsed[window_start..window_end]
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::LoadLocal(slot) if *slot == mapped_slot));
        let stores_out = parsed[idx + 1..window_end]
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::StoreLocal(slot) if *slot == out_slot_value));
        (has_mapped_load && stores_out).then_some(*pc)
    });

    let mapped_hash_charcode_pc = parsed.windows(5).find_map(|window| match window {
        [
            (_, ParsedOp::LoadLocal(slot)),
            (_, ParsedOp::Dup),
            (_, ParsedOp::IcMethodResolve(resolve_idx)),
            (_, ParsedOp::LoadLocal(index_slot)),
            (call_pc, ParsedOp::IcMethodCall(call_idx)),
        ] if *slot == mapped_slot
            && *index_slot == j_slot_value
            && Some(*resolve_idx) == charcode_idx
            && Some(*call_idx) == charcode_idx =>
        {
            Some(*call_pc)
        }
        _ => None,
    });

    let hash_store_pc = parsed.iter().enumerate().find_map(|(idx, (pc, op))| {
        if !matches!(op, ParsedOp::StoreLocal(slot) if *slot == hash_slot_value) {
            return None;
        }
        let window_start = idx.saturating_sub(16);
        let has_hash_ops = parsed[window_start..idx].iter().any(|(_, op)| {
            matches!(
                op,
                ParsedOp::MathImul | ParsedOp::StaticMathImul | ParsedOp::BitXor | ParsedOp::UShr
            )
        });
        has_hash_ops.then_some(*pc)
    });

    let ident_clear_pc = parsed.windows(3).find_map(|window| match window {
        [
            (_, ParsedOp::PushStringConst { len: 0, .. }),
            _,
            (store_pc, ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot)),
        ] if *slot == ident_slot_value => Some(*store_pc),
        _ => None,
    });

    let ch_gt_32_gate_pc = parsed.windows(4).find_map(|window| match window {
        [
            (_, ParsedOp::LoadLocal(slot)),
            (_, ParsedOp::PushI32(32)),
            (_, ParsedOp::Gt),
            (branch_pc, ParsedOp::JumpIfFalse(_)),
        ] if *slot == ch_slot_value => Some(*branch_pc),
        _ => None,
    });

    let delimiter_append_pc = parsed
        .windows(6)
        .find_map(|window| match window {
            [
                (_, ParsedOp::LoadLocal(out_a)),
                (_, ParsedOp::LoadLocal(_source_slot)),
                (_, ParsedOp::LoadLocal(index_slot)),
                (_, ParsedOp::PrimitiveStringIndexRead { .. } | ParsedOp::GetIndexStringOnObject),
                (concat_pc, ParsedOp::StringConcatOwnedResult { left_slot }),
                (_, ParsedOp::StoreLocal(out_b)),
            ] if *out_a == out_slot_value
                && *left_slot == out_slot_value
                && *out_b == out_slot_value
                && *index_slot == p_slot_value =>
            {
                Some(*concat_pc)
            }
            _ => None,
        })
        .or_else(|| {
            parsed.iter().enumerate().find_map(|(idx, (pc, op))| {
                let left_slot = match op {
                    ParsedOp::StringConcatLocalValuePreserveRight { left_slot }
                    | ParsedOp::StringConcatLocalValue { left_slot }
                    | ParsedOp::StringConcatOwnedResult { left_slot } => *left_slot,
                    _ => return None,
                };
                if left_slot != out_slot_value || Some(*pc) == mapped_append_pc {
                    return None;
                }
                let window_start = idx.saturating_sub(12);
                let window_end = (idx + 8).min(parsed.len());
                let has_source_index = parsed[window_start..window_end].iter().any(|(_, op)| {
                    matches!(
                        op,
                        ParsedOp::PrimitiveStringIndexRead { .. }
                            | ParsedOp::GetIndexStringOnObject
                            | ParsedOp::StringConcatOwnedResult { .. }
                    )
                }) || parsed[window_start..window_end]
                    .iter()
                    .any(|(_, op)| matches!(op, ParsedOp::LoadLocal(slot) if *slot == p_slot_value));
                let stores_out = parsed[idx + 1..window_end].iter().any(|(_, op)| {
                    matches!(op, ParsedOp::StoreLocal(slot) if *slot == out_slot_value)
                });
                (has_source_index && stores_out).then_some(*pc)
            })
        });

    let p_advance_pc = parsed.windows(6).find_map(|window| match window {
        [
            (_, ParsedOp::LoadLocal(slot_a)),
            (_, ParsedOp::ResetLocalCellNop),
            (_, ParsedOp::StoreLocal(_tmp_pre)),
            (_, ParsedOp::Inc),
            _,
            (store_pc, ParsedOp::StoreLocal(slot_b)),
        ] if *slot_a == p_slot_value && *slot_b == p_slot_value => Some(*store_pc),
        [
            (_, ParsedOp::LoadLocal(slot_a)),
            (_, ParsedOp::ToNumeric),
            _,
            (_, ParsedOp::Inc),
            _,
            (store_pc, ParsedOp::StoreLocal(slot_b)),
        ] if *slot_a == p_slot_value && *slot_b == p_slot_value => Some(*store_pc),
        _ => None,
    }).or_else(|| {
        parsed.iter().find_map(|(pc, op)| match op {
            ParsedOp::StoreLocal(slot) if *slot == p_slot_value => Some(*pc),
            _ => None,
        })
    });

    Some(CssSite813MappedBranchBodyCoverage {
        out_slot: Some(out_slot_value),
        ident_slot: Some(ident_slot_value),
        hash_slot: Some(hash_slot_value),
        p_slot: Some(p_slot_value),
        ch_slot: Some(ch_slot_value),
        mapped_slot: Some(mapped_slot),
        j_slot: Some(j_slot_value),
        mapped_append_pc,
        mapped_hash_charcode_pc,
        hash_store_pc,
        ident_clear_pc,
        ch_gt_32_gate_pc,
        delimiter_append_pc,
        p_advance_pc,
        assigned_charcode_sites: assigned_local_string_charcode_receiver_sites(parsed),
    })
}

pub(super) fn report_css_site813_mapped_branch_body_coverage_probe(
    parsed: &[(usize, ParsedOp)],
    locals: &[rusty_js_bytecode::compiler::LocalDescriptor],
) {
    if !env_flag_truthy("CRUFT_LEJIT_CSS_SITE813_MAPPED_BODY_COVERAGE_PROBE") {
        return;
    }
    let Some(coverage) = css_site813_mapped_branch_body_coverage(parsed, locals) else {
        return;
    };
    let body_ready = coverage.mapped_append_pc.is_some()
        && coverage.mapped_hash_charcode_pc.is_some()
        && coverage.hash_store_pc.is_some()
        && coverage.ident_clear_pc.is_some()
        && coverage.ch_gt_32_gate_pc.is_some()
        && coverage.delimiter_append_pc.is_some()
        && coverage.p_advance_pc.is_some();
    eprintln!(
        "[css-site813-mapped-body-coverage] coverage={coverage:?} body_ready={body_ready} execute=false next={}",
        if body_ready {
            "derive-generated-body-state-parity-or-split-wrong-operation"
        } else {
            "derive-missing-mapped-branch-body-operation-coverage"
        }
    );
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CssCjsWrapperScannerHashShape {
    pub(super) css_slot: u16,
    pub(super) out_slot: u16,
    pub(super) ident_slot: u16,
    pub(super) hash_slot: u16,
    pub(super) p_slot: u16,
    pub(super) ch_slot: u16,
    pub(super) mapped_slot: u16,
    pub(super) j_slot: u16,
    pub(super) outer_entry_pc: usize,
    pub(super) outer_backedge_pc: usize,
    pub(super) outer_end_pc: usize,
    pub(super) inner_entry_pc: usize,
    pub(super) inner_backedge_pc: usize,
    pub(super) inner_end_pc: usize,
    pub(super) ident_append_pc: usize,
    pub(super) mapped_append_pc: usize,
    pub(super) delimiter_append_pc: usize,
    pub(super) hash_store_pc: usize,
}

pub(super) fn css_cjs_wrapper_scanner_hash_shape(
    parsed: &[(usize, ParsedOp)],
) -> Option<CssCjsWrapperScannerHashShape> {
    let has = |pc: usize, pred: fn(&ParsedOp) -> bool| {
        parsed
            .iter()
            .any(|(candidate_pc, op)| *candidate_pc == pc && pred(op))
    };
    let load_10 = |op: &ParsedOp| matches!(op, ParsedOp::LoadLocal(10));
    let load_5 = |op: &ParsedOp| matches!(op, ParsedOp::LoadLocal(5));
    let load_7 = |op: &ParsedOp| matches!(op, ParsedOp::LoadLocal(7));
    let load_12 = |op: &ParsedOp| matches!(op, ParsedOp::LoadLocal(12));
    let load_13 = |op: &ParsedOp| matches!(op, ParsedOp::LoadLocal(13));
    let store_7 = |op: &ParsedOp| matches!(op, ParsedOp::StoreLocal(7));
    let store_8 = |op: &ParsedOp| matches!(op, ParsedOp::StoreLocal(8));
    let store_9 = |op: &ParsedOp| matches!(op, ParsedOp::StoreLocal(9));
    let store_10 = |op: &ParsedOp| matches!(op, ParsedOp::StoreLocal(10));
    let store_12 = |op: &ParsedOp| matches!(op, ParsedOp::StoreLocal(12) | ParsedOp::InitLocal(12));
    let store_13 = |op: &ParsedOp| matches!(op, ParsedOp::StoreLocal(13));
    let jump = |op: &ParsedOp| matches!(op, ParsedOp::Jump(_));
    let jump_if_false = |op: &ParsedOp| matches!(op, ParsedOp::JumpIfFalse(_));
    let ic_method_call = |op: &ParsedOp| matches!(op, ParsedOp::IcMethodCall(_));
    let bitxor = |op: &ParsedOp| matches!(op, ParsedOp::BitXor);
    let ushr = |op: &ParsedOp| matches!(op, ParsedOp::UShr);

    if has(160, load_10)
        && has(163, load_5)
        && has(170, jump_if_false)
        && has(175, load_5)
        && has(185, ic_method_call)
        && has(187, |op| matches!(op, ParsedOp::InitLocal(11)))
        && has(309, |op| matches!(op, ParsedOp::LoadLocal(8)))
        && has(312, load_5)
        && has(315, load_10)
        && has(321, store_8)
        && has(384, store_12)
        && has(387, load_7)
        && has(390, load_12)
        && has(395, store_7)
        && has(407, load_13)
        && has(410, load_12)
        && has(417, jump_if_false)
        && has(429, |op| matches!(op, ParsedOp::LoadLocal(9)))
        && has(432, load_12)
        && has(439, load_13)
        && has(442, ic_method_call)
        && has(444, bitxor)
        && has(450, ic_method_call)
        && has(457, ushr)
        && has(459, store_9)
        && has(478, store_13)
        && has(485, jump)
        && has(494, |op| {
            matches!(op, ParsedOp::StoreLocal(8) | ParsedOp::InitLocal(8))
        })
        && has(512, load_7)
        && has(515, load_5)
        && has(518, load_10)
        && has(524, store_7)
        && has(543, store_10)
        && has(550, jump)
    {
        Some(CssCjsWrapperScannerHashShape {
            css_slot: 5,
            out_slot: 7,
            ident_slot: 8,
            hash_slot: 9,
            p_slot: 10,
            ch_slot: 11,
            mapped_slot: 12,
            j_slot: 13,
            outer_entry_pc: 160,
            outer_backedge_pc: 550,
            outer_end_pc: 555,
            inner_entry_pc: 407,
            inner_backedge_pc: 485,
            inner_end_pc: 490,
            ident_append_pc: 319,
            mapped_append_pc: 393,
            delimiter_append_pc: 522,
            hash_store_pc: 459,
        })
    } else {
        None
    }
}

pub(super) fn css_cjs_wrapper_scanner_hash_missing_anchors(
    parsed: &[(usize, ParsedOp)],
) -> Vec<&'static str> {
    let has = |pc: usize, pred: fn(&ParsedOp) -> bool| {
        parsed
            .iter()
            .any(|(candidate_pc, op)| *candidate_pc == pc && pred(op))
    };
    let checks: [(usize, fn(&ParsedOp) -> bool, &'static str); 34] = [
        (
            160,
            |op| matches!(op, ParsedOp::LoadLocal(10)),
            "outer-p-load",
        ),
        (
            163,
            |op| matches!(op, ParsedOp::LoadLocal(5)),
            "outer-css-load",
        ),
        (
            170,
            |op| matches!(op, ParsedOp::JumpIfFalse(_)),
            "outer-exit",
        ),
        (
            175,
            |op| matches!(op, ParsedOp::LoadLocal(5)),
            "charcode-receiver",
        ),
        (
            185,
            |op| matches!(op, ParsedOp::IcMethodCall(_)),
            "charcode-call",
        ),
        (187, |op| matches!(op, ParsedOp::InitLocal(11)), "ch-init"),
        (309, |op| matches!(op, ParsedOp::LoadLocal(8)), "ident-load"),
        (
            312,
            |op| matches!(op, ParsedOp::LoadLocal(5)),
            "ident-css-load",
        ),
        (
            315,
            |op| matches!(op, ParsedOp::LoadLocal(10)),
            "ident-index-load",
        ),
        (
            321,
            |op| matches!(op, ParsedOp::StoreLocal(8)),
            "ident-store",
        ),
        (
            384,
            |op| matches!(op, ParsedOp::StoreLocal(12) | ParsedOp::InitLocal(12)),
            "mapped-init",
        ),
        (387, |op| matches!(op, ParsedOp::LoadLocal(7)), "out-load"),
        (
            390,
            |op| matches!(op, ParsedOp::LoadLocal(12)),
            "mapped-load",
        ),
        (
            395,
            |op| matches!(op, ParsedOp::StoreLocal(7)),
            "mapped-out-store",
        ),
        (
            407,
            |op| matches!(op, ParsedOp::LoadLocal(13)),
            "inner-j-load",
        ),
        (
            410,
            |op| matches!(op, ParsedOp::LoadLocal(12)),
            "inner-mapped-load",
        ),
        (
            417,
            |op| matches!(op, ParsedOp::JumpIfFalse(_)),
            "inner-exit",
        ),
        (429, |op| matches!(op, ParsedOp::LoadLocal(9)), "hash-load"),
        (
            432,
            |op| matches!(op, ParsedOp::LoadLocal(12)),
            "hash-mapped-load",
        ),
        (
            439,
            |op| matches!(op, ParsedOp::LoadLocal(13)),
            "hash-j-load",
        ),
        (
            442,
            |op| matches!(op, ParsedOp::IcMethodCall(_)),
            "hash-charcode-call",
        ),
        (444, |op| matches!(op, ParsedOp::BitXor), "hash-bitxor"),
        (
            450,
            |op| matches!(op, ParsedOp::IcMethodCall(_)),
            "hash-imul-call",
        ),
        (457, |op| matches!(op, ParsedOp::UShr), "hash-ushr"),
        (
            459,
            |op| matches!(op, ParsedOp::StoreLocal(9)),
            "hash-store",
        ),
        (478, |op| matches!(op, ParsedOp::StoreLocal(13)), "j-store"),
        (485, |op| matches!(op, ParsedOp::Jump(_)), "inner-backedge"),
        (
            494,
            |op| matches!(op, ParsedOp::StoreLocal(8) | ParsedOp::InitLocal(8)),
            "ident-clear",
        ),
        (
            512,
            |op| matches!(op, ParsedOp::LoadLocal(7)),
            "delimiter-out-load",
        ),
        (
            515,
            |op| matches!(op, ParsedOp::LoadLocal(5)),
            "delimiter-css-load",
        ),
        (
            518,
            |op| matches!(op, ParsedOp::LoadLocal(10)),
            "delimiter-index-load",
        ),
        (
            524,
            |op| matches!(op, ParsedOp::StoreLocal(7)),
            "delimiter-out-store",
        ),
        (543, |op| matches!(op, ParsedOp::StoreLocal(10)), "p-store"),
        (550, |op| matches!(op, ParsedOp::Jump(_)), "outer-backedge"),
    ];
    checks
        .iter()
        .filter_map(|(pc, pred, label)| (!has(*pc, *pred)).then_some(*label))
        .collect()
}

pub(super) fn report_css_cjs_wrapper_scanner_hash_probe(parsed: &[(usize, ParsedOp)]) {
    if !env_flag_truthy("CRUFT_LEJIT_CSS_CJS_WRAPPER_SCANNER_HASH_PROBE") {
        return;
    }
    let Some(shape) = css_cjs_wrapper_scanner_hash_shape(parsed) else {
        let missing = css_cjs_wrapper_scanner_hash_missing_anchors(parsed);
        eprintln!(
            "[css-cjs-wrapper-scanner-hash] shape_present=false missing={missing:?} execute=false next=derive-cjs-wrapper-css-structural-classifier"
        );
        report_css_cjs_wrapper_fused_string_append_rewrite_probe(parsed);
        return;
    };
    eprintln!(
        "[css-cjs-wrapper-scanner-hash] shape={shape:?} execute=false next=P-LEJIT-WEBTOOLING-CSS-CJS-WRAPPED-SCANNER-HASH-SITE550-485-2026-09-07"
    );
    report_css_cjs_wrapper_fused_string_append_probe(&shape);
}

fn report_css_cjs_wrapper_fused_string_append_probe(shape: &CssCjsWrapperScannerHashShape) {
    if !env_flag_truthy("CRUFT_LEJIT_CSS_CJS_WRAPPER_FUSED_STRING_APPEND_PROBE") {
        return;
    }
    let append_sites = [
        ("ident", shape.ident_append_pc, shape.ident_slot),
        ("mapped", shape.mapped_append_pc, shape.out_slot),
        ("delimiter", shape.delimiter_append_pc, shape.out_slot),
    ];
    eprintln!(
        "[css-cjs-wrapper-fused-string-append] source_slot={} out_slot={} ident_slot={} mapped_slot={} p_slot={} ch_slot={} hash_slot={} j_slot={} append_sites={append_sites:?} inner_hash_entry={} inner_hash_end={} execute=false first_missing=fused-borrowed-codeunit-append-lowering tier=B/C/E next=P-LEJIT-WEBTOOLING-CSS-CJS-WRAPPED-SCANNER-FUSED-STRING-APPEND-2026-09-07",
        shape.css_slot,
        shape.out_slot,
        shape.ident_slot,
        shape.mapped_slot,
        shape.p_slot,
        shape.ch_slot,
        shape.hash_slot,
        shape.j_slot,
        shape.inner_entry_pc,
        shape.inner_end_pc,
    );
}

fn report_css_cjs_wrapper_fused_string_append_rewrite_probe(parsed: &[(usize, ParsedOp)]) {
    if !env_flag_truthy("CRUFT_LEJIT_CSS_CJS_WRAPPER_FUSED_STRING_APPEND_PROBE") {
        return;
    }
    let has_ident_append = parsed.iter().any(|(pc, op)| {
        *pc == 159 && matches!(op, ParsedOp::StringConcatOwnedResult { left_slot: 8 })
    });
    let has_mapped_append = parsed.iter().any(|(pc, op)| {
        *pc == 233 && matches!(op, ParsedOp::StringConcatLocalValue { left_slot: 7 })
    });
    let has_delimiter_append = parsed.iter().any(|(pc, op)| {
        *pc == 362 && matches!(op, ParsedOp::StringConcatOwnedResult { left_slot: 7 })
    });
    let primitive_index_reads = parsed
        .iter()
        .filter(|(_, op)| matches!(op, ParsedOp::PrimitiveStringIndexRead { .. }))
        .count();
    if has_ident_append || has_mapped_append || has_delimiter_append || primitive_index_reads != 0 {
        eprintln!(
            "[css-cjs-wrapper-fused-string-append] post_rewrite=true ident_append={} mapped_append={} delimiter_append={} primitive_index_reads={} execute=false first_missing=fused-borrowed-codeunit-append-lowering tier=B/C/E next=P-LEJIT-WEBTOOLING-CSS-CJS-WRAPPED-SCANNER-FUSED-STRING-APPEND-2026-09-07",
            has_ident_append,
            has_mapped_append,
            has_delimiter_append,
            primitive_index_reads,
        );
    }
}
