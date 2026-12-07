use super::Runtime;

#[derive(Debug, Default)]
pub(super) struct RuntimeEvalBookkeeping {
    arguments_forbidden: bool,
    script_global_var_captures_exist: bool,
}

impl RuntimeEvalBookkeeping {
    pub(super) fn arguments_forbidden(&self) -> bool {
        self.arguments_forbidden
    }

    pub(super) fn set_arguments_forbidden(&mut self, forbidden: bool) {
        self.arguments_forbidden = forbidden;
    }

    pub(super) fn replace_arguments_forbidden(&mut self, forbidden: bool) -> bool {
        std::mem::replace(&mut self.arguments_forbidden, forbidden)
    }

    pub(super) fn script_global_var_captures_exist(&self) -> bool {
        self.script_global_var_captures_exist
    }

    pub(super) fn record_script_global_var_capture(&mut self) {
        self.script_global_var_captures_exist = true;
    }
}

impl Runtime {
    pub(crate) fn eval_arguments_forbidden(&self) -> bool {
        self.eval_bookkeeping.arguments_forbidden()
    }

    pub(crate) fn set_eval_arguments_forbidden(&mut self, forbidden: bool) {
        self.eval_bookkeeping.set_arguments_forbidden(forbidden);
    }

    pub(crate) fn replace_eval_arguments_forbidden(&mut self, forbidden: bool) -> bool {
        self.eval_bookkeeping.replace_arguments_forbidden(forbidden)
    }

    pub(crate) fn script_global_var_captures_exist(&self) -> bool {
        self.eval_bookkeeping.script_global_var_captures_exist()
    }

    pub(crate) fn record_script_global_var_capture(&mut self) {
        self.eval_bookkeeping.record_script_global_var_capture();
    }
}
