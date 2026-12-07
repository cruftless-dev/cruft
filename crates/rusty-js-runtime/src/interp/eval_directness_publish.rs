use super::Runtime;

#[derive(Debug, Default)]
pub(super) struct RuntimeEvalDirectnessPublish {
    is_direct: bool,
    publish_global_lexicals: bool,
}

#[derive(Debug)]
pub(super) struct EvalDirectnessPublishSnapshot {
    is_direct: bool,
    publish_global_lexicals: bool,
}

impl RuntimeEvalDirectnessPublish {
    pub(super) fn is_direct(&self) -> bool {
        self.is_direct
    }

    pub(super) fn set_direct(&mut self, is_direct: bool) {
        self.is_direct = is_direct;
    }

    pub(super) fn replace_direct(&mut self, is_direct: bool) -> bool {
        std::mem::replace(&mut self.is_direct, is_direct)
    }

    pub(super) fn publish_global_lexicals(&self) -> bool {
        self.publish_global_lexicals
    }

    pub(super) fn set_publish_global_lexicals(&mut self, publish: bool) {
        self.publish_global_lexicals = publish;
    }

    pub(super) fn replace_publish_global_lexicals(&mut self, publish: bool) -> bool {
        std::mem::replace(&mut self.publish_global_lexicals, publish)
    }

    pub(super) fn replace_for_direct_eval(&mut self) -> EvalDirectnessPublishSnapshot {
        EvalDirectnessPublishSnapshot {
            is_direct: std::mem::replace(&mut self.is_direct, true),
            publish_global_lexicals: std::mem::replace(&mut self.publish_global_lexicals, false),
        }
    }

    pub(super) fn restore(&mut self, snapshot: EvalDirectnessPublishSnapshot) {
        self.is_direct = snapshot.is_direct;
        self.publish_global_lexicals = snapshot.publish_global_lexicals;
    }
}

impl Runtime {
    pub(crate) fn pending_eval_is_direct(&self) -> bool {
        self.eval_directness_publish.is_direct()
    }

    pub(crate) fn set_pending_eval_is_direct(&mut self, is_direct: bool) {
        self.eval_directness_publish.set_direct(is_direct);
    }

    pub(crate) fn replace_pending_eval_is_direct(&mut self, is_direct: bool) -> bool {
        self.eval_directness_publish.replace_direct(is_direct)
    }

    pub(crate) fn pending_publish_global_lexicals(&self) -> bool {
        self.eval_directness_publish.publish_global_lexicals()
    }

    pub(crate) fn set_pending_publish_global_lexicals(&mut self, publish: bool) {
        self.eval_directness_publish
            .set_publish_global_lexicals(publish);
    }

    pub(crate) fn replace_pending_publish_global_lexicals(&mut self, publish: bool) -> bool {
        self.eval_directness_publish
            .replace_publish_global_lexicals(publish)
    }

    pub(super) fn replace_pending_eval_directness_publish_for_direct_eval(
        &mut self,
    ) -> EvalDirectnessPublishSnapshot {
        self.eval_directness_publish.replace_for_direct_eval()
    }

    pub(super) fn restore_pending_eval_directness_publish(
        &mut self,
        snapshot: EvalDirectnessPublishSnapshot,
    ) {
        self.eval_directness_publish.restore(snapshot);
    }
}
