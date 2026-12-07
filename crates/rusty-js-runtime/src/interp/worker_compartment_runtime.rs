use std::collections::HashMap;

#[derive(Default)]
pub(crate) struct RuntimeWorkerCompartmentRuntime {
    scheduler: Option<rusty_js_gc::Scheduler>,
    pool: Option<rusty_js_gc::WorkerPool>,
    workers: HashMap<u64, usize>,
    next_compartment_id: u64,
}

impl RuntimeWorkerCompartmentRuntime {
    pub(crate) fn mint_compartment_id(&mut self) -> u64 {
        let id = self.next_compartment_id;
        self.next_compartment_id += 1;
        id
    }

    pub(crate) fn scheduler_is_none(&self) -> bool {
        self.scheduler.is_none()
    }

    pub(crate) fn scheduler_is_some(&self) -> bool {
        self.scheduler.is_some()
    }

    pub(crate) fn pool_is_none(&self) -> bool {
        self.pool.is_none()
    }

    pub(crate) fn pool_is_some(&self) -> bool {
        self.pool.is_some()
    }

    pub(crate) fn ensure_default_scheduler_pool(&mut self) {
        if self.scheduler.is_none() {
            let n = rusty_js_gc::WorkerPool::default_threads();
            self.scheduler = Some(rusty_js_gc::Scheduler::new(n));
            self.pool = Some(rusty_js_gc::WorkerPool::new(n));
        }
    }

    pub(crate) fn with_scheduler_pool<R>(
        &mut self,
        f: impl FnOnce(&mut rusty_js_gc::Scheduler, &rusty_js_gc::WorkerPool) -> R,
    ) -> Option<R> {
        match (self.scheduler.take(), self.pool.take()) {
            (Some(mut scheduler), Some(pool)) => {
                let result = f(&mut scheduler, &pool);
                self.scheduler = Some(scheduler);
                self.pool = Some(pool);
                Some(result)
            }
            (scheduler, pool) => {
                self.scheduler = scheduler;
                self.pool = pool;
                None
            }
        }
    }

    pub(crate) fn insert_worker(&mut self, cid: u64, worker_id: usize) {
        self.workers.insert(cid, worker_id);
    }

    pub(crate) fn remove_worker(&mut self, cid: u64) {
        self.workers.remove(&cid);
    }

    #[cfg(test)]
    pub(crate) fn worker_for_compartment(&self, cid: u64) -> Option<usize> {
        self.workers.get(&cid).copied()
    }

    #[cfg(test)]
    pub(crate) fn pool(&self) -> Option<&rusty_js_gc::WorkerPool> {
        self.pool.as_ref()
    }

    #[cfg(test)]
    pub(crate) fn set_pool_for_test(&mut self, pool: rusty_js_gc::WorkerPool) {
        self.pool = Some(pool);
    }

    #[cfg(test)]
    pub(crate) fn set_scheduler_for_test(&mut self, scheduler: rusty_js_gc::Scheduler) {
        self.scheduler = Some(scheduler);
    }

    pub(crate) fn shutdown(&mut self) {
        if let Some(pool) = self.pool.take() {
            pool.shutdown();
        }
        if let Some(scheduler) = self.scheduler.take() {
            scheduler.shutdown();
        }
    }
}
