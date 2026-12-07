use super::Runtime;
use crate::value::Value;
use rusty_js_gc::ObjectId;
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct HostRootRegistry {
    retained_roots: HashMap<String, Vec<Value>>,
    root_sources: Vec<fn(&Runtime, &mut Vec<ObjectId>)>,
}

impl HostRootRegistry {
    pub(super) fn retain(&mut self, key: impl Into<String>, values: Vec<Value>) {
        self.retained_roots.insert(key.into(), values);
    }

    pub(super) fn release(&mut self, key: &str) {
        self.retained_roots.remove(key);
    }

    pub(super) fn release_containing_owner(&mut self, rt: &Runtime, owner: usize) {
        self.retained_roots.retain(|_, values| {
            !values.iter().any(
                |value| matches!(value, Value::Object(id) if rt.heap.owner(*id) == Some(owner)),
            )
        });
    }

    pub(super) fn register_source(&mut self, provider: fn(&Runtime, &mut Vec<ObjectId>)) {
        self.root_sources.push(provider);
    }

    pub(super) fn sources_is_empty(&self) -> bool {
        self.root_sources.is_empty()
    }

    pub(super) fn collect_roots(&self, rt: &Runtime, roots: &mut Vec<ObjectId>) {
        for values in self.retained_roots.values() {
            for value in values {
                if let Value::Object(id) = value {
                    roots.push(*id);
                }
            }
        }
        for provider in &self.root_sources {
            provider(rt, roots);
        }
    }
}

impl Runtime {
    pub fn retain_host_roots(&mut self, key: impl Into<String>, values: Vec<Value>) {
        self.host_roots.retain(key, values);
    }

    pub fn release_host_roots(&mut self, key: &str) {
        self.host_roots.release(key);
    }

    pub fn release_host_roots_for_compartment(&mut self, owner: usize) {
        let mut roots = std::mem::take(&mut self.host_roots);
        roots.release_containing_owner(self, owner);
        self.host_roots = roots;
    }

    pub fn register_root_source(&mut self, provider: fn(&Runtime, &mut Vec<ObjectId>)) {
        self.host_roots.register_source(provider);
    }

    pub fn host_root_sources_is_empty(&self) -> bool {
        self.host_roots.sources_is_empty()
    }
}
