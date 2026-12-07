use super::{Frame, Runtime};
use crate::value::{ObjectRef, UpvalueCell, Value};

pub(crate) enum PendingEvalFrameReceiverMode {
    ScriptDirectEval,
    ModuleEval,
}

pub(super) struct PendingEvalReceiverTargetHomeSnapshot {
    this_value: Option<Value>,
    this_cell: Option<UpvalueCell>,
    derived_initial_this: Option<Value>,
    executing_function: Option<ObjectRef>,
    new_target: Option<Value>,
    new_target_allowed: bool,
    private_home: Option<ObjectRef>,
}

impl PendingEvalReceiverTargetHomeSnapshot {
    pub(super) fn capture(rt: &Runtime) -> Self {
        Self {
            this_value: rt.direct_eval_pending.this_value.clone(),
            this_cell: rt.direct_eval_pending.this_cell.clone(),
            derived_initial_this: rt.direct_eval_pending.derived_initial_this.clone(),
            executing_function: rt.direct_eval_pending.executing_function,
            new_target: rt.direct_eval_pending.new_target.clone(),
            new_target_allowed: rt.direct_eval_pending.new_target_allowed,
            private_home: rt.direct_eval_pending.private_home,
        }
    }

    pub(super) fn restore(self, rt: &mut Runtime) {
        rt.direct_eval_pending.this_value = self.this_value;
        rt.direct_eval_pending.this_cell = self.this_cell;
        rt.direct_eval_pending.derived_initial_this = self.derived_initial_this;
        rt.direct_eval_pending.executing_function = self.executing_function;
        rt.direct_eval_pending.new_target = self.new_target;
        rt.direct_eval_pending.new_target_allowed = self.new_target_allowed;
        rt.direct_eval_pending.private_home = self.private_home;
    }
}

impl Runtime {

    pub fn with_host_executing_function<T>(
        &mut self,
        function: ObjectRef,
        operation: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let prior = self.direct_eval_pending.executing_function;
        self.direct_eval_pending.executing_function = Some(function);
        let result = operation(self);
        self.direct_eval_pending.executing_function = prior;
        result
    }

    pub fn active_host_executing_function(&self) -> Option<ObjectRef> {
        self.direct_eval_pending.executing_function.or_else(|| {
            super::frame::ACTIVE_FRAME_ALIASES.with(|frames| {
                let ptr = frames.borrow().last().copied()?;

                Some(unsafe { (&*ptr).executing_function }).flatten()
            })
        })
    }

    pub(crate) fn apply_pending_eval_receiver_target_home_to_frame(
        &self,
        frame: &mut Frame<'_>,
        mode: PendingEvalFrameReceiverMode,
    ) {
        frame.this_value = self
            .direct_eval_pending
            .this_value
            .clone()
            .unwrap_or_else(|| frame.this_value.clone());
        frame.this_cell = self.direct_eval_pending.this_cell.clone();
        frame.derived_initial_this = self.direct_eval_pending.derived_initial_this.clone();
        frame.new_target = self.direct_eval_pending.new_target.clone();

        match mode {
            PendingEvalFrameReceiverMode::ScriptDirectEval => {
                frame.executing_function = self.direct_eval_pending.executing_function;
                frame.new_target_allowed = self.direct_eval_pending.new_target_allowed;
            }
            PendingEvalFrameReceiverMode::ModuleEval => {
                frame.executing_function = self.direct_eval_pending.executing_function;
                frame.private_home = self.direct_eval_pending.private_home;
            }
        }
    }

    pub(crate) fn apply_pending_eval_receiver_target_home_from_caller(
        &mut self,
        caller: &mut Frame<'_>,
    ) {
        if caller.this_cell.is_none() {
            caller.this_cell = Some(crate::value::new_upvalue_cell(caller.this_value_for_eval()));
        }
        self.direct_eval_pending.this_value = Some(caller.this_value_for_eval());
        self.direct_eval_pending.this_cell = caller.this_cell.clone();
        self.direct_eval_pending.derived_initial_this = caller.derived_initial_this.clone();
        self.direct_eval_pending.executing_function = caller
            .executing_function
            .or(self.direct_eval_pending.executing_function);
        self.direct_eval_pending.new_target = caller.new_target.clone();
        self.direct_eval_pending.new_target_allowed = caller.new_target_allowed;
        self.direct_eval_pending.private_home = caller.private_home;
    }
}
