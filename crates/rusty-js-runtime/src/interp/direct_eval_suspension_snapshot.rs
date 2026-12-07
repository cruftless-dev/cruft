use super::Runtime;
use crate::value::{CapturedBinding, ObjectRef, UpvalueCell, Value};
use std::collections::HashSet;

pub(super) struct PendingDirectEvalSuspensionSnapshot {
    outer_locals: Vec<(String, Value)>,
    outer_const_locals: HashSet<String>,
    outer_local_cells: Vec<(String, UpvalueCell)>,
    outer_captured_bindings: Vec<(String, CapturedBinding)>,
    with_env_stack: Vec<ObjectRef>,
    with_active_with_count: usize,
}

impl PendingDirectEvalSuspensionSnapshot {
    pub(super) fn take(rt: &mut Runtime) -> Self {
        Self {
            outer_locals: std::mem::take(&mut rt.direct_eval_pending.outer_locals),
            outer_const_locals: std::mem::take(&mut rt.direct_eval_pending.outer_const_locals),
            outer_local_cells: std::mem::take(&mut rt.direct_eval_pending.outer_local_cells),
            outer_captured_bindings: std::mem::take(
                &mut rt.direct_eval_pending.outer_captured_bindings,
            ),
            with_env_stack: std::mem::take(&mut rt.direct_eval_pending.with_env_stack),
            with_active_with_count: std::mem::replace(
                &mut rt.direct_eval_pending.with_active_with_count,
                0,
            ),
        }
    }

    pub(super) fn restore(self, rt: &mut Runtime) {
        rt.direct_eval_pending.outer_locals = self.outer_locals;
        rt.direct_eval_pending.outer_const_locals = self.outer_const_locals;
        rt.direct_eval_pending.outer_local_cells = self.outer_local_cells;
        rt.direct_eval_pending.outer_captured_bindings = self.outer_captured_bindings;
        rt.direct_eval_pending.with_env_stack = self.with_env_stack;
        rt.direct_eval_pending.with_active_with_count = self.with_active_with_count;
    }
}
