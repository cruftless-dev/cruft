
use crate::net::{install_emitter, net_buffer_from_bytes, net_emit};
use crate::register::{make_callable_rooted, new_object, register_method};
use rusty_js_runtime::caps::{self, ModuleId, ModuleProvenance};
use rusty_js_runtime::promise::{new_promise, reject_promise, resolve_promise};
use rusty_js_runtime::value::{Object, ObjectRef};
use rusty_js_runtime::{AgentId, HostEnqueuePhase, Runtime, RuntimeError, Value};
use std::cell::RefCell;
use std::io::{Read, Write};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub struct Outcome {

    pub pid: Option<u32>,
    pub code: Option<i32>,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub signal: Option<String>,
    pub timed_out: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SyncStdio {
    Pipe,
    Inherit,
    Ignore,
}

#[derive(Clone, Copy)]
pub struct SyncStdioConfig {
    pub stdin: SyncStdio,
    pub stdout: SyncStdio,
    pub stderr: SyncStdio,
}

impl SyncStdioConfig {
    pub const PIPED: Self = Self {
        stdin: SyncStdio::Pipe,
        stdout: SyncStdio::Pipe,
        stderr: SyncStdio::Pipe,
    };
}

pub fn require_spawn(rt: &mut Runtime, program: &str) -> Result<(), RuntimeError> {
    if crate::permission::enabled() && !crate::permission::has("child", None) {
        let message = "Access to this API has been restricted. Use --allow-child-process to manage permissions.";
        if let Some(error) = rusty_js_runtime::intrinsics::make_error_instance(rt, "Error", message)
        {
            rt.object_set(
                error,
                "code".into(),
                Value::String(std::rc::Rc::new(rusty_js_runtime::value::JsString::from(
                    "ERR_ACCESS_DENIED",
                ))),
            );
            rt.object_set(
                error,
                "permission".into(),
                Value::String(std::rc::Rc::new(rusty_js_runtime::value::JsString::from(
                    "ChildProcess",
                ))),
            );
            rt.object_set(
                error,
                "resource".into(),
                Value::String(std::rc::Rc::new(rusty_js_runtime::value::JsString::from(
                    program,
                ))),
            );
            return Err(RuntimeError::Thrown(Value::Object(error)));
        }
        return Err(RuntimeError::TypeError(message.into()));
    }
    let url = rt.current_module_url.last().cloned().unwrap_or_default();
    let provenance = if url.contains("/node_modules/") {
        ModuleProvenance::Dependency
    } else if url.starts_with("node:") || url.starts_with("cruft:") {
        ModuleProvenance::Builtin
    } else {
        ModuleProvenance::Application
    };
    let caller = ModuleId { url, provenance };
    rt.caps
        .require_process(
            &caps::Process::none(),
            caps::ProcessOp::Spawn {
                program: program.to_string(),
            },
            &caller,
        )
        .map_err(|e| RuntimeError::TypeError(e.to_string()))
}

pub fn run_sync(
    program: &str,
    args: &[String],
    cwd: Option<&str>,
    shell: bool,
) -> Result<Outcome, String> {
    let mut cmd = build_command(program, args, cwd, shell, None, None);
    let out = cmd.output().map_err(|e| format!("spawn: {e}"))?;
    Ok(Outcome {

        pid: None,
        code: out.status.code(),
        stdout: out.stdout,
        stderr: out.stderr,
        signal: exit_signal_name(&out.status),
        timed_out: false,
    })
}

fn build_command(
    program: &str,
    args: &[String],
    cwd: Option<&str>,
    shell: bool,
    env: Option<&[(String, String)]>,
    argv0: Option<&str>,
) -> Command {
    build_command_with_shell(program, args, cwd, shell, None, env, argv0)
}

fn build_command_with_shell(
    program: &str,
    args: &[String],
    cwd: Option<&str>,
    shell: bool,
    shell_path: Option<&str>,
    env: Option<&[(String, String)]>,
    argv0: Option<&str>,
) -> Command {
    let mut cmd = if shell {
        let (default_shell, flag) = if cfg!(windows) {
            ("cmd", "/C")
        } else {
            ("/bin/sh", "-c")
        };
        let mut c = Command::new(shell_path.unwrap_or(default_shell));
        c.arg(flag).arg(program);
        c
    } else {
        let mut c = Command::new(program);
        c.args(args);
        c
    };
    if let Some(d) = cwd {
        cmd.current_dir(d);
    }
    if let Some(env) = env {
        cmd.env_clear();
        cmd.envs(env.iter().map(|(k, v)| (k, v)));
    }
    #[cfg(unix)]
    if !shell {
        if let Some(argv0) = argv0 {
            use std::os::unix::process::CommandExt;
            cmd.arg0(argv0);
        }
    }
    cmd
}

struct PipeReader {
    buffer: std::sync::Arc<std::sync::Mutex<Vec<u8>>>,
    handle: JoinHandle<()>,
}

impl PipeReader {
    fn join(self) -> Vec<u8> {
        let PipeReader { buffer, handle } = self;
        let _ = handle.join();
        let bytes = buffer.lock().map(|b| b.clone()).unwrap_or_default();
        bytes
    }
    fn snapshot(&self) -> Vec<u8> {
        self.buffer.lock().map(|b| b.clone()).unwrap_or_default()
    }
}

fn pipe_reader<T: Read + Send + 'static>(mut pipe: T) -> PipeReader {
    let buffer = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let sink = buffer.clone();
    let handle = std::thread::spawn(move || {
        let mut chunk = [0u8; 8192];
        loop {
            match pipe.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    if let Ok(mut b) = sink.lock() {
                        b.extend_from_slice(&chunk[..n]);
                    }
                }
            }
        }
    });
    PipeReader { buffer, handle }
}

fn normalize_kill_signal(signal: Option<&str>) -> &'static str {
    match signal.unwrap_or("SIGTERM") {
        "SIGKILL" | "KILL" => "SIGKILL",
        "SIGINT" | "INT" => "SIGINT",
        "SIGTERM" | "TERM" => "SIGTERM",
        _ => "SIGTERM",
    }
}

#[cfg(unix)]
fn signal_number(signal: &str) -> Option<libc::c_int> {
    Some(match signal {
        "SIGHUP" => libc::SIGHUP,
        "SIGINT" => libc::SIGINT,
        "SIGQUIT" => libc::SIGQUIT,
        "SIGILL" => libc::SIGILL,
        "SIGTRAP" => libc::SIGTRAP,
        "SIGABRT" => libc::SIGABRT,
        "SIGFPE" => libc::SIGFPE,
        "SIGKILL" => libc::SIGKILL,
        "SIGBUS" => libc::SIGBUS,
        "SIGSEGV" => libc::SIGSEGV,
        "SIGPIPE" => libc::SIGPIPE,
        "SIGALRM" => libc::SIGALRM,
        "SIGTERM" => libc::SIGTERM,
        "SIGUSR1" => libc::SIGUSR1,
        "SIGUSR2" => libc::SIGUSR2,
        "SIGWINCH" => libc::SIGWINCH,
        _ => return None,
    })
}

#[cfg(unix)]
fn exit_signal_name(status: &ExitStatus) -> Option<String> {
    use std::os::unix::process::ExitStatusExt;
    let num = status.signal()?;
    Some(
        match num {
            libc::SIGHUP => "SIGHUP",
            libc::SIGINT => "SIGINT",
            libc::SIGQUIT => "SIGQUIT",
            libc::SIGILL => "SIGILL",
            libc::SIGTRAP => "SIGTRAP",
            libc::SIGABRT => "SIGABRT",
            libc::SIGBUS => "SIGBUS",
            libc::SIGFPE => "SIGFPE",
            libc::SIGKILL => "SIGKILL",
            libc::SIGUSR1 => "SIGUSR1",
            libc::SIGSEGV => "SIGSEGV",
            libc::SIGUSR2 => "SIGUSR2",
            libc::SIGWINCH => "SIGWINCH",
            libc::SIGPIPE => "SIGPIPE",
            libc::SIGALRM => "SIGALRM",
            libc::SIGTERM => "SIGTERM",
            other => return Some(format!("SIG{other}")),
        }
        .to_string(),
    )
}

#[cfg(not(unix))]
fn exit_signal_name(_status: &ExitStatus) -> Option<String> {
    None
}

fn request_child_termination(child: &mut Child, signal: &str) {
    #[cfg(unix)]
    {

        let sig = signal_number(signal).unwrap_or(libc::SIGTERM);
        let rc = unsafe { libc::kill(child.id() as libc::pid_t, sig) };
        if rc != 0 {
            let _ = child.kill();
        }
    }
    #[cfg(not(unix))]
    {
        let _ = signal;
        let _ = child.kill();
    }
}

fn wait_after_timeout(child: &mut Child, signal: &str) -> Result<ExitStatus, String> {
    request_child_termination(child, signal);
    let grace = Instant::now() + Duration::from_millis(250);
    loop {
        if let Some(status) = child.try_wait().map_err(|e| format!("spawn: {e}"))? {
            return Ok(status);
        }
        if Instant::now() >= grace {
            let _ = child.kill();
            return child.wait().map_err(|e| format!("spawn: {e}"));
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

pub fn run_sync_with_timeout(
    program: &str,
    args: &[String],
    cwd: Option<&str>,
    shell: bool,
    timeout_ms: Option<u64>,
    kill_signal: Option<&str>,
) -> Result<Outcome, String> {
    run_sync_with_options(
        program,
        args,
        cwd,
        shell,
        timeout_ms,
        kill_signal,
        None,
        None,
    )
}

pub fn run_sync_with_options(
    program: &str,
    args: &[String],
    cwd: Option<&str>,
    shell: bool,
    timeout_ms: Option<u64>,
    kill_signal: Option<&str>,
    env: Option<&[(String, String)]>,
    input: Option<&[u8]>,
) -> Result<Outcome, String> {
    run_sync_with_options_argv0(
        program,
        args,
        cwd,
        shell,
        timeout_ms,
        kill_signal,
        env,
        input,
        None,
        SyncStdioConfig::PIPED,
    )
}

pub fn run_sync_with_options_argv0(
    program: &str,
    args: &[String],
    cwd: Option<&str>,
    shell: bool,
    timeout_ms: Option<u64>,
    kill_signal: Option<&str>,
    env: Option<&[(String, String)]>,
    input: Option<&[u8]>,
    argv0: Option<&str>,
    stdio: SyncStdioConfig,
) -> Result<Outcome, String> {
    run_sync_with_options_argv0_shell_path(
        program,
        args,
        cwd,
        shell,
        None,
        timeout_ms,
        kill_signal,
        env,
        input,
        argv0,
        stdio,
    )
}

pub fn run_sync_with_options_argv0_shell_path(
    program: &str,
    args: &[String],
    cwd: Option<&str>,
    shell: bool,
    shell_path: Option<&str>,
    timeout_ms: Option<u64>,
    kill_signal: Option<&str>,
    env: Option<&[(String, String)]>,
    input: Option<&[u8]>,
    argv0: Option<&str>,
    stdio: SyncStdioConfig,
) -> Result<Outcome, String> {
    let mut cmd = build_command_with_shell(program, args, cwd, shell, shell_path, env, argv0);
    let to_stdio = |mode| match mode {
        SyncStdio::Pipe => Stdio::piped(),
        SyncStdio::Inherit => Stdio::inherit(),
        SyncStdio::Ignore => Stdio::null(),
    };
    cmd.stdin(if input.is_some() {
        Stdio::piped()
    } else {
        to_stdio(stdio.stdin)
    })
    .stdout(to_stdio(stdio.stdout))
    .stderr(to_stdio(stdio.stderr));
    let mut child = cmd.spawn().map_err(|e| format!("spawn: {e}"))?;

    let pid = child.id();
    if let Some(bytes) = input {
        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(bytes)
                .map_err(|e| format!("spawn: stdin: {e}"))?;
        }
    }
    let stdout = child.stdout.take().map(pipe_reader);
    let stderr = child.stderr.take().map(pipe_reader);
    let (status, timed_out) = if let Some(timeout_ms) = timeout_ms {
        let deadline = Instant::now() + Duration::from_millis(timeout_ms);
        let signal = normalize_kill_signal(kill_signal);
        let mut timed_out = false;
        let status = loop {
            if let Some(status) = child.try_wait().map_err(|e| format!("spawn: {e}"))? {
                break status;
            }
            if Instant::now() >= deadline {
                timed_out = true;
                break wait_after_timeout(&mut child, signal)?;
            }
            std::thread::sleep(Duration::from_millis(5));
        };
        (status, timed_out)
    } else {
        (child.wait().map_err(|e| format!("spawn: {e}"))?, false)
    };

    let collect = |reader: Option<PipeReader>| match reader {
        Some(reader) if timed_out => {
            std::thread::sleep(Duration::from_millis(5));
            reader.snapshot()
        }
        Some(reader) => reader.join(),
        None => Vec::new(),
    };
    let stdout = collect(stdout);
    let stderr = collect(stderr);
    Ok(Outcome {
        pid: Some(pid),
        code: status.code(),
        stdout,
        stderr,
        signal: if timed_out {
            Some(normalize_kill_signal(kill_signal).to_string())
        } else {
            exit_signal_name(&status)
        },
        timed_out,
    })
}

pub fn outcome_to_js(rt: &mut Runtime, o: Outcome, as_bytes: bool) -> Value {
    let obj = new_object(rt);
    let _obj_root = rt.push_temporary_value_roots(&[Value::Object(obj)]);
    rt.object_set(
        obj,
        "code".into(),
        match o.code {
            Some(c) => Value::Number(c as f64),
            None => Value::Null,
        },
    );
    let to_val = |rt: &mut Runtime, bytes: Vec<u8>| -> Value {
        if as_bytes {
            Value::Object(rt.alloc_uint8_array_from_bytes(&bytes))
        } else {
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                String::from_utf8_lossy(&bytes).into_owned(),
            )))
        }
    };
    let so = to_val(rt, o.stdout);
    rt.object_set(obj, "stdout".into(), so);
    let se = to_val(rt, o.stderr);
    rt.object_set(obj, "stderr".into(), se);
    Value::Object(obj)
}

fn spawn_error(rt: &mut Runtime, msg: &str) -> Value {
    let ctor = rt.global_get("Error");
    match rt.construct(
        ctor,
        vec![Value::String(Rc::new(
            rusty_js_runtime::value::JsString::from(msg.to_string()),
        ))],
    ) {
        Ok(v) => v,
        _ => Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            msg.to_string(),
        ))),
    }
}

pub fn parse_args(
    rt: &mut Runtime,
    args: &[Value],
) -> Result<(String, Vec<String>, Option<String>, bool, bool), RuntimeError> {
    let program = match args.first() {
        Some(Value::String(s)) => s.to_string(),
        _ => {
            return Err(RuntimeError::TypeError(
                "spawn: program must be a string".into(),
            ))
        }
    };
    let mut arglist = Vec::new();
    let mut opts: Option<rusty_js_runtime::value::ObjectRef> = None;
    match args.get(1) {
        Some(Value::Object(id)) if rt.typed_array_views.get(id).is_none() => {

            let len = rt.array_length(*id);
            if len > 0 || matches!(rt.object_get(*id, "length"), Value::Number(_)) {
                for i in 0..len {
                    if let Value::String(s) = rt.object_get(*id, &i.to_string()) {
                        arglist.push(s.to_string());
                    }
                }
                if let Some(Value::Object(o)) = args.get(2) {
                    opts = Some(*o);
                }
            } else {
                opts = Some(*id);
            }
        }
        _ => {}
    }
    let (mut cwd, mut shell, mut as_bytes) = (None, false, false);
    if let Some(o) = opts {
        if let Value::String(c) = rt.object_get(o, "cwd") {
            cwd = Some(c.to_string());
        }
        shell = matches!(rt.object_get(o, "shell"), Value::Boolean(true));
        as_bytes = matches!(rt.object_get(o, "bytes"), Value::Boolean(true));
    }
    Ok((program, arglist, cwd, shell, as_bytes))
}

#[derive(Default)]
struct ChildShared {
    stdout: Vec<u8>,
    stderr: Vec<u8>,
    timed_out: bool,
}

struct ChildRecord {
    agent_id: AgentId,
    child: std::process::Child,
    shared: Arc<Mutex<ChildShared>>,
    readers: Vec<JoinHandle<()>>,
    stdin: Option<std::process::ChildStdin>,
    stdin_pending: Vec<u8>,
    stdin_pending_head: usize,
    stdin_callbacks: Vec<Value>,
    stdin_end_requested: bool,
    child_obj: ObjectRef,
    stdin_obj: ObjectRef,
    stdout_obj: ObjectRef,
    stderr_obj: ObjectRef,
    realm: usize,
    buffer_mode: bool,
    exec_cmd: String,
    deadline: Option<Instant>,
    kill_signal: String,
    timed_out: bool,

    reaped_status: Option<ExitStatus>,
    exit_done: bool,
    unrefed: bool,
}

#[derive(Clone, Copy)]
pub struct StdioConfig {
    pub stdin_ignore: bool,
    pub stdout_ignore: bool,
    pub stderr_ignore: bool,
    pub stdin_inherit: bool,
    pub stdout_inherit: bool,
    pub stderr_inherit: bool,

    pub stdin_source: Option<ObjectRef>,

    pub stdout_socket: Option<ObjectRef>,

    pub stdout_child_stdin: Option<ObjectRef>,
}

impl StdioConfig {
    pub const PIPED: Self = Self {
        stdin_ignore: false,
        stdout_ignore: false,
        stderr_ignore: false,
        stdin_inherit: false,
        stdout_inherit: false,
        stderr_inherit: false,
        stdin_source: None,
        stdout_socket: None,
        stdout_child_stdin: None,
    };
}

thread_local! {
    static CHILDREN: RefCell<Vec<Option<ChildRecord>>> = const { RefCell::new(Vec::new()) };
    static PIPE_BRIDGES: RefCell<Vec<PipeBridge>> = const { RefCell::new(Vec::new()) };
}

struct PipeBridge {
    agent_id: AgentId,
    source: ObjectRef,
    sink: usize,
}

pub fn collect_roots(roots: &mut Vec<ObjectRef>) {
    collect_roots_for_agent(AgentId::DEFAULT, roots);
}

pub fn collect_roots_for_runtime(rt: &Runtime, roots: &mut Vec<ObjectRef>) {
    collect_roots_for_agent(rt.agent_id(), roots);
}

fn collect_roots_for_agent(agent_id: AgentId, roots: &mut Vec<ObjectRef>) {
    CHILDREN.with(|v| {
        for rec in v.borrow().iter().flatten() {
            if rec.agent_id != agent_id {
                continue;
            }
            roots.push(rec.child_obj);
            roots.push(rec.stdin_obj);
            roots.push(rec.stdout_obj);
            roots.push(rec.stderr_obj);
        }
    });
    PIPE_BRIDGES.with(|v| {
        for bridge in v.borrow().iter() {
            if bridge.agent_id == agent_id {
                roots.push(bridge.source);
            }
        }
    });
}

fn forward_pipe_chunk(rt: &Runtime, source: ObjectRef, bytes: &[u8]) {
    let sinks: Vec<usize> = PIPE_BRIDGES.with(|bridges| {
        bridges
            .borrow()
            .iter()
            .filter_map(|bridge| {
                (bridge.agent_id == rt.agent_id() && bridge.source == source).then_some(bridge.sink)
            })
            .collect()
    });
    if sinks.is_empty() {
        return;
    }
    CHILDREN.with(|children| {
        let mut children = children.borrow_mut();
        for sink in sinks {
            if let Some(Some(rec)) = children.get_mut(sink) {
                queue_child_stdin(rec, bytes, false);
            }
        }
    });
}

fn close_pipe_sinks(rt: &Runtime, source: ObjectRef) {
    let sinks: Vec<usize> = PIPE_BRIDGES.with(|bridges| {
        let mut bridges = bridges.borrow_mut();
        let mut sinks = Vec::new();
        bridges.retain(|bridge| {
            if bridge.agent_id == rt.agent_id() && bridge.source == source {
                sinks.push(bridge.sink);
                false
            } else {
                true
            }
        });
        sinks
    });
    CHILDREN.with(|children| {
        let mut children = children.borrow_mut();
        for sink in sinks {
            if let Some(Some(rec)) = children.get_mut(sink) {
                queue_child_stdin(rec, &[], true);
            }
        }
    });
}

const CHILD_STDIN_HIGH_WATER_MARK: usize = 64 * 1024;

fn queue_child_stdin(rec: &mut ChildRecord, bytes: &[u8], end: bool) {
    if !bytes.is_empty() && !rec.stdin_end_requested {
        if rec.stdin_pending_head == rec.stdin_pending.len() {
            rec.stdin_pending.clear();
            rec.stdin_pending_head = 0;
        }
        rec.stdin_pending.extend_from_slice(bytes);
    }
    if end {
        rec.stdin_end_requested = true;
    }
}

fn flush_child_stdin(rec: &mut ChildRecord) -> bool {
    let mut progressed = false;
    while rec.stdin_pending_head < rec.stdin_pending.len() {
        let Some(stdin) = rec.stdin.as_mut() else {
            break;
        };
        match stdin.write(&rec.stdin_pending[rec.stdin_pending_head..]) {
            Ok(0) => break,
            Ok(written) => {
                rec.stdin_pending_head += written;
                progressed = true;
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => break,
            Err(_) => {
                rec.stdin_pending_head = rec.stdin_pending.len();
                break;
            }
        }
    }
    if rec.stdin_pending_head == rec.stdin_pending.len() {
        rec.stdin_pending.clear();
        rec.stdin_pending_head = 0;
        if rec.stdin_end_requested {
            rec.stdin.take();
            progressed = true;
        }
    }
    progressed
}

fn child_root_key(id: usize) -> String {
    format!("spawn:child:{id}")
}

fn retain_child_roots(rt: &mut Runtime, id: usize, rec: &ChildRecord) {
    let mut roots = vec![
        Value::Object(rec.child_obj),
        Value::Object(rec.stdin_obj),
        Value::Object(rec.stdout_obj),
        Value::Object(rec.stderr_obj),
    ];

    roots.extend(rec.stdin_callbacks.iter().cloned());
    rt.retain_host_roots(child_root_key(id), roots);
}

fn release_child_roots(rt: &mut Runtime, id: usize) {
    rt.release_host_roots(&child_root_key(id));
}

pub fn reap_ready_children(rt: &Runtime) {
    CHILDREN.with(|v| {
        let mut children = v.borrow_mut();
        let agent_id = rt.agent_id();
        for rec in children.iter_mut().filter_map(Option::as_mut) {
            if rec.exit_done || rec.agent_id != agent_id || rec.reaped_status.is_some() {
                continue;
            }
            if let Ok(Some(status)) = rec.child.try_wait() {
                rec.reaped_status = Some(status);
            }
        }
    });
}

pub(crate) fn install_child_stdio_readable(rt: &mut Runtime, stream: ObjectRef) {
    let buffer = rt.alloc_object(rusty_js_runtime::Object::new_array());
    rt.set_engine_sentinel(stream, "__child_readbuf", Value::Object(buffer));
    rt.set_engine_sentinel(stream, "__child_readhead", Value::Number(0.0));

    let handle = new_object(rt);
    register_method(rt, handle, "readStart", |_rt, _args| Ok(Value::Undefined));
    rt.object_set(stream, "_handle".into(), Value::Object(handle));
    rt.object_set(stream, "destroyed".into(), Value::Boolean(false));
    rt.object_set(stream, "readable".into(), Value::Boolean(true));
    register_method(rt, stream, "setEncoding", |rt, args| {
        if let (Value::Object(this), Some(Value::String(encoding))) =
            (rt.current_this(), args.first())
        {
            rt.set_engine_sentinel(this, "__child_encoding", Value::String(encoding.clone()));
        }
        Ok(rt.current_this())
    });

    register_method(rt, stream, "destroy", |rt, _args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(rt.current_this()),
        };
        if matches!(rt.object_get(this, "destroyed"), Value::Boolean(true)) {
            return Ok(Value::Object(this));
        }
        rt.object_set(this, "destroyed".into(), Value::Boolean(true));
        rt.object_set(this, "readable".into(), Value::Boolean(false));
        let close = rt.object_get(this, "emit");
        if rt.is_callable(&close) {
            rt.enqueue_host_phase_rooted(
                HostEnqueuePhase::HostCompletionMacrotask,
                "node:child_process.stdio.destroy",
                vec![this],
                move |rt| {
                    let emit = rt.object_get(this, "emit");
                    if rt.is_callable(&emit) {
                        let _ =
                            rt.call_function(emit, Value::Object(this), vec![js_string("close")]);
                    }
                    Ok(())
                },
            );
        }
        Ok(Value::Object(this))
    });
    register_method(rt, stream, "read", |rt, _args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Null),
        };
        let buffer = match rt.object_get(this, "__child_readbuf") {
            Value::Object(id) => id,
            _ => return Ok(Value::Null),
        };
        let head = match rt.object_get(this, "__child_readhead") {
            Value::Number(n) if n.is_finite() && n >= 0.0 => n as usize,
            _ => 0,
        };
        if head >= rt.array_length(buffer) {
            return Ok(Value::Null);
        }
        let chunk = rt.object_get(buffer, &head.to_string());
        rt.set_engine_sentinel(this, "__child_readhead", Value::Number((head + 1) as f64));
        Ok(chunk)
    });
    register_method(rt, stream, "pipe", |rt, args| {
        let source = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let dest = match args.first() {
            Some(Value::Object(id)) => *id,
            _ => return Ok(Value::Object(source)),
        };
        let on = rt.object_get(source, "on");
        if !rt.is_callable(&on) {
            return Ok(Value::Object(dest));
        }
        let event =
            |name: &str| Value::String(Rc::new(rusty_js_runtime::value::JsString::from(name)));
        let on_data =
            make_callable_rooted(rt, "child.stdio.pipe.data", vec![dest], move |rt, args| {
                let write = rt.object_get(dest, "write");
                if rt.is_callable(&write) {
                    let chunk = args.first().cloned().unwrap_or(Value::Undefined);
                    crate::host_callback::deliver_user_callback(
                        rt,
                        write,
                        Value::Object(dest),
                        vec![chunk],
                        None,
                    )?;
                }
                Ok(Value::Undefined)
            });
        let _ = rt.call_function(
            on.clone(),
            Value::Object(source),
            vec![event("data"), Value::Object(on_data)],
        );
        let on_end =
            make_callable_rooted(rt, "child.stdio.pipe.end", vec![dest], move |rt, _args| {
                let end = rt.object_get(dest, "end");
                if rt.is_callable(&end) {
                    crate::host_callback::deliver_user_callback(
                        rt,
                        end,
                        Value::Object(dest),
                        Vec::new(),
                        None,
                    )?;
                }
                Ok(Value::Undefined)
            });
        let _ = rt.call_function(
            on,
            Value::Object(source),
            vec![event("end"), Value::Object(on_end)],
        );
        Ok(Value::Object(dest))
    });
}

fn child_stdio_push(rt: &mut Runtime, stream: ObjectRef, chunk: Value) {
    let Value::Object(buffer) = rt.object_get(stream, "__child_readbuf") else {
        return;
    };
    let _roots = rt.push_temporary_value_roots(&[
        Value::Object(stream),
        Value::Object(buffer),
        chunk.clone(),
    ]);
    let len = rt.array_length(buffer);
    rt.object_set(buffer, len.to_string(), chunk);
    rt.object_set(buffer, "length".into(), Value::Number((len + 1) as f64));
}

fn child_stdio_event_chunk(rt: &mut Runtime, stream: ObjectRef, bytes: &[u8]) -> Value {
    let Value::String(encoding) = rt.object_get(stream, "__child_encoding") else {
        return net_buffer_from_bytes(rt, bytes);
    };
    match encoding.as_str().to_ascii_lowercase().as_str() {
        "utf8" | "utf-8" | "ascii" | "latin1" | "binary" => Value::String(Rc::new(
            rusty_js_runtime::value::JsString::from(String::from_utf8_lossy(bytes).into_owned()),
        )),
        _ => net_buffer_from_bytes(rt, bytes),
    }
}

fn write_bytes(rt: &mut Runtime, v: Option<&Value>) -> Vec<u8> {
    match v {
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
    }
}

fn child_id_of(rt: &Runtime, obj: ObjectRef) -> Option<usize> {
    match rt.object_get(obj, "__child_id") {
        Value::Number(n) => Some(n as usize),
        _ => None,
    }
}

#[cfg(unix)]
fn duplicate_child_stdin_for_stdout(
    rt: &Runtime,
    sink: ObjectRef,
) -> Result<std::os::fd::RawFd, String> {
    use std::os::fd::AsRawFd;

    let id = child_id_of(rt, sink).ok_or_else(|| "child stdin has no managed owner".to_string())?;
    CHILDREN.with(|children| {
        let children = children.borrow();
        let record = children
            .get(id)
            .and_then(Option::as_ref)
            .filter(|record| record.agent_id == rt.agent_id())
            .ok_or_else(|| "child stdin owner is no longer live".to_string())?;
        let stdin = record
            .stdin
            .as_ref()
            .ok_or_else(|| "child stdin is already closed".to_string())?;
        let duplicate = unsafe { libc::dup(stdin.as_raw_fd()) };
        if duplicate < 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        Ok(duplicate)
    })
}

fn js_string(s: &str) -> Value {
    Value::String(Rc::new(rusty_js_runtime::value::JsString::from(s)))
}

fn node_code_type_error(rt: &mut Runtime, code: &str, msg: &str) -> RuntimeError {
    match rusty_js_runtime::intrinsics::make_error_instance(rt, "TypeError", msg) {
        Some(id) => {
            rt.object_set(id, "code".into(), js_string(code));
            RuntimeError::Thrown(Value::Object(id))
        }
        None => RuntimeError::TypeError(msg.to_string()),
    }
}

pub fn spawn_child(
    rt: &mut Runtime,
    program: &str,
    args: &[String],
    cwd: Option<&str>,
    env: Option<&[(String, String)]>,
    shell: bool,
    buffer_mode: bool,
    exec_cb: Option<Value>,
    timeout_ms: Option<u64>,
    kill_signal: Option<&str>,
    credentials: Option<(Option<u32>, Option<u32>)>,
    stdio: StdioConfig,
) -> Result<ObjectRef, RuntimeError> {
    use std::process::Stdio;

    let spawn_profile_file = std::env::var_os("CRUFT_SPAWN_PROFILE_FILE");
    let spawn_profile_t0 = Instant::now();
    let spawn_profile_mark = |phase: &str| {
        let Some(path) = spawn_profile_file.as_ref() else {
            return;
        };
        use std::io::Write;
        if let Ok(mut sink) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
        {
            let _ = writeln!(
                sink,
                "cruft-spawn-profile: pid={} phase={} total_ms={:.3}",
                std::process::id(),
                phase,
                spawn_profile_t0.elapsed().as_secs_f64() * 1000.0,
            );
        }
    };
    let shell_program = if shell && !args.is_empty() {
        let mut parts = Vec::with_capacity(args.len() + 1);
        parts.push(program.to_string());
        parts.extend(args.iter().cloned());
        parts.join(" ")
    } else {
        program.to_string()
    };
    let exec_cmd = if shell || args.is_empty() {
        shell_program.clone()
    } else {
        let mut parts = Vec::with_capacity(args.len() + 1);
        parts.push(program.to_string());
        parts.extend(args.iter().cloned());
        parts.join(" ")
    };
    let mut cmd = if shell {
        let (sh, flag) = if cfg!(windows) {
            ("cmd", "/C")
        } else {
            ("/bin/sh", "-c")
        };
        let mut c = Command::new(sh);
        c.arg(flag).arg(shell_program.clone());
        c
    } else {
        let mut c = Command::new(program);
        c.args(args);
        c
    };
    if let Some(d) = cwd {
        cmd.current_dir(d);
    }
    if let Some(env) = env {
        cmd.env_clear();
        cmd.envs(env.iter().map(|(k, v)| (k, v)));
    }
    #[cfg(unix)]
    if let Some((uid, gid)) = credentials {
        use std::os::unix::process::CommandExt;
        if let Some(uid) = uid {
            cmd.uid(uid);
        }
        if let Some(gid) = gid {
            cmd.gid(gid);
        }
    }
    #[cfg(not(unix))]
    let _ = credentials;
    let select_stdio = |ignore, inherit| {
        if ignore {
            Stdio::null()
        } else if inherit {
            Stdio::inherit()
        } else {
            Stdio::piped()
        }
    };
    let stdout = if let Some(socket) = stdio.stdout_socket {
        #[cfg(unix)]
        {
            use std::os::fd::FromRawFd;
            let fd =
                crate::net::duplicate_socket_for_ipc_transfer(rt, socket).map_err(|error| {
                    RuntimeError::TypeError(format!("spawn stdout socket: {error}"))
                })?;
            unsafe { Stdio::from(std::fs::File::from_raw_fd(fd)) }
        }
        #[cfg(not(unix))]
        {
            let _ = socket;
            return Err(RuntimeError::TypeError(
                "spawn stdout socket is not supported on this platform".into(),
            ));
        }
    } else if let Some(sink) = stdio.stdout_child_stdin {
        #[cfg(unix)]
        {
            use std::os::fd::FromRawFd;
            let fd = duplicate_child_stdin_for_stdout(rt, sink).map_err(|error| {
                RuntimeError::TypeError(format!("spawn stdout child stdin: {error}"))
            })?;
            unsafe { Stdio::from(std::fs::File::from_raw_fd(fd)) }
        }
        #[cfg(not(unix))]
        {
            let _ = sink;
            return Err(RuntimeError::TypeError(
                "spawn stdout child stdin is not supported on this platform".into(),
            ));
        }
    } else {
        select_stdio(stdio.stdout_ignore, stdio.stdout_inherit)
    };
    cmd.stdin(select_stdio(stdio.stdin_ignore, stdio.stdin_inherit))
        .stdout(stdout)
        .stderr(select_stdio(stdio.stderr_ignore, stdio.stderr_inherit));
    let mut child = cmd.spawn().map_err(|e| {
        let code = if e.kind() == std::io::ErrorKind::PermissionDenied {
            "EPERM: "
        } else {
            ""
        };
        RuntimeError::TypeError(format!("spawn: {code}{e}"))
    })?;
    spawn_profile_mark("command_spawn");
    let pid = child.id();
    let shared = Arc::new(Mutex::new(ChildShared::default()));
    let mut readers = Vec::new();
    if let Some(mut o) = child.stdout.take() {
        let sh = shared.clone();
        readers.push(std::thread::spawn(move || {
            let mut buf = [0u8; 8192];
            loop {
                match o.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => sh.lock().unwrap().stdout.extend_from_slice(&buf[..n]),
                }
            }
        }));
    }
    if let Some(mut e) = child.stderr.take() {
        let sh = shared.clone();
        readers.push(std::thread::spawn(move || {
            let mut buf = [0u8; 8192];
            loop {
                match e.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => sh.lock().unwrap().stderr.extend_from_slice(&buf[..n]),
                }
            }
        }));
    }
    spawn_profile_mark("stdio_reader_start");
    let mut stdin = child.stdin.take();
    #[cfg(unix)]
    if let Some(stdin) = stdin.as_ref() {
        use std::os::fd::AsRawFd;
        let flags = unsafe { libc::fcntl(stdin.as_raw_fd(), libc::F_GETFL) };
        if flags >= 0 {
            unsafe { libc::fcntl(stdin.as_raw_fd(), libc::F_SETFL, flags | libc::O_NONBLOCK) };
        }
    }

    let realm = rt.current_realm;
    let child_obj = new_object(rt);
    install_emitter(rt, child_obj);

    if let Some(Value::Object(proto)) = rt
        .engine_helpers
        .get("__cruft_child_process_prototype")
        .cloned()
    {
        if let Some(emitter_proto) = rt.obj(child_obj).proto {
            rt.set_object_prototype_internal(proto, Some(emitter_proto));
        }
        let _ = rt.ordinary_set_prototype_of(child_obj, Some(proto));
    }
    rt.object_set(child_obj, "pid".into(), Value::Number(pid as f64));

    let spawnfile = if shell {
        if cfg!(windows) {
            "cmd"
        } else {
            "/bin/sh"
        }
    } else {
        program
    };
    let spawnargs = rt.alloc_object(Object::new_array());
    let mut public_argv = vec![spawnfile.to_string()];
    if shell {
        public_argv.push(if cfg!(windows) {
            "/C".into()
        } else {
            "-c".into()
        });
        public_argv.push(shell_program.clone());
    } else {
        public_argv.extend(args.iter().cloned());
    }
    for (index, value) in public_argv.iter().enumerate() {
        rt.object_set(spawnargs, index.to_string(), js_string(value));
    }
    rt.object_set(
        spawnargs,
        "length".into(),
        Value::Number(public_argv.len() as f64),
    );
    rt.object_set(child_obj, "spawnfile".into(), js_string(spawnfile));
    rt.object_set(child_obj, "spawnargs".into(), Value::Object(spawnargs));

    rt.object_set(child_obj, "killed".into(), Value::Boolean(false));
    rt.object_set(child_obj, "exitCode".into(), Value::Null);
    rt.object_set(child_obj, "signalCode".into(), Value::Null);

    rt.object_set(child_obj, "connected".into(), Value::Boolean(false));
    let stdout_obj = new_object(rt);
    install_emitter(rt, stdout_obj);
    install_child_stdio_readable(rt, stdout_obj);
    crate::stream::install_async_iterator(rt, stdout_obj);
    let stderr_obj = new_object(rt);
    install_emitter(rt, stderr_obj);
    install_child_stdio_readable(rt, stderr_obj);
    crate::stream::install_async_iterator(rt, stderr_obj);
    let stdin_obj = new_object(rt);
    install_emitter(rt, stdin_obj);

    rt.object_set(stdin_obj, "writable".into(), Value::Boolean(true));
    rt.object_set(stdin_obj, "readable".into(), Value::Boolean(false));
    rt.object_set(stdin_obj, "writableEnded".into(), Value::Boolean(false));
    rt.object_set(
        child_obj,
        "stdout".into(),
        if stdio.stdout_ignore {
            Value::Null
        } else {
            Value::Object(stdout_obj)
        },
    );
    rt.object_set(
        child_obj,
        "stderr".into(),
        if stdio.stderr_ignore {
            Value::Null
        } else {
            Value::Object(stderr_obj)
        },
    );
    rt.object_set(
        child_obj,
        "stdin".into(),
        if stdio.stdin_ignore {
            Value::Null
        } else {
            Value::Object(stdin_obj)
        },
    );

    let stdio_arr = rt.alloc_object(rusty_js_runtime::Object::new_array());
    rt.object_set(
        stdio_arr,
        "0".into(),
        if stdio.stdin_ignore {
            Value::Null
        } else {
            Value::Object(stdin_obj)
        },
    );
    rt.object_set(
        stdio_arr,
        "1".into(),
        if stdio.stdout_ignore {
            Value::Null
        } else {
            Value::Object(stdout_obj)
        },
    );
    rt.object_set(
        stdio_arr,
        "2".into(),
        if stdio.stderr_ignore {
            Value::Null
        } else {
            Value::Object(stderr_obj)
        },
    );
    rt.object_set(stdio_arr, "length".into(), Value::Number(3.0));
    rt.object_set(child_obj, "stdio".into(), Value::Object(stdio_arr));

    let id = CHILDREN.with(|v| {
        let mut v = v.borrow_mut();
        v.push(Some(ChildRecord {
            agent_id: rt.agent_id(),
            child,
            shared,
            readers,
            stdin,
            stdin_pending: Vec::new(),
            stdin_pending_head: 0,
            stdin_callbacks: Vec::new(),
            stdin_end_requested: false,
            child_obj,
            stdin_obj,
            stdout_obj,
            stderr_obj,
            realm,
            buffer_mode,
            exec_cmd,
            deadline: timeout_ms.map(|ms| Instant::now() + Duration::from_millis(ms)),
            kill_signal: normalize_kill_signal(kill_signal).to_string(),
            timed_out: false,
            reaped_status: None,
            exit_done: false,
            unrefed: false,
        }));
        v.len() - 1
    });
    CHILDREN.with(|v| {
        if let Some(Some(rec)) = v.borrow().get(id) {
            retain_child_roots(rt, id, rec);
        }
    });
    rt.set_engine_sentinel(child_obj, "__child_id", Value::Number(id as f64));
    if let Some(callback) = exec_cb {
        let mut roots = vec![child_obj];
        if let Value::Object(callback_id) = &callback {
            roots.push(*callback_id);
        }
        let settled = std::cell::Cell::new(false);
        let (completion_buffer, cmd, kill_signal) = CHILDREN.with(|children| {
            let children = children.borrow();
            let rec = children[id].as_ref().expect("new child record");
            (
                Arc::clone(&rec.shared),
                rec.exec_cmd.clone(),
                rec.kill_signal.clone(),
            )
        });
        let listener = make_callable_rooted(rt, "child.exec.close", roots, move |rt, args| {
            if settled.replace(true) {
                return Ok(Value::Undefined);
            }

            let (out, err, timed_out) = {
                let shared = completion_buffer.lock().unwrap();
                (
                    shared.stdout.clone(),
                    shared.stderr.clone(),
                    shared.timed_out,
                )
            };
            let code = args.first().cloned().unwrap_or(Value::Null);
            let signal = args.get(1).cloned().unwrap_or(Value::Null);
            let stdout = js_string(&String::from_utf8_lossy(&out));
            let stderr = js_string(&String::from_utf8_lossy(&err));
            let error = if matches!(code, Value::Number(n) if n == 0.0)
                && matches!(signal, Value::Null | Value::Undefined)
                && !timed_out
            {
                Value::Null
            } else {
                let error = spawn_error(rt, &format!("Command failed: {cmd}"));
                if let Value::Object(error_id) = &error {
                    let code = if timed_out {
                        Value::Null
                    } else {
                        match code {
                            Value::Number(n) if n < 0.0 => {
                                js_string(&crate::util::system_error_name(n as i64))
                            }
                            value => value,
                        }
                    };
                    rt.object_set(*error_id, "code".into(), code);
                    let killed = timed_out
                        || matches!(rt.object_get(child_obj, "killed"), Value::Boolean(true));
                    rt.object_set(*error_id, "killed".into(), Value::Boolean(killed));
                    rt.object_set(
                        *error_id,
                        "signal".into(),
                        if timed_out {
                            js_string(&kill_signal)
                        } else {
                            signal
                        },
                    );
                    rt.object_set(*error_id, "cmd".into(), js_string(&cmd));
                }
                error
            };
            rt.call_function(
                callback.clone(),
                Value::Undefined,
                vec![error, stdout, stderr],
            )
        });
        let _listener_root = rt.push_temporary_value_roots(&[Value::Object(listener)]);
        let on = rt.object_get(child_obj, "on");
        rt.call_function(
            on,
            Value::Object(child_obj),
            vec![js_string("close"), Value::Object(listener)],
        )?;
    }

    rt.set_engine_sentinel(child_obj, "__child_refed", Value::Boolean(true));
    rt.set_engine_sentinel(stdin_obj, "__child_id", Value::Number(id as f64));
    if let Some(source) = stdio.stdin_source {
        PIPE_BRIDGES.with(|v| {
            v.borrow_mut().push(PipeBridge {
                agent_id: rt.agent_id(),
                source,
                sink: id,
            })
        });
    }

    register_method(rt, child_obj, "kill", |rt, args| {

        if matches!(args.first(), Some(Value::Number(signal)) if *signal == 0.0) {
            return Ok(Value::Boolean(true));
        }
        let signal = match args.first() {
            Some(Value::String(s)) => {
                #[cfg(unix)]
                if signal_number(s.as_str()).is_none() {
                    return Err(node_code_type_error(
                        rt,
                        "ERR_UNKNOWN_SIGNAL",
                        "Unknown signal",
                    ));
                }
                s.as_str().to_string()
            }
            _ => "SIGTERM".to_string(),
        };
        if let Value::Object(this) = rt.current_this() {

            rt.object_set(this, "killed".into(), Value::Boolean(true));
            if let Some(id) = child_id_of(rt, this) {
                CHILDREN.with(|v| {
                    if let Some(Some(rec)) = v.borrow_mut().get_mut(id) {
                        if rec.agent_id != rt.agent_id() {
                            return;
                        }

                        #[cfg(unix)]
                        {
                            match signal_number(&signal) {
                                Some(sig) => {
                                    let rc =
                                        unsafe { libc::kill(rec.child.id() as libc::pid_t, sig) };
                                    if rc != 0 {
                                        let _ = rec.child.kill();
                                    }
                                }
                                None => {
                                    let _ = rec.child.kill();
                                }
                            }
                        }
                        #[cfg(not(unix))]
                        {
                            let _ = &signal;
                            let _ = rec.child.kill();
                        }
                    }
                });
            }
        }
        Ok(Value::Boolean(true))
    });

    register_method(rt, child_obj, "@@dispose", |rt, _args| {
        let this = rt.current_this();
        if let Value::Object(child) = this.clone() {
            let kill = rt.object_get(child, "kill");
            rt.call_function(kill, this, vec![js_string("SIGTERM")])?;
        }
        Ok(Value::Undefined)
    });
    let dispose = rt.object_get(child_obj, "@@dispose");
    rt.obj_mut(child_obj)
        .set_own_internal("@@dispose".into(), dispose);
    register_method(rt, child_obj, "ref", |rt, _a| {
        if let Value::Object(this) = rt.current_this() {
            if let Some(id) = child_id_of(rt, this) {
                CHILDREN.with(|v| {
                    if let Some(Some(rec)) = v.borrow_mut().get_mut(id) {
                        if rec.agent_id != rt.agent_id() {
                            return;
                        }
                        rec.unrefed = false;
                        rt.set_engine_sentinel(this, "__child_refed", Value::Boolean(true));
                    }
                });
            }
        }
        Ok(rt.current_this())
    });
    register_method(rt, child_obj, "unref", |rt, _a| {
        if let Value::Object(this) = rt.current_this() {
            if let Some(id) = child_id_of(rt, this) {
                CHILDREN.with(|v| {
                    if let Some(Some(rec)) = v.borrow_mut().get_mut(id) {
                        if rec.agent_id != rt.agent_id() {
                            return;
                        }
                        rec.unrefed = true;
                        rt.set_engine_sentinel(this, "__child_refed", Value::Boolean(false));
                    }
                });
            }
        }
        Ok(rt.current_this())
    });

    let child_handle = new_object(rt);
    let handle_owner = child_obj;
    register_method(rt, child_handle, "hasRef", move |rt, _a| {
        Ok(Value::Boolean(matches!(
            rt.object_get(handle_owner, "__child_refed"),
            Value::Boolean(true)
        )))
    });
    let handle_owner = child_obj;
    register_method(rt, child_handle, "ref", move |rt, _a| {
        let method = rt.object_get(handle_owner, "ref");
        if rt.is_callable(&method) {
            let _ = rt.call_function(method, Value::Object(handle_owner), Vec::new());
        }
        Ok(Value::Object(handle_owner))
    });
    let handle_owner = child_obj;
    register_method(rt, child_handle, "unref", move |rt, _a| {
        let method = rt.object_get(handle_owner, "unref");
        if rt.is_callable(&method) {
            let _ = rt.call_function(method, Value::Object(handle_owner), Vec::new());
        }
        Ok(Value::Object(handle_owner))
    });
    let handle_owner = child_obj;
    register_method(rt, child_handle, "close", move |rt, args| {
        let unref = rt.object_get(handle_owner, "unref");
        if rt.is_callable(&unref) {
            let _ = rt.call_function(unref, Value::Object(handle_owner), Vec::new());
        }
        let kill = rt.object_get(handle_owner, "kill");
        if rt.is_callable(&kill) {
            let _ = rt.call_function(kill, Value::Object(handle_owner), Vec::new());
        }
        if let Some(callback) = args.first().filter(|value| rt.is_callable(value)).cloned() {
            let mut roots = vec![handle_owner];
            if let Value::Object(callback_object) = &callback {
                roots.push(*callback_object);
            }
            rt.enqueue_host_phase_rooted(
                HostEnqueuePhase::HostCompletionMacrotask,
                "node:child_process.handle.close",
                roots,
                move |rt| {
                    crate::host_callback::deliver_user_callback(
                        rt,
                        callback,
                        Value::Undefined,
                        Vec::new(),
                        None,
                    )?;
                    Ok(())
                },
            );
        }
        Ok(Value::Undefined)
    });
    rt.object_set(child_obj, "_handle".into(), Value::Object(child_handle));
    for noop in ["resume", "pause"] {
        register_method(rt, stdout_obj, noop, |rt, _a| Ok(rt.current_this()));
        register_method(rt, stderr_obj, noop, |rt, _a| Ok(rt.current_this()));
    }
    register_method(rt, stdin_obj, "write", |rt, args| {
        if let Value::Object(this) = rt.current_this() {
            if let Some(id) = child_id_of(rt, this) {
                let bytes = write_bytes(rt, args.first());
                let writable = CHILDREN.with(|v| {
                    if let Some(Some(rec)) = v.borrow_mut().get_mut(id) {
                        if rec.agent_id != rt.agent_id() {
                            return false;
                        }
                        queue_child_stdin(rec, &bytes, false);
                        if let Some(callback) =
                            args.iter().rev().find(|value| rt.is_callable(value))
                        {
                            rec.stdin_callbacks.push(callback.clone());
                        }
                        return rec
                            .stdin_pending
                            .len()
                            .saturating_sub(rec.stdin_pending_head)
                            < CHILD_STDIN_HIGH_WATER_MARK;
                    }
                    false
                });
                return Ok(Value::Boolean(writable));
            }
        }
        Ok(Value::Boolean(false))
    });
    register_method(rt, stdin_obj, "end", |rt, args| {
        if let Value::Object(this) = rt.current_this() {
            rt.object_set(this, "writableEnded".into(), Value::Boolean(true));
            rt.object_set(this, "writable".into(), Value::Boolean(false));
            if let Some(id) = child_id_of(rt, this) {
                let bytes = write_bytes(rt, args.first());
                CHILDREN.with(|v| {
                    if let Some(Some(rec)) = v.borrow_mut().get_mut(id) {
                        if rec.agent_id != rt.agent_id() {
                            return;
                        }
                        queue_child_stdin(rec, &bytes, true);
                    }
                });
            }
        }
        Ok(rt.current_this())
    });

    rt.enqueue_host_phase_rooted(
        HostEnqueuePhase::HostCompletionMacrotask,
        "cruft:child.spawn",
        vec![child_obj],
        move |rt| {
            let prior = rt.enter_realm(realm);
            net_emit(rt, child_obj, "spawn", Vec::new());
            rt.exit_realm(prior);
            Ok(())
        },
    );
    spawn_profile_mark("facade_ready");
    Ok(child_obj)
}

pub fn harvest(rt: &mut Runtime) -> Result<bool, RuntimeError> {
    enum Act {
        Data(ObjectRef, Vec<u8>, usize),
        Exit(
            usize,
            ObjectRef,
            ObjectRef,
            ObjectRef,
            ObjectRef,
            Vec<u8>,
            Vec<u8>,
            Option<i32>,
            Option<String>,
            usize,
        ),
        Exec(
            usize,
            ObjectRef,
            ObjectRef,
            ObjectRef,
            Vec<u8>,
            Vec<u8>,
            Option<i32>,
            Option<String>,
            usize,
        ),
    }
    let (stdin_flushed, stdin_callbacks) = CHILDREN.with(|v| {
        let mut children = v.borrow_mut();
        let agent_id = rt.agent_id();
        let mut flushed = false;
        let mut callbacks = Vec::new();
        for rec in children.iter_mut().filter_map(Option::as_mut) {
            if !rec.exit_done && rec.agent_id == agent_id && flush_child_stdin(rec) {
                flushed = true;
                callbacks.extend(std::mem::take(&mut rec.stdin_callbacks));
            }
        }
        (flushed, callbacks)
    });
    for callback in stdin_callbacks {
        let roots = crate::timer::roots_for_callback(&callback, &[]);
        rt.enqueue_host_phase_rooted(
            rusty_js_runtime::HostEnqueuePhase::HostCompletionMacrotask,
            "child stdin write completion",
            roots,
            move |rt| {
                crate::host_callback::deliver_user_callback(
                    rt,
                    callback,
                    Value::Undefined,
                    Vec::new(),
                    None,
                )
                .map(|_| ())
            },
        );
    }

    reap_ready_children(rt);
    let act = CHILDREN.with(|v| -> Option<Act> {
        let mut children = v.borrow_mut();
        let agent_id = rt.agent_id();
        for i in 0..children.len() {
            let rec = match children[i].as_mut() {
                Some(r) if !r.exit_done && r.agent_id == agent_id => r,
                _ => continue,
            };
            if !rec.buffer_mode {

                let out = {
                    let mut s = rec.shared.lock().unwrap();
                    std::mem::take(&mut s.stdout)
                };
                if !out.is_empty() {
                    return Some(Act::Data(rec.stdout_obj, out, rec.realm));
                }
                let err = {
                    let mut s = rec.shared.lock().unwrap();
                    std::mem::take(&mut s.stderr)
                };
                if !err.is_empty() {
                    return Some(Act::Data(rec.stderr_obj, err, rec.realm));
                }
            }
            if !rec.timed_out
                && rec
                    .deadline
                    .map(|deadline| Instant::now() >= deadline)
                    .unwrap_or(false)
            {
                rec.timed_out = true;
                rec.shared.lock().unwrap().timed_out = true;
                #[cfg(unix)]
                {
                    if let Some(sig) = signal_number(&rec.kill_signal) {
                        let rc = unsafe { libc::kill(rec.child.id() as libc::pid_t, sig) };
                        if rc != 0 {
                            let _ = rec.child.kill();
                        }
                    } else {
                        let _ = rec.child.kill();
                    }
                }
                #[cfg(not(unix))]
                {
                    let _ = rec.child.kill();
                }
            }
            if let Some(status) = rec.reaped_status.take() {
                rec.exit_done = true;
                for h in rec.readers.drain(..) {
                    let _ = h.join();
                }
                let code = status.code();
                if rec.buffer_mode {
                    let (out, err) = {
                        let s = rec.shared.lock().unwrap();
                        (s.stdout.clone(), s.stderr.clone())
                    };
                    return Some(Act::Exec(
                        i,
                        rec.child_obj,
                        rec.stdout_obj,
                        rec.stderr_obj,
                        out,
                        err,
                        code,
                        exit_signal_name(&status),
                        rec.realm,
                    ));
                }
                let (out, err) = {
                    let mut s = rec.shared.lock().unwrap();
                    (std::mem::take(&mut s.stdout), std::mem::take(&mut s.stderr))
                };
                let signal = exit_signal_name(&status);
                return Some(Act::Exit(
                    i,
                    rec.child_obj,
                    rec.stdin_obj,
                    rec.stdout_obj,
                    rec.stderr_obj,
                    out,
                    err,
                    code,
                    signal,
                    rec.realm,
                ));
            }
        }
        None
    });
    let remove = |rt: &mut Runtime, idx: usize| {
        release_child_roots(rt, idx);
        CHILDREN.with(|v| {
            if let Some(s) = v.borrow_mut().get_mut(idx) {
                *s = None;
            }
        });
    };
    match act {
        Some(Act::Data(obj, bytes, realm)) => {
            forward_pipe_chunk(rt, obj, &bytes);
            let prior = rt.enter_realm(realm);
            let buf = net_buffer_from_bytes(rt, &bytes);
            child_stdio_push(rt, obj, buf.clone());
            net_emit(rt, obj, "readable", Vec::new());
            let emitted = child_stdio_event_chunk(rt, obj, &bytes);
            net_emit(rt, obj, "data", vec![emitted]);
            rt.exit_realm(prior);
            Ok(true)
        }
        Some(Act::Exit(
            idx,
            child_obj,
            stdin_obj,
            stdout_obj,
            stderr_obj,
            out,
            err,
            code,
            signal,
            realm,
        )) => {
            close_pipe_sinks(rt, stdout_obj);
            let prior = rt.enter_realm(realm);
            if !out.is_empty() {
                let b = net_buffer_from_bytes(rt, &out);
                child_stdio_push(rt, stdout_obj, b);
                let emitted = child_stdio_event_chunk(rt, stdout_obj, &out);
                net_emit(rt, stdout_obj, "data", vec![emitted]);
            }
            if !err.is_empty() {
                let b = net_buffer_from_bytes(rt, &err);
                child_stdio_push(rt, stderr_obj, b);
                let emitted = child_stdio_event_chunk(rt, stderr_obj, &err);
                net_emit(rt, stderr_obj, "data", vec![emitted]);
            }
            net_emit(rt, stdout_obj, "end", Vec::new());
            net_emit(rt, stderr_obj, "end", Vec::new());
            net_emit(rt, stdin_obj, "close", Vec::new());
            net_emit(rt, stdin_obj, "finish", Vec::new());

            let code_v = match code {
                Some(c) => Value::Number(c as f64),
                None => Value::Null,
            };
            let signal_v = match &signal {
                Some(s) => {
                    Value::String(Rc::new(rusty_js_runtime::value::JsString::from(s.clone())))
                }
                None => Value::Null,
            };

            rt.object_set(child_obj, "exitCode".into(), code_v.clone());
            rt.object_set(child_obj, "signalCode".into(), signal_v.clone());
            net_emit(
                rt,
                child_obj,
                "exit",
                vec![code_v.clone(), signal_v.clone()],
            );
            net_emit(rt, child_obj, "close", vec![code_v, signal_v]);
            rt.exit_realm(prior);
            remove(rt, idx);
            Ok(true)
        }
        Some(Act::Exec(idx, child_obj, stdout_obj, stderr_obj, out, err, code, signal, realm)) => {
            let prior = rt.enter_realm(realm);
            let completion: Result<(), RuntimeError> = (|| {
                if !out.is_empty() {
                    net_emit(
                        rt,
                        stdout_obj,
                        "data",
                        vec![Value::String(Rc::new(
                            rusty_js_runtime::value::JsString::from(
                                String::from_utf8_lossy(&out).into_owned(),
                            ),
                        ))],
                    );
                }
                if !err.is_empty() {
                    net_emit(
                        rt,
                        stderr_obj,
                        "data",
                        vec![Value::String(Rc::new(
                            rusty_js_runtime::value::JsString::from(
                                String::from_utf8_lossy(&err).into_owned(),
                            ),
                        ))],
                    );
                }
                let code_v = code
                    .map(|code| Value::Number(code as f64))
                    .unwrap_or(Value::Null);
                let signal_v = signal
                    .as_ref()
                    .map(|signal| {
                        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                            signal.clone(),
                        )))
                    })
                    .unwrap_or(Value::Null);
                rt.object_set(child_obj, "exitCode".into(), code_v.clone());
                rt.object_set(child_obj, "signalCode".into(), signal_v.clone());
                crate::net::net_emit_result(
                    rt,
                    child_obj,
                    "exit",
                    vec![code_v.clone(), signal_v.clone()],
                )?;

                crate::net::net_emit_result(rt, child_obj, "close", vec![code_v, signal_v])?;
                Ok(())
            })();
            rt.exit_realm(prior);
            remove(rt, idx);
            completion?;
            Ok(true)
        }
        None => Ok(stdin_flushed),
    }
}

pub fn has_open() -> bool {
    has_open_for_agent(AgentId::DEFAULT)
}

pub fn has_open_for_runtime(rt: &Runtime) -> bool {
    has_open_for_agent(rt.agent_id())
}

fn has_open_for_agent(agent_id: AgentId) -> bool {
    CHILDREN.with(|v| {
        v.borrow()
            .iter()
            .any(|s| matches!(s, Some(rec) if rec.agent_id == agent_id && !rec.unrefed))
    })
}

pub fn poll_io(rt: &mut Runtime) -> Result<bool, RuntimeError> {
    if harvest(rt)? {
        return Ok(true);
    }
    if has_open_for_runtime(rt) {
        std::thread::sleep(std::time::Duration::from_millis(2));
        Ok(true)
    } else {
        Ok(false)
    }
}

pub fn install(rt: &mut Runtime) {
    let ns = new_object(rt);

    register_method(rt, ns, "run", |rt, args| {
        let (program, arglist, cwd, shell, as_bytes) = parse_args(rt, args)?;
        require_spawn(rt, &program)?;
        let outcome =
            run_sync(&program, &arglist, cwd.as_deref(), shell).map_err(RuntimeError::TypeError)?;
        Ok(outcome_to_js(rt, outcome, as_bytes))
    });

    register_method(rt, ns, "exec", |rt, args| {
        let (program, arglist, cwd, shell, as_bytes) = parse_args(rt, args)?;
        require_spawn(rt, &program)?;
        let p = new_promise(rt);
        rt.enqueue_host_phase_rooted(
            HostEnqueuePhase::HostCompletionMacrotask,
            "cruft:spawn.exec",
            vec![p],
            move |rt| {
                match run_sync(&program, &arglist, cwd.as_deref(), shell) {
                    Ok(o) => {
                        let v = outcome_to_js(rt, o, as_bytes);
                        resolve_promise(rt, p, v);
                    }
                    Err(e) => {
                        let err = spawn_error(rt, &e);
                        reject_promise(rt, p, err);
                    }
                }
                Ok(())
            },
        );
        Ok(Value::Object(p))
    });

    rt.define_global_property("__cruft_spawn", Value::Object(ns));
}

#[cfg(test)]
mod tests {
    use super::{has_open_for_runtime, poll_io, spawn_child, StdioConfig};
    use rusty_js_runtime::{AgentId, Runtime};

    #[test]
    #[cfg(unix)]
    fn async_child_registry_is_scoped_by_runtime_agent_id() {
        let mut rt_a = Runtime::new_with_agent_id(AgentId::from_raw(1401));
        let mut rt_b = Runtime::new_with_agent_id(AgentId::from_raw(1402));
        let args = vec!["-c".to_string(), "sleep 0.05".to_string()];

        let _child = spawn_child(
            &mut rt_b,
            "/bin/sh",
            &args,
            None,
            None,
            false,
            false,
            None,
            None,
            None,
            None,
            StdioConfig {
                stdin_ignore: true,
                stdout_ignore: true,
                stderr_ignore: true,
                stdin_inherit: false,
                stdout_inherit: false,
                stderr_inherit: false,
                stdin_source: None,
                stdout_socket: None,
                stdout_child_stdin: None,
            },
        )
        .expect("spawn child for agent B");

        assert!(
            !has_open_for_runtime(&rt_a),
            "agent A must not observe agent B's child-process liveness"
        );
        assert!(
            has_open_for_runtime(&rt_b),
            "agent B must observe its own live child-process record"
        );
        assert!(
            !poll_io(&mut rt_a).expect("poll agent A"),
            "agent A must not keep its loop alive from agent B's child"
        );

        for _ in 0..100 {
            if !has_open_for_runtime(&rt_b) {
                break;
            }
            let _ = poll_io(&mut rt_b).expect("poll agent B");
        }
        assert!(
            !has_open_for_runtime(&rt_b),
            "agent B child should be harvested by its owner runtime"
        );
    }
}
