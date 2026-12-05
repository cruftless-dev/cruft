use super::Runtime;
use crate::value::{CapturedBinding, ObjectRef, UpvalueCell, Value};
use std::collections::HashSet;

pub(crate) struct PendingDirectEvalModuleCompileHandoff {
    pub(crate) super_context: Option<rusty_js_bytecode::DirectEvalSuperContext>,
    pub(crate) outer_locals: Vec<(String, Value)>,
    pub(crate) outer_const_locals: HashSet<String>,
    pub(crate) outer_local_cells: Vec<(String, UpvalueCell)>,
    pub(crate) outer_captured_bindings: Vec<(String, CapturedBinding)>,
    pub(crate) with_env_stack: Vec<ObjectRef>,
    pub(crate) with_active_with_count: usize,
}

#[derive(Clone)]
pub(crate) struct PendingDirectEvalEvalCompileHandoff {
    pub(crate) super_context: Option<rusty_js_bytecode::DirectEvalSuperContext>,
    pub(crate) outer_locals: Vec<(String, Value)>,
    pub(crate) outer_local_cells: Vec<(String, UpvalueCell)>,
    pub(crate) outer_captured_bindings: Vec<(String, CapturedBinding)>,
    pub(crate) with_env_stack: Vec<ObjectRef>,
    pub(crate) with_active_with_count: usize,
}

impl PendingDirectEvalEvalCompileHandoff {
    pub(crate) fn outer_local_names(&self) -> Vec<String> {
        self.outer_locals
            .iter()
            .map(|(name, _)| name.clone())
            .collect()
    }
}

impl Runtime {
    pub(crate) fn take_pending_direct_eval_module_compile_handoff(
        &mut self,
    ) -> PendingDirectEvalModuleCompileHandoff {
        PendingDirectEvalModuleCompileHandoff {
            super_context: self.direct_eval_pending.super_context.take(),
            outer_locals: std::mem::take(&mut self.direct_eval_pending.outer_locals),
            outer_const_locals: std::mem::take(&mut self.direct_eval_pending.outer_const_locals),
            outer_local_cells: std::mem::take(&mut self.direct_eval_pending.outer_local_cells),
            outer_captured_bindings: std::mem::take(
                &mut self.direct_eval_pending.outer_captured_bindings,
            ),
            with_env_stack: std::mem::take(&mut self.direct_eval_pending.with_env_stack),
            with_active_with_count: std::mem::replace(
                &mut self.direct_eval_pending.with_active_with_count,
                0,
            ),
        }
    }

    pub(crate) fn take_pending_direct_eval_eval_compile_handoff(
        &mut self,
    ) -> PendingDirectEvalEvalCompileHandoff {
        PendingDirectEvalEvalCompileHandoff {
            super_context: self.direct_eval_pending.super_context.take(),
            outer_locals: std::mem::take(&mut self.direct_eval_pending.outer_locals),
            outer_local_cells: std::mem::take(&mut self.direct_eval_pending.outer_local_cells),
            outer_captured_bindings: std::mem::take(
                &mut self.direct_eval_pending.outer_captured_bindings,
            ),
            with_env_stack: std::mem::take(&mut self.direct_eval_pending.with_env_stack),
            with_active_with_count: std::mem::replace(
                &mut self.direct_eval_pending.with_active_with_count,
                0,
            ),
        }
    }

    pub(crate) fn install_pending_direct_eval_eval_compile_handoff(
        &mut self,
        handoff: PendingDirectEvalEvalCompileHandoff,
    ) {
        self.direct_eval_pending.super_context = handoff.super_context;
        self.direct_eval_pending.outer_locals = handoff.outer_locals;
        self.direct_eval_pending.outer_local_cells = handoff.outer_local_cells;
        self.direct_eval_pending.outer_captured_bindings = handoff.outer_captured_bindings;
        self.direct_eval_pending.with_env_stack = handoff.with_env_stack;
        self.direct_eval_pending.with_active_with_count = handoff.with_active_with_count;
    }

    pub(crate) fn install_pending_eval_execution_context(
        &mut self,
        handoff: PendingDirectEvalEvalCompileHandoff,
        force_strict: bool,
        is_direct: bool,
        var_deletable: bool,
        publish_global_lexicals: bool,
    ) {
        self.install_pending_direct_eval_eval_compile_handoff(handoff);
        self.set_pending_eval_force_strict(force_strict);
        self.set_pending_eval_is_direct(is_direct);
        self.set_pending_eval_var_deletable(var_deletable);
        self.set_pending_publish_global_lexicals(publish_global_lexicals);
    }
}
