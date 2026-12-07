use std::collections::HashMap;

use super::Runtime;

pub(crate) struct RuntimeGlobalVarPropertySlots {
    slots: HashMap<String, usize>,
    recent_slots: [Option<(String, usize)>; 8],
    recent_slot_cursor: usize,
}

impl Default for RuntimeGlobalVarPropertySlots {
    fn default() -> Self {
        Self {
            slots: HashMap::new(),
            recent_slots: std::array::from_fn(|_| None),
            recent_slot_cursor: 0,
        }
    }
}

impl RuntimeGlobalVarPropertySlots {
    pub(crate) fn cached(&mut self, name: &str) -> Option<usize> {
        if let Some(index) = self.recent_slots.iter().find_map(|recent| match recent {
            Some((recent_name, index)) if recent_name == name => Some(*index),
            _ => None,
        }) {
            return Some(index);
        }
        let index = self.slots.get(name).copied()?;
        self.remember_recent(name, index);
        Some(index)
    }

    pub(crate) fn remember(&mut self, name: &str, index: usize) {
        self.slots.insert(name.to_string(), index);
        self.remember_recent(name, index);
    }

    fn remember_recent(&mut self, name: &str, index: usize) {
        if let Some(existing) = self
            .recent_slots
            .iter_mut()
            .find(|recent| matches!(recent, Some((recent_name, _)) if recent_name == name))
        {
            *existing = Some((name.to_string(), index));
            return;
        }
        let slot = self.recent_slot_cursor % self.recent_slots.len();
        self.recent_slots[slot] = Some((name.to_string(), index));
        self.recent_slot_cursor = self.recent_slot_cursor.wrapping_add(1);
    }

    pub(crate) fn forget(&mut self, name: &str) {
        self.slots.remove(name);
        for recent in &mut self.recent_slots {
            if matches!(recent, Some((recent_name, _)) if recent_name == name) {
                *recent = None;
            }
        }
    }

    pub(crate) fn clear(&mut self) {
        self.slots.clear();
        self.recent_slots = std::array::from_fn(|_| None);
        self.recent_slot_cursor = 0;
    }
}

impl Runtime {
    pub(super) fn cached_global_var_property_slot(&mut self, name: &str) -> Option<usize> {
        self.global_var_property_slots.cached(name)
    }

    pub(super) fn remember_global_var_property_slot(&mut self, name: &str, index: usize) {
        self.global_var_property_slots.remember(name, index);
    }

    pub(super) fn forget_global_var_property_slot(&mut self, name: &str) {
        self.global_var_property_slots.forget(name);
    }

    pub(super) fn clear_global_var_property_slots(&mut self) {
        self.global_var_property_slots.clear();
    }
}
