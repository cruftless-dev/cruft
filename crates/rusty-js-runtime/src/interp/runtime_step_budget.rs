use super::RuntimeError;

#[derive(Default)]
pub(super) struct RuntimeStepBudget {
    limit: Option<u64>,
    used: u64,
}

#[derive(Clone, Copy)]
pub(super) struct RuntimeStepBudgetSnapshot {
    limit: Option<u64>,
    used: u64,
}

impl RuntimeStepBudget {
    pub(super) fn is_armed(&self) -> bool {
        self.limit.is_some()
    }

    pub(super) fn enter(&mut self, limit: u64) -> RuntimeStepBudgetSnapshot {
        let prior = RuntimeStepBudgetSnapshot {
            limit: self.limit,
            used: self.used,
        };
        self.limit = Some(limit.max(1));
        self.used = 0;
        prior
    }

    pub(super) fn restore(&mut self, prior: RuntimeStepBudgetSnapshot) {
        self.limit = prior.limit;
        self.used = prior.used;
    }

    pub(super) fn tick(&mut self) -> Result<(), RuntimeError> {
        if let Some(limit) = self.limit {
            self.used = self.used.saturating_add(1);
            if self.used > limit {
                return Err(RuntimeError::StepBudgetExceeded {
                    limit,
                    attempted: self.used,
                });
            }
        }
        Ok(())
    }
}
