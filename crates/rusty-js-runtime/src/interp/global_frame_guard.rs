use super::Runtime;
use crate::value::ObjectRef;

pub(super) struct GlobalFrameGuardSnapshot {
    prior_global: Option<ObjectRef>,
    prior_frame_global: Option<ObjectRef>,
}

impl GlobalFrameGuardSnapshot {

    pub(super) fn root_values(&self) -> Vec<crate::value::Value> {
        [self.prior_global, self.prior_frame_global]
            .into_iter()
            .flatten()
            .map(crate::value::Value::Object)
            .collect()
    }

    pub(super) fn restore(self, rt: &mut Runtime) {
        rt.global_object = self.prior_global;
        rt.current_frame_global = self.prior_frame_global;
    }
}

impl Runtime {
    pub(super) fn frame_global_for_realm(&self, realm: usize) -> Option<ObjectRef> {
        self.realms
            .get(realm)
            .and_then(|record| record.global)
            .or(self.global_object)
    }

    pub(super) fn capture_global_frame_guard(&self) -> GlobalFrameGuardSnapshot {
        GlobalFrameGuardSnapshot {
            prior_global: self.global_object,
            prior_frame_global: self.current_frame_global,
        }
    }

    pub(super) fn apply_closure_creation_global_frame(&mut self, global: ObjectRef) {
        self.global_object = Some(global);

        self.current_frame_global = Some(global);
    }
}
