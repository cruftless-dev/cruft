use std::collections::HashMap;

use crate::value::{CapturedBinding, ObjectRef, PromiseReactionHandler, Value};
use rusty_js_bytecode::op::Op;

use super::frame::{inject_throw_into_frame, RootSource};
use super::runtime_profiles::*;
use super::{cruft_env_var, Frame, FrameSnapshot, Runtime, RuntimeError};

thread_local! {
    static ASYNC_AWAIT_RESUME_CLOSURE_BODY_PROFILE: std::cell::RefCell<HashMap<String, AsyncAwaitResumeClosureBodyProfileRow>> =
        std::cell::RefCell::new(HashMap::new());
    static ASYNC_AWAIT_RESUME_NATIVE_PROFILE: std::cell::RefCell<HashMap<String, AsyncAwaitResumeNativeProfileRow>> =
        std::cell::RefCell::new(HashMap::new());
}

#[derive(Clone, Copy, Default)]
struct AsyncAwaitResumeClosureBodyProfileRow {
    calls: u64,
    ok: u64,
    err: u64,
    body_ns: u64,
}

#[derive(Clone, Copy, Default)]
struct AsyncAwaitResumeNativeProfileRow {
    calls: u64,
    ok: u64,
    err: u64,
    total_ns: u64,
}

pub(super) fn async_await_resume_call_timing_enabled() -> bool {
    static CACHED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_ASYNC_AWAIT_RESUME_CALL_TIMING")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn async_await_resume_inner_timing_enabled() -> bool {
    static CACHED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_ASYNC_AWAIT_RESUME_INNER_TIMING")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

fn async_await_resume_closure_body_profile_enabled() -> bool {
    static CACHED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_ASYNC_AWAIT_RESUME_CLOSURE_BODY_PROFILE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

fn async_await_resume_suffix_counters_enabled() -> bool {
    static CACHED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_ASYNC_AWAIT_RESUME_SUFFIX_COUNTERS")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn async_await_terminal_resume_suffix_direct_enabled() -> bool {
    static CACHED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_ASYNC_AWAIT_TERMINAL_RESUME_SUFFIX_DIRECT")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(true)
    })
}

pub(super) fn async_await_typed_continuation_enabled() -> bool {
    static CACHED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_ASYNC_AWAIT_TYPED_CONTINUATION")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(true)
    })
}

fn async_await_terminal_resume_suffix_direct_trace_enabled() -> bool {
    static CACHED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_ASYNC_AWAIT_TERMINAL_RESUME_SUFFIX_DIRECT_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn record_async_await_resume_suffix(snapshot: &FrameSnapshot) {
    if !async_await_resume_suffix_counters_enabled() {
        return;
    }
    let (ops, awaits, calls, controls, unsupported, first_unsupported) =
        classify_async_await_resume_suffix(snapshot);
    use std::sync::atomic::Ordering;
    let total = ASYNC_AWAIT_RESUME_SUFFIX_COUNTERS_TOTAL.fetch_add(1, Ordering::Relaxed) + 1;
    let ops_total = ASYNC_AWAIT_RESUME_SUFFIX_COUNTERS_OPS.fetch_add(ops, Ordering::Relaxed) + ops;
    let await_total =
        ASYNC_AWAIT_RESUME_SUFFIX_COUNTERS_AWAIT.fetch_add(awaits, Ordering::Relaxed) + awaits;
    let call_total =
        ASYNC_AWAIT_RESUME_SUFFIX_COUNTERS_CALL.fetch_add(calls, Ordering::Relaxed) + calls;
    let control_total = ASYNC_AWAIT_RESUME_SUFFIX_COUNTERS_CONTROL
        .fetch_add(controls, Ordering::Relaxed)
        + controls;
    let unsupported_total = ASYNC_AWAIT_RESUME_SUFFIX_COUNTERS_UNSUPPORTED
        .fetch_add(unsupported, Ordering::Relaxed)
        + unsupported;
    if total <= 16 || total % 256 == 0 {
        eprintln!(
            "[async-await-resume-suffix-counters] total={total} pc={} stack={} locals={} try={} suffix_ops={ops} awaits={awaits} calls={calls} controls={controls} unsupported={unsupported} first_unsupported={:?} avg_ops={} total_ops={ops_total} total_awaits={await_total} total_calls={call_total} total_controls={control_total} total_unsupported={unsupported_total}",
            snapshot.pc,
            snapshot.operand_stack.len(),
            snapshot.locals.len(),
            snapshot.try_stack.len(),
            first_unsupported,
            ops_total / total,
        );
    }
}

fn classify_async_await_resume_suffix(
    snapshot: &FrameSnapshot,
) -> (u64, u64, u64, u64, u64, Option<rusty_js_bytecode::op::Op>) {
    use rusty_js_bytecode::op::Op;
    let mut pc = snapshot.pc;
    let mut ops = 0;
    let mut awaits = 0;
    let mut calls = 0;
    let mut controls = 0;
    let mut unsupported = 0;
    let mut first_unsupported = None;
    while pc < snapshot.bytecode.len() {
        let Some(op) = rusty_js_bytecode::op::op_from_byte(snapshot.bytecode[pc]) else {
            unsupported += 1;
            break;
        };
        let operand_end = pc.saturating_add(1).saturating_add(op.operand_size());
        if operand_end > snapshot.bytecode.len() {
            unsupported += 1;
            first_unsupported.get_or_insert(op);
            break;
        }
        ops += 1;
        match op {
            Op::Await | Op::ModuleAwait => {
                awaits += 1;
                first_unsupported.get_or_insert(op);
            }
            Op::Call | Op::CallMethod | Op::TailCall | Op::TailCallMethod => {
                calls += 1;
            }
            Op::Jump
            | Op::JumpIfTrue
            | Op::JumpIfFalse
            | Op::JumpIfTrueKeep
            | Op::JumpIfFalseKeep
            | Op::JumpIfNullish => {
                controls += 1;
            }
            Op::Return | Op::ReturnUndef => {
                break;
            }
            _ => {
                if !async_await_resume_suffix_probe_admits(op) {
                    unsupported += 1;
                    first_unsupported.get_or_insert(op);
                }
            }
        }
        pc = operand_end;
    }
    (ops, awaits, calls, controls, unsupported, first_unsupported)
}

fn async_await_resume_suffix_probe_admits(op: rusty_js_bytecode::op::Op) -> bool {
    use rusty_js_bytecode::op::Op;
    matches!(
        op,
        Op::PushNull
            | Op::PushUndef
            | Op::PushTrue
            | Op::PushFalse
            | Op::PushI32
            | Op::PushConst
            | Op::Pop
            | Op::Dup
            | Op::LoadLocal
            | Op::StoreLocal
            | Op::InitLocal
            | Op::LoadArg
            | Op::LoadUpvalue
            | Op::Add
            | Op::Sub
            | Op::Mul
            | Op::Div
            | Op::Mod
            | Op::Lt
            | Op::Gt
            | Op::Le
            | Op::Ge
            | Op::Eq
            | Op::Ne
            | Op::StrictEq
            | Op::StrictNe
            | Op::Call
            | Op::CallMethod
            | Op::TailCall
            | Op::TailCallMethod
            | Op::Return
            | Op::ReturnUndef
    )
}

pub(super) fn record_async_await_terminal_resume_suffix_direct(hit: bool, pc: usize) {
    if !async_await_terminal_resume_suffix_direct_trace_enabled() {
        return;
    }
    use std::sync::atomic::Ordering;
    let (hits, misses) = if hit {
        (
            ASYNC_AWAIT_TERMINAL_RESUME_SUFFIX_DIRECT_HITS.fetch_add(1, Ordering::Relaxed) + 1,
            ASYNC_AWAIT_TERMINAL_RESUME_SUFFIX_DIRECT_MISSES.load(Ordering::Relaxed),
        )
    } else {
        (
            ASYNC_AWAIT_TERMINAL_RESUME_SUFFIX_DIRECT_HITS.load(Ordering::Relaxed),
            ASYNC_AWAIT_TERMINAL_RESUME_SUFFIX_DIRECT_MISSES.fetch_add(1, Ordering::Relaxed) + 1,
        )
    };
    let total = hits + misses;
    if total <= 16 || total % 256 == 0 {
        eprintln!(
            "[async-await-terminal-resume-suffix-direct] total={total} hits={hits} misses={misses} pc={pc} outcome={}",
            if hit { "hit" } else { "miss" }
        );
    }
}

pub(super) fn record_async_await_resume_inner_timing(
    classify_ns: u64,
    native_ns: u64,
    closure_setup_ns: u64,
    closure_body_ns: u64,
    total_ns: u64,
) {
    use std::sync::atomic::Ordering;
    let total = ASYNC_AWAIT_RESUME_INNER_TIMING_TOTAL.fetch_add(1, Ordering::Relaxed) + 1;
    let total_ns_acc =
        ASYNC_AWAIT_RESUME_INNER_TIMING_TOTAL_NS.fetch_add(total_ns, Ordering::Relaxed) + total_ns;
    let classify = ASYNC_AWAIT_RESUME_INNER_TIMING_CLASSIFY_NS
        .fetch_add(classify_ns, Ordering::Relaxed)
        + classify_ns;
    let native = ASYNC_AWAIT_RESUME_INNER_TIMING_NATIVE_NS.fetch_add(native_ns, Ordering::Relaxed)
        + native_ns;
    let closure_setup = ASYNC_AWAIT_RESUME_INNER_TIMING_CLOSURE_SETUP_NS
        .fetch_add(closure_setup_ns, Ordering::Relaxed)
        + closure_setup_ns;
    let closure_body = ASYNC_AWAIT_RESUME_INNER_TIMING_CLOSURE_BODY_NS
        .fetch_add(closure_body_ns, Ordering::Relaxed)
        + closure_body_ns;
    if total <= 16 || total % 256 == 0 {
        eprintln!(
            "[async-await-resume-inner-timing] total={total} total_ns={total_ns_acc} classify_ns={classify} native_ns={native} closure_setup_ns={closure_setup} closure_body_ns={closure_body}"
        );
    }
}

fn async_await_resume_closure_body_profile_label(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> String {
    let name = if proto.display_name.is_empty() {
        "<closure>"
    } else {
        proto.display_name.as_str()
    };
    let source_label = proto
        .source_url
        .rsplit('/')
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or("<unknown>");
    let pos = proto
        .source_map
        .first()
        .and_then(|(_, span)| {
            (!proto.line_starts.is_empty()).then(|| {
                rusty_js_bytecode::byte_offset_to_line_col(&proto.line_starts, span.start() as u32)
            })
        })
        .map(|(line, col)| format!("{line}:{col}"))
        .unwrap_or_else(|| "?:?".to_string());
    let proto_addr = proto as *const rusty_js_bytecode::compiler::FunctionProto as usize;
    format!("{name}@{source_label}:{pos}#{proto_addr:x}")
}

pub(super) fn record_async_await_resume_closure_body_profile(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    body_ns: u64,
    ok: bool,
) {
    if !async_await_resume_closure_body_profile_enabled() {
        return;
    }
    let total = ASYNC_AWAIT_RESUME_CLOSURE_BODY_PROFILE_TOTAL
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1;
    let label = async_await_resume_closure_body_profile_label(proto);
    ASYNC_AWAIT_RESUME_CLOSURE_BODY_PROFILE.with(|profile| {
        let mut profile = profile.borrow_mut();
        let row = profile.entry(label).or_default();
        row.calls += 1;
        if ok {
            row.ok += 1;
        } else {
            row.err += 1;
        }
        row.body_ns += body_ns;
        if total <= 16 || total % 2048 == 0 {
            let mut rows: Vec<_> = profile
                .iter()
                .map(|(name, row)| (name.clone(), row.calls, row.ok, row.err, row.body_ns))
                .collect();
            rows.sort_by(|a, b| b.4.cmp(&a.4).then_with(|| b.1.cmp(&a.1)));
            rows.truncate(6);
            let rows = rows
                .into_iter()
                .map(|(name, calls, ok, err, ns)| {
                    format!("{name}:calls={calls}:ok={ok}:err={err}:body_ns={ns}")
                })
                .collect::<Vec<_>>()
                .join(" | ");
            eprintln!("[async-await-resume-closure-body-profile] total={total} top=[{rows}]");
        }
    });
}

pub(super) fn record_async_await_resume_native_profile(name: &str, total_ns: u64, ok: bool) {
    if !async_await_resume_inner_timing_enabled() {
        return;
    }
    let total = ASYNC_AWAIT_RESUME_INNER_TIMING_TOTAL.load(std::sync::atomic::Ordering::Relaxed);
    ASYNC_AWAIT_RESUME_NATIVE_PROFILE.with(|profile| {
        let mut profile = profile.borrow_mut();
        let row = profile.entry(name.to_string()).or_default();
        row.calls += 1;
        if ok {
            row.ok += 1;
        } else {
            row.err += 1;
        }
        row.total_ns += total_ns;
        if total <= 16 || total % 2048 == 0 {
            let mut rows: Vec<_> = profile
                .iter()
                .map(|(name, row)| (name.clone(), row.calls, row.ok, row.err, row.total_ns))
                .collect();
            rows.sort_by(|a, b| b.4.cmp(&a.4).then_with(|| b.1.cmp(&a.1)));
            rows.truncate(6);
            let rows = rows
                .into_iter()
                .map(|(name, calls, ok, err, ns)| {
                    format!("{name}:calls={calls}:ok={ok}:err={err}:total_ns={ns}")
                })
                .collect::<Vec<_>>()
                .join(" | ");
            eprintln!("[async-await-resume-native-profile] total={total} top=[{rows}]");
        }
    });
}

pub(super) fn record_async_await_resume_call_timing(
    pre_root_ns: u64,
    roots_ns: u64,
    fast_probes_ns: u64,
    inner_ns: u64,
    total_ns: u64,
) {
    use std::sync::atomic::Ordering;
    let total = ASYNC_AWAIT_RESUME_CALL_TIMING_TOTAL.fetch_add(1, Ordering::Relaxed) + 1;
    let total_ns_acc =
        ASYNC_AWAIT_RESUME_CALL_TIMING_TOTAL_NS.fetch_add(total_ns, Ordering::Relaxed) + total_ns;
    let pre_root = ASYNC_AWAIT_RESUME_CALL_TIMING_PRE_ROOT_NS
        .fetch_add(pre_root_ns, Ordering::Relaxed)
        + pre_root_ns;
    let roots =
        ASYNC_AWAIT_RESUME_CALL_TIMING_ROOTS_NS.fetch_add(roots_ns, Ordering::Relaxed) + roots_ns;
    let fast_probes = ASYNC_AWAIT_RESUME_CALL_TIMING_FAST_PROBES_NS
        .fetch_add(fast_probes_ns, Ordering::Relaxed)
        + fast_probes_ns;
    let inner =
        ASYNC_AWAIT_RESUME_CALL_TIMING_INNER_NS.fetch_add(inner_ns, Ordering::Relaxed) + inner_ns;
    if total <= 16 || total % 256 == 0 {
        eprintln!(
            "[async-await-resume-call-timing] total={total} total_ns={total_ns_acc} pre_root_ns={pre_root} roots_ns={roots} fast_probes_ns={fast_probes} inner_ns={inner}"
        );
    }
}

pub(super) struct AsyncAwaitResumeOpTimingGuard {
    op: Op,
    start: std::time::Instant,
}

impl AsyncAwaitResumeOpTimingGuard {
    pub(super) fn new(op: Op) -> Self {
        Self {
            op,
            start: std::time::Instant::now(),
        }
    }
}

impl Drop for AsyncAwaitResumeOpTimingGuard {
    fn drop(&mut self) {
        record_async_await_resume_op_timing(self.op, self.start.elapsed().as_nanos() as u64);
    }
}

pub(super) fn async_await_resume_op_probe_guard(
    op: Op,
    counter_active: bool,
) -> Option<AsyncAwaitResumeOpTimingGuard> {
    if !counter_active {
        return None;
    }

    record_async_await_resume_op(op);
    if async_await_resume_op_timing_enabled() {
        Some(AsyncAwaitResumeOpTimingGuard::new(op))
    } else {
        None
    }
}

fn record_async_await_resume_op_timing(op: Op, ns: u64) {
    use std::sync::atomic::Ordering;
    let total = ASYNC_AWAIT_RESUME_OP_TIMING_TOTAL.fetch_add(1, Ordering::Relaxed) + 1;
    let total_ns = ASYNC_AWAIT_RESUME_OP_TIMING_TOTAL_NS.fetch_add(ns, Ordering::Relaxed) + ns;
    match op {
        Op::LoadArg
        | Op::StoreArg
        | Op::StoreLocal
        | Op::StoreLocalHoistedFunc
        | Op::InitLocal
        | Op::DefineLocal
        | Op::ResetLocalCell
        | Op::DeleteLocal
        | Op::LoadGlobal
        | Op::StoreGlobal
        | Op::LoadGlobalOrUndef
        | Op::LoadUpvalue
        | Op::StoreUpvalue
        | Op::StoreUpvalueRaw
        | Op::DeleteUpvalue
        | Op::LoadWithName
        | Op::LoadWithNameOrLocal
        | Op::StoreWithName
        | Op::ResolveWithName
        | Op::LoadWithNameRef
        | Op::StoreWithNameRef
        | Op::DeleteWithName => {
            ASYNC_AWAIT_RESUME_OP_TIMING_VARIABLE_NS.fetch_add(ns, Ordering::Relaxed);
        }
        Op::Call | Op::CallMethod | Op::TailCall | Op::TailCallMethod | Op::New => {
            ASYNC_AWAIT_RESUME_OP_TIMING_CALL_NS.fetch_add(ns, Ordering::Relaxed);
        }
        Op::GetProp
        | Op::SetProp
        | Op::GetIndex
        | Op::SetIndex
        | Op::SetPropStrict
        | Op::SetIndexStrict
        | Op::GetPropOnObject
        | Op::GetArrayLengthDirect
        | Op::CallMethodIcCached
        | Op::GetPropSkipForMethod
        | Op::DeleteProp
        | Op::DeleteIndex
        | Op::ToPropertyKey => {
            ASYNC_AWAIT_RESUME_OP_TIMING_MEMBER_NS.fetch_add(ns, Ordering::Relaxed);
        }
        Op::Await | Op::ModuleAwait => {
            ASYNC_AWAIT_RESUME_OP_TIMING_AWAIT_NS.fetch_add(ns, Ordering::Relaxed);
        }
        Op::Return | Op::ReturnUndef => {
            ASYNC_AWAIT_RESUME_OP_TIMING_RETURN_NS.fetch_add(ns, Ordering::Relaxed);
        }
        _ => {
            ASYNC_AWAIT_RESUME_OP_TIMING_OTHER_NS.fetch_add(ns, Ordering::Relaxed);
        }
    }
    if total <= 32 || total % 4096 == 0 {
        let variable = ASYNC_AWAIT_RESUME_OP_TIMING_VARIABLE_NS.load(Ordering::Relaxed);
        let call = ASYNC_AWAIT_RESUME_OP_TIMING_CALL_NS.load(Ordering::Relaxed);
        let member = ASYNC_AWAIT_RESUME_OP_TIMING_MEMBER_NS.load(Ordering::Relaxed);
        let await_op = ASYNC_AWAIT_RESUME_OP_TIMING_AWAIT_NS.load(Ordering::Relaxed);
        let ret = ASYNC_AWAIT_RESUME_OP_TIMING_RETURN_NS.load(Ordering::Relaxed);
        let other = ASYNC_AWAIT_RESUME_OP_TIMING_OTHER_NS.load(Ordering::Relaxed);
        eprintln!(
            "[async-await-resume-op-timing] total={total} total_ns={total_ns} variable_ns={variable} call_ns={call} member_ns={member} await_ns={await_op} return_ns={ret} other_ns={other}"
        );
    }
}

pub(super) fn record_async_await_resume_op(op: Op) {
    use std::sync::atomic::Ordering;
    if !async_await_resume_op_counters_enabled() {
        return;
    }
    let total = ASYNC_AWAIT_RESUME_OP_TOTAL.fetch_add(1, Ordering::Relaxed) + 1;
    match op {
        Op::LoadLocal => {
            ASYNC_AWAIT_RESUME_OP_LOAD_LOCAL.fetch_add(1, Ordering::Relaxed);
        }
        Op::LoadArg => {
            ASYNC_AWAIT_RESUME_OP_VARIABLE.fetch_add(1, Ordering::Relaxed);
            ASYNC_AWAIT_RESUME_OP_LOAD_ARG.fetch_add(1, Ordering::Relaxed);
        }
        Op::StoreArg => {
            ASYNC_AWAIT_RESUME_OP_VARIABLE.fetch_add(1, Ordering::Relaxed);
            ASYNC_AWAIT_RESUME_OP_STORE_ARG.fetch_add(1, Ordering::Relaxed);
        }
        Op::StoreLocal | Op::StoreLocalHoistedFunc => {
            ASYNC_AWAIT_RESUME_OP_VARIABLE.fetch_add(1, Ordering::Relaxed);
            ASYNC_AWAIT_RESUME_OP_STORE_LOCAL.fetch_add(1, Ordering::Relaxed);
        }
        Op::InitLocal | Op::DefineLocal | Op::ResetLocalCell | Op::DeleteLocal => {
            ASYNC_AWAIT_RESUME_OP_VARIABLE.fetch_add(1, Ordering::Relaxed);
            ASYNC_AWAIT_RESUME_OP_INIT_LOCAL.fetch_add(1, Ordering::Relaxed);
        }
        Op::LoadGlobal | Op::StoreGlobal | Op::LoadGlobalOrUndef => {
            ASYNC_AWAIT_RESUME_OP_VARIABLE.fetch_add(1, Ordering::Relaxed);
            ASYNC_AWAIT_RESUME_OP_LOAD_GLOBAL.fetch_add(1, Ordering::Relaxed);
        }
        Op::LoadUpvalue | Op::StoreUpvalue | Op::StoreUpvalueRaw | Op::DeleteUpvalue => {
            ASYNC_AWAIT_RESUME_OP_VARIABLE.fetch_add(1, Ordering::Relaxed);
            ASYNC_AWAIT_RESUME_OP_UPVALUE.fetch_add(1, Ordering::Relaxed);
        }
        Op::LoadWithName
        | Op::LoadWithNameOrLocal
        | Op::StoreWithName
        | Op::ResolveWithName
        | Op::LoadWithNameRef
        | Op::StoreWithNameRef
        | Op::DeleteWithName => {
            ASYNC_AWAIT_RESUME_OP_VARIABLE.fetch_add(1, Ordering::Relaxed);
            ASYNC_AWAIT_RESUME_OP_WITH.fetch_add(1, Ordering::Relaxed);
        }
        Op::Pop | Op::Dup | Op::Swap => {
            ASYNC_AWAIT_RESUME_OP_STACK.fetch_add(1, Ordering::Relaxed);
        }
        Op::PushI32
        | Op::PushConst
        | Op::PushConst32
        | Op::PushTrue
        | Op::PushFalse
        | Op::PushUndef
        | Op::PushNull => {
            ASYNC_AWAIT_RESUME_OP_CONST.fetch_add(1, Ordering::Relaxed);
        }
        Op::Add
        | Op::Sub
        | Op::Mul
        | Op::Div
        | Op::Mod
        | Op::Pow
        | Op::Neg
        | Op::Pos
        | Op::Inc
        | Op::Dec
        | Op::AddI64
        | Op::SubI64
        | Op::MulI64
        | Op::IncI64
        | Op::DecI64 => {
            ASYNC_AWAIT_RESUME_OP_ARITH.fetch_add(1, Ordering::Relaxed);
        }
        Op::Lt
        | Op::Gt
        | Op::Le
        | Op::Ge
        | Op::Eq
        | Op::Ne
        | Op::StrictEq
        | Op::StrictNe
        | Op::In
        | Op::Instanceof
        | Op::LtI64
        | Op::LeI64
        | Op::GtI64
        | Op::GeI64
        | Op::EqI64
        | Op::NeI64 => {
            ASYNC_AWAIT_RESUME_OP_COMPARE.fetch_add(1, Ordering::Relaxed);
        }
        Op::Jump
        | Op::JumpIfTrue
        | Op::JumpIfFalse
        | Op::JumpIfTrueKeep
        | Op::JumpIfFalseKeep
        | Op::JumpIfNullish
        | Op::TryEnter
        | Op::TryExit => {
            ASYNC_AWAIT_RESUME_OP_CONTROL.fetch_add(1, Ordering::Relaxed);
        }
        Op::Call | Op::CallMethod | Op::TailCall | Op::TailCallMethod | Op::New => {
            ASYNC_AWAIT_RESUME_OP_CALL.fetch_add(1, Ordering::Relaxed);
        }
        Op::GetProp
        | Op::SetProp
        | Op::GetIndex
        | Op::SetIndex
        | Op::SetPropStrict
        | Op::SetIndexStrict
        | Op::GetPropOnObject
        | Op::GetArrayLengthDirect
        | Op::CallMethodIcCached
        | Op::GetPropSkipForMethod
        | Op::DeleteProp
        | Op::DeleteIndex
        | Op::ToPropertyKey => {
            ASYNC_AWAIT_RESUME_OP_MEMBER.fetch_add(1, Ordering::Relaxed);
        }
        Op::NewObject
        | Op::NewObjectWithCapacity
        | Op::NewArray
        | Op::InitProp
        | Op::InitPropStaticSlot
        | Op::InitIndex => {
            ASYNC_AWAIT_RESUME_OP_OBJECT.fetch_add(1, Ordering::Relaxed);
        }
        Op::MakeClosure
        | Op::MakeArrow
        | Op::CaptureLocal
        | Op::CaptureUpvalue
        | Op::CallMethodThenInlineArrow => {
            ASYNC_AWAIT_RESUME_OP_CLOSURE.fetch_add(1, Ordering::Relaxed);
        }
        Op::Await | Op::ModuleAwait => {
            ASYNC_AWAIT_RESUME_OP_AWAIT.fetch_add(1, Ordering::Relaxed);
        }
        Op::Return | Op::ReturnUndef => {
            ASYNC_AWAIT_RESUME_OP_RETURN.fetch_add(1, Ordering::Relaxed);
        }
        _ => {
            ASYNC_AWAIT_RESUME_OP_OTHER.fetch_add(1, Ordering::Relaxed);
        }
    };
    if total <= 32 || total % 4096 == 0 {
        let load_local = ASYNC_AWAIT_RESUME_OP_LOAD_LOCAL.load(Ordering::Relaxed);
        let variable = ASYNC_AWAIT_RESUME_OP_VARIABLE.load(Ordering::Relaxed);
        let load_arg = ASYNC_AWAIT_RESUME_OP_LOAD_ARG.load(Ordering::Relaxed);
        let store_arg = ASYNC_AWAIT_RESUME_OP_STORE_ARG.load(Ordering::Relaxed);
        let store_local = ASYNC_AWAIT_RESUME_OP_STORE_LOCAL.load(Ordering::Relaxed);
        let init_local = ASYNC_AWAIT_RESUME_OP_INIT_LOCAL.load(Ordering::Relaxed);
        let load_global = ASYNC_AWAIT_RESUME_OP_LOAD_GLOBAL.load(Ordering::Relaxed);
        let upvalue = ASYNC_AWAIT_RESUME_OP_UPVALUE.load(Ordering::Relaxed);
        let with = ASYNC_AWAIT_RESUME_OP_WITH.load(Ordering::Relaxed);
        let stack = ASYNC_AWAIT_RESUME_OP_STACK.load(Ordering::Relaxed);
        let konst = ASYNC_AWAIT_RESUME_OP_CONST.load(Ordering::Relaxed);
        let arith = ASYNC_AWAIT_RESUME_OP_ARITH.load(Ordering::Relaxed);
        let compare = ASYNC_AWAIT_RESUME_OP_COMPARE.load(Ordering::Relaxed);
        let control = ASYNC_AWAIT_RESUME_OP_CONTROL.load(Ordering::Relaxed);
        let call = ASYNC_AWAIT_RESUME_OP_CALL.load(Ordering::Relaxed);
        let member = ASYNC_AWAIT_RESUME_OP_MEMBER.load(Ordering::Relaxed);
        let object = ASYNC_AWAIT_RESUME_OP_OBJECT.load(Ordering::Relaxed);
        let closure = ASYNC_AWAIT_RESUME_OP_CLOSURE.load(Ordering::Relaxed);
        let await_op = ASYNC_AWAIT_RESUME_OP_AWAIT.load(Ordering::Relaxed);
        let ret = ASYNC_AWAIT_RESUME_OP_RETURN.load(Ordering::Relaxed);
        let other = ASYNC_AWAIT_RESUME_OP_OTHER.load(Ordering::Relaxed);
        eprintln!(
            "[async-await-resume-op-counters] total={total} load_local={load_local} variable={variable} stack={stack} const={konst} arith={arith} compare={compare} control={control} call={call} member={member} object={object} closure={closure} await={await_op} return={ret} other={other}"
        );
        eprintln!(
            "[async-await-resume-variable-counters] total={total} load_arg={load_arg} store_arg={store_arg} store_local={store_local} init_local={init_local} load_global={load_global} upvalue={upvalue} with={with}"
        );
    }
}

pub(super) fn record_async_await_frame_resume(
    build_ns: u64,
    inject_ns: u64,
    module_url_ns: u64,
    run_ns: u64,
) {
    if !async_await_frame_resume_counters_enabled() {
        return;
    }
    let n = ASYNC_AWAIT_FRAME_RESUME_CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    let build_total = ASYNC_AWAIT_FRAME_RESUME_BUILD_NS
        .fetch_add(build_ns, std::sync::atomic::Ordering::Relaxed)
        + build_ns;
    let inject_total = ASYNC_AWAIT_FRAME_RESUME_INJECT_NS
        .fetch_add(inject_ns, std::sync::atomic::Ordering::Relaxed)
        + inject_ns;
    let module_url_total = ASYNC_AWAIT_FRAME_RESUME_MODULE_URL_NS
        .fetch_add(module_url_ns, std::sync::atomic::Ordering::Relaxed)
        + module_url_ns;
    let run_total = ASYNC_AWAIT_FRAME_RESUME_RUN_NS
        .fetch_add(run_ns, std::sync::atomic::Ordering::Relaxed)
        + run_ns;
    if n <= 16 || n % 1024 == 0 {
        eprintln!(
            "[async-await-frame-resume-counters] calls={n} avg_build_ns={} avg_inject_ns={} avg_module_url_ns={} avg_run_ns={}",
            build_total / n,
            inject_total / n,
            module_url_total / n,
            run_total / n
        );
    }
}

fn async_await_resume_trace_url(url: &str) -> String {
    const MAX: usize = 180;
    if url.len() <= MAX {
        return url.to_string();
    }
    format!("…{}", &url[url.len().saturating_sub(MAX - 1)..])
}

fn async_await_resume_snapshot_line_col(snapshot: &FrameSnapshot) -> Option<(u32, u32)> {
    if snapshot.source_map.is_empty() || snapshot.line_starts.is_empty() {
        return None;
    }
    let pc = snapshot.pc.saturating_sub(1);
    let idx = snapshot
        .source_map
        .iter()
        .rposition(|&(off, _)| off <= pc)?;
    let span = snapshot.source_map[idx].1;
    Some(rusty_js_bytecode::byte_offset_to_line_col(
        &snapshot.line_starts,
        span.start() as u32,
    ))
}

fn async_await_resume_snapshot_op(snapshot: &FrameSnapshot) -> String {
    snapshot
        .bytecode
        .get(snapshot.pc)
        .and_then(|b| rusty_js_bytecode::op::op_from_byte(*b))
        .map(|op| format!("{op:?}"))
        .unwrap_or_else(|| "eof".to_string())
}

fn async_await_resume_result_kind(result: &Result<Value, RuntimeError>) -> &'static str {
    match result {
        Ok(_) => "ok",
        Err(RuntimeError::AsyncAwaitSuspended(_, _)) => "async-suspended",
        Err(RuntimeError::Thrown(_)) => "thrown",
        Err(_) => "error",
    }
}

#[derive(Clone, Copy)]
pub(super) struct AsyncAwaitResumeTimingSnapshot {
    op_total: u64,
    op_total_ns: u64,
    variable_ns: u64,
    call_ns: u64,
    member_ns: u64,
    await_ns: u64,
    return_ns: u64,
    other_ns: u64,
    call_total: u64,
    call_total_ns: u64,
    call_pre_root_ns: u64,
    call_roots_ns: u64,
    call_fast_probes_ns: u64,
    call_inner_ns: u64,
    inner_total: u64,
    inner_total_ns: u64,
    inner_classify_ns: u64,
    inner_native_ns: u64,
    inner_closure_setup_ns: u64,
    inner_closure_body_ns: u64,
}

impl AsyncAwaitResumeTimingSnapshot {
    pub(super) fn capture() -> Self {
        use std::sync::atomic::Ordering;
        Self {
            op_total: ASYNC_AWAIT_RESUME_OP_TIMING_TOTAL.load(Ordering::Relaxed),
            op_total_ns: ASYNC_AWAIT_RESUME_OP_TIMING_TOTAL_NS.load(Ordering::Relaxed),
            variable_ns: ASYNC_AWAIT_RESUME_OP_TIMING_VARIABLE_NS.load(Ordering::Relaxed),
            call_ns: ASYNC_AWAIT_RESUME_OP_TIMING_CALL_NS.load(Ordering::Relaxed),
            member_ns: ASYNC_AWAIT_RESUME_OP_TIMING_MEMBER_NS.load(Ordering::Relaxed),
            await_ns: ASYNC_AWAIT_RESUME_OP_TIMING_AWAIT_NS.load(Ordering::Relaxed),
            return_ns: ASYNC_AWAIT_RESUME_OP_TIMING_RETURN_NS.load(Ordering::Relaxed),
            other_ns: ASYNC_AWAIT_RESUME_OP_TIMING_OTHER_NS.load(Ordering::Relaxed),
            call_total: ASYNC_AWAIT_RESUME_CALL_TIMING_TOTAL.load(Ordering::Relaxed),
            call_total_ns: ASYNC_AWAIT_RESUME_CALL_TIMING_TOTAL_NS.load(Ordering::Relaxed),
            call_pre_root_ns: ASYNC_AWAIT_RESUME_CALL_TIMING_PRE_ROOT_NS.load(Ordering::Relaxed),
            call_roots_ns: ASYNC_AWAIT_RESUME_CALL_TIMING_ROOTS_NS.load(Ordering::Relaxed),
            call_fast_probes_ns: ASYNC_AWAIT_RESUME_CALL_TIMING_FAST_PROBES_NS
                .load(Ordering::Relaxed),
            call_inner_ns: ASYNC_AWAIT_RESUME_CALL_TIMING_INNER_NS.load(Ordering::Relaxed),
            inner_total: ASYNC_AWAIT_RESUME_INNER_TIMING_TOTAL.load(Ordering::Relaxed),
            inner_total_ns: ASYNC_AWAIT_RESUME_INNER_TIMING_TOTAL_NS.load(Ordering::Relaxed),
            inner_classify_ns: ASYNC_AWAIT_RESUME_INNER_TIMING_CLASSIFY_NS.load(Ordering::Relaxed),
            inner_native_ns: ASYNC_AWAIT_RESUME_INNER_TIMING_NATIVE_NS.load(Ordering::Relaxed),
            inner_closure_setup_ns: ASYNC_AWAIT_RESUME_INNER_TIMING_CLOSURE_SETUP_NS
                .load(Ordering::Relaxed),
            inner_closure_body_ns: ASYNC_AWAIT_RESUME_INNER_TIMING_CLOSURE_BODY_NS
                .load(Ordering::Relaxed),
        }
    }

    pub(super) fn delta_since(self, before: Self) -> Self {
        Self {
            op_total: self.op_total.saturating_sub(before.op_total),
            op_total_ns: self.op_total_ns.saturating_sub(before.op_total_ns),
            variable_ns: self.variable_ns.saturating_sub(before.variable_ns),
            call_ns: self.call_ns.saturating_sub(before.call_ns),
            member_ns: self.member_ns.saturating_sub(before.member_ns),
            await_ns: self.await_ns.saturating_sub(before.await_ns),
            return_ns: self.return_ns.saturating_sub(before.return_ns),
            other_ns: self.other_ns.saturating_sub(before.other_ns),
            call_total: self.call_total.saturating_sub(before.call_total),
            call_total_ns: self.call_total_ns.saturating_sub(before.call_total_ns),
            call_pre_root_ns: self
                .call_pre_root_ns
                .saturating_sub(before.call_pre_root_ns),
            call_roots_ns: self.call_roots_ns.saturating_sub(before.call_roots_ns),
            call_fast_probes_ns: self
                .call_fast_probes_ns
                .saturating_sub(before.call_fast_probes_ns),
            call_inner_ns: self.call_inner_ns.saturating_sub(before.call_inner_ns),
            inner_total: self.inner_total.saturating_sub(before.inner_total),
            inner_total_ns: self.inner_total_ns.saturating_sub(before.inner_total_ns),
            inner_classify_ns: self
                .inner_classify_ns
                .saturating_sub(before.inner_classify_ns),
            inner_native_ns: self.inner_native_ns.saturating_sub(before.inner_native_ns),
            inner_closure_setup_ns: self
                .inner_closure_setup_ns
                .saturating_sub(before.inner_closure_setup_ns),
            inner_closure_body_ns: self
                .inner_closure_body_ns
                .saturating_sub(before.inner_closure_body_ns),
        }
    }
}

pub(super) fn trace_async_await_resume(
    snapshot: &FrameSnapshot,
    elapsed: std::time::Duration,
    result: &Result<Value, RuntimeError>,
    direct_suffix: bool,
    timing_delta: Option<AsyncAwaitResumeTimingSnapshot>,
) {
    if !async_await_resume_trace_enabled() {
        return;
    }
    let elapsed_ms = elapsed.as_secs_f64() * 1000.0;
    let slow_ms = async_await_resume_trace_slow_ms();
    if slow_ms > 0.0 && elapsed_ms < slow_ms {
        return;
    }
    let (line, col) = async_await_resume_snapshot_line_col(snapshot).unwrap_or((0, 0));
    let url = async_await_resume_trace_url(&snapshot.source_url);
    let op = async_await_resume_snapshot_op(snapshot);
    let result_kind = async_await_resume_result_kind(result);
    let timing = timing_delta
        .map(|d| {
            format!(
                " op_timing_ops={} op_timing_total_ns={} variable_ns={} call_ns={} member_ns={} await_ns={} return_ns={} other_ns={} call_timing_total={} call_timing_total_ns={} call_pre_root_ns={} call_roots_ns={} call_fast_probes_ns={} call_inner_ns={} inner_timing_total={} inner_timing_total_ns={} inner_classify_ns={} inner_native_ns={} inner_closure_setup_ns={} inner_closure_body_ns={}",
                d.op_total,
                d.op_total_ns,
                d.variable_ns,
                d.call_ns,
                d.member_ns,
                d.await_ns,
                d.return_ns,
                d.other_ns,
                d.call_total,
                d.call_total_ns,
                d.call_pre_root_ns,
                d.call_roots_ns,
                d.call_fast_probes_ns,
                d.call_inner_ns,
                d.inner_total,
                d.inner_total_ns,
                d.inner_classify_ns,
                d.inner_native_ns,
                d.inner_closure_setup_ns,
                d.inner_closure_body_ns,
            )
        })
        .unwrap_or_default();
    eprintln!(
        "[async-await-resume-trace] elapsed_ms={elapsed_ms:.3} result={result_kind} direct_suffix={direct_suffix} url={url} line={line} col={col} pc={} op={op} bytecode_len={} locals={} stack={} upvalues={} try_stack={}{}",
        snapshot.pc,
        snapshot.bytecode.len(),
        snapshot.locals.len(),
        snapshot.operand_stack.len(),
        snapshot.upvalues.len(),
        snapshot.try_stack.len(),
        timing
    );
}

#[cfg(test)]
mod terminal_resume_suffix_direct_tests {
    use super::super::*;
    use crate::value::Value;
    use rusty_js_bytecode::op::{encode_op, Op};
    use std::rc::Rc;

    #[test]
    fn async_terminal_resume_suffix_direct_admits_numeric_add_return_only() {
        std::thread::Builder::new()
            .stack_size(16 * 1024 * 1024)
            .spawn(|| {
                let mut module =
                    rusty_js_bytecode::compile_module("0;").expect("compile terminal suffix frame");
                module.bytecode.clear();
                encode_op(&mut module.bytecode, Op::Add);
                encode_op(&mut module.bytecode, Op::Return);

                let mut rt = Runtime::new();
                rt.install_intrinsics();
                let mut frame = Frame::new_module(&module);
                frame.operand_stack.push(Value::Number(4.0));
                frame.operand_stack.push(Value::Number(7.0));

                let result = rt
                    .try_async_await_terminal_resume_suffix_direct(&mut frame)
                    .expect("numeric Add; Return suffix should be admitted")
                    .expect("numeric Add; Return suffix should return");
                assert!(matches!(result, Value::Number(n) if n == 11.0));
                assert_eq!(frame.pc, 2);
                assert!(frame.operand_stack.is_empty());
            })
            .expect("spawn large-stack suffix test")
            .join()
            .expect("large-stack suffix test should pass");
    }

    #[test]
    fn async_terminal_resume_suffix_direct_rejects_string_add() {
        std::thread::Builder::new()
            .stack_size(16 * 1024 * 1024)
            .spawn(|| {
                let mut module =
                    rusty_js_bytecode::compile_module("0;").expect("compile terminal suffix frame");
                module.bytecode.clear();
                encode_op(&mut module.bytecode, Op::Add);
                encode_op(&mut module.bytecode, Op::Return);

                let mut rt = Runtime::new();
                rt.install_intrinsics();
                let mut frame = Frame::new_module(&module);
                frame
                    .operand_stack
                    .push(Value::String(Rc::new(crate::value::JsString::from("a"))));
                frame.operand_stack.push(Value::Number(7.0));

                assert!(rt
                    .try_async_await_terminal_resume_suffix_direct(&mut frame)
                    .is_none());
                assert_eq!(frame.pc, 0);
                assert_eq!(frame.operand_stack.len(), 2);
            })
            .expect("spawn large-stack suffix test")
            .join()
            .expect("large-stack suffix test should pass");
    }
}

pub(crate) enum AsyncResume {

    Value(Value),

    Throw(Value),
}

impl Runtime {

    fn register_pending_async_snapshot_cells(
        &mut self,
        awaited_promise: ObjectRef,
        snapshot: &FrameSnapshot,
    ) {
        let register = |rt: &mut Runtime, cell: &crate::value::UpvalueCell| {
            rt.register_upvalue_cell_owner(awaited_promise, cell);
        };
        for cell in snapshot
            .local_cells
            .iter()
            .flatten()
            .chain(snapshot.this_cell.iter())
            .chain(snapshot.upvalues.iter())
            .chain(snapshot.eval_var_shadow_cells.values())
        {
            register(self, cell);
        }
        for binding in snapshot
            .captured_bindings
            .iter()
            .chain(snapshot.local_captured_bindings.iter().flatten())
        {
            match binding {
                CapturedBinding::Cell(cell)
                | CapturedBinding::EvalVarShadow { cell, .. }
                | CapturedBinding::ImmutableSelfName { cell, .. } => register(self, cell),
                CapturedBinding::GlobalObject { .. } | CapturedBinding::ScriptGlobalVar { .. } => {}
            }
        }
    }

    pub(crate) fn remember_pending_async_snapshot(
        &mut self,
        awaited_promise: ObjectRef,
        continuation_promise: ObjectRef,
        chain: ObjectRef,
        snapshot: &FrameSnapshot,
    ) {
        let mut refs = vec![continuation_promise, chain];
        snapshot.trace_object_refs(&mut refs);
        for id in refs {
            self.remember_new_value_edge(awaited_promise, &Value::Object(id));
        }
        self.register_pending_async_snapshot_cells(awaited_promise, snapshot);
    }

    pub(super) fn run_snapshot_frame_with_module_url<T, F>(
        &mut self,
        snapshot: &FrameSnapshot,
        f: F,
    ) -> Result<T, RuntimeError>
    where
        F: FnOnce(&mut Self) -> Result<T, RuntimeError>,
    {
        let push_url = snapshot.source_url.starts_with("file://")
            && self.current_module_url.last() != Some(&snapshot.source_url);
        if push_url {
            self.current_module_url.push(snapshot.source_url.clone());
        }
        let result = f(self);
        if push_url {
            self.current_module_url.pop();
        }
        result
    }

    pub(crate) fn settle_async_result(
        &mut self,
        p: ObjectRef,
        result: Result<Value, RuntimeError>,
    ) {
        match result {
            Ok(v) => {
                if matches!(v, Value::Object(_)) || !async_result_non_object_fast_path_enabled() {
                    crate::promise::resolve_promise(self, p, v);
                } else {
                    crate::promise::fulfill_promise_non_object(self, p, v);
                }
            }
            Err(RuntimeError::AsyncAwaitSuspended(snapshot, awaited)) => {
                self.park_async_await(p, snapshot, awaited);
            }
            Err(RuntimeError::Thrown(v)) => {
                crate::promise::reject_promise(self, p, v);
            }
            Err(e) => {
                let reason = crate::module::runtime_error_to_rejection_value(self, &e);
                crate::promise::reject_promise(self, p, reason);
            }
        }
    }

    pub(crate) fn resume_suspended_async(
        &mut self,
        snapshot: FrameSnapshot,
        resume: AsyncResume,
    ) -> Result<Value, RuntimeError> {
        let trace_start = async_await_resume_trace_enabled().then(std::time::Instant::now);
        let trace_timing_start = (trace_start.is_some() && async_await_resume_op_timing_enabled())
            .then(AsyncAwaitResumeTimingSnapshot::capture);
        let split_enabled = async_await_frame_resume_counters_enabled();
        let build_start = split_enabled.then(std::time::Instant::now);
        let mut frame = Frame::from(&snapshot);
        let build_ns = build_start
            .map(|start| start.elapsed().as_nanos() as u64)
            .unwrap_or(0);
        let inject_start = split_enabled.then(std::time::Instant::now);
        match resume {
            AsyncResume::Value(v) => frame.push(v),
            AsyncResume::Throw(reason) => {

                inject_throw_into_frame(&mut frame, reason)?;
            }
        };
        let inject_ns = inject_start
            .map(|start| start.elapsed().as_nanos() as u64)
            .unwrap_or(0);
        record_async_await_resume_suffix(&snapshot);
        let module_url_start = split_enabled.then(std::time::Instant::now);
        let push_url = snapshot.source_url.starts_with("file://")
            && self.current_module_url.last() != Some(&snapshot.source_url);
        if push_url {
            self.current_module_url.push(snapshot.source_url.clone());
        }
        let module_url_ns = module_url_start
            .map(|start| start.elapsed().as_nanos() as u64)
            .unwrap_or(0);
        let run_start = split_enabled.then(std::time::Instant::now);
        let op_counter_enabled = async_await_resume_op_counters_enabled();
        if op_counter_enabled {
            self.async_await_resume_op_counter_depth += 1;
        }
        let prior_realm = self.current_realm;
        let prior_global = self.global_object;
        let prior_this = self.current_this.clone();
        self.current_realm = snapshot.creation_realm;
        if let Some(global) = snapshot.creation_global {
            self.global_object = Some(global);
            self.current_this = Value::Object(global);
        }
        if let Some(result) = self.try_async_await_terminal_resume_suffix_direct(&mut frame) {
            self.current_realm = prior_realm;
            self.global_object = prior_global;
            self.current_this = prior_this;
            if op_counter_enabled {
                self.async_await_resume_op_counter_depth -= 1;
            }
            let run_ns = run_start
                .map(|start| start.elapsed().as_nanos() as u64)
                .unwrap_or(0);
            if push_url {
                self.current_module_url.pop();
            }
            record_async_await_frame_resume(build_ns, inject_ns, module_url_ns, run_ns);
            if let Some(start) = trace_start {
                let timing_delta = trace_timing_start
                    .map(|before| AsyncAwaitResumeTimingSnapshot::capture().delta_since(before));
                trace_async_await_resume(&snapshot, start.elapsed(), &result, true, timing_delta);
            }
            return result;
        }
        let result = self.run_frame(&mut frame);
        self.current_realm = prior_realm;
        self.global_object = prior_global;
        self.current_this = prior_this;
        if op_counter_enabled {
            self.async_await_resume_op_counter_depth -= 1;
        }
        let run_ns = run_start
            .map(|start| start.elapsed().as_nanos() as u64)
            .unwrap_or(0);
        if push_url {
            self.current_module_url.pop();
        }
        record_async_await_frame_resume(build_ns, inject_ns, module_url_ns, run_ns);
        if let Some(start) = trace_start {
            let timing_delta = trace_timing_start
                .map(|before| AsyncAwaitResumeTimingSnapshot::capture().delta_since(before));
            trace_async_await_resume(&snapshot, start.elapsed(), &result, false, timing_delta);
        }
        result
    }

    fn try_async_await_terminal_resume_suffix_direct(
        &mut self,
        frame: &mut Frame,
    ) -> Option<Result<Value, RuntimeError>> {
        if !async_await_terminal_resume_suffix_direct_enabled() {
            return None;
        }
        let pc = frame.pc;
        let admitted = frame.try_stack.is_empty()
            && frame.pc + 2 <= frame.bytecode.len()
            && rusty_js_bytecode::op::op_from_byte(frame.bytecode[frame.pc])
                .is_some_and(|op| op == Op::Add)
            && rusty_js_bytecode::op::op_from_byte(frame.bytecode[frame.pc + 1])
                .is_some_and(|op| op == Op::Return)
            && frame.operand_stack.len() >= 2;
        if !admitted {
            record_async_await_terminal_resume_suffix_direct(false, pc);
            return None;
        }
        let r = frame.operand_stack.last()?;
        let l = frame
            .operand_stack
            .get(frame.operand_stack.len().saturating_sub(2))?;
        let (Value::Number(l), Value::Number(r)) = (l, r) else {
            record_async_await_terminal_resume_suffix_direct(false, pc);
            return None;
        };
        let result = Value::Number(l + r);
        self.last_value = result.clone();
        frame.pc += 2;
        frame.operand_stack.truncate(frame.operand_stack.len() - 2);
        record_async_await_terminal_resume_suffix_direct(true, pc);
        Some(Ok(result))
    }

    pub(crate) fn park_async_await(
        &mut self,
        p: ObjectRef,
        snapshot: FrameSnapshot,
        awaited: Value,
    ) {
        let result_promise_async_id = crate::promise::async_hooks_promise_id_value(self, p);
        let awaited_promise = match self
            .promise_resolve_via_with_async_trigger(&awaited, result_promise_async_id.clone())
        {
            Ok(Value::Object(id)) => id,
            _ => {
                let np =
                    crate::promise::new_promise_with_async_trigger(self, result_promise_async_id);
                crate::promise::resolve_promise(self, np, awaited);
                np
            }
        };
        let await_chain_trigger =
            crate::promise::async_hooks_promise_id_value(self, awaited_promise);
        let await_chain = crate::promise::new_promise_with_async_trigger(self, await_chain_trigger);
        let (status, value) = match &self.obj(awaited_promise).internal_kind {
            crate::value::InternalKind::Promise(ps) => (ps.status, ps.value.clone()),
            _ => (crate::value::PromiseStatus::Pending, Value::Undefined),
        };
        match status {
            crate::value::PromiseStatus::Fulfilled => {
                self.mark_rejection_handled(awaited_promise);
                crate::promise::enqueue_reaction(
                    self,
                    Some(PromiseReactionHandler::AsyncAwaitContinuation {
                        promise: p,
                        snapshot: Box::new(snapshot),
                    }),
                    value,
                    await_chain,
                    None,
                    None,
                    false,
                    crate::promise::promise_creation_realm(self, awaited_promise),
                    self.als_context_snapshot(),
                );
            }
            crate::value::PromiseStatus::Rejected => {
                self.mark_rejection_handled(awaited_promise);
                crate::promise::enqueue_reaction(
                    self,
                    Some(PromiseReactionHandler::AsyncAwaitContinuation {
                        promise: p,
                        snapshot: Box::new(snapshot),
                    }),
                    value,
                    await_chain,
                    None,
                    None,
                    true,
                    crate::promise::promise_creation_realm(self, awaited_promise),
                    self.als_context_snapshot(),
                );
            }
            crate::value::PromiseStatus::Pending => {

                self.remember_pending_async_snapshot(awaited_promise, p, await_chain, &snapshot);
                if !async_await_typed_continuation_enabled() {
                    let snap_f = snapshot.clone();
                    let snap_r = snapshot.clone();
                    let fulfill =
                        crate::intrinsics::make_native_with_length("", 1, move |rt, args| {
                            let v = args.first().cloned().unwrap_or(Value::Undefined);
                            let r =
                                rt.resume_suspended_async(snap_f.clone(), AsyncResume::Value(v));
                            rt.settle_async_result(p, r);
                            Ok(Value::Undefined)
                        });
                    let reject =
                        crate::intrinsics::make_native_with_length("", 1, move |rt, args| {
                            let reason = args.first().cloned().unwrap_or(Value::Undefined);
                            let r = rt
                                .resume_suspended_async(snap_r.clone(), AsyncResume::Throw(reason));
                            rt.settle_async_result(p, r);
                            Ok(Value::Undefined)
                        });
                    let fid = self.alloc_object(fulfill);
                    let rid = self.alloc_object(reject);
                    let mut continuation_roots = vec![p];
                    snapshot.collect_roots(&mut continuation_roots);
                    for id in continuation_roots {
                        self.obj_mut(fid).set_own_internal(
                            format!("__async_await_root_{id:?}"),
                            Value::Object(id),
                        );
                        self.obj_mut(rid).set_own_internal(
                            format!("__async_await_root_{id:?}"),
                            Value::Object(id),
                        );
                    }
                    let fulfill_reaction = crate::value::PromiseReaction {
                        handler: Some(PromiseReactionHandler::Callable(Value::Object(fid))),
                        chain: await_chain,
                        cap_resolve: None,
                        cap_reject: None,
                        async_context: Default::default(),
                    };
                    let reject_reaction = crate::value::PromiseReaction {
                        handler: Some(PromiseReactionHandler::Callable(Value::Object(rid))),
                        chain: await_chain,
                        cap_resolve: None,
                        cap_reject: None,
                        async_context: Default::default(),
                    };
                    self.remember_pending_promise_reaction_edges(
                        awaited_promise,
                        &fulfill_reaction,
                    );
                    self.remember_pending_promise_reaction_edges(awaited_promise, &reject_reaction);
                    if let crate::value::InternalKind::Promise(ps) =
                        &mut self.obj_mut(awaited_promise).internal_kind
                    {
                        ps.fulfill_reactions.push(fulfill_reaction);
                        ps.reject_reactions.push(reject_reaction);
                    }
                    return;
                }
                let fulfill_reaction = crate::value::PromiseReaction {
                    handler: Some(PromiseReactionHandler::AsyncAwaitContinuation {
                        promise: p,
                        snapshot: Box::new(snapshot.clone()),
                    }),
                    chain: await_chain,
                    cap_resolve: None,
                    cap_reject: None,
                    async_context: Default::default(),
                };
                let reject_reaction = crate::value::PromiseReaction {
                    handler: Some(PromiseReactionHandler::AsyncAwaitContinuation {
                        promise: p,
                        snapshot: Box::new(snapshot),
                    }),
                    chain: await_chain,
                    cap_resolve: None,
                    cap_reject: None,
                    async_context: Default::default(),
                };
                self.remember_pending_promise_reaction_edges(awaited_promise, &fulfill_reaction);
                self.remember_pending_promise_reaction_edges(awaited_promise, &reject_reaction);
                if let crate::value::InternalKind::Promise(ps) =
                    &mut self.obj_mut(awaited_promise).internal_kind
                {
                    ps.fulfill_reactions.push(fulfill_reaction);
                    ps.reject_reactions.push(reject_reaction);
                }
            }
        }
    }
}
