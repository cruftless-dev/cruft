use std::sync::atomic::{AtomicUsize, Ordering};

use crate::value::{InternalKind, Value};

use super::lejit_env::{
    lejit_acorn_parser_callgraph_progress_witness_enabled,
    lejit_acorn_site564_cursor_writeback_witness_enabled,
};
use super::runtime_env::runtime_env_truthy;
use super::{Frame, Runtime};

static CLOSURE_CALL_PROGRESS_ROWS: AtomicUsize = AtomicUsize::new(0);

impl Runtime {
    pub(super) fn trace_lejit_acorn_parser_callgraph_progress(
        &self,
        callee: &Value,
        argc: usize,
        active_generated_runtime: bool,
        scoped_jit_gate: bool,
    ) {
        if !lejit_acorn_parser_callgraph_progress_witness_enabled() {
            return;
        }
        let Value::Object(id) = callee else {
            return;
        };
        let object = self.obj(*id);
        let InternalKind::Closure(closure) = &object.internal_kind else {
            return;
        };
        let proto = closure.proto.as_ref();
        let row = CLOSURE_CALL_PROGRESS_ROWS.fetch_add(1, Ordering::Relaxed) + 1;
        if row > 32 && !row.is_power_of_two() {
            return;
        }
        let callee_name = proto.display_name.as_str();
        let callee_kind = match callee {
            Value::Object(id) => {
                let object = self.obj(*id);
                match &object.internal_kind {
                    InternalKind::Closure(_) => "closure",
                    _ => unreachable!("closure was checked above"),
                }
            }
            _ => unreachable!("object was checked above"),
        };
        eprintln!(
            "[closure-call-progress] phase=enter row={row} call_depth={} active_generated_runtime={active_generated_runtime} callee_kind={callee_kind} callee_name={callee_name} argc={argc} params={} bytecode_len={} locals={} upvalues={} scoped_jit_gate={scoped_jit_gate}",
            self.call_depth,
            proto.params,
            proto.bytecode.len(),
            proto.locals.len(),
            proto.upvalues.len(),
        );
    }
}

pub(super) fn admit_site564_cursor_reentry_local_lanes(
    rt: &Runtime,
    frame: &Frame<'_>,
    site_pc: usize,
    source_entry_pc: usize,
    source_end_pc: usize,
    trace: bool,
) -> bool {
    let required_cursor_lane_slots = [9usize, 11, 12, 14];
    let missing_cursor_lane_slots = required_cursor_lane_slots
        .iter()
        .copied()
        .filter(|slot| matches!(frame.locals.get(*slot), None | Some(Value::Undefined)))
        .collect::<Vec<_>>();
    let witness = trace
        || (runtime_env_truthy("CRUFT_LEJIT_STABLE_OBJECT_RUNTIME_HELPER_RECOVERY_EXECUTE_PROBE")
            && lejit_acorn_site564_cursor_writeback_witness_enabled());
    let named = |slots: &[usize]| {
        slots
            .iter()
            .map(|slot| {
                let name = frame
                    .locals_names
                    .get(*slot)
                    .map(|local| local.name.as_str())
                    .unwrap_or("<missing>");
                format!("{slot}:{name}={:?}", frame.locals.get(*slot))
            })
            .collect::<Vec<_>>()
    };
    if !missing_cursor_lane_slots.is_empty() {
        if witness {
            let this_value = frame.read_local(0);
            let (pos, start, cur_line) = match this_value {
                Value::Object(id) => (
                    rt.object_get(id, "pos"),
                    rt.object_get(id, "start"),
                    rt.object_get(id, "curLine"),
                ),
                _ => (Value::Undefined, Value::Undefined, Value::Undefined),
            };
            eprintln!(
                "[site564-reentry-local-lane-admission] site={site_pc} source_entry_pc={source_entry_pc} source_end_pc={source_end_pc} admitted=false reason=missing-cursor-update-lanes missing_slots={missing_cursor_lane_slots:?} required_lanes={:?} missing_named={:?} this={this_value:?} pos={pos:?} start={start:?} curLine={cur_line:?} execute=false next=P-LEJIT-V8-WEBTOOLING-ACORN-SITE564-REENTRY-LOCAL-LANE-ADMISSION-GATE-2026-09-19",
                required_cursor_lane_slots,
                named(&missing_cursor_lane_slots),
            );
        }
        return false;
    }
    if witness {
        eprintln!(
            "[site564-reentry-local-lane-admission] site={site_pc} source_entry_pc={source_entry_pc} source_end_pc={source_end_pc} admitted=true required_lanes={:?} lane_values={:?} execute=true next=verify-site564-generated-cursor-reentry-parity",
            required_cursor_lane_slots,
            named(&required_cursor_lane_slots),
        );
    }
    true
}
