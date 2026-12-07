use super::lejit_captured_upvalue_helpers::mark_script_global_value_store_rejected;
use super::lejit_direct_call_helpers::direct_call_indexed_leaf_array_for_array;
use super::lejit_osr_types::OsrStableNumericUpvaluePreload;
use super::lejit_value_domain::{
    call_direct4_lane_to_value, osr_string_operand_to_string, with_current_osr_owned_string_results,
};
use super::runtime_profiles::{captured_sink_helper_counters_enabled, record_captured_sink_helper};
use super::string_utils::char_code_at_number_arg;
use super::{current_runtime_for_jit_helper, record_synthetic_deopt, Frame, Runtime};
use crate::value::{InternalKind, JsString, Value};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

pub(super) fn osr_commit_stable_numeric_upvalue_writebacks(
    frame: &mut Frame<'_>,
    preloads: &[OsrStableNumericUpvaluePreload],
    mut value_for_local: impl FnMut(usize) -> Option<f64>,
    trace_site_pc: usize,
    trace: bool,
) {
    for preload in preloads {
        if !preload.writes_back {
            continue;
        }
        let Some(value) = value_for_local(usize::from(preload.local_slot)) else {
            continue;
        };
        let Some(cell) = frame.upvalues.get(preload.upvalue_slot) else {
            continue;
        };
        *cell.borrow_mut() = Value::Number(value);
        if trace {
            eprintln!(
                "[osr-trace] try_osr_invoke site={trace_site_pc} numeric-upvalue-writeback upvalue_slot={} local_slot={} value={}",
                preload.upvalue_slot, preload.local_slot, value
            );
        }
    }
}

pub(super) extern "C" fn runtime_captured_upvalue_copy_dead(
    source_cell_ptr: i64,
    target_cell_ptr: i64,
) -> i64 {
    let Some(rt) = current_runtime_for_jit_helper("runtime_captured_upvalue_copy_dead") else {
        record_synthetic_deopt(0);
        return -1;
    };
    if source_cell_ptr == 0 || target_cell_ptr == 0 {
        record_synthetic_deopt(0);
        return -1;
    }
    let source_cell = unsafe { &*(source_cell_ptr as *const crate::value::CapturedCell) };
    let target_cell = unsafe { &*(target_cell_ptr as *const crate::value::CapturedCell) };
    let value = match source_cell.try_borrow() {
        Ok(value) => value.clone(),
        Err(_) => {
            record_synthetic_deopt(0);
            return -1;
        }
    };
    match target_cell.try_borrow_mut() {
        Ok(mut target) => {
            rt.remember_upvalue_cell_ptr_write(target_cell_ptr as usize, &value);
            *target = value;
            1
        }
        Err(_) => {
            record_synthetic_deopt(0);
            -1
        }
    }
}

pub(super) extern "C" fn runtime_captured_upvalue_not(cell_ptr: i64) -> i64 {
    let Some(rt) = current_runtime_for_jit_helper("runtime_captured_upvalue_not") else {
        record_synthetic_deopt(0);
        return -1;
    };
    if cell_ptr == 0 {
        record_synthetic_deopt(0);
        return -1;
    }
    let cell = unsafe { &*(cell_ptr as *const crate::value::CapturedCell) };
    match cell.try_borrow() {
        Ok(value) => {
            if rt.value_to_boolean(&value) {
                0
            } else {
                1
            }
        }
        Err(_) => {
            record_synthetic_deopt(0);
            -1
        }
    }
}

pub(super) extern "C" fn runtime_captured_upvalue_ge(lhs_cell_ptr: i64, rhs_cell_ptr: i64) -> i64 {
    if lhs_cell_ptr == 0 || rhs_cell_ptr == 0 {
        record_synthetic_deopt(0);
        return -1;
    }
    let lhs_cell = unsafe { &*(lhs_cell_ptr as *const crate::value::CapturedCell) };
    let rhs_cell = unsafe { &*(rhs_cell_ptr as *const crate::value::CapturedCell) };
    let lhs = match lhs_cell.try_borrow() {
        Ok(value) => match &*value {
            Value::Number(n) => *n,
            _ => {
                record_synthetic_deopt(0);
                return -1;
            }
        },
        Err(_) => {
            record_synthetic_deopt(0);
            return -1;
        }
    };
    let rhs = match rhs_cell.try_borrow() {
        Ok(value) => match &*value {
            Value::Number(n) => *n,
            _ => {
                record_synthetic_deopt(0);
                return -1;
            }
        },
        Err(_) => {
            record_synthetic_deopt(0);
            return -1;
        }
    };
    i64::from(lhs >= rhs)
}

pub(super) extern "C" fn runtime_captured_upvalue_lt(lhs_cell_ptr: i64, rhs_cell_ptr: i64) -> i64 {
    if lhs_cell_ptr == 0 || rhs_cell_ptr == 0 {
        record_synthetic_deopt(0);
        return -1;
    }
    let lhs_cell = unsafe { &*(lhs_cell_ptr as *const crate::value::CapturedCell) };
    let rhs_cell = unsafe { &*(rhs_cell_ptr as *const crate::value::CapturedCell) };
    let lhs = match lhs_cell.try_borrow() {
        Ok(value) => match &*value {
            Value::Number(n) => *n,
            _ => {
                record_synthetic_deopt(0);
                return -1;
            }
        },
        Err(_) => {
            record_synthetic_deopt(0);
            return -1;
        }
    };
    let rhs = match rhs_cell.try_borrow() {
        Ok(value) => match &*value {
            Value::Number(n) => *n,
            _ => {
                record_synthetic_deopt(0);
                return -1;
            }
        },
        Err(_) => {
            record_synthetic_deopt(0);
            return -1;
        }
    };
    i64::from(lhs < rhs)
}

pub(super) extern "C" fn runtime_local_captured_upvalue_lt(lhs: f64, rhs_cell_ptr: i64) -> i64 {
    if rhs_cell_ptr == 0 || !lhs.is_finite() {
        record_synthetic_deopt(0);
        return -1;
    }
    let rhs_cell = unsafe { &*(rhs_cell_ptr as *const crate::value::CapturedCell) };
    let rhs = match rhs_cell.try_borrow() {
        Ok(value) => match &*value {
            Value::Number(n) if n.is_finite() => *n,
            _ => {
                record_synthetic_deopt(0);
                return -1;
            }
        },
        Err(_) => {
            record_synthetic_deopt(0);
            return -1;
        }
    };
    i64::from(lhs < rhs)
}

pub(super) extern "C" fn runtime_local_captured_upvalue_scaled_lt(
    lhs: f64,
    scale: f64,
    rhs_cell_ptr: i64,
) -> i64 {
    if rhs_cell_ptr == 0 || !lhs.is_finite() || !scale.is_finite() {
        record_synthetic_deopt(0);
        return -1;
    }
    let rhs_cell = unsafe { &*(rhs_cell_ptr as *const crate::value::CapturedCell) };
    let rhs = match rhs_cell.try_borrow() {
        Ok(value) => match &*value {
            Value::Number(n) if n.is_finite() => *n,
            _ => {
                record_synthetic_deopt(0);
                return -1;
            }
        },
        Err(_) => {
            record_synthetic_deopt(0);
            return -1;
        }
    };
    let bound = scale * rhs;
    if !bound.is_finite() {
        record_synthetic_deopt(0);
        return -1;
    }
    i64::from(lhs < bound)
}

pub(super) extern "C" fn runtime_captured_upvalue_const_strict_eq(
    cell_ptr: i64,
    const_i32: i64,
) -> i64 {
    if cell_ptr == 0 {
        record_synthetic_deopt(0);
        return -1;
    }
    let cell = unsafe { &*(cell_ptr as *const crate::value::CapturedCell) };
    let lhs = match cell.try_borrow() {
        Ok(value) => match &*value {
            Value::Number(n) => *n,
            _ => {
                record_synthetic_deopt(0);
                return -1;
            }
        },
        Err(_) => {
            record_synthetic_deopt(0);
            return -1;
        }
    };
    i64::from(lhs == const_i32 as f64)
}

pub(super) extern "C" fn runtime_captured_upvalue_string_const_strict_eq(
    cell_ptr: i64,
    ptr: i64,
    len: i64,
) -> i64 {
    if cell_ptr == 0 || len < 0 || (len > 0 && ptr <= 0) {
        record_synthetic_deopt(0);
        return -1;
    }
    let literal = if len == 0 {
        &[][..]
    } else {

        unsafe { std::slice::from_raw_parts(ptr as *const u8, len as usize) }
    };
    let cell = unsafe { &*(cell_ptr as *const crate::value::CapturedCell) };
    let hit = match cell.try_borrow() {
        Ok(value) => match &*value {
            Value::String(s) => s.as_wellformed().is_some_and(|s| s.as_bytes() == literal),
            _ => false,
        },
        Err(_) => {
            record_synthetic_deopt(0);
            return -1;
        }
    };
    i64::from(hit)
}

pub(super) extern "C" fn runtime_captured_upvalue_bool(cell_ptr: i64) -> i64 {
    if cell_ptr == 0 {
        record_synthetic_deopt(0);
        return -1;
    }
    let cell = unsafe { &*(cell_ptr as *const crate::value::CapturedCell) };
    match cell.try_borrow() {
        Ok(value) => match &*value {
            Value::Boolean(b) => i64::from(*b),
            _ => {
                record_synthetic_deopt(0);
                -1
            }
        },
        Err(_) => {
            record_synthetic_deopt(0);
            -1
        }
    }
}

pub(super) extern "C" fn runtime_captured_upvalue_bitmask_truthy(cell_ptr: i64, mask: i64) -> i64 {
    if cell_ptr == 0 {
        record_synthetic_deopt(0);
        return -1;
    }
    let cell = unsafe { &*(cell_ptr as *const crate::value::CapturedCell) };
    let value = match cell.try_borrow() {
        Ok(value) => match &*value {
            Value::Number(n) if n.is_finite() && n.fract() == 0.0 => *n as i64,
            _ => {
                record_synthetic_deopt(0);
                return -1;
            }
        },
        Err(_) => {
            record_synthetic_deopt(0);
            return -1;
        }
    };
    i64::from((value & mask) != 0)
}

pub(super) extern "C" fn runtime_captured_upvalue_numeric_truthy_bitmask_keep_chain(
    truthy_cell_ptr: i64,
    flags_cell_ptr: i64,
    zero_mask: i64,
    truthy_mask: i64,
) -> i64 {
    if truthy_cell_ptr == 0 || flags_cell_ptr == 0 {
        record_synthetic_deopt(0);
        return -1;
    }
    let truthy_cell = unsafe { &*(truthy_cell_ptr as *const crate::value::CapturedCell) };
    let flags_cell = unsafe { &*(flags_cell_ptr as *const crate::value::CapturedCell) };
    let truthy = match truthy_cell.try_borrow() {
        Ok(value) => match &*value {
            Value::Number(n) if n.is_finite() && n.fract() == 0.0 => *n as i64 != 0,
            _ => {
                record_synthetic_deopt(0);
                return -1;
            }
        },
        Err(_) => {
            record_synthetic_deopt(0);
            return -1;
        }
    };
    if !truthy {
        return 0;
    }
    let flags = match flags_cell.try_borrow() {
        Ok(value) => match &*value {
            Value::Number(n) if n.is_finite() && n.fract() == 0.0 => *n as i64,
            _ => {
                record_synthetic_deopt(0);
                return -1;
            }
        },
        Err(_) => {
            record_synthetic_deopt(0);
            return -1;
        }
    };
    if (flags & zero_mask) != 0 {
        return 0;
    }
    i64::from((flags & truthy_mask) != 0)
}

pub(super) extern "C" fn runtime_captured_upvalue_bitor_store_dead(
    cell_ptr: i64,
    mask: i64,
) -> i64 {
    if cell_ptr == 0 {
        record_synthetic_deopt(0);
        return -1;
    }
    let cell = unsafe { &*(cell_ptr as *const crate::value::CapturedCell) };
    let value = {
        let borrowed = match cell.try_borrow() {
            Ok(value) => value,
            Err(_) => {
                record_synthetic_deopt(0);
                return -1;
            }
        };
        match &*borrowed {
            Value::Number(n) if n.is_finite() && n.fract() == 0.0 => *n as i64,
            _ => {
                record_synthetic_deopt(0);
                return -1;
            }
        }
    };
    match cell.try_borrow_mut() {
        Ok(mut target) => {
            *target = Value::Number((value | mask) as f64);
            1
        }
        Err(_) => {
            record_synthetic_deopt(0);
            -1
        }
    }
}

pub(super) extern "C" fn runtime_captured_upvalue_add_store_dead(cell_ptr: i64, delta: i64) -> i64 {
    if cell_ptr == 0 {
        record_synthetic_deopt(0);
        return -1;
    }
    let cell = unsafe { &*(cell_ptr as *const crate::value::CapturedCell) };
    let value = {
        let borrowed = match cell.try_borrow() {
            Ok(value) => value,
            Err(_) => {
                record_synthetic_deopt(0);
                return -1;
            }
        };
        match &*borrowed {
            Value::Number(n) if n.is_finite() && n.fract() == 0.0 => *n as i64,
            _ => {
                record_synthetic_deopt(0);
                return -1;
            }
        }
    };
    let Some(next) = value.checked_add(delta) else {
        record_synthetic_deopt(0);
        return -1;
    };
    match cell.try_borrow_mut() {
        Ok(mut target) => {
            *target = Value::Number(next as f64);
            1
        }
        Err(_) => {
            record_synthetic_deopt(0);
            -1
        }
    }
}

pub(super) extern "C" fn runtime_captured_upvalue_post_inc_store_dead(cell_ptr: i64) -> i64 {
    let trace = std::env::var_os("CRUFT_LEJIT_CAPTURED_POSTINC_STATUS_TRACE").is_some();
    if cell_ptr == 0 {
        if trace {
            eprintln!("[lejit-captured-postinc-runtime] outcome=null-cell");
        }
        record_synthetic_deopt(0);
        return -1;
    }
    let cell = unsafe { &*(cell_ptr as *const crate::value::CapturedCell) };
    let value = {
        let borrowed = match cell.try_borrow() {
            Ok(value) => value,
            Err(_) => {
                if trace {
                    eprintln!("[lejit-captured-postinc-runtime] outcome=borrow-conflict-read");
                }
                record_synthetic_deopt(0);
                return -1;
            }
        };
        match &*borrowed {
            Value::Number(n) if n.is_finite() && n.fract() == 0.0 => *n as i64,
            _ => {
                if trace {
                    eprintln!(
                        "[lejit-captured-postinc-runtime] outcome=domain-reject value={borrowed:?}"
                    );
                }
                record_synthetic_deopt(0);
                return -1;
            }
        }
    };
    let Some(next) = value.checked_add(1) else {
        if trace {
            eprintln!("[lejit-captured-postinc-runtime] outcome=overflow value={value}");
        }
        record_synthetic_deopt(0);
        return -1;
    };
    match cell.try_borrow_mut() {
        Ok(mut target) => {
            *target = Value::Number(next as f64);
            if trace {
                eprintln!(
                    "[lejit-captured-postinc-runtime] outcome=committed old={value} new={next}"
                );
            }
            1
        }
        Err(_) => {
            if trace {
                eprintln!("[lejit-captured-postinc-runtime] outcome=borrow-conflict-write");
            }
            record_synthetic_deopt(0);
            -1
        }
    }
}

pub(super) fn generated_raw_pointer_writeback_revision_witness() -> bool {
    let source = crate::value::new_upvalue_cell(Value::Number(7.0));
    let target = crate::value::new_upvalue_cell(Value::Number(0.0));
    let source_ptr = std::rc::Rc::as_ptr(&source) as i64;
    let target_ptr = std::rc::Rc::as_ptr(&target) as i64;

    runtime_captured_upvalue_copy_dead(source_ptr, target_ptr) == 1
        && target.revision() == 1
        && runtime_captured_upvalue_bitor_store_dead(target_ptr, 8) == 1
        && target.revision() == 2
        && runtime_captured_upvalue_add_store_dead(target_ptr, 1) == 1
        && target.revision() == 3
        && runtime_captured_upvalue_post_inc_store_dead(target_ptr) == 1
        && target.revision() == 4
        && runtime_call_captured_add_arg_store(target_ptr, 2.0) == 19.0
        && target.revision() == 5
        && matches!(*target.borrow(), Value::Number(value) if value == 19.0)
}

pub(super) extern "C" fn runtime_value_store_dead_lane(
    upvalue_slot: i64,
    cell_ptr: i64,
    value_tag: i64,
    value: f64,
) -> i64 {
    let Some(value) = call_direct4_lane_to_value(value_tag, value) else {
        record_synthetic_deopt(0);
        return -1;
    };
    if std::env::var_os("CRUFT_LEJIT_SCRIPT_GLOBAL_VALUE_STORE_HELPER_ABI_PROBE").is_some() {
        if let Some(status) = current_runtime_for_jit_helper("runtime_value_store_dead_lane")
            .and_then(|rt| {
                rusty_js_jit::deopt::current_value_writeback_owner_id().and_then(|owner| {
                    let owner = rusty_js_gc::ObjectId(owner as u32);
                    usize::try_from(upvalue_slot).ok().and_then(|slot| {
                        if std::env::var_os(
                            "CRUFT_LEJIT_SCRIPT_GLOBAL_VALUE_STORE_TAGGED_DOMAIN_CONSUMER_PROBE",
                        )
                        .is_some()
                            && !rt.entry_value_store_script_global_increment_consumer_accepts(
                                owner, slot, &value,
                            )
                        {
                            if std::env::var_os("CRUFT_LEJIT_ENTRY_TRACE").is_some() {
                                eprintln!(
                                    "[entry-jit-trace] script-global-value-store-tagged-domain-consumer owner=obj{} slot={} value={} outcome=reject-deopt next=P-LEJIT-ACORN-MICRO-RECURSIVE-DESCENT-SCRIPT-GLOBAL-VALUE-STORE-TAGGED-DOMAIN-CONSUMER-2026-09-17",
                                    owner.0,
                                    slot,
                                    super::describe_value_for_diag(rt, &value),
                                );
                            }
                            mark_script_global_value_store_rejected();
                            record_synthetic_deopt(0);
                            return Some(-1);
                        }
                        if rt.entry_value_store_binding_commit(owner, slot, value.clone()) {
                            if std::env::var_os(
                                "CRUFT_LEJIT_EXPR_GENERATED_PROGRESS_EQUIVALENCE_PROBE",
                            )
                            .is_some()
                            {
                                static EXPR_PROGRESS_VALUE_STORE_ROWS: AtomicU64 =
                                    AtomicU64::new(0);
                                let row = EXPR_PROGRESS_VALUE_STORE_ROWS
                                    .fetch_add(1, Ordering::Relaxed)
                                    + 1;
                                if row <= 32 || row.is_power_of_two() || row % 4096 == 0 {
                                    eprintln!(
                                        "[entry-jit-trace] expr-generated-progress-store row={} owner=obj{} slot={} value={} next=P-LEJIT-ACORN-MICRO-RECURSIVE-DESCENT-EXPR-GENERATED-PROGRESS-EQUIVALENCE-2026-09-17",
                                        row,
                                        owner.0,
                                        slot,
                                        super::describe_value_for_diag(rt, &value),
                                    );
                                }
                            } else if std::env::var_os("CRUFT_LEJIT_ENTRY_TRACE").is_some() {
                                eprintln!(
                                    "[entry-jit-trace] script-global-value-store-op-commit owner=obj{} slot={} next=P-LEJIT-ACORN-MICRO-RECURSIVE-DESCENT-SCRIPT-GLOBAL-VALUE-STORE-DEOPT-COMMIT-ORDER-2026-09-17",
                                    owner.0,
                                    slot,
                                );
                            }
                            Some(1)
                        } else {
                            None
                        }
                    })
                })
            })
        {
            return status;
        }
    }
    if cell_ptr == 0 {
        record_synthetic_deopt(0);
        return -1;
    }
    let cell = unsafe { &*(cell_ptr as *const crate::value::CapturedCell) };
    match cell.try_borrow_mut() {
        Ok(mut slot) => {
            *slot = value;
            1
        }
        Err(_) => {
            record_synthetic_deopt(0);
            -1
        }
    }
}

fn captured_charcode_eq_advance_timing_enabled() -> bool {
    std::env::var_os("CRUFT_LEJIT_CAPTURED_CHARCODE_EQ_ADVANCE_TIMING").is_some()
}

fn trace_captured_charcode_eq_advance_timing(
    outcome: &str,
    text_ns: u128,
    cursor_ns: u128,
    lookup_ns: u128,
    writeback_ns: u128,
    deopt_ns: u128,
    total_ns: u128,
) {
    if !captured_charcode_eq_advance_timing_enabled() {
        return;
    }
    static CALLS: AtomicU64 = AtomicU64::new(0);
    static TEXT_NS: AtomicU64 = AtomicU64::new(0);
    static CURSOR_NS: AtomicU64 = AtomicU64::new(0);
    static LOOKUP_NS: AtomicU64 = AtomicU64::new(0);
    static WRITEBACK_NS: AtomicU64 = AtomicU64::new(0);
    static DEOPT_NS: AtomicU64 = AtomicU64::new(0);
    static TOTAL_NS: AtomicU64 = AtomicU64::new(0);

    let calls = CALLS.fetch_add(1, Ordering::Relaxed) + 1;
    let text_total = TEXT_NS.fetch_add(text_ns as u64, Ordering::Relaxed) + text_ns as u64;
    let cursor_total = CURSOR_NS.fetch_add(cursor_ns as u64, Ordering::Relaxed) + cursor_ns as u64;
    let lookup_total = LOOKUP_NS.fetch_add(lookup_ns as u64, Ordering::Relaxed) + lookup_ns as u64;
    let writeback_total =
        WRITEBACK_NS.fetch_add(writeback_ns as u64, Ordering::Relaxed) + writeback_ns as u64;
    let deopt_total = DEOPT_NS.fetch_add(deopt_ns as u64, Ordering::Relaxed) + deopt_ns as u64;
    let total_total = TOTAL_NS.fetch_add(total_ns as u64, Ordering::Relaxed) + total_ns as u64;

    if calls <= 32 || calls.is_power_of_two() {
        eprintln!(
            "[lejit-captured-charcode-eq-advance-timing] calls={calls} outcome={outcome} last_text_ns={text_ns} last_cursor_ns={cursor_ns} last_lookup_ns={lookup_ns} last_writeback_ns={writeback_ns} last_deopt_ns={deopt_ns} last_total_ns={total_ns} avg_text_ns={} avg_cursor_ns={} avg_lookup_ns={} avg_writeback_ns={} avg_deopt_ns={} avg_total_ns={}",
            text_total / calls,
            cursor_total / calls,
            lookup_total / calls,
            writeback_total / calls,
            deopt_total / calls,
            total_total / calls
        );
    }
}

pub(super) extern "C" fn runtime_captured_upvalue_string_add(left: f64, cell_ptr: i64) -> f64 {
    let Some(rt) = current_runtime_for_jit_helper("runtime_captured_upvalue_string_add") else {
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    if cell_ptr == 0 {
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    let Some(left_value) = with_current_osr_owned_string_results(|owned| {
        osr_string_operand_to_string(left, owned).map(|s| Value::String(Rc::new(JsString::from(s))))
    })
    .flatten() else {
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    let cell = unsafe { &*(cell_ptr as *const crate::value::CapturedCell) };
    let right_value = match cell.try_borrow() {
        Ok(value) => value.clone(),
        Err(_) => {
            record_synthetic_deopt(0);
            return f64::NAN;
        }
    };
    let result = match rt.op_add_rt(&left_value, &right_value) {
        Ok(Value::String(s)) => s,
        Ok(_) | Err(_) => {
            record_synthetic_deopt(0);
            return f64::NAN;
        }
    };
    let Some(handle) = with_current_osr_owned_string_results(|owned| owned.push(result)) else {
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    handle
}

pub(super) extern "C" fn runtime_captured_string_char_code_at(cell_ptr: i64, arg0: f64) -> f64 {
    if cell_ptr == 0 {
        record_synthetic_deopt(0);
        return f64::NAN;
    }

    let cell = unsafe { &*(cell_ptr as *const crate::value::CapturedCell) };
    let value = cell.borrow();
    let Value::String(text) = &*value else {
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    char_code_at_number_arg(text, arg0)
}

pub(super) extern "C" fn runtime_captured_string_char_code_at_upvalue_index(
    text_cell_ptr: i64,
    cursor_cell_ptr: i64,
) -> f64 {
    if text_cell_ptr == 0 || cursor_cell_ptr == 0 {
        record_synthetic_deopt(0);
        return f64::NAN;
    }

    let text_cell = unsafe { &*(text_cell_ptr as *const crate::value::CapturedCell) };
    let cursor_cell = unsafe { &*(cursor_cell_ptr as *const crate::value::CapturedCell) };
    let text_value = text_cell.borrow();
    let cursor_value = cursor_cell.borrow();
    let (Value::String(text), Value::Number(cursor)) = (&*text_value, &*cursor_value) else {
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    if cursor.is_finite() && *cursor >= 0.0 && cursor.fract() == 0.0 {
        return text
            .code_unit_at(*cursor as usize)
            .map(f64::from)
            .unwrap_or(f64::NAN);
    }
    char_code_at_number_arg(text, *cursor)
}

pub(super) extern "C" fn runtime_captured_charcode_eq_advance(
    text_cell_ptr: i64,
    cursor_cell_ptr: i64,
    owner_payload: i64,
    cursor_upvalue_slot: i64,
    expected: f64,
) -> f64 {
    let trace = std::env::var_os("CRUFT_LEJIT_CAPTURED_CHARCODE_EQ_ADVANCE_TRACE").is_some();
    let timing = captured_charcode_eq_advance_timing_enabled();
    let total_t0 = timing.then(std::time::Instant::now);
    if text_cell_ptr == 0 || cursor_cell_ptr == 0 {
        if trace {
            eprintln!(
                "[lejit-captured-charcode-eq-advance] outcome=null-cell text=0x{text_cell_ptr:x} cursor=0x{cursor_cell_ptr:x} expected={expected}"
            );
        }
        let deopt_t0 = timing.then(std::time::Instant::now);
        record_synthetic_deopt(0);
        trace_captured_charcode_eq_advance_timing(
            "null-cell",
            0,
            0,
            0,
            0,
            deopt_t0.map(|t| t.elapsed().as_nanos()).unwrap_or(0),
            total_t0.map(|t| t.elapsed().as_nanos()).unwrap_or(0),
        );
        return f64::NAN;
    }
    let text_cell = unsafe { &*(text_cell_ptr as *const crate::value::CapturedCell) };
    let cursor_cell = unsafe { &*(cursor_cell_ptr as *const crate::value::CapturedCell) };
    let text_t0 = timing.then(std::time::Instant::now);
    let text_value = text_cell.borrow();
    let text_ns = text_t0.map(|t| t.elapsed().as_nanos()).unwrap_or(0);
    let Value::String(text) = &*text_value else {
        if trace {
            eprintln!(
                "[lejit-captured-charcode-eq-advance] outcome=text-domain-reject text={text_value:?} expected={expected}"
            );
        }
        let deopt_t0 = timing.then(std::time::Instant::now);
        record_synthetic_deopt(0);
        trace_captured_charcode_eq_advance_timing(
            "text-domain-reject",
            text_ns,
            0,
            0,
            0,
            deopt_t0.map(|t| t.elapsed().as_nanos()).unwrap_or(0),
            total_t0.map(|t| t.elapsed().as_nanos()).unwrap_or(0),
        );
        return f64::NAN;
    };
    let cursor_t0 = timing.then(std::time::Instant::now);
    let cursor = match *cursor_cell.borrow() {
        Value::Number(n) => n,
        _ => {
            if trace {
                eprintln!(
                    "[lejit-captured-charcode-eq-advance] outcome=cursor-domain-reject expected={expected}"
                );
            }
            let cursor_ns = cursor_t0.map(|t| t.elapsed().as_nanos()).unwrap_or(0);
            let deopt_t0 = timing.then(std::time::Instant::now);
            record_synthetic_deopt(0);
            trace_captured_charcode_eq_advance_timing(
                "cursor-domain-reject",
                text_ns,
                cursor_ns,
                0,
                0,
                deopt_t0.map(|t| t.elapsed().as_nanos()).unwrap_or(0),
                total_t0.map(|t| t.elapsed().as_nanos()).unwrap_or(0),
            );
            return f64::NAN;
        }
    };
    let cursor_ns = cursor_t0.map(|t| t.elapsed().as_nanos()).unwrap_or(0);
    let lookup_t0 = timing.then(std::time::Instant::now);
    let actual = if cursor.is_finite() && cursor >= 0.0 && cursor.fract() == 0.0 {
        text.code_unit_at(cursor as usize)
            .map(f64::from)
            .unwrap_or(f64::NAN)
    } else {
        char_code_at_number_arg(text, cursor)
    };
    let lookup_ns = lookup_t0.map(|t| t.elapsed().as_nanos()).unwrap_or(0);
    if actual == expected {
        let writeback_t0 = timing.then(std::time::Instant::now);
        let next_cursor = cursor + 1.0;
        let mirrored_cursor = (owner_payload > 0 && cursor_upvalue_slot >= 0)
            .then(|| rusty_js_gc::ObjectId(owner_payload as u32))
            .and_then(|owner| {
                let rt = current_runtime_for_jit_helper(
                    "runtime_captured_charcode_eq_advance",
                )?;
                if std::env::var_os(
                    "CRUFT_LEJIT_CAPTURED_CHARCODE_OWNER_MIRROR_BINDING_TRACE",
                )
                .is_some()
                {
                    use std::sync::atomic::{AtomicU64, Ordering};
                    static OWNER_MIRROR_ROWS: AtomicU64 = AtomicU64::new(0);
                    let row = OWNER_MIRROR_ROWS.fetch_add(1, Ordering::Relaxed) + 1;
                    if row <= 64 || row.is_power_of_two() {
                        eprintln!(
                            "[lejit-captured-charcode-owner-mirror-binding] row={} owner={} slot={} binding_kind={} next=P-LEJIT-ACORN-MICRO-RECURSIVE-DESCENT-NONCELL-CURSOR-MIRROR-OR-LARGER-REGION-2026-09-16",
                            row,
                            owner.0,
                            cursor_upvalue_slot,
                            rt.entry_numeric_storeback_binding_kind_for_trace(
                                owner,
                                cursor_upvalue_slot as usize,
                            ),
                        );
                    }
                }
                rt.entry_numeric_storeback_binding_commit_plain_cell_fast(
                    owner,
                    cursor_upvalue_slot as usize,
                    next_cursor,
                )
                .or_else(|| {
                    rt.entry_numeric_storeback_binding_commit_script_global_data_fast(
                        owner,
                        cursor_upvalue_slot as usize,
                        next_cursor,
                    )
                })
                .or_else(|| {
                    rt.entry_numeric_storeback_binding_commit(
                        owner,
                        cursor_upvalue_slot as usize,
                        next_cursor,
                    )
                    .then_some(())
                })
            })
            .is_some();
        if !mirrored_cursor {
            *cursor_cell.borrow_mut() = Value::Number(next_cursor);
        }
        let writeback_ns = writeback_t0.map(|t| t.elapsed().as_nanos()).unwrap_or(0);
        let deopt_t0 = timing.then(std::time::Instant::now);
        let _ = rusty_js_jit::take_last_deopt();
        let deopt_ns = deopt_t0.map(|t| t.elapsed().as_nanos()).unwrap_or(0);
        if trace {
            eprintln!(
                "[lejit-captured-charcode-eq-advance] outcome=match cursor={cursor} actual={actual} expected={expected}"
            );
        }
        trace_captured_charcode_eq_advance_timing(
            "match",
            text_ns,
            cursor_ns,
            lookup_ns,
            writeback_ns,
            deopt_ns,
            total_t0.map(|t| t.elapsed().as_nanos()).unwrap_or(0),
        );
        1.0
    } else {
        let deopt_t0 = timing.then(std::time::Instant::now);
        let _ = rusty_js_jit::take_last_deopt();
        let deopt_ns = deopt_t0.map(|t| t.elapsed().as_nanos()).unwrap_or(0);
        if trace {
            eprintln!(
                "[lejit-captured-charcode-eq-advance] outcome=mismatch cursor={cursor} actual={actual} expected={expected}"
            );
        }
        trace_captured_charcode_eq_advance_timing(
            "mismatch",
            text_ns,
            cursor_ns,
            lookup_ns,
            0,
            deopt_ns,
            total_t0.map(|t| t.elapsed().as_nanos()).unwrap_or(0),
        );
        0.0
    }
}

pub(super) extern "C" fn runtime_captured_charcode_eq_advance_i64(
    text_cell_ptr: i64,
    cursor_cell_ptr: i64,
    owner_payload: i64,
    cursor_upvalue_slot: i64,
    expected: i64,
) -> f64 {
    runtime_captured_charcode_eq_advance(
        text_cell_ptr,
        cursor_cell_ptr,
        owner_payload,
        cursor_upvalue_slot,
        expected as f64,
    )
}

pub(super) extern "C" fn runtime_captured_ascii_ident_advance(
    calls_cell_ptr: i64,
    text_cell_ptr: i64,
    cursor_cell_ptr: i64,
    ident_owner_payload: i64,
) -> f64 {
    if calls_cell_ptr == 0 || text_cell_ptr == 0 || cursor_cell_ptr == 0 {
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    let calls_cell = unsafe { &*(calls_cell_ptr as *const crate::value::CapturedCell) };
    let text_cell = unsafe { &*(text_cell_ptr as *const crate::value::CapturedCell) };
    let cursor_cell = unsafe { &*(cursor_cell_ptr as *const crate::value::CapturedCell) };

    let calls = match *calls_cell.borrow() {
        Value::Number(n) if n.is_finite() => n,
        _ => {
            record_synthetic_deopt(0);
            return f64::NAN;
        }
    };
    let cursor = match *cursor_cell.borrow() {
        Value::Number(n) if n.is_finite() && n >= 0.0 && n.fract() == 0.0 => n,
        _ => {
            record_synthetic_deopt(0);
            return f64::NAN;
        }
    };
    let code = {
        let text_value = text_cell.borrow();
        let Value::String(text) = &*text_value else {
            record_synthetic_deopt(0);
            return f64::NAN;
        };
        text.code_unit_at(cursor as usize)
            .map(f64::from)
            .unwrap_or(f64::NAN)
    };

    let next_calls = calls + 1.0;
    let mut mirrored_calls = false;
    let mut mirrored_cursor = false;
    let owner =
        (ident_owner_payload > 0).then(|| rusty_js_gc::ObjectId(ident_owner_payload as u32));
    if let Some(owner) = owner {
        if let Some(rt) = current_runtime_for_jit_helper("runtime_captured_ascii_ident_advance") {
            mirrored_calls = rt.entry_numeric_storeback_binding_commit(owner, 0, next_calls);
        }
    }
    if !mirrored_calls {
        *calls_cell.borrow_mut() = Value::Number(next_calls);
    }
    if code.is_finite() && (97.0..=122.0).contains(&code) {
        let next_cursor = cursor + 1.0;
        if let Some(owner) = owner {
            if let Some(rt) = current_runtime_for_jit_helper("runtime_captured_ascii_ident_advance")
            {
                mirrored_cursor = rt.entry_numeric_storeback_binding_commit(owner, 2, next_cursor);
            }
        }
        if !mirrored_cursor {
            *cursor_cell.borrow_mut() = Value::Number(next_cursor);
        }
        if std::env::var_os("CRUFT_LEJIT_ASCII_IDENT_TRACE").is_some() {
            eprintln!(
                "[ascii-ident-helper] calls_before={calls} cursor_before={cursor} code={code} advanced=true"
            );
        }
        code
    } else {
        if std::env::var_os("CRUFT_LEJIT_ASCII_IDENT_TRACE").is_some() {
            eprintln!(
                "[ascii-ident-helper] calls_before={calls} cursor_before={cursor} code={code} advanced=false"
            );
        }
        0.0
    }
}

pub(super) extern "C" fn runtime_call_captured_add_arg_store(cell_ptr: i64, arg0: f64) -> f64 {
    let timing = captured_sink_helper_counters_enabled().then(std::time::Instant::now);
    if cell_ptr == 0 {
        record_synthetic_deopt(0);
        if let Some(start) = timing {
            record_captured_sink_helper(start.elapsed().as_nanos() as u64, "bail-null-cell");
        }
        return 0.0;
    }

    let cell = unsafe { &*(cell_ptr as *const crate::value::CapturedCell) };
    let mut value = cell.borrow_mut();
    let Value::Number(current) = *value else {
        record_synthetic_deopt(0);
        if let Some(start) = timing {
            record_captured_sink_helper(start.elapsed().as_nanos() as u64, "bail-non-number");
        }
        return 0.0;
    };
    let next = current + arg0;
    *value = Value::Number(next);
    if let Some(start) = timing {
        record_captured_sink_helper(start.elapsed().as_nanos() as u64, "hit");
    }
    next
}

pub(super) extern "C" fn runtime_call_captured_numeric_guard(
    cell_ptr: i64,
    expected_bits: i64,
) -> i64 {
    if cell_ptr == 0 {
        record_synthetic_deopt(0);
        return -1;
    }

    let cell = unsafe { &*(cell_ptr as *const crate::value::CapturedCell) };
    match *cell.borrow() {
        Value::Number(current) if current.to_bits() == expected_bits as u64 => 1,
        Value::Number(_) => 0,
        _ => {
            record_synthetic_deopt(0);
            -1
        }
    }
}

pub(super) fn guarded_captured_cell_facts_match(
    facts: &[rusty_js_jit::GuardedCapturedCellFact],
) -> bool {
    !facts.is_empty()
        && facts.iter().all(|fact| {
            if fact.cell_ptr == 0 {
                return false;
            }
            let cell = unsafe { &*(fact.cell_ptr as *const crate::value::CapturedCell) };
            matches!(
                cell.try_borrow(),
                Ok(value) if matches!(&*value, Value::Number(current) if current.to_bits() == fact.expected_bits)
            )
        })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct GuardedCapturedRoundRobinEntryCertificate {
    pub(super) captured_cell_count: u8,
    pub(super) continuation_count: u8,
}

pub(super) fn guarded_captured_round_robin_entry_certificate(
    compiled: &rusty_js_jit::CompiledFn,
) -> Option<GuardedCapturedRoundRobinEntryCertificate> {
    let facts = &compiled.guarded_captured_cell_facts;
    if !compiled.guarded_captured_round_robin_branch_body_candidate
        || facts.len() != 4
        || compiled
            .guarded_captured_leaf_numeric_continuation_contracts
            .len()
            != 4
        || facts.iter().any(|fact| fact.cell_ptr == 0)
        || facts.iter().enumerate().any(|(index, fact)| {
            facts[..index]
                .iter()
                .any(|previous| previous.cell_ptr == fact.cell_ptr)
        })
        || !guarded_captured_cell_facts_match(facts)
    {
        return None;
    }
    Some(GuardedCapturedRoundRobinEntryCertificate {
        captured_cell_count: 4,
        continuation_count: 4,
    })
}

pub(super) fn entry_validated_captured_round_robin_execution_certificate(
    compiled: &rusty_js_jit::CompiledFn,
) -> bool {
    compiled.guarded_captured_round_robin_branch_body_candidate
        && compiled.guarded_captured_cell_facts.len() == 4
        && compiled
            .guarded_captured_leaf_numeric_continuation_contracts
            .is_empty()
        && compiled.deopt_sites.is_empty()
        && !compiled.osr_resume_mode
        && compiled.object_field_rmw_deopt_domain_maps.is_empty()
        && compiled
            .guarded_captured_cell_facts
            .iter()
            .enumerate()
            .all(|(index, fact)| {
                fact.cell_ptr != 0
                    && compiled.guarded_captured_cell_facts[..index]
                        .iter()
                        .all(|previous| previous.cell_ptr != fact.cell_ptr)
            })
        && guarded_captured_cell_facts_match(&compiled.guarded_captured_cell_facts)
}

pub(super) fn entry_validated_captured_straight_execution_certificate(
    compiled: &rusty_js_jit::CompiledFn,
) -> bool {
    compiled.guarded_captured_entry_vector_straight_body_candidate
        && compiled.guarded_captured_cell_facts.len() == 1
        && compiled
            .guarded_captured_leaf_numeric_continuation_contracts
            .is_empty()
        && compiled.deopt_sites.is_empty()
        && !compiled.osr_resume_mode
        && compiled.object_field_rmw_deopt_domain_maps.is_empty()
        && guarded_captured_cell_facts_match(&compiled.guarded_captured_cell_facts)
}

pub(super) fn entry_validated_captured_execution_certificate(
    compiled: &rusty_js_jit::CompiledFn,
) -> bool {
    entry_validated_captured_round_robin_execution_certificate(compiled)
        || entry_validated_captured_straight_execution_certificate(compiled)
}

pub(super) fn entry_validated_captured_variant_enabled() -> bool {
    !matches!(
        std::env::var("CRUFT_LEJIT_GUARDED_CAPTURED_ENTRY_VALIDATED_VARIANT_DISABLE"),
        Ok(value) if value == "1" || value.eq_ignore_ascii_case("true")
    )
}

pub(super) fn entry_validated_captured_round_robin_variant_specs(
    guarded: &rusty_js_jit::CompiledFn,
    guarded_specs: &[rusty_js_jit::DirectCallLeafSpec],
) -> Option<Vec<rusty_js_jit::DirectCallLeafSpec>> {
    guarded_captured_round_robin_entry_certificate(guarded)?;
    entry_validated_captured_round_robin_leaf_specs(
        guarded_specs,
        &guarded.guarded_captured_cell_facts,
    )
}

pub(super) fn entry_validated_captured_variant_specs(
    guarded: &rusty_js_jit::CompiledFn,
    guarded_specs: &[rusty_js_jit::DirectCallLeafSpec],
) -> Option<Vec<rusty_js_jit::DirectCallLeafSpec>> {
    if let Some(specs) = entry_validated_captured_round_robin_variant_specs(guarded, guarded_specs)
    {
        return Some(specs);
    }
    if !guarded.guarded_captured_entry_vector_straight_body_candidate
        || guarded.guarded_captured_cell_facts.len() != 1

        || guarded.deopt_sites.len() != 1
        || !guarded_captured_cell_facts_match(&guarded.guarded_captured_cell_facts)
    {
        return None;
    }
    let fact = &guarded.guarded_captured_cell_facts[0];
    let mut rewritten = Vec::with_capacity(guarded_specs.len());
    let mut consumed = false;
    for spec in guarded_specs {
        let leaf = match spec.leaf {
            rusty_js_jit::DirectCallLeaf::GuardedCapturedArg0AddConst {
                add,
                cell_ptr,
                value_bits,
            } if !consumed && cell_ptr == fact.cell_ptr && value_bits == fact.expected_bits => {
                consumed = true;
                rusty_js_jit::DirectCallLeaf::EntryValidatedCapturedArg0AddConst {
                    add,
                    cell_ptr,
                    value_bits,
                }
            }
            rusty_js_jit::DirectCallLeaf::GuardedCapturedArg0AddConst { .. } => return None,
            other => other,
        };
        rewritten.push(rusty_js_jit::DirectCallLeafSpec {
            callee_slot: spec.callee_slot,
            leaf,
        });
    }
    consumed.then_some(rewritten)
}

pub(super) fn entry_validated_captured_round_robin_leaf_specs(
    guarded_specs: &[rusty_js_jit::DirectCallLeafSpec],
    facts: &[rusty_js_jit::GuardedCapturedCellFact],
) -> Option<Vec<rusty_js_jit::DirectCallLeafSpec>> {
    if facts.len() != 4
        || facts.iter().any(|fact| fact.cell_ptr == 0)
        || facts.iter().enumerate().any(|(index, fact)| {
            facts[..index]
                .iter()
                .any(|previous| previous.cell_ptr == fact.cell_ptr)
        })
    {
        return None;
    }

    let mut consumed = [false; 4];
    let mut rewritten = Vec::with_capacity(guarded_specs.len());
    for spec in guarded_specs {
        let leaf = match spec.leaf {
            rusty_js_jit::DirectCallLeaf::GuardedCapturedArg0AddConst {
                add,
                cell_ptr,
                value_bits,
            } => {
                let index = facts.iter().position(|fact| {
                    fact.cell_ptr == cell_ptr && fact.expected_bits == value_bits
                })?;
                if consumed[index] {
                    return None;
                }
                consumed[index] = true;
                rusty_js_jit::DirectCallLeaf::EntryValidatedCapturedArg0AddConst {
                    add,
                    cell_ptr,
                    value_bits,
                }
            }
            other => other,
        };
        rewritten.push(rusty_js_jit::DirectCallLeafSpec {
            callee_slot: spec.callee_slot,
            leaf,
        });
    }
    consumed.into_iter().all(|used| used).then_some(rewritten)
}

pub(super) fn guarded_captured_read_receivers_are_dense_object_arrays(
    rt: &Runtime,
    locals: &[Value],
    receiver_slots: &[u16],
) -> bool {
    receiver_slots.iter().all(|slot| {
        let Some(Value::Object(array_id)) = locals.get(usize::from(*slot)) else {
            return false;
        };
        let Some(array) = rt.heap.get(*array_id) else {
            return false;
        };
        matches!(array.internal_kind, InternalKind::Array)
            && array.array_dense
            && array.array_store_len() == array.dense_elements.len()
    })
}

pub(super) fn guarded_captured_indexed_leaf_facts_match(
    rt: &Runtime,
    locals: &[Value],
    facts: &[rusty_js_jit::GuardedCapturedIndexedLeafFact],
) -> bool {
    !facts.is_empty()
        && facts.iter().all(|fact| {
            let Some(Value::Object(array_id)) = locals.get(usize::from(fact.receiver_slot)) else {
                return false;
            };
            let Some(array) = rt.heap.get(*array_id) else {
                return false;
            };
            matches!(array.internal_kind, InternalKind::Array)
                && array.array_dense
                && array.array_store_len() == array.dense_elements.len()
                && direct_call_indexed_leaf_array_for_array(rt, array)
                    .is_some_and(|leaves| leaves == fact.leaves)
        })
}

pub(super) fn guarded_captured_dense_read_descriptors_match(
    descriptors: &[rusty_js_jit::GuardedCapturedDenseReadDescriptor],
    facts: &[rusty_js_jit::GuardedCapturedIndexedLeafFact],
) -> bool {
    !descriptors.is_empty()
        && !facts.is_empty()
        && descriptors.iter().all(|descriptor| {
            let Some(fact) = facts
                .iter()
                .find(|fact| fact.receiver_slot == descriptor.receiver_slot)
            else {
                return false;
            };
            match descriptor.index {
                rusty_js_jit::GuardedCapturedDenseReadIndex::Constant(index) => {
                    index >= 0 && (index as usize) < fact.leaves.len()
                }
                rusty_js_jit::GuardedCapturedDenseReadIndex::MaskedLocal { mask, .. } => {
                    mask >= 0
                        && fact.leaves.len().is_power_of_two()
                        && mask as usize + 1 == fact.leaves.len()
                }
            }
        })
}

#[cfg(test)]
mod guarded_captured_entry_fact_tests {
    use super::*;

    #[test]
    fn vector_requires_every_live_cell_to_match_its_number_bits() {
        let first = Rc::new(crate::value::CapturedCell::new(Value::Number(7.0)));
        let second = Rc::new(crate::value::CapturedCell::new(Value::Number(11.0)));
        let facts = vec![
            rusty_js_jit::GuardedCapturedCellFact {
                cell_ptr: Rc::as_ptr(&first) as i64,
                expected_bits: 7.0f64.to_bits(),
            },
            rusty_js_jit::GuardedCapturedCellFact {
                cell_ptr: Rc::as_ptr(&second) as i64,
                expected_bits: 11.0f64.to_bits(),
            },
        ];
        assert!(guarded_captured_cell_facts_match(&facts));
        *second.borrow_mut() = Value::Number(13.0);
        assert!(!guarded_captured_cell_facts_match(&facts));
    }

    #[test]
    fn round_robin_entry_vector_requires_four_distinct_matching_cells() {
        let cells = (0..4)
            .map(|index| Rc::new(crate::value::CapturedCell::new(Value::Number(index as f64))))
            .collect::<Vec<_>>();
        let facts = cells
            .iter()
            .enumerate()
            .map(|(index, cell)| rusty_js_jit::GuardedCapturedCellFact {
                cell_ptr: Rc::as_ptr(cell) as i64,
                expected_bits: (index as f64).to_bits(),
            })
            .collect::<Vec<_>>();
        assert!(guarded_captured_cell_facts_match(&facts));
        assert_eq!(facts.len(), 4);
        assert!(facts.iter().enumerate().all(|(index, fact)| {
            facts[..index]
                .iter()
                .all(|previous| previous.cell_ptr != fact.cell_ptr)
        }));
        let mut duplicate = facts.clone();
        duplicate[3].cell_ptr = duplicate[0].cell_ptr;
        assert!(!duplicate.iter().enumerate().all(|(index, fact)| {
            duplicate[..index]
                .iter()
                .all(|previous| previous.cell_ptr != fact.cell_ptr)
        }));
    }

    #[test]
    fn entry_validated_round_robin_rewrite_preserves_leaf_identity() {
        let facts = (0..4)
            .map(|index| rusty_js_jit::GuardedCapturedCellFact {
                cell_ptr: 0x1000 + index,
                expected_bits: (index as f64).to_bits(),
            })
            .collect::<Vec<_>>();
        let guarded = facts
            .iter()
            .enumerate()
            .map(|(index, fact)| rusty_js_jit::DirectCallLeafSpec {
                callee_slot: (index + 3) as u16,
                leaf: rusty_js_jit::DirectCallLeaf::GuardedCapturedArg0AddConst {
                    add: (index + 1) as f64,
                    cell_ptr: fact.cell_ptr,
                    value_bits: fact.expected_bits,
                },
            })
            .collect::<Vec<_>>();

        let rewritten = entry_validated_captured_round_robin_leaf_specs(&guarded, &facts)
            .expect("each certified fact should rewrite exactly one guarded leaf");
        assert!(rewritten
            .iter()
            .zip(guarded.iter())
            .all(|(rewritten, guarded)| {
                rewritten.callee_slot == guarded.callee_slot
                    && matches!(
                        (rewritten.leaf, guarded.leaf),
                        (
                            rusty_js_jit::DirectCallLeaf::EntryValidatedCapturedArg0AddConst {
                                add: rewritten_add,
                                cell_ptr: rewritten_cell,
                                value_bits: rewritten_bits,
                            },
                            rusty_js_jit::DirectCallLeaf::GuardedCapturedArg0AddConst {
                                add: guarded_add,
                                cell_ptr: guarded_cell,
                                value_bits: guarded_bits,
                            }
                        ) if rewritten_add == guarded_add
                            && rewritten_cell == guarded_cell
                            && rewritten_bits == guarded_bits
                    )
            }));
    }

    #[test]
    fn entry_validated_round_robin_rewrite_refuses_missing_or_duplicate_facts() {
        let facts = (0..4)
            .map(|index| rusty_js_jit::GuardedCapturedCellFact {
                cell_ptr: 0x2000 + index,
                expected_bits: (index as f64).to_bits(),
            })
            .collect::<Vec<_>>();
        let guarded = facts
            .iter()
            .map(|fact| rusty_js_jit::DirectCallLeafSpec {
                callee_slot: 1,
                leaf: rusty_js_jit::DirectCallLeaf::GuardedCapturedArg0AddConst {
                    add: 1.0,
                    cell_ptr: fact.cell_ptr,
                    value_bits: fact.expected_bits,
                },
            })
            .collect::<Vec<_>>();

        let mut missing = facts.clone();
        missing.pop();
        assert!(entry_validated_captured_round_robin_leaf_specs(&guarded, &missing).is_none());
        let mut duplicate = facts;
        duplicate[3].cell_ptr = duplicate[0].cell_ptr;
        assert!(entry_validated_captured_round_robin_leaf_specs(&guarded, &duplicate).is_none());
    }

    #[test]
    fn read_receiver_vector_requires_dense_array_storage() {
        let mut rt = Runtime::new();
        let child = rt.alloc_object(crate::value::Object::new_ordinary());
        let mut array = crate::value::Object::new_array();
        array.array_dense = true;
        array.dense_elements.push(Value::Object(child));
        let array = rt.alloc_object(array);
        let locals = vec![Value::Undefined, Value::Undefined, Value::Object(array)];

        assert!(guarded_captured_read_receivers_are_dense_object_arrays(
            &rt,
            &locals,
            &[2]
        ));
        rt.obj_mut(array).array_dense = false;
        assert!(!guarded_captured_read_receivers_are_dense_object_arrays(
            &rt,
            &locals,
            &[2]
        ));
    }

    #[test]
    fn indexed_leaf_facts_reject_non_leaf_dense_array_elements() {
        let mut rt = Runtime::new();
        let child = rt.alloc_object(crate::value::Object::new_ordinary());
        let mut array = crate::value::Object::new_array();
        array.array_dense = true;
        array.dense_elements.push(Value::Object(child));
        let array = rt.alloc_object(array);
        let locals = vec![Value::Object(array)];
        let facts = vec![rusty_js_jit::GuardedCapturedIndexedLeafFact {
            receiver_slot: 0,
            leaves: vec![rusty_js_jit::DirectCallLeaf::GuardedCapturedArg0AddConst {
                add: 7.0,
                cell_ptr: 1,
                value_bits: 7.0f64.to_bits(),
            }],
        }];

        assert!(!guarded_captured_indexed_leaf_facts_match(
            &rt, &locals, &facts
        ));
    }

    #[test]
    fn indexed_leaf_facts_match_live_guarded_captured_array_semantics() {
        let mut rt = Runtime::new();
        rt.run_script(
            "const captured = 7; function leaf(value) { return value + captured; } globalThis.leafArray = [leaf]",
            "guarded-captured-leaf.js",
        )
        .expect("script should install a closure array");
        let Value::Object(array) = rt.global_get("leafArray") else {
            panic!("script should install an array object");
        };
        let leaves = direct_call_indexed_leaf_array_for_array(&rt, rt.obj(array))
            .expect("closure array should classify to guarded leaf facts");
        let facts = vec![rusty_js_jit::GuardedCapturedIndexedLeafFact {
            receiver_slot: 0,
            leaves,
        }];

        assert!(guarded_captured_indexed_leaf_facts_match(
            &rt,
            &[Value::Object(array)],
            &facts
        ));
        assert!(guarded_captured_dense_read_descriptors_match(
            &[rusty_js_jit::GuardedCapturedDenseReadDescriptor {
                read_site_index: 4,
                receiver_slot: 0,
                index: rusty_js_jit::GuardedCapturedDenseReadIndex::Constant(0),
            }],
            &facts,
        ));
        assert!(!guarded_captured_dense_read_descriptors_match(
            &[rusty_js_jit::GuardedCapturedDenseReadDescriptor {
                read_site_index: 4,
                receiver_slot: 0,
                index: rusty_js_jit::GuardedCapturedDenseReadIndex::MaskedLocal {
                    slot: 1,
                    mask: 3,
                },
            }],
            &facts,
        ));
    }
}

pub(super) extern "C" fn runtime_call_captured_lcg_ratio(
    seed_cell_ptr: i64,
    mul_cell_ptr: i64,
    add_cell_ptr: i64,
    modulus_cell_ptr: i64,
) -> f64 {
    if seed_cell_ptr == 0 || mul_cell_ptr == 0 || add_cell_ptr == 0 || modulus_cell_ptr == 0 {
        record_synthetic_deopt(0);
        return f64::NAN;
    }

    let seed_cell = unsafe { &*(seed_cell_ptr as *const crate::value::CapturedCell) };
    let mul_cell = unsafe { &*(mul_cell_ptr as *const crate::value::CapturedCell) };
    let add_cell = unsafe { &*(add_cell_ptr as *const crate::value::CapturedCell) };
    let modulus_cell = unsafe { &*(modulus_cell_ptr as *const crate::value::CapturedCell) };
    let seed = match *seed_cell.borrow() {
        Value::Number(n) => n,
        _ => {
            record_synthetic_deopt(0);
            return f64::NAN;
        }
    };
    let mul = match *mul_cell.borrow() {
        Value::Number(n) => n,
        _ => {
            record_synthetic_deopt(0);
            return f64::NAN;
        }
    };
    let add = match *add_cell.borrow() {
        Value::Number(n) => n,
        _ => {
            record_synthetic_deopt(0);
            return f64::NAN;
        }
    };
    let modulus = match *modulus_cell.borrow() {
        Value::Number(n) => n,
        _ => {
            record_synthetic_deopt(0);
            return f64::NAN;
        }
    };
    if !seed.is_finite() || !mul.is_finite() || !add.is_finite() || !modulus.is_finite() {
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    let next = (seed * mul + add) % modulus;
    *seed_cell.borrow_mut() = Value::Number(next);
    next / modulus
}

pub(super) extern "C" fn runtime_captured_numeric_set(cell_ptr: i64, value: f64) {
    if cell_ptr == 0 || !value.is_finite() {
        record_synthetic_deopt(0);
        return;
    }
    let cell = unsafe { &*(cell_ptr as *const crate::value::CapturedCell) };
    *cell.borrow_mut() = Value::Number(value);
}

pub(super) extern "C" fn runtime_captured_numeric_get(cell_ptr: i64) -> f64 {
    if cell_ptr == 0 {
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    let cell = unsafe { &*(cell_ptr as *const crate::value::CapturedCell) };
    match *cell.borrow() {
        Value::Number(n) if n.is_finite() => n,
        _ => {
            record_synthetic_deopt(0);
            f64::NAN
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_captured_string_predicate_calls_real_bridge() {
        use rusty_js_bytecode::constants::{Constant, ConstantsPool};
        use rusty_js_bytecode::op::{encode_i32, encode_op, encode_u16, Op};
        use rusty_js_jit::deopt::{
            clear_active_captured_upvalue_string_const_strict_eq_fn, clear_current_deopt_sites,
            clear_current_value_writeback_cells,
            set_active_captured_upvalue_string_const_strict_eq_fn, set_current_deopt_sites,
            set_current_value_writeback_cells, take_last_deopt, DeoptReason,
        };

        let module = rusty_js_bytecode::compile_module("function witness() { return 1; }")
            .expect("compile prototype");
        let mut proto = module
            .constants
            .entries()
            .iter()
            .find_map(|constant| match constant {
                Constant::Function(proto) if proto.display_name == "witness" => {
                    Some((**proto).clone())
                }
                _ => None,
            })
            .expect("witness prototype");
        let mut constants = ConstantsPool::new();
        let literal = constants.intern_literal(Constant::String("call".to_string()));
        let mut bc = Vec::new();
        encode_op(&mut bc, Op::LoadUpvalue);
        encode_u16(&mut bc, 0);
        encode_op(&mut bc, Op::PushLiteral);
        encode_u16(&mut bc, literal as u16);
        encode_op(&mut bc, Op::StrictEq);
        encode_op(&mut bc, Op::JumpIfFalse);
        encode_i32(&mut bc, 6);
        encode_op(&mut bc, Op::PushI32);
        encode_i32(&mut bc, 1);
        encode_op(&mut bc, Op::Return);
        encode_op(&mut bc, Op::PushI32);
        encode_i32(&mut bc, 0);
        encode_op(&mut bc, Op::Return);
        proto.bytecode = bc;
        proto.constants = constants;
        let compiled = rusty_js_jit::compile_function(&proto).expect("compile generated predicate");
        let cell = crate::value::new_upvalue_cell(Value::String(Rc::new(JsString::from(
            String::from("call"),
        ))));
        set_current_value_writeback_cells(&[(0, Rc::as_ptr(&cell) as i64)]);
        set_active_captured_upvalue_string_const_strict_eq_fn(
            runtime_captured_upvalue_string_const_strict_eq,
        );
        set_current_deopt_sites(&compiled.deopt_sites);

        assert_eq!(compiled.func.call0(), 1.0);
        assert!(take_last_deopt().is_none());
        *cell.borrow_mut() = Value::String(Rc::new(JsString::from(String::from("other"))));
        assert_eq!(compiled.func.call0(), 0.0);
        assert!(take_last_deopt().is_none());
        *cell.borrow_mut() = Value::Number(1.0);
        assert_eq!(compiled.func.call0(), 0.0);
        assert!(take_last_deopt().is_none());
        let borrowed = cell.borrow_mut();
        let _ = compiled.func.call0();
        drop(borrowed);
        let state = take_last_deopt().expect("unavailable cell should deopt");
        assert!(matches!(
            state.reason,
            DeoptReason::SideEffectCallError { .. }
        ));
        let site = compiled
            .deopt_sites
            .iter()
            .find(|site| site.resume_pc == state.resume_pc)
            .expect("deopt site");
        assert_eq!(site.stack_depth, 2);
        assert!(site.stack_slots.is_empty());
        assert!(state.stack_values.is_empty());
        assert!(!super::super::lejit_entry_deopt::entry_deopt_sites_are_default_side_effect_resume_class_for_proto(
            &proto,
            &compiled.deopt_sites,
        ));

        let mut runtime = super::super::Runtime::new();
        let resumed = runtime.resume_from_deopt_state(&proto, Value::Undefined, vec![], &state);
        assert!(
            matches!(
                resumed,
                Err(super::super::RuntimeError::TypeError(ref message))
                    if message.starts_with("operand stack underflow")
            ),
            "resume_pc={} result={resumed:?}",
            state.resume_pc
        );

        clear_current_deopt_sites();
        clear_current_value_writeback_cells();
        clear_active_captured_upvalue_string_const_strict_eq_fn();
    }

    #[test]
    fn captured_string_predicate_reads_live_cell_and_refuses_invalid_domains() {
        let cell = crate::value::new_upvalue_cell(Value::String(Rc::new(JsString::from(
            String::from("call"),
        ))));
        let ptr = Rc::as_ptr(&cell) as i64;
        let literal = String::from("call");
        let compare = || {
            runtime_captured_upvalue_string_const_strict_eq(
                ptr,
                literal.as_ptr() as i64,
                literal.len() as i64,
            )
        };

        assert_eq!(compare(), 1);
        *cell.borrow_mut() = Value::String(Rc::new(JsString::from(String::from("other"))));
        assert_eq!(compare(), 0);
        *cell.borrow_mut() = Value::Number(1.0);
        assert_eq!(compare(), 0);
        *cell.borrow_mut() = Value::String(Rc::new(JsString::from(String::from("call"))));
        let borrowed = cell.borrow_mut();
        assert_eq!(compare(), -1);
        drop(borrowed);
        assert_eq!(compare(), 1);
        assert_eq!(runtime_captured_upvalue_string_const_strict_eq(0, 0, 0), -1);
        assert_eq!(
            runtime_captured_upvalue_string_const_strict_eq(ptr, 0, -1),
            -1
        );
        let replacement = "\u{fffd}";
        *cell.borrow_mut() = Value::String(Rc::new(JsString::from_code_units(vec![0xd800])));
        assert_eq!(
            runtime_captured_upvalue_string_const_strict_eq(
                ptr,
                replacement.as_ptr() as i64,
                replacement.len() as i64,
            ),
            0
        );
    }

    #[test]
    fn generated_numeric_store_advances_captured_cell_revision() {
        let cell = crate::value::new_upvalue_cell(Value::Number(1.0));
        runtime_captured_numeric_set(std::rc::Rc::as_ptr(&cell) as i64, 2.0);

        assert_eq!(cell.revision(), 1);
        assert!(matches!(*cell.borrow(), Value::Number(value) if value == 2.0));
    }

    #[test]
    fn generated_raw_pointer_writebacks_share_the_captured_cell_revision() {
        assert!(generated_raw_pointer_writeback_revision_witness());
    }
}
