use super::Runtime;

#[derive(Debug, Default)]
pub(super) struct RuntimeEvalAliasSync {
    suppress_indirect_eval_alias_sync: bool,
}

impl RuntimeEvalAliasSync {
    pub(super) fn is_suppressed(&self) -> bool {
        self.suppress_indirect_eval_alias_sync
    }

    pub(super) fn suppress(&mut self) {
        self.suppress_indirect_eval_alias_sync = true;
    }

    pub(super) fn replace_suppressed(&mut self, suppressed: bool) -> bool {
        std::mem::replace(&mut self.suppress_indirect_eval_alias_sync, suppressed)
    }
}

impl Runtime {
    pub(crate) fn suppress_indirect_eval_alias_sync(&mut self) {
        self.eval_alias_sync.suppress();
    }

    pub(crate) fn indirect_eval_alias_sync_suppressed(&self) -> bool {
        self.eval_alias_sync.is_suppressed()
    }

    pub(crate) fn replace_indirect_eval_alias_sync_suppressed(&mut self, suppressed: bool) -> bool {
        self.eval_alias_sync.replace_suppressed(suppressed)
    }
}
