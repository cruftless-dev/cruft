use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub(super) struct RuntimeAvailabilityFuel {
    enabled: bool,
    remaining: u32,
    budget: u32,
    interrupt: Arc<AtomicBool>,
    timeout_depth: u32,
}

pub(super) struct RuntimeAvailabilityFuelSnapshot {
    enabled: bool,
    remaining: u32,
    budget: u32,
    interrupt: Arc<AtomicBool>,
    timeout_depth: u32,
}

impl RuntimeAvailabilityFuel {
    pub(super) fn new() -> Self {
        Self {
            enabled: false,
            remaining: 100_000,
            budget: 100_000,
            interrupt: Arc::new(AtomicBool::new(false)),
            timeout_depth: 0,
        }
    }

    pub(super) fn is_enabled(&self) -> bool {
        self.enabled
    }

    pub(super) fn enable(&mut self, budget: u32) {
        self.enabled = true;
        self.budget = budget.max(1);
        self.remaining = self.budget;
        self.interrupt.store(false, Ordering::Relaxed);
    }

    pub(super) fn interrupt_handle(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.interrupt)
    }

    pub(super) fn request_interrupt(&self) {
        self.interrupt.store(true, Ordering::Release);
    }

    #[inline]
    pub(super) fn interrupted(&self) -> bool {
        self.enabled && self.interrupt.load(Ordering::Acquire)
    }

    pub(super) fn enter_timeout(&mut self) -> RuntimeAvailabilityFuelSnapshot {
        let prior = RuntimeAvailabilityFuelSnapshot {
            enabled: self.enabled,
            remaining: self.remaining,
            budget: self.budget,
            interrupt: Arc::clone(&self.interrupt),
            timeout_depth: self.timeout_depth,
        };

        if self.timeout_depth == 0 {
            self.interrupt = Arc::new(AtomicBool::new(false));
        }
        self.timeout_depth = self.timeout_depth.saturating_add(1);
        self.enabled = true;
        self.budget = 10_000;
        self.remaining = self.budget;
        prior
    }

    pub(super) fn restore(&mut self, prior: RuntimeAvailabilityFuelSnapshot) {
        self.enabled = prior.enabled;
        self.remaining = prior.remaining;
        self.budget = prior.budget;
        self.interrupt = prior.interrupt;
        self.timeout_depth = prior.timeout_depth;
    }

    pub(super) fn tick(&mut self) -> Result<bool, crate::interp::RuntimeError> {
        self.remaining = self.remaining.wrapping_sub(1);
        if self.remaining != 0 {
            return Ok(false);
        }
        self.remaining = self.budget;
        if self.interrupt.load(Ordering::Relaxed) {
            return Err(crate::interp::RuntimeError::Interrupted);
        }
        Ok(true)
    }
}

impl Default for RuntimeAvailabilityFuel {
    fn default() -> Self {
        Self::new()
    }
}
