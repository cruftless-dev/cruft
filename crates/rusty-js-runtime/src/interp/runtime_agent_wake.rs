pub(super) type AgentWakeHandle = std::sync::Arc<(std::sync::Mutex<u64>, std::sync::Condvar)>;

pub(super) struct RuntimeAgentWake {
    handle: AgentWakeHandle,
}

impl RuntimeAgentWake {
    pub(super) fn new() -> Self {
        Self {
            handle: std::sync::Arc::new((std::sync::Mutex::new(0), std::sync::Condvar::new())),
        }
    }

    pub(super) fn handle(&self) -> AgentWakeHandle {
        self.handle.clone()
    }

    pub(super) fn generation(&self) -> u64 {
        self.handle
            .0
            .lock()
            .map(|generation| *generation)
            .unwrap_or(0)
    }

    pub(super) fn wake(&self) {
        let (lock, cv) = &*self.handle;
        if let Ok(mut generation) = lock.lock() {
            *generation = generation.wrapping_add(1);
            cv.notify_all();
        }
    }

    pub(super) fn wait_timeout(
        &self,
        observed_generation: u64,
        timeout: std::time::Duration,
    ) -> bool {
        let (lock, cv) = &*self.handle;
        let Ok(generation) = lock.lock() else {
            return false;
        };
        if *generation != observed_generation {
            return true;
        }
        match cv.wait_timeout_while(generation, timeout, |generation| {
            *generation == observed_generation
        }) {
            Ok((generation, _)) => *generation != observed_generation,
            Err(_) => false,
        }
    }
}
