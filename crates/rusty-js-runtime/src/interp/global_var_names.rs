use std::collections::HashSet;

use super::Runtime;

pub(crate) struct RuntimeGlobalVarNames {
    names: HashSet<String>,
    recent_names: [Option<String>; 8],
    recent_name_cursor: usize,
}

impl Default for RuntimeGlobalVarNames {
    fn default() -> Self {
        Self {
            names: HashSet::new(),
            recent_names: std::array::from_fn(|_| None),
            recent_name_cursor: 0,
        }
    }
}

impl RuntimeGlobalVarNames {
    pub(crate) fn insert(&mut self, name: impl Into<String>) {
        self.names.insert(name.into());
    }

    pub(crate) fn contains(&self, name: &str) -> bool {
        self.names.contains(name)
    }

    pub(crate) fn record(&mut self, name: &str) {
        if self
            .recent_names
            .iter()
            .any(|recent| recent.as_deref() == Some(name))
        {
            return;
        }
        self.names.insert(name.to_string());
        let slot = self.recent_name_cursor % self.recent_names.len();
        self.recent_names[slot] = Some(name.to_string());
        self.recent_name_cursor = self.recent_name_cursor.wrapping_add(1);
    }

    pub(crate) fn clear_recent(&mut self) {
        self.recent_names = std::array::from_fn(|_| None);
        self.recent_name_cursor = 0;
    }

    pub(crate) fn take_names(&mut self) -> HashSet<String> {
        self.clear_recent();
        std::mem::take(&mut self.names)
    }

    pub(crate) fn replace_names(&mut self, names: HashSet<String>) {
        self.names = names;
        self.clear_recent();
    }
}

impl Runtime {
    pub(super) fn clear_recent_global_var_names(&mut self) {
        self.global_var_names.clear_recent();
    }
}
