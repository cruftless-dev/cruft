use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use super::HostCompletionJob;

pub type HostCompletionInboxHandle = Arc<Mutex<VecDeque<HostCompletionJob>>>;

pub(super) struct RuntimeHostCompletionInbox {
    inbox: HostCompletionInboxHandle,
}

impl RuntimeHostCompletionInbox {
    pub(super) fn new() -> Self {
        Self {
            inbox: Arc::new(Mutex::new(VecDeque::new())),
        }
    }

    pub(super) fn host_completion_handle(&self) -> HostCompletionInboxHandle {
        self.inbox.clone()
    }

    pub(super) fn napi_main_handle(&self) -> HostCompletionInboxHandle {
        self.inbox.clone()
    }

    pub(super) fn enqueue(&self, job: HostCompletionJob) -> bool {
        Self::enqueue_to(&self.inbox, job)
    }

    pub fn enqueue_to(inbox: &HostCompletionInboxHandle, job: HostCompletionJob) -> bool {
        let Ok(mut inbox) = inbox.lock() else {
            return false;
        };
        inbox.push_back(job);
        true
    }

    pub(super) fn drain(&self) -> Vec<HostCompletionJob> {
        let inbox = self.inbox.clone();
        let mut q = match inbox.lock() {
            Ok(q) => q,
            Err(_) => return Vec::new(),
        };
        q.drain(..).collect()
    }

    pub(super) fn has_jobs(&self) -> bool {
        self.inbox.lock().map(|q| !q.is_empty()).unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{AgentId, Runtime};

    #[test]
    fn host_completion_inbox_is_napi_compatibility_queue() {
        let mut rt = Runtime::new_with_agent_id(AgentId::from_raw(41));
        assert!(std::sync::Arc::ptr_eq(
            &rt.host_completion_inbox_handle(),
            &rt.napi_main_inbox_handle()
        ));

        let ran = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let ran_for_job = ran.clone();
        assert!(
            rt.enqueue_host_completion(Box::new(move |_rt: &mut Runtime| {
                ran_for_job.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }))
        );

        assert!(rt.has_host_completion_jobs());
        assert_eq!(crate::napi::drain_main_inbox(&mut rt), 1);
        assert!(!rt.has_host_completion_jobs());
        assert_eq!(ran.load(std::sync::atomic::Ordering::SeqCst), 1);
    }

    #[test]
    fn host_completion_inbox_drops_queued_captures_when_runtime_drops() {
        struct DropFlag(std::sync::Arc<std::sync::atomic::AtomicBool>);
        impl Drop for DropFlag {
            fn drop(&mut self) {
                self.0.store(true, std::sync::atomic::Ordering::SeqCst);
            }
        }

        let dropped = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        {
            let rt = Runtime::new_with_agent_id(AgentId::from_raw(42));
            let flag = DropFlag(dropped.clone());
            assert!(
                rt.enqueue_host_completion(Box::new(move |_rt: &mut Runtime| {
                    let _keep_until_drop = &flag;
                    panic!("undrained host completion must not run during Runtime drop");
                }))
            );
            assert!(rt.has_host_completion_jobs());
        }

        assert!(
            dropped.load(std::sync::atomic::Ordering::SeqCst),
            "dropping an owner runtime must drop queued host completions and their captures"
        );
    }
}
