use super::eval_helpers::{DirectEvalGlobalShadow, DirectEvalOverlay};
use crate::value::{PropertyDescriptor, Value};

#[derive(Default)]
pub(super) struct RuntimeDirectEvalGlobalShadows {
    stack: Vec<Vec<DirectEvalGlobalShadow>>,
}

impl RuntimeDirectEvalGlobalShadows {
    pub(super) fn is_empty(&self) -> bool {
        self.stack.is_empty()
    }

    pub(super) fn saved_global_for(&self, name: &str) -> Option<Value> {
        self.stack
            .iter()
            .find_map(|frame| {
                frame
                    .iter()
                    .find(|shadow| shadow.name == name)
                    .map(|shadow| shadow.saved_global.clone())
            })
            .flatten()
    }

    pub(super) fn push_frame(&mut self, frame: Vec<DirectEvalGlobalShadow>) {
        self.stack.push(frame);
    }

    pub(super) fn push_frame_from_overlay_descriptors(
        &mut self,
        saved: &[(DirectEvalOverlay, Option<PropertyDescriptor>)],
    ) -> bool {
        let frame: Vec<DirectEvalGlobalShadow> = saved
            .iter()
            .map(|(entry, old)| {
                let saved_global = self
                    .saved_global_for(&entry.name)
                    .or_else(|| old.as_ref().map(|desc| desc.value.clone()));
                DirectEvalGlobalShadow {
                    name: entry.name.clone(),
                    saved_global,
                }
            })
            .collect();
        if frame.is_empty() {
            false
        } else {
            self.push_frame(frame);
            true
        }
    }

    pub(super) fn pop_frame(&mut self) -> Option<Vec<DirectEvalGlobalShadow>> {
        self.stack.pop()
    }

    pub(super) fn pop_frame_if(&mut self, active: bool) -> Option<Vec<DirectEvalGlobalShadow>> {
        active.then(|| self.pop_frame()).flatten()
    }

    pub(super) fn names(&self) -> Vec<String> {
        let mut names = Vec::new();
        for frame in &self.stack {
            for shadow in frame {
                if !names.iter().any(|name| name == &shadow.name) {
                    names.push(shadow.name.clone());
                }
            }
        }
        names
    }

    pub(super) fn update_saved_globals(&mut self, values: &[(String, Option<Value>)]) {
        for frame in &mut self.stack {
            for shadow in frame {
                if let Some((_, value)) = values.iter().find(|(name, _)| name == &shadow.name) {
                    shadow.saved_global = value.clone();
                }
            }
        }
    }
}
