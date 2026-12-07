
use std::sync::{Mutex, OnceLock};

use crate::agent_scheduler::AgentScheduler;
use crate::interp::{AgentId, Runtime};
use crate::value::{JsString, Value};
use std::rc::Rc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LockSnapshot {
    pub name: String,
    pub mode: String,
    pub client_id: String,
}

#[derive(Debug)]
struct HeldLock {
    token: u64,
    agent_id: u64,
    name: String,
    mode: String,
}

#[derive(Clone, Debug)]
struct Waiter {
    agent_id: u64,
    name: String,
}

#[derive(Default)]
struct Coordinator {
    next_token: u64,
    held: Vec<HeldLock>,
    waiting: Vec<Waiter>,
}

fn coordinator() -> &'static Mutex<Coordinator> {
    static COORDINATOR: OnceLock<Mutex<Coordinator>> = OnceLock::new();
    COORDINATOR.get_or_init(|| Mutex::new(Coordinator::default()))
}

fn compatible(held: &[HeldLock], name: &str, mode: &str) -> bool {
    let same_name = held.iter().filter(|entry| entry.name == name);
    mode == "shared" && same_name.clone().all(|entry| entry.mode == "shared")
        || held.iter().all(|entry| entry.name != name)
}

pub fn can_acquire(name: &str, mode: &str) -> bool {
    let state = coordinator()
        .lock()
        .expect("web locks coordinator poisoned");
    compatible(&state.held, name, mode)
}

pub fn acquire(agent_id: u64, name: String, mode: String) -> Option<u64> {
    let mut state = coordinator()
        .lock()
        .expect("web locks coordinator poisoned");
    if !compatible(&state.held, &name, &mode) {
        return None;
    }
    state.next_token += 1;
    let token = state.next_token;
    let wait_name = name.clone();
    state.held.push(HeldLock {
        token,
        agent_id,
        name,
        mode,
    });
    state
        .waiting
        .retain(|waiter| waiter.agent_id != agent_id || waiter.name != wait_name);
    Some(token)
}

pub fn queue(agent_id: u64, name: String) {
    let mut state = coordinator()
        .lock()
        .expect("web locks coordinator poisoned");
    if !state
        .waiting
        .iter()
        .any(|waiter| waiter.agent_id == agent_id && waiter.name == name)
    {
        state.waiting.push(Waiter { agent_id, name });
    }
}

pub fn release(token: u64) {
    let waiters = {
        let mut state = coordinator()
            .lock()
            .expect("web locks coordinator poisoned");
        let Some(index) = state.held.iter().position(|entry| entry.token == token) else {
            return;
        };
        let name = state.held.remove(index).name;
        state
            .waiting
            .iter()
            .filter(|waiter| waiter.name == name)
            .cloned()
            .collect::<Vec<_>>()
    };
    for waiter in waiters {
        schedule_waiter(waiter);
    }
}

fn schedule_waiter(waiter: Waiter) {
    let name = waiter.name;
    let _ = AgentScheduler::global().post_completion(
        AgentId::from_raw(waiter.agent_id),
        Box::new(move |rt: &mut Runtime| {
            let Value::Object(navigator) = rt.global_get("navigator") else {
                return;
            };
            let Value::Object(locks) = rt.object_get(navigator, "locks") else {
                return;
            };
            let handler = rt.object_get(locks, "__cruft_web_locks_release_notify");
            if rt.is_callable(&handler) {
                let _ = rt.call_function(
                    handler,
                    Value::Object(locks),
                    vec![Value::String(Rc::new(JsString::from(name)))],
                );
            }
        }),
    );
}

pub fn release_agent(agent_id: u64) {
    let mut state = coordinator()
        .lock()
        .expect("web locks coordinator poisoned");
    state.held.retain(|entry| entry.agent_id != agent_id);
    state.waiting.retain(|waiter| waiter.agent_id != agent_id);
}

pub fn query(requesting_agent_id: u64) -> Vec<LockSnapshot> {
    let state = coordinator()
        .lock()
        .expect("web locks coordinator poisoned");
    let mut held: Vec<_> = state.held.iter().collect();

    held.sort_by_key(|entry| entry.agent_id != requesting_agent_id);
    held.into_iter()
        .map(|entry| LockSnapshot {
            name: entry.name.clone(),
            mode: entry.mode.clone(),
            client_id: entry.agent_id.to_string(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_locks_are_visible_across_agents_and_exclusive_is_not() {
        let first = acquire(900_001, "resource".into(), "shared".into()).unwrap();
        let second = acquire(900_002, "resource".into(), "shared".into()).unwrap();
        assert!(!can_acquire("resource", "exclusive"));
        let snapshot = query(900_001);
        assert!(snapshot.iter().any(|entry| entry.client_id == "900001"));
        assert!(snapshot.iter().any(|entry| entry.client_id == "900002"));
        release(first);
        release(second);
    }

    #[test]
    fn worker_cleanup_releases_only_its_own_records() {
        let worker = acquire(900_003, "worker-resource".into(), "exclusive".into()).unwrap();
        let main = acquire(900_004, "main-resource".into(), "exclusive".into()).unwrap();
        release_agent(900_003);
        assert!(can_acquire("worker-resource", "exclusive"));
        assert!(!can_acquire("main-resource", "exclusive"));
        release(worker);
        release(main);
    }
}
