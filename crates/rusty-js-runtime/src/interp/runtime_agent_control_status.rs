use std::cell::{Cell, RefCell};
use std::sync::Arc;

use crate::agent_scheduler::{AgentControl, AgentControlQueue, AgentStatusCell};

pub(super) struct RuntimeAgentControlStatus {
    status: Arc<AgentStatusCell>,
    control: AgentControlQueue,
    terminate_requested: Cell<bool>,
    cancelled_tokens: RefCell<Vec<u64>>,
}

impl RuntimeAgentControlStatus {
    pub(super) fn new() -> Self {
        Self {
            status: Arc::new(AgentStatusCell::default()),
            control: Arc::new(std::sync::Mutex::new(std::collections::VecDeque::new())),
            terminate_requested: Cell::new(false),
            cancelled_tokens: RefCell::new(Vec::new()),
        }
    }

    pub(super) fn status_handle(&self) -> Arc<AgentStatusCell> {
        Arc::clone(&self.status)
    }

    pub(super) fn control_handle(&self) -> AgentControlQueue {
        Arc::clone(&self.control)
    }

    pub(super) fn drain_control(&self) -> Vec<AgentControl> {
        let drained: Vec<AgentControl> = self
            .control
            .lock()
            .map(|mut q| q.drain(..).collect())
            .unwrap_or_default();
        for control in &drained {
            match control {
                AgentControl::Terminate => self.terminate_requested.set(true),
                AgentControl::Cancel(token) => {
                    self.cancelled_tokens.borrow_mut().push(*token);
                }
            }
        }
        drained
    }

    pub(super) fn terminate_requested(&self) -> bool {
        self.terminate_requested.get()
    }

    pub(super) fn cancelled_tokens(&self) -> Vec<u64> {
        self.cancelled_tokens.borrow().clone()
    }

    pub(super) fn set_blocked(&self, blocked: bool) {
        self.status.set_blocked(blocked);
    }

    pub(super) fn set_last_error(&self, err: Option<String>) {
        self.status.set_last_error(err);
    }

    pub(super) fn set_heap_bytes(&self, bytes: usize) {
        self.status.set_heap_bytes(bytes);
    }
}

impl Default for RuntimeAgentControlStatus {
    fn default() -> Self {
        Self::new()
    }
}
