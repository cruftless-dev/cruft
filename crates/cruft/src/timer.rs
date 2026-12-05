
use crate::node_stubs::{async_hooks_emit_destroy_for_global, async_hooks_emit_init_for_global};
use crate::register::{
    make_callable, make_callable_rooted, make_callable_with_length, native_function, new_object,
    register_method,
};
use rusty_js_runtime::promise::{new_promise, reject_promise, resolve_promise};
use rusty_js_runtime::value::{Object, ObjectRef};
use rusty_js_runtime::{AgentId, Runtime, RuntimeError, Value};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

const NODE_MAX_TIMER_DELAY_MS: f64 = 2_147_483_647.0;
const PROMISIFY_CUSTOM_KEY: &str = "@@sym:nodejs.util.promisify.custom";

pub(crate) fn internal_timeout_symbol(rt: &mut Runtime) -> Rc<String> {
    match rt.global_get("__cruft_internal_timers_k_timeout") {
        Value::Symbol(symbol) => symbol,
        _ => {
            let symbol = Rc::new("nodejs.internal.timers.kTimeout".to_string());
            rt.define_global_property(
                "__cruft_internal_timers_k_timeout",
                Value::Symbol(symbol.clone()),
            );
            symbol
        }
    }
}

#[derive(Clone)]
struct TimerEntry {
    agent_id: AgentId,
    id: u64,
    callback: Value,
    args: Vec<Value>,
    due_at: Instant,
    delay_ms: u64,

    refed: bool,

    repeat_ms: Option<u64>,

    async_context: HashMap<ObjectRef, Value>,

    async_resource: Option<ObjectRef>,
    diagnostic_label: Option<&'static str>,
}

#[derive(Clone)]
struct AdmittedOneShot {
    callback: Value,
    args: Vec<Value>,
    delay_ms: u64,
    refed: bool,
    async_resource: Option<ObjectRef>,
}

#[derive(Clone)]
struct AdmittedRepeat {
    entry: TimerEntry,
    next_due: Instant,
}

thread_local! {
    static TIMERS: RefCell<Vec<TimerEntry>> = RefCell::new(Vec::new());
    static NEXT_TIMER_ID: RefCell<u64> = RefCell::new(1);
    static TIMER_DELAY_WARNINGS: RefCell<HashSet<String>> = RefCell::new(HashSet::new());

    static ADMITTED_ONE_SHOTS: RefCell<HashMap<(AgentId, u64), AdmittedOneShot>> = RefCell::new(HashMap::new());
    static ADMITTED_REPEATS: RefCell<HashMap<(AgentId, u64), AdmittedRepeat>> = RefCell::new(HashMap::new());
    static ADMITTED_TIMER_JOBS: RefCell<HashMap<(AgentId, u64), u32>> = RefCell::new(HashMap::new());
    static ADMITTED_TIMER_LABELS: RefCell<HashMap<(AgentId, u64), Option<&'static str>>> = RefCell::new(HashMap::new());
    static CANCELLED_ADMITTED_ONE_SHOTS: RefCell<HashSet<(AgentId, u64)>> = RefCell::new(HashSet::new());
}

pub(crate) fn active_resource_types(rt: &Runtime) -> Vec<&'static str> {
    let agent_id = rt.agent_id();
    TIMERS.with(|timers| {
        let timers = timers.borrow();
        let mut pending = std::collections::HashSet::new();
        let mut kinds: Vec<_> = timers
            .iter()

            .filter(|entry| entry.agent_id == agent_id && entry.refed)
            .map(|entry| {
                pending.insert(entry.id);
                match entry.diagnostic_label {
                    Some(label) if label.starts_with("Immediate.") => "Immediate",
                    _ => "Timeout",
                }
            })
            .collect();
        ADMITTED_TIMER_LABELS.with(|labels| {
            for ((entry_agent, id), label) in labels.borrow().iter() {
                if *entry_agent == agent_id
                    && !pending.contains(id)
                    && !matches!(label, Some(name) if name.starts_with("Immediate."))
                {
                    kinds.push("Timeout");
                }
            }
        });
        kinds
    })
}

fn timer_phase_counters_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        std::env::var("CRUFT_TIMER_PHASE_COUNTERS")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(false)
    })
}

fn record_timer_phase(phase: &'static str, elapsed_ns: u64) {
    if !timer_phase_counters_enabled() {
        return;
    }
    static SET_CALLS: AtomicU64 = AtomicU64::new(0);
    static CLEAR_CALLS: AtomicU64 = AtomicU64::new(0);
    static NORMALIZE_NS: AtomicU64 = AtomicU64::new(0);
    static EXTRA_ARGS_NS: AtomicU64 = AtomicU64::new(0);
    static REGISTER_NS: AtomicU64 = AtomicU64::new(0);
    static HANDLE_NS: AtomicU64 = AtomicU64::new(0);
    static SET_TOTAL_NS: AtomicU64 = AtomicU64::new(0);
    static ID_NS: AtomicU64 = AtomicU64::new(0);
    static CANCEL_NS: AtomicU64 = AtomicU64::new(0);
    static RELEASE_NS: AtomicU64 = AtomicU64::new(0);
    static CLEAR_TOTAL_NS: AtomicU64 = AtomicU64::new(0);

    let bucket = match phase {
        "normalize" => &NORMALIZE_NS,
        "extra_args" => &EXTRA_ARGS_NS,
        "register" => &REGISTER_NS,
        "handle" => &HANDLE_NS,
        "set_total" => &SET_TOTAL_NS,
        "id" => &ID_NS,
        "cancel" => &CANCEL_NS,
        "release" => &RELEASE_NS,
        "clear_total" => &CLEAR_TOTAL_NS,
        _ => return,
    };
    bucket.fetch_add(elapsed_ns, Ordering::Relaxed);
    match phase {
        "set_total" => {
            let calls = SET_CALLS.fetch_add(1, Ordering::Relaxed) + 1;
            if calls <= 8 || calls.is_power_of_two() {
                let avg = |counter: &AtomicU64| counter.load(Ordering::Relaxed) / calls;
                eprintln!(
                    "[timer-phase] kind=set calls={} avg_normalize_ns={} avg_extra_args_ns={} avg_register_ns={} avg_handle_ns={} avg_total_ns={}",
                    calls,
                    avg(&NORMALIZE_NS),
                    avg(&EXTRA_ARGS_NS),
                    avg(&REGISTER_NS),
                    avg(&HANDLE_NS),
                    avg(&SET_TOTAL_NS)
                );
            }
        }
        "clear_total" => {
            let calls = CLEAR_CALLS.fetch_add(1, Ordering::Relaxed) + 1;
            if calls <= 8 || calls.is_power_of_two() {
                let avg = |counter: &AtomicU64| counter.load(Ordering::Relaxed) / calls;
                eprintln!(
                    "[timer-phase] kind=clear calls={} avg_id_ns={} avg_cancel_ns={} avg_release_ns={} avg_total_ns={}",
                    calls,
                    avg(&ID_NS),
                    avg(&CANCEL_NS),
                    avg(&RELEASE_NS),
                    avg(&CLEAR_TOTAL_NS)
                );
            }
        }
        _ => {}
    }
}

fn next_id() -> u64 {
    NEXT_TIMER_ID.with(|c| {
        let mut c = c.borrow_mut();
        let id = *c;
        *c += 1;
        id
    })
}

fn timer_root_key(id: u64) -> String {
    format!("timer:{id}")
}

fn timeout_proto_root_key() -> &'static str {
    "timer:timeout_proto"
}

fn timer_abort_root_key(id: u64) -> String {
    format!("timer_abort:{id}")
}

fn set_timer_id(rt: &mut Runtime, object: ObjectRef, id: u64) {
    rt.obj_mut(object)
        .set_own("__timer_id".into(), Value::Number(id as f64));
}

fn get_timer_id(rt: &Runtime, object: ObjectRef) -> Option<u64> {
    match rt
        .obj(object)
        .get_own("__timer_id")
        .map(|d| d.value.clone())
    {
        Some(Value::Number(n)) if n.is_finite() && n >= 0.0 => Some(n as u64),
        _ => None,
    }
}

fn register_with_id(
    rt: &mut Runtime,
    id: u64,
    callback: Value,
    args: Vec<Value>,
    delay_ms: u64,
    repeat: bool,
    async_resource: Option<ObjectRef>,
) {
    let continuation_policy = match &callback {
        Value::Object(callback) => rt.compartment_continuation_policy(*callback),
        _ => None,
    }
    .or_else(|| rt.active_compartment_continuation_policy());

    let callback = match rt.engine_helpers.get("__cruft_host_process") {
        Some(Value::Object(process)) => match rt.object_get(*process, "domain") {
            Value::Object(domain)
                if matches!(
                    rt.object_get(domain, "__domain_handle__"),
                    Value::Boolean(true)
                ) =>
            {
                let bind = rt.object_get(domain, "bind");
                if rt.is_callable(&bind) {
                    rt.call_function(bind, Value::Object(domain), vec![callback.clone()])
                        .unwrap_or(callback)
                } else {
                    callback
                }
            }
            _ => callback,
        },
        _ => match rt.global_get("process") {
            Value::Object(process) => match rt.object_get(process, "domain") {
                Value::Object(domain)
                    if matches!(
                        rt.object_get(domain, "__domain_handle__"),
                        Value::Boolean(true)
                    ) =>
                {
                    let bind = rt.object_get(domain, "bind");
                    if rt.is_callable(&bind) {
                        rt.call_function(bind, Value::Object(domain), vec![callback.clone()])
                            .unwrap_or(callback)
                    } else {
                        callback
                    }
                }
                _ => callback,
            },
            _ => callback,
        },
    };
    if let (Some(policy), Value::Object(callback)) = (continuation_policy, &callback) {
        rt.register_compartment_continuation_policy(*callback, policy);
    }
    let due_at = Instant::now() + Duration::from_millis(delay_ms);
    let repeat_ms = if repeat { Some(delay_ms.max(1)) } else { None };
    let mut async_context = rt.als_context.clone();
    if let Some(Value::Object(process)) = rt.engine_helpers.get("__cruft_host_process") {
        async_context.insert(*process, rt.object_get(*process, "domain"));
    }
    let mut roots = Vec::with_capacity(args.len() + 1);
    roots.push(callback.clone());
    roots.extend(args.iter().cloned());
    roots.extend(async_context.keys().copied().map(Value::Object));
    roots.extend(async_context.values().cloned());
    if let Some(resource) = async_resource {
        roots.push(Value::Object(resource));
    }
    rt.retain_host_roots(timer_root_key(id), roots);
    let agent_id = rt.agent_id();
    TIMERS.with(|t| {
        t.borrow_mut().push(TimerEntry {
            agent_id,
            id,
            callback,
            args,
            due_at,
            delay_ms,
            refed: true,
            repeat_ms,
            async_context,
            async_resource,
            diagnostic_label: None,
        });
    });
}

fn set_diagnostic_label(rt: &Runtime, id: u64, label: &'static str) {
    let agent_id = rt.agent_id();
    TIMERS.with(|timers| {
        if let Some(entry) = timers
            .borrow_mut()
            .iter_mut()
            .find(|entry| entry.agent_id == agent_id && entry.id == id)
        {
            entry.diagnostic_label = Some(label);
        }
    });
}

fn set_refed(rt: &Runtime, id: u64, refed: bool) {
    let agent_id = rt.agent_id();
    TIMERS.with(|t| {
        if let Some(entry) = t
            .borrow_mut()
            .iter_mut()
            .find(|entry| entry.agent_id == agent_id && entry.id == id)
        {
            entry.refed = refed;
        }
    });

    ADMITTED_REPEATS.with(|repeats| {
        if let Some(admitted) = repeats.borrow_mut().get_mut(&(agent_id, id)) {
            admitted.entry.refed = refed;
        }
    });
}

fn is_refed(rt: &Runtime, id: u64) -> bool {
    let agent_id = rt.agent_id();
    TIMERS.with(|t| {
        t.borrow()
            .iter()
            .find(|entry| entry.agent_id == agent_id && entry.id == id)
            .map(|entry| entry.refed)
            .unwrap_or(false)
    })
}

fn timer_extra_args(args: &[Value], start: usize) -> Vec<Value> {
    if args.len() <= start {
        Vec::new()
    } else {
        args[start..].to_vec()
    }
}

fn normalize_timer_delay(rt: &mut Runtime, v: Option<&Value>) -> u64 {
    let Some(Value::Number(n)) = v else {
        return 0;
    };
    let warning = if n.is_nan() {
        Some((
            "TimeoutNaNWarning",
            format!("{} is not a number.", node_delay_label(*n)),
        ))
    } else if *n < 0.0 {
        Some((
            "TimeoutNegativeWarning",
            format!("{} is a negative number.", node_delay_label(*n)),
        ))
    } else if !n.is_finite() || *n > NODE_MAX_TIMER_DELAY_MS {
        Some((
            "TimeoutOverflowWarning",
            format!(
                "{} does not fit into a 32-bit signed integer.",
                node_delay_label(*n)
            ),
        ))
    } else {
        None
    };
    if let Some((kind, detail)) = warning {

        let first_of_kind = kind == "TimeoutOverflowWarning"
            || TIMER_DELAY_WARNINGS.with(|warnings| warnings.borrow_mut().insert(kind.to_string()));
        if first_of_kind {
            emit_timer_delay_warning(rt, kind, detail);
        }
        return 1;
    }

    (*n as u64).max(1)
}

fn emit_timer_delay_warning(rt: &mut Runtime, kind: &str, detail: String) {

    let Value::Object(process) = rt.global_get("__cruft_node_process") else {
        return;
    };
    let emit_warning = rt.object_get(process, "emitWarning");
    if !rt.is_callable(&emit_warning) {
        return;
    }
    let options = new_object(rt);
    rt.object_set(
        options,
        "type".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(kind))),
    );
    let _ = rt.call_function(
        emit_warning,
        Value::Object(process),
        vec![
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(format!(
                "{detail}\nTimeout duration was set to 1."
            )))),
            Value::Object(options),
        ],
    );
}

fn node_delay_label(n: f64) -> String {
    if n.is_nan() {
        "NaN".to_string()
    } else if n == f64::INFINITY {
        "Infinity".to_string()
    } else if n == f64::NEG_INFINITY {
        "-Infinity".to_string()
    } else {
        n.to_string()
    }
}

fn cancel(rt: &Runtime, id: u64) -> bool {
    let agent_id = rt.agent_id();
    let removed = TIMERS.with(|t| {
        let mut timers = t.borrow_mut();
        if let Some(pos) = timers
            .iter()
            .position(|e| e.agent_id == agent_id && e.id == id)
        {
            timers.remove(pos);
            true
        } else {
            false
        }
    });
    if removed {
        let key = (agent_id, id);
        ADMITTED_TIMER_JOBS.with(|admitted| {
            if admitted.borrow().contains_key(&key) {
                CANCELLED_ADMITTED_ONE_SHOTS.with(|cancelled| {
                    cancelled.borrow_mut().insert(key);
                });
            }
        });
    }
    removed
}

pub fn reconcile_repeat_handle(rt: &mut Runtime, id: u64, handle: ObjectRef) {
    let disabled_timeout =
        matches!(rt.object_get(handle, "_idleTimeout"), Value::Number(n) if n <= 0.0);
    let disabled_callback = matches!(rt.object_get(handle, "_onTimeout"), Value::Null);
    if disabled_timeout || disabled_callback {
        if cancel(rt, id) {
            release_roots(rt, id);
        }
    }
}

pub fn cancel_admitted_one_shot(rt: &Runtime, id: u64) -> bool {
    let key = (rt.agent_id(), id);
    ADMITTED_ONE_SHOTS.with(|admitted| {
        if !admitted.borrow().contains_key(&key) {
            return false;
        }
        CANCELLED_ADMITTED_ONE_SHOTS.with(|cancelled| {
            cancelled.borrow_mut().insert(key);
        });
        ADMITTED_TIMER_LABELS.with(|labels| {
            labels.borrow_mut().remove(&key);
        });
        true
    })
}

pub fn cancel_admitted_timer_jobs(rt: &Runtime, id: u64) -> bool {
    let key = (rt.agent_id(), id);
    ADMITTED_TIMER_JOBS.with(|admitted| {
        if !admitted.borrow().contains_key(&key) {
            return false;
        }
        CANCELLED_ADMITTED_ONE_SHOTS.with(|cancelled| {
            cancelled.borrow_mut().insert(key);
        });
        ADMITTED_TIMER_LABELS.with(|labels| {
            labels.borrow_mut().remove(&key);
        });
        true
    })
}

pub fn take_admitted_one_shot_cancellation(rt: &Runtime, id: u64) -> bool {
    let key = (rt.agent_id(), id);
    let cancelled =
        CANCELLED_ADMITTED_ONE_SHOTS.with(|cancelled| cancelled.borrow().contains(&key));
    if cancelled {
        ADMITTED_ONE_SHOTS.with(|admitted| {
            admitted.borrow_mut().remove(&key);
        });
    }
    cancelled
}

pub fn finish_admitted_one_shot(rt: &Runtime, id: u64) {
    ADMITTED_ONE_SHOTS.with(|admitted| {
        admitted.borrow_mut().remove(&(rt.agent_id(), id));
    });
}

pub fn finish_admitted_timer_job(rt: &Runtime, id: u64) {
    let key = (rt.agent_id(), id);
    let last_job = ADMITTED_TIMER_JOBS.with(|admitted| {
        let mut admitted = admitted.borrow_mut();
        let Some(count) = admitted.get_mut(&key) else {
            return true;
        };
        *count -= 1;
        if *count == 0 {
            admitted.remove(&key);
            true
        } else {
            false
        }
    });
    if last_job {
        ADMITTED_TIMER_LABELS.with(|labels| {
            labels.borrow_mut().remove(&key);
        });
        CANCELLED_ADMITTED_ONE_SHOTS.with(|cancelled| {
            cancelled.borrow_mut().remove(&key);
        });
    }
}

pub fn rearm_admitted_repeat(rt: &Runtime, id: u64) -> bool {
    let key = (rt.agent_id(), id);
    let admitted = ADMITTED_REPEATS.with(|repeats| repeats.borrow_mut().remove(&key));
    let Some(mut admitted) = admitted else {
        return false;
    };
    if CANCELLED_ADMITTED_ONE_SHOTS.with(|cancelled| cancelled.borrow().contains(&key)) {
        return false;
    }
    admitted.entry.due_at = admitted.next_due.max(Instant::now());
    TIMERS.with(|timers| timers.borrow_mut().push(admitted.entry));
    true
}

fn refresh_admitted_one_shot(rt: &mut Runtime, id: u64) -> bool {
    let entry =
        ADMITTED_ONE_SHOTS.with(|admitted| admitted.borrow().get(&(rt.agent_id(), id)).cloned());
    let Some(entry) = entry else {
        return false;
    };
    register_with_id(
        rt,
        id,
        entry.callback,
        entry.args,
        entry.delay_ms,
        false,
        entry.async_resource,
    );
    set_refed(rt, id, entry.refed);
    true
}

pub fn promote_admitted_one_shot_repeat(rt: &mut Runtime, id: u64) -> bool {
    let entry =
        ADMITTED_ONE_SHOTS.with(|admitted| admitted.borrow().get(&(rt.agent_id(), id)).cloned());
    let Some(entry) = entry else {
        return false;
    };
    let Some(handle) = entry.async_resource else {
        return false;
    };
    let Value::Number(repeat) = rt.object_get(handle, "_repeat") else {
        return false;
    };
    if !repeat.is_finite() || repeat <= 0.0 {
        return false;
    }
    let repeat_ms = normalize_timer_delay(rt, Some(&Value::Number(repeat)));
    register_with_id(
        rt,
        id,
        entry.callback,
        entry.args,
        repeat_ms,
        true,
        Some(handle),
    );
    set_refed(rt, id, entry.refed);
    true
}

fn refresh_pending_timer(rt: &Runtime, id: u64) -> bool {
    let agent_id = rt.agent_id();
    TIMERS.with(|timers| {
        let mut timers = timers.borrow_mut();
        let Some(entry) = timers
            .iter_mut()
            .find(|entry| entry.agent_id == agent_id && entry.id == id)
        else {
            return false;
        };
        entry.due_at = Instant::now() + Duration::from_millis(entry.delay_ms);
        true
    })
}

pub fn release_roots(rt: &mut Runtime, id: u64) {
    rt.release_host_roots(&timer_root_key(id));
}

pub fn expire_timer(rt: &mut Runtime, id: u64) {
    let key = (rt.agent_id(), id);
    let admitted_repeat =
        ADMITTED_REPEATS.with(|repeats| repeats.borrow_mut().remove(&key).is_some());
    if cancel(rt, id) || cancel_admitted_timer_jobs(rt, id) || admitted_repeat {
        release_roots(rt, id);
    }
}

pub fn has_pending(rt: &Runtime) -> bool {
    let agent_id = rt.agent_id();
    TIMERS.with(|t| {
        t.borrow()
            .iter()
            .any(|entry| entry.agent_id == agent_id && entry.refed)
    })
}

pub fn next_due_ms(rt: &Runtime) -> Option<u64> {
    let agent_id = rt.agent_id();
    let now = Instant::now();
    TIMERS.with(|t| {
        t.borrow()
            .iter()
            .filter(|entry| entry.agent_id == agent_id)
            .map(|e| {
                if e.due_at <= now {
                    0
                } else {
                    (e.due_at - now).as_millis() as u64
                }
            })
            .min()
    })
}

pub fn drain_due_pairs() -> Vec<(
    u64,
    Value,
    Vec<Value>,
    bool,
    HashMap<ObjectRef, Value>,
    Option<ObjectRef>,
    Option<&'static str>,
)> {
    drain_due_pairs_for_agent(AgentId::DEFAULT, true)
}

pub fn drain_due_pairs_for_runtime(
    rt: &Runtime,
) -> Vec<(
    u64,
    Value,
    Vec<Value>,
    bool,
    HashMap<ObjectRef, Value>,
    Option<ObjectRef>,
    Option<&'static str>,
)> {
    drain_due_pairs_for_agent(rt.agent_id(), true)
}

pub fn drain_due_pairs_for_runtime_with_liveness(
    rt: &Runtime,
    has_other_referenced_work: bool,
) -> Vec<(
    u64,
    Value,
    Vec<Value>,
    bool,
    HashMap<ObjectRef, Value>,
    Option<ObjectRef>,
    Option<&'static str>,
)> {
    drain_due_pairs_for_agent(rt.agent_id(), has_other_referenced_work)
}

fn drain_due_pairs_for_agent(
    agent_id: AgentId,
    allow_unref: bool,
) -> Vec<(
    u64,
    Value,
    Vec<Value>,
    bool,
    HashMap<ObjectRef, Value>,
    Option<ObjectRef>,
    Option<&'static str>,
)> {
    let now = Instant::now();
    let mut fired: Vec<(
        u64,
        Value,
        Vec<Value>,
        bool,
        HashMap<ObjectRef, Value>,
        Option<ObjectRef>,
        Option<&'static str>,
    )> = Vec::new();
    let mut fired_due = Vec::new();
    TIMERS.with(|t| {
        let mut t = t.borrow_mut();
        let mut keep: Vec<TimerEntry> = Vec::with_capacity(t.len());
        for e in t.drain(..) {
            if e.agent_id == agent_id && e.due_at <= now && (e.refed || allow_unref) {
                ADMITTED_TIMER_JOBS.with(|admitted| {
                    *admitted.borrow_mut().entry((e.agent_id, e.id)).or_default() += 1;
                });
                ADMITTED_TIMER_LABELS.with(|labels| {
                    labels
                        .borrow_mut()
                        .insert((e.agent_id, e.id), e.diagnostic_label);
                });
                if let Some(ms) = e.repeat_ms {
                    fired_due.push(e.due_at);
                    fired.push((
                        e.id,
                        e.callback.clone(),
                        e.args.clone(),
                        true,
                        e.async_context.clone(),
                        e.async_resource,
                        e.diagnostic_label,
                    ));
                    ADMITTED_REPEATS.with(|admitted| {
                        admitted.borrow_mut().insert(
                            (e.agent_id, e.id),
                            AdmittedRepeat {
                                next_due: e.due_at + Duration::from_millis(ms),
                                entry: e,
                            },
                        );
                    });
                } else {
                    ADMITTED_ONE_SHOTS.with(|admitted| {
                        admitted.borrow_mut().insert(
                            (e.agent_id, e.id),
                            AdmittedOneShot {
                                callback: e.callback.clone(),
                                args: e.args.clone(),
                                delay_ms: e.delay_ms,
                                refed: e.refed,
                                async_resource: e.async_resource,
                            },
                        );
                    });
                    fired_due.push(e.due_at);
                    fired.push((
                        e.id,
                        e.callback.clone(),
                        e.args.clone(),
                        false,
                        e.async_context,
                        e.async_resource,
                        e.diagnostic_label,
                    ));
                }
            } else {
                keep.push(e);
            }
        }
        *t = keep;
    });
    let mut ordered: Vec<_> = fired.into_iter().zip(fired_due).collect();
    ordered.sort_by_key(|(_, due_at)| *due_at);
    let fired = ordered.into_iter().map(|(entry, _)| entry).collect();
    fired
}

pub fn roots_for_callback(cb: &Value, args: &[Value]) -> Vec<ObjectRef> {
    let mut roots = Vec::new();
    if let Value::Object(id) = cb {
        roots.push(*id);
    }
    for arg in args {
        if let Value::Object(id) = arg {
            roots.push(*id);
        }
    }
    roots
}

pub fn roots_for_callback_with_resource(
    cb: &Value,
    args: &[Value],
    async_resource: Option<ObjectRef>,
) -> Vec<ObjectRef> {
    let mut roots = roots_for_callback(cb, args);
    if let Some(resource) = async_resource {
        roots.push(resource);
    }
    roots
}

pub fn install(rt: &mut Runtime) {
    fn make_timeout_obj(rt: &mut Runtime, id: u64, proto: ObjectRef) -> ObjectRef {
        let o = rt.alloc_object(Object::new_ordinary());
        rt.set_object_prototype_internal(o, Some(proto));
        set_timer_id(rt, o, id);
        o
    }

    let timeout_proto = rt.alloc_object(Object::new_ordinary());
    register_method(rt, timeout_proto, "ref", |rt, _args| {
        if let Value::Object(id) = rt.current_this() {
            if let Some(timer_id) = get_timer_id(rt, id) {
                set_refed(rt, timer_id, true);
            }
        }
        Ok(rt.current_this())
    });
    register_method(rt, timeout_proto, "unref", |rt, _args| {
        if let Value::Object(id) = rt.current_this() {
            if let Some(timer_id) = get_timer_id(rt, id) {
                set_refed(rt, timer_id, false);
            }
        }
        Ok(rt.current_this())
    });
    register_method(rt, timeout_proto, "hasRef", |rt, _args| {
        Ok(Value::Boolean(match rt.current_this() {
            Value::Object(id) => get_timer_id(rt, id)
                .map(|timer_id| is_refed(rt, timer_id))
                .unwrap_or(false),
            _ => false,
        }))
    });
    register_method(rt, timeout_proto, "refresh", |rt, _args| {
        if let Value::Object(handle) = rt.current_this() {
            if let Some(timer_id) = get_timer_id(rt, handle) {
                if refresh_admitted_one_shot(rt, timer_id) || refresh_pending_timer(rt, timer_id) {
                    return Ok(Value::Object(handle));
                }
            }
        }
        Ok(rt.current_this())
    });
    register_method(rt, timeout_proto, "@@toPrimitive", |rt, _args| {
        Ok(match rt.current_this() {
            Value::Object(id) => get_timer_id(rt, id)
                .map(|id| Value::Number(id as f64))
                .unwrap_or(Value::Number(0.0)),
            _ => Value::Number(0.0),
        })
    });

    let to_prim = rt.object_get(timeout_proto, "@@toPrimitive");
    rt.obj_mut(timeout_proto)
        .set_own_internal("@@toPrimitive".into(), to_prim);
    register_method(rt, timeout_proto, "valueOf", |rt, _args| {
        Ok(match rt.current_this() {
            Value::Object(id) => get_timer_id(rt, id)
                .map(|id| Value::Number(id as f64))
                .unwrap_or(Value::Number(0.0)),
            _ => Value::Number(0.0),
        })
    });

    register_method(rt, timeout_proto, "close", |rt, _args| {
        if let Value::Object(id) = rt.current_this() {
            if let Some(timer_id) = get_timer_id(rt, id) {
                if cancel(rt, timer_id) {
                    release_roots(rt, timer_id);
                }
            }
        }
        Ok(rt.current_this())
    });
    register_method(rt, timeout_proto, "@@dispose", |rt, _args| {
        if let Value::Object(id) = rt.current_this() {
            if let Some(timer_id) = get_timer_id(rt, id) {
                if cancel(rt, timer_id) {
                    release_roots(rt, timer_id);
                }
            }
            rt.object_set(id, "_destroyed".into(), Value::Boolean(true));
        }
        Ok(Value::Undefined)
    });
    let dispose = rt.object_get(timeout_proto, "@@dispose");
    rt.obj_mut(timeout_proto)
        .set_own_internal("@@dispose".into(), dispose);

    let timeout_ctor = make_callable(rt, "Timeout", |rt, _a| Ok(rt.current_this()));
    rt.object_set(
        timeout_ctor,
        "prototype".into(),
        Value::Object(timeout_proto),
    );
    rt.obj_mut(timeout_proto)
        .set_own_internal("constructor".into(), Value::Object(timeout_ctor));
    let immediate_proto = rt.alloc_object(Object::new_ordinary());
    rt.set_object_prototype_internal(immediate_proto, Some(timeout_proto));
    let immediate_ctor = make_callable(rt, "Immediate", |rt, _a| Ok(rt.current_this()));
    rt.object_set(
        immediate_ctor,
        "prototype".into(),
        Value::Object(immediate_proto),
    );
    rt.obj_mut(immediate_proto)
        .set_own_internal("constructor".into(), Value::Object(immediate_ctor));
    rt.retain_host_roots(
        timeout_proto_root_key(),
        vec![Value::Object(timeout_proto), Value::Object(immediate_proto)],
    );

    let timeout_proto_for_set_timeout = timeout_proto;
    let set_timeout = make_callable_with_length(rt, "setTimeout", 2, move |rt, args| {
        let total_t0 = timer_phase_counters_enabled().then(Instant::now);
        let cb = args.first().cloned().unwrap_or(Value::Undefined);
        if !rt.is_callable(&cb) {
            return Err(invalid_timer_callback_error(rt));
        }
        let normalize_t0 = timer_phase_counters_enabled().then(Instant::now);
        let delay = normalize_timer_delay(rt, args.get(1));
        rt.require_timer_cap(delay)?;
        if let Some(t0) = normalize_t0 {
            record_timer_phase("normalize", t0.elapsed().as_nanos() as u64);
        }
        let extra_args_t0 = timer_phase_counters_enabled().then(Instant::now);
        let cb_args = timer_extra_args(args, 2);
        if let Some(t0) = extra_args_t0 {
            record_timer_phase("extra_args", t0.elapsed().as_nanos() as u64);
        }
        let id = next_id();
        let handle_t0 = timer_phase_counters_enabled().then(Instant::now);
        let handle = make_timeout_obj(rt, id, timeout_proto_for_set_timeout);
        rt.object_set(handle, "_idleTimeout".into(), Value::Number(delay as f64));
        rt.object_set(handle, "_onTimeout".into(), cb.clone());
        async_hooks_emit_init_for_global(rt, "Timeout", Value::Object(handle))?;
        crate::node_stubs::emit_trace_async_hooks_timeout();
        let register_t0 = timer_phase_counters_enabled().then(Instant::now);
        register_with_id(rt, id, cb, cb_args, delay, false, Some(handle));
        if let Some(t0) = register_t0 {
            record_timer_phase("register", t0.elapsed().as_nanos() as u64);
        }
        if let Some(t0) = handle_t0 {
            record_timer_phase("handle", t0.elapsed().as_nanos() as u64);
        }
        if let Some(t0) = total_t0 {
            record_timer_phase("set_total", t0.elapsed().as_nanos() as u64);
        }
        Ok(Value::Object(handle))
    });
    let set_timeout_promisified = make_callable(rt, "setTimeout", |rt, args| {
        let delay = delay_arg(rt, args, 0);
        let value = args.get(1).cloned().unwrap_or(Value::Undefined);
        Ok(promise_timer_with_abort(rt, delay, value, args.get(2)))
    });
    rt.object_set(
        set_timeout,
        PROMISIFY_CUSTOM_KEY.into(),
        Value::Object(set_timeout_promisified),
    );
    rt.define_global_property("setTimeout", Value::Object(set_timeout));

    let timeout_proto_for_set_interval = timeout_proto;
    let set_interval = make_callable_with_length(rt, "setInterval", 2, move |rt, args| {
        let cb = args.first().cloned().unwrap_or(Value::Undefined);
        if !rt.is_callable(&cb) {
            return Err(invalid_timer_callback_error(rt));
        }
        let delay = normalize_timer_delay(rt, args.get(1));
        rt.require_timer_cap(delay)?;
        let cb_args = timer_extra_args(args, 2);
        let id = next_id();
        let handle = make_timeout_obj(rt, id, timeout_proto_for_set_interval);
        rt.object_set(handle, "_idleTimeout".into(), Value::Number(delay as f64));
        rt.object_set(handle, "_onTimeout".into(), cb.clone());
        async_hooks_emit_init_for_global(rt, "Timeout", Value::Object(handle))?;
        crate::node_stubs::emit_trace_async_hooks_timeout();
        register_with_id(rt, id, cb, cb_args, delay, true, Some(handle));
        Ok(Value::Object(handle))
    });
    rt.define_global_property("setInterval", Value::Object(set_interval));

    let clear_t = make_callable_with_length(rt, "clearTimeout", 1, |rt, args| {
        let total_t0 = timer_phase_counters_enabled().then(Instant::now);
        if let Some(Value::Object(handle)) = args.first() {
            rt.object_set(*handle, "_destroyed".into(), Value::Boolean(true));
        }
        let id_t0 = timer_phase_counters_enabled().then(Instant::now);
        let id = timer_id_from(rt, args.first().cloned().unwrap_or(Value::Undefined));
        if let Some(t0) = id_t0 {
            record_timer_phase("id", t0.elapsed().as_nanos() as u64);
        }
        if let Some(id) = id {
            let cancel_t0 = timer_phase_counters_enabled().then(Instant::now);
            let cancelled = cancel(rt, id)
                || cancel_admitted_one_shot(rt, id)
                || cancel_admitted_timer_jobs(rt, id);
            if let Some(t0) = cancel_t0 {
                record_timer_phase("cancel", t0.elapsed().as_nanos() as u64);
            }
            if cancelled {
                let release_t0 = timer_phase_counters_enabled().then(Instant::now);
                release_roots(rt, id);
                if let Some(t0) = release_t0 {
                    record_timer_phase("release", t0.elapsed().as_nanos() as u64);
                }
            }
        }
        if let Some(t0) = total_t0 {
            record_timer_phase("clear_total", t0.elapsed().as_nanos() as u64);
        }
        Ok(Value::Undefined)
    });
    rt.define_global_property("clearTimeout", Value::Object(clear_t));
    let clear_i = make_callable_with_length(rt, "clearInterval", 1, |rt, args| {
        if let Some(Value::Object(handle)) = args.first() {
            rt.object_set(*handle, "_destroyed".into(), Value::Boolean(true));
        }
        let id = timer_id_from(rt, args.first().cloned().unwrap_or(Value::Undefined));
        if let Some(id) = id {
            if cancel(rt, id) || cancel_admitted_timer_jobs(rt, id) {
                release_roots(rt, id);
            }
        }
        Ok(Value::Undefined)
    });
    rt.define_global_property("clearInterval", Value::Object(clear_i));

    let qmt = make_callable_with_length(rt, "queueMicrotask", 1, |rt, args| {
        rt.require_microtask_cap()?;
        let cb = args.first().cloned().unwrap_or(Value::Undefined);
        if !rt.is_callable(&cb) {
            return Err(invalid_timer_callback_error(rt));
        }
        let roots = roots_for_callback(&cb, &[]);
        rt.enqueue_queue_microtask_callback(cb, roots);
        Ok(Value::Undefined)
    });
    rt.define_global_property("queueMicrotask", Value::Object(qmt));

    let timeout_proto_for_set_immediate = immediate_proto;
    let set_immediate = make_callable_with_length(rt, "setImmediate", 1, move |rt, args| {
        rt.require_timer_cap(0)?;
        let cb = args.first().cloned().unwrap_or(Value::Undefined);
        if !rt.is_callable(&cb) {
            return Err(invalid_timer_callback_error(rt));
        }
        let cb_args = timer_extra_args(args, 1);
        let id = next_id();
        let handle = make_timeout_obj(rt, id, timeout_proto_for_set_immediate);

        if let Value::Object(process) = rt.global_get("process") {
            if let Value::Object(domain) = rt.object_get(process, "domain") {
                rt.obj_mut(handle)
                    .set_own_internal("__cruft_domain__".into(), Value::Object(domain));
            }
        }
        async_hooks_emit_init_for_global(rt, "Immediate", Value::Object(handle))?;
        register_with_id(rt, id, cb, cb_args, 0, false, Some(handle));
        set_diagnostic_label(rt, id, "Immediate.<anonymous>");
        Ok(Value::Object(handle))
    });
    let set_immediate_promisified = make_callable(rt, "setImmediate", |rt, args| {
        if let Some(message) = interval_option_error(rt, args.get(1)) {
            return Ok(rejected_interval_option_promise(rt, message));
        }
        if let Some(p) = aborted_rejection(rt, args.get(1)) {
            return Ok(p);
        }
        let value = args.first().cloned().unwrap_or(Value::Undefined);
        Ok(promise_timer_with_abort(rt, 0, value, args.get(1)))
    });
    rt.object_set(
        set_immediate,
        PROMISIFY_CUSTOM_KEY.into(),
        Value::Object(set_immediate_promisified),
    );
    rt.define_global_property("setImmediate", Value::Object(set_immediate));
    let immediate_proto_for_clear = immediate_proto;
    let clear_im = make_callable_with_length(rt, "clearImmediate", 1, move |rt, args| {
        let handle = args.first().cloned().unwrap_or(Value::Undefined);
        let is_immediate = matches!(
            handle,
            Value::Object(object)
                if rt.obj(object).proto == Some(immediate_proto_for_clear)
        );
        if !is_immediate {
            return Ok(Value::Undefined);
        }
        let id = timer_id_from(rt, handle.clone());
        if let Some(id) = id {
            if cancel(rt, id) || cancel_admitted_one_shot(rt, id) {
                async_hooks_emit_destroy_for_global(rt, handle)?;
                release_roots(rt, id);
            }
        }
        Ok(Value::Undefined)
    });
    rt.define_global_property("clearImmediate", Value::Object(clear_im));

    install_node_timer_namespaces(rt);
}

fn timer_id_from(rt: &Runtime, v: Value) -> Option<u64> {
    match v {
        Value::Number(n) => Some(n as u64),
        Value::String(value) => value.as_str().parse::<u64>().ok(),
        Value::Object(id) => get_timer_id(rt, id),
        _ => None,
    }
}

fn delay_arg(rt: &mut Runtime, args: &[Value], idx: usize) -> u64 {
    normalize_timer_delay(rt, args.get(idx))
}

fn js_string(s: &str) -> Value {
    Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
        s.to_string(),
    )))
}

fn invalid_timer_callback_error(rt: &mut Runtime) -> RuntimeError {
    const MESSAGE: &str = "The \"callback\" argument must be of type function.";
    match rusty_js_runtime::intrinsics::make_error_instance(rt, "TypeError", MESSAGE) {
        Some(error) => {
            rt.object_set(error, "code".into(), js_string("ERR_INVALID_ARG_TYPE"));
            RuntimeError::Thrown(Value::Object(error))
        }
        None => RuntimeError::TypeError(MESSAGE.into()),
    }
}

fn illegal_timer_constructor_error(rt: &mut Runtime) -> RuntimeError {
    match rusty_js_runtime::intrinsics::make_error_instance(rt, "TypeError", "Illegal constructor")
    {
        Some(error) => {
            rt.object_set(error, "code".into(), js_string("ERR_ILLEGAL_CONSTRUCTOR"));
            RuntimeError::Thrown(Value::Object(error))
        }
        None => RuntimeError::TypeError("Illegal constructor".into()),
    }
}

fn invalid_scheduler_receiver_error(rt: &mut Runtime) -> RuntimeError {
    crate::node_stubs::node_code_error(
        rt,
        "TypeError",
        "ERR_INVALID_THIS",
        "Value of \"this\" must be of type Scheduler",
    )
}

pub fn make_internal_timers_module(rt: &mut Runtime) -> ObjectRef {
    let module = new_object(rt);
    let timeout_symbol = internal_timeout_symbol(rt);
    rt.object_set(module, "kTimeout".into(), Value::Symbol(timeout_symbol));
    rt.object_set(
        module,
        "TIMEOUT_MAX".into(),
        Value::Number(NODE_MAX_TIMER_DELAY_MS),
    );
    let set_unref_timeout = make_callable_with_length(rt, "setUnrefTimeout", 2, |rt, args| {
        let callback = args.first().cloned().unwrap_or(Value::Undefined);
        if !rt.is_callable(&callback) {
            return Err(invalid_timer_callback_error(rt));
        }
        let set_timeout = rt.global_get("setTimeout");
        let handle = rt.call_function(set_timeout, Value::Undefined, args.to_vec())?;
        if let Value::Object(handle) = handle {
            let unref = rt.object_get(handle, "unref");
            rt.call_function(unref, Value::Object(handle), Vec::new())?;
            Ok(Value::Object(handle))
        } else {
            Ok(handle)
        }
    });
    rt.object_set(
        module,
        "setUnrefTimeout".into(),
        Value::Object(set_unref_timeout),
    );
    module
}

fn abort_error_with_cause(rt: &mut Runtime, cause: Option<Value>) -> Value {
    let ctor = rt.global_get("Error");
    let msg = js_string("The operation was aborted");
    match rt.construct(ctor, vec![msg.clone()]) {
        Ok(Value::Object(e)) => {
            rt.object_set(e, "name".into(), js_string("AbortError"));
            rt.object_set(e, "code".into(), js_string("ABORT_ERR"));
            if let Some(cause) = cause {
                rt.object_set(e, "cause".into(), cause);
            }
            Value::Object(e)
        }
        _ => msg,
    }
}

fn abort_error(rt: &mut Runtime) -> Value {
    abort_error_with_cause(rt, None)
}

fn rejected_interval_option_promise(rt: &mut Runtime, message: &str) -> Value {
    let promise = new_promise(rt);
    let _roots = rt.push_temporary_value_roots(&[Value::Object(promise)]);
    let error = match crate::node_stubs::node_code_error(
        rt,
        "TypeError",
        "ERR_INVALID_ARG_TYPE",
        message,
    ) {
        RuntimeError::Thrown(error) => error,
        RuntimeError::TypeError(message) => js_string(&message),
        other => js_string(&format!("{other:?}")),
    };
    reject_promise(rt, promise, error);
    Value::Object(promise)
}

fn interval_option_error(rt: &Runtime, opts: Option<&Value>) -> Option<&'static str> {
    let Some(opts) = opts else {
        return None;
    };
    let Value::Object(opts) = opts else {
        return Some("The \"options\" argument must be of type object.");
    };
    match rt.object_get(*opts, "ref") {
        Value::Undefined | Value::Boolean(_) => {}
        _ => return Some("The \"options.ref\" property must be of type boolean."),
    }
    match rt.object_get(*opts, "signal") {
        Value::Undefined => {}
        Value::Object(signal) if rt.is_callable(&rt.object_get(signal, "addEventListener")) => {}
        _ => return Some("The \"options.signal\" property must be an instance of AbortSignal."),
    }
    None
}

fn promise_timeout_option_error(
    rt: &Runtime,
    delay: Option<&Value>,
    opts: Option<&Value>,
) -> Option<&'static str> {
    match delay {
        None | Some(Value::Undefined) | Some(Value::Number(_)) => {}
        _ => return Some("The \"delay\" argument must be of type number."),
    }
    interval_option_error(rt, opts)
}

fn rejected_abort_promise(rt: &mut Runtime) -> Value {
    let p = new_promise(rt);
    let _roots = rt.push_temporary_value_roots(&[Value::Object(p)]);
    let err = abort_error(rt);
    reject_promise(rt, p, err);
    Value::Object(p)
}

fn signal_from_opts(rt: &mut Runtime, opts: Option<&Value>) -> Option<ObjectRef> {
    let opts = match opts {
        Some(Value::Object(o)) => *o,
        _ => return None,
    };
    match rt.object_get(opts, "signal") {
        Value::Object(s) => Some(s),
        _ => None,
    }
}

fn aborted_rejection(rt: &mut Runtime, opts: Option<&Value>) -> Option<Value> {
    let sig = signal_from_opts(rt, opts)?;
    if !matches!(rt.object_get(sig, "aborted"), Value::Boolean(true)) {
        return None;
    }
    let promise = new_promise(rt);
    let _roots = rt.push_temporary_value_roots(&[Value::Object(promise)]);
    let cause = rt.object_get(sig, "reason");
    let error = abort_error_with_cause(rt, (!matches!(cause, Value::Undefined)).then_some(cause));
    reject_promise(rt, promise, error);
    Some(Value::Object(promise))
}

fn promise_timer(rt: &mut Runtime, delay: u64, value: Value) -> Value {
    promise_timer_with_ref(rt, delay, value, false)
}

fn promise_timer_with_ref(rt: &mut Runtime, delay: u64, value: Value, unrefed: bool) -> Value {
    let promise = new_promise(rt);

    let mut resolver_roots = vec![promise];
    if let Value::Object(object) = &value {
        resolver_roots.push(*object);
    }
    let temporary_roots = resolver_roots
        .iter()
        .copied()
        .map(Value::Object)
        .collect::<Vec<_>>();
    let _roots = rt.push_temporary_value_roots(&temporary_roots);
    let resolver = make_callable_rooted(
        rt,
        "__timers_promises_resolve",
        resolver_roots,
        move |rt, _args| {
            resolve_promise(rt, promise, value.clone());
            Ok(Value::Undefined)
        },
    );
    let id = register_promise_timer(rt, resolver, delay);
    if unrefed {
        set_refed(rt, id, false);
    }
    Value::Object(promise)
}

fn register_promise_timer(rt: &mut Runtime, resolver: ObjectRef, delay: u64) -> u64 {
    let id = next_id();
    let resource = new_object(rt);
    async_hooks_emit_init_for_global(rt, "Timeout", Value::Object(resource)).ok();
    register_with_id(
        rt,
        id,
        Value::Object(resolver),
        Vec::new(),
        delay,
        false,
        Some(resource),
    );
    id
}

fn remove_abort_listener(rt: &mut Runtime, sig: ObjectRef, listener: ObjectRef) {
    let remove = rt.object_get(sig, "removeEventListener");
    if rt.is_callable(&remove) {
        let _ = rt.call_function(
            remove,
            Value::Object(sig),
            vec![js_string("abort"), Value::Object(listener)],
        );
    }
}

fn promise_timer_with_abort(
    rt: &mut Runtime,
    delay: u64,
    value: Value,
    opts: Option<&Value>,
) -> Value {
    let unrefed = matches!(
        opts,
        Some(Value::Object(options)) if matches!(rt.object_get(*options, "ref"), Value::Boolean(false))
    );
    let Some(sig) = signal_from_opts(rt, opts) else {
        return promise_timer_with_ref(rt, delay, value, unrefed);
    };
    if matches!(rt.object_get(sig, "aborted"), Value::Boolean(true)) {
        let p = new_promise(rt);
        let _roots = rt.push_temporary_value_roots(&[Value::Object(p)]);
        let cause = rt.object_get(sig, "reason");
        let err = abort_error_with_cause(rt, (!matches!(cause, Value::Undefined)).then_some(cause));
        reject_promise(rt, p, err);
        return Value::Object(p);
    }

    let promise = new_promise(rt);
    let done = Rc::new(Cell::new(false));
    let timer_id = Rc::new(Cell::new(0_u64));
    let listener_ref = Rc::new(Cell::new(None::<ObjectRef>));
    let mut resolver_roots = vec![promise, sig];
    if let Value::Object(object) = &value {
        resolver_roots.push(*object);
    }
    let temporary_roots = resolver_roots
        .iter()
        .copied()
        .map(Value::Object)
        .collect::<Vec<_>>();
    let _roots = rt.push_temporary_value_roots(&temporary_roots);

    let resolve_done = done.clone();
    let resolve_timer_id = timer_id.clone();
    let resolve_listener_ref = listener_ref.clone();
    let resolver = make_callable_rooted(
        rt,
        "__timers_promises_resolve",
        resolver_roots,
        move |rt, _args| {
            if resolve_done.replace(true) {
                return Ok(Value::Undefined);
            }
            if let Some(listener) = resolve_listener_ref.get() {
                remove_abort_listener(rt, sig, listener);
            }
            let id = resolve_timer_id.get();
            rt.release_host_roots(&timer_abort_root_key(id));
            resolve_promise(rt, promise, value.clone());
            Ok(Value::Undefined)
        },
    );

    let abort_done = done.clone();
    let abort_timer_id = timer_id.clone();
    let listener = make_callable(rt, "__timers_promises_abort", move |rt, _args| {
        if abort_done.replace(true) {
            return Ok(Value::Undefined);
        }
        let id = abort_timer_id.get();
        cancel(rt, id);
        release_roots(rt, id);
        rt.release_host_roots(&timer_abort_root_key(id));
        let cause = rt.object_get(sig, "reason");
        let err = abort_error_with_cause(rt, (!matches!(cause, Value::Undefined)).then_some(cause));
        reject_promise(rt, promise, err);
        Ok(Value::Undefined)
    });
    listener_ref.set(Some(listener));

    let id = register_promise_timer(rt, resolver, delay);
    if unrefed {
        set_refed(rt, id, false);
    }
    timer_id.set(id);
    rt.retain_host_roots(
        timer_abort_root_key(id),
        vec![
            Value::Object(sig),
            Value::Object(listener),
            Value::Object(promise),
        ],
    );

    let add = rt.object_get(sig, "addEventListener");
    if rt.is_callable(&add) {
        let _ = rt.call_function(
            add,
            Value::Object(sig),
            vec![js_string("abort"), Value::Object(listener)],
        );
    }

    Value::Object(promise)
}

fn make_iterator_result(rt: &mut Runtime, value: Value, done: bool) -> Value {
    let result = rt.alloc_object(Object::new_ordinary());
    rt.object_set(result, "value".into(), value);
    rt.object_set(result, "done".into(), Value::Boolean(done));
    Value::Object(result)
}

fn install_node_timer_namespaces(rt: &mut Runtime) {
    let timers = new_object(rt);
    let set_timeout = rt.global_get("setTimeout");
    let clear_timeout = rt.global_get("clearTimeout");
    let set_interval = rt.global_get("setInterval");
    let clear_interval = rt.global_get("clearInterval");
    let set_immediate = rt.global_get("setImmediate");
    let clear_immediate = rt.global_get("clearImmediate");
    rt.object_set(timers, "setTimeout".into(), set_timeout);
    rt.object_set(timers, "clearTimeout".into(), clear_timeout);
    rt.object_set(timers, "setInterval".into(), set_interval);
    rt.object_set(timers, "clearInterval".into(), clear_interval);
    rt.object_set(timers, "setImmediate".into(), set_immediate);
    rt.object_set(timers, "clearImmediate".into(), clear_immediate);
    rt.define_global_property("timers", Value::Object(timers));

    let promises = new_object(rt);
    register_method(rt, promises, "setTimeout", |rt, args| {
        if let Some(message) = promise_timeout_option_error(rt, args.first(), args.get(2)) {
            return Ok(rejected_interval_option_promise(rt, message));
        }
        if let Some(p) = aborted_rejection(rt, args.get(2)) {
            return Ok(p);
        }
        let delay = delay_arg(rt, args, 0);
        let value = args.get(1).cloned().unwrap_or(Value::Undefined);
        Ok(promise_timer_with_abort(rt, delay, value, args.get(2)))
    });
    register_method(rt, promises, "setImmediate", |rt, args| {
        if let Some(message) = interval_option_error(rt, args.get(1)) {
            return Ok(rejected_interval_option_promise(rt, message));
        }
        if let Some(p) = aborted_rejection(rt, args.get(1)) {
            return Ok(p);
        }
        let value = args.first().cloned().unwrap_or(Value::Undefined);
        Ok(promise_timer_with_abort(rt, 0, value, args.get(1)))
    });
    if let (Value::Object(callback_api), Value::Object(promise_api)) = (
        rt.global_get("setTimeout"),
        rt.object_get(promises, "setTimeout"),
    ) {
        rt.object_set(
            callback_api,
            PROMISIFY_CUSTOM_KEY.into(),
            Value::Object(promise_api),
        );
    }
    if let (Value::Object(callback_api), Value::Object(promise_api)) = (
        rt.global_get("setImmediate"),
        rt.object_get(promises, "setImmediate"),
    ) {
        rt.object_set(
            callback_api,
            PROMISIFY_CUSTOM_KEY.into(),
            Value::Object(promise_api),
        );
    }
    register_method(rt, promises, "setInterval", |rt, args| {
        let delay = delay_arg(rt, args, 0).max(1);
        let value = args.get(1).cloned().unwrap_or(Value::Undefined);
        let opts = args.get(2).cloned();
        let option_error = interval_option_error(rt, opts.as_ref());
        let iter = rt.alloc_object(Object::new_ordinary());
        let _iter_root = rt.push_temporary_value_roots(&[Value::Object(iter)]);
        rt.object_set(iter, "__cruft_interval_queue".into(), Value::Number(0.0));
        rt.object_set(iter, "__cruft_interval_waiter".into(), Value::Undefined);
        rt.object_set(iter, "__cruft_interval_done".into(), Value::Boolean(false));
        rt.object_set(
            iter,
            "__cruft_interval_abort_error".into(),
            Value::Undefined,
        );
        rt.object_set(iter, "__cruft_interval_value".into(), value);

        let next = make_callable_rooted(rt, "next", vec![iter], move |rt, _args| {
            if let Some(message) = option_error {
                return Ok(rejected_interval_option_promise(rt, message));
            }
            let queued = match rt.object_get(iter, "__cruft_interval_queue") {
                Value::Number(count) => count,
                _ => 0.0,
            };
            let promise = new_promise(rt);
            let _roots = rt.push_temporary_value_roots(&[Value::Object(promise)]);
            if queued > 0.0 {
                rt.object_set(
                    iter,
                    "__cruft_interval_queue".into(),
                    Value::Number(queued - 1.0),
                );
                let result =
                    make_iterator_result(rt, rt.object_get(iter, "__cruft_interval_value"), false);
                resolve_promise(rt, promise, result);
            } else if !matches!(
                rt.object_get(iter, "__cruft_interval_abort_error"),
                Value::Undefined
            ) {
                reject_promise(
                    rt,
                    promise,
                    rt.object_get(iter, "__cruft_interval_abort_error"),
                );
            } else if matches!(
                rt.object_get(iter, "__cruft_interval_done"),
                Value::Boolean(true)
            ) {
                let result = make_iterator_result(rt, Value::Undefined, true);
                resolve_promise(rt, promise, result);
            } else {
                rt.object_set(
                    iter,
                    "__cruft_interval_waiter".into(),
                    Value::Object(promise),
                );
            }
            Ok(Value::Object(promise))
        });
        rt.object_set(iter, "next".into(), Value::Object(next));
        let interval_return = make_callable_rooted(rt, "return", vec![iter], move |rt, _args| {
            rt.object_set(iter, "__cruft_interval_done".into(), Value::Boolean(true));

            if let Value::Number(id) = rt.object_get(iter, "__cruft_interval_id") {
                expire_timer(rt, id as u64);
            }
            if let (Value::Object(signal), Value::Object(listener)) = (
                rt.object_get(iter, "__cruft_interval_signal"),
                rt.object_get(iter, "__cruft_interval_listener"),
            ) {
                remove_abort_listener(rt, signal, listener);
            }
            let promise = new_promise(rt);
            let _roots = rt.push_temporary_value_roots(&[Value::Object(promise)]);
            let result = make_iterator_result(rt, Value::Undefined, true);
            resolve_promise(rt, promise, result);
            Ok(Value::Object(promise))
        });
        rt.object_set(iter, "return".into(), Value::Object(interval_return));
        let async_iterator = native_function(rt, "[Symbol.asyncIterator]", |rt, _args| {
            Ok(rt.current_this())
        });
        rt.set_engine_sentinel(iter, "@@asyncIterator", async_iterator);

        if option_error.is_none() {
            let tick = make_callable_rooted(
                rt,
                "__timers_promises_interval_tick",
                vec![iter],
                move |rt, _args| {
                    if matches!(
                        rt.object_get(iter, "__cruft_interval_done"),
                        Value::Boolean(true)
                    ) {
                        return Ok(Value::Undefined);
                    }
                    let value = rt.object_get(iter, "__cruft_interval_value");
                    if let Value::Object(waiter) = rt.object_get(iter, "__cruft_interval_waiter") {
                        rt.object_set(iter, "__cruft_interval_waiter".into(), Value::Undefined);
                        let _roots = rt.push_temporary_value_roots(&[Value::Object(waiter)]);
                        let result = make_iterator_result(rt, value, false);
                        resolve_promise(rt, waiter, result);
                    } else {
                        let queued = match rt.object_get(iter, "__cruft_interval_queue") {
                            Value::Number(count) => count,
                            _ => 0.0,
                        };
                        rt.object_set(
                            iter,
                            "__cruft_interval_queue".into(),
                            Value::Number(queued + 1.0),
                        );
                    }
                    Ok(Value::Undefined)
                },
            );
            let id = next_id();
            register_with_id(rt, id, Value::Object(tick), Vec::new(), delay, true, None);
            rt.object_set(iter, "__cruft_interval_id".into(), Value::Number(id as f64));
            if matches!(
                opts.as_ref().and_then(|opts| match opts {
                    Value::Object(opts) => Some(rt.object_get(*opts, "ref")),
                    _ => None,
                }),
                Some(Value::Boolean(false))
            ) {
                set_refed(rt, id, false);
            }
            if let Some(signal) = signal_from_opts(rt, opts.as_ref()) {
                rt.object_set(
                    iter,
                    "__cruft_interval_signal".into(),
                    Value::Object(signal),
                );
                if matches!(rt.object_get(signal, "aborted"), Value::Boolean(true)) {
                    rt.object_set(iter, "__cruft_interval_done".into(), Value::Boolean(true));
                    let cause = rt.object_get(signal, "reason");
                    let error = abort_error_with_cause(
                        rt,
                        (!matches!(cause, Value::Undefined)).then_some(cause),
                    );
                    rt.object_set(iter, "__cruft_interval_abort_error".into(), error);
                    expire_timer(rt, id);
                } else {
                    let listener = make_callable_rooted(
                        rt,
                        "__timers_promises_interval_abort",
                        vec![iter, signal],
                        move |rt, _args| {
                            if matches!(
                                rt.object_get(iter, "__cruft_interval_done"),
                                Value::Boolean(true)
                            ) {
                                return Ok(Value::Undefined);
                            }
                            rt.object_set(
                                iter,
                                "__cruft_interval_done".into(),
                                Value::Boolean(true),
                            );
                            if let Value::Number(id) = rt.object_get(iter, "__cruft_interval_id") {
                                expire_timer(rt, id as u64);
                            }
                            let cause = rt.object_get(signal, "reason");
                            let error = abort_error_with_cause(
                                rt,
                                (!matches!(cause, Value::Undefined)).then_some(cause),
                            );
                            rt.object_set(
                                iter,
                                "__cruft_interval_abort_error".into(),
                                error.clone(),
                            );
                            if let Value::Object(listener) =
                                rt.object_get(iter, "__cruft_interval_listener")
                            {
                                remove_abort_listener(rt, signal, listener);
                            }
                            if let Value::Object(waiter) =
                                rt.object_get(iter, "__cruft_interval_waiter")
                            {
                                rt.object_set(
                                    iter,
                                    "__cruft_interval_waiter".into(),
                                    Value::Undefined,
                                );
                                reject_promise(rt, waiter, error);
                            }
                            Ok(Value::Undefined)
                        },
                    );
                    rt.object_set(
                        iter,
                        "__cruft_interval_listener".into(),
                        Value::Object(listener),
                    );
                    let add = rt.object_get(signal, "addEventListener");
                    if rt.is_callable(&add) {
                        let _ = rt.call_function(
                            add,
                            Value::Object(signal),
                            vec![js_string("abort"), Value::Object(listener)],
                        );
                    }
                }
            }
        }
        Ok(Value::Object(iter))
    });
    let scheduler = new_object(rt);
    let scheduler_constructor = make_callable(rt, "Scheduler", |rt, _args| {
        Err(illegal_timer_constructor_error(rt))
    });
    rt.obj_mut(scheduler)
        .set_own_internal("constructor".into(), Value::Object(scheduler_constructor));
    let scheduler_wait_receiver = scheduler;
    register_method(rt, scheduler, "wait", move |rt, args| {
        if !matches!(rt.current_this(), Value::Object(receiver) if receiver == scheduler_wait_receiver)
        {
            return Err(invalid_scheduler_receiver_error(rt));
        }
        if let Some(p) = aborted_rejection(rt, args.get(1)) {
            return Ok(p);
        }
        let delay = delay_arg(rt, args, 0);
        Ok(promise_timer_with_abort(
            rt,
            delay,
            Value::Undefined,
            args.get(1),
        ))
    });
    let scheduler_yield_receiver = scheduler;
    register_method(rt, scheduler, "yield", move |rt, _args| {
        if !matches!(rt.current_this(), Value::Object(receiver) if receiver == scheduler_yield_receiver)
        {
            return Err(invalid_scheduler_receiver_error(rt));
        }
        Ok(promise_timer(rt, 0, Value::Undefined))
    });
    rt.object_set(promises, "scheduler".into(), Value::Object(scheduler));
    rt.object_set(timers, "promises".into(), Value::Object(promises));
    rt.define_global_property("timers_promises", Value::Object(promises));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pending_timer_callback_is_runtime_rooted() {
        let mut rt = Runtime::new();
        let callback = rt.alloc_object(Object::new_ordinary());
        let arg = rt.alloc_object(Object::new_ordinary());
        let id = next_id();
        register_with_id(
            &mut rt,
            id,
            Value::Object(callback),
            vec![Value::Object(arg)],
            60_000,
            false,
            None,
        );

        let roots = rt.enumerate_roots();
        assert!(
            roots.contains(&callback),
            "pending timer callback must be visible to runtime roots"
        );
        assert!(
            roots.contains(&arg),
            "pending timer callback arguments must be visible to runtime roots"
        );

        cancel(&rt, id);
        release_roots(&mut rt, id);
    }

    #[test]
    fn timer_registry_is_scoped_by_runtime_agent_id() {
        let mut rt_a = Runtime::new_with_agent_id(AgentId::from_raw(101));
        let mut rt_b = Runtime::new_with_agent_id(AgentId::from_raw(202));
        let cb_a = rt_a.alloc_object(Object::new_ordinary());
        let cb_b = rt_b.alloc_object(Object::new_ordinary());
        let id_a = next_id();
        let id_b = next_id();

        register_with_id(
            &mut rt_a,
            id_a,
            Value::Object(cb_a),
            Vec::new(),
            0,
            false,
            None,
        );
        register_with_id(
            &mut rt_b,
            id_b,
            Value::Object(cb_b),
            Vec::new(),
            0,
            false,
            None,
        );

        assert!(has_pending(&rt_a));
        assert!(has_pending(&rt_b));

        let fired_a = drain_due_pairs_for_runtime(&rt_a);
        assert_eq!(fired_a.len(), 1);
        assert_eq!(fired_a[0].0, id_a);
        assert!(!has_pending(&rt_a));
        assert!(
            has_pending(&rt_b),
            "draining agent A must not harvest agent B timers"
        );

        let fired_b = drain_due_pairs_for_runtime(&rt_b);
        assert_eq!(fired_b.len(), 1);
        assert_eq!(fired_b[0].0, id_b);
        assert!(!has_pending(&rt_b));

        release_roots(&mut rt_a, id_a);
        release_roots(&mut rt_b, id_b);
    }
}
