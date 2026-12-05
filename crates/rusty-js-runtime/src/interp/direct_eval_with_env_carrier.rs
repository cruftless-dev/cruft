use super::{Frame, Runtime};
use crate::value::ObjectRef;

pub(super) struct PendingEvalWithEnvSnapshot {
    stack: Vec<ObjectRef>,
    active_with_count: usize,
}

impl PendingEvalWithEnvSnapshot {
    pub(super) fn capture(rt: &mut Runtime) -> Self {
        Self {
            stack: std::mem::take(&mut rt.direct_eval_pending.with_env_stack),
            active_with_count: std::mem::replace(
                &mut rt.direct_eval_pending.with_active_with_count,
                0,
            ),
        }
    }

    pub(super) fn restore(self, rt: &mut Runtime) {
        rt.direct_eval_pending.with_env_stack = self.stack;
        rt.direct_eval_pending.with_active_with_count = self.active_with_count;
    }
}

pub(super) fn publish_pending_eval_with_env_from_caller(rt: &mut Runtime, caller: &Frame<'_>) {
    rt.direct_eval_pending.with_env_stack = caller.with_env_stack.clone();
    rt.direct_eval_pending.with_active_with_count = caller
        .with_env_stack
        .len()
        .saturating_sub(caller.captured_with_env_count);
}
