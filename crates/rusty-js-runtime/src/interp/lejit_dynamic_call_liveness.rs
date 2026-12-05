use crate::value::{InternalKind, ObjectRef, Value};

use super::{value_kind_name, Runtime};

pub(super) struct DynamicCallGeneratedLivenessGate {
    callee_id: ObjectRef,
    prior_jit_disabled: bool,
}

impl DynamicCallGeneratedLivenessGate {
    pub(super) fn restore(self, rt: &Runtime) {
        if let InternalKind::Closure(closure) = &rt.obj(self.callee_id).internal_kind {
            closure.jit_disabled.set(self.prior_jit_disabled);
            eprintln!(
                "[dynamic-call-generated-liveness] phase=call-function-scoped-callee-jit-mouth-gate-restore callee={:?} prior_jit_disabled={} execute=true next=P-LEJIT-DYNAMIC-CALL-CALLFUNCTION-NESTED-JIT-MOUTH-GATE-2026-09-17",
                self.callee_id,
                self.prior_jit_disabled,
            );
        }
    }
}

impl Runtime {
    pub(super) fn enter_dynamic_call_generated_liveness_gate(
        &self,
        callee: &Value,
        argc: usize,
        active_generated_runtime: bool,
    ) -> Option<DynamicCallGeneratedLivenessGate> {
        if !active_generated_runtime {
            return None;
        }
        let callee_id = match callee {
            Value::Object(callee_id) => *callee_id,
            _ => return None,
        };
        let object = self.obj(callee_id);
        let InternalKind::Closure(closure) = &object.internal_kind else {
            return None;
        };
        let prior_jit_disabled = closure.jit_disabled.get();
        closure.jit_disabled.set(true);
        eprintln!(
            "[dynamic-call-generated-liveness] phase=call-function-scoped-callee-jit-mouth-gate callee={callee_id:?} callee_name={} prior_jit_disabled={prior_jit_disabled} argc={argc} execute=true next=P-LEJIT-DYNAMIC-CALL-CALLFUNCTION-NESTED-JIT-MOUTH-GATE-2026-09-17",
            closure.proto.display_name,
        );
        Some(DynamicCallGeneratedLivenessGate {
            callee_id,
            prior_jit_disabled,
        })
    }

    pub(super) fn trace_dynamic_call_generated_liveness_enter(
        &self,
        callee: &Value,
        argc: usize,
        active_generated_runtime: bool,
    ) {
        let (callee_kind, callee_name, callee_jit_disabled) = match callee {
            Value::Object(id) => {
                let object = self.obj(*id);
                match &object.internal_kind {
                    InternalKind::Closure(c) => (
                        "closure",
                        c.proto.display_name.to_string(),
                        c.jit_disabled.get().to_string(),
                    ),
                    InternalKind::Function(_) => {
                        ("function", "<native>".to_string(), "n/a".to_string())
                    }
                    InternalKind::BoundFunction(_) => {
                        ("bound-function", "<bound>".to_string(), "n/a".to_string())
                    }
                    _ => (
                        "object",
                        format!("{:?}", object.internal_kind),
                        "n/a".to_string(),
                    ),
                }
            }
            _ => (
                value_kind_name(callee),
                format!("{callee:?}"),
                "n/a".to_string(),
            ),
        };
        eprintln!(
            "[dynamic-call-generated-liveness] phase=call-function-enter call_depth={} active_generated_runtime={active_generated_runtime} callee_kind={callee_kind} callee_name={callee_name} callee_jit_disabled={callee_jit_disabled} argc={argc} next=P-LEJIT-DYNAMIC-CALL-METHOD0-NUMRET-CALLFUNCTION-REENTRY-CLASSIFIER-2026-09-09",
            self.call_depth,
        );
    }
}
