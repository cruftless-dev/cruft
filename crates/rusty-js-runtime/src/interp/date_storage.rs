use crate::value::ObjectRef;
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub(crate) struct DateStorage {
    branded: HashSet<ObjectRef>,
    values: HashMap<ObjectRef, f64>,
}

impl DateStorage {
    pub(crate) fn mark(&mut self, id: ObjectRef) {
        self.branded.insert(id);
    }

    pub(crate) fn is_date(&self, id: ObjectRef) -> bool {
        self.branded.contains(&id)
    }

    pub(crate) fn get_ms(&self, id: ObjectRef) -> Option<f64> {
        self.values.get(&id).copied()
    }

    pub(crate) fn set_ms(&mut self, id: ObjectRef, ms: f64) {
        self.branded.insert(id);
        self.values.insert(id, ms);
    }

    pub(crate) fn note_mirrored_property_write(&mut self, id: ObjectRef, value: Option<f64>) {
        match value {
            Some(value) => {
                self.values.insert(id, value);
            }
            None => {
                self.values.remove(&id);
            }
        }
    }
}
