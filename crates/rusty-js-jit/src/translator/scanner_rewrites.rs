use super::admission_sim::simulate_expr_stack;
use super::admission_types::ParsedOp;
use super::helper_scanner_classifiers::scanner_codeunit_predicate_chain_sites;
use rusty_js_bytecode::compiler::LocalDescriptor;

pub(super) fn rewrite_scanner_charcode_isdigit_pair(
    parsed: &mut [(usize, ParsedOp)],
    locals: &[LocalDescriptor],
) {
    let trace = super::env_flag_truthy("CRUFT_LEJIT_SCANNER_CODEUNIT_PAIR_FUSION_PROBE");
    let sites = scanner_codeunit_predicate_chain_sites(parsed, locals);
    for (pc, producer_slot, consumer_slot) in sites {
        let consumer_name = locals
            .get(usize::from(consumer_slot))
            .map(|local| local.name.as_str())
            .unwrap_or("");
        if !consumer_name.contains(".isDigit") {
            if trace {
                eprintln!(
                    "[scanner-codeunit-pair-fusion-rewrite] pc={} skip=consumer-not-digit consumer_slot={} consumer={}",
                    pc, consumer_slot, consumer_name
                );
            }
            continue;
        }
        let Some(idx) = parsed
            .iter()
            .position(|(candidate_pc, _)| *candidate_pc == pc)
        else {
            if trace {
                eprintln!(
                    "[scanner-codeunit-pair-fusion-rewrite] pc={} skip=pc-not-found producer_slot={} consumer_slot={}",
                    pc, producer_slot, consumer_slot
                );
            }
            continue;
        };
        if simulate_expr_stack(&parsed[..idx]).is_none() {
            if trace {
                eprintln!(
                    "[scanner-codeunit-pair-fusion-rewrite] pc={} skip=pre-stack-poison producer_slot={} consumer_slot={}",
                    pc, producer_slot, consumer_slot
                );
            }
            continue;
        }
        if !matches!(
            parsed.get(idx + 1).map(|(_, op)| *op),
            Some(ParsedOp::CallDirect {
                arity: 1,
                callee_slot
            }) if callee_slot == consumer_slot
        ) {
            if trace {
                eprintln!(
                    "[scanner-codeunit-pair-fusion-rewrite] pc={} skip=not-adjacent-after-index producer_slot={} consumer_slot={}",
                    pc, producer_slot, consumer_slot
                );
            }
            continue;
        }
        if trace {
            eprintln!(
                "[scanner-codeunit-pair-fusion-rewrite] pc={} rewritten=true producer_slot={} consumer_slot={}",
                pc, producer_slot, consumer_slot
            );
        }
        parsed[idx].1 = ParsedOp::ScannerCharCodeIsDigitPair {
            producer_slot,
            consumer_slot,
        };
        parsed[idx + 1].1 = ParsedOp::ResetLocalCellNop;
    }
}

pub(super) fn emit_scanner_codeunit_pair_fusion_probe(
    parsed: &[(usize, ParsedOp)],
    locals: &[LocalDescriptor],
) {
    let sites = scanner_codeunit_predicate_chain_sites(parsed, locals);
    for (site_index, (pc, producer_slot, consumer_slot)) in sites.iter().copied().enumerate() {
        let producer_name = locals
            .get(usize::from(producer_slot))
            .map(|local| local.name.as_str())
            .unwrap_or("<missing>");
        let consumer_name = locals
            .get(usize::from(consumer_slot))
            .map(|local| local.name.as_str())
            .unwrap_or("<missing>");
        let parsed_index = parsed
            .iter()
            .position(|(candidate_pc, _)| *candidate_pc == pc)
            .unwrap_or(0);
        let from = parsed_index.saturating_sub(4);
        let to = (parsed_index + 6).min(parsed.len());
        let window = parsed[from..to]
            .iter()
            .enumerate()
            .map(|(offset, (near_pc, op))| {
                format!(
                    "{}pc={}:{}",
                    if from + offset == parsed_index {
                        "*"
                    } else {
                        ""
                    },
                    near_pc,
                    super::scanner_codeunit_pair_probe_op_label(*op, locals)
                )
            })
            .collect::<Vec<_>>()
            .join("|");
        let pre_stack = simulate_expr_stack(&parsed[..parsed_index])
            .map(|stack| {
                stack
                    .iter()
                    .enumerate()
                    .map(|(depth, expr)| {
                        format!(
                            "{}:{:?}:locals={:?}:affine={:?}:const={:?}",
                            depth, expr.origin, expr.locals, expr.affine_index, expr.const_i32
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("|")
            })
            .unwrap_or_else(|| "<poisoned>".to_string());
        let poison = super::scanner_codeunit_pair_probe_poison(parsed, parsed_index, locals);
        eprintln!(
            "[scanner-codeunit-pair-fusion-probe] site={} pc={} producer_slot={} producer={} consumer_slot={} consumer={} adjacent=true pre_stack={} poison={} window={}",
            site_index, pc, producer_slot, producer_name, consumer_slot, consumer_name, pre_stack, poison, window
        );
    }
    if sites.is_empty() {
        eprintln!("[scanner-codeunit-pair-fusion-probe] sites=0");
    }
}
