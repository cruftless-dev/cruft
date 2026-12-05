use crate::value::Value;
use rusty_host_dylib::Library;
use std::collections::HashMap;
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};

#[derive(Default)]
pub(crate) struct RuntimeNapiState {
    libs: Vec<Library>,
    envs: Vec<Box<crate::napi::NapiEnv>>,
    module_cache: HashMap<String, Value>,
    keepalive: Arc<AtomicUsize>,
}

impl RuntimeNapiState {
    pub(crate) fn new() -> Self {
        Self {
            keepalive: Arc::new(AtomicUsize::new(0)),
            ..Self::default()
        }
    }

    pub(crate) fn keepalive_handle(&self) -> Arc<AtomicUsize> {
        self.keepalive.clone()
    }

    pub(crate) fn keepalive_count(&self) -> usize {
        self.keepalive.load(Ordering::SeqCst)
    }

    pub(crate) fn set_keepalive_count_for_test(&self, count: usize) {
        self.keepalive.store(count, Ordering::SeqCst);
    }

    pub(crate) fn push_library(&mut self, lib: Library) {
        self.libs.push(lib);
    }

    pub(crate) unsafe fn last_library_symbol(&self, name: &[u8]) -> Option<usize> {
        self.libs
            .last()
            .and_then(|lib| lib.symbol(name).ok())
            .map(|sym| sym as usize)
    }

    pub(crate) fn teardown_envs(&mut self) {
        for env in self.envs.iter_mut() {
            env.teardown();
        }
    }

    pub(crate) fn leak_libraries_for_process_exit(&mut self) {
        if !self.libs.is_empty() {
            std::mem::forget(std::mem::take(&mut self.libs));
        }
    }

    pub(crate) fn push_env(&mut self, env: Box<crate::napi::NapiEnv>) {
        self.envs.push(env);
    }

    pub(crate) fn dead_wrapped_object_ids<F>(&self, is_dead: F) -> Vec<Vec<u32>>
    where
        F: Fn(rusty_js_gc::ObjectId) -> bool + Copy,
    {
        self.envs
            .iter()
            .map(|env| env.dead_wrapped_object_ids(is_dead))
            .collect()
    }

    pub(crate) fn clear_dead_weak_refs<F>(&mut self, is_dead: F)
    where
        F: Fn(rusty_js_gc::ObjectId) -> bool + Copy,
    {
        for env in self.envs.iter_mut() {
            env.clear_dead_weak_refs(is_dead);
        }
    }

    pub(crate) fn finalize_dead_wrapped_object_ids(&mut self, dead: &[Vec<u32>]) {
        for (env, dead_ids) in self.envs.iter_mut().zip(dead.iter()) {
            env.finalize_dead_wrapped_object_ids(dead_ids);
        }
    }

    pub(crate) fn cache_module(&mut self, url: String, exports: Value) {
        self.module_cache.insert(url, exports);
    }

    pub(crate) fn cached_module(&self, url: &str) -> Option<Value> {
        self.module_cache.get(url).cloned()
    }

    pub(crate) fn collect_roots<F>(
        &self,
        mut push_value_root: F,
        roots: &mut Vec<rusty_js_gc::ObjectId>,
    ) where
        F: FnMut(&Value, &mut Vec<rusty_js_gc::ObjectId>),
    {
        for value in self.module_cache.values() {
            push_value_root(value, roots);
        }
        for env in &self.envs {
            roots.extend(env.roots());
        }
    }
}
