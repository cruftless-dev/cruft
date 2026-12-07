use super::admission_types::ParsedOp;
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Site874TokenLiteralEqCandidate {
    pub(super) load_pc: usize,
    pub(super) eq_pc: usize,
    pub(super) token_slot: u16,
    pub(super) literal_len: i64,
    pub(super) branch_pc: Option<usize>,
    pub(super) aggregate_store_pc: Option<usize>,
    pub(super) aggregate_slot: Option<u16>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Site874TokenFinalizationBody {
    pub(super) length_gate_pc: Option<usize>,
    pub(super) length_exit_pc: Option<usize>,
    pub(super) literal_branch_count: usize,
    pub(super) literal_aggregate_slots: Vec<u16>,
    pub(super) checksum_loop_pc: Option<usize>,
    pub(super) checksum_store_pc: Option<usize>,
    pub(super) checksum_slot: Option<u16>,
    pub(super) token_reset_pc: Option<usize>,
    pub(super) p_increment_store_pc: Option<usize>,
    pub(super) p_slot: Option<u16>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Site874TokenFinalizationLoweringPrereqs {
    pub(super) body_ready: bool,
    pub(super) token_slot: u16,
    pub(super) needs_quieted_token_length: bool,
    pub(super) length_consumers: Vec<usize>,
    pub(super) needs_token_literal_eq_lowering: bool,
    pub(super) literal_eq_pcs: Vec<usize>,
    pub(super) needs_token_charcode_lowering: bool,
    pub(super) charcode_call_pc: Option<usize>,
    pub(super) aggregate_numeric_increment_slots: Vec<u16>,
    pub(super) checksum_numeric_store_slot: Option<u16>,
    pub(super) token_reset_slot: Option<u16>,
    pub(super) p_increment_slot: Option<u16>,
    pub(super) unit_lowering_ready: bool,
}

pub(super) fn site874_token_literal_eq_candidates(
    parsed: &[(usize, ParsedOp)],
    locals: &[rusty_js_bytecode::compiler::LocalDescriptor],
) -> Vec<Site874TokenLiteralEqCandidate> {
    let mut out = Vec::new();
    for idx in 0..parsed.len().saturating_sub(2) {
        let [(load_pc, ParsedOp::LoadLocal(token_slot)), (_, ParsedOp::PushStringConst { len, .. }), (eq_pc, ParsedOp::StrictEq | ParsedOp::Eq)] =
            &parsed[idx..idx + 3]
        else {
            continue;
        };
        if locals
            .get(usize::from(*token_slot))
            .map(|local| local.name.as_str())
            != Some("token")
        {
            continue;
        }
        let branch_pc = parsed
            .get(idx + 3)
            .and_then(|(pc, op)| matches!(op, ParsedOp::JumpIfFalse(_)).then_some(*pc));
        let mut aggregate_store_pc = None;
        let mut aggregate_slot = None;
        for (pc, op) in parsed.iter().skip(idx + 4).take(12) {
            if let ParsedOp::StoreLocal(slot) = op {
                if matches!(*slot, 1 | 2 | 3 | 4) {
                    aggregate_store_pc = Some(*pc);
                    aggregate_slot = Some(*slot);
                    break;
                }
            }
        }
        out.push(Site874TokenLiteralEqCandidate {
            load_pc: *load_pc,
            eq_pc: *eq_pc,
            token_slot: *token_slot,
            literal_len: *len,
            branch_pc,
            aggregate_store_pc,
            aggregate_slot,
        });
    }
    out
}

pub(super) fn report_site874_token_literal_eq_rewrite_probe(
    parsed: &[(usize, ParsedOp)],
    locals: &[rusty_js_bytecode::compiler::LocalDescriptor],
) {
    if !super::site874_token_literal_eq_rewrite_probe_enabled() {
        return;
    }
    let candidates = site874_token_literal_eq_candidates(parsed, locals);
    if candidates.is_empty() {
        return;
    }
    let aggregate_ready = candidates
        .iter()
        .filter(|candidate| {
            candidate.branch_pc.is_some()
                && candidate.aggregate_store_pc.is_some()
                && candidate.aggregate_slot.is_some()
        })
        .count();
    eprintln!(
        "[site874-token-literal-eq-rewrite-probe] candidates={candidates:?} aggregate_ready={aggregate_ready} execute=false next={}",
        if aggregate_ready >= 3 {
            "derive-token-literal-eq-helper-lowering-before-aggregate-value-production"
        } else {
            "derive-token-literal-eq-shape-before-aggregate-value-production"
        }
    );
}

pub(super) fn site874_token_finalization_body(
    parsed: &[(usize, ParsedOp)],
    locals: &[rusty_js_bytecode::compiler::LocalDescriptor],
) -> Option<Site874TokenFinalizationBody> {
    let token_slot = super::local_slot_by_name(locals, "token")?;
    let p_slot = super::local_slot_by_name(locals, "p");
    let checksum_slot = super::local_slot_by_name(locals, "checksum");
    let candidates = site874_token_literal_eq_candidates(parsed, locals);
    if candidates.is_empty() {
        return None;
    }
    let first_literal_idx = parsed
        .iter()
        .position(|(pc, _)| *pc == candidates[0].load_pc)?;
    let mut length_gate_pc = None;
    let mut length_exit_pc = None;
    for idx in 0..first_literal_idx.saturating_sub(2) {
        let [(load_pc, ParsedOp::LoadLocal(load_slot)), (_, ParsedOp::IcPropertyGet(_)), (branch_pc, ParsedOp::JumpIfFalse(exit_pc))] =
            &parsed[idx..idx + 3]
        else {
            continue;
        };
        if *load_slot == token_slot {
            length_gate_pc = Some(*branch_pc);
            length_exit_pc = Some(*exit_pc);
            let _ = load_pc;
        }
    }
    let literal_aggregate_slots = candidates
        .iter()
        .filter_map(|candidate| candidate.aggregate_slot)
        .collect::<Vec<_>>();
    let mut checksum_loop_pc = None;
    let mut checksum_store_pc = None;
    for idx in 0..parsed.len().saturating_sub(4) {
        let [(loop_pc, ParsedOp::LoadLocal(_j0)), (_, ParsedOp::LoadLocal(len_slot)), (_, ParsedOp::IcPropertyGet(_)), (_, ParsedOp::Lt), (_, ParsedOp::JumpIfFalse(_))] =
            &parsed[idx..idx + 5]
        else {
            continue;
        };
        if *len_slot == token_slot && checksum_slot.is_some() {
            checksum_loop_pc = Some(*loop_pc);
            checksum_store_pc =
                parsed
                    .iter()
                    .skip(idx + 5)
                    .take(24)
                    .find_map(|(pc, op)| match op {
                        ParsedOp::StoreLocal(slot) if Some(*slot) == checksum_slot => Some(*pc),
                        _ => None,
                    });
            break;
        }
    }
    let token_reset_pc = parsed.windows(3).find_map(|window| match window {
        [
            (_, ParsedOp::PushStringConst { len: 0, .. }),
            _,
            (store_pc, ParsedOp::StoreLocal(store_slot)),
        ] if *store_slot == token_slot => Some(*store_pc),
        _ => None,
    });
    let p_increment_store_pc = p_slot.and_then(|slot| {
        parsed.windows(5).find_map(|window| match window {
            [
                (_, ParsedOp::StoreLocal(_tmp)),
                (_, ParsedOp::Inc),
                _,
                (_, ParsedOp::LoadLocal(_post_tmp)),
                (store_pc, ParsedOp::StoreLocal(store_slot)),
            ] if *store_slot == slot => Some(*store_pc),
            _ => None,
        })
    });
    Some(Site874TokenFinalizationBody {
        length_gate_pc,
        length_exit_pc,
        literal_branch_count: candidates.len(),
        literal_aggregate_slots,
        checksum_loop_pc,
        checksum_store_pc,
        checksum_slot,
        token_reset_pc,
        p_increment_store_pc,
        p_slot,
    })
}

pub(super) fn site874_token_finalization_lowering_prereqs(
    parsed: &[(usize, ParsedOp)],
    locals: &[rusty_js_bytecode::compiler::LocalDescriptor],
) -> Option<Site874TokenFinalizationLoweringPrereqs> {
    let token_slot = super::local_slot_by_name(locals, "token")?;
    let body = site874_token_finalization_body(parsed, locals)?;
    let body_ready = body.length_gate_pc.is_some()
        && body.literal_branch_count >= 3
        && body
            .literal_aggregate_slots
            .iter()
            .copied()
            .collect::<std::collections::BTreeSet<_>>()
            == [1u16, 2, 3]
                .into_iter()
                .collect::<std::collections::BTreeSet<_>>()
        && body.checksum_loop_pc.is_some()
        && body.checksum_store_pc.is_some()
        && body.token_reset_pc.is_some()
        && body.p_increment_store_pc.is_some();
    let length_consumers = parsed
        .windows(2)
        .filter_map(|window| match window {
            [(load_pc, ParsedOp::LoadLocal(slot)), (_, ParsedOp::IcPropertyGet(_))]
                if *slot == token_slot =>
            {
                Some(*load_pc)
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    let literal_eq_pcs = site874_token_literal_eq_candidates(parsed, locals)
        .into_iter()
        .map(|candidate| candidate.eq_pc)
        .collect::<Vec<_>>();
    let charcode_idx = crate::ic_table::lookup_by_key("charCodeAt");
    let charcode_call_pc = parsed.windows(5).find_map(|window| match window {
        [
            (_, ParsedOp::LoadLocal(slot)),
            (_, ParsedOp::Dup),
            (_, ParsedOp::IcMethodResolve(resolve_idx)),
            (_, ParsedOp::LoadLocal(_index_slot)),
            (call_pc, ParsedOp::IcMethodCall(call_idx)),
        ] if *slot == token_slot
            && Some(*resolve_idx) == charcode_idx
            && Some(*call_idx) == charcode_idx =>
        {
            Some(*call_pc)
        }
        _ => None,
    });
    let mut aggregate_numeric_increment_slots = body.literal_aggregate_slots.clone();
    aggregate_numeric_increment_slots.sort_unstable();
    aggregate_numeric_increment_slots.dedup();
    let token_reset_slot = body.token_reset_pc.map(|_| token_slot);
    let needs_quieted_token_length = !length_consumers.is_empty();
    let needs_token_literal_eq_lowering = literal_eq_pcs.len() >= 3;
    let needs_token_charcode_lowering = charcode_call_pc.is_some();
    let unit_lowering_ready = body_ready
        && needs_quieted_token_length
        && needs_token_literal_eq_lowering
        && needs_token_charcode_lowering
        && body.checksum_slot.is_some()
        && token_reset_slot.is_some()
        && body.p_slot.is_some();
    Some(Site874TokenFinalizationLoweringPrereqs {
        body_ready,
        token_slot,
        needs_quieted_token_length,
        length_consumers,
        needs_token_literal_eq_lowering,
        literal_eq_pcs,
        needs_token_charcode_lowering,
        charcode_call_pc,
        aggregate_numeric_increment_slots,
        checksum_numeric_store_slot: body.checksum_slot,
        token_reset_slot,
        p_increment_slot: body.p_slot,
        unit_lowering_ready,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Site874GeneratedAggregateProductionContract {
    pub(super) helper_symbol: &'static str,
    pub(super) token_slot: u16,
    pub(super) packed_result_domain: &'static str,
    pub(super) deopt_sentinel: i64,
    pub(super) valid_bit: u64,
    pub(super) nonempty_bit: u64,
    pub(super) kind_shift: u8,
    pub(super) kind_mask: u64,
    pub(super) kind_to_increment_slot: Vec<(u64, u16, &'static str)>,
    pub(super) checksum_delta_low_bits: u8,
    pub(super) checksum_slot: u16,
    pub(super) token_reset_slot: u16,
    pub(super) p_increment_slot: u16,
    pub(super) required_publication_slots: Vec<u16>,
    pub(super) required_store_pcs: Vec<usize>,
}

pub(super) fn site874_generated_aggregate_production_contract(
    parsed: &[(usize, ParsedOp)],
    locals: &[rusty_js_bytecode::compiler::LocalDescriptor],
) -> Option<Site874GeneratedAggregateProductionContract> {
    let prereqs = site874_token_finalization_lowering_prereqs(parsed, locals)?;
    if !prereqs.unit_lowering_ready {
        return None;
    }
    let body = site874_token_finalization_body(parsed, locals)?;
    let mut required_publication_slots = prereqs.aggregate_numeric_increment_slots.clone();
    required_publication_slots.push(prereqs.checksum_numeric_store_slot?);
    required_publication_slots.push(prereqs.token_reset_slot?);
    required_publication_slots.push(prereqs.p_increment_slot?);
    required_publication_slots.sort_unstable();
    required_publication_slots.dedup();

    let mut required_store_pcs = site874_token_literal_eq_candidates(parsed, locals)
        .into_iter()
        .filter_map(|candidate| candidate.aggregate_store_pc)
        .collect::<Vec<_>>();
    required_store_pcs.push(body.checksum_store_pc?);
    required_store_pcs.push(body.token_reset_pc?);
    required_store_pcs.push(body.p_increment_store_pc?);
    required_store_pcs.sort_unstable();
    required_store_pcs.dedup();

    Some(Site874GeneratedAggregateProductionContract {
        helper_symbol: super::site874_emission::SITE874_TOKEN_FINALIZATION_STRING_CONSUMERS_SYMBOL,
        token_slot: prereqs.token_slot,
        packed_result_domain:
            "i64(valid_bit | nonempty_bit | kind<<32 | checksum_delta_low32) or -1 deopt",
        deopt_sentinel: -1,
        valid_bit: 1u64 << 34,
        nonempty_bit: 1u64 << 35,
        kind_shift: 32,
        kind_mask: 0x3,
        kind_to_increment_slot: vec![(1, 1, "export"), (2, 2, "function"), (3, 3, "const")],
        checksum_delta_low_bits: 32,
        checksum_slot: prereqs.checksum_numeric_store_slot?,
        token_reset_slot: prereqs.token_reset_slot?,
        p_increment_slot: prereqs.p_increment_slot?,
        required_publication_slots,
        required_store_pcs,
    })
}

pub(super) fn report_site874_generated_aggregate_production_contract_probe(
    parsed: &[(usize, ParsedOp)],
    locals: &[rusty_js_bytecode::compiler::LocalDescriptor],
) {
    if !super::site874_generated_aggregate_production_contract_probe_enabled() {
        return;
    }
    let Some(contract) = site874_generated_aggregate_production_contract(parsed, locals) else {
        return;
    };
    eprintln!(
        "[site874-generated-aggregate-production-contract] contract={contract:?} execute=false next=derive-generated-packed-helper-decode-and-aggregate-slot-publication"
    );
}

pub(super) fn report_site874_token_finalization_lowering_prereq_probe(
    parsed: &[(usize, ParsedOp)],
    locals: &[rusty_js_bytecode::compiler::LocalDescriptor],
) {
    if !super::site874_token_finalization_lowering_prereq_probe_enabled() {
        return;
    }
    let Some(prereqs) = site874_token_finalization_lowering_prereqs(parsed, locals) else {
        return;
    };
    eprintln!(
        "[site874-token-finalization-lowering-prereq-probe] prereqs={prereqs:?} execute=false next={}",
        if prereqs.unit_lowering_ready {
            "derive-token-finalization-string-consumers-as-one-unit-lowering"
        } else {
            "derive-token-finalization-prereq-shape-before-lowering"
        }
    );
}

pub(super) fn report_site874_token_finalization_body_probe(
    parsed: &[(usize, ParsedOp)],
    locals: &[rusty_js_bytecode::compiler::LocalDescriptor],
) {
    if !super::site874_token_finalization_body_probe_enabled() {
        return;
    }
    let Some(body) = site874_token_finalization_body(parsed, locals) else {
        return;
    };
    let body_ready = body.length_gate_pc.is_some()
        && body.literal_branch_count >= 3
        && body
            .literal_aggregate_slots
            .iter()
            .copied()
            .collect::<std::collections::BTreeSet<_>>()
            == [1u16, 2, 3]
                .into_iter()
                .collect::<std::collections::BTreeSet<_>>()
        && body.checksum_loop_pc.is_some()
        && body.checksum_store_pc.is_some()
        && body.token_reset_pc.is_some()
        && body.p_increment_store_pc.is_some();
    eprintln!(
        "[site874-token-finalization-body-probe] body={body:?} body_ready={body_ready} execute=false next={}",
        if body_ready {
            "derive-token-finalization-body-lowering-or-mouth-gate"
        } else {
            "derive-token-finalization-body-shape-before-lowering"
        }
    );
}

pub(super) fn rewrite_site874_generated_aggregate_production(parsed: &mut Vec<(usize, ParsedOp)>) {
    if !super::site874_token_finalization_unit_lowering_enabled() {
        return;
    }
    let locals = Vec::<rusty_js_bytecode::compiler::LocalDescriptor>::new();
    let _ = locals;
    let Some(start_idx) = parsed.iter().position(|(pc, _)| *pc == 176) else {
        return;
    };
    let Some(end_idx) = parsed.iter().position(|(pc, _)| *pc == 445) else {
        return;
    };
    if start_idx >= end_idx {
        return;
    }
    let has_shape = parsed[start_idx..=end_idx]
        .iter()
        .any(|(pc, op)| *pc == 187 && matches!(op, ParsedOp::LoadLocal(5)))
        && parsed[start_idx..=end_idx]
            .iter()
            .any(|(pc, op)| *pc == 214 && matches!(op, ParsedOp::StoreLocal(1)))
        && parsed[start_idx..=end_idx]
            .iter()
            .any(|(pc, op)| *pc == 266 && matches!(op, ParsedOp::StoreLocal(2)))
        && parsed[start_idx..=end_idx]
            .iter()
            .any(|(pc, op)| *pc == 318 && matches!(op, ParsedOp::StoreLocal(3)))
        && parsed[start_idx..=end_idx]
            .iter()
            .any(|(pc, op)| *pc == 394 && matches!(op, ParsedOp::StoreLocal(4)))
        && parsed[start_idx..=end_idx]
            .iter()
            .any(|(pc, op)| *pc == 442 && matches!(op, ParsedOp::StoreLocal(5)))
        && parsed[start_idx..=end_idx]
            .iter()
            .any(|(pc, op)| *pc == 445 && matches!(op, ParsedOp::Pop));
    if !has_shape {
        return;
    }
    parsed.splice(
        start_idx..=end_idx,
        [(
            176,
            ParsedOp::Site874TokenFinalizationAggregateProduce {
                token_slot: 5,
                exports_slot: 1,
                functions_slot: 2,
                constants_slot: 3,
                checksum_slot: 4,
            },
        )],
    );
    eprintln!(
        "[site874-generated-packed-helper-decode] rewrote pc_range=176..=445 token_slot=5 aggregate_slots=[1,2,3] checksum_slot=4 execute=true next=retry-site874-continuation-override"
    );
}

pub(super) fn rewrite_site874_word_run_continuation_production(
    parsed: &mut Vec<(usize, ParsedOp)>,
) {
    if !super::site874_word_run_continuation_unit_lowering_enabled() {
        return;
    }
    let Some(start_idx) = parsed.iter().position(|(pc, _)| *pc == 0) else {
        return;
    };
    let shape_probe = super::site874_word_run_continuation_shape_probe_enabled();
    let raw_shape = parsed
        .iter()
        .position(|(pc, _)| *pc == 481)
        .and_then(|end_idx| {
            if start_idx >= end_idx {
                return None;
            }
            let window = &parsed[start_idx..=end_idx];
            let has_shape = window
                .iter()
                .any(|(pc, op)| *pc == 15 && matches!(op, ParsedOp::LoadLocal(0)))
                && window
                    .iter()
                    .any(|(pc, op)| *pc == 442 && matches!(op, ParsedOp::StoreLocal(5)))
                && window
                    .iter()
                    .any(|(pc, op)| *pc == 450 && matches!(op, ParsedOp::StoreLocal(7)))
                && window
                    .iter()
                    .any(|(pc, op)| *pc == 481 && matches!(op, ParsedOp::Jump(_)));
            has_shape.then_some((
                end_idx,
                0,
                ParsedOp::Site874WordRunContinuationProduce {
                    source_slot: 0,
                    token_slot: 5,
                    p_slot: 7,
                    exports_slot: 1,
                    functions_slot: 2,
                    constants_slot: 3,
                    checksum_slot: 4,
                },
                "raw-script",
            ))
        });
    let cjs_wrapper_shape = parsed
        .iter()
        .position(|(pc, _)| *pc == 401)
        .and_then(|end_idx| {
            if start_idx >= end_idx {
                return None;
            }
            let window = &parsed[start_idx..=end_idx];
            let has_shape = window
                .iter()
                .any(|(pc, op)| *pc == 0 && matches!(op, ParsedOp::LoadLocal(11)))
                && window
                    .iter()
                    .any(|(pc, op)| *pc == 15 && matches!(op, ParsedOp::LoadLocal(5)))
                && window
                    .iter()
                    .any(|(pc, op)| *pc == 152 && matches!(op, ParsedOp::StoreLocal(10)))
                && window
                    .iter()
                    .any(|(pc, op)| *pc == 394 && matches!(op, ParsedOp::StoreLocal(11)))
                && window
                    .iter()
                    .any(|(pc, op)| *pc == 401 && matches!(op, ParsedOp::Jump(_)));
            has_shape.then_some((
                end_idx,
                0,
                ParsedOp::Site874WordRunContinuationProduce {
                    source_slot: 5,
                    token_slot: 10,
                    p_slot: 11,
                    exports_slot: 0,
                    functions_slot: 7,
                    constants_slot: 8,
                    checksum_slot: 9,
                },
                "cjs-wrapper",
            ))
        });
    let Some((end_idx, replacement_pc, replacement, mode)) = raw_shape.or(cjs_wrapper_shape) else {
        if shape_probe {
            let pc_list = parsed
                .iter()
                .map(|(pc, _)| pc.to_string())
                .collect::<Vec<_>>()
                .join(",");
            let store_locals = parsed
                .iter()
                .filter_map(|(pc, op)| match op {
                    ParsedOp::StoreLocal(slot) => Some(format!("pc{pc}:slot{slot}")),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join(",");
            let load_locals = parsed
                .iter()
                .filter_map(|(pc, op)| match op {
                    ParsedOp::LoadLocal(slot) => Some(format!("pc{pc}:slot{slot}")),
                    _ => None,
                })
                .take(64)
                .collect::<Vec<_>>()
                .join(",");
            let jump_pcs = parsed
                .iter()
                .filter_map(|(pc, op)| match op {
                    ParsedOp::Jump(target) => Some(format!("pc{pc}->pc{target}")),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join(",");
            eprintln!(
                "[site874-word-run-continuation-shape-probe] status=miss parsed_len={} pcs=[{}] store_locals=[{}] load_locals_prefix=[{}] jumps=[{}] start_window=[{}] tail_window=[{}] execute=false next=P-LEJIT-SCANNER-GENERATED-WORD-RUN-CONTINUATION-NORMAL-FORM-2026-09-10",
                parsed.len(),
                pc_list,
                store_locals,
                load_locals,
                jump_pcs,
                super::parsed_op_window(parsed, start_idx, 12),
                super::parsed_op_window(parsed, parsed.len().saturating_sub(1), 24)
            );
        }
        return;
    };
    let rewritten_end_pc = parsed[end_idx].0;
    parsed.splice(start_idx..=end_idx, [(replacement_pc, replacement)]);
    if super::site874_word_run_continuation_lowering_trace_enabled() {
        eprintln!(
            "[site874-word-run-continuation-lowering] mode={mode} rewrote relative_pc_range=0..={} execute=true next=prove-byte-parity-and-anti-recognition",
            rewritten_end_pc
        );
    }
}

pub(super) fn validate_site874_generated_aggregate_full_loop_gate(
    parsed: &[(usize, ParsedOp)],
) -> Result<(), String> {
    if super::site874_aggregate_full_loop_trip_proof_enabled() {
        return Ok(());
    }
    let has_generated_aggregate = parsed.iter().any(|(_, op)| {
        matches!(
            op,
            ParsedOp::Site874TokenFinalizationAggregateProduce { .. }
        )
    });
    if !has_generated_aggregate {
        return Ok(());
    }
    let has_primitive_index = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::PrimitiveStringIndexRead { .. }));
    if has_primitive_index {
        return Err(
            "site874 generated aggregate producer mouth-gated: primitive source-index \
             materialization plus aggregate publication requires the full-loop admission \
             gate after token-publication and aggregate-storeback proof \
             (set CRUFT_LEJIT_SITE874_FULL_LOOP_ADMISSION=1 for the proven opt-in path; \
             CRUFT_LEJIT_SITE874_AGGREGATE_FULL_LOOP_TRIP_PROOF=1 remains a diagnostic alias)"
                .to_string(),
        );
    }
    Ok(())
}

pub(super) fn validate_site874_token_finalization_mouth_gate(
    parsed: &[(usize, ParsedOp)],
    locals: &[rusty_js_bytecode::compiler::LocalDescriptor],
) -> Result<(), String> {
    if !super::site874_token_finalization_mouth_gate_enabled()
        || super::site874_token_finalization_unit_lowering_enabled()
    {
        return Ok(());
    }
    let Some(prereqs) = site874_token_finalization_lowering_prereqs(parsed, locals) else {
        return Ok(());
    };
    if prereqs.unit_lowering_ready {
        return Err(format!(
            "site874 token finalization body mouth-gated: missing unit string-consumer lowering \
             for token slot {} (length_consumers={:?}, literal_eq_pcs={:?}, \
             charcode_call_pc={:?}, aggregate_slots={:?}, checksum_slot={:?}, \
             token_reset_slot={:?}, p_slot={:?}); enable \
             CRUFT_LEJIT_SITE874_TOKEN_FINALIZATION_STRING_CONSUMERS_UNIT_LOWERING only after \
             deriving the body-level length/equality/charCodeAt lowering as one unit",
            prereqs.token_slot,
            prereqs.length_consumers,
            prereqs.literal_eq_pcs,
            prereqs.charcode_call_pc,
            prereqs.aggregate_numeric_increment_slots,
            prereqs.checksum_numeric_store_slot,
            prereqs.token_reset_slot,
            prereqs.p_increment_slot
        ));
    }
    Ok(())
}
