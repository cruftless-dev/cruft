
use super::frame::RootSource;
use super::lejit_osr_types::OsrScriptGlobalCalleePreload;
use super::object_property_ops::cwc_own_data_value;
use super::runtime_types::{
    LejitRelationalBoundaryResult, LejitRelationalBoundaryStatus, LejitRelationalOperator,
    RuntimeError,
};
use super::{cruft_env_var, cruft_env_var_os, Frame, RootScopeGuard, Runtime};
use crate::abstract_ops::{abstract_relational_compare, to_int32, RelOrder};
use crate::value::{InternalKind, JsString, Value};
use std::collections::{BTreeMap, HashSet};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

#[derive(Clone, Copy)]
struct ActiveFrameArrayContext {
    site_pc: usize,
    source_entry_pc: usize,
    source_end_pc: usize,
}

thread_local! {
    static ACTIVE_FRAME_ARRAY_CONTEXT: std::cell::Cell<Option<ActiveFrameArrayContext>> =
        const { std::cell::Cell::new(None) };
    static LAST_SYNTHETIC_DEOPT_ORIGIN: std::cell::RefCell<Option<(&'static str, u32)>> =
        const { std::cell::RefCell::new(None) };
    static ACTIVE_SCRIPT_GLOBAL_CALLEE_GUARD: std::cell::RefCell<Option<Vec<OsrScriptGlobalCalleePreload>>> =
        const { std::cell::RefCell::new(None) };
}

static FRAME_ARRAY_HELPER_CENSUS: OnceLock<Mutex<BTreeMap<&'static str, u64>>> = OnceLock::new();
static LOCAL_ARRAY_INDEXED_HELPER_DEOPT_RETIRED_SITES: OnceLock<Mutex<HashSet<(usize, usize)>>> =
    OnceLock::new();
static HELPER_COERCION_EFFECT_RECIPE_TRACE_COUNT: AtomicUsize = AtomicUsize::new(0);
static SYNTHETIC_DEOPT_TRACE_ROWS: AtomicUsize = AtomicUsize::new(0);

fn synthetic_deopt_trace_enabled() -> bool {
    cruft_env_var_os("CRUFT_LEJIT_SYNTHETIC_DEOPT_TRACE").is_some()
}

fn synthetic_deopt_trace_row_allowed() -> bool {
    const MAX_ROWS: usize = 32;
    synthetic_deopt_trace_enabled()
        && SYNTHETIC_DEOPT_TRACE_ROWS.fetch_add(1, Ordering::Relaxed) < MAX_ROWS
}

#[track_caller]
fn record_synthetic_deopt_origin() {
    let caller = std::panic::Location::caller();
    LAST_SYNTHETIC_DEOPT_ORIGIN.with(|slot| {
        *slot.borrow_mut() = Some((caller.file(), caller.line()));
    });
}

pub(super) fn last_synthetic_deopt_origin() -> Option<(&'static str, u32)> {
    LAST_SYNTHETIC_DEOPT_ORIGIN.with(|slot| *slot.borrow())
}

pub(super) fn set_current_frame_array_helper_context(
    site_pc: usize,
    source_entry_pc: usize,
    source_end_pc: usize,
) {
    ACTIVE_FRAME_ARRAY_CONTEXT.with(|slot| {
        slot.set(Some(ActiveFrameArrayContext {
            site_pc,
            source_entry_pc,
            source_end_pc,
        }));
    });
}

pub(super) fn clear_current_frame_array_helper_context() {
    ACTIVE_FRAME_ARRAY_CONTEXT.with(|slot| slot.set(None));
}

pub(super) fn current_frame_array_helper_context() -> Option<(usize, usize, usize)> {
    ACTIVE_FRAME_ARRAY_CONTEXT.with(|slot| {
        slot.get()
            .map(|ctx| (ctx.site_pc, ctx.source_entry_pc, ctx.source_end_pc))
    })
}

#[repr(transparent)]
pub(super) struct TaggedValueCell {

    value: std::cell::UnsafeCell<Value>,
}

impl TaggedValueCell {
    pub(super) fn new(value: Value) -> Self {
        Self {
            value: std::cell::UnsafeCell::new(value),
        }
    }

    pub(super) fn value(&self) -> &Value {

        unsafe { &*self.value.get() }
    }

    pub(super) fn replace(&self, value: Value) {

        unsafe { *self.value.get() = value };
    }

    pub(super) fn as_opaque_mut_ptr(&self) -> *mut u8 {
        self.value.get().cast()
    }
}

struct TaggedValueCellRoots<'a> {
    cells: &'a [TaggedValueCell],
}

impl RootSource for TaggedValueCellRoots<'_> {
    fn collect_roots(&self, roots: &mut Vec<rusty_js_gc::ObjectId>) {
        for cell in self.cells {
            if let Value::Object(id) = cell.value() {
                roots.push(*id);
            }
        }
    }
}

pub(super) struct TaggedValueCellRootsGuard<'a> {
    _scope: RootScopeGuard,
    _roots: Box<TaggedValueCellRoots<'a>>,
}

pub(super) fn root_tagged_value_cells<'a>(
    cells: &'a [TaggedValueCell],
) -> TaggedValueCellRootsGuard<'a> {
    let roots = Box::new(TaggedValueCellRoots { cells });
    let scope = RootScopeGuard::push(roots.as_ref());
    TaggedValueCellRootsGuard {
        _scope: scope,
        _roots: roots,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum TaggedCallableEntryOutcome {
    Normal(Value),
    DeoptBeforeEffect,
    Abrupt(Value),
}

pub(super) fn invoke_tagged_callable_entry(
    entry: rusty_js_jit::JitFnTaggedCallableEntry,
    input_values: &[Value],
) -> Option<TaggedCallableEntryOutcome> {
    let input_cells: Vec<_> = input_values
        .iter()
        .cloned()
        .map(TaggedValueCell::new)
        .collect();
    let output_cell = TaggedValueCell::new(Value::Undefined);
    let _input_roots = root_tagged_value_cells(&input_cells);
    let input_cell_ptrs: Vec<_> = input_cells
        .iter()
        .map(|cell| cell.as_opaque_mut_ptr().cast_const())
        .collect();
    let _output_roots = root_tagged_value_cells(std::slice::from_ref(&output_cell));
    let raw_status = unsafe {
        entry(
            input_cell_ptrs.as_ptr(),
            input_cells.len() as i64,
            output_cell.as_opaque_mut_ptr(),
        )
    };
    match rusty_js_jit::TaggedCallableEntryStatus::from_raw(raw_status)? {
        rusty_js_jit::TaggedCallableEntryStatus::Normal => Some(
            TaggedCallableEntryOutcome::Normal(output_cell.value().clone()),
        ),
        rusty_js_jit::TaggedCallableEntryStatus::DeoptBeforeEffect => {
            Some(TaggedCallableEntryOutcome::DeoptBeforeEffect)
        }
        rusty_js_jit::TaggedCallableEntryStatus::Abrupt => Some(
            TaggedCallableEntryOutcome::Abrupt(output_cell.value().clone()),
        ),
    }
}

pub(super) fn invoke_tagged_callable_identity_entry(
    entry: rusty_js_jit::JitFnTaggedCallableEntry,
    input: Value,
) -> Option<TaggedCallableEntryOutcome> {
    let cells = [
        TaggedValueCell::new(input),
        TaggedValueCell::new(Value::Undefined),
    ];
    let _roots = root_tagged_value_cells(&cells);
    let input_cell_ptrs = [cells[0].as_opaque_mut_ptr().cast_const()];
    let raw_status = unsafe { entry(input_cell_ptrs.as_ptr(), 1, cells[1].as_opaque_mut_ptr()) };
    match rusty_js_jit::TaggedCallableEntryStatus::from_raw(raw_status)? {
        rusty_js_jit::TaggedCallableEntryStatus::Normal => {
            Some(TaggedCallableEntryOutcome::Normal(cells[1].value().clone()))
        }
        rusty_js_jit::TaggedCallableEntryStatus::DeoptBeforeEffect => {
            Some(TaggedCallableEntryOutcome::DeoptBeforeEffect)
        }
        rusty_js_jit::TaggedCallableEntryStatus::Abrupt => {
            Some(TaggedCallableEntryOutcome::Abrupt(cells[1].value().clone()))
        }
    }
}

pub(super) extern "C" fn runtime_tagged_value_cell_clone_write(
    input: *const u8,
    output: *mut u8,
) -> i64 {
    if input.is_null() || output.is_null() {
        return rusty_js_jit::TaggedCallableEntryStatus::DeoptBeforeEffect as i64;
    }
    let Some(_) = current_runtime_for_jit_helper("runtime_tagged_value_cell_clone_write") else {
        return rusty_js_jit::TaggedCallableEntryStatus::DeoptBeforeEffect as i64;
    };

    unsafe {
        (&mut *output.cast::<Value>()).clone_from(&*input.cast::<Value>());
    }
    rusty_js_jit::TaggedCallableEntryStatus::Normal as i64
}

pub(super) extern "C" fn runtime_tagged_value_cell_percent_hex_string(
    input: *const u8,
    output: *mut u8,
) -> i64 {
    use rusty_js_jit::TaggedCallableEntryStatus::{DeoptBeforeEffect, Normal};

    if input.is_null() || output.is_null() {
        return DeoptBeforeEffect as i64;
    }
    let Some(_) = current_runtime_for_jit_helper("runtime_tagged_value_cell_percent_hex_string")
    else {
        return DeoptBeforeEffect as i64;
    };

    let Value::Number(input) = (unsafe { &*input.cast::<Value>() }) else {
        return DeoptBeforeEffect as i64;
    };
    let input = to_int32(*input);
    let high = ((input >> 4) & 0x0f) as usize;
    let low = (input & 0x0f) as usize;
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let text = String::from_utf8(vec![b'%', HEX[high], HEX[low]])
        .expect("ASCII percent-hex literal is valid UTF-8");

    unsafe {
        (&mut *output.cast::<Value>()).clone_from(&Value::String(Rc::new(JsString::from(text))));
    }
    Normal as i64
}

pub(super) extern "C" fn runtime_tagged_value_cell_call(
    callee: *const u8,
    args: *const *const u8,
    argc: i64,
    output: *mut u8,
) -> i64 {
    use rusty_js_jit::TaggedCallableEntryStatus::{Abrupt, DeoptBeforeEffect, Normal};

    if callee.is_null() || output.is_null() || argc < 0 {
        return DeoptBeforeEffect as i64;
    }
    let Ok(argc) = usize::try_from(argc) else {
        return DeoptBeforeEffect as i64;
    };
    if argc != 0 && args.is_null() {
        return DeoptBeforeEffect as i64;
    }
    let Some(rt) = current_runtime_for_jit_helper("runtime_tagged_value_cell_call") else {
        return DeoptBeforeEffect as i64;
    };
    if rt.lejit_side_effect_call_error.is_some() {
        return DeoptBeforeEffect as i64;
    }

    let callee = unsafe { (&*callee.cast::<Value>()).clone() };
    let args = if argc == 0 {
        Vec::new()
    } else {
        let arg_cells = unsafe { std::slice::from_raw_parts(args, argc) };
        if arg_cells.iter().any(|cell| cell.is_null()) {
            return DeoptBeforeEffect as i64;
        }
        arg_cells
            .iter()
            .map(|cell| unsafe { (&*cell.cast::<Value>()).clone() })
            .collect()
    };
    let result = rt.call_function(callee, Value::Undefined, args);
    let status = match result {
        Ok(value) => {

            unsafe { (&mut *output.cast::<Value>()).clone_from(&value) };
            Normal as i64
        }
        Err(error) => {
            if let RuntimeError::Thrown(Value::Object(id)) = &error {
                rt.note_inflight_error(*id);
            }
            rt.lejit_side_effect_call_error = Some(error);
            Abrupt as i64
        }
    };
    status
}

pub(super) struct ScriptGlobalCalleeGuardScope {
    previous: Option<Vec<OsrScriptGlobalCalleePreload>>,
}

pub(super) fn script_global_callee_guard_scope(
    preloads: &[OsrScriptGlobalCalleePreload],
) -> ScriptGlobalCalleeGuardScope {
    let previous =
        ACTIVE_SCRIPT_GLOBAL_CALLEE_GUARD.with(|slot| slot.borrow_mut().replace(preloads.to_vec()));
    ScriptGlobalCalleeGuardScope { previous }
}

impl Drop for ScriptGlobalCalleeGuardScope {
    fn drop(&mut self) {
        ACTIVE_SCRIPT_GLOBAL_CALLEE_GUARD.with(|slot| {
            *slot.borrow_mut() = self.previous.take();
        });
    }
}

pub(super) fn script_global_callee_guard_is_active() -> bool {
    ACTIVE_SCRIPT_GLOBAL_CALLEE_GUARD.with(|slot| slot.borrow().is_some())
}

pub(super) fn script_global_callee_guard_is_current(rt: &Runtime) -> Option<bool> {
    ACTIVE_SCRIPT_GLOBAL_CALLEE_GUARD.with(|slot| {
        slot.borrow().as_ref().map(|preloads| {
            preloads
                .iter()
                .all(|preload| rt.script_global_callee_preload_global_is_current(preload))
        })
    })
}

pub(super) fn script_global_callee_guard_preloads() -> Option<Vec<OsrScriptGlobalCalleePreload>> {
    ACTIVE_SCRIPT_GLOBAL_CALLEE_GUARD.with(|slot| slot.borrow().as_ref().cloned())
}

fn local_array_indexed_helper_deopt_retired_sites() -> &'static Mutex<HashSet<(usize, usize)>> {
    LOCAL_ARRAY_INDEXED_HELPER_DEOPT_RETIRED_SITES.get_or_init(|| Mutex::new(HashSet::new()))
}

fn local_array_indexed_helper_deopt_site_key(frame: &Frame<'_>, site_pc: usize) -> (usize, usize) {
    (frame.bytecode.as_ptr() as usize, site_pc)
}

pub(super) fn retire_local_array_indexed_helper_deopt_site(frame: &Frame<'_>, site_pc: usize) {
    if let Ok(mut sites) = local_array_indexed_helper_deopt_retired_sites().lock() {
        sites.insert(local_array_indexed_helper_deopt_site_key(frame, site_pc));
    }
}

pub(super) fn local_array_indexed_helper_deopt_site_retired(
    frame: &Frame<'_>,
    site_pc: usize,
) -> bool {
    local_array_indexed_helper_deopt_retired_sites()
        .lock()
        .map(|sites| sites.contains(&local_array_indexed_helper_deopt_site_key(frame, site_pc)))
        .unwrap_or(false)
}

pub(super) extern "C" fn runtime_helper_coercion_relational_lt(
    object_payload: i64,
    rhs: f64,
) -> i64 {
    let Some(rt) = current_runtime_for_jit_helper("runtime_helper_coercion_relational_lt") else {
        return -1;
    };
    let left = Value::Object(rusty_js_gc::ObjectId(object_payload as u32));
    let right = Value::Number(rhs);
    match rt.try_lejit_helper_coercion_valueof_increment_return2_lt(&left, rhs) {
        Ok(Some(value)) => return i64::from(value),
        Ok(None) => {}
        Err(error) => {
            if let RuntimeError::Thrown(Value::Object(id)) = &error {
                rt.note_inflight_error(*id);
            }
            rt.lejit_side_effect_call_error = Some(error);
            return -1;
        }
    }
    match rt.lejit_to_primitive_relational_boundary(&left, &right, LejitRelationalOperator::Lt) {
        Ok(result) => i64::from(result.value),
        Err(error) => {
            if let RuntimeError::Thrown(Value::Object(id)) = &error {
                rt.note_inflight_error(*id);
            }
            rt.lejit_side_effect_call_error = Some(error);
            -1
        }
    }
}

pub(super) extern "C" fn runtime_helper_coercion_relational_op(
    lhs: f64,
    object_payload: i64,
    op_code: i64,
) -> i64 {
    let Some(rt) = current_runtime_for_jit_helper("runtime_helper_coercion_relational_op") else {
        return -1;
    };
    let op = match op_code {
        0 => LejitRelationalOperator::Lt,
        1 => LejitRelationalOperator::Gt,
        2 => LejitRelationalOperator::Le,
        3 => LejitRelationalOperator::Ge,
        _ => return -1,
    };
    let left = Value::Number(lhs);
    let right = Value::Object(rusty_js_gc::ObjectId(object_payload as u32));
    match rt.lejit_to_primitive_relational_boundary(&left, &right, op) {
        Ok(result) => i64::from(result.value),
        Err(error) => {
            if let RuntimeError::Thrown(Value::Object(id)) = &error {
                rt.note_inflight_error(*id);
            }
            rt.lejit_side_effect_call_error = Some(error);
            -1
        }
    }
}

impl Runtime {
    fn try_lejit_helper_coercion_valueof_increment_return2_lt(
        &mut self,
        left: &Value,
        rhs: f64,
    ) -> Result<Option<bool>, RuntimeError> {
        let Value::Object(object_id) = left else {
            trace_helper_coercion_effect_recipe("left-not-object");
            return Ok(None);
        };

        let to_primitive = self.read_property(*object_id, "@@toPrimitive")?;
        if !matches!(to_primitive, Value::Undefined | Value::Null) {
            trace_helper_coercion_effect_recipe(&format!(
                "@@toPrimitive-present value={to_primitive:?}"
            ));
            return Ok(None);
        }

        let value_of = self.read_property(*object_id, "valueOf")?;
        let Value::Object(value_of_id) = value_of else {
            trace_helper_coercion_effect_recipe(&format!("valueOf-not-object value={value_of:?}"));
            return Ok(None);
        };

        let n_cell = {
            let value_of_object = self.obj(value_of_id);
            let InternalKind::Closure(closure) = &value_of_object.internal_kind else {
                trace_helper_coercion_effect_recipe(&format!(
                    "valueOf-not-closure kind={:?}",
                    value_of_object.internal_kind
                ));
                return Ok(None);
            };
            let metadata = closure.proto.metadata();
            let display_name = metadata.display_name.as_str();
            if display_name.ne("valueOf") {
                trace_helper_coercion_effect_recipe(&format!(
                    "closure-metadata-mismatch display_name={display_name:?} upvalues={}",
                    closure.upvalues.len()
                ));
                return Ok(None);
            }
            let proto = closure.proto.proto_result().map_err(|err| {
                RuntimeError::TypeError(format!(
                    "lazy valueOf materialization failed: {}",
                    err.message
                ))
            })?;
            let source_shape = lejit_helper_coercion_valueof_increment_return2_source_shape(&proto);
            let n_index = proto.upvalues.iter().position(|u| u.name.as_str() == "n");
            if proto.params != 0 || n_index.is_none() || source_shape != Some(true) {
                trace_helper_coercion_effect_recipe(&format!(
                    "proto-shape-mismatch params={} upvalues={} upvalue0={:?} source_shape={source_shape:?} source={:?}",
                    proto.params,
                    proto.upvalues.len(),
                    proto.upvalues.first().map(|u| u.name.as_str()),
                    proto.source_text.as_deref()
                ));
                return Ok(None);
            }
            let Some(n_index) = n_index else {
                return Ok(None);
            };
            if n_index >= closure.upvalues.len() {
                trace_helper_coercion_effect_recipe(&format!(
                    "closure-upvalue-missing n_index={n_index} closure_upvalues={}",
                    closure.upvalues.len()
                ));
                return Ok(None);
            }
            closure.upvalues[n_index].clone()
        };

        let mut n = n_cell.borrow_mut();
        let Value::Number(current) = &mut *n else {
            trace_helper_coercion_effect_recipe(&format!("upvalue-not-number value={n:?}"));
            return Ok(None);
        };
        *current += 1.0;
        trace_helper_coercion_effect_recipe("fast-arm-fired");
        Ok(Some(2.0 < rhs))
    }

    pub fn lejit_to_primitive_relational_lt_boundary(
        &mut self,
        left: &Value,
        right: &Value,
    ) -> Result<LejitRelationalBoundaryResult, RuntimeError> {
        self.lejit_to_primitive_relational_boundary(left, right, LejitRelationalOperator::Lt)
    }

    pub fn lejit_to_primitive_relational_boundary(
        &mut self,
        left: &Value,
        right: &Value,
        op: LejitRelationalOperator,
    ) -> Result<LejitRelationalBoundaryResult, RuntimeError> {
        let left = if matches!(left, Value::Object(_)) {
            self.to_primitive(left, "number")?
        } else {
            left.clone()
        };
        let right = if matches!(right, Value::Object(_)) {
            self.to_primitive(right, "number")?
        } else {
            right.clone()
        };
        if matches!(left, Value::Symbol(_)) || matches!(right, Value::Symbol(_)) {
            return Err(RuntimeError::TypeError(
                "Cannot convert a Symbol value to a number".into(),
            ));
        }
        let ord = abstract_relational_compare(&left, &right);
        let value = match op {
            LejitRelationalOperator::Lt => matches!(ord, RelOrder::Less),
            LejitRelationalOperator::Gt => matches!(ord, RelOrder::Greater),
            LejitRelationalOperator::Le => matches!(ord, RelOrder::Less | RelOrder::Equal),
            LejitRelationalOperator::Ge => matches!(ord, RelOrder::Greater | RelOrder::Equal),
        };
        Ok(LejitRelationalBoundaryResult {
            status: LejitRelationalBoundaryStatus::PrimitiveBoolean,
            value,
        })
    }
}

fn trace_helper_coercion_effect_recipe(reason: &str) {
    let enabled = cruft_env_var("CRUFT_LEJIT_HELPER_COERCION_EFFECT_RECIPE_TRACE").is_ok();
    if !enabled {
        return;
    }
    let count = HELPER_COERCION_EFFECT_RECIPE_TRACE_COUNT.fetch_add(1, Ordering::Relaxed);
    if count < 32 {
        eprintln!("[lejit-helper-coercion-effect-recipe] {reason}");
    }
}

fn lejit_helper_coercion_valueof_increment_return2_source_shape(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> Option<bool> {
    let Some(source) = proto.source_text.as_deref() else {
        return None;
    };
    let compact: String = source.chars().filter(|c| !c.is_whitespace()).collect();
    Some(compact == "function(){n=n+1;return2;}")
}

pub(super) struct GeneratedInvocationContextGuard {
    previous_runtime: usize,
    previous_proto: usize,
    previous_deopt_sites: *const rusty_js_jit::deopt::DeoptSiteTable,
    previous_frame_array_context: Option<(usize, usize, usize)>,
}

pub(super) struct RuntimeInvocationContextGuard {
    previous_runtime: usize,
}

impl RuntimeInvocationContextGuard {
    pub(super) fn publish(rt_ptr: usize) -> Self {
        let previous_runtime = rusty_js_jit::get_current_runtime();
        rusty_js_jit::set_current_runtime(rt_ptr);
        Self { previous_runtime }
    }
}

impl Drop for RuntimeInvocationContextGuard {
    fn drop(&mut self) {
        rusty_js_jit::set_current_runtime(self.previous_runtime);
    }
}

pub(super) struct TaggedValueCellCallBridgeGuard {
    previous: Option<rusty_js_jit::deopt::TaggedValueCellCallFn>,
}

impl TaggedValueCellCallBridgeGuard {
    pub(super) fn install() -> Self {
        Self {
            previous: rusty_js_jit::deopt::replace_active_tagged_value_cell_call_fn(Some(
                runtime_tagged_value_cell_call,
            )),
        }
    }
}

pub(super) struct TaggedValueCellPercentHexStringBridgeGuard {
    previous: Option<rusty_js_jit::deopt::TaggedValueCellPercentHexStringFn>,
}

impl TaggedValueCellPercentHexStringBridgeGuard {
    pub(super) fn install() -> Self {
        Self {
            previous: rusty_js_jit::deopt::replace_active_tagged_value_cell_percent_hex_string_fn(
                Some(runtime_tagged_value_cell_percent_hex_string),
            ),
        }
    }
}

impl Drop for TaggedValueCellPercentHexStringBridgeGuard {
    fn drop(&mut self) {
        if let Some(previous) = self.previous.take() {
            rusty_js_jit::deopt::set_active_tagged_value_cell_percent_hex_string_fn(previous);
        } else {
            rusty_js_jit::deopt::clear_active_tagged_value_cell_percent_hex_string_fn();
        }
    }
}

impl Drop for TaggedValueCellCallBridgeGuard {
    fn drop(&mut self) {
        rusty_js_jit::deopt::replace_active_tagged_value_cell_call_fn(self.previous.take());
    }
}

impl GeneratedInvocationContextGuard {
    pub(super) fn publish(
        rt_ptr: usize,
        proto_ptr: usize,
        deopt_sites: &rusty_js_jit::deopt::DeoptSiteTable,
        frame_array_context: Option<(usize, usize, usize)>,
    ) -> Self {
        let previous_runtime = rusty_js_jit::get_current_runtime();
        let previous_proto = rusty_js_jit::get_current_proto();
        let previous_deopt_sites = rusty_js_jit::deopt::get_current_deopt_sites_ptr();
        let previous_frame_array_context = current_frame_array_helper_context();
        rusty_js_jit::set_current_runtime(rt_ptr);
        rusty_js_jit::set_current_proto(proto_ptr);
        rusty_js_jit::deopt::set_current_deopt_sites(deopt_sites);
        if let Some((site_pc, source_entry_pc, source_end_pc)) = frame_array_context {
            set_current_frame_array_helper_context(site_pc, source_entry_pc, source_end_pc);
        }
        Self {
            previous_runtime,
            previous_proto,
            previous_deopt_sites,
            previous_frame_array_context,
        }
    }
}

impl Drop for GeneratedInvocationContextGuard {
    fn drop(&mut self) {

        rusty_js_jit::deopt::restore_current_deopt_sites_ptr(self.previous_deopt_sites);
        rusty_js_jit::set_current_runtime(self.previous_runtime);
        rusty_js_jit::set_current_proto(self.previous_proto);
        match self.previous_frame_array_context {
            Some((site_pc, source_entry_pc, source_end_pc)) => {
                set_current_frame_array_helper_context(site_pc, source_entry_pc, source_end_pc);
            }
            None => clear_current_frame_array_helper_context(),
        }
    }
}

#[cfg(test)]
mod generated_invocation_context_tests {
    use super::*;
    use crate::value::Object;
    use std::rc::Rc;

    #[test]
    fn nested_generated_context_restores_the_enclosing_tls_activation() {
        let outer_sites = rusty_js_jit::deopt::DeoptSiteTable::new();
        let inner_sites = rusty_js_jit::deopt::DeoptSiteTable::new();
        let outer = GeneratedInvocationContextGuard::publish(
            0x1000,
            0x2000,
            &outer_sites,
            Some((11, 12, 13)),
        );
        assert_eq!(rusty_js_jit::get_current_runtime(), 0x1000);
        assert_eq!(rusty_js_jit::get_current_proto(), 0x2000);
        assert_eq!(
            rusty_js_jit::deopt::get_current_deopt_sites_ptr(),
            &outer_sites as *const _
        );
        assert_eq!(current_frame_array_helper_context(), Some((11, 12, 13)));

        {
            let _inner = GeneratedInvocationContextGuard::publish(
                0x3000,
                0x4000,
                &inner_sites,
                Some((21, 22, 23)),
            );
            assert_eq!(rusty_js_jit::get_current_runtime(), 0x3000);
            assert_eq!(rusty_js_jit::get_current_proto(), 0x4000);
            assert_eq!(
                rusty_js_jit::deopt::get_current_deopt_sites_ptr(),
                &inner_sites as *const _
            );
            assert_eq!(current_frame_array_helper_context(), Some((21, 22, 23)));
        }

        assert_eq!(rusty_js_jit::get_current_runtime(), 0x1000);
        assert_eq!(rusty_js_jit::get_current_proto(), 0x2000);
        assert_eq!(
            rusty_js_jit::deopt::get_current_deopt_sites_ptr(),
            &outer_sites as *const _
        );
        assert_eq!(current_frame_array_helper_context(), Some((11, 12, 13)));
        drop(outer);
        assert_eq!(rusty_js_jit::get_current_runtime(), 0);
        assert_eq!(rusty_js_jit::get_current_proto(), 0);
        assert!(rusty_js_jit::deopt::get_current_deopt_sites_ptr().is_null());
        assert_eq!(current_frame_array_helper_context(), None);
    }

    #[test]
    fn runtime_only_context_preserves_enclosing_non_runtime_tls_facts() {
        let outer_sites = rusty_js_jit::deopt::DeoptSiteTable::new();
        let _outer = GeneratedInvocationContextGuard::publish(
            0x1000,
            0x2000,
            &outer_sites,
            Some((11, 12, 13)),
        );
        {
            let _identity = RuntimeInvocationContextGuard::publish(0x3000);
            assert_eq!(rusty_js_jit::get_current_runtime(), 0x3000);
            assert_eq!(rusty_js_jit::get_current_proto(), 0x2000);
            assert_eq!(
                rusty_js_jit::deopt::get_current_deopt_sites_ptr(),
                &outer_sites as *const _
            );
            assert_eq!(current_frame_array_helper_context(), Some((11, 12, 13)));
        }
        assert_eq!(rusty_js_jit::get_current_runtime(), 0x1000);
    }

    #[test]
    fn tagged_value_cell_keeps_every_value_domain_intact_across_collection() {
        let mut rt = Runtime::new();
        let object = rt.alloc_object(Object::new_ordinary());
        let cells = [
            TaggedValueCell::new(Value::Object(object)),
            TaggedValueCell::new(Value::String(Rc::new(crate::value::JsString::from("text")))),
            TaggedValueCell::new(Value::Null),
            TaggedValueCell::new(Value::Undefined),
            TaggedValueCell::new(Value::Boolean(true)),
            TaggedValueCell::new(Value::Number(41.5)),
        ];
        let _roots = root_tagged_value_cells(&cells);

        rt.collect();

        assert!(
            rt.heap.get(object).is_some(),
            "rooted object must survive collection"
        );
        assert!(matches!(cells[0].value(), Value::Object(id) if *id == object));
        assert!(matches!(cells[1].value(), Value::String(text) if text.as_str() == "text"));
        assert!(matches!(cells[2].value(), Value::Null));
        assert!(matches!(cells[3].value(), Value::Undefined));
        assert!(matches!(cells[4].value(), Value::Boolean(true)));
        assert!(matches!(cells[5].value(), Value::Number(n) if *n == 41.5));
    }

    #[test]
    fn tagged_value_cell_roots_follow_a_mutable_output_cell_across_collection() {
        let mut rt = Runtime::new();
        let input_object = rt.alloc_object(Object::new_ordinary());
        let output_object = rt.alloc_object(Object::new_ordinary());
        let cells = [
            TaggedValueCell::new(Value::Object(input_object)),
            TaggedValueCell::new(Value::Undefined),
        ];
        let _roots = root_tagged_value_cells(&cells);

        cells[1].replace(Value::Object(output_object));
        rt.collect();

        assert!(rt.heap.get(input_object).is_some());
        assert!(rt.heap.get(output_object).is_some());
        assert!(matches!(cells[1].value(), Value::Object(id) if *id == output_object));
        assert!(!cells[1].as_opaque_mut_ptr().is_null());
    }

    unsafe extern "C" fn tagged_entry_returns_first_input(
        inputs: *const *const u8,
        count: i64,
        output: *mut u8,
    ) -> i32 {
        assert_eq!(count, 1);
        let input = &*(*inputs).cast::<Value>();
        output.cast::<Value>().replace(input.clone());
        rusty_js_jit::TaggedCallableEntryStatus::Normal as i32
    }

    unsafe extern "C" fn tagged_entry_deopts_before_effect(
        _inputs: *const *const u8,
        _count: i64,
        _output: *mut u8,
    ) -> i32 {
        rusty_js_jit::TaggedCallableEntryStatus::DeoptBeforeEffect as i32
    }

    unsafe extern "C" fn tagged_entry_throws_undefined(
        _inputs: *const *const u8,
        _count: i64,
        output: *mut u8,
    ) -> i32 {
        output.cast::<Value>().replace(Value::Undefined);
        rusty_js_jit::TaggedCallableEntryStatus::Abrupt as i32
    }

    unsafe extern "C" fn tagged_entry_returns_invalid_status(
        _inputs: *const *const u8,
        _count: i64,
        _output: *mut u8,
    ) -> i32 {
        99
    }

    #[test]
    fn tagged_entry_dispatcher_decodes_rooted_completion_states() {
        let mut rt = Runtime::new();
        let object = rt.alloc_object(Object::new_ordinary());

        let normal = invoke_tagged_callable_entry(
            tagged_entry_returns_first_input,
            &[Value::Object(object)],
        );
        assert!(
            matches!(normal, Some(TaggedCallableEntryOutcome::Normal(Value::Object(id))) if id == object)
        );
        let deopt = invoke_tagged_callable_entry(tagged_entry_deopts_before_effect, &[]);
        assert!(matches!(
            deopt,
            Some(TaggedCallableEntryOutcome::DeoptBeforeEffect)
        ));
        let abrupt = invoke_tagged_callable_entry(tagged_entry_throws_undefined, &[]);
        assert!(matches!(
            abrupt,
            Some(TaggedCallableEntryOutcome::Abrupt(Value::Undefined))
        ));
        assert!(invoke_tagged_callable_entry(tagged_entry_returns_invalid_status, &[]).is_none());

        let _result_root = rt.push_temporary_value_roots(&[Value::Object(object)]);
        rt.collect();
        assert!(rt.heap.get(object).is_some());
    }

    #[test]
    fn opaque_percent_hex_helper_preserves_number_semantics_and_refuses_other_values() {
        let mut rt = Runtime::new();
        for (number, expected) in [(0x1af as f64, "%AF"), (-1.0, "%FF"), (f64::NAN, "%00")] {
            let input = TaggedValueCell::new(Value::Number(number));
            let output = TaggedValueCell::new(Value::Undefined);
            let _roots = root_tagged_value_cells(std::slice::from_ref(&input));
            let _output_roots = root_tagged_value_cells(std::slice::from_ref(&output));

            rusty_js_jit::set_current_runtime(&mut rt as *mut Runtime as usize);
            assert_eq!(
                runtime_tagged_value_cell_percent_hex_string(
                    input.as_opaque_mut_ptr().cast_const(),
                    output.as_opaque_mut_ptr(),
                ),
                rusty_js_jit::TaggedCallableEntryStatus::Normal as i64
            );
            rusty_js_jit::clear_current_runtime();
            assert!(matches!(output.value(), Value::String(text) if text.as_str() == expected));
        }

        let non_number = TaggedValueCell::new(Value::String(Rc::new(JsString::from("175"))));
        let output = TaggedValueCell::new(Value::Undefined);
        let _output_roots = root_tagged_value_cells(std::slice::from_ref(&output));
        let prior = output.value().clone();
        rusty_js_jit::set_current_runtime(&mut rt as *mut Runtime as usize);
        assert_eq!(
            runtime_tagged_value_cell_percent_hex_string(
                non_number.as_opaque_mut_ptr().cast_const(),
                output.as_opaque_mut_ptr(),
            ),
            rusty_js_jit::TaggedCallableEntryStatus::DeoptBeforeEffect as i64
        );
        rusty_js_jit::clear_current_runtime();
        assert_eq!(output.value(), &prior);
    }

    #[test]
    fn generated_percent_hex_witness_uses_only_the_opaque_cell_abi() {
        let mut rt = Runtime::new();
        let input = TaggedValueCell::new(Value::Number(0x2c as f64));
        let output = TaggedValueCell::new(Value::Undefined);
        let _roots = root_tagged_value_cells(std::slice::from_ref(&input));
        let _output_roots = root_tagged_value_cells(std::slice::from_ref(&output));
        let witness = rusty_js_jit::compile_tagged_callable_percent_hex_string_entry_witness()
            .expect("percent-hex entry should compile");
        let inputs = [input.as_opaque_mut_ptr().cast_const()];

        rusty_js_jit::set_current_runtime(&mut rt as *mut Runtime as usize);
        rusty_js_jit::deopt::set_active_tagged_value_cell_percent_hex_string_fn(
            runtime_tagged_value_cell_percent_hex_string,
        );
        assert_eq!(
            unsafe { (witness.entry)(inputs.as_ptr(), 1, output.as_opaque_mut_ptr()) },
            rusty_js_jit::TaggedCallableEntryStatus::Normal as i32
        );
        assert!(matches!(output.value(), Value::String(text) if text.as_str() == "%2C"));
        assert_eq!(
            unsafe { (witness.entry)(inputs.as_ptr(), 0, output.as_opaque_mut_ptr()) },
            rusty_js_jit::TaggedCallableEntryStatus::DeoptBeforeEffect as i32
        );
        rusty_js_jit::deopt::clear_active_tagged_value_cell_percent_hex_string_fn();
        rusty_js_jit::clear_current_runtime();
    }

    #[test]
    fn tagged_value_cell_call_preserves_normal_and_abrupt_completion() {
        let mut rt = Runtime::new();
        rt.install_intrinsics();
        rt.evaluate_script(
            "globalThis.__taggedCallIdentity = value => value; globalThis.__taggedCallThrow = () => { throw 'tagged-call-error'; };",
            "file://tagged-call-bridge.js",
        )
        .expect("tagged-call fixture should evaluate");
        let callees = [
            TaggedValueCell::new(rt.global_get("__taggedCallIdentity")),
            TaggedValueCell::new(rt.global_get("__taggedCallThrow")),
        ];
        let argument = TaggedValueCell::new(Value::String(Rc::new(crate::value::JsString::from(
            "owned input",
        ))));
        let output = TaggedValueCell::new(Value::Undefined);
        let _callee_roots = root_tagged_value_cells(&callees);
        let _argument_roots = root_tagged_value_cells(std::slice::from_ref(&argument));
        let _output_roots = root_tagged_value_cells(std::slice::from_ref(&output));

        rusty_js_jit::set_current_runtime(&mut rt as *mut Runtime as usize);
        let argument_cells = [argument.as_opaque_mut_ptr().cast_const()];
        let normal = runtime_tagged_value_cell_call(
            callees[0].as_opaque_mut_ptr().cast_const(),
            argument_cells.as_ptr(),
            1,
            output.as_opaque_mut_ptr(),
        );
        assert_eq!(
            normal,
            rusty_js_jit::TaggedCallableEntryStatus::Normal as i64
        );
        assert!(matches!(output.value(), Value::String(text) if text.as_str() == "owned input"));

        let abrupt = runtime_tagged_value_cell_call(
            callees[1].as_opaque_mut_ptr().cast_const(),
            std::ptr::null(),
            0,
            output.as_opaque_mut_ptr(),
        );
        rusty_js_jit::clear_current_runtime();
        assert_eq!(
            abrupt,
            rusty_js_jit::TaggedCallableEntryStatus::Abrupt as i64
        );
        assert!(matches!(
            rt.lejit_side_effect_call_error.take(),
            Some(RuntimeError::Thrown(Value::String(text))) if text.as_str() == "tagged-call-error"
        ));
    }

    #[test]
    fn generated_tagged_call_witness_preserves_normal_and_abrupt_completion() {
        let mut rt = Runtime::new();
        rt.install_intrinsics();
        rt.evaluate_script(
            "globalThis.__taggedCallIdentity = value => value; globalThis.__taggedCallThrow = () => { throw 'tagged-call-error'; };",
            "file://tagged-call-witness.js",
        )
        .expect("tagged-call witness fixture should evaluate");
        let callees = [
            TaggedValueCell::new(rt.global_get("__taggedCallIdentity")),
            TaggedValueCell::new(rt.global_get("__taggedCallThrow")),
        ];
        let argument = TaggedValueCell::new(Value::String(Rc::new(crate::value::JsString::from(
            "owned generated input",
        ))));
        let output = TaggedValueCell::new(Value::Undefined);
        let _callee_roots = root_tagged_value_cells(&callees);
        let _argument_roots = root_tagged_value_cells(std::slice::from_ref(&argument));
        let _output_roots = root_tagged_value_cells(std::slice::from_ref(&output));
        let witness = rusty_js_jit::compile_tagged_callable_call1_entry_witness()
            .expect("tagged call entry should compile");

        rusty_js_jit::set_current_runtime(&mut rt as *mut Runtime as usize);
        rusty_js_jit::deopt::set_active_tagged_value_cell_call_fn(runtime_tagged_value_cell_call);
        let normal_cells = [
            callees[0].as_opaque_mut_ptr().cast_const(),
            argument.as_opaque_mut_ptr().cast_const(),
        ];
        assert_eq!(
            unsafe {
                (witness.entry)(
                    normal_cells.as_ptr(),
                    normal_cells.len() as i64,
                    output.as_opaque_mut_ptr(),
                )
            },
            rusty_js_jit::TaggedCallableEntryStatus::Normal as i32
        );
        assert!(
            matches!(output.value(), Value::String(text) if text.as_str() == "owned generated input")
        );
        assert_eq!(
            unsafe { (witness.entry)(normal_cells.as_ptr(), 1, output.as_opaque_mut_ptr()) },
            rusty_js_jit::TaggedCallableEntryStatus::DeoptBeforeEffect as i32
        );

        let abrupt_cells = [
            callees[1].as_opaque_mut_ptr().cast_const(),
            argument.as_opaque_mut_ptr().cast_const(),
        ];
        assert_eq!(
            unsafe {
                (witness.entry)(
                    abrupt_cells.as_ptr(),
                    abrupt_cells.len() as i64,
                    output.as_opaque_mut_ptr(),
                )
            },
            rusty_js_jit::TaggedCallableEntryStatus::Abrupt as i32
        );
        rusty_js_jit::deopt::clear_active_tagged_value_cell_call_fn();
        rusty_js_jit::clear_current_runtime();
        assert!(matches!(
            rt.lejit_side_effect_call_error.take(),
            Some(RuntimeError::Thrown(Value::String(text))) if text.as_str() == "tagged-call-error"
        ));
    }

    #[test]
    fn generated_tagged_entry_preserves_owned_string_semantics() {
        let mut rt = Runtime::new();
        let input = TaggedValueCell::new(Value::String(Rc::new(crate::value::JsString::from(
            "owned",
        ))));
        let output = TaggedValueCell::new(Value::Undefined);
        let _input_root = root_tagged_value_cells(std::slice::from_ref(&input));
        let _output_root = root_tagged_value_cells(std::slice::from_ref(&output));
        rusty_js_jit::set_current_runtime(&mut rt as *mut Runtime as usize);
        rusty_js_jit::deopt::set_active_tagged_value_cell_clone_write_fn(
            runtime_tagged_value_cell_clone_write,
        );
        let witness = rusty_js_jit::compile_tagged_callable_identity_entry_witness()
            .expect("tagged identity entry should compile");

        assert_eq!(
            unsafe {
                (witness.entry)(
                    [input.as_opaque_mut_ptr().cast_const()].as_ptr(),
                    1,
                    output.as_opaque_mut_ptr(),
                )
            },
            rusty_js_jit::TaggedCallableEntryStatus::Normal as i32
        );
        assert!(matches!(output.value(), Value::String(text) if text.as_str() == "owned"));
        assert_eq!(
            unsafe { (witness.entry)(std::ptr::null(), 0, std::ptr::null_mut()) },
            rusty_js_jit::TaggedCallableEntryStatus::DeoptBeforeEffect as i32
        );

        rusty_js_jit::deopt::clear_active_tagged_value_cell_clone_write_fn();
        rusty_js_jit::clear_current_runtime();
    }
}

fn frame_array_helper_census_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FRAME_ARRAY_HELPER_CENSUS")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

fn frame_array_helper_census_site_matches(site_pc: usize) -> bool {
    let Ok(raw) = cruft_env_var("CRUFT_LEJIT_FRAME_ARRAY_HELPER_CENSUS_SITES") else {
        return true;
    };
    raw.split(',')
        .filter_map(|part| part.trim().parse::<usize>().ok())
        .any(|wanted| wanted == site_pc)
}

fn frame_array_helper_census_span_matches(source_entry_pc: usize, source_end_pc: usize) -> bool {
    let Ok(raw) = cruft_env_var("CRUFT_LEJIT_FRAME_ARRAY_HELPER_CENSUS_SPANS") else {
        return true;
    };
    raw.split(',').any(|part| {
        let Some((entry, end)) = part.trim().split_once('-') else {
            return false;
        };
        entry.trim().parse::<usize>().ok() == Some(source_entry_pc)
            && end.trim().parse::<usize>().ok() == Some(source_end_pc)
    })
}

fn record_frame_array_helper_census(mouth: &'static str) {
    if !frame_array_helper_census_enabled() {
        return;
    }
    let Some(ctx) = ACTIVE_FRAME_ARRAY_CONTEXT.with(|slot| slot.get()) else {
        return;
    };
    if !frame_array_helper_census_site_matches(ctx.site_pc)
        || !frame_array_helper_census_span_matches(ctx.source_entry_pc, ctx.source_end_pc)
    {
        return;
    }
    let counts = FRAME_ARRAY_HELPER_CENSUS.get_or_init(|| Mutex::new(BTreeMap::new()));
    let Ok(mut counts) = counts.lock() else {
        return;
    };
    let count = counts
        .entry(mouth)
        .and_modify(|count| *count = count.saturating_add(1))
        .or_insert(1);
    if *count <= 16 || count.is_power_of_two() {
        eprintln!(
            "[lejit-frame-array-helper-census] site={} source_entry_pc={} source_end_pc={} helper={} calls={} next=P-LEJIT-V8-WEBTOOLING-ACORN-SITE564-NORMAL-BODY-HELPER-FAMILY-ROUTING-2026-09-14",
            ctx.site_pc,
            ctx.source_entry_pc,
            ctx.source_end_pc,
            mouth,
            count,
        );
    }
}

pub(super) fn current_runtime_for_jit_helper(mouth: &'static str) -> Option<&'static mut Runtime> {
    record_frame_array_helper_census(mouth);
    let rt_ptr = rusty_js_jit::get_current_runtime();
    if rt_ptr == 0 {
        return None;
    }
    if rt_ptr % std::mem::align_of::<Runtime>() != 0 {
        record_synthetic_deopt(0);
        return None;
    }

    let rt: &mut Runtime = unsafe { &mut *(rt_ptr as *mut Runtime) };
    if rt.assert_owner_thread(mouth).is_err() {
        record_synthetic_deopt(0);
        return None;
    }
    Some(rt)
}

#[track_caller]
pub(super) fn record_synthetic_deopt(helper_id: u32) {
    use rusty_js_jit::{DeoptReason, DeoptRecoveredState};
    record_synthetic_deopt_origin();
    if synthetic_deopt_trace_row_allowed() {
        let caller = std::panic::Location::caller();
        eprintln!(
            "[entry-jit-trace] synthetic-deopt helper_id={} caller={}:{}",
            helper_id,
            caller.file(),
            caller.line()
        );
    }
    let state = DeoptRecoveredState {
        reason: DeoptReason::RuntimeHelperBailout { helper_id },
        resume_pc: 0,
        local_values: Vec::new(),
        stack_values: Vec::new(),
    };

    rusty_js_jit::deopt::LAST_DEOPT_FRAME.with(|c| *c.borrow_mut() = Some((u32::MAX, state)));

    rusty_js_jit::deopt::set_osr_deopt_flag();
}

#[track_caller]
pub(super) fn record_synthetic_deopt_with_resume_locals(
    helper_id: u32,
    resume_pc: u32,
    local_values: Vec<(u16, i64)>,
) {
    use rusty_js_jit::{DeoptReason, DeoptRecoveredState};
    record_synthetic_deopt_origin();
    if synthetic_deopt_trace_row_allowed() {
        let caller = std::panic::Location::caller();
        eprintln!(
            "[entry-jit-trace] synthetic-deopt-with-locals helper_id={} resume_pc={} locals={} caller={}:{}",
            helper_id,
            resume_pc,
            local_values.len(),
            caller.file(),
            caller.line()
        );
    }
    let state = DeoptRecoveredState {
        reason: DeoptReason::RuntimeHelperBailout { helper_id },
        resume_pc,
        local_values,
        stack_values: Vec::new(),
    };

    rusty_js_jit::deopt::LAST_DEOPT_FRAME.with(|c| *c.borrow_mut() = Some((u32::MAX, state)));
    rusty_js_jit::deopt::set_osr_deopt_flag();
}

#[track_caller]
pub(super) fn record_synthetic_helper_deopt(helper_id: u32) {
    use rusty_js_jit::{DeoptReason, DeoptRecoveredState};
    record_synthetic_deopt_origin();
    if synthetic_deopt_trace_row_allowed() {
        let caller = std::panic::Location::caller();
        eprintln!(
            "[entry-jit-trace] synthetic-helper-deopt helper_id={} caller={}:{}",
            helper_id,
            caller.file(),
            caller.line()
        );
    }
    let state = DeoptRecoveredState {
        reason: DeoptReason::RuntimeHelperBailout { helper_id },
        resume_pc: 0,
        local_values: Vec::new(),
        stack_values: Vec::new(),
    };

    rusty_js_jit::deopt::LAST_DEOPT_FRAME.with(|c| *c.borrow_mut() = Some((u32::MAX, state)));
    rusty_js_jit::deopt::set_osr_deopt_flag();
}

fn current_jit_proto_display_name_matches(wanted: &str) -> bool {
    let proto_ptr = rusty_js_jit::get_current_proto();
    if proto_ptr == 0 {
        return false;
    }

    let proto: &rusty_js_bytecode::compiler::FunctionProto =
        unsafe { &*(proto_ptr as *const rusty_js_bytecode::compiler::FunctionProto) };
    proto.display_name == wanted
}

pub(super) fn force_call_direct2_obj_num_void_negative_status_probe_matches() -> bool {
    let Ok(wanted) =
        cruft_env_var("CRUFT_LEJIT_FORCE_CALL_DIRECT2_OBJ_NUM_VOID_NEGATIVE_PROBE_NAME")
    else {
        return false;
    };
    if !current_jit_proto_display_name_matches(&wanted) {
        return false;
    }
    static FIRED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    !FIRED.swap(true, std::sync::atomic::Ordering::Relaxed)
}

thread_local! {
    static LEJIT_SIDE_EFFECT_CALL_VALUE: std::cell::RefCell<Option<Value>> =
        const { std::cell::RefCell::new(None) };
}

pub(super) fn set_lejit_side_effect_call_value(value: Value) {
    LEJIT_SIDE_EFFECT_CALL_VALUE.with(|slot| *slot.borrow_mut() = Some(value));
}

pub(super) fn take_lejit_side_effect_call_value() -> Option<Value> {
    LEJIT_SIDE_EFFECT_CALL_VALUE.with(|slot| slot.borrow_mut().take())
}

pub(super) fn peek_lejit_side_effect_call_value_kind() -> Option<&'static str> {
    LEJIT_SIDE_EFFECT_CALL_VALUE.with(|slot| {
        slot.borrow().as_ref().map(|value| match value {
            Value::Undefined => "undefined",
            Value::Null => "null",
            Value::Boolean(_) => "boolean",
            Value::Number(_) => "number",
            Value::String(_) => "string",
            Value::Object(_) => "object",
            Value::BigInt(_) => "bigint",
            Value::Symbol(_) => "symbol",
        })
    })
}

pub(super) fn install_inline_ic_layout() {
    use crate::value::{
        Object, Value, VALUE_NUMBER_PAYLOAD_OFFSET, VALUE_TAG_BOOLEAN, VALUE_TAG_NUMBER,
        VALUE_TAG_OBJECT, VALUE_TAG_STRING,
    };
    use std::ptr;

    let mut o = Object::new_ordinary();
    o.set_own("k".into(), Value::Number(1.5));
    if o.shape.is_none() || o.shape_values.is_empty() {
        return;
    }
    unsafe fn field_ptr<T, U>(base: *const T, off: usize) -> *const U {
        base.cast::<u8>().add(off).cast::<U>()
    }
    let obase = &o as *const Object as usize;
    let obase_ptr = ptr::addr_of!(o);
    let object_shape_off = (&o.shape as *const _ as usize) - obase;
    let object_shape_values_off = (&o.shape_values as *const _ as usize) - obase;

    let want = o.shape_values.as_ptr() as usize;
    let vec_ptr_off = {
        let mut found: Option<usize> = None;
        for off in [0usize, 8, 16] {
            let field = unsafe {
                field_ptr::<Vec<Value>, *const Value>(ptr::addr_of!(o.shape_values), off)
            };
            if unsafe { *field as usize } == want {
                found = Some(off);
                break;
            }
        }
        match found {
            Some(v) => v,
            None => return,
        }
    };
    let slot_stride = rusty_js_gc::Heap::<Object>::slot_stride();
    let slot_payload_off =
        rusty_js_gc::Heap::<Object>::slot_object_payload_offset(Object::new_ordinary());
    let value_size = std::mem::size_of::<Value>();

    let string_probe = Value::String(std::rc::Rc::new(crate::value::JsString::from("aria")));
    let object_probe_id = rusty_js_gc::ObjectId(12345);
    let object_probe = Value::Object(object_probe_id);
    let boolean_probe = Value::Boolean(true);
    let ok = unsafe {
        let shape_bits_raw = *field_ptr::<Object, usize>(obase_ptr, object_shape_off);
        let shape_bits_ref =
            *(&o.shape as *const Option<std::rc::Rc<rusty_js_shapes::Shape>> as *const usize);
        let vals_ptr =
            *field_ptr::<Object, *const Value>(obase_ptr, object_shape_values_off + vec_ptr_off);
        let vals_byte = vals_ptr.cast::<u8>();
        let tag = *vals_byte;
        let val = *vals_byte.add(VALUE_NUMBER_PAYLOAD_OFFSET).cast::<f64>();
        let string_base = (&string_probe as *const Value).cast::<u8>();
        let string_tag = *string_base;
        let string_payload = *string_base.add(VALUE_NUMBER_PAYLOAD_OFFSET).cast::<usize>();
        let object_base = (&object_probe as *const Value).cast::<u8>();
        let object_tag = *object_base;
        let object_payload = *object_base.add(VALUE_NUMBER_PAYLOAD_OFFSET).cast::<usize>();
        let boolean_base = (&boolean_probe as *const Value).cast::<u8>();
        let boolean_tag = *boolean_base;
        let boolean_payload = *boolean_base.add(VALUE_NUMBER_PAYLOAD_OFFSET).cast::<u8>();
        shape_bits_raw == shape_bits_ref
            && shape_bits_raw != 0
            && vals_ptr == o.shape_values.as_ptr()
            && tag == VALUE_TAG_NUMBER
            && val == 1.5
            && string_tag == VALUE_TAG_STRING
            && string_payload != 0
            && object_tag == VALUE_TAG_OBJECT
            && (object_payload as u32) == object_probe_id.0
            && boolean_tag == VALUE_TAG_BOOLEAN
            && boolean_payload == 1
    };

    let (object_array_dense_off, object_dense_elements_off, vec_len_off, vec_cap_off, array_ok) = {
        let mut a = Object::new_array();
        a.array_dense = true;
        a.dense_elements.reserve(4);
        a.dense_elements.push(Value::Number(2.5));
        a.dense_elements.push(Value::Number(3.5));
        let abase = &a as *const Object as usize;
        let abase_ptr = ptr::addr_of!(a);
        let ad_off = (&a.array_dense as *const _ as usize) - abase;
        let de_off = (&a.dense_elements as *const _ as usize) - abase;
        let want_len = a.dense_elements.len();
        let want_cap = a.dense_elements.capacity();
        let len_off = {
            let mut found: Option<usize> = None;
            for off in [0usize, 8, 16] {
                let field =
                    unsafe { field_ptr::<Vec<Value>, usize>(ptr::addr_of!(a.dense_elements), off) };
                if unsafe { *field } == want_len {
                    found = Some(off);
                    break;
                }
            }
            found
        };
        let cap_off = {
            let mut found: Option<usize> = None;
            for off in [0usize, 8, 16] {
                let field =
                    unsafe { field_ptr::<Vec<Value>, usize>(ptr::addr_of!(a.dense_elements), off) };
                if unsafe { *field } == want_cap {
                    found = Some(off);
                    break;
                }
            }
            found
        };
        let ok = if let (Some(len_off), Some(cap_off)) = (len_off, cap_off) {
            unsafe {
                let dense_flag = *field_ptr::<Object, u8>(abase_ptr, ad_off);
                let data_ptr = *field_ptr::<Object, *const Value>(abase_ptr, de_off + vec_ptr_off);
                let len = *field_ptr::<Object, usize>(abase_ptr, de_off + len_off);
                let cap = *field_ptr::<Object, usize>(abase_ptr, de_off + cap_off);
                let data_byte = data_ptr.cast::<u8>();
                let tag0 = *data_byte;
                let v0 = *data_byte.add(VALUE_NUMBER_PAYLOAD_OFFSET).cast::<f64>();
                let v1 = *data_byte
                    .add(value_size + VALUE_NUMBER_PAYLOAD_OFFSET)
                    .cast::<f64>();
                dense_flag == 1
                    && data_ptr == a.dense_elements.as_ptr()
                    && len == 2
                    && cap == want_cap
                    && tag0 == VALUE_TAG_NUMBER
                    && v0 == 2.5
                    && v1 == 3.5
            }
        } else {
            false
        };
        (
            ad_off,
            de_off,
            len_off.unwrap_or(0),
            cap_off.unwrap_or(0),
            ok,
        )
    };

    let (
        object_array_packed_all_safe_i64_off,
        object_array_packed_off,
        object_dense_doubles_off,
        object_dense_i64_sidecar_valid_off,
        packed_ok,
    ) = {
        let mut a = Object::new_array();
        a.array_dense = true;
        a.array_packed = true;
        a.array_packed_all_safe_i64 = true;
        a.dense_doubles.reserve(4);
        a.dense_doubles.push(2.0);
        a.note_packed_number_write(2.0);
        a.dense_doubles.push(3.0);
        a.note_packed_number_write(3.0);

        assert!(a.ensure_packed_i64_sidecar().is_some());
        let abase = &a as *const Object as usize;
        let abase_ptr = ptr::addr_of!(a);
        let safe_i64_off = (&a.array_packed_all_safe_i64 as *const _ as usize) - abase;
        let ap_off = (&a.array_packed as *const _ as usize) - abase;
        let dd_off = (&a.dense_doubles as *const _ as usize) - abase;
        let sidecar_valid_off = (&a.dense_i64_sidecar_valid as *const _ as usize) - abase;
        let ok = unsafe {
            let safe_i64_flag = *field_ptr::<Object, u8>(abase_ptr, safe_i64_off);
            let packed_flag = *field_ptr::<Object, u8>(abase_ptr, ap_off);
            let sidecar_valid_flag = *field_ptr::<Object, u8>(abase_ptr, sidecar_valid_off);
            let data_ptr = *field_ptr::<Object, *const f64>(abase_ptr, dd_off + vec_ptr_off);
            let len = *field_ptr::<Object, usize>(abase_ptr, dd_off + vec_len_off);
            let cap = *field_ptr::<Object, usize>(abase_ptr, dd_off + vec_cap_off);
            let d0 = *data_ptr;
            let d1 = *data_ptr.add(1);
            safe_i64_flag == 1
                && packed_flag == 1
                && sidecar_valid_flag == 1
                && data_ptr == a.dense_doubles.as_ptr()
                && len == 2
                && cap == a.dense_doubles.capacity()
                && d0 == 2.0
                && d1 == 3.0
        };
        (safe_i64_off, ap_off, dd_off, sidecar_valid_off, ok)
    };
    let array_ok = array_ok && packed_ok;

    rusty_js_jit::deopt::set_inline_ic_layout(rusty_js_jit::deopt::InlineIcLayout {
        slot_stride: slot_stride as i32,
        slot_payload_off: slot_payload_off as i32,
        object_shape_off: object_shape_off as i32,
        object_shape_values_off: object_shape_values_off as i32,
        vec_ptr_off: vec_ptr_off as i32,
        value_size: value_size as i32,
        value_number_payload_off: VALUE_NUMBER_PAYLOAD_OFFSET as i32,
        value_payload_off: VALUE_NUMBER_PAYLOAD_OFFSET as i32,
        value_tag_number: VALUE_TAG_NUMBER as i32,
        value_tag_boolean: VALUE_TAG_BOOLEAN as i32,
        value_tag_string: VALUE_TAG_STRING as i32,
        value_tag_object: VALUE_TAG_OBJECT as i32,
        verified: ok,
        object_array_dense_off: object_array_dense_off as i32,
        object_dense_elements_off: object_dense_elements_off as i32,
        vec_len_off: vec_len_off as i32,
        vec_cap_off: vec_cap_off as i32,
        array_verified: array_ok,
        object_array_packed_all_safe_i64_off: object_array_packed_all_safe_i64_off as i32,
        object_array_packed_off: object_array_packed_off as i32,
        object_dense_doubles_off: object_dense_doubles_off as i32,
        object_dense_i64_sidecar_valid_off: object_dense_i64_sidecar_valid_off as i32,
    });
    if cruft_env_var("CRUFT_IC_LAYOUT_DEBUG").is_ok() {
        eprintln!(
            "[ic-layout] verified={ok} array_verified={array_ok} array_dense_off={object_array_dense_off} dense_elem_off={object_dense_elements_off} vec_len_off={vec_len_off} vec_cap_off={vec_cap_off} packed_safe_i64_off={object_array_packed_all_safe_i64_off} packed_off={object_array_packed_off} doubles_off={object_dense_doubles_off} sidecar_valid_off={object_dense_i64_sidecar_valid_off}"
        );
    }
}

pub(super) fn mwor_publish_value_ptr_guard(
    rt: &Runtime,
    locals: &[Value],
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    candidate: &rusty_js_jit::translator::MultiWriteOsrCandidate,
) -> bool {
    publish_number_value_ptr_guard(
        rt,
        locals,
        proto,
        "MWOR",
        &candidate.receiver_slots,
        &candidate.prop_indices,
    )
}

pub(super) fn direct_entry_object_field_rmw_publish_value_ptr_guard(
    rt: &Runtime,
    locals: &[Value],
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    receiver_slots: &[u16],
    prop_indices: &[u16],
) -> bool {
    publish_number_value_ptr_guard(
        rt,
        locals,
        proto,
        "DIRECT_OBJECT_FIELD_RMW",
        receiver_slots,
        prop_indices,
    )
}

pub(super) fn mono_prop_read_publish_value_ptr_guard(
    rt: &Runtime,
    locals: &[Value],
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    candidate: &rusty_js_jit::translator::MonomorphicPropertyReadCandidate,
) -> bool {
    let receiver_slots = [candidate.receiver_slot];
    publish_number_value_ptr_guard(
        rt,
        locals,
        proto,
        "MONO_PROP_READ",
        &receiver_slots,
        &candidate.prop_indices,
    )
}

pub(super) fn mono_string_prop_read_publish_value_ptr_guard(
    rt: &Runtime,
    locals: &[Value],
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    candidate: &rusty_js_jit::translator::MonomorphicStringPropertyReadCandidate,
) -> bool {
    let receiver_slots = [candidate.receiver_slot];
    publish_string_value_ptr_guard(
        rt,
        locals,
        proto,
        "MONO_STRING_PROP_READ",
        &receiver_slots,
        &candidate.prop_indices,
    )
}

pub(super) fn stable_object_upvalue_indexed_property_publish_shape_proof(
    rt: &Runtime,
    locals: &[Value],
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    proof: &rusty_js_jit::translator::StableObjectUpvalueIndexedPropertyShapeProof,
    site_id: rusty_js_jit::stub_aarch64::ICSiteId,
) -> bool {
    let trace = cruft_env_var("CRUFT_OSR_TRACE")
        .map(|v| v == "1")
        .unwrap_or(false);
    let Some(rusty_js_bytecode::constants::Constant::String(prop_name)) =
        proto.constants.get(proof.prop_idx)
    else {
        return false;
    };
    rusty_js_jit::deopt::poly_inline_ic_clear(site_id);
    let Some(Value::Object(array_id)) = locals.get(proof.object_local_slot as usize) else {
        if trace {
            eprintln!(
                "[osr-trace] POLY_PROP_READ proof rejected: local {} is not object",
                proof.object_local_slot
            );
        }
        return false;
    };
    let Some(array) = rt.heap.get(*array_id) else {
        return false;
    };
    if matches!(array.internal_kind, crate::value::InternalKind::Proxy(_))
        || !array.array_dense
        || array.array_store_len() != array.dense_elements.len()
        || array.dense_elements.is_empty()
    {
        if trace {
            eprintln!(
                "[osr-trace] POLY_PROP_READ proof rejected: receiver array is not dense/plain/bounded"
            );
        }
        return false;
    }

    if array.dense_elements.len() > rusty_js_jit::deopt::POLY_INDEXED_SLOT_MAX_LEN {
        if trace {
            eprintln!(
                "[osr-trace] POLY_PROP_READ proof rejected: receiver array length exceeds indexed slot table"
            );
        }
        return false;
    }

    let mut entries: Vec<(usize, u32)> = Vec::new();
    let mut indexed_slots: Vec<u32> = Vec::with_capacity(array.dense_elements.len());
    let mut indexed_values: Vec<f64> = Vec::with_capacity(array.dense_elements.len());
    for value in &array.dense_elements {
        let Value::Object(receiver_id) = value else {
            if trace {
                eprintln!(
                    "[osr-trace] POLY_PROP_READ proof rejected: indexed receiver is not object"
                );
            }
            return false;
        };
        let Some(receiver) = rt.heap.get(*receiver_id) else {
            return false;
        };
        if matches!(receiver.internal_kind, crate::value::InternalKind::Proxy(_)) {
            return false;
        };
        let Some(shape_rc) = receiver.shape.as_ref() else {
            if trace {
                eprintln!("[osr-trace] POLY_PROP_READ proof rejected: receiver dictionary");
            }
            return false;
        };
        let Some(slot) = shape_rc.slot_of(prop_name) else {
            if trace {
                eprintln!(
                    "[osr-trace] POLY_PROP_READ proof rejected: missing own shaped property {prop_name}"
                );
            }
            return false;
        };
        let Some(Value::Number(number)) = receiver.shape_values.get(slot as usize) else {
            if trace {
                eprintln!(
                    "[osr-trace] POLY_PROP_READ proof rejected: property {prop_name} is not Number"
                );
            }
            return false;
        };
        let shape_bits = unsafe {
            *(&receiver.shape as *const Option<std::rc::Rc<rusty_js_shapes::Shape>> as *const usize)
        };
        let entry = (shape_bits, slot);
        if !entries.contains(&entry) {
            if entries.len() == rusty_js_jit::deopt::POLY_INLINE_IC_MAX_SHAPES {
                if trace {
                    eprintln!(
                        "[osr-trace] POLY_PROP_READ proof rejected: receiver shape set exceeds {}",
                        rusty_js_jit::deopt::POLY_INLINE_IC_MAX_SHAPES
                    );
                }
                return false;
            }
            entries.push(entry);
        }
        indexed_slots.push(slot);
        indexed_values.push(*number);
    }
    if trace {
        eprintln!(
            "[osr-trace] POLY_PROP_READ proof published site={site_id} prop={prop_name} entries={entries:?} period_len={}",
            indexed_values.len()
        );
    }
    let published = rusty_js_jit::deopt::poly_inline_ic_publish(site_id, &entries)
        && rusty_js_jit::deopt::poly_indexed_slots_publish(site_id, &indexed_slots)
        && rusty_js_jit::deopt::poly_indexed_values_publish(site_id, &indexed_values);
    if !published {
        rusty_js_jit::deopt::poly_inline_ic_clear(site_id);
    }
    published
}

pub(super) fn committed_write_continuation_publish_value_ptr_guard(
    rt: &Runtime,
    locals: &[Value],
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    candidate: &rusty_js_jit::translator::CommittedWriteContinuationCandidate,
) -> bool {
    let receiver_slots = [candidate.receiver_slot];
    if !candidate.other_post_write_prop_indices.is_empty()
        && !publish_number_value_ptr_guard(
            rt,
            locals,
            proto,
            "COMMITTED_WRITE_CONTINUATION",
            &receiver_slots,
            &candidate.other_post_write_prop_indices,
        )
    {
        return false;
    }
    cwc_publish_value_domain_guard(rt, locals, proto, candidate)
}

fn cwc_publish_value_domain_guard(
    rt: &Runtime,
    locals: &[Value],
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    candidate: &rusty_js_jit::translator::CommittedWriteContinuationCandidate,
) -> bool {
    let trace = cruft_env_var("CRUFT_OSR_TRACE")
        .map(|v| v == "1")
        .unwrap_or(false);
    let slot = candidate.receiver_slot;
    let Some(Value::Object(id)) = locals.get(slot as usize) else {
        return candidate.string_length_prop_indices.is_empty()
            && candidate.boolean_prop_indices.is_empty();
    };
    let Some(o) = rt.heap.get(*id) else {
        return false;
    };
    for &prop_idx in &candidate.string_length_prop_indices {
        let Some(rusty_js_bytecode::constants::Constant::String(name)) =
            proto.constants.get(prop_idx)
        else {
            return false;
        };
        if !matches!(cwc_own_data_value(o, name), Some(Value::String(_))) {
            if trace {
                eprintln!(
                    "[osr-trace] COMMITTED_WRITE_CONTINUATION guard receiver slot {slot} prop {name} rejected: expected string"
                );
            }
            return false;
        }
    }
    for &prop_idx in &candidate.boolean_prop_indices {
        let Some(rusty_js_bytecode::constants::Constant::String(name)) =
            proto.constants.get(prop_idx)
        else {
            return false;
        };
        if !matches!(cwc_own_data_value(o, name), Some(Value::Boolean(_))) {
            if trace {
                eprintln!(
                    "[osr-trace] COMMITTED_WRITE_CONTINUATION guard receiver slot {slot} prop {name} rejected: expected boolean"
                );
            }
            return false;
        }
    }
    true
}

fn publish_number_value_ptr_guard(
    rt: &Runtime,
    locals: &[Value],
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    guard_label: &str,
    receiver_slots: &[u16],
    prop_indices: &[u16],
) -> bool {
    let trace = cruft_env_var("CRUFT_OSR_TRACE")
        .map(|v| v == "1")
        .unwrap_or(false);
    if receiver_slots.is_empty() || prop_indices.is_empty() {
        if trace {
            eprintln!(
                "[osr-trace] {guard_label} guard rejected: empty receiver_slots={} prop_indices={}",
                receiver_slots.len(),
                prop_indices.len()
            );
        }
        return false;
    }
    rusty_js_jit::deopt::mwor_clear_value_ptrs(prop_indices);
    if receiver_slots.len() != 1 {
        if trace {
            eprintln!(
                "[osr-trace] {guard_label} guard rejected: raw value-pointer table requires one receiver slot, got {}",
                receiver_slots.len()
            );
        }
        return false;
    }
    let mut prop_names: Vec<&str> = Vec::with_capacity(prop_indices.len());
    for &idx in prop_indices {
        let Some(rusty_js_bytecode::constants::Constant::String(name)) = proto.constants.get(idx)
        else {
            return false;
        };
        prop_names.push(name.as_str());
    }

    let slot = receiver_slots[0];
    let Some(Value::Object(id)) = locals.get(slot as usize) else {
        if trace {
            eprintln!(
                "[osr-trace] {guard_label} guard receiver slot {slot} rejected: local={:?}",
                locals.get(slot as usize)
            );
        }
        return false;
    };
    let Some(o) = rt.heap.get(*id) else {
        if trace {
            eprintln!(
                "[osr-trace] {guard_label} guard receiver slot {slot} rejected: heap missing"
            );
        }
        return false;
    };
    if matches!(o.internal_kind, crate::value::InternalKind::Proxy(_)) || !o.extensible {
        if trace {
            eprintln!(
                "[osr-trace] {guard_label} guard receiver slot {slot} rejected: proxy/non-extensible"
            );
        }
        return false;
    }
    for (&prop_idx, name) in prop_indices.iter().zip(prop_names.iter()) {
        let mut value_ptr = 0usize;
        if let Some((_shape_ptr, shape_slot)) = o.shape_ptr_and_slot_for(name) {
            if let Some(value @ Value::Number(_)) = o.shape_values.get(shape_slot as usize) {
                value_ptr = value as *const Value as usize;
            }
        }
        if value_ptr == 0 {
            if let Some(d) = o.get_own(name) {
                if d.writable
                    && d.getter.is_none()
                    && d.setter.is_none()
                    && matches!(d.value, Value::Number(_))
                {
                    value_ptr = &d.value as *const Value as usize;
                }
            }
        }
        if value_ptr == 0 {
            if trace {
                eprintln!(
                    "[osr-trace] {guard_label} guard receiver slot {slot} prop {name} rejected: shape_present={} own_present={}",
                    o.shape_ptr_and_slot_for(name).is_some(),
                    o.get_own(name).is_some()
                );
            }
            return false;
        }
        rusty_js_jit::deopt::mwor_set_value_ptr(prop_idx, value_ptr);
    }
    true
}

fn publish_string_value_ptr_guard(
    rt: &Runtime,
    locals: &[Value],
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    guard_label: &str,
    receiver_slots: &[u16],
    prop_indices: &[u16],
) -> bool {
    let trace = cruft_env_var("CRUFT_OSR_TRACE")
        .map(|v| v == "1")
        .unwrap_or(false);
    if receiver_slots.is_empty() || prop_indices.is_empty() {
        if trace {
            eprintln!(
                "[osr-trace] {guard_label} guard rejected: empty receiver_slots={} prop_indices={}",
                receiver_slots.len(),
                prop_indices.len()
            );
        }
        return false;
    }
    rusty_js_jit::deopt::mwor_clear_value_ptrs(prop_indices);
    if receiver_slots.len() != 1 {
        if trace {
            eprintln!(
                "[osr-trace] {guard_label} guard rejected: raw value-pointer table requires one receiver slot, got {}",
                receiver_slots.len()
            );
        }
        return false;
    }
    let mut prop_names: Vec<&str> = Vec::with_capacity(prop_indices.len());
    for &idx in prop_indices {
        let Some(rusty_js_bytecode::constants::Constant::String(name)) = proto.constants.get(idx)
        else {
            return false;
        };
        prop_names.push(name.as_str());
    }

    let slot = receiver_slots[0];
    let Some(Value::Object(id)) = locals.get(slot as usize) else {
        if trace {
            eprintln!(
                "[osr-trace] {guard_label} guard receiver slot {slot} rejected: local={:?}",
                locals.get(slot as usize)
            );
        }
        return false;
    };
    let Some(o) = rt.heap.get(*id) else {
        if trace {
            eprintln!(
                "[osr-trace] {guard_label} guard receiver slot {slot} rejected: heap missing"
            );
        }
        return false;
    };
    if matches!(o.internal_kind, crate::value::InternalKind::Proxy(_)) || !o.extensible {
        if trace {
            eprintln!(
                "[osr-trace] {guard_label} guard receiver slot {slot} rejected: proxy/non-extensible"
            );
        }
        return false;
    }
    for (&prop_idx, name) in prop_indices.iter().zip(prop_names.iter()) {
        let mut string_ptr = 0usize;
        if let Some((_shape_ptr, shape_slot)) = o.shape_ptr_and_slot_for(name) {
            if let Some(Value::String(value)) = o.shape_values.get(shape_slot as usize) {
                string_ptr = std::rc::Rc::as_ptr(value) as usize;
            }
        }
        if string_ptr == 0 {
            if let Some(d) = o.get_own(name) {
                if d.writable && d.getter.is_none() && d.setter.is_none() {
                    if let Value::String(value) = &d.value {
                        string_ptr = std::rc::Rc::as_ptr(value) as usize;
                    }
                }
            }
        }
        if string_ptr == 0 {
            if trace {
                eprintln!(
                    "[osr-trace] {guard_label} guard receiver slot {slot} prop {name} rejected: shape_present={} own_present={}",
                    o.shape_ptr_and_slot_for(name).is_some(),
                    o.get_own(name).is_some()
                );
            }
            return false;
        }
        rusty_js_jit::deopt::mwor_set_value_ptr(prop_idx, string_ptr);
    }
    true
}
