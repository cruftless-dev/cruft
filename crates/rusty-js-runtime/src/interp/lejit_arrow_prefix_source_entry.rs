use super::lejit_env::{
    lejit_arrow_prefix_source_entry_execute_enabled,
    lejit_arrow_prefix_source_entry_hook_trace_enabled,
};
use super::lejit_osr_invoke_payload::osr_payload_materialized;
use super::lejit_osr_invoke_telemetry::{
    trace_arrow_prefix_source_entry_hook, trace_arrow_prefix_source_entry_invoke_attempt,
    trace_arrow_prefix_source_entry_invoke_refused,
};
use super::{
    cruft_env_var, instruction_pcs, op_at_pc, try_osr_invoke, value_kind_name, Frame,
    OsrInvokeKind, Runtime,
};
use crate::value::Value;
use rusty_js_bytecode::op::{decode_i32, decode_u16, Op};
use std::sync::atomic::{AtomicUsize, Ordering};

static ARROW_PREFIX_SOURCE_ENTRY_HOOK_ROWS: AtomicUsize = AtomicUsize::new(0);

fn source_entry_refusal(osr_disabled: bool, condition_allows: bool) -> &'static str {
    if osr_disabled {
        "osr-disabled"
    } else if !condition_allows {
        "source-entry-condition-false"
    } else {
        "continuation-pc-mismatch"
    }
}

pub(super) fn try_consume_arrow_prefix_source_entry_hook(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
    pc: usize,
) -> bool {
    let arrow_prefix_source_entry_hook_trace = lejit_arrow_prefix_source_entry_hook_trace_enabled();
    let arrow_prefix_source_entry_execute = lejit_arrow_prefix_source_entry_execute_enabled();
    if !(arrow_prefix_source_entry_hook_trace || arrow_prefix_source_entry_execute)
        || op_at_pc(frame.bytecode, pc) != Some(Op::LoadLocal)
        || op_at_pc(frame.bytecode, pc + 3) != Some(Op::PushI32)
        || op_at_pc(frame.bytecode, pc + 8) != Some(Op::Lt)
        || op_at_pc(frame.bytecode, pc + 9) != Some(Op::JumpIfFalse)
    {
        return false;
    }

    let transfer_bridge = frame
        .osr_cache
        .get(&pc)
        .and_then(|entry| {
            let bridge = entry.as_ref()?;
            (bridge.source_entry_pc == pc
                && bridge.compact_frame_continuation_pc.is_some()
                && matches!(
                    bridge.invoke_kind,
                    OsrInvokeKind::GenericMixedScalarReturn { .. }
                ))
            .then(|| bridge.clone())
        })
        .or_else(|| {
            rt.osr_memo.values().find_map(|entry| {
                let bridge = entry.as_ref()?;
                if bridge.source_entry_pc == pc
                    && bridge.compact_frame_continuation_pc.is_some()
                    && matches!(
                        bridge.invoke_kind,
                        OsrInvokeKind::GenericMixedScalarReturn { .. }
                    )
                {
                    Some(bridge.clone())
                } else {
                    None
                }
            })
        });
    let transfer_status = if let Some(bridge) = transfer_bridge.clone() {
        frame.osr_cache.insert(pc, Some(bridge));
        "transferred"
    } else {
        "memo-miss"
    };
    let row = ARROW_PREFIX_SOURCE_ENTRY_HOOK_ROWS.fetch_add(1, Ordering::Relaxed) + 1;
    let cache_ready = transfer_bridge.is_some();
    let source_entry_pc = transfer_bridge
        .as_ref()
        .map(|bridge| bridge.source_entry_pc)
        .unwrap_or(pc);
    let source_end_pc = transfer_bridge
        .as_ref()
        .map(|bridge| bridge.source_end_pc)
        .unwrap_or(pc);
    let source_site_pc = transfer_bridge
        .as_ref()
        .map(|bridge| bridge.source_site_pc)
        .unwrap_or(pc);
    let (
        payload_slots,
        i64_payload_slots,
        compiled_scalar_arity,
        compiled_mixed_i64_arity,
        bridge_continuation_pc,
    ) = transfer_bridge
        .as_ref()
        .map(|bridge| {
            let (payload_slots, i64_payload_slots) = match &bridge.invoke_kind {
                OsrInvokeKind::GenericMixedScalarReturn {
                    payload_slots,
                    i64_payload_slots,
                    ..
                } => (payload_slots.clone(), i64_payload_slots.clone()),
                _ => (Vec::new(), Vec::new()),
            };
            (
                payload_slots,
                i64_payload_slots,
                bridge.func.func.osr_scalar_arity(),
                bridge.func.func.osr_scalar_mixed_i64_arity(),
                bridge.compact_frame_continuation_pc,
            )
        })
        .unwrap_or((Vec::new(), Vec::new(), None, None, None));
    let payload_domain = payload_slots
        .iter()
        .map(|slot| {
            let kind = frame
                .locals
                .get(*slot)
                .map(value_kind_name)
                .unwrap_or("missing");
            format!("{slot}:{kind}")
        })
        .collect::<Vec<_>>();
    let payload_materialized = osr_payload_materialized(&payload_slots, |slot| {
        frame
            .locals
            .get(slot)
            .is_some_and(|value| !matches!(value, Value::Undefined))
    });
    let execute_requested = arrow_prefix_source_entry_execute;
    let continuation_override_requested =
        cruft_env_var("CRUFT_LEJIT_ARROW_PREFIX_SOURCE_ENTRY_CONTINUATION_OVERRIDE")
            .map(|value| value == "1" || value.eq_ignore_ascii_case("true"))
            .unwrap_or(false);
    let scalar_default_continuation_pc = pc.saturating_add(5);
    let source_instruction_pcs = instruction_pcs(frame.bytecode, 0, frame.bytecode.len());
    let scalar_default_continuation_boundary =
        source_instruction_pcs.contains(&scalar_default_continuation_pc);
    let bridge_continuation_boundary = bridge_continuation_pc
        .is_some_and(|continuation_pc| source_instruction_pcs.contains(&continuation_pc));
    let scalar_default_continuation_op = op_at_pc(frame.bytecode, scalar_default_continuation_pc)
        .map(|op| format!("{op:?}"))
        .unwrap_or_else(|| "<invalid>".to_string());
    let bridge_continuation_op = bridge_continuation_pc
        .and_then(|continuation_pc| op_at_pc(frame.bytecode, continuation_pc))
        .map(|op| format!("{op:?}"))
        .unwrap_or_else(|| "<invalid-or-none>".to_string());
    let source_entry_condition = if op_at_pc(frame.bytecode, pc) == Some(Op::LoadLocal)
        && op_at_pc(frame.bytecode, pc + 3) == Some(Op::PushI32)
        && op_at_pc(frame.bytecode, pc + 8) == Some(Op::Lt)
        && op_at_pc(frame.bytecode, pc + 9) == Some(Op::JumpIfFalse)
    {
        let local_slot = usize::from(decode_u16(frame.bytecode, pc + 1));
        let rhs = decode_i32(frame.bytecode, pc + 4) as f64;
        match frame.read_local(local_slot) {
            Value::Number(lhs) if lhs.is_finite() => Some(lhs < rhs),
            _ => None,
        }
    } else {
        None
    };
    let source_entry_condition_allows = source_entry_condition != Some(false);
    let bridge_condition_continuation_admitted =
        bridge_continuation_boundary && source_entry_condition_allows;
    let continuation_admitted = bridge_continuation_pc == Some(scalar_default_continuation_pc)
        || bridge_condition_continuation_admitted;
    let source_entry_default_policy_prereqs_ready = cache_ready
        && payload_materialized
        && compiled_mixed_i64_arity.is_some()
        && continuation_admitted
        && source_entry_condition_allows;
    let source_entry_default_policy_ready = false;
    let next_pipeline = if cache_ready
        && payload_materialized
        && compiled_mixed_i64_arity.is_some()
        && !source_entry_condition_allows
    {
        "P-LEJIT-ARROW-CLOSURE-CALLBACK-CONTINUATION-PREFIX-SOURCE-ENTRY-CONDITION-GATE-NEUTRAL-ARRAY-TRANSFORM-2026-08-29"
    } else if cache_ready
        && payload_materialized
        && compiled_mixed_i64_arity.is_some()
        && !continuation_admitted
    {
        "P-LEJIT-ARROW-CLOSURE-CALLBACK-CONTINUATION-PREFIX-SOURCE-ENTRY-CONTINUATION-PC-NEUTRAL-ARRAY-TRANSFORM-2026-08-29"
    } else if cache_ready
        && payload_materialized
        && compiled_mixed_i64_arity.is_some()
        && continuation_admitted
    {
        "P-LEJIT-ARROW-CLOSURE-CALLBACK-CONTINUATION-PREFIX-SOURCE-ENTRY-TIER-F-DEFAULT-POLICY-NEUTRAL-ARRAY-TRANSFORM-2026-08-29"
    } else if cache_ready && payload_materialized && compiled_mixed_i64_arity.is_some() {
        "P-LEJIT-ARROW-CLOSURE-CALLBACK-CONTINUATION-PREFIX-SOURCE-ENTRY-INVOKE-ADMISSION-NEUTRAL-ARRAY-TRANSFORM-2026-08-29"
    } else if cache_ready && payload_materialized && !i64_payload_slots.is_empty() {
        "P-LEJIT-ARROW-CLOSURE-CALLBACK-CONTINUATION-PREFIX-MIXED-I64-ENTRY-ABI-NEUTRAL-ARRAY-TRANSFORM-2026-08-29"
    } else if cache_ready {
        "P-LEJIT-ARROW-CLOSURE-CALLBACK-CONTINUATION-PREFIX-PAYLOAD-MATERIALIZATION-GATE-NEUTRAL-ARRAY-TRANSFORM-2026-08-29"
    } else {
        "P-LEJIT-ARROW-CLOSURE-CALLBACK-CONTINUATION-PREFIX-SOURCE-ENTRY-MEMO-PUBLICATION-NEUTRAL-ARRAY-TRANSFORM-2026-08-29"
    };
    if arrow_prefix_source_entry_hook_trace && (row <= 32 || row.is_power_of_two()) {
        trace_arrow_prefix_source_entry_hook(
            row,
            pc,
            transfer_status,
            source_site_pc,
            source_entry_pc,
            source_end_pc,
            cache_ready,
            &payload_slots,
            &i64_payload_slots,
            &payload_domain,
            payload_materialized,
            &compiled_scalar_arity,
            &compiled_mixed_i64_arity,
            &bridge_continuation_pc,
            bridge_continuation_boundary,
            &bridge_continuation_op,
            scalar_default_continuation_pc,
            scalar_default_continuation_boundary,
            &scalar_default_continuation_op,
            &source_entry_condition,
            source_entry_condition_allows,
            bridge_condition_continuation_admitted,
            continuation_admitted,
            source_entry_default_policy_prereqs_ready,
            source_entry_default_policy_ready,
            execute_requested,
            next_pipeline,
        );
    }
    if execute_requested
        && !rt.osr_disabled
        && cache_ready
        && payload_materialized
        && source_entry_condition_allows
        && (continuation_admitted || continuation_override_requested)
    {
        let rt_ptr = rt as *mut Runtime as usize;
        let invoked = try_osr_invoke(frame, pc, rt_ptr);
        if invoked
            && (continuation_override_requested || bridge_condition_continuation_admitted)
            && bridge_continuation_boundary
        {
            if let Some(continuation_pc) = bridge_continuation_pc {
                frame.pc = continuation_pc;
            }
        }
        if arrow_prefix_source_entry_hook_trace && (row <= 32 || row.is_power_of_two() || !invoked)
        {
            let invoke_next = if invoked {
                if continuation_override_requested && !continuation_admitted {
                    "P-LEJIT-ARROW-CLOSURE-CALLBACK-CONTINUATION-PREFIX-REPEATED-ENTRY-STATE-PARITY-NEUTRAL-ARRAY-TRANSFORM-2026-08-29"
                } else {
                    "P-LEJIT-ARROW-CLOSURE-CALLBACK-CONTINUATION-PREFIX-SOURCE-ENTRY-PARITY-NEUTRAL-ARRAY-TRANSFORM-2026-08-29"
                }
            } else {
                "P-LEJIT-ARROW-CLOSURE-CALLBACK-CONTINUATION-PREFIX-SOURCE-ENTRY-INVOKE-REFUSAL-NEUTRAL-ARRAY-TRANSFORM-2026-08-29"
            };
            trace_arrow_prefix_source_entry_invoke_attempt(
                row,
                pc,
                source_site_pc,
                source_entry_pc,
                source_end_pc,
                invoked,
                frame.pc,
                continuation_override_requested,
                &bridge_continuation_pc,
                invoke_next,
            );
        }
        return invoked;
    }
    if execute_requested && cache_ready && payload_materialized {
        let refusal = source_entry_refusal(rt.osr_disabled, source_entry_condition_allows);
        trace_arrow_prefix_source_entry_invoke_refused(
            pc,
            source_site_pc,
            source_entry_pc,
            source_end_pc,
            frame.pc,
            refusal,
            &source_entry_condition,
            &bridge_continuation_pc,
            scalar_default_continuation_pc,
            next_pipeline,
        );
    }

    false
}

#[cfg(test)]
mod tests {
    use super::source_entry_refusal;

    #[test]
    fn refusal_reports_osr_disable_before_other_failures() {
        assert_eq!(source_entry_refusal(true, true), "osr-disabled");
        assert_eq!(source_entry_refusal(true, false), "osr-disabled");
        assert_eq!(
            source_entry_refusal(false, false),
            "source-entry-condition-false"
        );
        assert_eq!(
            source_entry_refusal(false, true),
            "continuation-pc-mismatch"
        );
    }
}
