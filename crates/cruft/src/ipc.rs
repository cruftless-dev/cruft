
use crate::net::{
    install_emitter, install_emitter_methods_own, net_buffer_from_bytes, net_emit, net_emit_result,
};
use crate::register::{make_callable, make_callable_rooted, new_object, register_method};
use rusty_js_runtime::send_ir::{
    lower_to_send_ir, rematerialize_send_ir, send_ir_from_bytes, send_ir_to_bytes, LowerCtx, SendIr,
};
use rusty_js_runtime::value::{
    InternalKind, JsString, Object, ObjectRef, PropertyDescriptor, PropertyKey,
};
use rusty_js_runtime::{
    abstract_ops, AgentId, HostEnqueuePhase, HostHook, Runtime, RuntimeError, Value,
};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
#[cfg(unix)]
use std::os::fd::{AsRawFd, FromRawFd, RawFd};
#[cfg(unix)]
use std::os::unix::net::{UnixListener, UnixStream};
#[cfg(unix)]
use std::os::unix::process::CommandExt;
#[cfg(unix)]
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

fn is_key_object(rt: &Runtime, id: ObjectRef) -> bool {
    matches!(
        rt.obj(id)
            .private_members()
            .and_then(|members| members.fields.get("__cruft_key_object")),
        Some(Value::Boolean(true))
    )
}

#[cfg(unix)]
fn create_cloexec_socket_pair() -> std::io::Result<[RawFd; 2]> {
    let mut fds = [-1; 2];
    let result = unsafe { libc::socketpair(libc::AF_UNIX, libc::SOCK_STREAM, 0, fds.as_mut_ptr()) };
    if result != 0 {
        return Err(std::io::Error::last_os_error());
    }
    for fd in fds {
        if unsafe { libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) } != 0 {
            let error = std::io::Error::last_os_error();
            unsafe {
                libc::close(fds[0]);
                libc::close(fds[1]);
            }
            return Err(error);
        }
    }
    Ok(fds)
}

#[derive(Default)]
struct IpcChildShared {
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

#[derive(Clone, Default)]
pub struct ForkStdioPlan {
    pub stdin_inherit: bool,
    pub stdout_ignore: bool,
    pub stdout_inherit: bool,
    pub stderr_pipe: bool,
    pub stderr_inherit: bool,
    pub extra_input_pipes: Vec<u32>,
    pub extra_listener_handles: Vec<(u32, ObjectRef)>,
}

pub enum WorkerEnvironment {
    Snapshot(SendIr),
    Shared(Arc<Mutex<BTreeMap<String, String>>>),
}

struct IpcChannel {
    agent_id: AgentId,
    writer: Arc<Mutex<Option<TcpStream>>>,
    pending_writes: Arc<Mutex<VecDeque<Vec<u8>>>>,
    inbox: Arc<Mutex<Vec<Vec<u8>>>>,
    serialization: IpcSerialization,
    target: ObjectRef,
    realm: usize,
    alive: Arc<AtomicBool>,
    child: Option<Child>,
    child_shared: Option<Arc<Mutex<IpcChildShared>>>,
    child_readers: Vec<JoinHandle<()>>,
    child_stdin: Option<ChildStdin>,
    stdin_obj: Option<ObjectRef>,
    stdout_obj: Option<ObjectRef>,
    stderr_obj: Option<ObjectRef>,
    deadline: Option<Instant>,
    kill_signal: String,
    timed_out: bool,
    exit_done: bool,
    disconnect_emitted: bool,

    terminate_on_parent_exit: bool,

    #[cfg(unix)]
    ancillary_writer: Arc<Mutex<Option<UnixStream>>>,
    #[cfg(unix)]
    ancillary_fds: Arc<Mutex<HashMap<u64, i32>>>,
    #[cfg(unix)]
    ancillary_closed_tokens: Arc<Mutex<VecDeque<u64>>>,
    #[cfg(unix)]
    pending_socket_transfers: Arc<Mutex<VecDeque<(u64, i32, Vec<u8>)>>>,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum IpcSerialization {
    Json,
    Advanced,
}

impl IpcSerialization {
    fn from_child_environment() -> Self {
        match std::env::var("CRUFT_CHANNEL_SERIALIZATION").as_deref() {
            Ok("advanced") => Self::Advanced,
            _ => Self::Json,
        }
    }
}

thread_local! {
    static CHANNELS: RefCell<Vec<Option<IpcChannel>>> = const { RefCell::new(Vec::new()) };
}

#[cfg(unix)]
fn trace_socket_transfer(event: &str, token: u64) {
    if std::env::var_os("CRUFT_IPC_TRANSFER_TRACE").is_some() {
        eprintln!(
            "[ipc-transfer-trace pid={}] event={event} token={token}",
            std::process::id()
        );
    }
}

#[cfg(unix)]
fn trace_ipc_frame(event: &str, frame: &[u8]) {
    if std::env::var_os("CRUFT_IPC_TRANSFER_TRACE").is_some() {
        let label = if frame
            .windows(b"\"cmd\":\"close\"".len())
            .any(|part| part == b"\"cmd\":\"close\"")
        {
            "close-command"
        } else if frame
            .windows(b"__cruft_ipc_socket_transfer".len())
            .any(|part| part == b"__cruft_ipc_socket_transfer")
        {
            "socket-transfer"
        } else {
            "ordinary"
        };
        eprintln!(
            "[ipc-transfer-trace pid={}] event={event} frame={label}",
            std::process::id()
        );
    }
}

#[cfg(unix)]
fn trace_ipc_message_dispatch(rt: &Runtime, target: ObjectRef) {
    if std::env::var_os("CRUFT_IPC_TRANSFER_TRACE").is_none() {
        return;
    }
    let listener = ["__listeners", "__proc_events", "__proc_once"]
        .iter()
        .find_map(|registry| match rt.object_get(target, registry) {
            Value::Object(listeners) => {
                let listener = rt.object_get(listeners, "message");
                (!matches!(listener, Value::Undefined)).then_some((registry, listener))
            }
            _ => None,
        });
    let process_listener = crate::process::has_process_listener_readonly(rt, "message");
    eprintln!(
        "[ipc-transfer-trace pid={}] event=message-dispatch target={} listener={:?} process_listener={process_listener}",
        std::process::id(),
        target.0,
        listener
    );
}

pub fn collect_roots_for_runtime(rt: &Runtime, roots: &mut Vec<ObjectRef>) {
    let agent_id = rt.agent_id();
    CHANNELS.with(|v| {
        for ch in v.borrow().iter().flatten() {
            if ch.agent_id != agent_id {
                continue;
            }
            roots.push(ch.target);
            if let Some(obj) = ch.stdin_obj {
                roots.push(obj);
            }
            if let Some(obj) = ch.stdout_obj {
                roots.push(obj);
            }
            if let Some(obj) = ch.stderr_obj {
                roots.push(obj);
            }
        }
    });

    INPROCESS_WORKERS.with(|v| {
        for worker in v.borrow().iter().flatten() {
            if worker.agent_id == agent_id {
                roots.push(worker.target);
                if let Some(obj) = worker.stdin_obj {
                    roots.push(obj);
                }
                if let Some(obj) = worker.stdout_obj {
                    roots.push(obj);
                }
                if let Some(obj) = worker.stderr_obj {
                    roots.push(obj);
                }
                for peer in worker.transferred_ports.values() {
                    roots.push(*peer);
                }
            }
        }
    });
}

fn notify_agent_wake(wake: &Arc<(Mutex<u64>, Condvar)>) {
    let (lock, cv) = &**wake;
    let mut generation = lock.lock().unwrap();
    *generation = generation.wrapping_add(1);
    cv.notify_all();
}

fn inprocess_worker_post_wake_counters_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        std::env::var("CRUFT_INPROCESS_WORKER_POST_WAKE_COUNTERS")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(false)
    })
}

fn record_inprocess_worker_post_wake(woke: bool) {
    if !inprocess_worker_post_wake_counters_enabled() {
        return;
    }
    static CALLS: AtomicU64 = AtomicU64::new(0);
    static WOKE: AtomicU64 = AtomicU64::new(0);
    static MISSING: AtomicU64 = AtomicU64::new(0);
    let calls = CALLS.fetch_add(1, Ordering::Relaxed) + 1;
    if woke {
        WOKE.fetch_add(1, Ordering::Relaxed);
    } else {
        MISSING.fetch_add(1, Ordering::Relaxed);
    }
    if calls.is_power_of_two() {
        eprintln!(
            "[inprocess-worker-post-wake] calls={calls} woke={} missing={}",
            WOKE.load(Ordering::Relaxed),
            MISSING.load(Ordering::Relaxed),
        );
    }
}

fn message_port_once_phase_counters_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        std::env::var("CRUFT_MESSAGE_PORT_ONCE_PHASE_COUNTERS")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(false)
    })
}

fn inprocess_worker_poll_phase_counters_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        std::env::var("CRUFT_INPROCESS_WORKER_POLL_PHASE_COUNTERS")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(false)
    })
}

fn inprocess_worker_reactor_turn_counters_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        std::env::var("CRUFT_INPROCESS_WORKER_REACTOR_TURN_COUNTERS")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(false)
    })
}

fn record_inprocess_worker_reactor_turn(progressed: bool, elapsed_ns: u64) {
    if !inprocess_worker_reactor_turn_counters_enabled() {
        return;
    }
    static CALLS: AtomicU64 = AtomicU64::new(0);
    static PROGRESSED: AtomicU64 = AtomicU64::new(0);
    static TOTAL_NS: AtomicU64 = AtomicU64::new(0);
    static IDLE_NS: AtomicU64 = AtomicU64::new(0);
    let calls = CALLS.fetch_add(1, Ordering::Relaxed) + 1;
    if progressed {
        PROGRESSED.fetch_add(1, Ordering::Relaxed);
    } else {
        IDLE_NS.fetch_add(elapsed_ns, Ordering::Relaxed);
    }
    TOTAL_NS.fetch_add(elapsed_ns, Ordering::Relaxed);
    if !calls.is_power_of_two() {
        return;
    }
    eprintln!(
        "[inprocess-worker-reactor-turn] calls={} progressed={} avg_total_ns={} avg_idle_ns={}",
        calls,
        PROGRESSED.load(Ordering::Relaxed),
        TOTAL_NS.load(Ordering::Relaxed) / calls,
        IDLE_NS.load(Ordering::Relaxed) / (calls - PROGRESSED.load(Ordering::Relaxed)).max(1),
    );
}

fn record_inprocess_worker_poll_phase(harvested: bool, woke: bool, harvest_ns: u64, wait_ns: u64) {
    if !inprocess_worker_poll_phase_counters_enabled() {
        return;
    }
    static CALLS: AtomicU64 = AtomicU64::new(0);
    static HARVESTED: AtomicU64 = AtomicU64::new(0);
    static WOKE: AtomicU64 = AtomicU64::new(0);
    static TIMED_OUT: AtomicU64 = AtomicU64::new(0);
    static HARVEST_NS: AtomicU64 = AtomicU64::new(0);
    static WAIT_NS: AtomicU64 = AtomicU64::new(0);
    let calls = CALLS.fetch_add(1, Ordering::Relaxed) + 1;
    if harvested {
        HARVESTED.fetch_add(1, Ordering::Relaxed);
    }
    if !harvested {
        if woke {
            WOKE.fetch_add(1, Ordering::Relaxed);
        } else {
            TIMED_OUT.fetch_add(1, Ordering::Relaxed);
        }
    }
    HARVEST_NS.fetch_add(harvest_ns, Ordering::Relaxed);
    WAIT_NS.fetch_add(wait_ns, Ordering::Relaxed);
    if !calls.is_power_of_two() {
        return;
    }
    eprintln!(
        "[inprocess-worker-poll-phase] calls={} harvested={} woke={} timed_out={} avg_harvest_ns={} avg_wait_ns={}",
        calls,
        HARVESTED.load(Ordering::Relaxed),
        WOKE.load(Ordering::Relaxed),
        TIMED_OUT.load(Ordering::Relaxed),
        HARVEST_NS.load(Ordering::Relaxed) / calls,
        WAIT_NS.load(Ordering::Relaxed) / calls,
    );
}

fn record_message_port_once_phase(phase: &'static str, elapsed_ns: u64) {
    if !message_port_once_phase_counters_enabled() {
        return;
    }
    static CALLS: AtomicU64 = AtomicU64::new(0);
    static FORWARD_NS: AtomicU64 = AtomicU64::new(0);
    static DELIVERY_NS: AtomicU64 = AtomicU64::new(0);
    static TOTAL_NS: AtomicU64 = AtomicU64::new(0);
    let bucket = match phase {
        "forward" => &FORWARD_NS,
        "delivery" => &DELIVERY_NS,
        "total" => &TOTAL_NS,
        _ => return,
    };
    bucket.fetch_add(elapsed_ns, Ordering::Relaxed);
    if phase != "total" {
        return;
    }
    let calls = CALLS.fetch_add(1, Ordering::Relaxed) + 1;
    if !calls.is_power_of_two() {
        return;
    }
    let avg = |ns: &AtomicU64| ns.load(Ordering::Relaxed) / calls.max(1);
    eprintln!(
        "[message-port-once-phase] calls={} avg_total_ns={} avg_forward_ns={} avg_delivery_ns={}",
        calls,
        avg(&TOTAL_NS),
        avg(&FORWARD_NS),
        avg(&DELIVERY_NS),
    );
}

fn message_port_delivery_phase_counters_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        std::env::var("CRUFT_MESSAGE_PORT_DELIVERY_PHASE_COUNTERS")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(false)
    })
}

fn record_message_port_delivery_phase(pre_emit_ns: u64, emit_ns: u64, total_ns: u64) {
    if !message_port_delivery_phase_counters_enabled() {
        return;
    }
    static CALLS: AtomicU64 = AtomicU64::new(0);
    static PRE_EMIT_NS: AtomicU64 = AtomicU64::new(0);
    static EMIT_NS: AtomicU64 = AtomicU64::new(0);
    static TOTAL_NS: AtomicU64 = AtomicU64::new(0);
    PRE_EMIT_NS.fetch_add(pre_emit_ns, Ordering::Relaxed);
    EMIT_NS.fetch_add(emit_ns, Ordering::Relaxed);
    TOTAL_NS.fetch_add(total_ns, Ordering::Relaxed);
    let calls = CALLS.fetch_add(1, Ordering::Relaxed) + 1;
    if !calls.is_power_of_two() {
        return;
    }
    eprintln!(
        "[message-port-delivery-phase] calls={} avg_total_ns={} avg_pre_emit_ns={} avg_emit_ns={}",
        calls,
        TOTAL_NS.load(Ordering::Relaxed) / calls,
        PRE_EMIT_NS.load(Ordering::Relaxed) / calls,
        EMIT_NS.load(Ordering::Relaxed) / calls,
    );
}

fn data_clone_error(rt: &mut Runtime, message: &str) -> RuntimeError {

    if rt.current_realm != 0 {
        if let Some(Value::Object(error_ctor)) = rt.realms[rt.current_realm]
            .globals_overrides
            .get("Error")
            .cloned()
        {
            if let Value::Object(error_proto) = rt.object_get(error_ctor, "prototype") {
                let proto = new_object(rt);
                rt.obj_mut(proto).proto = Some(error_proto);
                let ctor = make_callable(rt, "DOMException", |_rt, _args| Ok(Value::Undefined));
                if let Some(function_proto) = rt.realms[rt.current_realm].function_prototype {
                    rt.obj_mut(ctor).proto = Some(function_proto);
                }
                rt.object_set(proto, "constructor".into(), Value::Object(ctor));
                let mut object = Object::new_ordinary();
                object.proto = Some(proto);
                let error = rt.alloc_object(object);
                rt.object_set(
                    error,
                    "name".into(),
                    Value::String(Rc::new(JsString::from("DataCloneError"))),
                );
                rt.object_set(
                    error,
                    "message".into(),
                    Value::String(Rc::new(JsString::from(message))),
                );
                rt.object_set(error, "code".into(), Value::Number(25.0));
                return RuntimeError::Thrown(Value::Object(error));
            }
        }
    }
    let dom_exception = rt.global_get("DOMException");
    if let Ok(Value::Object(error)) = rt.construct(
        dom_exception,
        vec![
            Value::String(Rc::new(JsString::from(message))),
            Value::String(Rc::new(JsString::from("DataCloneError"))),
        ],
    ) {
        return RuntimeError::Thrown(Value::Object(error));
    }
    let mut o = Object::new_ordinary();
    o.set_own(
        "name".into(),
        Value::String(Rc::new(JsString::from("DataCloneError"))),
    );
    o.set_own(
        "message".into(),
        Value::String(Rc::new(JsString::from(message.to_string()))),
    );
    o.set_own("code".into(), Value::Number(25.0));
    RuntimeError::Thrown(Value::Object(rt.alloc_object(o)))
}

struct InProcessWorker {
    agent_id: AgentId,
    worker_agent_id: AgentId,
    to_worker: Sender<InProcessWorkerInbound>,
    from_worker: Arc<Mutex<Receiver<InProcessWorkerOutbound>>>,
    target: ObjectRef,
    realm: usize,
    stdin_obj: Option<ObjectRef>,
    stdout_obj: Option<ObjectRef>,
    stderr_obj: Option<ObjectRef>,
    alive: Arc<AtomicBool>,
    elu: Arc<WorkerEventLoopUtilization>,
    exit_code: Arc<AtomicI32>,
    transferred_ports: HashMap<u64, ObjectRef>,
    exit_done: bool,

    stashed: std::collections::VecDeque<InProcessWorkerOutbound>,
}

struct WorkerEventLoopUtilization {
    started: Instant,
    idle_ns: AtomicU64,

    os_tid: AtomicI32,
}

impl WorkerEventLoopUtilization {
    fn new() -> Self {
        Self {
            started: Instant::now(),
            idle_ns: AtomicU64::new(0),
            os_tid: AtomicI32::new(0),
        }
    }

    fn snapshot(&self) -> (f64, f64) {
        let elapsed = self.started.elapsed().as_secs_f64() * 1000.0;
        let idle = (self.idle_ns.load(Ordering::Relaxed) as f64 / 1_000_000.0).min(elapsed);
        (idle, (elapsed - idle).max(0.0))
    }
}

#[derive(Clone, Default)]
pub struct WorkerResourceLimits {
    max_old_generation_size_mb: Option<f64>,
    max_young_generation_size_mb: Option<f64>,
    code_range_size_mb: Option<f64>,
    stack_size_mb: Option<f64>,
}

impl WorkerResourceLimits {
    fn is_empty(&self) -> bool {
        self.max_old_generation_size_mb.is_none()
            && self.max_young_generation_size_mb.is_none()
            && self.code_range_size_mb.is_none()
            && self.stack_size_mb.is_none()
    }

    fn install_projection(&self, rt: &mut Runtime, target: ObjectRef) {
        let limits = new_object(rt);
        for (name, value) in [
            ("maxOldGenerationSizeMb", self.max_old_generation_size_mb),
            (
                "maxYoungGenerationSizeMb",
                self.max_young_generation_size_mb,
            ),
            ("codeRangeSizeMb", self.code_range_size_mb),
            ("stackSizeMb", self.stack_size_mb),
        ] {
            if let Some(value) = value {
                rt.object_set(limits, name.into(), Value::Number(value));
            }
        }
        rt.object_set(target, "resourceLimits".into(), Value::Object(limits));
    }

    fn install_heap_budget(&self, rt: &mut Runtime) {
        let budget_mb = self.max_old_generation_size_mb.unwrap_or(0.0)
            + self.max_young_generation_size_mb.unwrap_or(0.0);
        if budget_mb <= 0.0 {
            return;
        }
        let bytes = (budget_mb * 1024.0 * 1024.0) as usize;
        let slots = bytes / std::mem::size_of::<Object>();
        rt.heap.set_slot_limit(slots.max(1));
    }
}

pub fn worker_resource_limits_from_options(
    rt: &mut Runtime,
    options: Option<ObjectRef>,
) -> WorkerResourceLimits {
    let Some(options) = options else {
        return WorkerResourceLimits::default();
    };
    let Value::Object(limits) = rt.object_get(options, "resourceLimits") else {
        return WorkerResourceLimits::default();
    };
    let numeric = |name| match rt.object_get(limits, name) {
        Value::Number(value) if value.is_finite() && value > 0.0 => Some(value),
        _ => None,
    };
    WorkerResourceLimits {
        max_old_generation_size_mb: numeric("maxOldGenerationSizeMb"),
        max_young_generation_size_mb: numeric("maxYoungGenerationSizeMb"),
        code_range_size_mb: numeric("codeRangeSizeMb"),
        stack_size_mb: numeric("stackSizeMb"),
    }
}

#[derive(Clone, Copy)]
struct TransferredPortReceiver {
    id: u64,
    peer: ObjectRef,
}

#[derive(Clone)]
struct CrossAgentTransferredPortRoute {
    id: u64,
    source_peer: ObjectRef,
    source_root_key: String,
}

enum InProcessWorkerInbound {
    Message(SendIr),
    StdinData(SendIr),
    StdinEnd,
}

enum InProcessWorkerOutbound {
    Message(SendIr),
    InternalMessage(SendIr),
    TransferredPortMessage(u64, SendIr),
    TransferredPortClose(u64),
    StdoutData(SendIr),
    StdoutEnd,
    StderrData(SendIr),
    StderrEnd,
}

thread_local! {
    static INPROCESS_WORKERS: RefCell<Vec<Option<InProcessWorker>>> = const { RefCell::new(Vec::new()) };

    static CONTEXT_MOVED_PORT_PEERS: RefCell<std::collections::HashMap<ObjectRef, ObjectRef>> = RefCell::new(std::collections::HashMap::new());
    static CONTEXT_MOVED_PORT_REALMS: RefCell<std::collections::HashMap<ObjectRef, usize>> = RefCell::new(std::collections::HashMap::new());
}

fn message_port_peer(rt: &Runtime, port: ObjectRef) -> Option<ObjectRef> {
    match rt.object_get(port, "__peer") {
        Value::Object(peer) => Some(peer),
        _ => CONTEXT_MOVED_PORT_PEERS.with(|peers| peers.borrow().get(&port).copied()),
    }
}

static NEXT_INPROCESS_WORKER_AGENT_ID: AtomicU64 = AtomicU64::new(1);
static NEXT_TRANSFERRED_PORT_ID: AtomicU64 = AtomicU64::new(1);
static NEXT_THREAD_MESSAGE_ROOT_ID: AtomicU64 = AtomicU64::new(1);

fn next_inprocess_worker_agent_id() -> AgentId {
    AgentId::from_raw(NEXT_INPROCESS_WORKER_AGENT_ID.fetch_add(1, Ordering::SeqCst))
}

fn wrap_inprocess_worker_cjs_entry(source: &str, abs_path: &str) -> String {
    let dirname = std::path::Path::new(abs_path)
        .parent()
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_default();
    format!(
        "(function() {{\n\
         const __cruft_worker_Module = require(\"module\");\n\
         const module = new __cruft_worker_Module({:?});\n\
         module.id = \".\";\n\
         module.filename = {:?};\n\
         module.path = {:?};\n\
         module.loaded = false;\n\
         module.children = [];\n\
         module.paths = [];\n\
         const __cruft_worker_require = __cruft_worker_Module.createRequire({:?});\n\
         module.require = __cruft_worker_require;\n\
         const exports = module.exports;\n\
         const __filename = {:?};\n\
         const __dirname = {:?};\n\
         (function(exports, require, module, __filename, __dirname) {{\n{}\n\
         }}).call(module.exports, exports, module.require, module, __filename, __dirname);\n\
         module.loaded = true;\n\
         }})();",
        abs_path,
        abs_path,
        dirname,
        format!("file://{}", abs_path),
        abs_path,
        dirname,
        source
    )
}

fn json_stringify(rt: &mut Runtime, val: &Value) -> String {
    if let Value::Object(j) = rt.global_get("JSON") {
        let f = rt.object_get(j, "stringify");
        if rt.is_callable(&f) {
            if let Ok(Value::String(s)) = rt.call_function(f, Value::Object(j), vec![val.clone()]) {
                return s.as_str().to_string();
            }
        }
    }
    "null".to_string()
}

fn json_parse(rt: &mut Runtime, line: &str) -> Value {
    if let Value::Object(j) = rt.global_get("JSON") {
        let f = rt.object_get(j, "parse");
        if rt.is_callable(&f) {
            let arg = Value::String(Rc::new(JsString::from(line.to_string())));
            if let Ok(v) = rt.call_function(f, Value::Object(j), vec![arg]) {
                return v;
            }
        }
    }
    Value::Undefined
}

fn attach(
    rt: &Runtime,
    stream: TcpStream,
    target: ObjectRef,
    child: Option<Child>,
    serialization: IpcSerialization,
) -> usize {
    let inbox = Arc::new(Mutex::new(Vec::new()));
    let alive = Arc::new(AtomicBool::new(true));
    let wake = rt.agent_wake_handle();
    spawn_reader(
        stream.try_clone().expect("ipc: clone stream"),
        inbox.clone(),
        alive.clone(),
        wake,
        serialization,
    );
    CHANNELS.with(|v| {
        let mut v = v.borrow_mut();
        v.push(Some(IpcChannel {
            agent_id: rt.agent_id(),
            writer: Arc::new(Mutex::new(Some(stream))),
            pending_writes: Arc::new(Mutex::new(VecDeque::new())),
            inbox,
            serialization,
            target,
            realm: rt.current_realm,
            alive,
            child,
            child_shared: None,
            child_readers: Vec::new(),
            child_stdin: None,
            stdin_obj: None,
            stdout_obj: None,
            stderr_obj: None,
            deadline: None,
            kill_signal: "SIGTERM".to_string(),
            timed_out: false,
            exit_done: false,
            disconnect_emitted: false,
            terminate_on_parent_exit: false,
            #[cfg(unix)]
            ancillary_writer: Arc::new(Mutex::new(None)),
            #[cfg(unix)]
            ancillary_fds: Arc::new(Mutex::new(HashMap::new())),
            #[cfg(unix)]
            ancillary_closed_tokens: Arc::new(Mutex::new(VecDeque::new())),
            #[cfg(unix)]
            pending_socket_transfers: Arc::new(Mutex::new(VecDeque::new())),
        }));
        v.len() - 1
    })
}

#[cfg(unix)]
fn spawn_ancillary_reader(
    stream: UnixStream,
    received: Arc<Mutex<HashMap<u64, i32>>>,
    closed_tokens: Arc<Mutex<VecDeque<u64>>>,
    wake: Arc<(Mutex<u64>, Condvar)>,
) {
    std::thread::spawn(move || loop {
        let mut frame = [0u8; 9];
        let mut control =
            [0u8; unsafe { libc::CMSG_SPACE(std::mem::size_of::<i32>() as u32) as usize }];
        let mut iov = libc::iovec {
            iov_base: frame.as_mut_ptr().cast(),
            iov_len: frame.len(),
        };
        let mut message: libc::msghdr = unsafe { std::mem::zeroed() };
        message.msg_iov = &mut iov;
        message.msg_iovlen = 1;
        message.msg_control = control.as_mut_ptr().cast();
        message.msg_controllen = control.len() as _;
        let count = unsafe { libc::recvmsg(stream.as_raw_fd(), &mut message, 0) };
        if count != frame.len() as isize {
            break;
        }
        let token = u64::from_be_bytes(frame[1..].try_into().unwrap());
        let mut fd = None;
        let header = unsafe { libc::CMSG_FIRSTHDR(&message) };
        if !header.is_null()
            && unsafe { (*header).cmsg_level } == libc::SOL_SOCKET
            && unsafe { (*header).cmsg_type } == libc::SCM_RIGHTS
        {
            fd = Some(unsafe { *(libc::CMSG_DATA(header).cast::<i32>()) });
        }
        if frame[0] == 1 {
            if let Some(fd) = fd {
                trace_socket_transfer("ancillary-fd-received", token);
                received.lock().unwrap().insert(token, fd);
                notify_agent_wake(&wake);
            }
        } else if frame[0] == 2 && fd.is_none() {
            trace_socket_transfer("ancillary-close-received", token);
            closed_tokens.lock().unwrap().push_back(token);
            notify_agent_wake(&wake);
        }
    });
}

#[cfg(unix)]
fn send_ancillary_fd(stream: &UnixStream, token: u64, fd: i32) -> bool {
    let mut bytes = [0u8; 9];
    bytes[0] = 1;
    bytes[1..].copy_from_slice(&token.to_be_bytes());
    let mut control =
        [0u8; unsafe { libc::CMSG_SPACE(std::mem::size_of::<i32>() as u32) as usize }];
    let mut iov = libc::iovec {
        iov_base: bytes.as_mut_ptr().cast(),
        iov_len: bytes.len(),
    };
    let mut message: libc::msghdr = unsafe { std::mem::zeroed() };
    message.msg_iov = &mut iov;
    message.msg_iovlen = 1;
    message.msg_control = control.as_mut_ptr().cast();
    message.msg_controllen = control.len() as _;
    let header = unsafe { libc::CMSG_FIRSTHDR(&message) };
    if header.is_null() {
        return false;
    }
    unsafe {
        (*header).cmsg_level = libc::SOL_SOCKET;
        (*header).cmsg_type = libc::SCM_RIGHTS;
        (*header).cmsg_len = libc::CMSG_LEN(std::mem::size_of::<i32>() as u32) as _;
        *(libc::CMSG_DATA(header).cast::<i32>()) = fd;
    }
    let sent = unsafe { libc::sendmsg(stream.as_raw_fd(), &message, 0) == bytes.len() as isize };
    if sent {
        trace_socket_transfer("ancillary-fd-sent", token);
    }
    sent
}

#[cfg(unix)]
fn flush_pending_socket_transfers(rt: &Runtime) -> bool {
    let agent_id = rt.agent_id();
    CHANNELS.with(|channels| {
        let mut channels = channels.borrow_mut();
        for channel in channels.iter_mut().flatten() {
            if channel.agent_id != agent_id {
                continue;
            }
            let control = channel
                .ancillary_writer
                .lock()
                .unwrap()
                .as_ref()
                .and_then(|stream| stream.try_clone().ok());
            let Some(control) = control else {
                continue;
            };
            let Some((token, fd, data)) =
                channel.pending_socket_transfers.lock().unwrap().pop_front()
            else {
                continue;
            };
            if !send_ancillary_fd(&control, token, fd) {
                channel
                    .pending_socket_transfers
                    .lock()
                    .unwrap()
                    .push_front((token, fd, data));
                continue;
            }
            unsafe { libc::close(fd) };
            if let Some(writer) = channel.writer.lock().unwrap().as_mut() {
                if writer.write_all(&data).is_err() {
                    channel.alive.store(false, Ordering::SeqCst);
                }
            } else {
                channel.pending_writes.lock().unwrap().push_back(data);
            }
            return true;
        }

        for channel in channels.iter_mut().flatten() {
            if channel.agent_id != agent_id {
                continue;
            }

            if !channel.pending_socket_transfers.lock().unwrap().is_empty() {
                continue;
            }
            let Some(data) = channel.pending_writes.lock().unwrap().pop_front() else {
                continue;
            };
            if let Some(writer) = channel.writer.lock().unwrap().as_mut() {
                #[cfg(unix)]
                trace_ipc_frame("pending-write-flushed", &data);
                if writer.write_all(&data).is_err() {
                    channel.alive.store(false, Ordering::SeqCst);
                }
                return true;
            } else {
                channel.pending_writes.lock().unwrap().push_front(data);
            }
        }
        false
    })
}

#[cfg(unix)]
fn accept_ancillary_control(rt: &Runtime, id: usize, listener: UnixListener, path: PathBuf) {
    let agent_id = rt.agent_id();
    let writer = CHANNELS.with(|channels| {
        channels
            .borrow()
            .get(id)
            .and_then(Option::as_ref)
            .filter(|channel| channel.agent_id == agent_id)
            .map(|channel| {
                (
                    channel.ancillary_writer.clone(),
                    channel.ancillary_fds.clone(),
                    channel.ancillary_closed_tokens.clone(),
                )
            })
    });
    let Some((writer, received, closed_tokens)) = writer else {
        let _ = std::fs::remove_file(path);
        return;
    };
    let wake = rt.agent_wake_handle();
    std::thread::spawn(move || {
        match listener.accept() {
            Ok((stream, _)) => {
                let reader = stream.try_clone().ok();
                *writer.lock().unwrap() = Some(stream);
                if let Some(reader) = reader {
                    spawn_ancillary_reader(reader, received, closed_tokens, wake.clone());
                }
                notify_agent_wake(&wake);
            }
            Err(_) => {}
            Err(_) => {}
        }
        let _ = std::fs::remove_file(path);
    });
}

#[cfg(unix)]
fn connect_ancillary_control(rt: &Runtime, id: usize, path: String) {
    let agent_id = rt.agent_id();
    let endpoint = CHANNELS.with(|channels| {
        channels
            .borrow()
            .get(id)
            .and_then(Option::as_ref)
            .filter(|channel| channel.agent_id == agent_id)
            .map(|channel| {
                (
                    channel.ancillary_writer.clone(),
                    channel.ancillary_fds.clone(),
                    channel.ancillary_closed_tokens.clone(),
                )
            })
    });
    let Some((writer, received, closed_tokens)) = endpoint else {
        return;
    };
    let wake = rt.agent_wake_handle();
    std::thread::spawn(move || {
        for _ in 0..100 {
            match UnixStream::connect(&path) {
                Ok(stream) => {
                    let reader = stream.try_clone().ok();
                    *writer.lock().unwrap() = Some(stream);
                    if let Some(reader) = reader {
                        spawn_ancillary_reader(reader, received, closed_tokens, wake.clone());
                    }
                    notify_agent_wake(&wake);
                    return;
                }
                Err(_) => {
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
        }
    });
}

fn spawn_reader(
    reader: TcpStream,
    inbox: Arc<Mutex<Vec<Vec<u8>>>>,
    alive: Arc<AtomicBool>,
    wake: Arc<(Mutex<u64>, Condvar)>,
    serialization: IpcSerialization,
) {
    std::thread::spawn(move || {
        let mut br = BufReader::new(reader);
        loop {
            let frame = match serialization {
                IpcSerialization::Json => {
                    let mut line = String::new();
                    match br.read_line(&mut line) {
                        Ok(0) | Err(_) => None,
                        Ok(_) => Some(line.trim_end_matches(['\n', '\r']).as_bytes().to_vec()),
                    }
                }
                IpcSerialization::Advanced => {
                    let mut header = [0u8; 4];
                    if br.read_exact(&mut header).is_err() {
                        None
                    } else {
                        let len = u32::from_be_bytes(header) as usize;
                        if len > 64 * 1024 * 1024 {
                            None
                        } else {
                            let mut data = vec![0u8; len];
                            br.read_exact(&mut data).ok().map(|_| data)
                        }
                    }
                }
            };
            match frame {
                None => {
                    alive.store(false, Ordering::SeqCst);
                    notify_agent_wake(&wake);
                    break;
                }
                Some(frame) => {
                    if !frame.is_empty() {
                        #[cfg(unix)]
                        trace_ipc_frame("ipc-inbox-enqueued", &frame);
                        inbox.lock().unwrap().push(frame);
                        notify_agent_wake(&wake);
                    }
                }
            }
        }
    });
}

fn attach_pending(
    rt: &Runtime,
    listener: TcpListener,
    target: ObjectRef,
    child: Child,
    child_shared: Option<Arc<Mutex<IpcChildShared>>>,
    child_readers: Vec<JoinHandle<()>>,
    child_stdin: Option<ChildStdin>,
    stdin_obj: Option<ObjectRef>,
    stdout_obj: Option<ObjectRef>,
    stderr_obj: Option<ObjectRef>,
    serialization: IpcSerialization,
    timeout_ms: Option<u64>,
    kill_signal: Option<&str>,
) -> usize {
    let inbox = Arc::new(Mutex::new(Vec::<Vec<u8>>::new()));
    let alive = Arc::new(AtomicBool::new(true));
    let writer = Arc::new(Mutex::new(None));
    let pending_writes = Arc::new(Mutex::new(VecDeque::<Vec<u8>>::new()));
    let inbox_for_accept = inbox.clone();
    let alive_for_accept = alive.clone();
    let writer_for_accept = writer.clone();
    let wake = rt.agent_wake_handle();
    std::thread::spawn(move || match listener.accept() {
        Ok((stream, _)) => {
            stream.set_nodelay(true).ok();

            if !alive_for_accept.load(Ordering::SeqCst) {
                let _ = stream.shutdown(std::net::Shutdown::Both);
                notify_agent_wake(&wake);
                return;
            }
            match stream.try_clone() {
                Ok(reader) => {
                    {
                        let mut writer_guard = writer_for_accept.lock().unwrap();
                        *writer_guard = Some(stream);
                    }
                    notify_agent_wake(&wake);
                    spawn_reader(
                        reader,
                        inbox_for_accept,
                        alive_for_accept,
                        wake,
                        serialization,
                    );
                }
                Err(_) => {
                    alive_for_accept.store(false, Ordering::SeqCst);
                    notify_agent_wake(&wake);
                }
            }
        }
        Err(_) => {
            alive_for_accept.store(false, Ordering::SeqCst);
            notify_agent_wake(&wake);
        }
    });
    CHANNELS.with(|v| {
        let mut v = v.borrow_mut();
        v.push(Some(IpcChannel {
            agent_id: rt.agent_id(),
            writer,
            pending_writes,
            inbox,
            serialization,
            target,
            realm: rt.current_realm,
            alive,
            child: Some(child),
            child_shared,
            child_readers,
            child_stdin,
            stdin_obj,
            stdout_obj,
            stderr_obj,
            deadline: timeout_ms.map(|ms| Instant::now() + Duration::from_millis(ms)),
            kill_signal: kill_signal.unwrap_or("SIGTERM").to_string(),
            timed_out: false,
            exit_done: false,
            disconnect_emitted: false,
            terminate_on_parent_exit: false,
            #[cfg(unix)]
            ancillary_writer: Arc::new(Mutex::new(None)),
            #[cfg(unix)]
            ancillary_fds: Arc::new(Mutex::new(HashMap::new())),
            #[cfg(unix)]
            ancillary_closed_tokens: Arc::new(Mutex::new(VecDeque::new())),
            #[cfg(unix)]
            pending_socket_transfers: Arc::new(Mutex::new(VecDeque::new())),
        }));
        v.len() - 1
    })
}

fn chan_of(rt: &Runtime, obj: ObjectRef) -> Option<usize> {
    match rt.object_get(obj, "__ipc_chan") {
        Value::Number(n) => Some(n as usize),
        _ => None,
    }
}

pub fn send_value(rt: &mut Runtime, id: usize, msg: &Value) -> bool {
    let agent_id = rt.agent_id();
    CHANNELS.with(|v| {
        if let Some(Some(ch)) = v.borrow_mut().get_mut(id) {
            if ch.agent_id != agent_id {
                return false;
            }
            let data = match ch.serialization {
                IpcSerialization::Json => {
                    let mut data = json_stringify(rt, msg).into_bytes();
                    data.push(b'\n');
                    data
                }
                IpcSerialization::Advanced => {
                    let Ok(ir) = send_ir_from_value(rt, msg) else {
                        return false;
                    };
                    let Ok(payload) = send_ir_to_bytes(&ir) else {
                        return false;
                    };
                    let Ok(len) = u32::try_from(payload.len()) else {
                        return false;
                    };
                    let mut data = Vec::with_capacity(4 + payload.len());
                    data.extend_from_slice(&len.to_be_bytes());
                    data.extend_from_slice(&payload);
                    data
                }
            };
            if let Some(writer) = ch.writer.lock().unwrap().as_mut() {
                #[cfg(unix)]
                trace_ipc_frame("send-value-write", &data);
                writer.write_all(&data).is_ok()
            } else {
                #[cfg(unix)]
                trace_ipc_frame("send-value-pending-writer", &data);
                ch.pending_writes.lock().unwrap().push_back(data);
                true
            }
        } else {
            false
        }
    })
}

pub(crate) fn notify_socket_transfer_closed(rt: &mut Runtime, socket: ObjectRef) {
    let channel = match rt.object_get(socket, "__net_ipc_transfer_channel") {
        Value::Number(value) => value as usize,
        _ => return,
    };
    let token = match rt.object_get(socket, "__net_ipc_transfer_token") {
        Value::Number(value) => value,
        _ => return,
    };
    let envelope = new_object(rt);
    rt.object_set(
        envelope,
        "__cruft_ipc_socket_closed".into(),
        Value::Number(token),
    );
    #[cfg(unix)]
    let sent = CHANNELS.with(|channels| {
        channels
            .borrow()
            .get(channel)
            .and_then(Option::as_ref)
            .filter(|candidate| candidate.agent_id == rt.agent_id())
            .and_then(|candidate| {
                candidate
                    .ancillary_writer
                    .lock()
                    .unwrap()
                    .as_ref()
                    .and_then(|stream| stream.try_clone().ok())
            })
            .is_some_and(|mut stream| {
                let mut frame = [0u8; 9];
                frame[0] = 2;
                frame[1..].copy_from_slice(&(token as u64).to_be_bytes());
                stream.write_all(&frame).is_ok()
            })
    });
    #[cfg(unix)]
    trace_socket_transfer(
        if sent {
            "ancillary-close-sent"
        } else {
            "ancillary-close-unavailable"
        },
        token as u64,
    );
    #[cfg(not(unix))]
    let sent = false;
    let sent = sent || send_value(rt, channel, &Value::Object(envelope));
}

pub fn close(rt: &Runtime, id: usize) {
    let agent_id = rt.agent_id();
    CHANNELS.with(|v| {
        if let Some(Some(ch)) = v.borrow_mut().get_mut(id) {
            if ch.agent_id != agent_id {
                return;
            }
            ch.alive.store(false, Ordering::SeqCst);
            if let Some(writer) = ch.writer.lock().unwrap().as_mut() {
                let _ = writer.shutdown(std::net::Shutdown::Both);
            }
        }
    });
}

fn ipc_disconnected_error(rt: &mut Runtime) -> RuntimeError {
    let msg = "IPC channel is already disconnected";
    match rusty_js_runtime::intrinsics::make_error_instance(rt, "Error", msg) {
        Some(id) => {
            rt.object_set(
                id,
                "code".into(),
                Value::String(Rc::new(JsString::from("ERR_IPC_DISCONNECTED"))),
            );
            RuntimeError::Thrown(Value::Object(id))
        }
        None => RuntimeError::TypeError(msg.to_string()),
    }
}

fn ipc_send_argument_error(rt: &mut Runtime, code: &str, message: String) -> RuntimeError {
    match rusty_js_runtime::intrinsics::make_error_instance(rt, "TypeError", &message) {
        Some(id) => {
            rt.object_set(
                id,
                "code".into(),
                Value::String(Rc::new(JsString::from(code))),
            );
            RuntimeError::Thrown(Value::Object(id))
        }
        None => RuntimeError::TypeError(message),
    }
}

fn is_supported_ipc_handle(rt: &Runtime, value: &Value) -> bool {
    matches!(
        value,
        Value::Object(handle)
            if matches!(rt.object_get(*handle, "__net_stream_id"), Value::Number(_))
                || crate::dgram::is_ipc_transferable(rt, *handle)
                || matches!(rt.object_get(*handle, "__net_refed"), Value::Boolean(_))
                || matches!(rt.object_get(*handle, "__net_server_owner"), Value::Object(_))
    )
}

fn validate_ipc_send_message(rt: &mut Runtime, args: &[Value]) -> Result<(), RuntimeError> {
    let Some(message) = args.first() else {
        return Err(ipc_send_argument_error(
            rt,
            "ERR_MISSING_ARGS",
            "The \"message\" argument must be specified".to_string(),
        ));
    };
    let received = match message {
        Value::Undefined => {
            return Err(ipc_send_argument_error(
                rt,
                "ERR_MISSING_ARGS",
                "The \"message\" argument must be specified".to_string(),
            ))
        }
        Value::Symbol(_) => "type symbol (Symbol())".to_string(),
        Value::BigInt(value) => format!("type bigint ({}n)", value),
        Value::String(_)
        | Value::Object(_)
        | Value::Number(_)
        | Value::Boolean(_)
        | Value::Null => return Ok(()),
    };
    Err(ipc_send_argument_error(
        rt,
        "ERR_INVALID_ARG_TYPE",
        format!(
            "The \"message\" argument must be one of type string, object, number, or boolean. Received {received}"
        ),
    ))
}

fn validate_ipc_send_arguments(rt: &mut Runtime, args: &[Value]) -> Result<(), RuntimeError> {
    validate_ipc_send_message(rt, args)?;

    if let Some(handle) = args.get(1) {

        if !rt.is_callable(handle)
            && !matches!(handle, Value::Undefined | Value::Null)
            && !is_supported_ipc_handle(rt, handle)
        {
            return Err(ipc_send_argument_error(
                rt,
                "ERR_INVALID_HANDLE_TYPE",
                "This handle type cannot be sent".to_string(),
            ));
        }
    }

    if let Some(options) = args.get(2) {
        if !matches!(options, Value::Undefined)
            && !rt.is_callable(options)
            && !matches!(options, Value::Object(_))
        {
            return Err(ipc_send_argument_error(
                rt,
                "ERR_INVALID_ARG_TYPE",
                "The \"options\" argument must be of type object".to_string(),
            ));
        }
    }

    Ok(())
}

fn enqueue_disconnect(rt: &mut Runtime, target: ObjectRef, realm: usize) {
    rt.enqueue_host_phase_rooted(
        HostEnqueuePhase::HostCompletionMacrotask,
        "node:ipc.disconnect",
        vec![target],
        move |rt| {
            let prior = rt.enter_realm(realm);
            emit_endpoint_event(rt, target, "disconnect", Vec::new());
            rt.exit_realm(prior);
            Ok(())
        },
    );
}

fn emit_endpoint_event(rt: &mut Runtime, target: ObjectRef, event: &str, args: Vec<Value>) -> bool {
    if is_process_ipc_endpoint(rt, target) {
        crate::process::emit_process_event(rt, event, args)
    } else {
        net_emit(rt, target, event, args)
    }
}

fn is_process_ipc_endpoint(rt: &Runtime, target: ObjectRef) -> bool {
    matches!(
        rt.object_get(target, "__cruft_process_ipc_endpoint"),
        Value::Boolean(true)
    ) || matches!(rt.global_get("process"), Value::Object(process) if process == target)
}

fn drain_child_pipe(
    mut pipe: impl Read + Send + 'static,
    shared: Arc<Mutex<IpcChildShared>>,
    is_stdout: bool,
    wake: Arc<(Mutex<u64>, Condvar)>,
) -> JoinHandle<()> {
    std::thread::spawn(move || {
        let mut buf = [0u8; 8192];
        loop {
            match pipe.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    let mut sh = shared.lock().unwrap();
                    if is_stdout {
                        sh.stdout.extend_from_slice(&buf[..n]);
                    } else {
                        sh.stderr.extend_from_slice(&buf[..n]);
                    }
                    drop(sh);
                    notify_agent_wake(&wake);
                }
            }
        }
        notify_agent_wake(&wake);
    })
}

fn install_silent_fork_stdio(
    rt: &mut Runtime,
    child_obj: ObjectRef,
    stdin: Option<ChildStdin>,
) -> (Option<ChildStdin>, ObjectRef, ObjectRef, ObjectRef) {
    let stdin_obj = new_object(rt);
    install_emitter(rt, stdin_obj);
    let stdout_obj = new_object(rt);
    install_emitter(rt, stdout_obj);
    crate::spawn::install_child_stdio_readable(rt, stdout_obj);
    crate::stream::install_async_iterator(rt, stdout_obj);
    let stderr_obj = new_object(rt);
    install_emitter(rt, stderr_obj);
    crate::spawn::install_child_stdio_readable(rt, stderr_obj);
    crate::stream::install_async_iterator(rt, stderr_obj);

    rt.object_set(child_obj, "stdin".into(), Value::Object(stdin_obj));
    rt.object_set(child_obj, "stdout".into(), Value::Object(stdout_obj));
    rt.object_set(child_obj, "stderr".into(), Value::Object(stderr_obj));
    let stdio_arr = rt.alloc_object(Object::new_array());
    rt.object_set(stdio_arr, "0".into(), Value::Object(stdin_obj));
    rt.object_set(stdio_arr, "1".into(), Value::Object(stdout_obj));
    rt.object_set(stdio_arr, "2".into(), Value::Object(stderr_obj));
    rt.object_set(stdio_arr, "length".into(), Value::Number(3.0));
    rt.object_set(child_obj, "stdio".into(), Value::Object(stdio_arr));

    for noop in ["setEncoding", "resume", "pause"] {
        register_method(rt, stdout_obj, noop, |rt, _a| Ok(rt.current_this()));
        register_method(rt, stderr_obj, noop, |rt, _a| Ok(rt.current_this()));
    }
    register_method(rt, stdin_obj, "write", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(t) => t,
            _ => return Ok(Value::Boolean(false)),
        };
        let chan = match chan_of(rt, this) {
            Some(c) => c,
            None => return Ok(Value::Boolean(false)),
        };
        let bytes = match args.first() {
            Some(Value::String(s)) => s.as_bytes().to_vec(),
            Some(Value::Object(id)) => {
                let len = rt.array_length(*id);
                let mut out = Vec::with_capacity(len);
                for i in 0..len {
                    if let Value::Number(n) = rt.object_get(*id, &i.to_string()) {
                        out.push(n as u8);
                    }
                }
                out
            }
            _ => Vec::new(),
        };
        CHANNELS.with(|v| {
            if let Some(Some(ch)) = v.borrow_mut().get_mut(chan) {
                if ch.agent_id == rt.agent_id() {
                    if let Some(si) = ch.child_stdin.as_mut() {
                        let _ = si.write_all(&bytes);
                    }
                }
            }
        });
        Ok(Value::Boolean(true))
    });
    register_method(rt, stdin_obj, "end", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(t) => t,
            _ => return Ok(rt.current_this()),
        };
        let chan = match chan_of(rt, this) {
            Some(c) => c,
            None => return Ok(rt.current_this()),
        };
        let bytes = match args.first() {
            Some(Value::String(s)) => s.as_bytes().to_vec(),
            _ => Vec::new(),
        };
        CHANNELS.with(|v| {
            if let Some(Some(ch)) = v.borrow_mut().get_mut(chan) {
                if ch.agent_id == rt.agent_id() {
                    if let Some(mut si) = ch.child_stdin.take() {
                        let _ = si.write_all(&bytes);
                    }
                }
            }
        });
        Ok(rt.current_this())
    });

    (stdin, stdin_obj, stdout_obj, stderr_obj)
}

pub fn send_ir_from_value(rt: &Runtime, value: &Value) -> Result<SendIr, RuntimeError> {
    let mut ctx = LowerCtx::new(None);
    lower_to_send_ir(rt, value, &mut ctx)
}

pub fn post_message_to_thread(
    rt: &mut Runtime,
    target_thread_id: u64,
    value: Value,
    transfer_list: Option<Value>,
    promise: ObjectRef,
) -> Result<bool, RuntimeError> {
    let source_agent = rt.agent_id();
    let (transformed, transferred) = prepare_worker_data(rt, &value, transfer_list)?;
    let message = send_ir_from_value(rt, &transformed)?;
    let target_agent = AgentId::from_raw(target_thread_id);
    let scheduler = rusty_js_runtime::agent_scheduler::AgentScheduler::global();
    if scheduler.lookup(target_agent).is_none() {
        return Ok(false);
    }
    let root_key = format!(
        "__cruft_thread_message_promise_{}",
        NEXT_THREAD_MESSAGE_ROOT_ID.fetch_add(1, Ordering::Relaxed)
    );
    let mut source_roots = vec![Value::Object(promise)];
    let routes = transferred
        .into_iter()
        .map(|route| {
            let source_root_key = format!(
                "__cruft_thread_message_port_{}",
                NEXT_THREAD_MESSAGE_ROOT_ID.fetch_add(1, Ordering::Relaxed)
            );
            source_roots.push(Value::Object(route.peer));
            CrossAgentTransferredPortRoute {
                id: route.id,
                source_peer: route.peer,
                source_root_key,
            }
        })
        .collect::<Vec<_>>();
    rt.retain_host_roots(root_key.clone(), source_roots);
    for route in &routes {
        rt.retain_host_roots(
            route.source_root_key.clone(),
            vec![Value::Object(route.source_peer)],
        );
    }
    let completion_root_key = root_key.clone();
    let routes_for_target = routes.clone();
    let posted = scheduler.post_completion(
        target_agent,
        Box::new(move |target_rt| {

            let outcome = (|| {
                if !crate::process::has_process_listener(target_rt, "workerMessage") {
                    return Ok(0_u8);
                }
                let payload = value_from_send_ir(target_rt, &message)?;
                let payload = restore_cross_agent_transferred_ports(
                    target_rt,
                    payload,
                    source_agent,
                    &routes_for_target,
                );

                let Value::Object(process) = crate::process::canonical_process(target_rt) else {
                    return Err(RuntimeError::TypeError(
                        "worker process event target is unavailable".to_string(),
                    ));
                };
                let emit = target_rt.object_get(process, "emit");
                if !target_rt.is_callable(&emit) {
                    return Err(RuntimeError::TypeError(
                        "worker process event emitter is unavailable".to_string(),
                    ));
                }
                target_rt.call_function(
                    emit,
                    Value::Object(process),
                    vec![
                        Value::String(Rc::new(JsString::from("workerMessage"))),
                        payload,
                        Value::Number(source_agent.raw() as f64),
                    ],
                )?;
                Ok(1_u8)
            })()
            .unwrap_or(2_u8);
            let scheduler = rusty_js_runtime::agent_scheduler::AgentScheduler::global();
            let _ = scheduler.post_completion(
                source_agent,
                Box::new(move |source_rt| {
                    source_rt.release_host_roots(&completion_root_key);
                    match outcome {
                        1 => rusty_js_runtime::promise::resolve_promise(
                            source_rt,
                            promise,
                            Value::Undefined,
                        ),
                        0 | 2 => {
                            let (code, message) = if outcome == 0 {
                                (
                                    "ERR_WORKER_MESSAGING_FAILED",
                                    "Unable to send message to the requested thread",
                                )
                            } else {
                                (
                                    "ERR_WORKER_MESSAGING_ERRORED",
                                    "The destination thread threw while handling a worker message",
                                )
                            };
                            let error = match crate::node_stubs::node_code_error(
                                source_rt, "Error", code, message,
                            ) {
                                RuntimeError::Thrown(value) => value,
                                _ => Value::Undefined,
                            };
                            rusty_js_runtime::promise::reject_promise(source_rt, promise, error);
                        }
                        _ => unreachable!("worker message acknowledgement outcome"),
                    }
                }),
            );
        }),
    );
    if !posted {
        rt.release_host_roots(&root_key);
        for route in &routes {
            rt.release_host_roots(&route.source_root_key);
        }
    }
    Ok(posted)
}

fn restore_cross_agent_transferred_ports(
    rt: &mut Runtime,
    value: Value,
    source_agent: AgentId,
    routes: &[CrossAgentTransferredPortRoute],
) -> Value {
    let Value::Object(id) = value else {
        return value;
    };
    if let Value::Number(route_id) = rt.object_get(id, "__cruft_transferred_message_port__") {
        if let Some(route) = routes.iter().find(|route| route.id == route_id as u64) {
            return Value::Object(make_cross_agent_transferred_port(
                rt,
                source_agent,
                route.source_peer,
                route.source_root_key.clone(),
            ));
        }
    }
    if rt.array_buffers.contains_key(&id) || rt.typed_array_views.contains_key(&id) {
        return Value::Object(id);
    }
    for key in rt.ordinary_own_enumerable_string_keys(id) {
        let child = rt.object_get(id, &key);
        let restored = restore_cross_agent_transferred_ports(rt, child, source_agent, routes);
        rt.object_set(id, key.into(), restored);
    }
    Value::Object(id)
}

static CROSS_PORT_FORWARD_SEQ: AtomicU64 = AtomicU64::new(1);
static CROSS_PORT_FORWARDS: OnceLock<Mutex<HashMap<(AgentId, ObjectRef), (AgentId, u64)>>> =
    OnceLock::new();

thread_local! {
    static CROSS_PORT_TARGETS: RefCell<HashMap<u64, ObjectRef>> = RefCell::new(HashMap::new());
}

fn cross_port_forwards() -> &'static Mutex<HashMap<(AgentId, ObjectRef), (AgentId, u64)>> {
    CROSS_PORT_FORWARDS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn forward_to_cross_agent_peer(
    rt: &mut Runtime,
    port: ObjectRef,
    message: &Value,
) -> Result<bool, RuntimeError> {
    let route = cross_port_forwards()
        .lock()
        .ok()
        .and_then(|forwards| forwards.get(&(rt.agent_id(), port)).copied());
    let Some((target_agent, forward_id)) = route else {
        return Ok(false);
    };
    let ir = send_ir_from_value(rt, message)?;
    let _ = rusty_js_runtime::agent_scheduler::AgentScheduler::global().post_completion(
        target_agent,
        Box::new(move |target_rt| {
            let port =
                CROSS_PORT_TARGETS.with(|targets| targets.borrow().get(&forward_id).copied());
            if let (Some(port), Ok(message)) = (port, value_from_send_ir(target_rt, &ir)) {
                enqueue_cross_agent_port_message(target_rt, port, message);
            }
        }),
    );
    Ok(true)
}

fn make_cross_agent_transferred_port(
    rt: &mut Runtime,
    source_agent: AgentId,
    source_peer: ObjectRef,
    source_root_key: String,
) -> ObjectRef {
    static CROSS_PORT_SEQ: AtomicU64 = AtomicU64::new(1);
    let port = new_object(rt);
    rt.set_engine_sentinel(port, "__worker_message_port__", Value::Boolean(true));
    install_emitter(rt, port);
    let target_root_key = format!(
        "__cruft_cross_agent_port_{}",
        CROSS_PORT_SEQ.fetch_add(1, Ordering::Relaxed)
    );
    rt.retain_host_roots(target_root_key.clone(), vec![Value::Object(port)]);

    let forward_id = CROSS_PORT_FORWARD_SEQ.fetch_add(1, Ordering::Relaxed);
    CROSS_PORT_TARGETS.with(|targets| targets.borrow_mut().insert(forward_id, port));
    if let Ok(mut forwards) = cross_port_forwards().lock() {
        forwards.insert((source_agent, source_peer), (rt.agent_id(), forward_id));
    }
    register_method(rt, port, "postMessage", move |rt, args| {
        let message = post_message_clone_with_optional_transfer(
            rt,
            &args.first().cloned().unwrap_or(Value::Undefined),
            args.get(1).cloned(),
        )?;
        let ir = send_ir_from_value(rt, &message)?;
        let _ = rusty_js_runtime::agent_scheduler::AgentScheduler::global().post_completion(
            source_agent,
            Box::new(move |source_rt| {
                if let Ok(message) = value_from_send_ir(source_rt, &ir) {
                    enqueue_cross_agent_port_message(source_rt, source_peer, message);
                }
            }),
        );
        Ok(Value::Undefined)
    });
    register_method(rt, port, "close", move |rt, _args| {
        if let Value::Object(port) = rt.current_this() {
            if matches!(
                rt.object_get(port, "__cruft_message_port_closed__"),
                Value::Boolean(true)
            ) {
                return Ok(Value::Undefined);
            }
            rt.set_engine_sentinel(port, "__cruft_message_port_closed__", Value::Boolean(true));
        }
        rt.release_host_roots(&target_root_key);
        let source_root_key = source_root_key.clone();
        let _ = rusty_js_runtime::agent_scheduler::AgentScheduler::global().post_completion(
            source_agent,
            Box::new(move |source_rt| {
                source_rt.release_host_roots(&source_root_key);
            }),
        );
        Ok(Value::Undefined)
    });
    for noop in ["start", "ref", "unref"] {
        register_method(rt, port, noop, |rt, _args| Ok(rt.current_this()));
    }
    port
}

fn enqueue_cross_agent_port_message(rt: &mut Runtime, peer: ObjectRef, message: Value) {
    if matches!(
        rt.object_get(peer, "__message_port_peer__"),
        Value::Object(_)
    ) {
        let roots = match &message {
            Value::Object(message) => vec![peer, *message],
            _ => vec![peer],
        };
        rt.enqueue_host_phase_rooted(
            HostEnqueuePhase::MessageDeliveryMacrotask,
            "MessagePort cross-agent message",
            roots,
            move |rt| {
                let event = new_object(rt);
                rt.object_set(event, "data".into(), message.clone());
                let onmessage = rt.object_get(peer, "onmessage");
                if rt.is_callable(&onmessage) {
                    let _ = rt.call_function(
                        onmessage,
                        Value::Object(peer),
                        vec![Value::Object(event)],
                    );
                }
                let listener = rt.object_get(peer, "__cruft_message_listener");
                if rt.is_callable(&listener) {
                    let _ = rt.call_function(listener, Value::Object(peer), vec![message]);
                }
                Ok(())
            },
        );
    } else {
        enqueue_transferred_port_message(rt, peer, message);
    }
}

fn lower_worker_wasm_modules(rt: &mut Runtime, value: &Value) -> Value {
    if let Some(bytes) = crate::wasm::module_transfer_bytes(rt, value) {
        let marker = new_object(rt);
        let bytes = net_buffer_from_bytes(rt, &bytes);
        rt.object_set(marker, "__cruft_wasm_module_transfer__".into(), bytes);
        return Value::Object(marker);
    }
    let Value::Object(id) = value else {
        return value.clone();
    };
    if let Value::Object(buffer) = rt.object_get(*id, "__wasm_memory_buffer") {
        let marker = new_object(rt);
        rt.object_set(marker, "__wasm_memory_buffer".into(), Value::Object(buffer));
        for key in [
            "__wasm_memory_maximum",
            "__wasm_memory_address64",
            "__wasm_memory_shared",
        ] {
            let field = rt.object_get(*id, key);
            if !matches!(field, Value::Undefined) {
                rt.object_set(marker, key.into(), field);
            }
        }
        return Value::Object(marker);
    }
    if rt.array_buffers.contains_key(id) || rt.typed_array_views.contains_key(id) {
        return value.clone();
    }
    if matches!(
        rt.object_get(*id, "__worker_message_port__"),
        Value::Boolean(true)
    ) || matches!(
        rt.object_get(*id, "__net_bound_socket"),
        Value::Boolean(true)
    ) {
        return value.clone();
    }

    if is_key_object(rt, *id)
        || !matches!(
            rusty_js_runtime::crypto_key_slot(rt, *id, "material"),
            Value::Undefined
        )
    {
        return value.clone();
    }

    if !matches!(
        rt.obj(*id).internal_kind,
        InternalKind::Ordinary | InternalKind::Array
    ) {
        return value.clone();
    }

    let is_array = matches!(rt.obj(*id).internal_kind, InternalKind::Array);
    let copy = if is_array {
        rt.alloc_object(Object::new_array())
    } else {
        new_object(rt)
    };
    for key in rt.ordinary_own_enumerable_string_keys(*id) {
        let child = rt.object_get(*id, &key);
        let lowered = lower_worker_wasm_modules(rt, &child);
        rt.object_set(copy, key.into(), lowered);
    }
    if is_array {
        let length = rt.array_length(*id);
        rt.object_set(copy, "length".into(), Value::Number(length as f64));
    }
    Value::Object(copy)
}

fn restore_worker_wasm_modules(rt: &mut Runtime, value: Value) -> Result<Value, RuntimeError> {
    let Value::Object(id) = value else {
        return Ok(value);
    };
    if let Value::Object(bytes) = rt.object_get(id, "__cruft_wasm_module_transfer__") {
        let bytes = crate::wasm::wasm_bytes(rt, &Value::Object(bytes));
        return crate::wasm::module_from_transfer_bytes(rt, &bytes).map(Value::Object);
    }
    if rt.array_buffers.contains_key(&id) || rt.typed_array_views.contains_key(&id) {
        return Ok(Value::Object(id));
    }
    for key in rt.ordinary_own_enumerable_string_keys(id) {
        let child = rt.object_get(id, &key);
        let restored = restore_worker_wasm_modules(rt, child)?;
        rt.object_set(id, key.into(), restored);
    }
    Ok(Value::Object(id))
}

fn prepare_worker_data(
    rt: &mut Runtime,
    value: &Value,
    transfer_list: Option<Value>,
) -> Result<(Value, Vec<TransferredPortReceiver>), RuntimeError> {
    let listed = transfer_list
        .as_ref()
        .and_then(|value| match value {
            Value::Object(list) => Some(
                (0..rt.array_length(*list))
                    .filter_map(|i| match rt.object_get(*list, &i.to_string()) {
                        Value::Object(id) => Some(id),
                        _ => None,
                    })
                    .collect::<Vec<_>>(),
            ),
            _ => None,
        })
        .unwrap_or_default();
    let mut routes = Vec::new();
    let transformed = replace_worker_ports(rt, value, &listed, &mut routes)?;
    if routes.is_empty()
        && !worker_data_has_transferred_file_handle(rt, &transformed)
        && !worker_data_has_transferred_bound_socket(rt, &transformed)
    {
        let cloned = post_message_clone_with_optional_transfer(rt, value, transfer_list)?;
        return Ok((cloned, routes));
    }
    Ok((transformed, routes))
}

fn worker_data_has_transferred_bound_socket(rt: &Runtime, value: &Value) -> bool {
    let Value::Object(id) = value else {
        return false;
    };
    if matches!(
        rt.object_get(*id, "__cruft_transferred_bound_socket__"),
        Value::Number(_)
    ) {
        return true;
    }
    rt.ordinary_own_enumerable_string_keys(*id)
        .into_iter()
        .any(|key| worker_data_has_transferred_bound_socket(rt, &rt.object_get(*id, &key)))
}

fn worker_data_has_transferred_file_handle(rt: &Runtime, value: &Value) -> bool {
    let Value::Object(id) = value else {
        return false;
    };
    if matches!(
        rt.object_get(*id, "__cruft_transferred_file_handle__"),
        Value::Number(_)
    ) {
        return true;
    }
    rt.ordinary_own_enumerable_string_keys(*id)
        .into_iter()
        .any(|key| worker_data_has_transferred_file_handle(rt, &rt.object_get(*id, &key)))
}

fn replace_worker_ports(
    rt: &mut Runtime,
    value: &Value,
    listed: &[ObjectRef],
    routes: &mut Vec<TransferredPortReceiver>,
) -> Result<Value, RuntimeError> {
    let Value::Object(id) = value else {
        return Ok(value.clone());
    };
    if rt.obj(*id).has_own_str("__cruft_uncloneable") {
        return Err(data_clone_error(
            rt,
            "Cannot clone object of unsupported type.",
        ));
    }
    let peer = match rt.object_get(*id, "__peer") {
        Value::Object(peer) => Some(peer),
        _ => match rt.object_get(*id, "__message_port_peer__") {
            Value::Object(peer) => Some(peer),
            _ => None,
        },
    };
    if matches!(
        rt.object_get(*id, "__worker_message_port__"),
        Value::Boolean(true)
    ) || peer.is_some()
    {
        if !listed.contains(id) {
            return Err(data_clone_error(
                rt,
                "Object that needs transfer was found in message but not listed in transferList",
            ));
        }
        if rt.obj(*id).has_own_str("__cruft_untransferable") {
            return Err(data_clone_error(
                rt,
                "MessagePort is marked as untransferable",
            ));
        }
        let peer =
            peer.ok_or_else(|| data_clone_error(rt, "MessagePort is no longer transferable"))?;
        let route_id = NEXT_TRANSFERRED_PORT_ID.fetch_add(1, Ordering::Relaxed);
        routes.push(TransferredPortReceiver { id: route_id, peer });
        let marker = new_object(rt);
        rt.object_set(
            marker,
            "__cruft_transferred_message_port__".into(),
            Value::Number(route_id as f64),
        );
        return Ok(Value::Object(marker));
    }
    if matches!(
        rt.object_get(*id, "__cruft_file_handle__"),
        Value::Boolean(true)
    ) {
        if !listed.contains(id) {
            return Err(data_clone_error(
                rt,
                "Object that needs transfer was found in message but not listed in transferList",
            ));
        }
        if rt.obj(*id).has_own_str("__cruft_filehandle_busy")
            || rt
                .obj(*id)
                .has_own_str("__cruft_filehandle_webstream_active")
            || matches!(
                rt.object_get(*id, "__cruft_filehandle_stream_borrowed"),
                Value::Boolean(true)
            )
        {
            return Err(data_clone_error(
                rt,
                "FileHandle is not transferable while active",
            ));
        }
        let Value::Number(fd) = rt.object_get(*id, "__cruft_fd") else {
            return Err(data_clone_error(rt, "FileHandle is no longer transferable"));
        };
        if fd < 0.0
            || matches!(
                rt.object_get(*id, "__cruft_filehandle_closed"),
                Value::Boolean(true)
            )
        {
            return Err(data_clone_error(rt, "FileHandle is no longer transferable"));
        }
        let marker = new_object(rt);
        rt.object_set(
            marker,
            "__cruft_transferred_file_handle__".into(),
            Value::Number(fd),
        );
        rt.object_set(marker, "path".into(), rt.object_get(*id, "__cruft_fh_path"));
        return Ok(Value::Object(marker));
    }
    if matches!(
        rt.object_get(*id, "__net_bound_socket"),
        Value::Boolean(true)
    ) {
        if !listed.contains(id) {
            return Err(data_clone_error(
                rt,
                "Object that needs transfer was found in message but not listed in transferList",
            ));
        }
        #[cfg(unix)]
        {
            let fd = crate::net::take_bound_socket_for_ipc_transfer(rt, *id)
                .map_err(|message| data_clone_error(rt, &message))?;
            let marker = new_object(rt);
            rt.object_set(
                marker,
                "__cruft_transferred_bound_socket__".into(),
                Value::Number(fd as f64),
            );
            return Ok(Value::Object(marker));
        }
        #[cfg(not(unix))]
        return Err(data_clone_error(
            rt,
            "BoundSocket transfer requires Unix descriptor passing",
        ));
    }

    if rt.array_buffers.contains_key(id)
        || rt.typed_array_views.contains_key(id)

        || (rt.obj(*id).has_own_str("__blob_bytes")
            && rt.obj(*id).has_own_str("__blob_type")
            && rt.obj(*id).has_own_str("__blob_chunks"))
    {
        return Ok(value.clone());
    }

    if is_key_object(rt, *id)
        || !matches!(
            rusty_js_runtime::crypto_key_slot(rt, *id, "material"),
            Value::Undefined
        )
    {
        return Ok(value.clone());
    }
    let copy = new_object(rt);
    for key in rt.ordinary_own_enumerable_string_keys(*id) {
        let child = rt.object_get(*id, &key);
        let replaced = replace_worker_ports(rt, &child, listed, routes)?;
        rt.object_set(copy, key.clone().into(), replaced);
    }
    Ok(Value::Object(copy))
}

fn restore_transferred_worker_ports(
    rt: &mut Runtime,
    value: Value,
    outbound: Sender<InProcessWorkerOutbound>,
    wake: Arc<(Mutex<u64>, Condvar)>,
) -> Value {
    let Value::Object(id) = value else {
        return value;
    };
    if let Value::Number(route) = rt.object_get(id, "__cruft_transferred_message_port__") {
        return Value::Object(make_transferred_port(rt, route as u64, outbound, wake));
    }
    if let Value::Number(fd) = rt.object_get(id, "__cruft_transferred_file_handle__") {
        let path = match rt.object_get(id, "path") {
            Value::String(path) => path.to_string(),
            _ => String::new(),
        };
        rt.materialize_lazy_global("fs");
        return Value::Object(crate::fs::make_file_handle_for_fd(rt, fd, path));
    }
    if let Value::Number(fd) = rt.object_get(id, "__cruft_transferred_bound_socket__") {
        #[cfg(unix)]
        {
            let realm = rt.current_realm;
            return crate::net::make_bound_socket_for_ipc_transfer(rt, fd as i32, realm)
                .map(Value::Object)
                .unwrap_or(Value::Undefined);
        }
        #[cfg(not(unix))]
        return Value::Undefined;
    }
    if rt.array_buffers.contains_key(&id) || rt.typed_array_views.contains_key(&id) {
        return Value::Object(id);
    }
    for key in rt.ordinary_own_enumerable_string_keys(id) {
        let child = rt.object_get(id, &key);
        let restored = restore_transferred_worker_ports(rt, child, outbound.clone(), wake.clone());
        rt.object_set(id, key.into(), restored);
    }
    Value::Object(id)
}

fn value_from_send_ir(rt: &mut Runtime, ir: &SendIr) -> Result<Value, RuntimeError> {
    let mut table = std::collections::HashMap::new();
    value_from_send_ir_with_table(rt, ir, &mut table)
}

fn value_from_send_ir_with_table(
    rt: &mut Runtime,
    ir: &SendIr,
    table: &mut std::collections::HashMap<u32, ObjectRef>,
) -> Result<Value, RuntimeError> {
    if let SendIr::SharedArray { handle, length } = ir {
        return Ok(Value::Object(crate::node_stubs::shared_array_from_handle(
            rt, *handle, *length,
        )));
    }
    if let SendIr::Composite { props, .. } = ir {
        if let Some((_, buffer_ir)) = props.iter().find(|(key, _)| key == "__wasm_memory_buffer") {
            if let Value::Object(ab) = value_from_send_ir_with_table(rt, buffer_ir, table)? {
                let _buffer_root = rt.push_temporary_value_roots(&[Value::Object(ab)]);
                let mem = crate::wasm::make_memory_object_from_buffer(rt, ab);
                let _memory_root = rt.push_temporary_value_roots(&[Value::Object(mem)]);
                for key in [
                    "__wasm_memory_maximum",
                    "__wasm_memory_address64",
                    "__wasm_memory_shared",
                ] {
                    if let Some((_, value_ir)) = props.iter().find(|(prop, _)| prop == key) {
                        let value = value_from_send_ir_with_table(rt, value_ir, table)?;
                        rt.object_set(mem, key.to_string(), value);
                    }
                }
                return Ok(Value::Object(mem));
            }
        }
    }
    match ir {
        SendIr::Composite {
            ref_id,
            is_array,
            proto_null,
            props,
        } => {
            let obj = if *is_array {
                rt.alloc_object(Object::new_array())
            } else {
                new_object(rt)
            };
            if *proto_null {
                rt.obj_mut(obj).proto = None;
            }

            let _building_root = rt.push_temporary_value_roots(&[Value::Object(obj)]);
            table.insert(*ref_id, obj);
            for (key, value_ir) in props {
                let value = value_from_send_ir_with_table(rt, value_ir, table)?;
                rt.object_set(obj, key.clone().into(), value);
            }
            Ok(Value::Object(obj))
        }
        SendIr::Ref(ref_id) => table
            .get(ref_id)
            .copied()
            .map(Value::Object)
            .ok_or_else(|| RuntimeError::TypeError("send IR: dangling reference".into())),
        other => rematerialize_send_ir(rt, other, None, table),
    }
}

fn install_endpoint(rt: &mut Runtime, obj: ObjectRef, chan_id: usize) {
    install_endpoint_named(rt, obj, chan_id, "send");
}

fn install_endpoint_named(rt: &mut Runtime, obj: ObjectRef, chan_id: usize, send_name: &str) {
    rt.set_engine_sentinel(obj, "__ipc_chan", Value::Number(chan_id as f64));
    rt.object_set(obj, "connected".into(), Value::Boolean(true));
    let validates_child_process_message = send_name == "send";
    register_method(rt, obj, send_name, move |rt, args| {
        if validates_child_process_message {
            validate_ipc_send_arguments(rt, args)?;
        }
        let this = match rt.current_this() {
            Value::Object(t) => t,
            _ => return Ok(Value::Boolean(false)),
        };
        let chan = match chan_of(rt, this) {
            Some(c) => c,
            None => return Ok(Value::Boolean(false)),
        };
        let msg = args.first().cloned().unwrap_or(Value::Undefined);
        #[cfg(unix)]
        let transferred_socket = args.get(1).and_then(|value| match value {
            Value::Object(handle)
                if matches!(rt.object_get(*handle, "__net_stream_id"), Value::Number(_)) =>
            {
                Some(*handle)
            }
            _ => None,
        });
        #[cfg(unix)]
        let keep_socket_open = matches!(args.get(2), Some(Value::Object(options))
            if rt.obj(*options).has_own_str("keepOpen")
                && matches!(rt.object_get(*options, "keepOpen"), Value::Boolean(true)));
        let transferred_server = args.get(1).and_then(|value| match value {
            Value::Object(handle)
                if (matches!(rt.object_get(*handle, "__net_refed"), Value::Boolean(_))
                    || matches!(
                        rt.object_get(*handle, "__net_server_owner"),
                        Value::Object(_)
                    ))
                    && !matches!(rt.object_get(*handle, "__net_stream_id"), Value::Number(_)) =>
            {
                Some(*handle)
            }
            _ => None,
        });
        #[cfg(unix)]
        let transferred_dgram = args.get(1).and_then(|value| match value {
            Value::Object(handle) if crate::dgram::is_ipc_transferable(rt, *handle) => {
                Some(*handle)
            }
            _ => None,
        });
        let has_handle = args.get(1).is_some_and(|v| is_supported_ipc_handle(rt, v));
        #[cfg(unix)]
        let mut deferred_socket_transfer: Option<(u64, i32, Vec<u8>)> = None;
        #[cfg(unix)]
        let payload = if let Some(socket) = transferred_socket {

            let return_token = match (
                rt.object_get(socket, "__net_ipc_transfer_token"),
                rt.object_get(socket, "__net_ipc_transfer_channel"),
            ) {
                (Value::Number(token), Value::Number(channel)) if channel as usize == chan => {
                    Some(token)
                }
                _ => None,
            };
            let control = CHANNELS.with(|channels| {
                channels
                    .borrow()
                    .get(chan)
                    .and_then(Option::as_ref)
                    .filter(|channel| channel.agent_id == rt.agent_id())
                    .and_then(|channel| {
                        channel
                            .ancillary_writer
                            .lock()
                            .unwrap()
                            .as_ref()
                            .and_then(|stream| stream.try_clone().ok())
                    })
            });
            let fd = match if keep_socket_open {
                crate::net::duplicate_socket_for_ipc_transfer(rt, socket)
            } else {
                crate::net::detach_socket_for_ipc_transfer(rt, socket)
            } {
                Ok(fd) => fd,
                Err(_) => return Ok(Value::Boolean(false)),
            };
            let token = NEXT_TRANSFERRED_PORT_ID.fetch_add(1, Ordering::Relaxed);
            if !keep_socket_open {
                rt.set_engine_sentinel(
                    socket,
                    "__net_ipc_transfer_token",
                    Value::Number(token as f64),
                );
                crate::net::register_socket_ipc_transfer_tombstone(rt, socket, token);
            }
            let envelope = new_object(rt);
            rt.object_set(envelope, "__cruft_ipc_message".into(), msg);
            rt.object_set(
                envelope,
                "__cruft_ipc_socket_transfer".into(),
                Value::Number(token as f64),
            );
            if let Some(return_token) = return_token {
                rt.object_set(
                    envelope,
                    "__cruft_ipc_socket_return".into(),
                    Value::Number(return_token),
                );
            }
            let payload = Value::Object(envelope);
            let mut serialized = json_stringify(rt, &payload).into_bytes();
            serialized.push(b'\n');
            if let Some(control) = control {
                if send_ancillary_fd(&control, token, fd) {
                    unsafe { libc::close(fd) };
                } else {
                    deferred_socket_transfer = Some((token, fd, serialized));
                }
            } else {
                deferred_socket_transfer = Some((token, fd, serialized));
            }
            payload
        } else if let Some(socket) = transferred_dgram {
            trace_socket_transfer("dgram-transfer-admitted", 0);
            let control = CHANNELS.with(|channels| {
                channels
                    .borrow()
                    .get(chan)
                    .and_then(Option::as_ref)
                    .filter(|channel| channel.agent_id == rt.agent_id())
                    .and_then(|channel| {
                        channel
                            .ancillary_writer
                            .lock()
                            .unwrap()
                            .as_ref()
                            .and_then(|stream| stream.try_clone().ok())
                    })
            });
            let (fd, sock_type) = match crate::dgram::duplicate_for_ipc_transfer(rt, socket) {
                Ok(transfer) => transfer,
                Err(_) => return Ok(Value::Boolean(false)),
            };
            let token = NEXT_TRANSFERRED_PORT_ID.fetch_add(1, Ordering::Relaxed);
            trace_socket_transfer("dgram-transfer-envelope", token);
            let envelope = new_object(rt);
            rt.object_set(envelope, "__cruft_ipc_message".into(), msg);
            rt.object_set(
                envelope,
                "__cruft_ipc_dgram_transfer".into(),
                Value::Number(token as f64),
            );
            rt.object_set(
                envelope,
                "__cruft_ipc_dgram_type".into(),
                Value::String(Rc::new(JsString::from(sock_type))),
            );
            let payload = Value::Object(envelope);
            let mut serialized = json_stringify(rt, &payload).into_bytes();
            serialized.push(b'\n');
            if let Some(control) = control {
                if send_ancillary_fd(&control, token, fd) {
                    unsafe { libc::close(fd) };
                } else {
                    deferred_socket_transfer = Some((token, fd, serialized));
                }
            } else {
                deferred_socket_transfer = Some((token, fd, serialized));
            }
            payload
        } else if let Some(server) = transferred_server {
            let control = CHANNELS.with(|channels| {
                channels
                    .borrow()
                    .get(chan)
                    .and_then(Option::as_ref)
                    .filter(|channel| channel.agent_id == rt.agent_id())
                    .and_then(|channel| {
                        channel
                            .ancillary_writer
                            .lock()
                            .unwrap()
                            .as_ref()
                            .and_then(|stream| stream.try_clone().ok())
                    })
            });
            let fd = match crate::net::duplicate_server_for_ipc_transfer(rt, server) {
                Ok(fd) => fd,
                Err(_) => return Ok(Value::Boolean(false)),
            };
            let token = NEXT_TRANSFERRED_PORT_ID.fetch_add(1, Ordering::Relaxed);
            trace_socket_transfer("server-transfer-envelope", token);
            let envelope = new_object(rt);
            rt.object_set(envelope, "__cruft_ipc_message".into(), msg);
            rt.object_set(
                envelope,
                "__cruft_ipc_net_server_transfer".into(),
                Value::Number(token as f64),
            );
            let payload = Value::Object(envelope);
            let mut serialized = json_stringify(rt, &payload).into_bytes();
            serialized.push(b'\n');
            if let Some(control) = control {
                if send_ancillary_fd(&control, token, fd) {
                    unsafe { libc::close(fd) };
                } else {
                    deferred_socket_transfer = Some((token, fd, serialized));
                }
            } else {
                deferred_socket_transfer = Some((token, fd, serialized));
            }
            payload
        } else {
            msg
        };
        #[cfg(not(unix))]
        let payload = if transferred_server.is_some() {
            let envelope = new_object(rt);
            rt.object_set(envelope, "__cruft_ipc_message".into(), msg);
            rt.object_set(
                envelope,
                "__cruft_ipc_net_server".into(),
                Value::Boolean(true),
            );
            Value::Object(envelope)
        } else {
            msg
        };
        #[cfg(unix)]
        let ok = if let Some(transfer) = deferred_socket_transfer {
            trace_socket_transfer("transfer-envelope-deferred", transfer.0);
            CHANNELS.with(|channels| {
                channels
                    .borrow()
                    .get(chan)
                    .and_then(Option::as_ref)
                    .filter(|channel| channel.agent_id == rt.agent_id())
                    .map(|channel| {
                        channel
                            .pending_socket_transfers
                            .lock()
                            .unwrap()
                            .push_back(transfer)
                    })
                    .is_some()
            })
        } else {
            if let Value::Object(envelope) = &payload {
                if let Value::Number(token) =
                    rt.object_get(*envelope, "__cruft_ipc_socket_transfer")
                {
                    trace_socket_transfer("transfer-envelope-write", token as u64);
                }
            }
            send_value(rt, chan, &payload)
        };
        #[cfg(not(unix))]
        let ok = send_value(rt, chan, &payload);
        let backlog = match rt.object_get(this, "__ipc_send_backlog") {
            Value::Number(n) => n as u32,
            _ => 0,
        };
        let should_backoff = ok && backlog >= 2;
        if ok && !should_backoff && (has_handle || backlog > 0) {
            rt.object_set(
                this,
                "__ipc_send_backlog".into(),
                Value::Number((backlog + 1) as f64),
            );
        }
        if ok && should_backoff {
            rt.object_set(this, "__ipc_send_backlog".into(), Value::Number(2.0));
        }
        let cb = args.iter().find(|v| rt.is_callable(v)).cloned();
        if let Some(cb) = cb {
            if should_backoff {
                rt.enqueue_host_phase_rooted(
                    HostEnqueuePhase::HostCompletionMacrotask,
                    "node:ipc.send.backpressure-callback",
                    vec![this],
                    move |rt| {
                        rt.object_set(this, "__ipc_send_backlog".into(), Value::Number(0.0));
                        let _ = rt.call_function(cb, Value::Undefined, vec![Value::Null]);
                        Ok(())
                    },
                );
            } else {
                let _ = rt.call_function(cb, Value::Undefined, vec![Value::Null]);
            }
        }
        if should_backoff {
            return Ok(Value::Boolean(false));
        }
        Ok(Value::Boolean(ok))
    });
    register_method(rt, obj, "disconnect", |rt, _a| {
        let this = match rt.current_this() {
            Value::Object(t) => t,
            _ => return Ok(Value::Undefined),
        };

        if crate::node_stubs::is_cluster_worker_bootstrap()
            && matches!(crate::process::canonical_process(rt), Value::Object(process) if process == this)
            && !matches!(
                rt.object_get(this, "__cluster_disconnect_draining"),
                Value::Boolean(true)
            )
        {
            rt.set_engine_sentinel(this, "__cluster_disconnect_draining", Value::Boolean(true));
            let resume = make_callable_rooted(
                rt,
                "cluster.worker.process-disconnect-after-close",
                vec![this],
                move |rt, _args| {
                    let disconnect = rt.object_get(this, "disconnect");
                    if rt.is_callable(&disconnect) {
                        rt.call_function(disconnect, Value::Object(this), Vec::new())?;
                    }
                    Ok(Value::Undefined)
                },
            );

            crate::net::unref_cluster_worker_primary_connections(rt, this);
            crate::net::close_cluster_worker_primary_listener(rt, this);
            crate::net::close_cluster_worker_servers(rt, resume);
            return Ok(Value::Undefined);
        }
        if !matches!(rt.object_get(this, "connected"), Value::Boolean(true)) {
            return Err(ipc_disconnected_error(rt));
        }

        let realm = rt.current_realm;
        if let Some(chan) = chan_of(rt, this) {
            close(rt, chan);
            CHANNELS.with(|v| {
                if let Some(Some(ch)) = v.borrow_mut().get_mut(chan) {
                    if ch.agent_id == rt.agent_id() {
                        ch.disconnect_emitted = true;
                    }
                }
            });
        }
        rt.object_set(this, "connected".into(), Value::Boolean(false));
        enqueue_disconnect(rt, this, realm);
        Ok(Value::Undefined)
    });
    register_method(rt, obj, "close", |rt, _a| {
        let this = match rt.current_this() {
            Value::Object(t) => t,
            _ => return Ok(Value::Undefined),
        };
        if let Some(chan) = chan_of(rt, this) {
            close(rt, chan);
        }
        Ok(Value::Undefined)
    });
}

pub fn spawn_worker(
    rt: &mut Runtime,
    filename: &str,
    worker_data: &Value,
    worker_env: &Value,
) -> Result<ObjectRef, RuntimeError> {
    let wd_json = json_stringify(rt, worker_data);
    let listener = TcpListener::bind("127.0.0.1:0")
        .map_err(|e| RuntimeError::TypeError(format!("Worker: bind: {e}")))?;
    let addr = listener
        .local_addr()
        .map_err(|e| RuntimeError::TypeError(format!("Worker: addr: {e}")))?
        .to_string();
    let exe = std::env::current_exe()
        .map_err(|e| RuntimeError::TypeError(format!("Worker: exe: {e}")))?;
    let mut cmd = Command::new(exe);
    cmd.arg("run").arg(filename);
    cmd.env("CRUFT_CHANNEL_ADDR", &addr);

    cmd.env("CRUFT_CHANNEL_SERIALIZATION", "advanced");
    cmd.env("CRUFT_WORKER", "1");
    cmd.env("CRUFT_WORKER_DATA", &wd_json);
    cmd.stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit());
    let child = cmd
        .spawn()
        .map_err(|e| RuntimeError::TypeError(format!("Worker: spawn: {e}")))?;
    let (stream, _) = listener
        .accept()
        .map_err(|e| RuntimeError::TypeError(format!("Worker: accept: {e}")))?;
    stream.set_nodelay(true).ok();
    let worker = new_object(rt);

    let _worker_root = rt.push_temporary_value_roots(&[Value::Object(worker)]);
    install_emitter_methods_own(rt, worker);
    rt.object_set(
        worker,
        "__worker_threads_worker__".into(),
        Value::Boolean(true),
    );
    rt.object_set(worker, "threadId".into(), Value::Number(1.0));
    let chan_id = attach(rt, stream, worker, Some(child), IpcSerialization::Advanced);
    install_endpoint_named(rt, worker, chan_id, "postMessage");
    for noop in ["ref", "unref"] {
        register_method(rt, worker, noop, |rt, _a| Ok(rt.current_this()));
    }
    register_method(rt, worker, "terminate", |rt, _a| {
        let this = match rt.current_this() {
            Value::Object(t) => t,
            _ => return Ok(Value::Undefined),
        };
        if let Some(chan) = chan_of(rt, this) {
            CHANNELS.with(|v| {
                if let Some(Some(ch)) = v.borrow_mut().get_mut(chan) {
                    if let Some(c) = ch.child.as_mut() {
                        let _ = c.kill();
                    }
                }
            });
        }

        rt.object_set(this, "__worker_terminated".into(), Value::Boolean(true));
        let p = rusty_js_runtime::promise::new_promise(rt);
        rusty_js_runtime::promise::resolve_promise(rt, p, Value::Number(1.0));
        Ok(Value::Object(p))
    });

    rt.enqueue_host_phase_rooted(
        HostEnqueuePhase::HostCompletionMacrotask,
        "worker.online",
        vec![worker],
        move |rt| {
            net_emit(rt, worker, "online", Vec::new());
            Ok(())
        },
    );
    Ok(worker)
}

fn install_worker_stdio_pipe(rt: &mut Runtime, source: ObjectRef) {
    register_method(rt, source, "pipe", |rt, args| {
        let source = match rt.current_this() {
            Value::Object(source) => source,
            _ => return Ok(Value::Undefined),
        };
        let dest = match args.first() {
            Some(Value::Object(dest)) => *dest,
            _ => return Ok(Value::Object(source)),
        };
        let on = rt.object_get(source, "on");
        if !rt.is_callable(&on) {
            return Ok(Value::Object(dest));
        }
        let event = |name: &str| Value::String(Rc::new(JsString::from(name)));
        let on_end = make_callable_rooted(rt, "worker.stdio.pipe.end", vec![dest], move |rt, _| {
            let end = rt.object_get(dest, "end");
            if rt.is_callable(&end) {
                let _ = rt.call_function(end, Value::Object(dest), Vec::new());
            }
            Ok(Value::Undefined)
        });
        let _ = rt.call_function(
            on.clone(),
            Value::Object(source),
            vec![event("end"), Value::Object(on_end)],
        );
        let on_data =
            make_callable_rooted(rt, "worker.stdio.pipe.data", vec![dest], move |rt, args| {
                let write = rt.object_get(dest, "write");
                if rt.is_callable(&write) {
                    let chunk = args.first().cloned().unwrap_or(Value::Undefined);
                    let _ = rt.call_function(write, Value::Object(dest), vec![chunk]);
                }
                Ok(Value::Undefined)
            });
        let _ = rt.call_function(
            on,
            Value::Object(source),
            vec![event("data"), Value::Object(on_data)],
        );
        Ok(Value::Object(dest))
    });
}

fn make_parent_worker_stdin(rt: &mut Runtime, tx: Sender<InProcessWorkerInbound>) -> ObjectRef {
    let stdin = new_object(rt);
    install_emitter(rt, stdin);
    rt.object_set(stdin, "writable".into(), Value::Boolean(true));
    rt.object_set(stdin, "writableEnded".into(), Value::Boolean(false));
    let tx_for_write = tx.clone();
    register_method(rt, stdin, "write", move |rt, args| {
        let value = args.first().cloned().unwrap_or(Value::Undefined);
        let ir = send_ir_from_value(rt, &value)?;
        Ok(Value::Boolean(
            tx_for_write
                .send(InProcessWorkerInbound::StdinData(ir))
                .is_ok(),
        ))
    });
    register_method(rt, stdin, "end", move |rt, args| {
        if let Some(value) = args
            .first()
            .filter(|v| !matches!(v, Value::Undefined | Value::Null))
        {
            let ir = send_ir_from_value(rt, value)?;
            let _ = tx.send(InProcessWorkerInbound::StdinData(ir));
        }
        let _ = tx.send(InProcessWorkerInbound::StdinEnd);
        if let Value::Object(this) = rt.current_this() {
            rt.object_set(this, "writableEnded".into(), Value::Boolean(true));
            net_emit(rt, this, "finish", Vec::new());
        }
        Ok(rt.current_this())
    });
    stdin
}

fn install_worker_side_stdio(
    rt: &mut Runtime,
    to_main: &Sender<InProcessWorkerOutbound>,
    parent_wake: &Arc<(Mutex<u64>, Condvar)>,
    is_stderr: bool,
) -> ObjectRef {
    let stream = new_object(rt);
    install_emitter(rt, stream);
    rt.object_set(stream, "writable".into(), Value::Boolean(true));
    rt.object_set(stream, "isTTY".into(), Value::Boolean(false));
    let tx = to_main.clone();
    let wake = parent_wake.clone();
    register_method(rt, stream, "write", move |rt, args| {
        let value = args.first().cloned().unwrap_or(Value::Undefined);
        let ir = send_ir_from_value(rt, &value)?;
        let event = if is_stderr {
            InProcessWorkerOutbound::StderrData(ir)
        } else {
            InProcessWorkerOutbound::StdoutData(ir)
        };
        let sent = tx.send(event).is_ok();
        if sent {
            notify_agent_wake(&wake);
        }
        if let Some(callback) = args
            .iter()
            .skip(1)
            .find(|value| rt.is_callable(value))
            .cloned()
        {
            let _ = rt.call_function(callback, Value::Undefined, Vec::new());
        }
        Ok(Value::Boolean(sent))
    });
    let tx = to_main.clone();
    let wake = parent_wake.clone();
    register_method(rt, stream, "end", move |rt, args| {
        if let Some(value) = args
            .first()
            .filter(|v| !matches!(v, Value::Undefined | Value::Null) && !rt.is_callable(v))
        {
            let ir = send_ir_from_value(rt, value)?;
            let _ = tx.send(if is_stderr {
                InProcessWorkerOutbound::StderrData(ir)
            } else {
                InProcessWorkerOutbound::StdoutData(ir)
            });
        }
        let end = if is_stderr {
            InProcessWorkerOutbound::StderrEnd
        } else {
            InProcessWorkerOutbound::StdoutEnd
        };
        if tx.send(end).is_ok() {
            notify_agent_wake(&wake);
        }
        Ok(rt.current_this())
    });

    if let Value::Object(process) = crate::process::canonical_process(rt) {
        rt.object_set(
            process,
            if is_stderr { "stderr" } else { "stdout" }.into(),
            Value::Object(stream),
        );
    }
    stream
}

fn end_worker_stdio_readable(rt: &mut Runtime, stream: ObjectRef) {
    if matches!(
        rt.object_get(stream, "__cruft_worker_stdio_ended"),
        Value::Boolean(true)
    ) {
        return;
    }
    rt.set_engine_sentinel(stream, "__cruft_worker_stdio_ended", Value::Boolean(true));
    let push = rt.object_get(stream, "push");
    if rt.is_callable(&push) {
        let _ = rt.call_function(push, Value::Object(stream), vec![Value::Null]);
    } else {
        rt.object_set(stream, "readableEnded".into(), Value::Boolean(true));
        net_emit(rt, stream, "end", Vec::new());
    }
}

fn pipe_worker_stdio_to_parent(rt: &mut Runtime, stream: ObjectRef, name: &str) {

    rt.set_engine_sentinel(stream, "__cruft_worker_stdio_pipe", sval_ipc(name));
}

fn forward_worker_stdio(rt: &mut Runtime, stream: ObjectRef, chunk: Value) {
    if let Value::String(name) = rt.object_get(stream, "__cruft_worker_stdio_pipe") {
        if let Value::Object(process) = crate::process::canonical_process(rt) {
            if let Value::Object(target) = rt.object_get(process, name.as_str()) {
                let write = rt.object_get(target, "write");
                if rt.is_callable(&write) {
                    let _ = rt.call_function(write, Value::Object(target), vec![chunk.clone()]);
                }
            }
        }
        if !crate::net::net_has_listener(rt, stream, "data") {
            return;
        }
    }
    let push = rt.object_get(stream, "push");
    if rt.is_callable(&push) {
        let _ = rt.call_function(push, Value::Object(stream), vec![chunk]);
    } else {
        net_emit(rt, stream, "data", vec![chunk]);
    }
}

fn make_parent_worker_stdout(rt: &mut Runtime) -> ObjectRef {
    crate::stream::ensure_installed(rt);
    let stdout = match rt.global_get("stream") {
        Value::Object(stream) => match rt.object_get(stream, "Readable") {
            readable if rt.is_callable(&readable) => match rt.construct(readable, Vec::new()) {
                Ok(Value::Object(stdout)) => stdout,
                _ => new_object(rt),
            },
            _ => new_object(rt),
        },
        _ => new_object(rt),
    };
    let _stdout_root = rt.push_temporary_value_roots(&[Value::Object(stdout)]);
    if !rt.is_callable(&rt.object_get(stdout, "on")) {
        install_emitter(rt, stdout);
        rt.object_set(stdout, "readable".into(), Value::Boolean(true));
        rt.object_set(stdout, "readableEnded".into(), Value::Boolean(false));
    }
    install_worker_stdio_pipe(rt, stdout);
    stdout
}

fn process_env_entries(rt: &mut Runtime, env: ObjectRef) -> BTreeMap<String, String> {
    let mut entries = BTreeMap::new();
    let Ok(Value::Object(names)) = rt.own_property_names_via(&Value::Object(env)) else {
        return entries;
    };
    for index in 0..rt.array_length(names) {
        let Value::String(name) = rt.object_get(names, &index.to_string()) else {
            continue;
        };
        let name = name.as_str().to_string();
        let value = rt.object_get(env, &name);
        if !matches!(value, Value::Undefined | Value::Null) {
            entries.insert(name, abstract_ops::to_string(&value).as_ref().clone());
        }
    }
    entries
}

pub fn snapshot_worker_environment(
    rt: &mut Runtime,
    env: ObjectRef,
) -> Result<WorkerEnvironment, RuntimeError> {
    let snapshot = new_object(rt);
    let _snapshot_root = rt.push_temporary_value_roots(&[Value::Object(snapshot)]);
    for (name, value) in process_env_entries(rt, env) {
        rt.object_set(
            snapshot,
            name,
            Value::String(Rc::new(JsString::from(value))),
        );
    }
    Ok(WorkerEnvironment::Snapshot(send_ir_from_value(
        rt,
        &Value::Object(snapshot),
    )?))
}

fn shared_process_env_proxy(
    rt: &mut Runtime,
    shared: Arc<Mutex<BTreeMap<String, String>>>,
) -> Value {
    let target = new_object(rt);
    let handler = new_object(rt);
    let get_shared = shared.clone();
    register_method(rt, handler, "get", move |_rt, args| {
        let Some(Value::String(key)) = args.get(1) else {
            return Ok(Value::Undefined);
        };
        Ok(get_shared
            .lock()
            .unwrap()
            .get(key.as_str())
            .cloned()
            .map(|value| Value::String(Rc::new(JsString::from(value))))
            .unwrap_or(Value::Undefined))
    });
    let set_shared = shared.clone();
    register_method(rt, handler, "set", move |_rt, args| {
        let (Some(Value::String(key)), Some(value)) = (args.get(1), args.get(2)) else {
            return Ok(Value::Boolean(true));
        };
        set_shared.lock().unwrap().insert(
            key.as_str().to_string(),
            abstract_ops::to_string(value).as_ref().clone(),
        );
        Ok(Value::Boolean(true))
    });
    let own_keys_shared = shared.clone();
    register_method(rt, handler, "ownKeys", move |rt, _args| {
        let keys: Vec<String> = own_keys_shared.lock().unwrap().keys().cloned().collect();
        let result = new_object(rt);
        let length = keys.len();
        for (index, key) in keys.into_iter().enumerate() {
            rt.object_set(
                result,
                index.to_string(),
                Value::String(Rc::new(JsString::from(key))),
            );
        }
        rt.object_set(result, "length".into(), Value::Number(length as f64));
        Ok(Value::Object(result))
    });
    let descriptor_shared = shared.clone();
    register_method(rt, handler, "getOwnPropertyDescriptor", move |rt, args| {
        let Some(Value::String(key)) = args.get(1) else {
            return Ok(Value::Undefined);
        };
        let Some(value) = descriptor_shared.lock().unwrap().get(key.as_str()).cloned() else {
            return Ok(Value::Undefined);
        };
        let descriptor = new_object(rt);
        rt.object_set(
            descriptor,
            "value".into(),
            Value::String(Rc::new(JsString::from(value))),
        );
        rt.object_set(descriptor, "writable".into(), Value::Boolean(true));
        rt.object_set(descriptor, "enumerable".into(), Value::Boolean(true));
        rt.object_set(descriptor, "configurable".into(), Value::Boolean(true));
        Ok(Value::Object(descriptor))
    });
    let delete_shared = shared.clone();
    register_method(rt, handler, "deleteProperty", move |_rt, args| {
        if let Some(Value::String(key)) = args.get(1) {
            delete_shared.lock().unwrap().remove(key.as_str());
        }
        Ok(Value::Boolean(true))
    });
    let has_shared = shared;
    register_method(rt, handler, "has", move |_rt, args| {
        let present = matches!(args.get(1), Some(Value::String(key)) if has_shared.lock().unwrap().contains_key(key.as_str()));
        Ok(Value::Boolean(present))
    });
    rt.construct(
        rt.global_get("Proxy"),
        vec![Value::Object(target), Value::Object(handler)],
    )
    .unwrap_or(Value::Object(target))
}

pub fn share_worker_environment(
    rt: &mut Runtime,
    process: ObjectRef,
    env: ObjectRef,
) -> WorkerEnvironment {
    let shared = Arc::new(Mutex::new(process_env_entries(rt, env)));
    let proxy = shared_process_env_proxy(rt, shared.clone());
    rt.object_set(process, "env".into(), proxy);
    WorkerEnvironment::Shared(shared)
}

pub fn spawn_inprocess_worker(
    rt: &mut Runtime,
    filename: &str,
    worker_data: &Value,
    transfer_list: Option<Value>,
    worker_env: WorkerEnvironment,
    worker_argv: Vec<String>,
    worker_exec_argv: Vec<String>,
    worker_name: String,
    use_stdin: bool,
    use_stdout: bool,
    use_stderr: bool,
    track_unmanaged_fds: bool,
    resource_limits: WorkerResourceLimits,
) -> Result<ObjectRef, RuntimeError> {
    let (worker_data, transferred_ports) = prepare_worker_data(rt, worker_data, transfer_list)?;
    let worker_data_ir = send_ir_from_value(rt, &worker_data)?;
    let (to_worker_tx, to_worker_rx) = std::sync::mpsc::channel::<InProcessWorkerInbound>();
    let (to_main_tx, to_main_rx) = std::sync::mpsc::channel::<InProcessWorkerOutbound>();
    let alive = Arc::new(AtomicBool::new(true));
    let elu = Arc::new(WorkerEventLoopUtilization::new());
    let worker_alive = alive.clone();
    let worker_elu = elu.clone();
    let exit_code = Arc::new(AtomicI32::new(0));
    let worker_exit_code = exit_code.clone();
    let file = filename.to_string();
    let parent_wake = rt.agent_wake_handle();
    let worker_agent_id = next_inprocess_worker_agent_id();
    let worker_thread_name = worker_name.clone();
    let worker_resource_limits = resource_limits.clone();

    const WORKER_NATIVE_STACK_BYTES: usize = 16 * 1024 * 1024;
    let worker_stack_budget_bytes = worker_resource_limits
        .stack_size_mb
        .map(|mb| (mb * 1024.0 * 1024.0) as usize)
        .unwrap_or(WORKER_NATIVE_STACK_BYTES);
    std::thread::Builder::new()
        .name("cruft-worker".to_string())
        .stack_size(WORKER_NATIVE_STACK_BYTES)
        .spawn(move || {
            rusty_js_runtime::interp::publish_native_stack_bounds(worker_stack_budget_bytes);
            #[cfg(target_os = "linux")]
            worker_elu
                .os_tid
                .store(unsafe { libc::gettid() }, Ordering::SeqCst);
            run_inprocess_worker_thread(
                worker_agent_id,
                file,
                worker_data_ir,
                worker_env,
                worker_argv,
                worker_exec_argv,
                worker_thread_name,
                use_stdin,
                use_stdout,
                track_unmanaged_fds,
                worker_resource_limits,
                to_worker_rx,
                to_main_tx,
                worker_alive,
                worker_elu,
                worker_exit_code,
                parent_wake,
            );
        })
        .map_err(|e| RuntimeError::TypeError(format!("Worker: thread spawn: {e}")))?;

    let worker = new_object(rt);

    let _worker_root = rt.push_temporary_value_roots(&[Value::Object(worker)]);
    let construction_root_key = format!(
        "__cruft_inprocess_worker_construction_{}",
        worker_agent_id.raw()
    );
    rt.retain_host_roots(construction_root_key.clone(), vec![Value::Object(worker)]);
    install_emitter_methods_own(rt, worker);
    rt.object_set(
        worker,
        "__worker_threads_worker__".into(),
        Value::Boolean(true),
    );
    rt.object_set(
        worker,
        "threadId".into(),
        Value::Number(worker_agent_id.raw() as f64),
    );
    rt.object_set(
        worker,
        "threadName".into(),
        Value::String(Rc::new(JsString::from(worker_name))),
    );
    rt.object_set(worker, "connected".into(), Value::Boolean(true));
    rt.set_engine_sentinel(worker, "__cruft_worker_refed", Value::Boolean(true));
    let performance = new_object(rt);
    let performance_elu = elu.clone();
    let performance_alive = alive.clone();
    register_method(rt, performance, "eventLoopUtilization", move |rt, args| {
        if !performance_alive.load(Ordering::SeqCst) {
            let value = new_object(rt);
            rt.object_set(value, "idle".into(), Value::Number(0.0));
            rt.object_set(value, "active".into(), Value::Number(0.0));
            rt.object_set(value, "utilization".into(), Value::Number(0.0));
            return Ok(Value::Object(value));
        }
        let (current_idle, current_active) = performance_elu.snapshot();
        let read = |value: Option<&Value>| match value {
            Some(Value::Object(value)) => match (
                rt.object_get(*value, "idle"),
                rt.object_get(*value, "active"),
            ) {
                (Value::Number(idle), Value::Number(active)) if idle >= 0.0 && active >= 0.0 => {
                    Some((idle, active))
                }
                _ => None,
            },
            _ => None,
        };
        let (idle, active) = match (read(args.first()), read(args.get(1))) {
            (Some(a), Some(b)) => ((a.0 - b.0).max(0.0), (a.1 - b.1).max(0.0)),
            (Some(a), None) => (
                (current_idle - a.0).max(0.0),
                (current_active - a.1).max(0.0),
            ),
            _ => (current_idle, current_active),
        };
        let value = new_object(rt);
        rt.object_set(value, "idle".into(), Value::Number(idle));
        rt.object_set(value, "active".into(), Value::Number(active));
        let total = idle + active;
        rt.object_set(
            value,
            "utilization".into(),
            Value::Number(if total == 0.0 { 0.0 } else { active / total }),
        );
        Ok(Value::Object(value))
    });
    rt.object_set(worker, "performance".into(), Value::Object(performance));
    let message_port_resource = new_object(rt);
    let _message_port_resource_root =
        rt.push_temporary_value_roots(&[Value::Object(message_port_resource)]);
    rt.retain_host_roots(
        construction_root_key.clone(),
        vec![Value::Object(worker), Value::Object(message_port_resource)],
    );
    rt.set_engine_sentinel(
        message_port_resource,
        "__cruft_worker_message_port_refed",
        Value::Boolean(false),
    );
    register_method(rt, message_port_resource, "hasRef", |rt, _args| {
        Ok(match rt.current_this() {
            Value::Object(port) => rt.object_get(port, "__cruft_worker_message_port_refed"),
            _ => Value::Boolean(false),
        })
    });
    rt.set_engine_sentinel(
        worker,
        "__cruft_worker_message_port_resource",
        Value::Object(message_port_resource),
    );
    let _ =
        crate::node_stubs::async_hooks_emit_init_for_global(rt, "WORKER", Value::Object(worker));
    let _ = crate::node_stubs::async_hooks_emit_init_for_global(
        rt,
        "MESSAGEPORT",
        Value::Object(message_port_resource),
    );
    if !resource_limits.is_empty() {
        resource_limits.install_projection(rt, worker);
    }
    let stdin_obj = use_stdin.then(|| make_parent_worker_stdin(rt, to_worker_tx.clone()));

    let stdout_obj = Some(make_parent_worker_stdout(rt));
    let stderr_obj = Some(make_parent_worker_stdout(rt));
    for (stream, wanted, name) in [
        (stdout_obj, use_stdout, "stdout"),
        (stderr_obj, use_stderr, "stderr"),
    ] {
        if let (Some(stream), false) = (stream, wanted) {
            pipe_worker_stdio_to_parent(rt, stream, name);
        }
    }
    if let Some(stdin) = stdin_obj {
        rt.object_set(worker, "stdin".into(), Value::Object(stdin));
    }
    if let Some(stdout) = stdout_obj {
        rt.object_set(worker, "stdout".into(), Value::Object(stdout));
    }
    if let Some(stderr) = stderr_obj {
        rt.object_set(worker, "stderr".into(), Value::Object(stderr));
    }
    let id = INPROCESS_WORKERS.with(|v| {
        let mut v = v.borrow_mut();
        v.push(Some(InProcessWorker {
            agent_id: rt.agent_id(),
            worker_agent_id,
            to_worker: to_worker_tx,
            from_worker: Arc::new(Mutex::new(to_main_rx)),
            target: worker,
            realm: rt.current_realm,
            stdin_obj,
            stdout_obj,
            stderr_obj,
            alive,
            elu,
            exit_code,
            transferred_ports: transferred_ports
                .into_iter()
                .map(|route| (route.id, route.peer))
                .collect(),
            exit_done: false,
            stashed: std::collections::VecDeque::new(),
        }));
        v.len() - 1
    });

    rt.release_host_roots(&construction_root_key);
    rt.set_engine_sentinel(worker, "__inprocess_worker", Value::Number(id as f64));
    rt.set_engine_sentinel(
        worker,
        "__inprocess_worker_agent_id",
        Value::Number(worker_agent_id.raw() as f64),
    );
    rt.enqueue_host_phase_rooted(
        HostEnqueuePhase::HostCompletionMacrotask,
        "worker.online",
        vec![worker],
        move |rt| {
            net_emit(rt, worker, "online", Vec::new());
            Ok(())
        },
    );
    register_method(rt, worker, "postMessage", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(t) => t,
            _ => return Ok(Value::Boolean(false)),
        };
        let id = match rt.object_get(this, "__inprocess_worker") {
            Value::Number(n) => n as usize,
            _ => return Ok(Value::Boolean(false)),
        };
        let msg = args.first().cloned().unwrap_or(Value::Undefined);
        let lowered = lower_worker_wasm_modules(rt, &msg);
        let (cloned, transferred_ports) = prepare_worker_data(rt, &lowered, args.get(1).cloned())?;
        let ir = send_ir_from_value(rt, &cloned)?;
        let ok = INPROCESS_WORKERS.with(|v| {
            v.borrow_mut()
                .get_mut(id)
                .and_then(|slot| slot.as_mut())
                .map(|w| {
                    w.transferred_ports.extend(
                        transferred_ports
                            .into_iter()
                            .map(|route| (route.id, route.peer)),
                    );
                    let sent = w.agent_id == rt.agent_id()
                        && w.to_worker
                            .send(InProcessWorkerInbound::Message(ir))
                            .is_ok();
                    if sent {
                        let woke = rusty_js_runtime::agent_scheduler::AgentScheduler::global()
                            .lookup(w.worker_agent_id)
                            .map(|handle| {
                                handle.wake();
                            })
                            .is_some();
                        record_inprocess_worker_post_wake(woke);
                    }
                    sent
                })
                .unwrap_or(false)
        });
        if let Some(cb) = args.iter().find(|v| rt.is_callable(v)).cloned() {
            let _ = rt.call_function(cb, Value::Undefined, vec![Value::Null]);
        }
        Ok(Value::Boolean(ok))
    });
    register_method(rt, worker, "hasRef", |rt, _a| {
        Ok(match rt.current_this() {
            Value::Object(worker) => rt.object_get(worker, "__cruft_worker_refed"),
            _ => Value::Boolean(false),
        })
    });
    for (name, refed) in [("ref", true), ("unref", false)] {
        register_method(rt, worker, name, move |rt, _a| {
            if let Value::Object(worker) = rt.current_this() {
                rt.set_engine_sentinel(worker, "__cruft_worker_refed", Value::Boolean(refed));
                if let Value::Object(port) =
                    rt.object_get(worker, "__cruft_worker_message_port_resource")
                {
                    rt.set_engine_sentinel(
                        port,
                        "__cruft_worker_message_port_refed",
                        Value::Boolean(refed),
                    );
                }
            }
            Ok(rt.current_this())
        });
    }

    register_method(rt, worker, "getHeapSnapshot", |rt, args| {
        let Value::Object(this) = rt.current_this() else {
            return Ok(Value::Undefined);
        };
        let helper = match rt.engine_helpers.get("__cruft_worker_heap_snapshot") {
            Some(helper) => helper.clone(),
            None => {
                let _ = rt.run_script(
            r#"globalThis.__cruft_worker_heap_snapshot = function (worker, exited, options) {
  if (options !== undefined) {
    if (options === null || typeof options !== 'object' || Array.isArray(options)) {
      let received;
      if (options == null) received = ` Received ${options}`;
      else if (typeof options === 'function') received = ` Received function ${options.name}`;
      else if (typeof options === 'object') received = ` Received an instance of ${options.constructor?.name ?? 'Object'}`;
      else {
        let shown = require('util').inspect(options, { colors: false });
        if (shown.length > 28) shown = `${shown.slice(0, 25)}...`;
        received = ` Received type ${typeof options} (${shown})`;
      }
      const error = new TypeError(`The "options" argument must be of type object.${received}`);
      error.code = 'ERR_INVALID_ARG_TYPE';
      throw error;
    }
  }
  if (exited) {
    const error = new Error('Worker instance not running');
    error.code = 'ERR_WORKER_NOT_RUNNING';
    return Promise.reject(error);
  }
  return Promise.resolve(require('v8').getHeapSnapshot(options));
};"#,
            "cruft:worker-heap-snapshot",
        );

                let helper = rt.global_get("__cruft_worker_heap_snapshot");
                let _ = rt.run_script(
                    "delete globalThis.__cruft_worker_heap_snapshot;",
                    "cruft:worker-heap-snapshot",
                );
                rt.engine_helpers
                    .insert("__cruft_worker_heap_snapshot".into(), helper.clone());
                helper
            }
        };
        let exited = Value::Boolean(matches!(
            rt.object_get(this, "__cruft_worker_exited"),
            Value::Boolean(true)
        ));
        rt.call_function(
            helper,
            Value::Undefined,
            vec![
                Value::Object(this),
                exited,
                args.first().cloned().unwrap_or(Value::Undefined),
            ],
        )
    });

    register_method(rt, worker, "cpuUsage", |rt, args| {
        let Value::Object(this) = rt.current_this() else {
            return Ok(Value::Undefined);
        };
        let helper = match rt.engine_helpers.get("__cruft_worker_cpu_usage") {
            Some(helper) => helper.clone(),
            None => {
                let _ = rt.run_script(
                    r#"globalThis.__cruft_worker_cpu_usage = function (sample, prev) {
  // Node's internal errors stringify as `Name [CODE]: message`.
  const coded = (Ctor, code, message) => {
    const e = new Ctor(message);
    e.code = code;
    Object.defineProperty(e, 'toString', {
      value() { return `${this.name} [${this.code}]: ${this.message}`; },
      configurable: true, writable: true,
    });
    return e;
  };
  if (prev !== undefined && prev !== null && !Number.isNaN(prev)) {
    if (typeof prev !== 'object' || Array.isArray(prev)) {
      throw coded(TypeError, 'ERR_INVALID_ARG_TYPE', 'The "prevValue" argument must be of type object.');
    }
    for (const key of ['user', 'system']) {
      const v = prev[key];
      if (typeof v !== 'number') {
        throw coded(TypeError, 'ERR_INVALID_ARG_TYPE', `The "prevValue.${key}" property must be of type number.`);
      }
      if (!(v >= 0) || !Number.isFinite(v)) {
        throw coded(RangeError, 'ERR_OUT_OF_RANGE', `The property 'prevValue.${key}' is invalid. Received ${v}`);
      }
    }
  } else {
    prev = undefined;
  }
  if (sample === null) {
    return Promise.reject(coded(Error, 'ERR_WORKER_NOT_RUNNING', 'Worker instance not running'));
  }
  const usage = prev
    ? { user: sample.user - prev.user, system: sample.system - prev.system }
    : sample;
  return Promise.resolve(usage);
};"#,
                    "cruft:worker-cpu-usage",
                );
                let helper = rt.global_get("__cruft_worker_cpu_usage");
                let _ = rt.run_script(
                    "delete globalThis.__cruft_worker_cpu_usage;",
                    "cruft:worker-cpu-usage",
                );
                rt.engine_helpers
                    .insert("__cruft_worker_cpu_usage".into(), helper.clone());
                helper
            }
        };
        let tid = match rt.object_get(this, "__inprocess_worker") {
            Value::Number(index) => INPROCESS_WORKERS.with(|workers| {
                workers
                    .borrow()
                    .get(index as usize)
                    .and_then(|slot| slot.as_ref())
                    .filter(|worker| !worker.exit_done)
                    .map(|worker| worker.elu.os_tid.load(Ordering::SeqCst))
            }),
            _ => None,
        };
        let sample = match tid.and_then(worker_thread_cpu_usage_us) {
            Some((user, system)) => {
                let sample = new_object(rt);
                rt.object_set(sample, "user".into(), Value::Number(user));
                rt.object_set(sample, "system".into(), Value::Number(system));
                Value::Object(sample)
            }
            None => Value::Null,
        };
        rt.call_function(
            helper,
            Value::Undefined,
            vec![sample, args.first().cloned().unwrap_or(Value::Undefined)],
        )
    });

    register_method(rt, worker, "@@asyncDispose", |rt, _a| {
        let Value::Object(this) = rt.current_this() else {
            return Ok(Value::Undefined);
        };
        let terminate = rt.object_get(this, "terminate");
        if rt.is_callable(&terminate) {
            return rt.call_function(terminate, Value::Object(this), Vec::new());
        }
        Ok(Value::Undefined)
    });
    register_method(rt, worker, "terminate", |rt, _a| {
        let this = match rt.current_this() {
            Value::Object(t) => t,
            _ => return Ok(Value::Undefined),
        };
        let mut exited = false;
        if let Value::Number(n) = rt.object_get(this, "__inprocess_worker") {
            INPROCESS_WORKERS.with(|v| {
                if let Some(Some(w)) = v.borrow_mut().get_mut(n as usize) {
                    if w.agent_id == rt.agent_id() {
                        exited = w.exit_done;
                        if !exited {
                            w.alive.store(false, Ordering::SeqCst);

                            rusty_js_runtime::agent_scheduler::AgentScheduler::global()
                                .terminate(w.worker_agent_id);
                        }
                    }
                }
            });
        }
        let p = rusty_js_runtime::promise::new_promise(rt);
        if exited {
            rusty_js_runtime::promise::resolve_promise(rt, p, Value::Undefined);
            return Ok(Value::Object(p));
        }
        rt.object_set(this, "connected".into(), Value::Boolean(false));

        rt.object_set(this, "__worker_terminated".into(), Value::Boolean(true));
        rusty_js_runtime::promise::resolve_promise(rt, p, Value::Number(1.0));
        Ok(Value::Object(p))
    });
    Ok(worker)
}

fn terminate_owned_inprocess_workers(rt: &Runtime) {
    let agent_id = rt.agent_id();
    INPROCESS_WORKERS.with(|workers| {
        for worker in workers.borrow().iter().flatten() {
            if worker.agent_id == agent_id && !worker.exit_done {
                worker.alive.store(false, Ordering::SeqCst);
            }
        }
    });
}

enum WorkerUncaught {

    Handled,

    Fatal {
        code: i32,
        report: bool,
        error: RuntimeError,
    },
}

fn worker_materialize_engine_error(rt: &mut Runtime, error: RuntimeError) -> RuntimeError {
    let (kind, message) = match &error {
        RuntimeError::RangeError(message) => ("RangeError", message),
        RuntimeError::TypeError(message) => ("TypeError", message),
        RuntimeError::ReferenceError(message) => ("ReferenceError", message),
        RuntimeError::SyntaxError(message) => ("SyntaxError", message),
        _ => return error,
    };
    let message = message.clone();
    match rusty_js_runtime::intrinsics::make_error_instance(rt, kind, &message) {
        Some(object) => RuntimeError::Thrown(Value::Object(object)),
        None => error,
    }
}

fn worker_uncaught_disposition(rt: &mut Runtime, error: RuntimeError) -> WorkerUncaught {
    let error = worker_materialize_engine_error(rt, error);
    let RuntimeError::Thrown(thrown) = &error else {
        return WorkerUncaught::Fatal {
            code: 1,
            report: true,
            error,
        };
    };
    let thrown = thrown.clone();
    let Value::Object(process) = crate::process::canonical_process(rt) else {
        return WorkerUncaught::Fatal {
            code: 1,
            report: true,
            error,
        };
    };

    if rt
        .obj(process)
        .get_own_str_borrowed("_fatalException")
        .is_some()
        && matches!(rt.object_get(process, "_fatalException"), Value::Undefined)
    {
        return WorkerUncaught::Fatal {
            code: 6,
            report: false,
            error,
        };
    }
    let origin = Value::String(Rc::new(JsString::from("uncaughtException")));
    match crate::process::emit_process_event_checked_for(
        rt,
        process,
        "uncaughtException",
        vec![thrown, origin],
    ) {
        Ok(true) => WorkerUncaught::Handled,
        Ok(false) => WorkerUncaught::Fatal {
            code: 1,
            report: true,
            error,
        },

        Err(next) => WorkerUncaught::Fatal {
            code: 1,
            report: true,
            error: next,
        },
    }
}

fn set_worker_exit_code(rt: &mut Runtime, code: i32) {
    if let Value::Object(process) = crate::process::canonical_process(rt) {
        let _ = rt.set_or_throw_via(
            &Value::Object(process),
            &Value::String(Rc::new(JsString::from("exitCode"))),
            &Value::Number(code as f64),
        );
    }
}

fn worker_host_error_stack(rt: &mut Runtime, object: ObjectRef) -> Option<String> {
    if let Some(descriptor) = rt.obj(object).get_own("stack") {
        if descriptor.getter.is_none() {
            return match &descriptor.value {
                Value::String(stack) => Some(stack.as_str().to_string()),
                _ => None,
            };
        }
    }
    let getter = match rt.global_get("Error") {
        Value::Object(error_ctor) => match rt.object_get(error_ctor, "prototype") {
            Value::Object(proto) => rt
                .obj(proto)
                .get_own("stack")
                .and_then(|d| d.getter.clone()),
            _ => None,
        },
        _ => None,
    };
    let value = match getter {
        Some(getter) => rt
            .call_function(getter, Value::Object(object), vec![])
            .ok()?,
        None => rt.object_get(object, "stack"),
    };
    match value {
        Value::String(stack) => Some(stack.as_str().to_string()),
        _ => None,
    }
}

fn worker_error_envelope(rt: &mut Runtime, error: &RuntimeError) -> SendIr {
    use rusty_js_runtime::send_ir::SendStr;
    let owned = |text: String| SendIr::Str(SendStr::Owned(text));
    let (error_name, value) = worker_runtime_error_fields(rt, error);
    let mut props = vec![
        ("status".to_string(), owned("throw".to_string())),
        ("value".to_string(), owned(value)),
        ("errorName".to_string(), owned(error_name)),
    ];
    if let RuntimeError::Thrown(thrown) = error {

        let is_error = match thrown {
            Value::Object(object) => {
                matches!(rt.obj(*object).internal_kind, rusty_js_runtime::value::InternalKind::Error)
                    || worker_value_is_error(rt, *object)

                    || (matches!(rt.object_get(*object, "message"), Value::String(_))
                        && matches!(rt.object_get(*object, "stack"), Value::String(_)))
            }
            _ => false,
        };
        if !is_error {
            props.push(("kind".to_string(), owned("value".to_string())));
            match thrown {
                Value::Symbol(_) => {
                    if let Value::Object(symbol_ctor) = rt.global_get("Symbol") {
                        let key_for = rt.object_get(symbol_ctor, "keyFor");
                        if let Ok(Value::String(key)) = rt.call_function(
                            key_for,
                            Value::Object(symbol_ctor),
                            vec![thrown.clone()],
                        ) {
                            props.push(("symbolFor".to_string(), owned(key.as_str().to_string())));
                        }
                    }
                }
                Value::Undefined => {}
                other => {
                    if let Ok(ir) = send_ir_from_value(rt, other) {
                        props.push(("thrown".to_string(), ir));
                    }
                }
            }
        } else if let Value::Object(object) = thrown {
            let prepare = match rt.global_get("Error") {
                Value::Object(error_ctor) => {
                    Some((error_ctor, rt.object_get(error_ctor, "prepareStackTrace")))
                }
                _ => None,
            };

            let prepare = prepare.filter(|(_, prepare)| {
                !matches!(prepare, Value::Object(id)
                    if matches!(rt.object_get(*id, "__cruft_default_prepare_stack"), Value::Boolean(true)))
            });
            let stack = match prepare {
                Some((error_ctor, prepare)) if rt.is_callable(&prepare) => {
                    let frames = rt.alloc_object(Object::new_array());
                    match rt.call_function(
                        prepare,
                        Value::Object(error_ctor),
                        vec![Value::Object(*object), Value::Object(frames)],
                    ) {
                        Ok(Value::String(stack)) => Some(stack.as_str().to_string()),
                        _ => None,
                    }
                }
                _ => worker_host_error_stack(rt, *object),
            };
            match stack {
                Some(stack) => props.push(("stack".to_string(), owned(stack))),
                None => props.push(("stackUndefined".to_string(), SendIr::Boolean(true))),
            }
            if let Value::String(code) = rt.object_get(*object, "code") {
                props.push(("code".to_string(), owned(code.as_str().to_string())));
            }
        }
    }
    SendIr::Composite {
        ref_id: 0,
        is_array: false,
        proto_null: false,
        props,
    }
}

fn worker_value_is_error(rt: &mut Runtime, object: ObjectRef) -> bool {
    let Value::Object(error_ctor) = rt.global_get("Error") else {
        return false;
    };
    let Value::Object(prototype) = rt.object_get(error_ctor, "prototype") else {
        return false;
    };
    let is_prototype_of = rt.object_get(prototype, "isPrototypeOf");
    matches!(
        rt.call_function(
            is_prototype_of,
            Value::Object(prototype),
            vec![Value::Object(object)]
        ),
        Ok(Value::Boolean(true))
    )
}

fn worker_runtime_error_fields(rt: &Runtime, error: &RuntimeError) -> (String, String) {
    let typed_name = match error {
        RuntimeError::SyntaxError(_) | RuntimeError::CompileError(_) => Some("SyntaxError"),
        RuntimeError::TypeError(_) => Some("TypeError"),
        RuntimeError::ReferenceError(_) => Some("ReferenceError"),
        RuntimeError::RangeError(_) => Some("RangeError"),
        _ => None,
    };
    let (name, message) = match error {
        RuntimeError::Thrown(Value::Object(id)) => {
            let name = match rt.object_get(*id, "name") {
                Value::String(name) => name.as_str().to_string(),
                _ => "Error".to_string(),
            };
            let message = match rt.object_get(*id, "message") {
                Value::String(message) => message.as_str().to_string(),
                _ => format!("{error:?}"),
            };
            (name, message)
        }
        RuntimeError::Thrown(Value::String(message)) => {
            ("Error".to_string(), message.as_str().to_string())
        }
        RuntimeError::RangeError(message) => ("RangeError".to_string(), message.clone()),
        RuntimeError::TypeError(message) => ("TypeError".to_string(), message.clone()),
        RuntimeError::ReferenceError(message) => ("ReferenceError".to_string(), message.clone()),
        RuntimeError::SyntaxError(message) | RuntimeError::CompileError(message) => {
            ("SyntaxError".to_string(), message.clone())
        }
        _ => (
            typed_name.unwrap_or("Error").to_string(),
            format!("{error:?}"),
        ),
    };

    let message = rusty_js_runtime::intrinsics::node_style_public_message(&message);
    (name, message)
}

fn worker_exit_requested(rt: &Runtime) -> bool {
    matches!(
        rt.engine_helpers.get("__cruft_host_process"),
        Some(Value::Object(process))
            if matches!(
                rt.object_get(*process, "__cruft_worker_exit_requested"),
                Value::Boolean(true)
            )
    )
}

fn is_worker_heap_limit_error(error: &RuntimeError) -> bool {
    matches!(error,
        RuntimeError::RangeError(message)
            if message == "out of memory: exhausted the JavaScript object heap (ObjectId slot space)")
}

fn run_inprocess_worker_thread(
    worker_agent_id: AgentId,
    filename: String,
    worker_data: SendIr,
    worker_env: WorkerEnvironment,
    worker_argv: Vec<String>,
    worker_exec_argv: Vec<String>,
    worker_name: String,
    use_stdin: bool,
    use_stdout: bool,
    track_unmanaged_fds: bool,
    resource_limits: WorkerResourceLimits,
    from_main: Receiver<InProcessWorkerInbound>,
    to_main: Sender<InProcessWorkerOutbound>,
    alive: Arc<AtomicBool>,
    elu: Arc<WorkerEventLoopUtilization>,
    exit_code: Arc<AtomicI32>,
    parent_wake: Arc<(Mutex<u64>, Condvar)>,
) {
    let mut rt = Runtime::new_with_agent_id(worker_agent_id);

    rusty_js_runtime::agent_scheduler::AgentScheduler::global().register(rt.agent_handle());
    rt.install_intrinsics();

    resource_limits.install_heap_budget(&mut rt);

    let exec_path = std::env::current_exe()
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_else(|_| "cruft".to_string());

    let script_arg = if worker_is_eval_path(&filename) {
        "[worker eval]".to_string()
    } else {
        filename.clone()
    };
    let mut argv = vec![exec_path, script_arg];
    argv.extend(worker_argv);
    crate::install_cruft_host(&mut rt, argv);

    let worker_node_addons_active =
        worker_exec_argv
            .iter()
            .fold(true, |active, flag| match flag.as_str() {
                "--addons" => true,
                "--no-addons" => false,
                _ => active,
            });
    rt.engine_helpers.insert(
        "__cruft_node_addons_active".into(),
        Value::Boolean(worker_node_addons_active),
    );

    let mut worker_preloads: Vec<String> = Vec::new();
    let mut worker_vfs_load: Option<String> = None;
    let mut worker_input_type: Option<bool> = None;
    let mut worker_detect_module = true;
    {
        let mut index = 0;
        while index < worker_exec_argv.len() {
            let flag = worker_exec_argv[index].as_str();
            match flag {
                "--expose-internals" | "--expose_internals" => {
                    rt.engine_helpers
                        .insert("__cruft_expose_internals".into(), Value::Boolean(true));
                }
                "--trace-warnings" => {
                    rt.engine_helpers
                        .insert("__cruft_trace_warnings".into(), Value::Boolean(true));
                }
                "--no-trace-warnings" => {
                    rt.engine_helpers
                        .insert("__cruft_trace_warnings".into(), Value::Boolean(false));
                }
                "--input-type=module" => worker_input_type = Some(true),
                "--input-type=commonjs" => worker_input_type = Some(false),
                "--experimental-detect-module" => worker_detect_module = true,
                "--no-experimental-detect-module" => worker_detect_module = false,
                "--require" | "-r" => {
                    if let Some(path) = worker_exec_argv.get(index + 1) {
                        worker_preloads.push(path.clone());
                    }
                    index += 1;
                }
                _ => {
                    if let Some(path) = flag.strip_prefix("--require=") {
                        worker_preloads.push(path.to_string());
                    } else if let Some(source) = flag.strip_prefix("--vfs-load=") {
                        worker_vfs_load = Some(source.to_string());
                    } else if let Some(selector) = flag.strip_prefix("--disable-warning=") {
                        let mut selectors = match rt.engine_helpers.get("__cruft_disabled_warnings")
                        {
                            Some(Value::String(existing)) => existing.as_str().to_string(),
                            _ => String::new(),
                        };
                        if !selectors.is_empty() {
                            selectors.push('\u{1f}');
                        }
                        selectors.push_str(selector);
                        rt.engine_helpers.insert(
                            "__cruft_disabled_warnings".into(),
                            Value::String(Rc::new(JsString::from(selectors))),
                        );
                    }
                }
            }
            index += 1;
        }
    }

    let mut worker_deprecation_policy = crate::process::DeprecationPolicy::default();
    {
        if let Value::Object(process) = crate::process::canonical_process(&rt) {
            worker_deprecation_policy.absorb(worker_exec_argv.iter().map(String::as_str));
            let exec_argv = rt.alloc_object(Object::new_array());
            let count = worker_exec_argv.len();
            for (index, flag) in worker_exec_argv.into_iter().enumerate() {
                rt.object_set(
                    exec_argv,
                    index.to_string(),
                    Value::String(Rc::new(JsString::from(flag))),
                );
            }

            rt.object_set(exec_argv, "length".into(), Value::Number(count as f64));
            rt.object_set(process, "execArgv".into(), Value::Object(exec_argv));
        }
    }
    rt.node_fs_fd_set_unmanaged_tracking(track_unmanaged_fds);
    if let Value::Object(process) = crate::process::canonical_process(&rt) {
        rt.set_engine_sentinel(process, "__cruft_inprocess_worker", Value::Boolean(true));
        let env = match worker_env {
            WorkerEnvironment::Snapshot(env) => {
                value_from_send_ir(&mut rt, &env).unwrap_or(Value::Undefined)
            }
            WorkerEnvironment::Shared(shared) => shared_process_env_proxy(&mut rt, shared),
        };

        rt.set_engine_sentinel(process, "__cruft_worker_env_snapshot", env);
        let _ = rt.run_script(
            "process.env = process.__cruft_worker_env_snapshot;",
            "cruft:worker-environment",
        );

        if let Value::Object(env) = rt.object_get(process, "env") {
            if let Value::String(node_options) = rt.object_get(env, "NODE_OPTIONS") {
                let tokens: Vec<String> = node_options
                    .as_str()
                    .split_whitespace()
                    .map(|token| {
                        crate::canonical_long_option_spelling(token)
                            .unwrap_or_else(|| token.to_string())
                    })
                    .collect();
                worker_deprecation_policy.absorb(tokens.iter().map(String::as_str));
            }
        }
        crate::process::apply_deprecation_policy(&mut rt, process, worker_deprecation_policy);
    }

    let _ = rt.run_script(
        r#"
        (() => {
          const unsupported = (name, property = false) => {
            const message = property
              ? `process.${name} is not supported in workers`
              : `process.${name}() is not supported in workers`;
            const fail = () => {
              const error = new Error(message);
              error.code = 'ERR_WORKER_UNSUPPORTED_OPERATION';
              throw error;
            };
            if (property) Object.defineProperty(process, name, { configurable: true, get: fail });
            else { fail.disabled = true; process[name] = fail; }
          };
          unsupported('umask');
          for (const name of ['abort', 'chdir', 'send', 'disconnect', 'setuid',
                              'seteuid', 'setgid', 'setegid', 'setgroups', 'initgroups']) {
            unsupported(name);
          }
          unsupported('channel', true);
          unsupported('connected', true);
          for (const name of ['_startProfilerIdleNotifier', '_stopProfilerIdleNotifier',
                              '_debugProcess', '_debugPause', '_debugEnd']) {
            delete process[name];
          }
        })();
        "#,
        "cruft:worker-process-policy",
    );

    let port = new_object(&mut rt);

    rt.retain_host_roots("cruft-worker-parent-port", vec![Value::Object(port)]);
    install_emitter_methods_own(&mut rt, port);
    let tx_for_post = to_main.clone();
    let wake_for_post = parent_wake.clone();
    register_method(&mut rt, port, "postMessage", move |rt, args| {
        let msg = args.first().cloned().unwrap_or(Value::Undefined);

        let transfer = args.get(1).cloned();
        let only_buffers = match &transfer {
            Some(Value::Object(list)) => {
                let len = rt.array_length(*list);
                len > 0
                    && (0..len).all(|i| match rt.object_get(*list, &i.to_string()) {
                        Value::Object(id) => rt.array_buffers.contains_key(&id),
                        _ => false,
                    })
            }
            _ => false,
        };
        let msg = if only_buffers {
            post_message_clone_with_optional_transfer(rt, &msg, transfer)?
        } else {
            msg
        };
        let lowered = lower_worker_wasm_modules(rt, &msg);
        let ir = send_ir_from_value(rt, &lowered)?;
        let frame = if matches!(
            rt.object_get(port, "__cruft_worker_env_message_port"),
            Value::Boolean(true)
        ) {
            InProcessWorkerOutbound::InternalMessage(ir)
        } else {
            InProcessWorkerOutbound::Message(ir)
        };
        let ok = tx_for_post.send(frame).is_ok();
        if ok {
            notify_agent_wake(&wake_for_post);
        }
        Ok(Value::Boolean(ok))
    });
    for noop in ["ref", "unref", "start"] {
        register_method(&mut rt, port, noop, |rt, _a| Ok(rt.current_this()));
    }

    let alive_for_close = alive.clone();
    register_method(&mut rt, port, "close", move |rt, _a| {
        alive_for_close.store(false, Ordering::SeqCst);
        Ok(rt.current_this())
    });
    let worker_data_value = match value_from_send_ir(&mut rt, &worker_data) {
        Ok(v) => v,
        Err(_) => Value::Undefined,
    };
    let worker_data_value = restore_transferred_worker_ports(
        &mut rt,
        worker_data_value,
        to_main.clone(),
        parent_wake.clone(),
    );

    rt.engine_helpers.remove("__host_worker_namespace");
    crate::node_stubs::install_worker_threads(&mut rt);
    if let Value::Object(wt) = crate::node_stubs::worker_namespace(&rt) {
        rt.object_set(wt, "parentPort".into(), Value::Object(port));
        rt.object_set(wt, "isMainThread".into(), Value::Boolean(false));
        rt.object_set(
            wt,
            "threadId".into(),
            Value::Number(worker_agent_id.raw() as f64),
        );
        rt.object_set(
            wt,
            "threadName".into(),
            Value::String(Rc::new(JsString::from(worker_name))),
        );
        rt.object_set(wt, "workerData".into(), worker_data_value);
        if !resource_limits.is_empty() {
            resource_limits.install_projection(&mut rt, wt);
        }
    }

    let _ = rt.resolve_builtin_namespace("node:worker_threads");

    let worker_stdin = use_stdin.then(|| {
        crate::stdin::disable_for_runtime(&rt);
        let stdin = new_object(&mut rt);
        install_emitter(&mut rt, stdin);
        rt.object_set(stdin, "readable".into(), Value::Boolean(true));
        rt.object_set(stdin, "readableEnded".into(), Value::Boolean(false));
        install_worker_stdio_pipe(&mut rt, stdin);
        if let Value::Object(process) = rt.global_get("process") {
            rt.object_set(process, "stdin".into(), Value::Object(stdin));
        }
        stdin
    });

    let _ = use_stdout;
    let worker_stdout = Some(install_worker_side_stdio(
        &mut rt,
        &to_main,
        &parent_wake,
        false,
    ));
    let worker_stderr = Some(install_worker_side_stdio(
        &mut rt,
        &to_main,
        &parent_wake,
        true,
    ));

    let worker_stdio_roots = [worker_stdin, worker_stdout, worker_stderr]
        .iter()
        .flatten()
        .copied()
        .map(Value::Object)
        .collect::<Vec<_>>();
    if !worker_stdio_roots.is_empty() {
        rt.retain_host_roots(
            format!("__cruft_inprocess_worker_stdio_{}", worker_agent_id.raw()),
            worker_stdio_roots,
        );
    }

    let prior_poll = rt.host_hooks.poll_io.take();
    let rx = Arc::new(Mutex::new(from_main));
    let alive_for_poll = alive.clone();

    let stdin_open = Arc::new(AtomicBool::new(use_stdin));
    let stdin_open_for_poll = stdin_open.clone();
    let parent_port_refed = Arc::new(AtomicBool::new(true));
    let parent_port_refed_for_poll = parent_port_refed.clone();
    let outbound_for_poll = to_main.clone();
    let wake_for_poll = parent_wake.clone();
    rt.install_host_hook(HostHook::PollIo(Box::new(move |rt| {
        if let Some(poll) = prior_poll.as_ref() {
            if poll(rt)? {
                return Ok(true);
            }
        }
        let mut fired = false;
        loop {
            let next = rx.lock().expect("worker inbox").try_recv();
            match next {
                Ok(frame) => {
                    match frame {
                        InProcessWorkerInbound::Message(ir) => {
                            let msg = value_from_send_ir(rt, &ir)?;
                            let msg = restore_worker_wasm_modules(rt, msg)?;
                            let msg = restore_transferred_worker_ports(
                                rt,
                                msg,
                                outbound_for_poll.clone(),
                                wake_for_poll.clone(),
                            );
                            crate::net::net_emit_result(rt, port, "message", vec![msg])?;
                        }
                        InProcessWorkerInbound::StdinData(ir) => {
                            if let Some(stdin) = worker_stdin {
                                let chunk = value_from_send_ir(rt, &ir)?;
                                net_emit(rt, stdin, "data", vec![chunk]);
                            }
                        }
                        InProcessWorkerInbound::StdinEnd => {
                            if let Some(stdin) = worker_stdin {
                                rt.object_set(stdin, "readableEnded".into(), Value::Boolean(true));
                                net_emit(rt, stdin, "end", Vec::new());
                            }
                            stdin_open_for_poll.store(false, Ordering::SeqCst);
                        }
                    }
                    parent_port_refed_for_poll.store(
                        crate::net::net_has_listener(rt, port, "message"),
                        Ordering::SeqCst,
                    );
                    fired = true;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    alive_for_poll.store(false, Ordering::SeqCst);
                    break;
                }
            }
        }
        if fired {
            return Ok(true);
        }

        Ok(false)
    })));

    let mut preload_error: Option<RuntimeError> = None;
    if let Some(source) = &worker_vfs_load {
        let script = format!(
            "require('node:vfs').__cruftMountVfsLoad({});",
            serde_json_string(source)
        );
        if let Err(error) = rt.run_script(&script, "cruft:worker-vfs-load") {
            preload_error = Some(error);
        }
    }

    for preload in &worker_preloads {
        if preload_error.is_some() {
            break;
        }
        let script = format!(
            "require('module').createRequire(process.cwd() + '/')({});",
            serde_json_string(preload)
        );
        if let Err(error) = rt.run_script(&script, "cruft:worker-preload") {
            preload_error = Some(error);
        }
    }
    let path = std::fs::canonicalize(&filename)
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or(filename);
    match rusty_js_runtime::vfs_view::read_to_string(&path) {
        Ok(src) => {
            let url = format!("file://{}", path);

            let detected = worker_detect_module
                && matches!(
                    rusty_js_runtime::detect_module_kind(&url),
                    rusty_js_runtime::ModuleKind::ESM
                );
            let goal_is_module = std::env::var_os("CRUFT_FORCE_SCRIPT").is_none()
                && (path.ends_with(".mjs")
                    || path.ends_with(".mts")
                    || std::env::var_os("CRUFT_FORCE_MODULE").is_some()
                    || match worker_input_type {
                        Some(module) if worker_is_eval_path(&path) => module,
                        _ => detected,
                    });

            let eval_worker = !goal_is_module && worker_is_eval_path(&path);
            if eval_worker {
                let _ = rt.run_script(
                    r#"(() => {
  const Module = require('module');
  const path = require('path');
  const filename = path.join(process.cwd(), '[worker eval]');
  const module = new Module(filename);
  module.filename = filename;
  module.paths = Module._nodeModulePaths ? Module._nodeModulePaths(process.cwd()) : [];
  const req = Module.createRequire(filename);
  module.require = req;
  Object.assign(globalThis, {
    module, exports: module.exports, require: req,
    __filename: '[worker eval]', __dirname: '.',
  });
})();"#,
                    "cruft:worker-eval-bindings",
                );
            }
            let source = if goal_is_module || eval_worker {
                src
            } else {
                wrap_inprocess_worker_cjs_entry(&src, &path)
            };
            let run_result = if let Some(error) = preload_error.take() {
                Err(error)
            } else if goal_is_module {
                rt.set_pending_parse_goal(Some(true));
                rt.evaluate_module(&source, &url).map(|_| ())
            } else if eval_worker {

                rt.run_script(&source, "[worker eval]").map(|_| ())
            } else {
                rt.run_script(&source, &url).map(|_| ())
            };

            let mut run_result = run_result;
            let mut fatal: Option<(i32, bool, RuntimeError)> = None;
            if let Err(error) = std::mem::replace(&mut run_result, Ok(())) {
                if worker_exit_requested(&rt) {
                    run_result = Err(error);
                } else {
                    match worker_uncaught_disposition(&mut rt, error) {
                        WorkerUncaught::Handled => {}
                        WorkerUncaught::Fatal {
                            code,
                            report,
                            error,
                        } => fatal = Some((code, report, error)),
                    }
                }
            }
            if worker_exit_requested(&rt) {
                exit_code.store(
                    crate::process::current_exit_code(&mut rt).unwrap_or(0),
                    Ordering::SeqCst,
                );
                alive.store(false, Ordering::SeqCst);
                rusty_js_runtime::web_locks::release_agent(worker_agent_id.raw());
                rusty_js_runtime::agent_scheduler::AgentScheduler::global()
                    .deregister(worker_agent_id);
                notify_agent_wake(&parent_wake);
                return;
            }
            if let Some((code, report, error)) = fatal {
                set_worker_exit_code(&mut rt, code);
                let _ = crate::process::run_process_finalizers(&mut rt, "exit");
                crate::process::emit_process_event(
                    &mut rt,
                    "exit",
                    vec![Value::Number(code as f64)],
                );
                let final_code = crate::process::current_exit_code(&mut rt).unwrap_or(code);
                exit_code.store(final_code, Ordering::SeqCst);
                if report {
                    let envelope = worker_error_envelope(&mut rt, &error);
                    let _ = to_main.send(InProcessWorkerOutbound::Message(envelope));
                }

                alive.store(false, Ordering::SeqCst);
                rusty_js_runtime::web_locks::release_agent(worker_agent_id.raw());
                rusty_js_runtime::agent_scheduler::AgentScheduler::global()
                    .deregister(worker_agent_id);
                notify_agent_wake(&parent_wake);
                return;
            }

            parent_port_refed.store(
                crate::net::net_has_listener(&mut rt, port, "message"),
                Ordering::SeqCst,
            );

            {
                use rusty_js_runtime::agent_reactor::{
                    agent_control_source, host_completion_inbox_source, host_poll_io_source,
                    js_job_queue_source, AgentReactor,
                };
                let mut reactor = AgentReactor::new();
                reactor.register(js_job_queue_source());
                reactor.register(host_poll_io_source());
                reactor.register(host_completion_inbox_source());
                reactor.register(agent_control_source());

                crate::node_stubs::node_timing_record_loop_turn(&mut rt);
                let alive_for_loop = alive.clone();
                loop {
                    let reactor_turn_t0 = Instant::now();
                    let progressed = match reactor.turn(&mut rt, Duration::from_millis(10)) {
                        Ok(p) => {
                            let elapsed_ns =
                                reactor_turn_t0.elapsed().as_nanos().min(u64::MAX as u128) as u64;
                            if !p {
                                elu.idle_ns.fetch_add(elapsed_ns, Ordering::Relaxed);
                            }
                            if inprocess_worker_reactor_turn_counters_enabled() {
                                record_inprocess_worker_reactor_turn(p, elapsed_ns);
                            }
                            p
                        }
                        Err(error) => {

                            let mut handled = false;
                            if !worker_exit_requested(&rt) {
                                let heap_limit = is_worker_heap_limit_error(&error);
                                match worker_uncaught_disposition(&mut rt, error) {
                                    WorkerUncaught::Handled => {
                                        handled = !worker_exit_requested(&rt);

                                        parent_port_refed.store(
                                            crate::net::net_has_listener(&mut rt, port, "message"),
                                            Ordering::SeqCst,
                                        );
                                    }
                                    WorkerUncaught::Fatal {
                                        code,
                                        report,
                                        error,
                                    } => {
                                        set_worker_exit_code(
                                            &mut rt,
                                            if heap_limit { 1 } else { code },
                                        );
                                        exit_code.store(code, Ordering::SeqCst);
                                        if report {
                                            let envelope = worker_error_envelope(&mut rt, &error);
                                            if to_main
                                                .send(InProcessWorkerOutbound::Message(envelope))
                                                .is_ok()
                                            {
                                                notify_agent_wake(&parent_wake);
                                            }
                                        }
                                        alive_for_loop.store(false, Ordering::SeqCst);
                                        break;
                                    }
                                }
                            }
                            if handled {

                                true
                            } else {
                                exit_code.store(
                                    crate::process::current_exit_code(&mut rt).unwrap_or(0),
                                    Ordering::SeqCst,
                                );
                                alive_for_loop.store(false, Ordering::SeqCst);
                                break;
                            }
                        }
                    };
                    if rt.agent_terminate_requested() {
                        break;
                    }

                    if worker_exit_requested(&rt) {
                        exit_code.store(
                            crate::process::current_exit_code(&mut rt).unwrap_or(0),
                            Ordering::SeqCst,
                        );
                        alive_for_loop.store(false, Ordering::SeqCst);
                        break;
                    }
                    if !progressed
                        && !parent_port_refed.load(Ordering::SeqCst)

                        && !has_open_inprocess_workers(&rt)
                    {
                        alive_for_loop.store(false, Ordering::SeqCst);
                        break;
                    }

                    if !alive_for_loop.load(Ordering::SeqCst) {
                        break;
                    }
                }
            }
        }
        Err(e) => {

            set_worker_exit_code(&mut rt, 1);
            exit_code.store(1, Ordering::SeqCst);
            if to_main
                .send(InProcessWorkerOutbound::Message(SendIr::Composite {
                    ref_id: 0,
                    is_array: false,
                    proto_null: false,
                    props: vec![
                        (
                            "status".to_string(),
                            SendIr::Str(rusty_js_runtime::send_ir::SendStr::Owned(
                                "throw".to_string(),
                            )),
                        ),
                        (
                            "value".to_string(),
                            SendIr::Str(rusty_js_runtime::send_ir::SendStr::Owned(format!(
                                "{}",
                                if e.kind() == std::io::ErrorKind::NotFound {

                                    format!("Cannot find module '{path}'")
                                } else {
                                    format!("worker read: {e}")
                                }
                            ))),
                        ),
                    ],
                }))
                .is_ok()
            {
                notify_agent_wake(&parent_wake);
            }
        }
    }

    let fatal_already = exit_code.load(Ordering::SeqCst) != 0;
    if !worker_exit_requested(&rt) && !rt.agent_terminate_requested() && !fatal_already {
        let exit_value = crate::process::current_exit_code(&mut rt).unwrap_or(0);
        if let Value::Object(process) = crate::process::canonical_process(&rt) {
            match crate::process::emit_process_event_checked_for(
                &mut rt,
                process,
                "beforeExit",
                vec![Value::Number(exit_value as f64)],
            ) {
                Err(error) if !worker_exit_requested(&rt) => {
                    if let WorkerUncaught::Fatal {
                        code,
                        report,
                        error,
                    } = worker_uncaught_disposition(&mut rt, error)
                    {
                        set_worker_exit_code(&mut rt, code);
                        exit_code.store(code, Ordering::SeqCst);
                        if report {
                            let envelope = worker_error_envelope(&mut rt, &error);
                            let _ = to_main.send(InProcessWorkerOutbound::Message(envelope));
                        }
                    }
                }
                _ => {}
            }
        }
    }

    terminate_owned_inprocess_workers(&rt);
    let final_exit_code = crate::process::current_exit_code(&mut rt)
        .unwrap_or_else(|| exit_code.load(Ordering::SeqCst));
    exit_code.store(final_exit_code, Ordering::SeqCst);
    let _ = crate::process::run_process_finalizers(&mut rt, "exit");
    crate::process::emit_process_event(
        &mut rt,
        "exit",
        vec![Value::Number(final_exit_code as f64)],
    );

    let final_exit_code = crate::process::current_exit_code(&mut rt).unwrap_or(final_exit_code);
    exit_code.store(final_exit_code, Ordering::SeqCst);
    rt.node_fs_fd_close_tracked_owned();
    alive.store(false, Ordering::SeqCst);
    rusty_js_runtime::web_locks::release_agent(worker_agent_id.raw());

    rusty_js_runtime::agent_scheduler::AgentScheduler::global().deregister(worker_agent_id);
    notify_agent_wake(&parent_wake);
}

pub fn fork_child(
    rt: &mut Runtime,
    module: &str,
    args: &[String],
    cwd: Option<&str>,
    env: &[(String, String)],
    exec_argv: &[String],
    silent: bool,
    stdio_plan: Option<ForkStdioPlan>,
    advanced_serialization: bool,
    timeout_ms: Option<u64>,
    kill_signal: Option<&str>,
) -> Result<ObjectRef, RuntimeError> {
    let listener = TcpListener::bind("127.0.0.1:0")
        .map_err(|e| RuntimeError::TypeError(format!("fork: bind: {e}")))?;
    let addr = listener
        .local_addr()
        .map_err(|e| RuntimeError::TypeError(format!("fork: addr: {e}")))?
        .to_string();
    #[cfg(unix)]
    let (ancillary_listener, ancillary_path) = {
        let path = std::env::temp_dir().join(format!(
            "cruft-fork-ipc-{}-{}.sock",
            std::process::id(),
            NEXT_TRANSFERRED_PORT_ID.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path)
            .map_err(|error| RuntimeError::TypeError(format!("fork: ancillary bind: {error}")))?;
        (listener, path)
    };
    let exe =
        std::env::current_exe().map_err(|e| RuntimeError::TypeError(format!("fork: exe: {e}")))?;
    let mut cmd = Command::new(exe);

    for arg in exec_argv {
        cmd.arg(arg);
    }

    if matches!(module, "-e" | "--eval") {
        cmd.arg(module);
    } else {
        cmd.arg("run").arg(module);
    }
    for a in args {
        cmd.arg(a);
    }
    if let Some(d) = cwd {
        cmd.current_dir(d);
    }
    for (key, value) in env {
        cmd.env(key, value);
    }
    #[cfg(unix)]
    let is_cluster_worker = env
        .iter()
        .any(|(key, value)| key == "CRUFT_CLUSTER_WORKER" && value == "1");
    cmd.env("CRUFT_CHANNEL_ADDR", &addr);
    cmd.env("CRUFT_NODE_FORK", "1");
    if std::env::var_os("CRUFT_IPC_TRANSFER_TRACE").is_some() {
        cmd.env("CRUFT_IPC_TRANSFER_TRACE", "1");
    }
    if std::env::var_os("CRUFT_DGRAM_SEND_TRACE").is_some() {
        cmd.env("CRUFT_DGRAM_SEND_TRACE", "1");
    }
    if advanced_serialization {
        cmd.env("CRUFT_CHANNEL_SERIALIZATION", "advanced");
    }
    #[cfg(unix)]
    cmd.env("CRUFT_CHANNEL_ANCILLARY_ADDR", ancillary_path.as_os_str());
    let custom_stdio = stdio_plan.is_some();
    if let Some(plan) = stdio_plan.as_ref() {
        cmd.stdin(if plan.stdin_inherit {
            Stdio::inherit()
        } else {
            Stdio::piped()
        })
        .stdout(if plan.stdout_ignore {
            Stdio::null()
        } else if plan.stdout_inherit {
            Stdio::inherit()
        } else {
            Stdio::piped()
        })
        .stderr(if plan.stderr_pipe {
            Stdio::piped()
        } else if plan.stderr_inherit {
            Stdio::inherit()
        } else {
            Stdio::inherit()
        });
    } else if silent {
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
    } else {
        cmd.stdin(Stdio::inherit())
            .stdout(Stdio::inherit())
            .stderr(Stdio::inherit());
    }
    #[cfg(unix)]
    let mut extra_stdio_fds: Vec<(u32, RawFd, RawFd)> = Vec::new();
    #[cfg(unix)]
    let mut extra_listener_fds: Vec<(u32, RawFd)> = Vec::new();
    #[cfg(unix)]
    if let Some(plan) = stdio_plan.as_ref() {
        for index in &plan.extra_input_pipes {
            let fds = create_cloexec_socket_pair()
                .map_err(|error| RuntimeError::TypeError(format!("fork: socket pair: {error}")))?;
            extra_stdio_fds.push((*index, fds[0], fds[1]));
        }
        for (index, handle) in &plan.extra_listener_handles {
            let fd =
                crate::net::duplicate_server_for_ipc_transfer(rt, *handle).map_err(|error| {
                    RuntimeError::TypeError(format!("fork: listener stdio: {error}"))
                })?;
            extra_listener_fds.push((*index, fd));
        }
    }
    #[cfg(unix)]
    {
        let child_fds: Vec<(u32, RawFd)> = extra_stdio_fds
            .iter()
            .map(|(index, child_fd, _)| (*index, *child_fd))
            .chain(extra_listener_fds.iter().copied())
            .collect();
        unsafe {
            cmd.pre_exec(move || {

                #[cfg(any(target_os = "linux", target_os = "android"))]
                if is_cluster_worker {
                    let parent_before = libc::getppid();
                    if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM) != 0 {
                        return Err(std::io::Error::last_os_error());
                    }
                    if libc::getppid() != parent_before || libc::getppid() == 1 {
                        libc::raise(libc::SIGTERM);
                    }
                }
                for (index, read_fd) in &child_fds {
                    if libc::dup2(*read_fd, *index as i32) < 0 {
                        return Err(std::io::Error::last_os_error());
                    }
                    let flags = libc::fcntl(*index as i32, libc::F_GETFD);
                    if flags < 0
                        || libc::fcntl(*index as i32, libc::F_SETFD, flags & !libc::FD_CLOEXEC) < 0
                    {
                        return Err(std::io::Error::last_os_error());
                    }
                }
                for (index, read_fd) in &child_fds {
                    if *read_fd != *index as i32 {
                        libc::close(*read_fd);
                    }
                }
                Ok(())
            });
        }
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| RuntimeError::TypeError(format!("fork: spawn: {e}")))?;
    #[cfg(unix)]
    for (_, fd) in extra_listener_fds {
        unsafe { libc::close(fd) };
    }
    #[cfg(unix)]
    let extra_sockets: Vec<(u32, ObjectRef)> = extra_stdio_fds
        .into_iter()
        .map(|(index, child_fd, parent_fd)| {
            unsafe { libc::close(child_fd) };
            let socket =
                crate::net::adopt_unix_socket_for_fork_stdio(rt, parent_fd, rt.current_realm)
                    .map_err(|error| {
                        RuntimeError::TypeError(format!("fork: custom stdio adoption: {error}"))
                    })?;
            Ok((index, socket))
        })
        .collect::<Result<_, RuntimeError>>()?;
    #[cfg(not(unix))]
    let extra_sockets: Vec<(u32, ObjectRef)> = Vec::new();
    let pid = child.id();
    let shared = if silent
        || stdio_plan
            .as_ref()
            .is_some_and(|plan| !plan.stdout_ignore || plan.stderr_pipe)
    {
        Some(Arc::new(Mutex::new(IpcChildShared::default())))
    } else {
        None
    };
    let mut readers = Vec::new();
    if let Some(shared) = shared.as_ref() {
        let wake = rt.agent_wake_handle();
        if let Some(out) = child.stdout.take() {
            readers.push(drain_child_pipe(out, shared.clone(), true, wake.clone()));
        }
        if let Some(err) = child.stderr.take() {
            readers.push(drain_child_pipe(err, shared.clone(), false, wake));
        }
    }
    let child_stdin = if silent { child.stdin.take() } else { None };

    let child_obj = new_object(rt);
    install_emitter(rt, child_obj);
    rt.object_set(child_obj, "pid".into(), Value::Number(pid as f64));
    let (child_stdin, stdin_obj, stdout_obj, stderr_obj) = if silent || custom_stdio {
        let (stdin, stdin_obj, stdout_obj, stderr_obj) =
            install_silent_fork_stdio(rt, child_obj, child_stdin);
        (stdin, Some(stdin_obj), Some(stdout_obj), Some(stderr_obj))
    } else {
        (None, None, None, None)
    };
    if let Some(plan) = stdio_plan.as_ref() {
        if plan.stdout_ignore {
            rt.object_set(child_obj, "stdout".into(), Value::Null);
        }
        let stdio_arr = rt.alloc_object(Object::new_array());
        rt.object_set(stdio_arr, "0".into(), Value::Null);
        rt.object_set(stdio_arr, "1".into(), Value::Null);
        if let Some(stderr) = stderr_obj {
            rt.object_set(stdio_arr, "2".into(), Value::Object(stderr));
        }
        rt.object_set(stdio_arr, "3".into(), Value::Null);
        for (index, socket) in &extra_sockets {
            rt.object_set(stdio_arr, index.to_string(), Value::Object(*socket));
        }
        let length = extra_sockets
            .iter()
            .map(|(index, _)| *index as usize + 1)
            .max()
            .unwrap_or(4);
        rt.object_set(stdio_arr, "length".into(), Value::Number(length as f64));
        rt.object_set(child_obj, "stdio".into(), Value::Object(stdio_arr));
    }
    let chan_id = attach_pending(
        rt,
        listener,
        child_obj,
        child,
        shared,
        readers,
        child_stdin,
        stdin_obj,
        stdout_obj,
        stderr_obj,
        if advanced_serialization {
            IpcSerialization::Advanced
        } else {
            IpcSerialization::Json
        },
        timeout_ms,
        kill_signal,
    );
    #[cfg(unix)]
    accept_ancillary_control(rt, chan_id, ancillary_listener, ancillary_path);
    install_endpoint(rt, child_obj, chan_id);
    for obj in [stdin_obj, stdout_obj, stderr_obj].into_iter().flatten() {
        rt.set_engine_sentinel(obj, "__ipc_chan", Value::Number(chan_id as f64));
    }
    register_method(rt, child_obj, "kill", |rt, _a| {
        let this = match rt.current_this() {
            Value::Object(t) => t,
            _ => return Ok(Value::Boolean(false)),
        };
        if let Some(chan) = chan_of(rt, this) {
            CHANNELS.with(|v| {
                if let Some(Some(ch)) = v.borrow_mut().get_mut(chan) {
                    if let Some(c) = ch.child.as_mut() {
                        let _ = c.kill();
                    }
                }
            });
        }
        Ok(Value::Boolean(true))
    });
    Ok(child_obj)
}

pub fn kill_fork_child(rt: &mut Runtime, child_obj: ObjectRef, _signal: &str) -> bool {
    let Some(chan) = chan_of(rt, child_obj) else {
        return false;
    };
    CHANNELS.with(|v| {
        if let Some(Some(ch)) = v.borrow_mut().get_mut(chan) {
            if let Some(child) = ch.child.as_mut() {
                let _ = child.kill();
                return true;
            }
        }
        false
    })
}

pub fn mark_cluster_child(rt: &Runtime, child_obj: ObjectRef) {
    let Some(chan) = chan_of(rt, child_obj) else {
        return;
    };
    CHANNELS.with(|channels| {
        if let Some(Some(channel)) = channels.borrow_mut().get_mut(chan) {
            if channel.agent_id == rt.agent_id() {
                channel.terminate_on_parent_exit = true;
            }
        }
    });
}

pub fn terminate_cluster_children(rt: &Runtime) {
    let agent_id = rt.agent_id();
    CHANNELS.with(|channels| {
        for channel in channels.borrow_mut().iter_mut().flatten() {
            if channel.agent_id != agent_id || !channel.terminate_on_parent_exit {
                continue;
            }
            let Some(child) = channel.child.as_mut() else {
                continue;
            };
            #[cfg(unix)]
            {
                if unsafe { libc::kill(child.id() as libc::pid_t, libc::SIGTERM) } != 0 {
                    let _ = child.kill();
                }
            }
            #[cfg(not(unix))]
            let _ = child.kill();
        }
    });
}

pub fn report_worker_error(rt: &mut Runtime, message: &str) {
    if std::env::var("CRUFT_WORKER").is_err() {
        return;
    }
    let mut obj = Object::new_ordinary();
    obj.set_own(
        "__cruft_worker_error".into(),
        Value::String(Rc::new(JsString::from(message.to_string()))),
    );
    let val = Value::Object(rt.alloc_object(obj));
    let ids: Vec<usize> = CHANNELS.with(|v| (0..v.borrow().len()).collect());
    for id in ids {
        let _ = send_value(rt, id, &val);
    }

    std::thread::sleep(Duration::from_millis(30));
}

pub fn install_child_bootstrap(rt: &mut Runtime, process: ObjectRef) {
    let addr = match std::env::var("CRUFT_CHANNEL_ADDR") {
        Ok(a) => a,
        Err(_) => return,
    };
    let stream = match TcpStream::connect(&addr) {
        Ok(s) => s,
        Err(_) => return,
    };
    stream.set_nodelay(true).ok();
    if std::env::var("CRUFT_WORKER").is_ok() {

        let port = new_object(rt);
        install_emitter_methods_own(rt, port);
        let chan_id = attach(rt, stream, port, None, IpcSerialization::Advanced);
        install_endpoint_named(rt, port, chan_id, "postMessage");
        let wd = std::env::var("CRUFT_WORKER_DATA").unwrap_or_else(|_| "null".to_string());
        let wd_val = json_parse(rt, &wd);

        rt.engine_helpers.remove("__host_worker_namespace");
        crate::node_stubs::install_worker_threads(rt);
        if let Value::Object(wt) = crate::node_stubs::worker_namespace(rt) {
            rt.object_set(wt, "parentPort".into(), Value::Object(port));
            rt.object_set(wt, "isMainThread".into(), Value::Boolean(false));
            rt.object_set(wt, "threadId".into(), Value::Number(1.0));
            rt.object_set(wt, "workerData".into(), wd_val);
        }
        return;
    }

    install_emitter(rt, process);
    let chan_id = attach(
        rt,
        stream,
        process,
        None,
        IpcSerialization::from_child_environment(),
    );
    rt.set_engine_sentinel(
        process,
        "__cruft_process_ipc_endpoint",
        Value::Boolean(true),
    );
    #[cfg(unix)]
    if let Ok(path) = std::env::var("CRUFT_CHANNEL_ANCILLARY_ADDR") {
        connect_ancillary_control(rt, chan_id, path);
    }
    install_endpoint(rt, process, chan_id);
    let channel = new_object(rt);
    let process_for_unref = process;
    register_method(rt, channel, "unref", move |rt, _args| {
        rt.set_engine_sentinel(
            process_for_unref,
            "__ipc_channel_unref",
            Value::Boolean(true),
        );
        Ok(Value::Undefined)
    });
    let process_for_ref = process;
    register_method(rt, channel, "ref", move |rt, _args| {
        rt.set_engine_sentinel(
            process_for_ref,
            "__ipc_channel_unref",
            Value::Boolean(false),
        );
        Ok(Value::Undefined)
    });
    rt.object_set(process, "channel".into(), Value::Object(channel));
}

#[cfg(unix)]
const ANCILLARY_WAIT_POLL_LIMIT: u32 = 20_000;

#[cfg(unix)]
thread_local! {
    static ANCILLARY_WAIT_POLLS: std::cell::RefCell<std::collections::HashMap<u64, u32>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

#[cfg(unix)]
fn pending_ancillary_transfer_token(
    rt: &mut Runtime,
    target: ObjectRef,
    msg: &Value,
) -> Option<u64> {
    let Value::Object(envelope) = msg else {
        return None;
    };
    let token = [
        "__cruft_ipc_socket_transfer",
        "__cruft_ipc_dgram_transfer",
        "__cruft_ipc_net_server_transfer",
    ]
    .iter()
    .find_map(|key| match rt.object_get(*envelope, key) {
        Value::Number(token) => Some(token as u64),
        _ => None,
    })?;
    let channel_id = chan_of(rt, target)?;
    let agent_id = rt.agent_id();
    let present = CHANNELS.with(|channels| {
        channels
            .borrow()
            .get(channel_id)
            .and_then(Option::as_ref)
            .filter(|channel| channel.agent_id == agent_id)
            .map(|channel| channel.ancillary_fds.lock().unwrap().contains_key(&token))
    })?;
    if present {
        ANCILLARY_WAIT_POLLS.with(|waits| {
            waits.borrow_mut().remove(&token);
        });
        None
    } else {
        Some(token)
    }
}

#[cfg(unix)]
fn requeue_channel_frames_front(
    rt: &mut Runtime,
    target: ObjectRef,
    frames: std::collections::VecDeque<Vec<u8>>,
) {
    let Some(channel_id) = chan_of(rt, target) else {
        return;
    };
    CHANNELS.with(|channels| {
        if let Some(Some(channel)) = channels.borrow().get(channel_id) {
            let mut inbox = channel.inbox.lock().unwrap();
            let mut merged: Vec<Vec<u8>> = frames.into_iter().collect();
            merged.extend(std::mem::take(&mut *inbox));
            *inbox = merged;
        }
    });
}

pub fn harvest(rt: &mut Runtime) -> Result<bool, RuntimeError> {

    #[cfg(unix)]
    if flush_pending_socket_transfers(rt) {
        return Ok(true);
    }
    let agent_id = rt.agent_id();
    let work: Vec<(ObjectRef, usize, IpcSerialization, Vec<Vec<u8>>)> = CHANNELS.with(|v| {
        v.borrow()
            .iter()
            .filter_map(|s| {
                s.as_ref().and_then(|ch| {
                    if ch.agent_id != agent_id {
                        return None;
                    }
                    let lines = std::mem::take(&mut *ch.inbox.lock().unwrap());
                    Some((ch.target, ch.realm, ch.serialization, lines))
                })
            })
            .collect()
    });
    let mut fired = false;
    #[cfg(unix)]
    let closed_tokens: Vec<u64> = CHANNELS.with(|channels| {
        channels
            .borrow()
            .iter()
            .flatten()
            .filter(|channel| channel.agent_id == agent_id)
            .flat_map(|channel| {
                std::mem::take(&mut *channel.ancillary_closed_tokens.lock().unwrap())
            })
            .collect()
    });
    #[cfg(unix)]
    for token in closed_tokens {
        trace_socket_transfer("parent-close-harvested", token);
        crate::net::complete_socket_ipc_transfer(rt, token);
        fired = true;
    }
    for (target, realm, serialization, frames) in work {
        let mut frames = std::collections::VecDeque::from(frames);
        while let Some(frame) = frames.pop_front() {
            #[cfg(unix)]
            trace_ipc_frame("ipc-inbox-harvested", &frame);
            let prior = rt.enter_realm(realm);
            let msg = match serialization {
                IpcSerialization::Json => match String::from_utf8(frame.clone()) {
                    Ok(line) => json_parse(rt, &line),
                    Err(_) => Value::Undefined,
                },
                IpcSerialization::Advanced => match send_ir_from_bytes(&frame) {
                    Ok(ir) => value_from_send_ir(rt, &ir).unwrap_or(Value::Undefined),
                    Err(_) => Value::Undefined,
                },
            };

            #[cfg(unix)]
            if let Some(token) = pending_ancillary_transfer_token(rt, target, &msg) {
                let attempts = ANCILLARY_WAIT_POLLS.with(|waits| {
                    let mut waits = waits.borrow_mut();
                    let count = waits.entry(token).or_insert(0);
                    *count += 1;
                    *count
                });
                if attempts <= ANCILLARY_WAIT_POLL_LIMIT {
                    rt.exit_realm(prior);
                    frames.push_front(frame);
                    requeue_channel_frames_front(rt, target, frames);
                    fired = true;
                    break;
                }
            }

            let worker_err = match &msg {
                Value::Object(mid) => match rt.object_get(*mid, "__cruft_worker_error") {
                    Value::String(s) => Some(s.as_str().to_string()),
                    _ => None,
                },
                _ => None,
            };
            if let Some(emsg) = worker_err {
                let err = rt
                    .construct(
                        rt.global_get("Error"),
                        vec![Value::String(Rc::new(JsString::from(emsg)))],
                    )
                    .unwrap_or(Value::Undefined);

                let handled = net_emit(rt, target, "error", vec![err.clone()]);
                if !handled {
                    rt.exit_realm(prior);
                    return Err(RuntimeError::Thrown(err));
                }
            } else {
                let is_process_endpoint = is_process_ipc_endpoint(rt, target);
                if is_process_endpoint
                    && crate::node_stubs::handle_cluster_worker_control(rt, target, &msg)?
                {
                    rt.exit_realm(prior);
                    fired = true;
                    continue;
                }
                #[cfg(unix)]
                if let Value::Object(envelope) = &msg {
                    if let Value::Number(token) =
                        rt.object_get(*envelope, "__cruft_ipc_socket_closed")
                    {
                        crate::net::complete_socket_ipc_transfer(rt, token as u64);
                        fired = true;
                        rt.exit_realm(prior);
                        continue;
                    }
                }
                let transfer = match &msg {
                    #[cfg(unix)]
                    Value::Object(envelope)
                        if matches!(
                            rt.object_get(*envelope, "__cruft_ipc_socket_transfer"),
                            Value::Number(_)
                        ) =>
                    {
                        let token = match rt.object_get(*envelope, "__cruft_ipc_socket_transfer") {
                            Value::Number(token) => token as u64,
                            _ => 0,
                        };
                        let return_lease =
                            match rt.object_get(*envelope, "__cruft_ipc_socket_return") {
                                Value::Number(token) => {
                                    crate::net::server_for_socket_ipc_transfer(rt, token as u64)
                                        .map(|server| (token as u64, server))
                                }
                                _ => None,
                            };
                        trace_socket_transfer("transfer-envelope-harvested", token);
                        let fd = chan_of(rt, target).and_then(|channel_id| {
                            CHANNELS.with(|channels| {
                                channels
                                    .borrow()
                                    .get(channel_id)
                                    .and_then(Option::as_ref)
                                    .filter(|channel| channel.agent_id == rt.agent_id())
                                    .and_then(|channel| {
                                        channel.ancillary_fds.lock().unwrap().remove(&token)
                                    })
                            })
                        });
                        fd.and_then(|fd| {
                            crate::net::adopt_socket_for_ipc_transfer(rt, fd, realm)
                                .ok()
                                .map(|socket| {
                                    trace_socket_transfer("ancillary-fd-adopted", token);
                                    rt.set_engine_sentinel(
                                        socket,
                                        "__net_ipc_transfer_token",
                                        Value::Number(token as f64),
                                    );
                                    if let Some(channel_id) = chan_of(rt, target) {
                                        rt.set_engine_sentinel(
                                            socket,
                                            "__net_ipc_transfer_channel",
                                            Value::Number(channel_id as f64),
                                        );
                                    }
                                    if let Some((return_token, server)) = return_lease {
                                        rt.object_set(
                                            socket,
                                            "server".into(),
                                            Value::Object(server),
                                        );
                                        crate::net::complete_socket_ipc_transfer(rt, return_token);
                                    }
                                    (rt.object_get(*envelope, "__cruft_ipc_message"), socket)
                                })
                        })
                    }
                    #[cfg(unix)]
                    Value::Object(envelope)
                        if matches!(
                            rt.object_get(*envelope, "__cruft_ipc_dgram_transfer"),
                            Value::Number(_)
                        ) =>
                    {
                        let token = match rt.object_get(*envelope, "__cruft_ipc_dgram_transfer") {
                            Value::Number(token) => token as u64,
                            _ => 0,
                        };
                        let sock_type = match rt.object_get(*envelope, "__cruft_ipc_dgram_type") {
                            Value::String(kind) => kind.as_str().to_string(),
                            _ => "udp4".to_string(),
                        };
                        let fd = chan_of(rt, target).and_then(|channel_id| {
                            CHANNELS.with(|channels| {
                                channels
                                    .borrow()
                                    .get(channel_id)
                                    .and_then(Option::as_ref)
                                    .filter(|channel| channel.agent_id == rt.agent_id())
                                    .and_then(|channel| {
                                        channel.ancillary_fds.lock().unwrap().remove(&token)
                                    })
                            })
                        });
                        fd.and_then(|fd| {
                            trace_socket_transfer("dgram-transfer-adopting", token);
                            crate::dgram::adopt_for_ipc_transfer(rt, fd, &sock_type, realm)
                                .ok()
                                .map(|socket| {
                                    trace_socket_transfer("dgram-transfer-adopted", token);
                                    (rt.object_get(*envelope, "__cruft_ipc_message"), socket)
                                })
                        })
                    }
                    #[cfg(unix)]
                    Value::Object(envelope)
                        if matches!(
                            rt.object_get(*envelope, "__cruft_ipc_net_server_transfer"),
                            Value::Number(_)
                        ) =>
                    {
                        let token =
                            match rt.object_get(*envelope, "__cruft_ipc_net_server_transfer") {
                                Value::Number(token) => token as u64,
                                _ => 0,
                            };
                        trace_socket_transfer("server-transfer-envelope-harvested", token);
                        let fd = chan_of(rt, target).and_then(|channel_id| {
                            CHANNELS.with(|channels| {
                                channels
                                    .borrow()
                                    .get(channel_id)
                                    .and_then(Option::as_ref)
                                    .filter(|channel| channel.agent_id == rt.agent_id())
                                    .and_then(|channel| {
                                        channel.ancillary_fds.lock().unwrap().remove(&token)
                                    })
                            })
                        });
                        fd.and_then(|fd| {
                            crate::net::adopt_server_for_ipc_transfer(rt, fd, realm)
                                .ok()
                                .map(|server| {
                                    trace_socket_transfer("server-fd-adopted", token);
                                    (rt.object_get(*envelope, "__cruft_ipc_message"), server)
                                })
                        })
                    }
                    #[cfg(not(unix))]
                    Value::Object(envelope)
                        if matches!(
                            rt.object_get(*envelope, "__cruft_ipc_net_server"),
                            Value::Boolean(true)
                        ) =>
                    {
                        match rt.global_get("net") {
                            Value::Object(net) => rt
                                .construct(rt.object_get(net, "Server"), Vec::new())
                                .ok()
                                .and_then(|server| match server {
                                    Value::Object(server) => Some((
                                        rt.object_get(*envelope, "__cruft_ipc_message"),
                                        server,
                                    )),
                                    _ => None,
                                }),
                            _ => None,
                        }
                    }
                    _ => None,
                };
                let delivery = if let Some((message, server)) = transfer {
                    if is_process_endpoint
                        && crate::node_stubs::handle_cluster_worker_tcp_accept(
                            rt, target, &message, server,
                        )?
                    {
                        rt.exit_realm(prior);
                        fired = true;
                        continue;
                    }
                    if is_process_endpoint
                        && crate::node_stubs::handle_cluster_worker_dgram_reply(
                            rt, target, &message, server,
                        )?
                    {
                        rt.exit_realm(prior);
                        fired = true;
                        continue;
                    }
                    #[cfg(unix)]
                    trace_ipc_message_dispatch(rt, target);
                    let args = vec![message, Value::Object(server)];
                    if is_process_endpoint {
                        crate::process::emit_process_event_checked_for(rt, target, "message", args)
                    } else {
                        net_emit_result(rt, target, "message", args)
                    }
                } else {
                    #[cfg(unix)]
                    trace_ipc_message_dispatch(rt, target);
                    let args = vec![msg];
                    if is_process_endpoint {
                        crate::process::emit_process_event_checked_for(rt, target, "message", args)
                    } else {
                        net_emit_result(rt, target, "message", args)
                    }
                };
                if let Err(error) = delivery {

                    if let RuntimeError::Thrown(thrown) = &error {
                        if crate::process::has_process_listener(rt, "uncaughtException") {
                            crate::process::emit_process_event(
                                rt,
                                "uncaughtException",
                                vec![thrown.clone(), Value::Undefined],
                            );
                            rt.exit_realm(prior);
                            fired = true;
                            continue;
                        }
                    }
                    rt.exit_realm(prior);
                    return Err(error);
                }
            }
            rt.exit_realm(prior);
            fired = true;
        }
    }
    if fired {
        return Ok(true);
    }
    let inproc_work: Vec<(
        ObjectRef,
        usize,
        Option<ObjectRef>,
        Option<ObjectRef>,
        Vec<(InProcessWorkerOutbound, Option<ObjectRef>)>,
    )> = INPROCESS_WORKERS.with(|v| {
        v.borrow_mut()
            .iter_mut()
            .filter_map(|slot| {
                let w = slot.as_mut()?;
                if w.agent_id != agent_id {
                    return None;
                }

                if matches!(
                    rt.object_get(w.target, "__worker_terminated"),
                    Value::Boolean(true)
                ) {
                    w.stashed.clear();

                    let inbox = w.from_worker.lock().expect("inprocess worker inbox");
                    for _ in 0..4096 {
                        if inbox.try_recv().is_err() {
                            break;
                        }
                    }
                    return None;
                }
                let mut items = Vec::new();
                loop {
                    let next = match w.stashed.pop_front() {
                        Some(frame) => Ok(frame),
                        None => w
                            .from_worker
                            .lock()
                            .expect("inprocess worker inbox")
                            .try_recv(),
                    };
                    match next {
                        Ok(frame) => {
                            let transferred_peer = match &frame {
                                InProcessWorkerOutbound::TransferredPortMessage(route_id, _) => {
                                    w.transferred_ports.get(route_id).copied()
                                }
                                InProcessWorkerOutbound::TransferredPortClose(route_id) => {
                                    w.transferred_ports.remove(route_id);
                                    None
                                }
                                _ => None,
                            };
                            items.push((frame, transferred_peer));
                        }
                        Err(std::sync::mpsc::TryRecvError::Empty) => break,
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => break,
                    }
                }
                Some((w.target, w.realm, w.stdout_obj, w.stderr_obj, items))
            })
            .collect()
    });
    let mut inproc_fired = false;
    for (target, realm, stdout_obj, stderr_obj, items) in inproc_work {
        for (frame, transferred_peer) in items {
            let prior = rt.enter_realm(realm);
            match frame {
                InProcessWorkerOutbound::Message(ir) => {
                    let msg = value_from_send_ir(rt, &ir)?;
                    let msg = restore_worker_wasm_modules(rt, msg)?;
                    let throw_envelope = match &msg {
                        Value::Object(envelope) if matches!(rt.object_get(*envelope, "status"), Value::String(ref s) if s.as_str() == "throw") => {
                            Some(*envelope)
                        }
                        _ => None,
                    };

                    let thrown_value = throw_envelope.and_then(|envelope| {
                        matches!(rt.object_get(envelope, "kind"), Value::String(ref s) if s.as_str() == "value")
                            .then(|| match rt.object_get(envelope, "symbolFor") {
                                Value::String(key) => match rt.global_get("Symbol") {
                                    Value::Object(symbol_ctor) => {
                                        let symbol_for = rt.object_get(symbol_ctor, "for");
                                        rt.call_function(symbol_for, Value::Object(symbol_ctor), vec![Value::String(key)])
                                            .unwrap_or(Value::Undefined)
                                    }
                                    _ => Value::Undefined,
                                },
                                _ => rt.object_get(envelope, "thrown"),
                            })
                    });
                    let worker_error = match &msg {
                        Value::Object(envelope)
                            if thrown_value.is_none()
                                && matches!(rt.object_get(*envelope, "status"), Value::String(ref s) if s.as_str() == "throw") =>
                        {
                            let name = match rt.object_get(*envelope, "errorName") {
                                Value::String(s) => s.as_str().to_string(),
                                _ => "Error".to_string(),
                            };
                            let message = match rt.object_get(*envelope, "value") {
                                Value::String(s) => Value::String(s),
                                _ => Value::Undefined,
                            };
                            let is_resource_limit_oom = matches!(&message,
                                Value::String(s) if s.as_str() == "out of memory: exhausted the JavaScript object heap (ObjectId slot space)")
                                && matches!(
                                    rt.object_get(target, "resourceLimits"),
                                    Value::Object(_)
                                );
                            if is_resource_limit_oom {
                                let error = rt
                                    .construct(
                                        rt.global_get("Error"),
                                        vec![Value::String(Rc::new(JsString::from(
                                            "Worker terminated due to reaching memory limit: JS heap out of memory",
                                        )))],
                                    )
                                    .unwrap_or(Value::Undefined);
                                if let Value::Object(error) = error {
                                    rt.object_set(
                                        error,
                                        "code".into(),
                                        Value::String(Rc::new(JsString::from(
                                            "ERR_WORKER_OUT_OF_MEMORY",
                                        ))),
                                    );
                                    Value::Object(error)
                                } else {
                                    error
                                }
                            } else {

                                let ctor = match rt.global_get(&name) {
                                    ctor if rt.is_callable(&ctor) => ctor,
                                    _ => rt.global_get("Error"),
                                };
                                let error = rt
                                    .construct(ctor, vec![message.clone()])
                                    .unwrap_or(Value::Undefined);
                                if let Value::Object(error) = &error {
                                    if !matches!(rt.object_get(*error, "name"), Value::String(ref n) if n.as_str() == name)
                                    {
                                        rt.object_set(*error, "name".into(), sval_ipc(&name));
                                    }
                                }
                                if let (Value::Object(error), Value::String(message)) =
                                    (&error, &message)
                                {
                                    if message
                                        .as_str()
                                        .starts_with("No such built-in module: node:internal/")
                                    {
                                        rt.object_set(
                                            *error,
                                            "code".into(),
                                            Value::String(Rc::new(JsString::from(
                                                "ERR_UNKNOWN_BUILTIN_MODULE",
                                            ))),
                                        );
                                    }
                                }
                                error
                            }
                        }
                        _ => Value::Undefined,
                    };

                    if let (Some(envelope), Value::Object(error)) = (throw_envelope, &worker_error)
                    {

                        let stack = if matches!(
                            rt.object_get(envelope, "stackUndefined"),
                            Value::Boolean(true)
                        ) {
                            Some(Value::Undefined)
                        } else {
                            match rt.object_get(envelope, "stack") {
                                Value::String(stack) => Some(Value::String(stack)),
                                _ => None,
                            }
                        };
                        if let (Some(stack), Value::Object(object_ctor)) =
                            (stack, rt.global_get("Object"))
                        {
                            let define = rt.object_get(object_ctor, "defineProperty");
                            let descriptor = new_object(rt);
                            rt.object_set(descriptor, "value".into(), stack);
                            rt.object_set(descriptor, "writable".into(), Value::Boolean(true));
                            rt.object_set(descriptor, "configurable".into(), Value::Boolean(true));
                            let _ = rt.call_function(
                                define,
                                Value::Object(object_ctor),
                                vec![
                                    Value::Object(*error),
                                    sval_ipc("stack"),
                                    Value::Object(descriptor),
                                ],
                            );
                        }
                    }
                    if let (Some(envelope), Value::Object(error)) = (throw_envelope, &worker_error)
                    {
                        if let code @ Value::String(_) = rt.object_get(envelope, "code") {
                            if matches!(rt.object_get(*error, "code"), Value::Undefined) {
                                rt.object_set(*error, "code".into(), code);
                            }
                        }
                    }
                    let worker_error = thrown_value.unwrap_or(worker_error);
                    if throw_envelope.is_some() {
                        rt.object_set(target, "__worker_failed".into(), Value::Boolean(true));

                        if !net_emit_result(rt, target, "error", vec![worker_error.clone()])? {
                            rt.exit_realm(prior);
                            return Err(RuntimeError::Thrown(worker_error));
                        }
                    } else {
                        net_emit(rt, target, "message", vec![msg]);
                    }
                }
                InProcessWorkerOutbound::InternalMessage(ir) => {
                    let msg = value_from_send_ir(rt, &ir)?;
                    if let Value::Object(message) = msg {
                        if let Value::String(kind) = rt.object_get(message, "type") {
                            eprintln!("Unknown worker message type {}", kind.as_str());
                        }
                    }
                }
                InProcessWorkerOutbound::TransferredPortMessage(_, ir) => {
                    if let Some(peer) = transferred_peer {
                        let msg = value_from_send_ir(rt, &ir)?;
                        enqueue_transferred_port_message(rt, peer, msg);
                    }
                }
                InProcessWorkerOutbound::TransferredPortClose(_) => {}
                InProcessWorkerOutbound::StdoutData(ir) => {
                    if let Some(stdout) = stdout_obj {
                        let chunk = value_from_send_ir(rt, &ir)?;
                        forward_worker_stdio(rt, stdout, chunk);
                    }
                }
                InProcessWorkerOutbound::StderrData(ir) => {
                    if let Some(stderr) = stderr_obj {
                        let chunk = value_from_send_ir(rt, &ir)?;
                        forward_worker_stdio(rt, stderr, chunk);
                    }
                }
                InProcessWorkerOutbound::StderrEnd => {
                    if let Some(stderr) = stderr_obj {
                        end_worker_stdio_readable(rt, stderr);
                    }
                }
                InProcessWorkerOutbound::StdoutEnd => {
                    if let Some(stdout) = stdout_obj {
                        let push = rt.object_get(stdout, "push");
                        if rt.is_callable(&push) {
                            let _ =
                                rt.call_function(push, Value::Object(stdout), vec![Value::Null]);
                        } else {
                            rt.object_set(stdout, "readableEnded".into(), Value::Boolean(true));
                            net_emit(rt, stdout, "end", Vec::new());
                        }
                    }
                }
            }
            rt.exit_realm(prior);
            inproc_fired = true;
        }
    }
    if inproc_fired {
        return Ok(true);
    }
    let child_data: Option<(ObjectRef, usize, Vec<u8>)> = CHANNELS.with(|v| {
        let mut channels = v.borrow_mut();
        for ch in channels.iter_mut().flatten() {
            if ch.agent_id != agent_id {
                continue;
            }
            let Some(shared) = ch.child_shared.as_ref() else {
                continue;
            };
            let stdout = {
                let mut sh = shared.lock().unwrap();
                std::mem::take(&mut sh.stdout)
            };
            if !stdout.is_empty() {
                if let Some(obj) = ch.stdout_obj {
                    return Some((obj, ch.realm, stdout));
                }
            }
            let stderr = {
                let mut sh = shared.lock().unwrap();
                std::mem::take(&mut sh.stderr)
            };
            if !stderr.is_empty() {
                if let Some(obj) = ch.stderr_obj {
                    return Some((obj, ch.realm, stderr));
                }
            }
        }
        None
    });
    if let Some((obj, realm, bytes)) = child_data {
        let prior = rt.enter_realm(realm);
        let buf = net_buffer_from_bytes(rt, &bytes);
        net_emit(rt, obj, "data", vec![buf]);
        rt.exit_realm(prior);
        return Ok(true);
    }
    let disconnects: Vec<(ObjectRef, usize)> = CHANNELS.with(|v| {
        let mut out = Vec::new();
        for ch in v.borrow_mut().iter_mut().flatten() {
            if ch.agent_id != agent_id {
                continue;
            }
            if ch.disconnect_emitted || ch.alive.load(Ordering::SeqCst) {
                continue;
            }
            ch.disconnect_emitted = true;
            out.push((ch.target, ch.realm));
        }
        out
    });
    if !disconnects.is_empty() {
        for (target, realm) in disconnects {
            let prior = rt.enter_realm(realm);
            rt.object_set(target, "connected".into(), Value::Boolean(false));
            emit_endpoint_event(rt, target, "disconnect", Vec::new());
            rt.exit_realm(prior);
        }
        return Ok(true);
    }

    let exits: Vec<(
        ObjectRef,
        usize,
        i32,
        Option<ObjectRef>,
        Option<ObjectRef>,
        Option<ObjectRef>,
        Vec<u8>,
        Vec<u8>,
        Option<String>,
    )> = CHANNELS.with(|v| {
        let mut out = Vec::new();
        for ch in v.borrow_mut().iter_mut().flatten() {
            if ch.agent_id != agent_id {
                continue;
            }
            if ch.exit_done {
                continue;
            }
            if let Some(c) = ch.child.as_mut() {
                if !ch.timed_out
                    && ch
                        .deadline
                        .map(|deadline| Instant::now() >= deadline)
                        .unwrap_or(false)
                {
                    ch.timed_out = true;
                    #[cfg(unix)]
                    {
                        let signal =
                            crate::process::signal_number(&ch.kill_signal).unwrap_or(libc::SIGTERM);
                        if unsafe { libc::kill(c.id() as libc::pid_t, signal) } != 0 {
                            let _ = c.kill();
                        }
                    }
                    #[cfg(not(unix))]
                    let _ = c.kill();
                }
                if let Ok(Some(status)) = c.try_wait() {
                    ch.exit_done = true;
                    ch.alive.store(false, Ordering::SeqCst);

                    ch.child_readers.clear();
                    let (stdout, stderr) = if let Some(shared) = ch.child_shared.as_ref() {
                        let mut sh = shared.lock().unwrap();
                        (
                            std::mem::take(&mut sh.stdout),
                            std::mem::take(&mut sh.stderr),
                        )
                    } else {
                        (Vec::new(), Vec::new())
                    };
                    out.push((
                        ch.target,
                        ch.realm,
                        status.code().unwrap_or(0),
                        ch.stdin_obj,
                        ch.stdout_obj,
                        ch.stderr_obj,
                        stdout,
                        stderr,
                        if ch.timed_out {
                            Some(ch.kill_signal.clone())
                        } else {
                            None
                        },
                    ));
                }
            }
        }
        out
    });
    let had_exits = !exits.is_empty();
    for (target, realm, code, stdin_obj, stdout_obj, stderr_obj, stdout, stderr, signal) in exits {
        let prior = rt.enter_realm(realm);
        rt.object_set(target, "connected".into(), Value::Boolean(false));

        let code = if matches!(
            rt.object_get(target, "__worker_terminated"),
            Value::Boolean(true)
        ) {
            1
        } else {
            code
        };
        if let Some(obj) = stdout_obj {
            if !stdout.is_empty() {
                let buf = net_buffer_from_bytes(rt, &stdout);
                net_emit(rt, obj, "data", vec![buf]);
            }
            net_emit(rt, obj, "end", Vec::new());
        }
        if let Some(obj) = stderr_obj {
            if !stderr.is_empty() {
                let buf = net_buffer_from_bytes(rt, &stderr);
                net_emit(rt, obj, "data", vec![buf]);
            }
            net_emit(rt, obj, "end", Vec::new());
        }
        if let Some(obj) = stdin_obj {
            net_emit(rt, obj, "close", Vec::new());
            net_emit(rt, obj, "finish", Vec::new());
        }
        let code = if signal.is_some() {
            Value::Null
        } else {
            Value::Number(code as f64)
        };
        let signal = signal
            .map(|signal| Value::String(Rc::new(JsString::from(signal))))
            .unwrap_or(Value::Null);
        rt.object_set(target, "exitCode".into(), code.clone());
        rt.object_set(target, "signalCode".into(), signal.clone());

        crate::net::close_cluster_tcp_listener(rt, target);

        rt.object_set(target, "channel".into(), Value::Null);
        net_emit(rt, target, "exit", vec![code.clone(), signal.clone()]);
        net_emit(rt, target, "close", vec![code, signal]);
        rt.exit_realm(prior);
    }
    let inproc_exits: Vec<(ObjectRef, usize, i32)> = INPROCESS_WORKERS.with(|v| {
        let mut out = Vec::new();
        for w in v.borrow_mut().iter_mut().flatten() {
            if w.agent_id != agent_id {
                continue;
            }
            if !w.exit_done && !w.alive.load(Ordering::SeqCst) {

                let late: Vec<InProcessWorkerOutbound> = {
                    let inbox = w.from_worker.lock().expect("inprocess worker inbox");
                    std::iter::from_fn(|| inbox.try_recv().ok())
                        .take(4096)
                        .collect()
                };

                let terminated = matches!(
                    rt.object_get(w.target, "__worker_terminated"),
                    Value::Boolean(true)
                );
                if terminated {
                    w.stashed.clear();
                } else if !late.is_empty() || !w.stashed.is_empty() {
                    w.stashed.extend(late);
                    continue;
                }
                w.exit_done = true;
                out.push((w.target, w.realm, w.exit_code.load(Ordering::SeqCst)));
            }
        }
        out
    });
    let had_inproc_exits = !inproc_exits.is_empty();
    for (target, realm, requested_exit_code) in inproc_exits {
        let prior = rt.enter_realm(realm);
        rt.object_set(target, "connected".into(), Value::Boolean(false));
        rt.object_set(target, "threadName".into(), Value::Null);

        let code = if matches!(
            rt.object_get(target, "__worker_terminated"),
            Value::Boolean(true)
        ) {
            1.0
        } else {
            requested_exit_code as f64
        };
        rt.set_engine_sentinel(target, "__cruft_worker_exited", Value::Boolean(true));

        for name in ["stdout", "stderr"] {
            if let Value::Object(stream) = rt.object_get(target, name) {
                end_worker_stdio_readable(rt, stream);
            }
        }
        net_emit(rt, target, "exit", vec![Value::Number(code), Value::Null]);
        net_emit(rt, target, "close", vec![Value::Number(code), Value::Null]);
        if let Value::Object(port) = rt.object_get(target, "__cruft_worker_message_port_resource") {
            let _ = crate::node_stubs::async_hooks_emit_destroy_for_global(rt, Value::Object(port));
        }
        rt.enqueue_host_phase_rooted(
            HostEnqueuePhase::HostCompletionMacrotask,
            "Worker async resource retirement",
            vec![target],
            move |rt| {

                rt.set_engine_sentinel(target, "__cruft_worker_refed", Value::Undefined);
                if let Value::Object(port) =
                    rt.object_get(target, "__cruft_worker_message_port_resource")
                {
                    rt.set_engine_sentinel(
                        port,
                        "__cruft_worker_message_port_refed",
                        Value::Undefined,
                    );
                }
                crate::node_stubs::async_hooks_emit_destroy_for_global(rt, Value::Object(target))
            },
        );
        rt.exit_realm(prior);
    }
    if had_exits || had_inproc_exits {
        return Ok(true);
    }
    Ok(false)
}

pub fn has_open(rt: &Runtime) -> bool {
    has_open_process_channels(rt) || has_open_inprocess_workers(rt)
}

fn has_open_process_channels(rt: &Runtime) -> bool {
    let agent_id = rt.agent_id();
    CHANNELS.with(|v| {
        v.borrow().iter().any(|s| {
            s.as_ref().is_some_and(|ch| {
                if ch.agent_id != agent_id {
                    return false;
                }
                if ch.child.is_none() {

                    let alive = ch.alive.load(Ordering::SeqCst);

                    if matches!(
                        rt.object_get(ch.target, "__ipc_channel_unref"),
                        Value::Boolean(true)
                    ) {
                        return false;
                    }
                    if crate::node_stubs::is_cluster_worker_bootstrap() {
                        return alive;
                    }
                    let message = crate::net::net_has_listener(rt, ch.target, "message")
                        || crate::process::has_process_listener_readonly(rt, "message");
                    let disconnect = crate::net::net_has_listener(rt, ch.target, "disconnect")
                        || crate::process::has_process_listener_readonly(rt, "disconnect");
                    alive && (message || disconnect)
                } else {

                    ch.alive.load(Ordering::SeqCst)
                        || !ch.disconnect_emitted
                        || !ch.exit_done
                        || ch.inbox.lock().map(|q| !q.is_empty()).unwrap_or(false)
                }
            })
        })
    })
}

pub fn has_open_inprocess_workers(rt: &Runtime) -> bool {

    if has_refed_broadcast_channels(rt) {
        return true;
    }
    let agent_id = rt.agent_id();
    INPROCESS_WORKERS.with(|v| {
        v.borrow().iter().any(|s| {
            s.as_ref().is_some_and(|w| {
                debug_assert_ne!(w.worker_agent_id, AgentId::DEFAULT);

                if w.agent_id != agent_id {
                    return false;
                }
                let refed = matches!(
                    rt.object_get(w.target, "__cruft_worker_refed"),
                    Value::Boolean(true)
                );
                let alive = w.alive.load(Ordering::SeqCst);
                (alive && refed) || (!alive && !w.exit_done)
            })
        })
    })
}

pub fn poll_io(rt: &mut Runtime) -> Result<bool, RuntimeError> {
    if broadcast_channel_drain_parked(rt) {
        return Ok(true);
    }
    #[cfg(unix)]
    if flush_pending_socket_transfers(rt) {
        return Ok(true);
    }
    if has_open_process_channels(rt) || has_open_inprocess_workers(rt) {
        let observed = rt.agent_wake_generation();
        let profile = inprocess_worker_poll_phase_counters_enabled();
        let harvest_t0 = profile.then(std::time::Instant::now);
        let harvested = harvest(rt)?;
        let harvest_ns = harvest_t0
            .map(|t0| t0.elapsed().as_nanos() as u64)
            .unwrap_or(0);
        if harvested {
            record_inprocess_worker_poll_phase(true, false, harvest_ns, 0);
            return Ok(true);
        }
        if rt.reactor_host_poll_active() {

            rt.report_reactor_host_idle(Duration::from_millis(10));
            record_inprocess_worker_poll_phase(false, false, harvest_ns, 0);
            return Ok(false);
        }

        let wait_t0 = profile.then(std::time::Instant::now);
        let woke = rt.wait_agent_wake_timeout(observed, Duration::from_millis(10));
        let wait_ns = wait_t0
            .map(|t0| t0.elapsed().as_nanos() as u64)
            .unwrap_or(0);
        record_inprocess_worker_poll_phase(false, woke, harvest_ns, wait_ns);
        return Ok(true);
    }
    Ok(false)
}

fn port_post_message_transfer_type_error(rt: &mut Runtime) -> RuntimeError {
    let msg = "Optional transferList argument must be an iterable";
    match rusty_js_runtime::intrinsics::make_error_instance(rt, "TypeError", msg) {
        Some(id) => {
            rt.object_set(
                id,
                "code".into(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                    "ERR_INVALID_ARG_TYPE",
                ))),
            );
            RuntimeError::Thrown(Value::Object(id))
        }
        None => RuntimeError::TypeError(msg.to_string()),
    }
}

fn port_post_message_options_transfer_type_error(rt: &mut Runtime) -> RuntimeError {
    let msg = "Optional options.transfer argument must be an iterable";
    match rusty_js_runtime::intrinsics::make_error_instance(rt, "TypeError", msg) {
        Some(id) => {
            rt.object_set(
                id,
                "code".into(),
                Value::String(Rc::new(JsString::from("ERR_INVALID_ARG_TYPE"))),
            );
            RuntimeError::Thrown(Value::Object(id))
        }
        None => RuntimeError::TypeError(msg.to_string()),
    }
}

fn normalize_port_transfer_iterable(
    rt: &mut Runtime,
    iterable: ObjectRef,
    options_form: bool,
) -> Result<Value, RuntimeError> {
    let iterator = rt.lookup_well_known_method(iterable, "@@iterator");
    if !matches!(iterator, Ok(ref method) if rt.is_callable(method)) {
        return Err(if options_form {
            port_post_message_options_transfer_type_error(rt)
        } else {
            port_post_message_transfer_type_error(rt)
        });
    }
    let Value::Object(array) = rt.global_get("Array") else {
        return Err(if options_form {
            port_post_message_options_transfer_type_error(rt)
        } else {
            port_post_message_transfer_type_error(rt)
        });
    };
    let from = rt.object_get(array, "from");
    rt.call_function(from, Value::Object(array), vec![Value::Object(iterable)])
        .map_err(|_| {
            if options_form {
                port_post_message_options_transfer_type_error(rt)
            } else {
                port_post_message_transfer_type_error(rt)
            }
        })
}

fn post_message_clone_with_optional_transfer(
    rt: &mut Runtime,
    msg: &Value,
    transfer_list: Option<Value>,
) -> Result<Value, RuntimeError> {

    let forward_transfer = match &transfer_list {
        None | Some(Value::Undefined) | Some(Value::Null) => None,
        Some(Value::Object(id)) => {
            let option_transfer = rt.object_get(*id, "transfer");
            if !matches!(option_transfer, Value::Undefined) {
                let Value::Object(transfer) = option_transfer else {
                    return Err(port_post_message_options_transfer_type_error(rt));
                };
                let transfer = normalize_port_transfer_iterable(rt, transfer, true)?;
                return post_message_clone_with_optional_transfer(rt, msg, Some(transfer));
            }
            matches!(
                rt.lookup_well_known_method(*id, "@@iterator"),
                Ok(ref m) if rt.is_callable(m)
            )
            .then(|| normalize_port_transfer_iterable(rt, *id, false))
            .transpose()?
        }
        Some(_) => {
            return Err(port_post_message_transfer_type_error(rt));
        }
    };

    let blob_proto = match msg {
        Value::Object(id)
            if rt.obj(*id).has_own_str("__blob_bytes")
                && rt.obj(*id).has_own_str("__blob_type")
                && rt.obj(*id).has_own_str("__blob_chunks") =>
        {
            rt.obj(*id).proto
        }
        _ => None,
    };
    let transfer_test_proto = match msg {
        Value::Object(id)
            if matches!(
                rt.object_get(*id, "__cruft_internal_test_transfer_f__"),
                Value::Boolean(true)
            ) =>
        {
            rt.obj(*id).proto
        }
        _ => None,
    };
    let sc = rt.global_get("structuredClone");
    if rt.is_callable(&sc) {
        let mut sc_args = vec![msg.clone()];
        if let Some(list) = forward_transfer {
            let opts = new_object(rt);
            rt.object_set(opts, "transfer".into(), list);
            sc_args.push(Value::Object(opts));
        }
        let cloned = rt.call_function(sc, Value::Undefined, sc_args)?;
        if let (Some(proto), Value::Object(id)) = (blob_proto, &cloned) {
            rt.set_object_prototype_internal(*id, Some(proto));
        }
        if let (Some(proto), Value::Object(id)) = (transfer_test_proto, &cloned) {
            rt.set_object_prototype_internal(*id, Some(proto));
        }
        Ok(cloned)
    } else {
        let json = json_stringify(rt, msg);
        Ok(json_parse(rt, &json))
    }
}

struct SameAgentTransferredPort {
    marker: u64,
    received: ObjectRef,
}

struct SameAgentTransferredFileHandle {
    marker: u64,
    received: ObjectRef,
}

struct SameAgentTransferredAbortSignal {
    marker: u64,
    received: ObjectRef,
}

fn port_transfer_list_objects(rt: &mut Runtime, transfer: Option<&Value>) -> Vec<ObjectRef> {
    let Some(Value::Object(mut list)) = transfer else {
        return Vec::new();
    };
    if !matches!(rt.object_get(list, "transfer"), Value::Undefined) {
        let Value::Object(options_list) = rt.object_get(list, "transfer") else {
            return Vec::new();
        };
        list = options_list;
    }
    (0..rt.array_length(list))
        .filter_map(|index| match rt.object_get(list, &index.to_string()) {
            Value::Object(id) => Some(id),
            _ => None,
        })
        .collect()
}

fn validate_message_port_transfer_list(
    rt: &mut Runtime,
    listed: &[ObjectRef],
) -> Result<(), RuntimeError> {
    let mut seen = HashSet::new();
    for id in listed {
        if !seen.insert(*id) {
            let kind = if matches!(
                rt.object_get(*id, "__worker_message_port__"),
                Value::Boolean(true)
            ) {
                "MessagePort"
            } else if rt.array_buffers.contains_key(id) {
                "ArrayBuffer"
            } else {
                "object"
            };
            return Err(data_clone_error(
                rt,
                &format!("Transfer list contains duplicate {kind}"),
            ));
        }
        if matches!(
            rt.object_get(*id, "__cruft_message_port_closed__"),
            Value::Boolean(true)
        ) {
            return Err(data_clone_error(
                rt,
                "MessagePort in transfer list is already detached",
            ));
        }
    }
    Ok(())
}

fn lower_same_agent_message_ports(
    rt: &mut Runtime,
    value: &Value,
    listed: &[ObjectRef],
    routes: &mut Vec<SameAgentTransferredPort>,
    file_routes: &mut Vec<SameAgentTransferredFileHandle>,
    abort_signal_routes: &mut Vec<SameAgentTransferredAbortSignal>,
) -> Result<Value, RuntimeError> {
    let Value::Object(id) = value else {
        return Ok(value.clone());
    };

    if matches!(
        rt.object_get(*id, "__cruft_x509_certificate__"),
        Value::Boolean(true)
    ) {
        return Ok(value.clone());
    }
    if rt.obj(*id).has_own_str("__cruft_uncloneable") {
        return Err(data_clone_error(
            rt,
            "Cannot clone object of unsupported type.",
        ));
    }

    if crate::vm::is_context(rt, *id) || rt.realms.iter().any(|realm| realm.global == Some(*id)) {
        return Err(data_clone_error(
            rt,
            "Cannot clone a contextified global object.",
        ));
    }

    if rt.is_callable(value) {
        let source = function_clone_display(rt, value);
        return Err(data_clone_error(
            rt,
            &format!("{source} could not be cloned."),
        ));
    }
    if matches!(
        rt.object_get(*id, "__cruft_noncloneable_native__"),
        Value::Boolean(true)
    ) {
        return Err(data_clone_error(
            rt,
            "Cannot clone object of unsupported type.",
        ));
    }
    if matches!(
        rt.object_get(*id, "__cruft_file_handle__"),
        Value::Boolean(true)
    ) {
        if !listed.contains(id) {
            return Err(data_clone_error(
                rt,
                "Object that needs transfer was found in message but not listed in transferList",
            ));
        }
        if matches!(
            rt.object_get(*id, "__cruft_filehandle_busy"),
            Value::Boolean(true)
        ) || matches!(
            rt.object_get(*id, "__cruft_filehandle_webstream_active"),
            Value::Boolean(true)
        ) {
            return Err(data_clone_error(
                rt,
                "Cannot transfer FileHandle while in use",
            ));
        }
        if let Some(message) = file_handle_transfer_override_error(rt, *id) {
            let marker = new_object(rt);
            rt.object_set(
                marker,
                "__cruft_transfer_deserialize_error__".into(),
                Value::String(Rc::new(JsString::from(message))),
            );
            return Ok(Value::Object(marker));
        }
        let received = new_object(rt);
        rt.obj_mut(received).proto = rt.obj(*id).proto;
        rt.set_engine_sentinel(received, "__cruft_file_handle__", Value::Boolean(true));
        for key in rt.ordinary_own_enumerable_string_keys(*id) {
            rt.object_set(received, key.clone().into(), rt.object_get(*id, &key));
        }
        rt.object_set(*id, "fd".into(), Value::Number(-1.0));
        rt.object_set(*id, "__cruft_fd".into(), Value::Number(-1.0));
        rt.set_engine_sentinel(*id, "__cruft_filehandle_transferred", Value::Boolean(true));
        let marker = NEXT_TRANSFERRED_PORT_ID.fetch_add(1, Ordering::Relaxed);
        file_routes.push(SameAgentTransferredFileHandle { marker, received });
        let placeholder = new_object(rt);
        rt.object_set(
            placeholder,
            "__cruft_same_agent_transferred_file_handle__".into(),
            Value::Number(marker as f64),
        );
        return Ok(Value::Object(placeholder));
    }
    if matches!(
        rt.object_get(*id, "__cruft_transferable_abort_signal__"),
        Value::Boolean(true)
    ) {
        if !listed.contains(id) {
            return Err(data_clone_error(
                rt,
                "Object that needs transfer was found in message but not listed in transferList",
            ));
        }
        let marker = NEXT_TRANSFERRED_PORT_ID.fetch_add(1, Ordering::Relaxed);
        abort_signal_routes.push(SameAgentTransferredAbortSignal {
            marker,
            received: *id,
        });
        let placeholder = new_object(rt);
        rt.object_set(
            placeholder,
            "__cruft_same_agent_transferred_abort_signal__".into(),
            Value::Number(marker as f64),
        );
        return Ok(Value::Object(placeholder));
    }
    if matches!(
        rt.object_get(*id, "__worker_message_port__"),
        Value::Boolean(true)
    ) {
        if !listed.contains(id) {
            return Err(data_clone_error(
                rt,
                "Object that needs transfer was found in message but not listed in transferList",
            ));
        }
        let peer = match rt.object_get(*id, "__peer") {
            Value::Object(peer) => peer,
            _ => {
                return Err(data_clone_error(
                    rt,
                    "MessagePort is no longer transferable",
                ))
            }
        };
        let received = make_port(rt, rt.obj(*id).proto);
        rt.set_engine_sentinel(received, "__peer", Value::Object(peer));
        rt.set_engine_sentinel(peer, "__peer", Value::Object(received));
        rt.set_engine_sentinel(*id, "__peer", Value::Undefined);
        let marker = NEXT_TRANSFERRED_PORT_ID.fetch_add(1, Ordering::Relaxed);
        routes.push(SameAgentTransferredPort { marker, received });
        let placeholder = new_object(rt);
        rt.object_set(
            placeholder,
            "__cruft_same_agent_transferred_message_port__".into(),
            Value::Number(marker as f64),
        );
        return Ok(Value::Object(placeholder));
    }
    if rt.array_buffers.contains_key(id) || rt.typed_array_views.contains_key(id) {
        return Ok(value.clone());
    }

    if is_key_object(rt, *id)
        || !matches!(
            rusty_js_runtime::crypto_key_slot(rt, *id, "material"),
            Value::Undefined
        )
    {
        return Ok(value.clone());
    }
    if listed.contains(id) {
        let (transfer_list_hook, transfer_hook) =
            rt.obj(*id)
                .properties
                .iter()
                .fold((None, None), |(list, transfer), (key, desc)| match key {
                    PropertyKey::Symbol(symbol)
                        if symbol.as_str() == "messaging_transfer_list_symbol" =>
                    {
                        (Some(desc.value.clone()), transfer)
                    }
                    PropertyKey::Symbol(symbol)
                        if symbol.as_str() == "messaging_transfer_symbol" =>
                    {
                        (list, Some(desc.value.clone()))
                    }
                    _ => (list, transfer),
                });
        let nested = transfer_list_hook
            .filter(|value| rt.is_callable(value))
            .map(|value| rt.call_function(value, Value::Object(*id), Vec::new()))
            .transpose()?;
        if let Some(value) = transfer_hook.filter(|value| rt.is_callable(value)) {
            let _ = rt.call_function(value, Value::Object(*id), Vec::new())?;
        }
        if let Some(Value::Object(nested)) = nested {
            for key in rt.ordinary_own_enumerable_string_keys(nested) {
                let value = rt.object_get(nested, &key);
                let _ = lower_same_agent_message_ports(
                    rt,
                    &value,
                    listed,
                    routes,
                    file_routes,
                    abort_signal_routes,
                )?;
            }
        }
    }

    let copy = if matches!(rt.obj(*id).internal_kind, InternalKind::Array) {
        rt.alloc_object(Object::new_array())
    } else {
        new_object(rt)
    };
    for key in rt.ordinary_own_enumerable_string_keys(*id) {
        let child = rt.object_get(*id, &key);
        let lowered = lower_same_agent_message_ports(
            rt,
            &child,
            listed,
            routes,
            file_routes,
            abort_signal_routes,
        )?;
        rt.object_set(copy, key.into(), lowered);
    }
    Ok(Value::Object(copy))
}

fn file_handle_transfer_override_error(rt: &mut Runtime, handle: ObjectRef) -> Option<String> {
    let transfer_hook = rt
        .obj(handle)
        .properties
        .iter()
        .find_map(|(key, desc)| match key {
            PropertyKey::Symbol(symbol) if symbol.as_str() == "messaging_transfer_symbol" => {
                Some(desc.value.clone())
            }
            _ => None,
        })?;
    if !rt.is_callable(&transfer_hook) {
        return None;
    }
    let Value::Object(spec) = rt
        .call_function(transfer_hook, Value::Object(handle), Vec::new())
        .ok()?
    else {
        return Some("Unknown deserialize spec".to_string());
    };
    let info = match rt.object_get(spec, "deserializeInfo") {
        Value::String(value) => value.as_str().to_string(),
        _ => return Some("Unknown deserialize spec".to_string()),
    };
    if info.starts_with("net:") {
        Some(format!("Unknown deserialize spec {info}"))
    } else {
        Some(format!("Missing internal module {info}"))
    }
}

fn function_clone_display(rt: &mut Runtime, value: &Value) -> String {
    let Value::Object(function_ctor) = rt.global_get("Function") else {
        return "function () { [native code] }".into();
    };
    let Value::Object(prototype) = rt.object_get(function_ctor, "prototype") else {
        return "function () { [native code] }".into();
    };
    let to_string = rt.object_get(prototype, "toString");
    match rt.call_function(to_string, value.clone(), Vec::new()) {
        Ok(Value::String(source)) => source.as_str().to_string(),
        _ => "function () { [native code] }".into(),
    }
}

fn restore_same_agent_message_ports(
    rt: &mut Runtime,
    value: Value,
    routes: &[SameAgentTransferredPort],
    file_routes: &[SameAgentTransferredFileHandle],
    abort_signal_routes: &[SameAgentTransferredAbortSignal],
) -> Value {
    let Value::Object(id) = value else {
        return value;
    };
    if let Value::Number(marker) =
        rt.object_get(id, "__cruft_same_agent_transferred_message_port__")
    {
        if let Some(route) = routes.iter().find(|route| route.marker == marker as u64) {
            return Value::Object(route.received);
        }
    }
    if let Value::Number(marker) = rt.object_get(id, "__cruft_same_agent_transferred_file_handle__")
    {
        if let Some(route) = file_routes
            .iter()
            .find(|route| route.marker == marker as u64)
        {
            return Value::Object(route.received);
        }
    }
    if let Value::Number(marker) =
        rt.object_get(id, "__cruft_same_agent_transferred_abort_signal__")
    {
        if let Some(route) = abort_signal_routes
            .iter()
            .find(|route| route.marker == marker as u64)
        {
            return Value::Object(route.received);
        }
    }
    if rt.array_buffers.contains_key(&id) || rt.typed_array_views.contains_key(&id) {
        return Value::Object(id);
    }
    for key in rt.ordinary_own_enumerable_string_keys(id) {
        let child = rt.object_get(id, &key);
        let restored =
            restore_same_agent_message_ports(rt, child, routes, file_routes, abort_signal_routes);
        rt.object_set(id, key.into(), restored);
    }
    Value::Object(id)
}

fn transfer_without_message_ports(rt: &mut Runtime, transfer: Option<Value>) -> Option<Value> {
    let Value::Object(list) = transfer.clone()? else {
        return transfer;
    };
    let (container, source) = if let Value::Object(source) = rt.object_get(list, "transfer") {
        (Some(list), source)
    } else {
        (None, list)
    };
    let filtered = rt.alloc_object(Object::new_array());
    let mut length = 0;
    for index in 0..rt.array_length(source) {
        let value = rt.object_get(source, &index.to_string());
        if let Value::Object(id) = value {
            if matches!(
                rt.object_get(id, "__worker_message_port__"),
                Value::Boolean(true)
            ) || matches!(
                rt.object_get(id, "__cruft_file_handle__"),
                Value::Boolean(true)
            ) || matches!(
                rt.object_get(id, "__cruft_transferable__"),
                Value::Boolean(true)
            ) {
                continue;
            }
        }
        rt.object_set(filtered, length.to_string(), value);
        length += 1;
    }
    rt.object_set(filtered, "length".into(), Value::Number(length as f64));
    if let Some(container) = container {
        let options = new_object(rt);
        rt.object_set(options, "transfer".into(), Value::Object(filtered));
        Some(Value::Object(options))
    } else {
        Some(Value::Object(filtered))
    }
}

fn message_port_has_observer(rt: &mut Runtime, port: ObjectRef) -> bool {

    if rt.obj(port).has_own_str("onmessage") && rt.is_callable(&rt.object_get(port, "onmessage")) {
        return true;
    }
    let Value::Object(listeners) = rt.object_get(port, "__listeners") else {
        return false;
    };
    match rt.object_get(listeners, "message") {
        Value::Undefined => false,
        Value::Object(id) if rt.array_length(id) == 0 => rt.is_callable(&Value::Object(id)),
        _ => true,
    }
}

fn message_port_has_error_observer(rt: &mut Runtime, port: ObjectRef) -> bool {
    if rt.obj(port).has_own_str("onmessageerror")
        && rt.is_callable(&rt.object_get(port, "onmessageerror"))
    {
        return true;
    }
    let Value::Object(listeners) = rt.object_get(port, "__listeners") else {
        return false;
    };
    !matches!(rt.object_get(listeners, "messageerror"), Value::Undefined)
}

fn enqueue_message_port_delivery(rt: &mut Runtime, peer: ObjectRef) {
    if matches!(
        rt.object_get(peer, "__cruft_message_port_delivery_pending__"),
        Value::Boolean(true)
    ) {
        return;
    }
    rt.set_engine_sentinel(
        peer,
        "__cruft_message_port_delivery_pending__",
        Value::Boolean(true),
    );
    rt.enqueue_host_phase_rooted(
        HostEnqueuePhase::MessageDeliveryMacrotask,
        "MessagePort message",
        vec![peer],
        move |rt| {
            rt.set_engine_sentinel(
                peer,
                "__cruft_message_port_delivery_pending__",
                Value::Boolean(false),
            );
            let target_realm =
                CONTEXT_MOVED_PORT_REALMS.with(|realms| realms.borrow().get(&peer).copied());
            let result = if let Some(target_realm) = target_realm {
                let prior = rt.enter_realm(target_realm);
                let result = deliver_message_port(rt, peer);
                rt.exit_realm(prior);
                result
            } else {
                deliver_message_port(rt, peer)
            };
            if result.is_ok()
                && matches!(rt.object_get(peer, "__msg_queue"), Value::Object(queue) if rt.array_length(queue) > 0)
                && (message_port_has_observer(rt, peer) || message_port_has_error_observer(rt, peer))
            {
                enqueue_message_port_delivery(rt, peer);
            }
            result
        },
    );
}

fn enqueue_transferred_port_message(rt: &mut Runtime, peer: ObjectRef, msg: Value) {
    let queue = match rt.object_get(peer, "__msg_queue") {
        Value::Object(queue) => queue,
        _ => {
            let queue = new_object(rt);
            rt.object_set(queue, "length".into(), Value::Number(0.0));
            rt.object_set(peer, "__msg_queue".into(), Value::Object(queue));
            queue
        }
    };
    let len = rt.array_length(queue);
    rt.object_set(queue, len.to_string(), msg);
    rt.object_set(queue, "length".into(), Value::Number((len + 1) as f64));
    let ports_queue = match rt.object_get(peer, "__msg_ports_queue") {
        Value::Object(queue) => queue,
        _ => {
            let queue = rt.alloc_object(Object::new_array());
            rt.object_set(queue, "length".into(), Value::Number(0.0));
            rt.object_set(peer, "__msg_ports_queue".into(), Value::Object(queue));
            queue
        }
    };
    let ports_len = rt.array_length(ports_queue);
    let ports = rt.alloc_object(Object::new_array());
    rt.object_set(ports, "length".into(), Value::Number(0.0));
    rt.object_set(ports_queue, ports_len.to_string(), Value::Object(ports));
    rt.object_set(
        ports_queue,
        "length".into(),
        Value::Number((ports_len + 1) as f64),
    );
    enqueue_message_port_delivery(rt, peer);
}

fn deliver_message_port(rt: &mut Runtime, peer: ObjectRef) -> Result<(), RuntimeError> {
    let delivery_t0 = message_port_delivery_phase_counters_enabled().then(Instant::now);
    if matches!(
        rt.object_get(peer, "__cruft_message_port_closed__"),
        Value::Boolean(true)
    ) {

        let remaining = match rt.object_get(peer, "__cruft_message_port_close_queue_remaining__") {
            Value::Number(n) if n > 0.0 => n,
            _ => return Ok(()),
        };
        rt.set_engine_sentinel(
            peer,
            "__cruft_message_port_close_queue_remaining__",
            Value::Number(remaining - 1.0),
        );
    }

    let Value::Object(q) = rt.object_get(peer, "__msg_queue") else {
        return Ok(());
    };
    let len = rt.array_length(q);
    if len == 0 {
        return Ok(());
    }
    let msg = rt.object_get(q, "0");
    let is_deserialize_error = matches!(
        &msg,
        Value::Object(marker)
            if matches!(rt.object_get(*marker, "__cruft_transfer_deserialize_error__"), Value::String(_))
    );
    let is_context_error = matches!(
        rt.object_get(peer, "__cruft_message_port_context_moved"),
        Value::Boolean(true)
    ) && message_has_context_unavailable_resource(rt, &msg);
    let has_observer = if is_deserialize_error || is_context_error {
        message_port_has_error_observer(rt, peer)
    } else {
        message_port_has_observer(rt, peer)
    };
    if !has_observer {
        return Ok(());
    }
    for i in 1..len {
        let v = rt.object_get(q, &i.to_string());
        rt.object_set(q, (i - 1).to_string(), v);
    }
    rt.object_set(q, "length".into(), Value::Number((len - 1) as f64));
    if let Value::Object(marker) = msg {
        if let Value::String(message) =
            rt.object_get(marker, "__cruft_transfer_deserialize_error__")
        {
            let error = new_object(rt);
            rt.object_set(error, "message".into(), Value::String(message));
            crate::net::net_emit_result(rt, peer, "messageerror", vec![Value::Object(error)])?;
            return Ok(());
        }
    }
    if matches!(
        rt.object_get(peer, "__cruft_message_port_context_moved"),
        Value::Boolean(true)
    ) && is_context_error
    {
        let error = new_object(rt);
        rt.object_set(
            error,
            "code".into(),
            Value::String(Rc::new(JsString::from(
                "ERR_MESSAGE_TARGET_CONTEXT_UNAVAILABLE",
            ))),
        );
        crate::net::net_emit_result(rt, peer, "messageerror", vec![Value::Object(error)])?;
        let onmessageerror = rt.object_get(peer, "onmessageerror");
        if rt.is_callable(&onmessageerror) {
            let event = new_object(rt);
            rt.object_set(event, "data".into(), Value::Object(error));
            let _ = rt.call_function(
                onmessageerror,
                Value::Object(peer),
                vec![Value::Object(event)],
            );
        }
        return Ok(());
    }
    let ports = match rt.object_get(peer, "__msg_ports_queue") {
        Value::Object(q) if rt.array_length(q) > 0 => {
            let ports = rt.object_get(q, "0");
            let ports_len = rt.array_length(q);
            for i in 1..ports_len {
                let v = rt.object_get(q, &i.to_string());
                rt.object_set(q, (i - 1).to_string(), v);
            }
            rt.object_set(q, "length".into(), Value::Number((ports_len - 1) as f64));
            ports
        }
        _ => {
            let ports = rt.alloc_object(Object::new_array());
            rt.object_set(ports, "length".into(), Value::Number(0.0));
            Value::Object(ports)
        }
    };
    if matches!(
        rt.object_get(peer, "__cruft_message_port_context_moved"),
        Value::Boolean(true)
    ) {
        let mut seen = std::collections::HashSet::new();
        project_message_graph_to_current_realm(rt, &msg, &mut seen);
        project_message_graph_to_current_realm(rt, &ports, &mut seen);
    }

    if let Value::Object(blob) = &msg {
        if rt.obj(*blob).has_own_str("__blob_bytes")
            && rt.obj(*blob).has_own_str("__blob_type")
            && rt.obj(*blob).has_own_str("__blob_chunks")
        {
            if let Value::Object(ctor) = rt.global_get("Blob") {
                if let Value::Object(proto) = rt.object_get(ctor, "prototype") {
                    rt.set_object_prototype_internal(*blob, Some(proto));
                }
            }
        }
    }
    rt.object_set(peer, "__current_message_ports".into(), ports.clone());
    let pre_emit_ns = delivery_t0
        .map(|t0| t0.elapsed().as_nanos().min(u64::MAX as u128) as u64)
        .unwrap_or(0);
    let emit_t0 = delivery_t0.map(|_| Instant::now());
    crate::net::net_emit_result(rt, peer, "message", vec![msg.clone()])?;
    let emit_ns = emit_t0
        .map(|t0| t0.elapsed().as_nanos().min(u64::MAX as u128) as u64)
        .unwrap_or(0);
    rt.object_set(peer, "__current_message_ports".into(), Value::Undefined);
    let onmessage = rt.object_get(peer, "onmessage");
    if rt.is_callable(&onmessage) {
        let event = new_object(rt);
        rt.object_set(
            event,
            "type".into(),
            Value::String(Rc::new(JsString::from("message"))),
        );
        rt.object_set(event, "data".into(), msg);
        rt.object_set(event, "target".into(), Value::Object(peer));
        rt.object_set(event, "ports".into(), ports);
        let _ = rt.call_function(onmessage, Value::Object(peer), vec![Value::Object(event)]);
    }
    if let Some(t0) = delivery_t0 {
        let total_ns = t0.elapsed().as_nanos().min(u64::MAX as u128) as u64;
        record_message_port_delivery_phase(pre_emit_ns, emit_ns, total_ns);
    }
    Ok(())
}

pub(crate) fn deliver_message_port_after_listener_registration(
    rt: &mut Runtime,
    peer: ObjectRef,
) -> Result<(), RuntimeError> {
    deliver_message_port(rt, peer)
}

fn project_message_graph_to_current_realm(
    rt: &mut Runtime,
    value: &Value,
    seen: &mut std::collections::HashSet<ObjectRef>,
) {
    let Value::Object(id) = value else {
        return;
    };
    if !seen.insert(*id) {
        return;
    }
    let is_ordinary = matches!(rt.obj(*id).internal_kind, InternalKind::Ordinary);
    let is_array = matches!(rt.obj(*id).internal_kind, InternalKind::Array);

    let is_blob = matches!(rt.object_get(*id, "__blob_bytes"), Value::String(_));
    if is_blob {
        if let Value::Object(ctor) = rt.global_get("Blob") {
            if let Value::Object(prototype) = rt.object_get(ctor, "prototype") {
                rt.set_object_prototype_internal(*id, Some(prototype));
            }
        }
    } else if is_ordinary {
        if let Some(prototype) = rt.realms[rt.current_realm].object_prototype {
            rt.set_object_prototype_internal(*id, Some(prototype));
        }
    } else if is_array {
        if let Some(prototype) = rt.realms[rt.current_realm].array_prototype {
            rt.set_object_prototype_internal(*id, Some(prototype));
        }
    }
    for key in rt.ordinary_own_enumerable_string_keys(*id) {
        let child = rt.object_get(*id, &key);
        project_message_graph_to_current_realm(rt, &child, seen);
    }
}

fn message_has_context_unavailable_resource(rt: &mut Runtime, value: &Value) -> bool {
    let Value::Object(id) = value else {
        return false;
    };

    if matches!(
        rt.object_get(*id, "__cruft_file_handle__"),
        Value::Boolean(true)
    ) || is_key_object(rt, *id)
        || !matches!(
            rusty_js_runtime::crypto_key_slot(rt, *id, "material"),
            Value::Undefined
        )
    {
        return true;
    }
    rt.ordinary_own_enumerable_string_keys(*id)
        .into_iter()
        .any(|key| message_has_context_unavailable_resource(rt, &rt.object_get(*id, &key)))
}

fn make_port(rt: &mut Runtime, prototype: Option<ObjectRef>) -> ObjectRef {
    let port = new_object(rt);
    rt.set_engine_sentinel(port, "__worker_message_port__", Value::Boolean(true));
    install_emitter(rt, port);
    if let Some(prototype) = prototype {

        rt.obj_mut(prototype).proto = rt.obj(port).proto;
        rt.obj_mut(port).proto = Some(prototype);
    }
    for method_name in ["on", "addListener", "once"] {
        let emitter_method = rt.object_get(port, method_name);
        let is_once_method = method_name == "once";
        let adapter_root_target = emitter_method.clone();
        let adapter = move |rt: &mut Runtime, args: &[Value]| {
            let this = match rt.current_this() {
                Value::Object(port) => port,
                _ => return Ok(Value::Undefined),
            };
            let is_message =
                matches!(args.first(), Some(Value::String(name)) if name.as_str() == "message");
            let profile = is_once_method && message_port_once_phase_counters_enabled();
            let total_t0 = profile.then(std::time::Instant::now);
            let forward_t0 = total_t0;
            let result = if is_once_method {

                crate::events::event_emitter_once_listener(
                    rt,
                    this,
                    args.first().cloned().unwrap_or(Value::Undefined),
                    args.get(1).cloned().unwrap_or(Value::Undefined),
                )
            } else {
                rt.call_function(emitter_method.clone(), Value::Object(this), args.to_vec())
            }?;

            rt.set_engine_sentinel(this, "__cruft_message_port_refed", Value::Boolean(true));
            if let Some(t0) = forward_t0 {
                record_message_port_once_phase("forward", t0.elapsed().as_nanos() as u64);
            }
            let delivery_t0 = profile.then(std::time::Instant::now);
            if is_message {

                deliver_message_port(rt, this)?;
            }
            if let Some(t0) = delivery_t0 {
                record_message_port_once_phase("delivery", t0.elapsed().as_nanos() as u64);
            }
            if let Some(t0) = total_t0 {
                record_message_port_once_phase("total", t0.elapsed().as_nanos() as u64);
            }
            Ok(result)
        };
        if is_once_method {

            let roots = match adapter_root_target {
                Value::Object(method) => vec![method],
                _ => Vec::new(),
            };
            let adapter = make_callable_rooted(rt, method_name, roots, adapter);
            rt.object_set(port, method_name.into(), Value::Object(adapter));
        } else {
            register_method(rt, port, method_name, adapter);
        }
    }
    register_method(rt, port, "addEventListener", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(port) => port,
            _ => return Ok(Value::Undefined),
        };
        let event = args
            .first()
            .map(|value| {
                rusty_js_runtime::abstract_ops::to_string(value)
                    .as_str()
                    .to_string()
            })
            .unwrap_or_default();
        let listener = args.get(1).cloned().unwrap_or(Value::Undefined);
        if !rt.is_callable(&listener) {
            return Ok(Value::Undefined);
        }
        let event_for_listener = event.clone();
        let listener_for_event = listener.clone();
        let roots = match &listener {
            Value::Object(id) => vec![*id],
            _ => Vec::new(),
        };
        let wrapped = make_callable_rooted(
            rt,
            "MessagePort.addEventListener",
            roots,
            move |rt, values| {
                let event_object = new_object(rt);
                rt.object_set(
                    event_object,
                    "type".into(),
                    Value::String(Rc::new(JsString::from(event_for_listener.clone()))),
                );
                if event_for_listener == "message" {
                    rt.object_set(
                        event_object,
                        "data".into(),
                        values.first().cloned().unwrap_or(Value::Undefined),
                    );
                    let ports = match rt.object_get(this, "__current_message_ports") {
                        Value::Object(ports) => Value::Object(ports),
                        _ => {
                            let ports = rt.alloc_object(Object::new_array());
                            rt.object_set(ports, "length".into(), Value::Number(0.0));
                            Value::Object(ports)
                        }
                    };
                    rt.object_set(event_object, "ports".into(), ports);
                } else {
                    rt.object_set(
                        event_object,
                        "detail".into(),
                        values.first().cloned().unwrap_or(Value::Undefined),
                    );
                }
                let _ = rt.call_function(
                    listener_for_event.clone(),
                    Value::Object(this),
                    vec![Value::Object(event_object)],
                );
                Ok(Value::Undefined)
            },
        );
        let on = rt.object_get(this, "on");
        if rt.is_callable(&on) {
            let _ = rt.call_function(
                on,
                Value::Object(this),
                vec![
                    Value::String(Rc::new(JsString::from(event))),
                    Value::Object(wrapped),
                ],
            );
        }
        Ok(Value::Undefined)
    });
    register_method(rt, port, "removeEventListener", |rt, _args| {
        Ok(Value::Undefined)
    });
    register_method(rt, port, "postMessage", |rt, args| {
        if let Some(Value::Object(list_id)) = args.get(1) {
            for key in rt.ordinary_own_enumerable_string_keys(*list_id) {
                let item = rt.object_get(*list_id, &key);
                if let Value::Object(item_id) = item {
                    if rt.obj(item_id).has_own_str("__cruft_untransferable") {
                        return Err(data_clone_error(
                            rt,
                            "MessagePort.postMessage: value is marked as untransferable",
                        ));
                    }
                    if rt
                        .array_buffers
                        .get(&item_id)
                        .map(|buf| buf.untransferable)
                        .unwrap_or(false)
                    {
                        return Err(data_clone_error(
                            rt,
                            "MessagePort.postMessage: ArrayBuffer is marked as untransferable",
                        ));
                    }
                }
            }
        }
        let this = match rt.current_this() {
            Value::Object(t) => t,
            _ => return Ok(Value::Undefined),
        };
        let msg = args.first().cloned().unwrap_or(Value::Undefined);

        if let Value::Object(id) = &msg {
            if !rt.array_buffers.contains_key(id) && rt.obj(*id).has_own_str("__cruft_uncloneable")
            {
                return Err(data_clone_error(
                    rt,
                    "Cannot clone object of unsupported type.",
                ));
            }
        }

        let listed = port_transfer_list_objects(rt, args.get(1));
        validate_message_port_transfer_list(rt, &listed)?;
        if listed.contains(&this) {
            return Err(data_clone_error(rt, "Transfer list contains source port"));
        }
        if forward_to_cross_agent_peer(rt, this, &msg)? {
            return Ok(Value::Undefined);
        }
        let Some(peer) = message_port_peer(rt, this) else {
            return Ok(Value::Undefined);
        };

        if matches!(
            rt.object_get(peer, "__cruft_message_port_closed__"),
            Value::Boolean(true)
        ) {
            return Ok(Value::Undefined);
        }

        let msg = msg;

        if let Value::Object(id) = &msg {
            if !rt.array_buffers.contains_key(id) && rt.obj(*id).has_own_str("__cruft_uncloneable")
            {
                return Err(data_clone_error(
                    rt,
                    "Cannot clone object of unsupported type.",
                ));
            }
        }
        if listed.contains(&peer) {

            let mut transferred_ports = Vec::new();
            let mut transferred_file_handles = Vec::new();
            let mut transferred_abort_signals = Vec::new();
            let lowered = lower_same_agent_message_ports(
                rt,
                &msg,
                &listed,
                &mut transferred_ports,
                &mut transferred_file_handles,
                &mut transferred_abort_signals,
            )?;
            let transfer = transfer_without_message_ports(rt, args.get(1).cloned());
            let _ = post_message_clone_with_optional_transfer(rt, &lowered, transfer)?;
            rt.set_engine_sentinel(this, "__peer", Value::Undefined);
            rt.set_engine_sentinel(peer, "__peer", Value::Undefined);
            if let Value::Object(process) = rt.global_get("process") {
                let emit_warning = rt.object_get(process, "emitWarning");
                if rt.is_callable(&emit_warning) {
                    let _ = rt.call_function(
                        emit_warning,
                        Value::Object(process),
                        vec![Value::String(Rc::new(JsString::from(
                            "The target port was posted to itself, and the communication channel was lost",
                        )))],
                    );
                }
            }
            return Ok(Value::Undefined);
        }
        let mut transferred_ports = Vec::new();
        let mut transferred_file_handles = Vec::new();
        let mut transferred_abort_signals = Vec::new();
        let lowered = lower_same_agent_message_ports(
            rt,
            &msg,
            &listed,
            &mut transferred_ports,
            &mut transferred_file_handles,
            &mut transferred_abort_signals,
        )?;
        let listed_file_handle = listed.iter().any(|id| {
            matches!(
                rt.object_get(*id, "__cruft_file_handle__"),
                Value::Boolean(true)
            )
        });
        let listed_transferable = listed.iter().any(|id| {
            matches!(
                rt.object_get(*id, "__cruft_transferable__"),
                Value::Boolean(true)
            )
        });
        let clone_transfer = if transferred_ports.is_empty()
            && transferred_file_handles.is_empty()
            && transferred_abort_signals.is_empty()
            && !listed_file_handle
            && !listed_transferable
        {
            args.get(1).cloned()
        } else {
            transfer_without_message_ports(rt, args.get(1).cloned())
        };
        let cloned = match &msg {
            Value::Object(id) if rt.obj(*id).has_own_str("__block_list") => msg.clone(),

            _ => post_message_clone_with_optional_transfer(rt, &lowered, clone_transfer)?,
        };
        let cloned = restore_same_agent_message_ports(
            rt,
            cloned,
            &transferred_ports,
            &transferred_file_handles,
            &transferred_abort_signals,
        );

        let receiver_realm = CONTEXT_MOVED_PORT_REALMS
            .with(|realms| realms.borrow().get(&peer).copied())
            .unwrap_or(0);
        if receiver_realm != rt.current_realm {
            let prior_realm = rt.enter_realm(receiver_realm);
            let mut seen = std::collections::HashSet::new();
            project_message_graph_to_current_realm(rt, &cloned, &mut seen);
            rt.exit_realm(prior_realm);
        }
        if matches!(
            rt.object_get(peer, "__cruft_message_port_context_moved"),
            Value::Boolean(true)
        ) {
            for route in &transferred_ports {
                rt.set_object_prototype_internal(route.received, None);
            }
        }

        let queue = match rt.object_get(peer, "__msg_queue") {
            Value::Object(q) => q,
            _ => {
                let q = new_object(rt);
                rt.object_set(q, "length".into(), Value::Number(0.0));
                rt.object_set(peer, "__msg_queue".into(), Value::Object(q));
                q
            }
        };
        let qlen = rt.array_length(queue);
        rt.object_set(queue, qlen.to_string(), cloned);
        rt.object_set(queue, "length".into(), Value::Number((qlen + 1) as f64));
        let ports_queue = match rt.object_get(peer, "__msg_ports_queue") {
            Value::Object(q) => q,
            _ => {
                let q = rt.alloc_object(Object::new_array());
                rt.object_set(q, "length".into(), Value::Number(0.0));
                rt.object_set(peer, "__msg_ports_queue".into(), Value::Object(q));
                q
            }
        };
        let ports = rt.alloc_object(Object::new_array());
        for (index, route) in transferred_ports.iter().enumerate() {
            rt.object_set(ports, index.to_string(), Value::Object(route.received));
        }
        rt.object_set(
            ports,
            "length".into(),
            Value::Number(transferred_ports.len() as f64),
        );
        rt.object_set(ports_queue, qlen.to_string(), Value::Object(ports));
        rt.object_set(
            ports_queue,
            "length".into(),
            Value::Number((qlen + 1) as f64),
        );
        enqueue_message_port_delivery(rt, peer);
        Ok(Value::Undefined)
    });
    for noop in ["start"] {
        register_method(rt, port, noop, |rt, _a| Ok(rt.current_this()));
    }
    for (name, refed) in [("ref", true), ("unref", false)] {
        register_method(rt, port, name, move |rt, _args| {
            let this = rt.current_this();
            if let Value::Object(port) = this {
                rt.set_engine_sentinel(port, "__cruft_message_port_refed", Value::Boolean(refed));
            }
            Ok(this)
        });
    }
    register_method(rt, port, "hasRef", |rt, _args| {
        Ok(match rt.current_this() {
            Value::Object(port) => match rt.object_get(port, "__cruft_message_port_refed") {
                Value::Boolean(refed) => Value::Boolean(refed),
                _ => Value::Boolean(false),
            },
            _ => Value::Boolean(false),
        })
    });
    register_method(rt, port, "close", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(port) => port,
            _ => return Ok(Value::Undefined),
        };
        if matches!(
            rt.object_get(this, "__cruft_message_port_closed__"),
            Value::Boolean(true)
        ) {
            if let Some(callback) = args.first().filter(|value| rt.is_callable(value)).cloned() {
                let roots = match &callback {
                    Value::Object(id) => vec![this, *id],
                    _ => vec![this],
                };
                rt.enqueue_host_phase_rooted(
                    HostEnqueuePhase::HostCompletionMacrotask,
                    "MessagePort close callback",
                    roots,
                    move |rt| {
                        let _ = rt.call_function(callback, Value::Undefined, Vec::new());
                        Ok(())
                    },
                );
            }
            return Ok(Value::Object(this));
        }
        rt.set_engine_sentinel(this, "__cruft_message_port_closed__", Value::Boolean(true));
        let queued_at_close = match rt.object_get(this, "__msg_queue") {
            Value::Object(queue) => rt.array_length(queue),
            _ => 0,
        };
        rt.set_engine_sentinel(
            this,
            "__cruft_message_port_close_queue_remaining__",
            Value::Number(queued_at_close as f64),
        );
        let peer = message_port_peer(rt, this);
        if let Some(peer) = peer {
            if !matches!(
                rt.object_get(peer, "__cruft_message_port_closed__"),
                Value::Boolean(true)
            ) {
                rt.set_engine_sentinel(peer, "__cruft_message_port_closed__", Value::Boolean(true));
                let queued_at_close = match rt.object_get(peer, "__msg_queue") {
                    Value::Object(queue) => rt.array_length(queue),
                    _ => 0,
                };
                rt.set_engine_sentinel(
                    peer,
                    "__cruft_message_port_close_queue_remaining__",
                    Value::Number(queued_at_close as f64),
                );
            }
        }
        let callback = args.first().filter(|value| rt.is_callable(value)).cloned();
        let mut roots = vec![this];
        if let Some(peer) = peer {
            roots.push(peer);
        }
        if let Some(Value::Object(id)) = &callback {
            roots.push(*id);
        }
        rt.enqueue_host_phase_rooted(
            HostEnqueuePhase::HostCompletionMacrotask,
            "MessagePort close",
            roots,
            move |rt| {
                rt.set_engine_sentinel(this, "__cruft_message_port_refed", Value::Boolean(false));
                if let Some(peer) = peer {
                    rt.set_engine_sentinel(
                        peer,
                        "__cruft_message_port_refed",
                        Value::Boolean(false),
                    );
                }
                net_emit(rt, this, "close", Vec::new());
                if let Some(peer) = peer {
                    net_emit(rt, peer, "close", Vec::new());
                }
                if let Some(callback) = callback {
                    let _ = rt.call_function(callback, Value::Undefined, Vec::new());
                }
                Ok(())
            },
        );
        Ok(Value::Object(this))
    });

    if let Ok(Value::Symbol(symbol)) = rt.symbol_for_via(&[Value::String(Rc::new(JsString::from(
        "nodejs.util.inspect.custom",
    )))]) {
        let inspect = make_callable(rt, "MessagePortInspect", |rt, _args| {
            let active = !matches!(
                rt.current_this(),
                Value::Object(port)
                    if matches!(
                        rt.object_get(port, "__cruft_message_port_closed__"),
                        Value::Boolean(true)
                    )
            );
            Ok(Value::String(Rc::new(JsString::from(format!(
                "MessagePort [EventTarget] {{ active: {active}, refed: false }}"
            )))))
        });
        rt.obj_mut(port).dict_mut().insert(
            PropertyKey::Symbol(symbol),
            PropertyDescriptor {
                value: Value::Object(inspect),
                writable: true,
                enumerable: false,
                configurable: true,
                getter: None,
                setter: None,
            },
        );
    }
    let _ =
        crate::node_stubs::async_hooks_emit_init_for_global(rt, "MESSAGEPORT", Value::Object(port));
    port
}

pub fn move_message_port_to_context(
    rt: &mut Runtime,
    port: ObjectRef,
    target_realm: usize,
) -> Option<ObjectRef> {
    if !matches!(
        rt.object_get(port, "__worker_message_port__"),
        Value::Boolean(true)
    ) {
        return None;
    }
    let Some(peer) = message_port_peer(rt, port) else {
        return None;
    };

    let prior_realm = rt.enter_realm(target_realm);
    let moved = make_port(rt, None);
    let post_message = rt.object_get(moved, "postMessage");
    let moved_for_post = moved;
    let post_message_contextual = make_callable(rt, "postMessage", move |rt, args| {
        let prior = rt.enter_realm(target_realm);
        let result = rt.call_function(
            post_message.clone(),
            Value::Object(moved_for_post),
            args.to_vec(),
        );
        rt.exit_realm(prior);
        result
    });
    rt.object_set(
        moved,
        "postMessage".into(),
        Value::Object(post_message_contextual),
    );
    if let Some(Value::Object(object_ctor)) = rt.realms[target_realm]
        .globals_overrides
        .get("Object")
        .cloned()
    {
        if let Value::Object(object_prototype) = rt.object_get(object_ctor, "prototype") {
            rt.obj_mut(moved).proto = Some(object_prototype);
        }
    }

    let constructor = make_callable(rt, "MessagePort", |_rt, _args| Ok(Value::Undefined));
    if let Some(function_prototype) = rt.realms[target_realm].function_prototype {
        rt.obj_mut(constructor).proto = Some(function_prototype);
    }
    rt.object_set(moved, "constructor".into(), Value::Object(constructor));
    rt.exit_realm(prior_realm);
    CONTEXT_MOVED_PORT_PEERS.with(|peers| {
        peers.borrow_mut().insert(moved, peer);
    });
    CONTEXT_MOVED_PORT_REALMS.with(|realms| {
        realms.borrow_mut().insert(moved, target_realm);
    });
    rt.set_engine_sentinel(peer, "__peer", Value::Object(moved));
    rt.set_engine_sentinel(port, "__peer", Value::Undefined);
    rt.set_engine_sentinel(
        moved,
        "__cruft_message_port_context_moved",
        Value::Boolean(true),
    );
    Some(moved)
}

fn make_transferred_port(
    rt: &mut Runtime,
    route_id: u64,
    outbound: Sender<InProcessWorkerOutbound>,
    wake: Arc<(Mutex<u64>, Condvar)>,
) -> ObjectRef {
    let port = new_object(rt);
    rt.set_engine_sentinel(port, "__worker_message_port__", Value::Boolean(true));
    install_emitter(rt, port);
    let message_port_proto = match crate::node_stubs::worker_namespace(rt) {
        Value::Object(namespace) => match rt.object_get(namespace, "MessagePort") {
            Value::Object(constructor) => match rt.object_get(constructor, "prototype") {
                Value::Object(prototype) => Some(prototype),
                _ => None,
            },
            _ => None,
        },
        _ => None,
    };
    if let Some(prototype) = message_port_proto {
        rt.obj_mut(prototype).proto = rt.obj(port).proto;
        rt.obj_mut(port).proto = Some(prototype);
    }
    let close_outbound = outbound.clone();
    let close_wake = wake.clone();
    register_method(rt, port, "postMessage", move |rt, args| {
        let msg = args.first().cloned().unwrap_or(Value::Undefined);
        let cloned = post_message_clone_with_optional_transfer(rt, &msg, args.get(1).cloned())?;
        let sent = outbound
            .send(InProcessWorkerOutbound::TransferredPortMessage(
                route_id,
                send_ir_from_value(rt, &cloned)?,
            ))
            .is_ok();
        if sent {
            notify_agent_wake(&wake);
        }
        Ok(Value::Undefined)
    });
    register_method(rt, port, "close", move |rt, _args| {
        let this = match rt.current_this() {
            Value::Object(port) => port,
            _ => return Ok(Value::Undefined),
        };
        if matches!(
            rt.object_get(this, "__cruft_message_port_closed__"),
            Value::Boolean(true)
        ) {
            return Ok(Value::Undefined);
        }
        rt.set_engine_sentinel(this, "__cruft_message_port_closed__", Value::Boolean(true));
        if close_outbound
            .send(InProcessWorkerOutbound::TransferredPortClose(route_id))
            .is_ok()
        {
            notify_agent_wake(&close_wake);
        }
        Ok(Value::Undefined)
    });
    for noop in ["start", "ref", "unref"] {
        register_method(rt, port, noop, |rt, _a| Ok(rt.current_this()));
    }
    port
}

pub fn make_message_channel(rt: &mut Runtime, prototype: Option<ObjectRef>) -> ObjectRef {
    let chan = new_object(rt);
    rt.object_set(
        chan,
        "__worker_message_channel__".into(),
        Value::Boolean(true),
    );
    let port1 = make_port(rt, prototype);
    let port2 = make_port(rt, prototype);
    rt.set_engine_sentinel(port1, "__peer", Value::Object(port2));
    rt.set_engine_sentinel(port2, "__peer", Value::Object(port1));
    rt.object_set(chan, "port1".into(), Value::Object(port1));
    rt.object_set(chan, "port2".into(), Value::Object(port2));
    chan
}

#[cfg(test)]
mod tests {
    use super::{
        harvest, notify_agent_wake, poll_io, send_ir_from_value, spawn_reader, value_from_send_ir,
        wrap_inprocess_worker_cjs_entry, InProcessWorker, IpcChannel, IpcSerialization, CHANNELS,
        INPROCESS_WORKERS,
    };
    use rusty_js_runtime::{send_ir::SendIr, AgentId, Object, Runtime, Value};
    use std::collections::{HashMap, VecDeque};
    use std::io::Write;
    use std::net::{TcpListener, TcpStream};
    use std::sync::atomic::{AtomicBool, AtomicI32};
    use std::sync::{mpsc, Arc, Mutex};
    use std::time::{Duration, Instant};

    static HEAVY_WORKER_TEST_LOCK: Mutex<()> = Mutex::new(());
    fn heavy_worker_test_guard() -> std::sync::MutexGuard<'static, ()> {
        HEAVY_WORKER_TEST_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    #[test]
    fn inprocess_commonjs_worker_receives_file_bindings() {
        let wrapped = wrap_inprocess_worker_cjs_entry(
            "postMessage([__filename, __dirname]);",
            "/tmp/worker.js",
        );

        assert!(wrapped.contains("const __filename = \"/tmp/worker.js\";"));
        assert!(wrapped.contains("const __dirname = \"/tmp\";"));
        assert!(wrapped.contains("function(exports, require, module, __filename, __dirname)"));
        assert!(wrapped.contains("module, __filename, __dirname);"));
    }

    fn pump_until<F: Fn(&mut Runtime) -> bool>(
        rt: &mut Runtime,
        timeout: Duration,
        done: F,
    ) -> bool {
        let deadline = Instant::now() + timeout;
        loop {
            let observed = rt.agent_wake_generation();
            let _ = super::poll_io(rt).expect("poll in-process worker");
            if done(rt) {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            let _ = rt.wait_agent_wake_timeout(observed, Duration::from_millis(5));
        }
    }

    #[test]
    fn cross_agent_structured_clone_transfers_between_two_live_agents() {
        use rusty_js_runtime::agent_scheduler::AgentScheduler;
        use rusty_js_runtime::send_ir::SendIrDisposition;
        use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
        let _serialize = heavy_worker_test_guard();

        let sched = AgentScheduler::global();
        let id_b = AgentId::from_raw(561);
        let got_x = Arc::new(AtomicI64::new(-1));
        let got_len = Arc::new(AtomicI64::new(-1));
        let got_first = Arc::new(AtomicI64::new(-1));
        let got_str_ok = Arc::new(AtomicBool::new(false));
        let done = Arc::new(AtomicBool::new(false));

        let done_b = done.clone();
        let tb = std::thread::spawn(move || {
            let mut rt_b = Runtime::new_with_agent_id(id_b);
            rt_b.install_intrinsics();
            assert!(AgentScheduler::global().register(rt_b.agent_handle()));
            rt_b.run_host_completions_until(
                |_rt| done_b.load(Ordering::SeqCst),
                Duration::from_secs(30),
            );
            AgentScheduler::global().deregister(id_b);
        });

        let deadline = Instant::now() + Duration::from_secs(5);
        while !sched.is_registered(id_b) && Instant::now() < deadline {
            std::thread::yield_now();
        }
        assert!(sched.is_registered(id_b), "agent B must come up");

        let mut rt_a = Runtime::new_with_agent_id(AgentId::from_raw(560));
        rt_a.install_intrinsics();
        rt_a.run_script(
            "globalThis.v = { x: 42, arr: [10, 20, 30], s: \"hi\" };",
            "file://cross-agent-clone-a",
        )
        .expect("build value on A");
        let ga = rt_a.global_object.unwrap();
        let v = rt_a.object_get(ga, "v");
        let ir = send_ir_from_value(&rt_a, &v).expect("lower A value to SendIr");
        assert_eq!(
            ir.disposition(),
            SendIrDisposition::Clone,
            "a plain object is a clone-disposition transfer"
        );

        let (gx, gl, gf, gs, dn) = (
            got_x.clone(),
            got_len.clone(),
            got_first.clone(),
            got_str_ok.clone(),
            done.clone(),
        );
        assert!(sched.post_completion(
            id_b,
            Box::new(move |rt_b: &mut Runtime| {
                let val = value_from_send_ir(rt_b, &ir).expect("rematerialize on B");
                if let Value::Object(o) = val {
                    if let Value::Number(n) = rt_b.object_get(o, "x") {
                        gx.store(n as i64, Ordering::SeqCst);
                    }
                    if let Value::Object(arr) = rt_b.object_get(o, "arr") {
                        if let Value::Number(n) = rt_b.object_get(arr, "length") {
                            gl.store(n as i64, Ordering::SeqCst);
                        }
                        if let Value::Number(n) = rt_b.object_get(arr, "0") {
                            gf.store(n as i64, Ordering::SeqCst);
                        }
                    }
                    if let Value::String(s) = rt_b.object_get(o, "s") {
                        gs.store(s.as_str() == "hi", Ordering::SeqCst);
                    }
                }
                dn.store(true, Ordering::SeqCst);
            }),
        ));

        tb.join().unwrap();

        assert_eq!(got_x.load(Ordering::SeqCst), 42, "B must see x=42");
        assert_eq!(got_len.load(Ordering::SeqCst), 3, "B must see arr.length=3");
        assert_eq!(got_first.load(Ordering::SeqCst), 10, "B must see arr[0]=10");
        assert!(got_str_ok.load(Ordering::SeqCst), "B must see s=\"hi\"");

        assert!(matches!(rt_a.object_get(ga, "v"), Value::Object(_)));
        assert!(matches!(
            {
                let ga = rt_a.global_object.unwrap();
                if let Value::Object(o) = rt_a.object_get(ga, "v") {
                    rt_a.object_get(o, "x")
                } else {
                    Value::Undefined
                }
            },
            Value::Number(n) if n == 42.0
        ));
    }

    #[test]
    fn cross_agent_transfer_arraybuffer_between_two_live_agents() {
        use rusty_js_runtime::agent_scheduler::AgentScheduler;
        use rusty_js_runtime::send_ir::SendIrDisposition;
        use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
        let _serialize = heavy_worker_test_guard();

        let sched = AgentScheduler::global();
        let id_b = AgentId::from_raw(563);
        let got_len = Arc::new(AtomicI64::new(-1));
        let got_first = Arc::new(AtomicI64::new(-1));
        let done = Arc::new(AtomicBool::new(false));

        let done_b = done.clone();
        let tb = std::thread::spawn(move || {
            let mut rt_b = Runtime::new_with_agent_id(id_b);
            rt_b.install_intrinsics();
            assert!(AgentScheduler::global().register(rt_b.agent_handle()));
            rt_b.run_host_completions_until(
                |_rt| done_b.load(Ordering::SeqCst),
                Duration::from_secs(30),
            );
            AgentScheduler::global().deregister(id_b);
        });

        let deadline = Instant::now() + Duration::from_secs(5);
        while !sched.is_registered(id_b) && Instant::now() < deadline {
            std::thread::yield_now();
        }
        assert!(sched.is_registered(id_b), "agent B must come up");

        let mut rt_a = Runtime::new_with_agent_id(AgentId::from_raw(562));
        rt_a.install_intrinsics();
        rt_a.run_script(
            "globalThis.ab = new ArrayBuffer(4); new Uint8Array(globalThis.ab)[0] = 42;",
            "file://cross-agent-transfer-a",
        )
        .expect("build ArrayBuffer on A");
        let ga = rt_a.global_object.unwrap();
        let ab = rt_a.object_get(ga, "ab");
        let ir = send_ir_from_value(&rt_a, &ab).expect("lower A ArrayBuffer to SendIr");
        assert_eq!(
            ir.disposition(),
            SendIrDisposition::Transfer,
            "an ArrayBuffer is a transfer-disposition value"
        );

        let (gl, gf, dn) = (got_len.clone(), got_first.clone(), done.clone());
        assert!(sched.post_completion(
            id_b,
            Box::new(move |rt_b: &mut Runtime| {
                let val = value_from_send_ir(rt_b, &ir).expect("rematerialize AB on B");
                let gb = rt_b.global_object.unwrap();
                rt_b.object_set(gb, "__ab".into(), val);

                let _ = rt_b.run_script(
                    "globalThis.__len = globalThis.__ab.byteLength; \
                     globalThis.__first = new Uint8Array(globalThis.__ab)[0];",
                    "file://cross-agent-transfer-b",
                );
                if let Value::Number(n) = rt_b.object_get(gb, "__len") {
                    gl.store(n as i64, Ordering::SeqCst);
                }
                if let Value::Number(n) = rt_b.object_get(gb, "__first") {
                    gf.store(n as i64, Ordering::SeqCst);
                }
                dn.store(true, Ordering::SeqCst);
            }),
        ));

        tb.join().unwrap();
        assert_eq!(got_len.load(Ordering::SeqCst), 4, "B must see byteLength=4");
        assert_eq!(
            got_first.load(Ordering::SeqCst),
            42,
            "B must see byte[0]=42"
        );
    }

    #[test]
    fn cross_agent_shared_backing_visible_across_two_live_agents() {
        use rusty_js_runtime::agent_scheduler::AgentScheduler;
        use rusty_js_runtime::send_ir::SendIrDisposition;
        use std::sync::atomic::{AtomicBool, Ordering};
        let _serialize = heavy_worker_test_guard();

        let sched = AgentScheduler::global();
        let id_b = AgentId::from_raw(565);
        let done = Arc::new(AtomicBool::new(false));

        let done_b = done.clone();
        let tb = std::thread::spawn(move || {
            let mut rt_b = Runtime::new_with_agent_id(id_b);
            rt_b.install_intrinsics();
            assert!(AgentScheduler::global().register(rt_b.agent_handle()));
            rt_b.run_host_completions_until(
                |_rt| done_b.load(Ordering::SeqCst),
                Duration::from_secs(30),
            );
            AgentScheduler::global().deregister(id_b);
        });

        let deadline = Instant::now() + Duration::from_secs(5);
        while !sched.is_registered(id_b) && Instant::now() < deadline {
            std::thread::yield_now();
        }
        assert!(sched.is_registered(id_b), "agent B must come up");

        let mut rt_a = Runtime::new_with_agent_id(AgentId::from_raw(564));
        rt_a.install_intrinsics();
        rt_a.run_script(
            "globalThis.sab = new SharedArrayBuffer(8); \
             globalThis.av = new Uint8Array(globalThis.sab); globalThis.av[0] = 0;",
            "file://cross-agent-shared-a",
        )
        .expect("build SAB on A");
        let ga = rt_a.global_object.unwrap();
        let sab = rt_a.object_get(ga, "sab");
        let ir = send_ir_from_value(&rt_a, &sab).expect("lower A SAB to SendIr");
        assert_eq!(
            ir.disposition(),
            SendIrDisposition::SharedBacking,
            "a SharedArrayBuffer is a shared-backing value"
        );

        let dn = done.clone();
        assert!(sched.post_completion(
            id_b,
            Box::new(move |rt_b: &mut Runtime| {
                let val = value_from_send_ir(rt_b, &ir).expect("rematerialize SAB on B");
                let gb = rt_b.global_object.unwrap();
                rt_b.object_set(gb, "__sab".into(), val);

                let _ = rt_b.run_script(
                    "new Uint8Array(globalThis.__sab)[0] = 99;",
                    "file://cross-agent-shared-b",
                );
                dn.store(true, Ordering::SeqCst);
            }),
        ));

        tb.join().unwrap();

        rt_a.run_script(
            "globalThis.observed = globalThis.av[0];",
            "file://cross-agent-shared-a-read",
        )
        .expect("read SAB on A");
        assert!(
            matches!(rt_a.object_get(ga, "observed"), Value::Number(n) if n == 99.0),
            "agent A must observe the byte agent B wrote through the shared backing"
        );
    }

    #[test]
    fn cross_agent_shared_backing_survives_source_gc_when_target_retains_it() {
        std::thread::Builder::new()
            .name("cross-agent-sab-retention-test".into())
            .stack_size(16 * 1024 * 1024)
            .spawn(|| {
                use rusty_js_runtime::agent_scheduler::AgentScheduler;
                use rusty_js_runtime::send_ir::{SendIr, SendIrDisposition};
                use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
                let _serialize = heavy_worker_test_guard();

                let sched = AgentScheduler::global();
                let id_b = AgentId::from_raw(566);
                let rematerialized = Arc::new(AtomicBool::new(false));
                let release_b = Arc::new(AtomicBool::new(false));
                let same_backing = Arc::new(AtomicBool::new(false));
                let b_observed = Arc::new(AtomicI64::new(-1));

                let release_for_b = release_b.clone();
                let tb = std::thread::Builder::new()
                    .name("cross-agent-sab-retention-b".into())
                    .stack_size(16 * 1024 * 1024)
                    .spawn(move || {
                        let mut rt_b = Runtime::new_with_agent_id(id_b);
                        rt_b.install_intrinsics();
                        assert!(AgentScheduler::global().register(rt_b.agent_handle()));
                        rt_b.run_host_completions_until(
                            |_rt| release_for_b.load(Ordering::SeqCst),
                            Duration::from_secs(30),
                        );
                        AgentScheduler::global().deregister(id_b);
                    })
                    .expect("spawn B SAB-retention agent");

                let deadline = Instant::now() + Duration::from_secs(5);
                while !sched.is_registered(id_b) && Instant::now() < deadline {
                    std::thread::yield_now();
                }
                assert!(sched.is_registered(id_b), "agent B must come up");

                let mut rt_a = Runtime::new_with_agent_id(AgentId::from_raw(567));
                rt_a.install_intrinsics();
                rt_a.run_script(
                    "globalThis.sab = new SharedArrayBuffer(4); \
             globalThis.av = new Uint8Array(globalThis.sab); globalThis.av[0] = 17;",
                    "file://cross-agent-sab-retention-a-init",
                )
                .expect("build source SAB on A");
                let ga = rt_a.global_object.unwrap();
                let sab = rt_a.object_get(ga, "sab");
                let ir = send_ir_from_value(&rt_a, &sab).expect("lower source SAB");
                assert_eq!(
                    ir.disposition(),
                    SendIrDisposition::SharedBacking,
                    "a SharedArrayBuffer is a shared-backing value"
                );
                let arc_a = match &ir {
                    SendIr::SharedArrayBuffer { shared, .. } => shared.clone(),
                    _ => panic!("expected a SharedArrayBuffer SendIr"),
                };
                let weak = Arc::downgrade(&arc_a);

                let (remat_b, same_b, ir_b, arc_a_for_b) = (
                    rematerialized.clone(),
                    same_backing.clone(),
                    ir,
                    arc_a.clone(),
                );
                assert!(sched.post_completion(
                    id_b,
                    Box::new(move |rt_b: &mut Runtime| {
                        let val = value_from_send_ir(rt_b, &ir_b).expect("rematerialize SAB on B");
                        let ir_reb = send_ir_from_value(rt_b, &val).expect("re-lower SAB on B");
                        let arc_b = match &ir_reb {
                            SendIr::SharedArrayBuffer { shared, .. } => shared.clone(),
                            _ => panic!("expected a SharedArrayBuffer SendIr"),
                        };
                        same_b.store(Arc::ptr_eq(&arc_b, &arc_a_for_b), Ordering::SeqCst);
                        let gb = rt_b.global_object.unwrap();
                        rt_b.object_set(gb, "__sab".into(), val);
                        remat_b.store(true, Ordering::SeqCst);
                    }),
                ));

                let remat_deadline = Instant::now() + Duration::from_secs(5);
                while !rematerialized.load(Ordering::SeqCst) && Instant::now() < remat_deadline {
                    std::thread::yield_now();
                }
                assert!(
                    rematerialized.load(Ordering::SeqCst),
                    "agent B must rematerialize and root the SAB"
                );
                assert!(
                    same_backing.load(Ordering::SeqCst),
                    "B's rematerialized SAB must share A's exact backing"
                );

                drop(arc_a);
                rt_a.run_script(
                    "globalThis.sab = null; globalThis.av = null;",
                    "file://cross-agent-sab-retention-a-drop-roots",
                )
                .expect("drop source SAB roots");
                let _ = rt_a.collect();
                drop(rt_a);

                let retained = weak
                    .upgrade()
                    .expect("B's rooted SAB must retain backing after A GC/drop");
                {
                    let bytes = retained.lock().expect("retained shared backing lock");
                    assert_eq!(bytes[0], 17, "retained backing preserves source byte");
                }
                drop(retained);

                let (obs_b, rel_b) = (b_observed.clone(), release_b.clone());
                assert!(sched.post_completion(
                    id_b,
                    Box::new(move |rt_b: &mut Runtime| {
                        let gb = rt_b.global_object.unwrap();
                        let _ = rt_b.run_script(
                            "globalThis.__observed = new Uint8Array(globalThis.__sab)[0];",
                            "file://cross-agent-sab-retention-b-read",
                        );
                        if let Value::Number(n) = rt_b.object_get(gb, "__observed") {
                            obs_b.store(n as i64, Ordering::SeqCst);
                        }
                        rel_b.store(true, Ordering::SeqCst);
                    }),
                ));

                tb.join().unwrap();
                assert_eq!(
                    b_observed.load(Ordering::SeqCst),
                    17,
                    "agent B must keep reading the SAB after agent A GC/drop"
                );
            })
            .expect("spawn large-stack SAB retention test thread")
            .join()
            .expect("large-stack SAB retention test thread");
    }

    #[test]
    fn cross_agent_atomics_wait_notify_over_shared_backing() {
        use rusty_js_runtime::agent262::{atomics_notify_waiters, atomics_park, WaitResult};
        use rusty_js_runtime::send_ir::SendIr;
        use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
        let _serialize = heavy_worker_test_guard();

        let mut rt_a = Runtime::new_with_agent_id(AgentId::from_raw(566));
        rt_a.install_intrinsics();
        rt_a.run_script(
            "globalThis.sab = new SharedArrayBuffer(8);",
            "file://cross-agent-atomics-a",
        )
        .expect("build SAB on A");
        let ga = rt_a.global_object.unwrap();
        let sab = rt_a.object_get(ga, "sab");
        let ir = send_ir_from_value(&rt_a, &sab).expect("lower SAB on A");
        let arc_a = match &ir {
            SendIr::SharedArrayBuffer { shared, .. } => shared.clone(),
            _ => panic!("expected a SharedArrayBuffer SendIr"),
        };

        let wait_code = Arc::new(AtomicI64::new(-1));
        let same_backing = Arc::new(AtomicBool::new(false));
        let (wc, sb, ir_b, arc_a_for_b) = (
            wait_code.clone(),
            same_backing.clone(),
            ir.clone(),
            arc_a.clone(),
        );

        let tb = std::thread::spawn(move || {
            let mut rt_b = Runtime::new_with_agent_id(AgentId::from_raw(567));
            rt_b.install_intrinsics();

            let remat = value_from_send_ir(&mut rt_b, &ir_b).expect("remat SAB on B");
            let ir_reb = send_ir_from_value(&rt_b, &remat).expect("re-lower SAB on B");
            let arc_b = match &ir_reb {
                SendIr::SharedArrayBuffer { shared, .. } => shared.clone(),
                _ => panic!("expected a SharedArrayBuffer SendIr"),
            };
            sb.store(Arc::ptr_eq(&arc_b, &arc_a_for_b), Ordering::SeqCst);

            let res = atomics_park(&arc_b, 0, &[0, 0, 0, 0], 30_000.0);
            wc.store(
                match res {
                    WaitResult::Ok => 0,
                    WaitResult::NotEqual => 1,
                    WaitResult::TimedOut => 2,
                },
                Ordering::SeqCst,
            );
        });

        let deadline = Instant::now() + Duration::from_secs(10);
        let mut woke = 0;
        while woke == 0 && Instant::now() < deadline {
            woke = atomics_notify_waiters(&arc_a, 0, 1);
            if woke == 0 {
                std::thread::yield_now();
            }
        }

        tb.join().unwrap();
        assert!(
            same_backing.load(Ordering::SeqCst),
            "B's rematerialized SAB must share A's exact backing"
        );
        assert_eq!(
            woke, 1,
            "A's notify must wake exactly one cross-agent waiter"
        );
        assert_eq!(
            wait_code.load(Ordering::SeqCst),
            0,
            "B's Atomics.wait must return Ok (woken by A's notify, not timed out)"
        );
    }

    #[test]
    fn cross_agent_atomics_waitasync_notify_over_shared_backing() {
        std::thread::Builder::new()
            .name("cross-agent-waitasync-test".into())
            .stack_size(16 * 1024 * 1024)
            .spawn(|| {
                use rusty_js_runtime::agent262::atomics_notify_waiters;
                use rusty_js_runtime::send_ir::SendIr;
                use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
                let _serialize = heavy_worker_test_guard();

                let mut rt_a = Runtime::new_with_agent_id(AgentId::from_raw(568));
                rt_a.install_intrinsics();
                rt_a.run_script(
                    "globalThis.sab = new SharedArrayBuffer(8);",
                    "file://cross-agent-waitasync-a",
                )
                .expect("build SAB on A");
                let ga = rt_a.global_object.unwrap();
                let sab = rt_a.object_get(ga, "sab");
                let ir = send_ir_from_value(&rt_a, &sab).expect("lower SAB on A");
                let arc_a = match &ir {
                    SendIr::SharedArrayBuffer { shared, .. } => shared.clone(),
                    _ => panic!("expected a SharedArrayBuffer SendIr"),
                };

                let registered = Arc::new(AtomicBool::new(false));
                let done = Arc::new(AtomicBool::new(false));
                let status_code = Arc::new(AtomicI64::new(-1));
                let same_backing = Arc::new(AtomicBool::new(false));
                let (reg_b, done_b, status_b, same_b, ir_b, arc_a_for_b) = (
                    registered.clone(),
                    done.clone(),
                    status_code.clone(),
                    same_backing.clone(),
                    ir.clone(),
                    arc_a.clone(),
                );

                let tb = std::thread::Builder::new()
                    .name("cross-agent-waitasync-b".into())
                    .stack_size(16 * 1024 * 1024)
                    .spawn(move || {
                        let mut rt_b = Runtime::new_with_agent_id(AgentId::from_raw(569));
                        rt_b.install_intrinsics();
                        let remat = value_from_send_ir(&mut rt_b, &ir_b).expect("remat SAB on B");
                        let ir_reb = send_ir_from_value(&rt_b, &remat).expect("re-lower SAB on B");
                        let arc_b = match &ir_reb {
                            SendIr::SharedArrayBuffer { shared, .. } => shared.clone(),
                            _ => panic!("expected a SharedArrayBuffer SendIr"),
                        };
                        same_b.store(Arc::ptr_eq(&arc_b, &arc_a_for_b), Ordering::SeqCst);
                        let gb = rt_b.global_object.unwrap();
                        rt_b.object_set(gb, "__sab".into(), remat);
                        rt_b.run_script(
                            "globalThis.waitAsyncResult = 'pending'; \
                     var ta = new Int32Array(globalThis.__sab); \
                     var waiter = Atomics.waitAsync(ta, 0, 0, 30000); \
                     if (!waiter.async) { globalThis.waitAsyncResult = waiter.value; } \
                     else waiter.value.then(function(r) { globalThis.waitAsyncResult = r; });",
                            "file://cross-agent-waitasync-b",
                        )
                        .expect("register waitAsync on B");
                        reg_b.store(true, Ordering::SeqCst);

                        let deadline = Instant::now() + Duration::from_secs(10);
                        while Instant::now() < deadline {
                            let _ = rusty_js_runtime::job_queue::pump_one_tick(&mut rt_b)
                                .expect("pump B waitAsync poll");
                            let result = rt_b.object_get(gb, "waitAsyncResult");
                            match result {
                                Value::String(s) if s.as_str() == "ok" => {
                                    status_b.store(0, Ordering::SeqCst);
                                    done_b.store(true, Ordering::SeqCst);
                                    return;
                                }
                                Value::String(s) if s.as_str() == "timed-out" => {
                                    status_b.store(2, Ordering::SeqCst);
                                    done_b.store(true, Ordering::SeqCst);
                                    return;
                                }
                                Value::String(s) if s.as_str() == "not-equal" => {
                                    status_b.store(1, Ordering::SeqCst);
                                    done_b.store(true, Ordering::SeqCst);
                                    return;
                                }
                                _ => std::thread::yield_now(),
                            }
                        }
                        status_b.store(3, Ordering::SeqCst);
                        done_b.store(true, Ordering::SeqCst);
                    })
                    .expect("spawn B waitAsync agent");

                let registration_deadline = Instant::now() + Duration::from_secs(5);
                while !registered.load(Ordering::SeqCst) && Instant::now() < registration_deadline {
                    std::thread::yield_now();
                }
                assert!(
                    registered.load(Ordering::SeqCst),
                    "agent B must register its waitAsync waiter"
                );

                let notify_deadline = Instant::now() + Duration::from_secs(10);
                let mut woke = 0;
                while woke == 0 && Instant::now() < notify_deadline {
                    woke = atomics_notify_waiters(&arc_a, 0, 1);
                    if woke == 0 {
                        std::thread::yield_now();
                    }
                }

                tb.join().unwrap();
                assert!(
                    same_backing.load(Ordering::SeqCst),
                    "B's waitAsync SAB must share A's exact backing"
                );
                assert_eq!(
                    woke, 1,
                    "A's notify must wake exactly one cross-agent async waiter"
                );
                assert_eq!(
                    status_code.load(Ordering::SeqCst),
                    0,
                    "B's waitAsync promise must settle to ok"
                );
                assert!(done.load(Ordering::SeqCst));
            })
            .expect("spawn large-stack waitAsync test thread")
            .join()
            .expect("large-stack waitAsync test thread");
    }

    #[test]
    fn per_agent_gc_isolation_across_two_live_agents() {
        use rusty_js_runtime::agent_scheduler::AgentScheduler;
        use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
        let _serialize = heavy_worker_test_guard();

        let sched = AgentScheduler::global();
        let id_b = AgentId::from_raw(568);
        let b_keep = Arc::new(AtomicI64::new(-1));
        let done = Arc::new(AtomicBool::new(false));

        let done_b = done.clone();
        let tb = std::thread::spawn(move || {
            let mut rt_b = Runtime::new_with_agent_id(id_b);
            rt_b.install_intrinsics();
            assert!(AgentScheduler::global().register(rt_b.agent_handle()));

            rt_b.run_script("globalThis.keep = { v: 7 };", "file://per-agent-gc-b-init")
                .expect("B init");
            rt_b.run_host_completions_until(
                |_rt| done_b.load(Ordering::SeqCst),
                Duration::from_secs(30),
            );
            AgentScheduler::global().deregister(id_b);
        });

        let deadline = Instant::now() + Duration::from_secs(5);
        while !sched.is_registered(id_b) && Instant::now() < deadline {
            std::thread::yield_now();
        }
        assert!(sched.is_registered(id_b), "agent B must come up");

        let mut rt_a = Runtime::new_with_agent_id(AgentId::from_raw(569));
        rt_a.install_intrinsics();
        rt_a.run_script(
            "globalThis.keep = { v: 42 }; \
             globalThis.sink = 0; \
             for (let i = 0; i < 500; i++) { const g = { a: i, b: [i, i] }; globalThis.sink ^= g.a; }",
            "file://per-agent-gc-a-init",
        )
        .expect("A init");
        let reclaimed = rt_a.collect();

        let ga = rt_a.global_object.unwrap();
        assert!(
            matches!(
                {
                    if let Value::Object(o) = rt_a.object_get(ga, "keep") {
                        rt_a.object_get(o, "v")
                    } else {
                        Value::Undefined
                    }
                },
                Value::Number(n) if n == 42.0
            ),
            "A's rooted object must survive A's own GC (reclaimed {reclaimed} objects)"
        );

        let (bk, dn) = (b_keep.clone(), done.clone());
        assert!(sched.post_completion(
            id_b,
            Box::new(move |rt_b: &mut Runtime| {
                let gb = rt_b.global_object.unwrap();
                let v = if let Value::Object(o) = rt_b.object_get(gb, "keep") {
                    rt_b.object_get(o, "v")
                } else {
                    Value::Undefined
                };
                if let Value::Number(n) = v {
                    bk.store(n as i64, Ordering::SeqCst);
                }
                dn.store(true, Ordering::SeqCst);
            }),
        ));

        tb.join().unwrap();
        assert_eq!(
            b_keep.load(Ordering::SeqCst),
            7,
            "agent B's heap must be intact after agent A's independent GC"
        );
    }

    #[test]
    fn global_web_worker_projection_and_private_lazy_namespace() {

        let mut rt = Runtime::new_with_agent_id(AgentId::from_raw(571));
        rt.install_intrinsics();
        crate::install_cruft_host(&mut rt, vec!["cruft".to_string(), "main".to_string()]);
        rt.evaluate_module(
            r#"
            import { Worker as ThreadWorker } from 'node:worker_threads';
            globalThis.wtWorkerType = typeof ThreadWorker;
            globalThis.privateNamespaceAbsent =
              !Object.getOwnPropertyDescriptor(globalThis, 'worker_threads') &&
              !Object.getOwnPropertyDescriptor(globalThis, '__cruft_worker');
            // Web projection: the global Worker exists as a constructor with the
            // Web-shaped surface, delegating to the node worker substrate.
            globalThis.hasGlobalWorker = typeof Worker === "function";
            const proto = Worker.prototype;
            const d = Object.getOwnPropertyDescriptor(proto, "onmessage");
            globalThis.onmessageIsAccessor = !!(d && typeof d.set === "function");
            globalThis.hasPostMessage = typeof proto.postMessage === "function";
            globalThis.hasTerminate = typeof proto.terminate === "function";
            globalThis.hasAddEventListener = typeof proto.addEventListener === "function";
            "#,
            "file://web-worker-projection-surface",
        )
        .expect("web worker projection surface");
        let g = rt.global_object.unwrap();
        assert!(
            matches!(rt.object_get(g, "wtWorkerType"), Value::String(ref s) if s.as_str() == "function"),
            "cold worker module import must resolve the private constructor"
        );
        for (flag, msg) in [
            (
                "privateNamespaceAbsent",
                "worker backing namespace must remain private",
            ),
            ("hasGlobalWorker", "global Worker must be a constructor"),
            (
                "onmessageIsAccessor",
                "Worker.prototype.onmessage must be an accessor (Web shape)",
            ),
            ("hasPostMessage", "Worker.prototype.postMessage must exist"),
            ("hasTerminate", "Worker.prototype.terminate must exist"),
            (
                "hasAddEventListener",
                "Worker.prototype.addEventListener must exist",
            ),
        ] {
            assert!(
                matches!(rt.object_get(g, flag), Value::Boolean(true)),
                "{msg}"
            );
        }
    }

    #[test]
    fn agent_compartment_projection_lowers_to_same_agent_substrate() {

        let mut rt = Runtime::new_with_agent_id(AgentId::from_raw(572));
        rt.install_intrinsics();
        crate::install_cruft_host(&mut rt, vec!["cruft".to_string(), "main".to_string()]);
        let agent_before = rt.agent_id();
        let owner_before = rt.owner_thread_id();
        rt.run_script(
            r#"
            const c1 = new Compartment({ globals: { x: 10 } });
            const c2 = new Compartment({ globals: { x: 20 } });
            globalThis.r1 = c1.evaluate("x + 1");
            globalThis.r2 = c2.evaluate("x + 1");
            globalThis.noLeak = (typeof x === "undefined");
            "#,
            "file://agent-compartment-substrate",
        )
        .expect("compartment evaluate");

        assert_eq!(
            rt.agent_id(),
            agent_before,
            "compartment eval must not change the owning agent"
        );
        assert_eq!(
            rt.owner_thread_id(),
            owner_before,
            "compartment eval must stay on the owning agent's thread"
        );
        let g = rt.global_object.unwrap();
        assert!(matches!(rt.object_get(g, "r1"), Value::Number(n) if n == 11.0));
        assert!(matches!(rt.object_get(g, "r2"), Value::Number(n) if n == 21.0));
        assert!(
            matches!(rt.object_get(g, "noLeak"), Value::Boolean(true)),
            "compartment realm globals must be isolated from the parent realm"
        );
    }

    #[test]
    fn worker_threads_main_thread_public_surface_over_agent_substrate() {

        let mut rt = Runtime::new_with_agent_id(AgentId::from_raw(570));
        rt.install_intrinsics();
        crate::install_cruft_host(&mut rt, vec!["cruft".to_string(), "main".to_string()]);
        rt.evaluate_module(
            r#"
            import * as wt from "node:worker_threads";
            globalThis.isMain = wt.isMainThread;
            globalThis.threadId = wt.threadId;
            globalThis.hasWorker = typeof wt.Worker === "function";
            globalThis.parentNull = wt.parentPort === null || wt.parentPort === undefined;
            "#,
            "file://worker-threads-main-surface",
        )
        .expect("worker_threads main-thread surface");
        let g = rt.global_object.unwrap();
        assert!(
            matches!(rt.object_get(g, "isMain"), Value::Boolean(true)),
            "main agent must report worker_threads.isMainThread === true"
        );
        assert!(
            matches!(rt.object_get(g, "threadId"), Value::Number(n) if n == 0.0),
            "main agent threadId must be 0"
        );
        assert!(
            matches!(rt.object_get(g, "hasWorker"), Value::Boolean(true)),
            "worker_threads.Worker must be a constructor"
        );
        assert!(
            matches!(rt.object_get(g, "parentNull"), Value::Boolean(true)),
            "main agent parentPort must be null"
        );
    }

    #[test]
    fn ipc_reader_message_notifies_owner_wake() {
        let rt = Runtime::new_with_agent_id(AgentId::from_raw(521));
        let observed = rt.agent_wake_generation();
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let addr = listener.local_addr().expect("listener addr");
        let mut writer = TcpStream::connect(addr).expect("connect loopback");
        let (reader, _) = listener.accept().expect("accept loopback");
        let inbox = Arc::new(Mutex::new(Vec::new()));
        let alive = Arc::new(AtomicBool::new(true));

        spawn_reader(
            reader,
            inbox.clone(),
            alive,
            rt.agent_wake_handle(),
            IpcSerialization::Json,
        );
        writeln!(writer, "{{\"ok\":true}}").expect("write IPC line");

        assert!(
            rt.wait_agent_wake_timeout(observed, std::time::Duration::from_secs(1)),
            "IPC reader thread must wake the owner runtime after queueing a line"
        );
        assert_eq!(inbox.lock().unwrap().len(), 1);
    }

    #[test]
    fn inprocess_worker_parent_message_notifies_owner_wake() {
        let rt = Runtime::new_with_agent_id(AgentId::from_raw(522));
        let observed = rt.agent_wake_generation();
        let wake = rt.agent_wake_handle();
        let (tx, rx) = mpsc::channel::<SendIr>();

        std::thread::spawn(move || {
            tx.send(SendIr::Undefined)
                .expect("send synthetic worker message");
            notify_agent_wake(&wake);
        });

        rx.recv().expect("receive synthetic worker message");
        assert!(
            rt.wait_agent_wake_timeout(observed, std::time::Duration::from_secs(1)),
            "in-process worker producer must wake the owner runtime"
        );
    }

    #[test]
    fn inprocess_worker_agent_ids_are_non_default_and_distinct() {
        let first = super::next_inprocess_worker_agent_id();
        let second = super::next_inprocess_worker_agent_id();
        assert_ne!(first, AgentId::DEFAULT);
        assert_ne!(second, AgentId::DEFAULT);
        assert_ne!(first, second);
    }

    #[test]
    fn process_ipc_registry_is_scoped_by_runtime_agent_id() {
        let mut rt_a = Runtime::new_with_agent_id(AgentId::from_raw(501));
        let mut rt_b = Runtime::new_with_agent_id(AgentId::from_raw(502));
        let target_b = rt_b.alloc_object(Object::new_ordinary());
        let _target_root = rt_b.push_temporary_value_roots(&[Value::Object(target_b)]);
        let alive_b = Arc::new(AtomicBool::new(true));
        let inbox_b = Arc::new(Mutex::new(vec![b"{\"ok\":true}".to_vec()]));

        CHANNELS.with(|v| {
            v.borrow_mut().clear();
            v.borrow_mut().push(Some(IpcChannel {
                agent_id: rt_b.agent_id(),
                writer: Arc::new(Mutex::new(None)),
                pending_writes: Arc::new(Mutex::new(VecDeque::new())),
                inbox: inbox_b.clone(),
                serialization: IpcSerialization::Json,
                target: target_b,
                realm: rt_b.current_realm,
                alive: alive_b,
                child: None,
                child_shared: None,
                child_readers: Vec::new(),
                child_stdin: None,
                stdin_obj: None,
                stdout_obj: None,
                stderr_obj: None,
                deadline: None,
                kill_signal: "SIGTERM".to_string(),
                timed_out: false,
                exit_done: false,
                disconnect_emitted: false,
                terminate_on_parent_exit: false,
                #[cfg(unix)]
                ancillary_writer: Arc::new(Mutex::new(None)),
                #[cfg(unix)]
                ancillary_fds: Arc::new(Mutex::new(HashMap::new())),
                #[cfg(unix)]
                ancillary_closed_tokens: Arc::new(Mutex::new(VecDeque::new())),
                #[cfg(unix)]
                pending_socket_transfers: Arc::new(Mutex::new(VecDeque::new())),
            }));
        });

        assert!(!super::has_open(&rt_a));
        assert!(!super::has_open(&rt_b), "child IPC starts unreferenced");
        crate::events::install(&mut rt_b);
        crate::net::install_emitter(&mut rt_b, target_b);
        let listener =
            crate::register::make_callable(&mut rt_b, "receive", |_, _| Ok(Value::Undefined));
        let on = rt_b.object_get(target_b, "on");
        rt_b.call_function(
            on,
            Value::Object(target_b),
            vec![
                Value::String(std::rc::Rc::new(rusty_js_runtime::value::JsString::from(
                    "message",
                ))),
                Value::Object(listener),
            ],
        )
        .expect("install receiving listener");
        assert!(
            !super::has_open(&rt_a),
            "agent A cannot own agent B's listener"
        );
        assert!(super::has_open(&rt_b));
        assert!(
            !harvest(&mut rt_a).expect("harvest agent A"),
            "agent A must not harvest agent B's process IPC inbox"
        );
        assert_eq!(
            inbox_b.lock().unwrap().len(),
            1,
            "agent B IPC inbox must remain after agent A harvest"
        );
        assert!(
            poll_io(&mut rt_b).expect("poll agent B"),
            "agent B owns IPC liveness"
        );

        CHANNELS.with(|v| v.borrow_mut().clear());
    }

    #[test]
    fn inprocess_worker_registry_is_scoped_by_runtime_agent_id() {
        let mut rt_a = Runtime::new_with_agent_id(AgentId::from_raw(511));
        let mut rt_b = Runtime::new_with_agent_id(AgentId::from_raw(512));
        let target_b = rt_b.alloc_object(Object::new_ordinary());
        rt_b.set_engine_sentinel(target_b, "__cruft_worker_refed", Value::Boolean(true));
        let (to_worker_tx, _to_worker_rx) = mpsc::channel();
        let (_from_worker_tx, from_worker_rx) = mpsc::channel();
        let alive_b = Arc::new(AtomicBool::new(true));

        INPROCESS_WORKERS.with(|v| {
            v.borrow_mut().clear();
            v.borrow_mut().push(Some(InProcessWorker {
                agent_id: rt_b.agent_id(),
                worker_agent_id: AgentId::from_raw(1512),
                to_worker: to_worker_tx,
                from_worker: Arc::new(Mutex::new(from_worker_rx)),
                target: target_b,
                realm: rt_b.current_realm,
                stdin_obj: None,
                stdout_obj: None,
                stderr_obj: None,
                alive: alive_b,
                elu: Arc::new(super::WorkerEventLoopUtilization::new()),
                exit_code: Arc::new(AtomicI32::new(0)),
                transferred_ports: HashMap::new(),
                exit_done: false,
                stashed: std::collections::VecDeque::new(),
            }));
        });

        assert!(!super::has_open_inprocess_workers(&rt_a));
        assert!(super::has_open_inprocess_workers(&rt_b));
        assert!(
            !harvest(&mut rt_a).expect("harvest agent A"),
            "agent A must not harvest agent B's in-process worker registry"
        );
        assert!(
            poll_io(&mut rt_b).expect("poll agent B"),
            "agent B owns in-process worker liveness"
        );

        INPROCESS_WORKERS.with(|v| v.borrow_mut().clear());
    }

    #[test]
    fn inprocess_worker_post_message_transfer_list_detaches_sender_arraybuffer() {
        use rusty_js_runtime::agent_scheduler::AgentScheduler;
        let _serialize = heavy_worker_test_guard();
        std::thread::Builder::new()
            .name("worker-transfer-list-test".into())
            .stack_size(16 * 1024 * 1024)
            .spawn(|| {
                let nonce = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos())
                    .unwrap_or(0);
                let path = std::env::temp_dir().join(format!(
                    "cruft-inprocess-worker-transfer-{}-{nonce}.js",
                    std::process::id()
                ));
                std::fs::write(
                    &path,
                    r#"
                import { parentPort } from "node:worker_threads";
                parentPort.on("message", (ab) => {
                  const view = new Uint8Array(ab);
                  parentPort.postMessage({ len: ab.byteLength, first: view[0] });
                  parentPort.close();
                });
            "#,
                )
                .expect("write worker fixture");

                let mut rt = Runtime::new_with_agent_id(AgentId::from_raw(523));
                rt.install_intrinsics();
                crate::install_cruft_host(
                    &mut rt,
                    vec!["cruft".to_string(), path.to_string_lossy().into_owned()],
                );
                rt.evaluate_module(
                    &format!(
                        r#"
                import {{ Worker }} from "node:worker_threads";
                globalThis.gotLen = -1;
                globalThis.gotFirst = -1;
                globalThis.w = new Worker({:?});
                globalThis.wid = globalThis.w.__inprocess_worker_agent_id;
                globalThis.w.on("message", (m) => {{
                  globalThis.gotLen = m.len;
                  globalThis.gotFirst = m.first;
                }});
                globalThis.w.on("error", (e) => {{
                  globalThis.workerError = String(e && (e.message || e));
                }});
                "#,
                        path.to_string_lossy()
                    ),
                    "file://inprocess-worker-transfer-test",
                )
                .expect("worker transfer script");

                let sched = AgentScheduler::global();
                let worker_id = match rt.object_get(rt.global_object.unwrap(), "wid") {
                    Value::Number(n) => AgentId::from_raw(n as u64),
                    other => panic!("worker agent id not exposed: {other:?}"),
                };
                assert!(
                    pump_until(&mut rt, Duration::from_secs(30), |_rt| sched
                        .is_registered(worker_id)),
                    "worker must be running before the transfer is posted"
                );
                rt.run_script(
                    r#"
                    const ab = new ArrayBuffer(4);
                    new Uint8Array(ab)[0] = 42;
                    globalThis.w.postMessage(ab, [ab]);
                    globalThis.senderLen = ab.byteLength;
                    globalThis.senderDetached = ab.detached;
                    "#,
                    "file://inprocess-worker-transfer-post",
                )
                .expect("post transfer");

                pump_until(&mut rt, Duration::from_secs(30), |rt| {
                    let gt = rt.global_object.unwrap();
                    matches!(rt.object_get(gt, "gotLen"), Value::Number(n) if n == 4.0)
                });
                let gt = rt.global_object.unwrap();
                assert!(
                    matches!(rt.object_get(gt, "senderLen"), Value::Number(n) if n == 0.0),
                    "Worker.postMessage transferList must detach sender ArrayBuffer"
                );
                assert!(
                    matches!(rt.object_get(gt, "senderDetached"), Value::Boolean(true)),
                    "transferred sender ArrayBuffer must report detached=true"
                );
                assert!(
                    matches!(rt.object_get(gt, "gotLen"), Value::Number(n) if n == 4.0),
                    "worker must receive transferred ArrayBuffer byteLength; error={:?}",
                    rt.object_get(gt, "workerError")
                );
                assert!(
                    matches!(rt.object_get(gt, "gotFirst"), Value::Number(n) if n == 42.0),
                    "worker must receive transferred ArrayBuffer bytes"
                );

                let _ = std::fs::remove_file(path);
                INPROCESS_WORKERS.with(|v| v.borrow_mut().clear());
            })
            .expect("spawn large-stack test thread")
            .join()
            .expect("large-stack test thread");
    }

    #[test]
    fn inprocess_worker_registers_in_scheduler_while_alive_and_deregisters_on_exit() {
        use rusty_js_runtime::agent_scheduler::AgentScheduler;
        use rusty_js_runtime::interp::AgentId;
        let _serialize = heavy_worker_test_guard();
        std::thread::Builder::new()
            .name("worker-scheduler-registration-test".into())
            .stack_size(16 * 1024 * 1024)
            .spawn(|| {
                let nonce = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos())
                    .unwrap_or(0);
                let path = std::env::temp_dir().join(format!(
                    "cruft-inprocess-worker-sched-{}-{nonce}.js",
                    std::process::id()
                ));

                std::fs::write(
                    &path,
                    r#"
                import { parentPort } from "node:worker_threads";
                parentPort.on("message", () => {
                  parentPort.postMessage("pong");
                  parentPort.close();
                });
            "#,
                )
                .expect("write worker fixture");

                let mut rt = Runtime::new_with_agent_id(AgentId::from_raw(524));
                rt.install_intrinsics();
                crate::install_cruft_host(
                    &mut rt,
                    vec!["cruft".to_string(), path.to_string_lossy().into_owned()],
                );
                rt.evaluate_module(
                    &format!(
                        r#"
                import {{ Worker }} from "node:worker_threads";
                globalThis.gotPong = false;
                globalThis.w = new Worker({:?});
                globalThis.wid = globalThis.w.__inprocess_worker_agent_id;
                globalThis.w.on("message", () => {{ globalThis.gotPong = true; }});
                "#,
                        path.to_string_lossy()
                    ),
                    "file://inprocess-worker-sched-test",
                )
                .expect("worker sched script");

                let gt = rt.global_object.unwrap();
                let worker_id = match rt.object_get(gt, "wid") {
                    Value::Number(n) => AgentId::from_raw(n as u64),
                    other => panic!("worker agent id not exposed: {other:?}"),
                };
                assert_ne!(worker_id, AgentId::DEFAULT);

                let sched = AgentScheduler::global();
                let saw_registered = pump_until(&mut rt, Duration::from_secs(30), |_rt| {
                    sched.is_registered(worker_id)
                });
                assert!(
                    saw_registered,
                    "worker must register its AgentId in the scheduler while alive"
                );

                rt.run_script("globalThis.w.postMessage('ping');", "file://sched-ping")
                    .expect("post ping");
                pump_until(&mut rt, Duration::from_secs(30), |rt| {
                    let gt = rt.global_object.unwrap();
                    matches!(rt.object_get(gt, "gotPong"), Value::Boolean(true))
                        && !sched.is_registered(worker_id)
                });

                let gt = rt.global_object.unwrap();
                assert!(
                    matches!(rt.object_get(gt, "gotPong"), Value::Boolean(true)),
                    "worker must reply before exiting"
                );
                assert!(
                    !sched.is_registered(worker_id),
                    "worker must deregister its AgentId from the scheduler on exit"
                );

                let _ = std::fs::remove_file(path);
                INPROCESS_WORKERS.with(|v| v.borrow_mut().clear());
            })
            .expect("spawn large-stack test thread")
            .join()
            .expect("large-stack test thread");
    }
}

fn serde_json_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\u{2028}' => out.push_str("\\u2028"),
            '\u{2029}' => out.push_str("\\u2029"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn worker_is_eval_path(path: &str) -> bool {
    path.contains("cruft-worker-eval")
}

fn sval_ipc(text: &str) -> Value {
    Value::String(Rc::new(JsString::from(text)))
}

struct BroadcastChannelLocal {
    object: ObjectRef,
    name: String,
    refed: bool,
    queue: std::collections::VecDeque<SendIr>,
}

static BROADCAST_CHANNEL_REGISTRY: OnceLock<Mutex<HashMap<String, Vec<(u64, AgentId)>>>> =
    OnceLock::new();
static NEXT_BROADCAST_CHANNEL_ID: AtomicU64 = AtomicU64::new(1);

thread_local! {
    static BROADCAST_CHANNELS: RefCell<HashMap<u64, BroadcastChannelLocal>> =
        RefCell::new(HashMap::new());
}

static BROADCAST_CHANNEL_PENDING: OnceLock<Mutex<HashMap<AgentId, Vec<(u64, SendIr)>>>> =
    OnceLock::new();

fn broadcast_channel_pending() -> &'static Mutex<HashMap<AgentId, Vec<(u64, SendIr)>>> {
    BROADCAST_CHANNEL_PENDING.get_or_init(|| Mutex::new(HashMap::new()))
}

fn broadcast_channel_drain_parked(rt: &mut Runtime) -> bool {
    let parked = broadcast_channel_pending()
        .lock()
        .ok()
        .and_then(|mut pending| pending.remove(&rt.agent_id()))
        .unwrap_or_default();
    let delivered = !parked.is_empty();
    for (target, ir) in parked {
        broadcast_channel_enqueue_local(rt, target, ir);
    }
    delivered
}

fn broadcast_channel_registry() -> &'static Mutex<HashMap<String, Vec<(u64, AgentId)>>> {
    BROADCAST_CHANNEL_REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn has_refed_broadcast_channels(_rt: &Runtime) -> bool {
    BROADCAST_CHANNELS.with(|channels| channels.borrow().values().any(|channel| channel.refed))
}

fn broadcast_channel_id(rt: &Runtime, value: &Value) -> Option<u64> {
    match value {
        Value::Object(object) => match rt.object_get(*object, "__cruft_broadcast_channel_id") {
            Value::Number(id) => Some(id as u64),
            _ => None,
        },
        _ => None,
    }
}

pub(crate) fn broadcast_channel_take(rt: &mut Runtime, value: &Value) -> Option<Option<Value>> {
    let id = broadcast_channel_id(rt, value)?;
    let ir = BROADCAST_CHANNELS.with(|channels| {
        channels
            .borrow_mut()
            .get_mut(&id)
            .and_then(|channel| channel.queue.pop_front())
    });
    Some(ir.and_then(|ir| value_from_send_ir(rt, &ir).ok()))
}

fn broadcast_channel_enqueue_local(rt: &mut Runtime, id: u64, ir: SendIr) {
    let queued = BROADCAST_CHANNELS.with(|channels| {
        let mut channels = channels.borrow_mut();
        match channels.get_mut(&id) {
            Some(channel) => {
                channel.queue.push_back(ir);
                true
            }
            None => false,
        }
    });
    if queued && !BROADCAST_DRAIN_SCHEDULED.with(|flag| flag.replace(true)) {
        rt.enqueue_macrotask_rooted("broadcastchannel.dispatch", vec![], |rt| {
            broadcast_channel_drain(rt)
        });
    }
}

thread_local! {
    static BROADCAST_DRAIN_SCHEDULED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn broadcast_channel_drain(rt: &mut Runtime) -> Result<(), RuntimeError> {
    BROADCAST_DRAIN_SCHEDULED.with(|flag| flag.set(false));
    let mut ids: Vec<u64> =
        BROADCAST_CHANNELS.with(|channels| channels.borrow().keys().copied().collect());
    ids.sort_unstable();
    for id in ids {
        loop {
            let next = BROADCAST_CHANNELS.with(|channels| {
                let mut channels = channels.borrow_mut();
                let channel = channels.get_mut(&id)?;
                channel.queue.pop_front().map(|ir| (channel.object, ir))
            });
            let Some((object, ir)) = next else {
                break;
            };
            let data = value_from_send_ir(rt, &ir).unwrap_or(Value::Undefined);
            let Some(event) = broadcast_channel_message_event(rt, data) else {
                continue;
            };
            let dispatch = rt.object_get(object, "dispatchEvent");
            if rt.is_callable(&dispatch) {
                if let Err(error) = rt.call_function(dispatch, Value::Object(object), vec![event]) {
                    let pending = BROADCAST_CHANNELS.with(|channels| {
                        channels
                            .borrow()
                            .values()
                            .any(|channel| !channel.queue.is_empty())
                    });
                    if pending && !BROADCAST_DRAIN_SCHEDULED.with(|flag| flag.replace(true)) {
                        rt.enqueue_macrotask_rooted("broadcastchannel.dispatch", vec![], |rt| {
                            broadcast_channel_drain(rt)
                        });
                    }
                    return Err(error);
                }
            }
        }
    }
    Ok(())
}

fn broadcast_channel_message_event(rt: &mut Runtime, data: Value) -> Option<Value> {
    let message_type = Value::String(Rc::new(JsString::from("message")));
    let Value::Object(event_ctor) = rt.global_get("Event") else {
        return None;
    };
    if let ctor @ Value::Object(_) = rt.global_get("MessageEvent") {
        let ctor_for_proto = ctor.clone();
        let init = new_object(rt);
        rt.object_set(init, "data".into(), data.clone());

        if let Ok(Value::Object(event)) =
            rt.construct(ctor, vec![message_type.clone(), Value::Object(init)])
        {
            if !rt.obj(event).has_own_str("__cruft_event_brand") {
                rt.set_engine_sentinel(event, "__cruft_event_brand", Value::Boolean(true));
            }
            if matches!(rt.object_get(event, "type"), Value::Undefined) {
                rt.object_set(event, "type".into(), message_type.clone());
            }

            if let Value::Object(ctor) = &ctor_for_proto {
                if let Value::Object(prototype) = rt.object_get(*ctor, "prototype") {
                    rt.set_object_prototype_internal(event, Some(prototype));
                }
            }
            return Some(Value::Object(event));
        }
    }
    let event = rt
        .construct(Value::Object(event_ctor), vec![message_type])
        .ok()?;
    if let Value::Object(event_object) = &event {
        rt.set_engine_sentinel(*event_object, "data", data);
    }
    Some(event)
}

fn broadcast_channel_close(rt: &mut Runtime, id: u64) {
    let removed = BROADCAST_CHANNELS.with(|channels| channels.borrow_mut().remove(&id));
    if let Some(channel) = removed {
        if let Ok(mut registry) = broadcast_channel_registry().lock() {
            if let Some(entries) = registry.get_mut(&channel.name) {
                entries.retain(|(entry, _)| *entry != id);
                if entries.is_empty() {
                    registry.remove(&channel.name);
                }
            }
        }
        rt.release_host_roots(&format!("__cruft_broadcast_channel_{id}"));
    }
}

pub(crate) fn install_broadcast_channel(rt: &mut Runtime) {
    let natives = new_object(rt);

    let _natives_root = rt.push_temporary_value_roots(&[Value::Object(natives)]);
    register_method(rt, natives, "open", |rt, args| {
        let name = match args.first() {
            Some(Value::String(name)) => name.as_str().to_string(),
            _ => String::new(),
        };
        let Some(Value::Object(object)) = args.get(1).cloned() else {
            return Ok(Value::Undefined);
        };
        let id = NEXT_BROADCAST_CHANNEL_ID.fetch_add(1, Ordering::Relaxed);
        rt.set_engine_sentinel(
            object,
            "__cruft_broadcast_channel_id",
            Value::Number(id as f64),
        );
        rt.retain_host_roots(
            format!("__cruft_broadcast_channel_{id}"),
            vec![Value::Object(object)],
        );
        BROADCAST_CHANNELS.with(|channels| {
            channels.borrow_mut().insert(
                id,
                BroadcastChannelLocal {
                    object,
                    name: name.clone(),
                    refed: true,
                    queue: std::collections::VecDeque::new(),
                },
            )
        });
        if let Ok(mut registry) = broadcast_channel_registry().lock() {
            registry.entry(name).or_default().push((id, rt.agent_id()));
        }
        Ok(Value::Number(id as f64))
    });
    register_method(rt, natives, "post", |rt, args| {
        let Some(Value::Number(id)) = args.first() else {
            return Ok(Value::Undefined);
        };
        let id = *id as u64;
        let message = args.get(1).cloned().unwrap_or(Value::Undefined);

        let mut routes = Vec::new();
        let mut file_routes = Vec::new();
        let mut abort_routes = Vec::new();
        let lowered = lower_same_agent_message_ports(
            rt,
            &message,
            &[],
            &mut routes,
            &mut file_routes,
            &mut abort_routes,
        )?;

        let ir = match send_ir_from_value(rt, &lowered) {
            Ok(ir) => ir,
            Err(RuntimeError::TypeError(message)) if message.contains("Symbol") => {
                let shown = match &lowered {
                    Value::Symbol(_) => match rt.global_get("String") {
                        string if rt.is_callable(&string) => {
                            match rt.call_function(string, Value::Undefined, vec![lowered.clone()])
                            {
                                Ok(Value::String(text)) => text.as_str().to_string(),
                                _ => "Symbol()".to_string(),
                            }
                        }
                        _ => "Symbol()".to_string(),
                    },
                    _ => "Symbol()".to_string(),
                };
                return Err(data_clone_error(
                    rt,
                    &format!("{shown} could not be cloned."),
                ));
            }
            Err(error) => return Err(error),
        };
        let Some(name) = BROADCAST_CHANNELS.with(|channels| {
            channels
                .borrow()
                .get(&id)
                .map(|channel| channel.name.clone())
        }) else {
            return Ok(Value::Undefined);
        };
        let targets = broadcast_channel_registry()
            .lock()
            .map(|registry| registry.get(&name).cloned().unwrap_or_default())
            .unwrap_or_default();
        let me = rt.agent_id();
        for (target, agent) in targets {
            if target == id {
                continue;
            }
            if agent == me {
                broadcast_channel_enqueue_local(rt, target, ir.clone());
            } else {
                let ir = ir.clone();
                let ir_parked = ir.clone();
                let posted = rusty_js_runtime::agent_scheduler::AgentScheduler::global()
                    .post_completion(
                        agent,
                        Box::new(move |target_rt| {
                            broadcast_channel_enqueue_local(target_rt, target, ir)
                        }),
                    );
                if !posted {

                    if let Ok(mut pending) = broadcast_channel_pending().lock() {
                        pending.entry(agent).or_default().push((target, ir_parked));
                    }
                }
            }
        }
        Ok(Value::Undefined)
    });
    register_method(rt, natives, "close", |rt, args| {
        if let Some(Value::Number(id)) = args.first() {
            broadcast_channel_close(rt, *id as u64);
        }
        Ok(Value::Undefined)
    });
    register_method(rt, natives, "ref", |_rt, args| {
        if let (Some(Value::Number(id)), Some(Value::Boolean(refed))) = (args.first(), args.get(1))
        {
            let id = *id as u64;
            let refed = *refed;
            BROADCAST_CHANNELS.with(|channels| {
                if let Some(channel) = channels.borrow_mut().get_mut(&id) {
                    channel.refed = refed;
                }
            });
        }
        Ok(Value::Undefined)
    });
    let factory = rt.run_script(
        r#"globalThis.__cruft_broadcast_channel_factory = (function (n) {
  const kName = Symbol('kName');
  const kId = Symbol('kId');
  const kOnMessage = Symbol('kOnMessage');
  const kOnMessageError = Symbol('kOnMessageError');
  const invalidThis = () => {
    const e = new TypeError('Value of "this" must be of type BroadcastChannel');
    e.code = 'ERR_INVALID_THIS';
    return e;
  };
  const missing = (name) => {
    const e = new TypeError(`The "${name}" argument must be specified`);
    e.code = 'ERR_MISSING_ARGS';
    return e;
  };
  class BroadcastChannel extends EventTarget {
    constructor(name) {
      if (arguments.length === 0) throw missing('name');
      const text = `${name}`;
      super();
      this[kName] = text;
      this[kOnMessage] = null;
      this[kOnMessageError] = null;
      this[kId] = n.open(text, this);
    }
    get name() {
      if (!(this instanceof BroadcastChannel) || this[kName] === undefined) throw invalidThis();
      return this[kName];
    }
    close() {
      if (!(this instanceof BroadcastChannel) || this[kName] === undefined) throw invalidThis();
      if (this[kId] === undefined) return;
      n.close(this[kId]);
      this[kId] = undefined;
    }
    postMessage(message) {
      if (!(this instanceof BroadcastChannel) || this[kName] === undefined) throw invalidThis();
      if (arguments.length === 0) throw missing('message');
      if (this[kId] === undefined) throw new DOMException('BroadcastChannel is closed.', 'InvalidStateError');
      n.post(this[kId], message);
    }
    ref() {
      if (!(this instanceof BroadcastChannel) || this[kName] === undefined) throw invalidThis();
      if (this[kId] !== undefined) n.ref(this[kId], true);
      return this;
    }
    unref() {
      if (!(this instanceof BroadcastChannel) || this[kName] === undefined) throw invalidThis();
      if (this[kId] !== undefined) n.ref(this[kId], false);
      return this;
    }
    get onmessage() { return this[kOnMessage]; }
    set onmessage(fn) {
      if (this[kOnMessage]) this.removeEventListener('message', this[kOnMessage]);
      this[kOnMessage] = typeof fn === 'function' ? fn : null;
      if (this[kOnMessage]) this.addEventListener('message', this[kOnMessage]);
    }
    get onmessageerror() { return this[kOnMessageError]; }
    set onmessageerror(fn) {
      if (this[kOnMessageError]) this.removeEventListener('messageerror', this[kOnMessageError]);
      this[kOnMessageError] = typeof fn === 'function' ? fn : null;
      if (this[kOnMessageError]) this.addEventListener('messageerror', this[kOnMessageError]);
    }
    [Symbol.for('nodejs.util.inspect.custom')](depth, options, inspect) {
      if (!(this instanceof BroadcastChannel) || this[kName] === undefined) throw invalidThis();
      if (depth < 0) return 'BroadcastChannel';
      const active = this[kId] !== undefined;
      return `BroadcastChannel { name: ${inspect(this[kName], options)}, active: ${active} }`;
    }
  }
  Object.defineProperty(BroadcastChannel.prototype, Symbol.toStringTag, {
    value: 'BroadcastChannel', configurable: true,
  });
  return BroadcastChannel;
})"#,
        "cruft:broadcast-channel",
    );

    let factory = factory.map(|_| rt.global_get("__cruft_broadcast_channel_factory"));
    let _ = rt.run_script(
        "delete globalThis.__cruft_broadcast_channel_factory;",
        "cruft:broadcast-channel",
    );
    if let Ok(factory) = factory {
        if rt.is_callable(&factory) {
            if let Ok(Value::Object(ctor)) =
                rt.call_function(factory, Value::Undefined, vec![Value::Object(natives)])
            {
                rt.define_global_property("BroadcastChannel", Value::Object(ctor));
            }
        }
    }
}

#[cfg(target_os = "linux")]
fn worker_thread_cpu_usage_us(tid: i32) -> Option<(f64, f64)> {
    if tid <= 0 {
        return None;
    }
    let stat = std::fs::read_to_string(format!("/proc/self/task/{tid}/stat")).ok()?;

    let rest = &stat[stat.rfind(')')? + 2..];
    let fields: Vec<&str> = rest.split_whitespace().collect();

    let utime: f64 = fields.get(11)?.parse().ok()?;
    let stime: f64 = fields.get(12)?.parse().ok()?;
    let ticks = unsafe { libc::sysconf(libc::_SC_CLK_TCK) } as f64;
    if ticks <= 0.0 {
        return None;
    }
    Some((utime * 1_000_000.0 / ticks, stime * 1_000_000.0 / ticks))
}

#[cfg(not(target_os = "linux"))]
fn worker_thread_cpu_usage_us(_tid: i32) -> Option<(f64, f64)> {
    None
}
