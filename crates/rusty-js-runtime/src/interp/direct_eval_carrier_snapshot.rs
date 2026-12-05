use super::direct_eval_receiver_target_home::PendingEvalReceiverTargetHomeSnapshot;
use super::direct_eval_with_env_carrier::{
    publish_pending_eval_with_env_from_caller, PendingEvalWithEnvSnapshot,
};
use super::eval_directness_publish::EvalDirectnessPublishSnapshot;
use super::{Frame, Runtime};

pub(super) struct PendingDirectEvalCarrierSnapshot {
    super_context: Option<rusty_js_bytecode::DirectEvalSuperContext>,
    receiver_target_home: PendingEvalReceiverTargetHomeSnapshot,
    with_env: PendingEvalWithEnvSnapshot,
    directness_publish: EvalDirectnessPublishSnapshot,
}

impl PendingDirectEvalCarrierSnapshot {
    pub(super) fn capture_and_apply_for_direct_eval(
        rt: &mut Runtime,
        caller: &mut Frame<'_>,
        super_context: Option<rusty_js_bytecode::DirectEvalSuperContext>,
    ) -> Self {
        let snapshot = Self {
            super_context: rt.direct_eval_pending.super_context.take(),
            receiver_target_home: PendingEvalReceiverTargetHomeSnapshot::capture(rt),
            with_env: PendingEvalWithEnvSnapshot::capture(rt),
            directness_publish: rt.replace_pending_eval_directness_publish_for_direct_eval(),
        };
        rt.direct_eval_pending.super_context = super_context;
        rt.apply_pending_eval_receiver_target_home_from_caller(caller);
        publish_pending_eval_with_env_from_caller(rt, caller);
        snapshot
    }

    pub(super) fn restore(self, rt: &mut Runtime) {
        rt.restore_pending_eval_directness_publish(self.directness_publish);
        rt.direct_eval_pending.super_context = self.super_context;
        self.receiver_target_home.restore(rt);
        self.with_env.restore(rt);
    }
}
