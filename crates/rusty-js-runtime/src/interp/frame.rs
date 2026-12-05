use super::{OsrCompiled, Runtime, RuntimeError, SetPropShapeCacheEntry, UndefinedOrigin};
use crate::value::{new_upvalue_cell, CapturedBinding, ObjectRef, UpvalueCell, Value};
use rusty_js_bytecode::{
    op::{decode_i32, op_from_byte, Op},
    CallMethodSite, CompiledModule,
};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;

#[derive(Debug, Clone)]
pub(super) struct TryFrame {
    pub catch_offset: usize,
    pub sp_at_entry: usize,
}

#[derive(Clone)]
pub(crate) struct CallSite {
    pub function: ObjectRef,
    pub proto: std::rc::Rc<rusty_js_bytecode::compiler::FunctionProto>,
    pub arguments_object: Option<ObjectRef>,

    pub legacy_arguments_values: Option<Vec<Value>>,
    pub pc: usize,
    pub accessor_stack_label: Option<String>,

    pub tail_predecessors: Vec<CallSite>,
}

#[derive(Clone, Debug)]
pub struct PreparedCallSite {
    pub file_name: String,
    pub line_number: u32,
    pub column_number: u32,
    pub function_name: Option<String>,
    pub is_toplevel: bool,
    pub is_constructor: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct MonomorphicCallMethodSite {
    pub receiver_shape: usize,
    pub method_id: rusty_js_gc::ObjectId,
    pub callee_proto: usize,
    pub argc: u8,
    pub hits: u16,
    pub polymorphic: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct DynamicMethodGetPropCacheEntry {

    pub receiver_id: rusty_js_gc::ObjectId,
    pub receiver_shape: usize,
    pub receiver_proto: Option<rusty_js_gc::ObjectId>,
    pub receiver_epoch: u64,
    pub method_home: rusty_js_gc::ObjectId,
    pub method_home_epoch: u64,
    pub method_id: rusty_js_gc::ObjectId,
    pub callee_proto: usize,
    pub argc: u8,
    pub hits: u16,
    pub polymorphic: bool,
}

#[derive(Clone, Debug)]
pub(super) struct OrdinaryGetPropShapeCacheEntry {
    pub receiver_shape: Rc<rusty_js_shapes::Shape>,
    pub slot: u32,
    pub polymorphic: bool,
}

pub(in crate::interp) trait RootSource {
    fn collect_roots(&self, roots: &mut Vec<rusty_js_gc::ObjectId>);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum JitArrayPushObjPoststateStatus {
    Committed,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct JitArrayPushObjPoststate {
    pub(super) invocation: u64,
    pub(super) sequence: u64,
    pub(super) receiver: Value,
    pub(super) pushed_value: Value,
    pub(super) committed_length: usize,
    pub(super) status: JitArrayPushObjPoststateStatus,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct JitArrayPushObjPoststateInvocation {
    id: u64,
    next_sequence: u64,
}

thread_local! {
    pub(super) static ROOT_SCOPES: RefCell<Vec<*const (dyn RootSource + 'static)>> = RefCell::new(Vec::new());
    pub(super) static ACTIVE_FRAME_ALIASES: RefCell<Vec<*mut Frame<'static>>> = RefCell::new(Vec::new());

    pub(super) static TEMP_VALUE_ROOTS: RefCell<Vec<Value>> = RefCell::new(Vec::new());
    pub(super) static JIT_STATIC_INIT_ROOTS: RefCell<Vec<(rusty_js_gc::ObjectId, u16)>> =
        RefCell::new(Vec::new());

    pub(super) static JIT_ARRAY_PUSH_OBJ_POSTSTATE_QUEUE:
        RefCell<VecDeque<JitArrayPushObjPoststate>> = RefCell::new(VecDeque::new());
    static JIT_ARRAY_PUSH_OBJ_POSTSTATE_INVOCATIONS:
        RefCell<Vec<JitArrayPushObjPoststateInvocation>> = RefCell::new(Vec::new());
    static JIT_ARRAY_PUSH_OBJ_POSTSTATE_NEXT_INVOCATION: Cell<u64> = const { Cell::new(0) };
}

pub(super) fn begin_jit_array_push_obj_poststate_invocation() -> u64 {
    let id = JIT_ARRAY_PUSH_OBJ_POSTSTATE_NEXT_INVOCATION.with(|next| {
        let id = next.get();
        next.set(
            id.checked_add(1)
                .expect("array push object poststate invocation overflow"),
        );
        id
    });
    JIT_ARRAY_PUSH_OBJ_POSTSTATE_INVOCATIONS.with(|invocations| {
        invocations
            .borrow_mut()
            .push(JitArrayPushObjPoststateInvocation {
                id,
                next_sequence: 0,
            });
    });
    id
}

pub(super) fn publish_jit_array_push_obj_poststate(
    receiver: rusty_js_gc::ObjectId,
    pushed_value: rusty_js_gc::ObjectId,
    committed_length: usize,
) -> Option<(u64, u64)> {
    let active = JIT_ARRAY_PUSH_OBJ_POSTSTATE_INVOCATIONS.with(|invocations| {
        let mut invocations = invocations.borrow_mut();
        let invocation = invocations.last_mut()?;
        let sequence = invocation.next_sequence;
        invocation.next_sequence = sequence
            .checked_add(1)
            .expect("array push object poststate sequence overflow");
        Some((invocation.id, sequence))
    });
    let (invocation, sequence) = active?;
    JIT_ARRAY_PUSH_OBJ_POSTSTATE_QUEUE.with(|queue| {
        queue.borrow_mut().push_back(JitArrayPushObjPoststate {
            invocation,
            sequence,
            receiver: Value::Object(receiver),
            pushed_value: Value::Object(pushed_value),
            committed_length,
            status: JitArrayPushObjPoststateStatus::Committed,
        });
    });
    Some((invocation, sequence))
}

pub(super) fn take_jit_array_push_obj_poststate(
    invocation: u64,
) -> Option<JitArrayPushObjPoststate> {
    JIT_ARRAY_PUSH_OBJ_POSTSTATE_QUEUE.with(|queue| {
        let mut queue = queue.borrow_mut();
        if queue
            .front()
            .is_some_and(|record| record.invocation == invocation)
        {
            queue.pop_front()
        } else {
            None
        }
    })
}

pub(super) fn finish_jit_array_push_obj_poststate_invocation(invocation: u64) -> bool {
    let top_matches = JIT_ARRAY_PUSH_OBJ_POSTSTATE_INVOCATIONS.with(|invocations| {
        invocations
            .borrow()
            .last()
            .is_some_and(|active| active.id == invocation)
    });
    if !top_matches {
        return false;
    }
    let has_unconsumed_record = JIT_ARRAY_PUSH_OBJ_POSTSTATE_QUEUE.with(|queue| {
        queue
            .borrow()
            .iter()
            .any(|record| record.invocation == invocation)
    });
    if has_unconsumed_record {
        return false;
    }
    JIT_ARRAY_PUSH_OBJ_POSTSTATE_INVOCATIONS.with(|invocations| {
        invocations.borrow_mut().pop();
    });
    true
}

pub(super) fn discard_jit_array_push_obj_poststate_invocation(invocation: u64) -> bool {
    let top_matches = JIT_ARRAY_PUSH_OBJ_POSTSTATE_INVOCATIONS.with(|invocations| {
        invocations
            .borrow()
            .last()
            .is_some_and(|active| active.id == invocation)
    });
    if !top_matches {
        return false;
    }
    JIT_ARRAY_PUSH_OBJ_POSTSTATE_QUEUE.with(|queue| {
        queue
            .borrow_mut()
            .retain(|record| record.invocation != invocation);
    });
    JIT_ARRAY_PUSH_OBJ_POSTSTATE_INVOCATIONS.with(|invocations| {
        invocations.borrow_mut().pop();
    });
    true
}

pub(super) struct RootScopeGuard;

impl RootScopeGuard {
    pub(super) fn push(source: &dyn RootSource) -> Self {
        let ptr = source as *const dyn RootSource;

        let erased: *const (dyn RootSource + 'static) = unsafe { std::mem::transmute(ptr) };
        ROOT_SCOPES.with(|scopes| scopes.borrow_mut().push(erased));
        Self
    }
}

impl Drop for RootScopeGuard {
    fn drop(&mut self) {
        ROOT_SCOPES.with(|scopes| {
            let popped = scopes.borrow_mut().pop();
            debug_assert!(popped.is_some(), "root scope underflow");
        });
    }
}

pub struct TemporaryValueRootGuard {
    pub(super) start: usize,
    pub(super) len: usize,
}

struct BorrowedValueRoots<'a> {
    values: &'a [Value],
}

impl RootSource for BorrowedValueRoots<'_> {
    fn collect_roots(&self, roots: &mut Vec<rusty_js_gc::ObjectId>) {
        for value in self.values {
            if let Value::Object(id) = value {
                roots.push(*id);
            }
        }
    }
}

pub struct BorrowedValueRootGuard<'a> {
    _scope: RootScopeGuard,

    _roots: Box<BorrowedValueRoots<'a>>,
}

impl Drop for TemporaryValueRootGuard {
    fn drop(&mut self) {
        TEMP_VALUE_ROOTS.with(|s| {
            let mut s = s.borrow_mut();
            let cur = s.len();
            if self.start + self.len == cur {

                s.truncate(self.start);
                while matches!(s.last(), Some(Value::Undefined)) {
                    s.pop();
                }
            } else {

                let end = (self.start + self.len).min(cur);
                for slot in s.iter_mut().take(end).skip(self.start) {
                    *slot = Value::Undefined;
                }
            }
        });
    }
}

pub(super) struct FrameSnapshotRootGuard {
    pub(super) _scope: RootScopeGuard,
    pub(super) _snapshot: Box<FrameSnapshot>,
}

impl Runtime {

    pub(crate) fn mark_newly_registered_root_ids(
        &mut self,
        roots: impl IntoIterator<Item = rusty_js_gc::ObjectId>,
    ) {
        if self.active_global_mark {
            for id in roots {
                self.heap.enqueue_mark_global(id);
            }
        } else if let Some(owner) = self.active_owner_mark {
            for id in roots {
                if self.heap.owner(id) == Some(owner) {
                    self.heap.enqueue_mark_owner(owner, id);
                }
            }
        }
    }

    pub fn push_temporary_value_roots(&mut self, values: &[Value]) -> TemporaryValueRootGuard {
        self.mark_newly_registered_root_ids(values.iter().filter_map(|value| match value {
            Value::Object(id) => Some(*id),
            _ => None,
        }));
        let start = TEMP_VALUE_ROOTS.with(|s| {
            let mut s = s.borrow_mut();
            let start = s.len();
            s.extend_from_slice(values);
            start
        });
        TemporaryValueRootGuard {
            start,
            len: values.len(),
        }
    }

    pub(super) fn push_borrowed_value_roots<'a>(
        &mut self,
        values: &'a [Value],
    ) -> BorrowedValueRootGuard<'a> {
        self.mark_newly_registered_root_ids(values.iter().filter_map(|value| match value {
            Value::Object(id) => Some(*id),
            _ => None,
        }));
        let roots = Box::new(BorrowedValueRoots { values });
        let scope = RootScopeGuard::push(roots.as_ref());
        BorrowedValueRootGuard {
            _scope: scope,
            _roots: roots,
        }
    }

    pub(crate) fn push_frame_temporary_roots(
        &mut self,
        frame: &Frame<'_>,
    ) -> TemporaryValueRootGuard {
        let mut roots = Vec::new();
        frame.collect_roots(&mut roots);
        let values: Vec<Value> = roots.into_iter().map(Value::Object).collect();
        self.push_temporary_value_roots(&values)
    }

    pub(super) fn push_frame_snapshot_roots(
        &mut self,
        snapshot: FrameSnapshot,
    ) -> FrameSnapshotRootGuard {
        let mut roots = Vec::new();
        snapshot.trace_object_refs(&mut roots);
        self.mark_newly_registered_root_ids(roots);
        let snapshot = Box::new(snapshot);
        let scope = RootScopeGuard::push(snapshot.as_ref());
        FrameSnapshotRootGuard {
            _scope: scope,
            _snapshot: snapshot,
        }
    }
}

pub(crate) struct FrameRootGuard(RootScopeGuard);

pub(crate) fn inject_throw_into_frame(
    frame: &mut Frame<'_>,
    thrown: Value,
) -> Result<(), RuntimeError> {
    let Some(t) = frame.try_stack.pop() else {
        return Err(RuntimeError::Thrown(thrown));
    };
    frame.operand_stack.truncate(t.sp_at_entry);
    frame.operand_stack.push(thrown);
    frame.pc = t.catch_offset;
    Ok(())
}

pub(super) fn inject_return_into_frame(frame: &mut Frame<'_>) -> bool {
    let Some(t) = frame.try_stack.pop() else {
        return false;
    };
    frame.operand_stack.truncate(t.sp_at_entry);
    frame.operand_stack.push(return_finally_sentinel());
    frame.pc = t.catch_offset;
    true
}

pub(super) fn inject_delegate_return_into_frame(frame: &mut Frame<'_>) -> bool {
    let Some(t) = frame.try_stack.pop() else {
        return false;
    };
    frame.operand_stack.truncate(t.sp_at_entry);
    frame.operand_stack.push(return_finally_sentinel());
    frame.pc =
        delegate_return_finalizer_target(frame.bytecode, t.catch_offset).unwrap_or(t.catch_offset);
    true
}

fn delegate_return_finalizer_target(bytecode: &[u8], catch_offset: usize) -> Option<usize> {
    const JUMP_WIDTH: usize = 5;
    if catch_offset < JUMP_WIDTH {
        return None;
    }
    let jump_pc = catch_offset - JUMP_WIDTH;
    if op_from_byte(bytecode.get(jump_pc).copied()?)? != Op::Jump {
        return None;
    }
    let disp = decode_i32(bytecode, jump_pc + 1);
    let target = catch_offset as isize + disp as isize;
    if target <= catch_offset as isize || target as usize > bytecode.len() {
        return None;
    }
    Some(target as usize)
}

fn return_finally_sentinel() -> Value {
    Value::String(Rc::new(crate::value::JsString::from(
        "__cruft_internal_return_finally_sentinel__",
    )))
}

pub(super) fn is_return_finally_sentinel(v: &Value) -> bool {
    matches!(v, Value::String(s) if s.as_ref() == "__cruft_internal_return_finally_sentinel__")
}

impl FrameRootGuard {
    pub(crate) fn push(frame: &Frame<'_>) -> Self {
        Self(RootScopeGuard::push(frame))
    }
}

pub(super) struct ActiveFrameAliasGuard;

impl ActiveFrameAliasGuard {
    pub(super) fn push(frame: &mut Frame<'_>) -> Self {
        let ptr = frame as *mut Frame<'_>;

        let erased: *mut Frame<'static> = unsafe { std::mem::transmute(ptr) };
        ACTIVE_FRAME_ALIASES.with(|frames| frames.borrow_mut().push(erased));
        Self
    }
}

impl Drop for ActiveFrameAliasGuard {
    fn drop(&mut self) {
        ACTIVE_FRAME_ALIASES.with(|frames| {
            let popped = frames.borrow_mut().pop();
            debug_assert!(popped.is_some(), "active frame alias stack underflow");
        });
    }
}
pub struct Frame<'a> {
    pub bytecode: &'a [u8],
    pub(super) bytecode_hash_cache: std::cell::Cell<Option<(usize, usize, u64, u64)>>,
    pub constants: &'a rusty_js_bytecode::ConstantsPool,

    pub source_map: &'a [(usize, rusty_js_ast::Span)],

    pub call_method_sites: &'a [CallMethodSite],

    pub line_starts: &'a [u32],

    pub source_url: &'a str,

    pub source_text: Option<&'a str>,

    pub construct_tags: &'a [(usize, &'static str)],

    pub locals_names: &'a [rusty_js_bytecode::LocalDescriptor],
    pub params: u16,

    pub catch_param_names: &'a [String],

    pub upvalue_names: &'a [rusty_js_bytecode::UpvalueDescriptor],
    pub locals: Vec<Value>,

    pub local_cells: Vec<Option<UpvalueCell>>,
    pub local_captured_bindings: Vec<Option<CapturedBinding>>,

    pub slot_origins: Vec<Option<UndefinedOrigin>>,
    pub operand_stack: Vec<Value>,
    pub pc: usize,
    pub try_stack: Vec<TryFrame>,

    pub with_env_stack: Vec<crate::value::ObjectRef>,

    pub captured_with_env_count: usize,

    pub this_value: Value,

    pub derived_initial_this: Option<Value>,

    pub this_cell: Option<UpvalueCell>,

    pub upvalues: Vec<UpvalueCell>,
    pub captured_bindings: Vec<CapturedBinding>,

    pub executing_function: Option<ObjectRef>,

    pub last_property_lookup: Option<String>,

    pub last_local_hint: Option<u32>,

    pub pending_method_name: Option<String>,

    pub pending_method_receiver_expr: Option<String>,

    pub pending_method_getprop_pc: Option<usize>,

    pub private_home: Option<ObjectRef>,

    pub private_outer_homes: Vec<ObjectRef>,

    pub import_meta: Option<crate::value::ObjectRef>,
    pub is_arrow: bool,
    pub param_count: usize,
    pub param_prologue_end: usize,

    pub strict: bool,

    pub new_target: Option<Value>,

    pub new_target_allowed: bool,

    pub back_edge_dense: Option<Vec<u16>>,

    pub osr_direct_call_leaf_specs_cache: HashMap<usize, Vec<rusty_js_jit::DirectCallLeafSpec>>,

    pub ic_dispatch_cache:
        std::collections::HashMap<usize, Option<&'static crate::interp_ic_table::IhiEntry>>,

    pub callmethod_monomorphic_cache: HashMap<usize, MonomorphicCallMethodSite>,
    pub dynamic_method_getprop_cache: HashMap<usize, DynamicMethodGetPropCacheEntry>,
    pub ordinary_getprop_shape_cache: HashMap<usize, OrdinaryGetPropShapeCacheEntry>,

    pub ordinary_getprop_shape_cache_dense: Option<Vec<Option<OrdinaryGetPropShapeCacheEntry>>>,
    pub setprop_shape_cache: HashMap<usize, SetPropShapeCacheEntry>,
    pub eval_var_env_is_global: bool,
    pub eval_global_var_deletable: bool,
    pub eval_introduced_global_var_names: Vec<String>,
    pub eval_var_shadows: std::collections::HashMap<String, Value>,
    pub eval_var_shadow_cells: std::collections::HashMap<String, UpvalueCell>,
    pub eval_var_shadow_plain_var_names: std::collections::HashSet<String>,

    pub lazy_promise_arrow_proto_cache:
        HashMap<u16, Rc<rusty_js_bytecode::compiler::FunctionProto>>,

    pub osr_cache: HashMap<usize, Option<std::rc::Rc<OsrCompiled>>>,
}

#[derive(Debug, Clone)]
pub struct FrameSnapshot {
    pub als_context: std::collections::HashMap<ObjectRef, Value>,
    pub creation_realm: usize,
    pub creation_global: Option<ObjectRef>,
    pub function_proto: Option<Rc<rusty_js_bytecode::compiler::FunctionProto>>,
    pub bytecode: Vec<u8>,
    pub constants: rusty_js_bytecode::ConstantsPool,
    pub source_map: Vec<(usize, rusty_js_ast::Span)>,
    pub call_method_sites: Vec<CallMethodSite>,
    pub line_starts: Vec<u32>,
    pub source_url: String,
    pub source_text: Option<String>,
    pub construct_tags: Vec<(usize, &'static str)>,
    pub locals_names: Vec<rusty_js_bytecode::compiler::LocalDescriptor>,
    pub catch_param_names: Vec<String>,
    pub upvalue_names: Vec<rusty_js_bytecode::compiler::UpvalueDescriptor>,
    pub locals: Vec<Value>,
    pub local_cells: Vec<Option<UpvalueCell>>,
    pub local_captured_bindings: Vec<Option<CapturedBinding>>,

    pub slot_origins: Vec<Option<UndefinedOrigin>>,
    pub operand_stack: Vec<Value>,
    pub pc: usize,
    pub try_stack: Vec<TryFrame>,
    pub with_env_stack: Vec<crate::value::ObjectRef>,
    pub captured_with_env_count: usize,
    pub this_value: Value,
    pub derived_initial_this: Option<Value>,
    pub this_cell: Option<UpvalueCell>,
    pub upvalues: Vec<UpvalueCell>,
    pub captured_bindings: Vec<CapturedBinding>,
    pub executing_function: Option<ObjectRef>,
    pub last_property_lookup: Option<String>,
    pub last_local_hint: Option<u32>,
    pub pending_method_name: Option<String>,
    pub pending_method_receiver_expr: Option<String>,
    pub pending_method_getprop_pc: Option<usize>,
    pub private_home: Option<ObjectRef>,
    pub private_outer_homes: Vec<ObjectRef>,
    pub import_meta: Option<crate::value::ObjectRef>,
    pub is_arrow: bool,
    pub param_count: usize,
    pub param_prologue_end: usize,
    pub strict: bool,
    pub new_target: Option<Value>,
    pub new_target_allowed: bool,
    pub eval_var_env_is_global: bool,
    pub eval_global_var_deletable: bool,
    pub eval_introduced_global_var_names: Vec<String>,
    pub eval_var_shadows: std::collections::HashMap<String, Value>,
    pub eval_var_shadow_cells: std::collections::HashMap<String, UpvalueCell>,
    pub eval_var_shadow_plain_var_names: std::collections::HashSet<String>,
}

impl FrameSnapshot {
    pub fn from_frame(
        frame: &Frame<'_>,
        function_proto: Option<Rc<rusty_js_bytecode::compiler::FunctionProto>>,
    ) -> Self {
        Self {
            als_context: std::collections::HashMap::new(),
            creation_realm: 0,
            creation_global: None,
            function_proto,
            bytecode: frame.bytecode.to_vec(),
            constants: frame.constants.clone(),
            source_map: frame.source_map.to_vec(),
            call_method_sites: frame.call_method_sites.to_vec(),
            line_starts: frame.line_starts.to_vec(),
            source_url: frame.source_url.to_string(),
            source_text: frame.source_text.map(|s| s.to_string()),
            construct_tags: frame.construct_tags.to_vec(),
            locals_names: frame.locals_names.to_vec(),
            catch_param_names: frame.catch_param_names.to_vec(),
            upvalue_names: frame.upvalue_names.to_vec(),
            locals: frame.locals.clone(),
            local_cells: frame.local_cells.clone(),
            local_captured_bindings: frame.local_captured_bindings.clone(),
            slot_origins: frame.slot_origins.clone(),
            operand_stack: frame.operand_stack.clone(),
            pc: frame.pc,
            try_stack: frame.try_stack.clone(),
            with_env_stack: frame.with_env_stack.clone(),
            captured_with_env_count: frame.captured_with_env_count,
            this_value: frame.this_value.clone(),
            derived_initial_this: frame.derived_initial_this.clone(),
            this_cell: frame.this_cell.clone(),
            upvalues: frame.upvalues.clone(),
            captured_bindings: frame.captured_bindings.clone(),
            executing_function: frame.executing_function,
            last_property_lookup: frame.last_property_lookup.clone(),
            last_local_hint: frame.last_local_hint,
            pending_method_name: frame.pending_method_name.clone(),
            pending_method_receiver_expr: frame.pending_method_receiver_expr.clone(),
            pending_method_getprop_pc: frame.pending_method_getprop_pc,
            private_home: frame.private_home,
            private_outer_homes: frame.private_outer_homes.clone(),
            import_meta: frame.import_meta,
            is_arrow: frame.is_arrow,
            param_count: frame.param_count,
            param_prologue_end: frame.param_prologue_end,
            strict: frame.strict,
            new_target: frame.new_target.clone(),
            new_target_allowed: frame.new_target_allowed,
            eval_var_env_is_global: frame.eval_var_env_is_global,
            eval_global_var_deletable: frame.eval_global_var_deletable,
            eval_introduced_global_var_names: frame.eval_introduced_global_var_names.clone(),
            eval_var_shadows: frame.eval_var_shadows.clone(),
            eval_var_shadow_cells: frame.eval_var_shadow_cells.clone(),
            eval_var_shadow_plain_var_names: frame.eval_var_shadow_plain_var_names.clone(),
        }
    }

    pub fn trace_object_refs(&self, ids: &mut Vec<rusty_js_gc::ObjectId>) {
        for value in self
            .locals
            .iter()
            .chain(self.operand_stack.iter())
            .chain(std::iter::once(&self.this_value))
            .chain(self.derived_initial_this.iter())
            .chain(self.new_target.iter())
            .chain(self.eval_var_shadows.values())
            .chain(self.als_context.values())
        {
            if let Value::Object(id) = value {
                ids.push(*id);
            }
        }
        ids.extend(self.als_context.keys().copied());
        if let Some(id) = self.creation_global {
            ids.push(id);
        }
        for id in &self.with_env_stack {
            ids.push(*id);
        }
        if let Some(id) = self.private_home {
            ids.push(id);
        }
        ids.extend(self.private_outer_homes.iter().copied());
        if let Some(id) = self.import_meta {
            ids.push(id);
        }
        if let Some(id) = self.executing_function {
            ids.push(id);
        }
        for cell in self
            .local_cells
            .iter()
            .flatten()
            .chain(self.this_cell.iter())
            .chain(self.upvalues.iter())
            .chain(self.eval_var_shadow_cells.values())
        {
            if let Value::Object(id) = &*cell.borrow() {
                ids.push(*id);
            }
        }

        let cell_of = |b: &crate::value::CapturedBinding| -> Option<UpvalueCell> {
            match b {
                crate::value::CapturedBinding::Cell(c)
                | crate::value::CapturedBinding::EvalVarShadow { cell: c, .. }
                | crate::value::CapturedBinding::ImmutableSelfName { cell: c, .. } => {
                    Some(c.clone())
                }
                crate::value::CapturedBinding::GlobalObject { .. }
                | crate::value::CapturedBinding::ScriptGlobalVar { .. } => None,
            }
        };
        for binding in self
            .captured_bindings
            .iter()
            .chain(self.local_captured_bindings.iter().flatten())
        {
            if let Some(cell) = cell_of(binding) {
                if let Value::Object(id) = &*cell.borrow() {
                    ids.push(*id);
                }
            }
        }
    }
}

impl<'a> From<&'a FrameSnapshot> for Frame<'a> {
    fn from(snapshot: &'a FrameSnapshot) -> Self {
        Self {
            bytecode: &snapshot.bytecode,
            constants: &snapshot.constants,
            source_map: &snapshot.source_map,
            call_method_sites: &snapshot.call_method_sites,
            line_starts: &snapshot.line_starts,
            source_url: &snapshot.source_url,
            source_text: snapshot.source_text.as_deref(),
            construct_tags: &snapshot.construct_tags,
            locals_names: &snapshot.locals_names,
            params: u16::try_from(snapshot.param_count).unwrap_or(u16::MAX),
            catch_param_names: &snapshot.catch_param_names,
            upvalue_names: &snapshot.upvalue_names,
            locals: snapshot.locals.clone(),
            local_cells: snapshot.local_cells.clone(),
            local_captured_bindings: snapshot.local_captured_bindings.clone(),
            slot_origins: snapshot.slot_origins.clone(),
            operand_stack: snapshot.operand_stack.clone(),
            pc: snapshot.pc,
            try_stack: snapshot.try_stack.clone(),
            with_env_stack: snapshot.with_env_stack.clone(),
            captured_with_env_count: snapshot.captured_with_env_count,
            this_value: snapshot.this_value.clone(),
            derived_initial_this: snapshot.derived_initial_this.clone(),
            this_cell: snapshot.this_cell.clone(),
            upvalues: snapshot.upvalues.clone(),
            captured_bindings: snapshot.captured_bindings.clone(),
            executing_function: snapshot.executing_function,
            last_property_lookup: snapshot.last_property_lookup.clone(),
            last_local_hint: snapshot.last_local_hint,
            pending_method_name: snapshot.pending_method_name.clone(),
            pending_method_receiver_expr: snapshot.pending_method_receiver_expr.clone(),
            pending_method_getprop_pc: snapshot.pending_method_getprop_pc,
            private_home: snapshot.private_home,
            private_outer_homes: snapshot.private_outer_homes.clone(),
            import_meta: snapshot.import_meta,
            is_arrow: snapshot.is_arrow,
            param_count: snapshot.param_count,
            param_prologue_end: snapshot.param_prologue_end,
            strict: snapshot.strict,
            new_target: snapshot.new_target.clone(),
            new_target_allowed: snapshot.new_target_allowed,
            back_edge_dense: None,
            ic_dispatch_cache: HashMap::new(),
            callmethod_monomorphic_cache: HashMap::new(),
            dynamic_method_getprop_cache: HashMap::new(),
            ordinary_getprop_shape_cache: HashMap::new(),
            ordinary_getprop_shape_cache_dense: None,
            setprop_shape_cache: HashMap::new(),
            eval_var_env_is_global: snapshot.eval_var_env_is_global,
            eval_global_var_deletable: snapshot.eval_global_var_deletable,
            eval_introduced_global_var_names: snapshot.eval_introduced_global_var_names.clone(),
            eval_var_shadows: snapshot.eval_var_shadows.clone(),
            eval_var_shadow_cells: snapshot.eval_var_shadow_cells.clone(),
            eval_var_shadow_plain_var_names: snapshot.eval_var_shadow_plain_var_names.clone(),
            lazy_promise_arrow_proto_cache: HashMap::new(),
            osr_direct_call_leaf_specs_cache: HashMap::new(),
            bytecode_hash_cache: std::cell::Cell::new(None),
            osr_cache: HashMap::new(),
        }
    }
}
impl<'a> Frame<'a> {
    #[cold]
    #[inline(never)]
    fn read_captured_local(cell: &UpvalueCell) -> Value {
        cell.borrow().clone()
    }

    #[cold]
    #[inline(never)]
    fn write_captured_local(cell: &UpvalueCell, value: Value) {
        *cell.borrow_mut() = value;
    }

    #[cold]
    #[inline(never)]
    fn operand_stack_underflow() -> RuntimeError {
        RuntimeError::TypeError("operand stack underflow".into())
    }

    pub fn new_module(m: &'a CompiledModule) -> Self {
        let mut locals = Vec::new();
        for _ in &m.locals {
            locals.push(Value::Undefined);
        }
        Self {
            bytecode: &m.bytecode,
            constants: &m.constants,
            source_map: &m.source_map,
            call_method_sites: &m.call_method_sites,
            line_starts: &m.line_starts,
            source_url: "",
            source_text: m.source_text.as_deref().map(|s| s.as_str()),
            construct_tags: &m.construct_tags,
            locals_names: &m.locals,
            params: 0,
            catch_param_names: &m.catch_param_names,
            upvalue_names: &[],
            locals,
            local_cells: Vec::new(),
            local_captured_bindings: Vec::new(),
            slot_origins: Vec::new(),
            operand_stack: Vec::with_capacity(32),
            pc: 0,
            try_stack: Vec::new(),
            with_env_stack: Vec::new(),
            captured_with_env_count: 0,
            this_value: Value::Undefined,
            this_cell: None,
            derived_initial_this: None,
            upvalues: Vec::new(),
            captured_bindings: Vec::new(),
            executing_function: None,
            last_property_lookup: None,
            last_local_hint: None,
            pending_method_name: None,
            pending_method_receiver_expr: None,
            pending_method_getprop_pc: None,
            private_home: None,
            private_outer_homes: Vec::new(),
            import_meta: None,
            new_target: None,
            new_target_allowed: false,
            is_arrow: false,
            param_count: 0,
            param_prologue_end: 0,
            strict: m.strict,
            back_edge_dense: None,
            osr_direct_call_leaf_specs_cache: HashMap::new(),
            bytecode_hash_cache: std::cell::Cell::new(None),
            osr_cache: HashMap::new(),
            ic_dispatch_cache: HashMap::new(),
            callmethod_monomorphic_cache: HashMap::new(),
            dynamic_method_getprop_cache: HashMap::new(),
            ordinary_getprop_shape_cache: HashMap::new(),
            ordinary_getprop_shape_cache_dense: None,
            setprop_shape_cache: HashMap::new(),
            eval_var_env_is_global: m.eval_var_env_is_global,
            eval_global_var_deletable: m.script_var_deletable,
            eval_introduced_global_var_names: Vec::new(),
            eval_var_shadows: std::collections::HashMap::new(),
            eval_var_shadow_cells: std::collections::HashMap::new(),
            eval_var_shadow_plain_var_names: std::collections::HashSet::new(),
            lazy_promise_arrow_proto_cache: HashMap::new(),
        }
    }

    pub(super) fn this_value_for_eval(&self) -> Value {
        if let Some(cell) = &self.this_cell {
            cell.borrow().clone()
        } else {
            self.this_value.clone()
        }
    }

    #[inline]
    pub fn read_local(&self, slot: usize) -> Value {
        if self.local_cells.is_empty() {
            return self.locals.get(slot).cloned().unwrap_or(Value::Undefined);
        }
        if let Some(Some(cell)) = self.local_cells.get(slot) {
            return Self::read_captured_local(cell);
        }
        self.locals.get(slot).cloned().unwrap_or(Value::Undefined)
    }

    pub fn last_lookup_name(&self) -> Option<String> {
        if let Some(s) = &self.last_property_lookup {
            return Some(s.clone());
        }
        self.last_local_hint.map(|slot| {
            const UPVALUE_HINT: u32 = 1 << 31;
            if slot & UPVALUE_HINT != 0 {
                let slot = slot & !UPVALUE_HINT;
                self.upvalue_names
                    .get(slot as usize)
                    .map(|d| format!("^{}", d.name))
                    .unwrap_or_else(|| format!("<upvalue${}>", slot))
            } else {
                self.locals_names
                    .get(slot as usize)
                    .map(|d| d.name.clone())
                    .unwrap_or_else(|| format!("<local${}>", slot))
            }
        })
    }

    pub(super) fn public_lookup_expr(raw: &str) -> Option<String> {
        let stripped = if let Some(rest) = raw.strip_prefix("<scoped@") {
            rest.split_once('>')
                .map(|(_, suffix)| suffix)
                .unwrap_or(raw)
        } else if let Some(rest) = raw.strip_prefix("<global>") {
            rest
        } else if let Some(rest) = raw.strip_prefix("<eval-var>") {
            rest
        } else {
            raw
        };
        if stripped.is_empty()
            || stripped.starts_with('<')
            || stripped.starts_with('^')
            || stripped.contains('\'')
        {
            None
        } else {
            Some(stripped.to_string())
        }
    }

    pub(super) fn receiver_expr_from_getprop_span(&self, key: &str) -> Option<String> {
        let source = self.source_text?;
        let op_pc = self.pc.checked_sub(3)?;
        let span = self
            .source_map
            .iter()
            .rposition(|&(off, _)| off <= op_pc)
            .map(|idx| self.source_map[idx].1)?;
        let raw = source.get(span.start()..span.end())?.trim();
        let suffix = format!(".{key}");
        let receiver = raw.strip_suffix(&suffix).map(str::trim).unwrap_or(raw);
        if receiver.is_empty()
            || receiver == key
            || receiver.starts_with('<')
            || receiver.contains('\'')
            || receiver.contains('\n')
            || receiver.contains('\r')
        {
            None
        } else {
            Some(receiver.to_string())
        }
    }

    pub(super) fn receiver_expr_from_call_span(&self, site_pc: usize, key: &str) -> Option<String> {
        let source = self.source_text?;
        let span = self
            .source_map
            .iter()
            .rposition(|&(off, _)| off <= site_pc)
            .map(|idx| self.source_map[idx].1)?;
        let raw = source.get(span.start()..span.end())?.trim();
        let callee = raw
            .rsplit_once('(')
            .map(|(head, _)| head.trim())
            .unwrap_or(raw);
        let suffix = format!(".{key}");
        let receiver = callee
            .strip_suffix(&suffix)
            .map(str::trim)
            .unwrap_or(callee);
        if receiver.is_empty()
            || receiver == key
            || receiver.starts_with('<')
            || receiver.contains('\'')
            || receiver.contains('\n')
            || receiver.contains('\r')
        {
            None
        } else {
            Some(receiver.to_string())
        }
    }

    pub(super) fn call_method_site(&self, pc: usize) -> Option<&CallMethodSite> {
        self.call_method_sites
            .binary_search_by_key(&pc, |site| site.pc)
            .ok()
            .and_then(|index| self.call_method_sites.get(index))
    }

    pub(super) fn call_method_callee_expr(&self, pc: usize) -> Option<String> {
        let site = self.call_method_site(pc)?;
        if let Some(expr) = &site.call_result_callee_expr {
            return Some(expr.clone());
        }
        let source = self.source_text?;
        let raw = source
            .get(site.callee_span.start()..site.callee_span.end())?
            .trim();
        (!raw.is_empty() && !raw.contains('\n') && !raw.contains('\r')).then(|| raw.to_string())
    }

    #[inline]
    pub fn bump_back_edge(&mut self, site_pc: usize) -> u32 {
        let n = self.bytecode.len();
        let v = self.back_edge_dense.get_or_insert_with(|| vec![0u16; n]);
        let slot = &mut v[site_pc];

        if *slot < u16::MAX - 1 {
            *slot += 1;
        }
        *slot as u32
    }

    #[inline]
    pub fn mark_osr_bailed(&mut self, site_pc: usize) {
        if let Some(v) = self.back_edge_dense.as_mut() {
            if let Some(slot) = v.get_mut(site_pc) {
                *slot = u16::MAX;
            }
        }
    }

    #[inline]
    pub fn write_local(&mut self, slot: usize, v: Value) {
        if let Some(Some(cell)) = self.local_cells.get(slot) {
            Self::write_captured_local(cell, v);
            return;
        }
        while self.locals.len() <= slot {
            self.locals.push(Value::Undefined);
        }
        self.locals[slot] = v;
    }

    pub fn promote_local(&mut self, slot: usize) -> UpvalueCell {
        while self.locals.len() <= slot {
            self.locals.push(Value::Undefined);
        }
        while self.local_cells.len() <= slot {
            self.local_cells.push(None);
        }
        if let Some(cell) = &self.local_cells[slot] {
            return cell.clone();
        }
        let v = std::mem::replace(&mut self.locals[slot], Value::Undefined);
        let cell = new_upvalue_cell(v);
        self.local_cells[slot] = Some(cell.clone());
        cell
    }

    #[inline]
    pub fn push(&mut self, v: Value) {
        self.operand_stack.push(v);
    }

    #[inline]
    pub fn pop(&mut self) -> Result<Value, RuntimeError> {
        self.operand_stack
            .pop()
            .ok_or_else(Self::operand_stack_underflow)
    }

    pub fn peek(&self, depth: usize) -> Result<&Value, RuntimeError> {
        let len = self.operand_stack.len();
        if depth >= len {
            return Err(RuntimeError::TypeError(
                "operand stack peek underflow".into(),
            ));
        }
        Ok(&self.operand_stack[len - 1 - depth])
    }
}

impl RootSource for Frame<'_> {
    fn collect_roots(&self, roots: &mut Vec<rusty_js_gc::ObjectId>) {
        for value in self
            .locals
            .iter()
            .chain(self.operand_stack.iter())
            .chain(std::iter::once(&self.this_value))
            .chain(self.derived_initial_this.iter())
            .chain(self.new_target.iter())
            .chain(self.eval_var_shadows.values())
        {
            if let Value::Object(id) = value {
                roots.push(*id);
            }
        }
        for id in &self.with_env_stack {
            roots.push(*id);
        }
        if let Some(id) = self.private_home {
            roots.push(id);
        }
        roots.extend(self.private_outer_homes.iter().copied());
        if let Some(id) = self.import_meta {
            roots.push(id);
        }
        if let Some(id) = self.executing_function {
            roots.push(id);
        }
        for cell in self
            .local_cells
            .iter()
            .flatten()
            .chain(self.this_cell.iter())
            .chain(self.upvalues.iter())
            .chain(self.eval_var_shadow_cells.values())
        {
            if let Value::Object(id) = &*cell.borrow() {
                roots.push(*id);
            }
        }

        let cell_of = |b: &crate::value::CapturedBinding| -> Option<UpvalueCell> {
            match b {
                crate::value::CapturedBinding::Cell(c)
                | crate::value::CapturedBinding::EvalVarShadow { cell: c, .. }
                | crate::value::CapturedBinding::ImmutableSelfName { cell: c, .. } => {
                    Some(c.clone())
                }
                crate::value::CapturedBinding::GlobalObject { .. }
                | crate::value::CapturedBinding::ScriptGlobalVar { .. } => None,
            }
        };
        for binding in self
            .captured_bindings
            .iter()
            .chain(self.local_captured_bindings.iter().flatten())
        {
            if let Some(cell) = cell_of(binding) {
                if let Value::Object(id) = &*cell.borrow() {
                    roots.push(*id);
                }
            }
        }
    }
}

impl RootSource for FrameSnapshot {
    fn collect_roots(&self, roots: &mut Vec<rusty_js_gc::ObjectId>) {
        for value in self
            .locals
            .iter()
            .chain(self.operand_stack.iter())
            .chain(std::iter::once(&self.this_value))
            .chain(self.derived_initial_this.iter())
            .chain(self.new_target.iter())
            .chain(self.eval_var_shadows.values())
        {
            if let Value::Object(id) = value {
                roots.push(*id);
            }
        }
        if let Some(id) = self.creation_global {
            roots.push(id);
        }
        for id in &self.with_env_stack {
            roots.push(*id);
        }
        if let Some(id) = self.private_home {
            roots.push(id);
        }
        roots.extend(self.private_outer_homes.iter().copied());
        if let Some(id) = self.import_meta {
            roots.push(id);
        }
        if let Some(id) = self.executing_function {
            roots.push(id);
        }
        for cell in self
            .local_cells
            .iter()
            .flatten()
            .chain(self.this_cell.iter())
            .chain(self.upvalues.iter())
            .chain(self.eval_var_shadow_cells.values())
        {
            if let Value::Object(id) = &*cell.borrow() {
                roots.push(*id);
            }
        }

        let cell_of = |b: &crate::value::CapturedBinding| -> Option<UpvalueCell> {
            match b {
                crate::value::CapturedBinding::Cell(c)
                | crate::value::CapturedBinding::EvalVarShadow { cell: c, .. }
                | crate::value::CapturedBinding::ImmutableSelfName { cell: c, .. } => {
                    Some(c.clone())
                }
                crate::value::CapturedBinding::GlobalObject { .. }
                | crate::value::CapturedBinding::ScriptGlobalVar { .. } => None,
            }
        };
        for binding in self
            .captured_bindings
            .iter()
            .chain(self.local_captured_bindings.iter().flatten())
        {
            if let Some(cell) = cell_of(binding) {
                if let Value::Object(id) = &*cell.borrow() {
                    roots.push(*id);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interp::Runtime;
    use crate::value::{new_upvalue_cell, Object, Value};

    #[test]
    fn shared_frame_bytecode_hash_changes_on_array_length_specialization() {
        use super::super::bytecode_utils::{frame_bytecode_hash, runtime_ic_bytecode_hash};
        use super::super::dispatch_property_access_ops::{
            execute_dispatch_get_array_length_direct_op,
            execute_dispatch_getprop_array_length_direct_specialization,
        };
        use rusty_js_bytecode::op::{instruction_len_at, op_from_byte, Op};

        let module = rusty_js_bytecode::compile_module("let a = []; a.length;")
            .expect("compile shared frame probe");
        let mut pc = 0;
        while pc < module.bytecode.len() && op_from_byte(module.bytecode[pc]) != Some(Op::GetProp) {
            pc += instruction_len_at(&module.bytecode, pc).expect("valid instruction");
        }
        assert!(pc < module.bytecode.len(), "probe must contain GetProp");
        let mut rt = Runtime::new();
        let array = rt.alloc_object(Object::new_array());
        let mut first = Frame::new_module(&module);
        let mut second = Frame::new_module(&module);
        let before = runtime_ic_bytecode_hash(first.bytecode);
        assert_eq!(frame_bytecode_hash(&first), before);
        let cached = first
            .bytecode_hash_cache
            .get()
            .expect("first hash is cached");
        assert_eq!(frame_bytecode_hash(&first), before);
        assert_eq!(first.bytecode_hash_cache.get(), Some(cached));
        execute_dispatch_getprop_array_length_direct_specialization(
            &rt,
            &second,
            pc,
            Op::GetProp,
            array,
        );
        assert_eq!(
            op_from_byte(first.bytecode[pc]),
            Some(Op::GetArrayLengthDirect)
        );
        assert_ne!(runtime_ic_bytecode_hash(first.bytecode), before);
        assert_eq!(
            frame_bytecode_hash(&first),
            runtime_ic_bytecode_hash(first.bytecode)
        );
        assert_ne!(first.bytecode_hash_cache.get().unwrap().2, cached.2);
        let specialized = frame_bytecode_hash(&first);
        second.pc = pc + 1;
        second.push(Value::Number(1.0));
        execute_dispatch_get_array_length_direct_op(&rt, &mut second, pc)
            .expect("de-specialization succeeds");
        assert_eq!(op_from_byte(first.bytecode[pc]), Some(Op::GetProp));
        assert_ne!(frame_bytecode_hash(&first), specialized);
        assert_eq!(frame_bytecode_hash(&first), before);
        let mut other = module.clone();
        other.bytecode[0] ^= 1;
        assert_eq!(other.bytecode.len(), first.bytecode.len());
        first.bytecode = &other.bytecode;
        assert_eq!(
            frame_bytecode_hash(&first),
            runtime_ic_bytecode_hash(first.bytecode)
        );
    }

    #[test]
    fn shared_frame_bytecode_hash_changes_on_method_cache_rewrite() {
        use super::super::bytecode_utils::{frame_bytecode_hash, runtime_ic_bytecode_hash};
        use rusty_js_bytecode::op::{instruction_len_at, op_from_byte, Op};

        let module = rusty_js_bytecode::compile_module("let a = []; a.push(1);")
            .expect("compile method rewrite probe");
        let frame = Frame::new_module(&module);
        let before = frame_bytecode_hash(&frame);
        let mut rt = Runtime::new();
        rt.install_intrinsics();
        rt.run_module(&module)
            .expect("execute method rewrite probe");

        let mut pc = 0;
        let mut cached_call = false;
        let mut skipped_getprop = false;
        while pc < module.bytecode.len() {
            match op_from_byte(module.bytecode[pc]) {
                Some(Op::CallMethodIcCached) => cached_call = true,
                Some(Op::GetPropSkipForMethod) => skipped_getprop = true,
                _ => {}
            }
            pc += instruction_len_at(&module.bytecode, pc).expect("valid instruction");
        }
        assert!(cached_call, "probe must rewrite the method call");
        assert!(
            skipped_getprop,
            "probe must rewrite the companion property access"
        );
        assert_ne!(runtime_ic_bytecode_hash(frame.bytecode), before);
        assert_eq!(
            frame_bytecode_hash(&frame),
            runtime_ic_bytecode_hash(frame.bytecode)
        );
    }

    #[test]
    fn live_frame_scope_contributes_roots() {
        let mut rt = Runtime::new();
        let rooted = rt.alloc_object(Object::new_ordinary());
        let module = rusty_js_bytecode::compile_module("0;").expect("compile frame root probe");
        let mut frame = Frame::new_module(&module);
        frame.locals.push(Value::Object(rooted));

        assert!(
            !rt.enumerate_roots().contains(&rooted),
            "unregistered stack frame must not leak into the root set"
        );
        {
            let _guard = FrameRootGuard::push(&frame);
            assert!(
                rt.enumerate_roots().contains(&rooted),
                "registered live frame local must be visible to enumerate_roots"
            );
        }
        assert!(
            !rt.enumerate_roots().contains(&rooted),
            "dropping the frame guard must remove the frame root"
        );
    }

    #[test]
    fn frame_snapshot_round_trip_preserves_undefined_origin_slots() {
        let module = rusty_js_bytecode::compile_module("let value;")
            .expect("compile snapshot provenance probe");
        let mut frame = Frame::new_module(&module);
        frame
            .slot_origins
            .push(Some(UndefinedOrigin::MissingParameter {
                parameter: std::rc::Rc::<str>::from("value"),
                at: Some((3, 7)),
            }));

        let snapshot = FrameSnapshot::from_frame(&frame, None);
        let restored = Frame::from(&snapshot);

        assert!(matches!(
            restored.slot_origins.as_slice(),
            [Some(UndefinedOrigin::MissingParameter { parameter, at: Some((3, 7)) })]
                if parameter.as_ref() == "value"
        ));
    }

    #[test]
    fn array_push_obj_poststate_queue_roots_until_consumed_or_discarded() {
        let mut rt = Runtime::new();
        let receiver = rt.alloc_object(Object::new_ordinary());
        let pushed_value = rt.alloc_object(Object::new_ordinary());

        let invocation = begin_jit_array_push_obj_poststate_invocation();
        let (_, sequence) = publish_jit_array_push_obj_poststate(receiver, pushed_value, 1)
            .expect("active invocation publishes a record");
        assert!(rt.enumerate_roots().contains(&receiver));
        assert!(rt.enumerate_roots().contains(&pushed_value));

        let record = take_jit_array_push_obj_poststate(invocation).expect("published record");
        assert_eq!(record.invocation, invocation);
        assert_eq!(record.sequence, sequence);
        assert_eq!(record.receiver, Value::Object(receiver));
        assert_eq!(record.pushed_value, Value::Object(pushed_value));
        assert_eq!(record.committed_length, 1);
        assert_eq!(record.status, JitArrayPushObjPoststateStatus::Committed);
        assert!(!rt.enumerate_roots().contains(&receiver));
        assert!(!rt.enumerate_roots().contains(&pushed_value));
        assert!(finish_jit_array_push_obj_poststate_invocation(invocation));

        let discard_invocation = begin_jit_array_push_obj_poststate_invocation();
        publish_jit_array_push_obj_poststate(receiver, pushed_value, 2)
            .expect("active invocation publishes a record");
        assert!(discard_jit_array_push_obj_poststate_invocation(
            discard_invocation
        ));
        assert!(!rt.enumerate_roots().contains(&receiver));
        assert!(!rt.enumerate_roots().contains(&pushed_value));
    }

    #[test]
    fn active_frame_alias_mirrors_global_var_writes() {
        let mut rt = Runtime::new();
        let global = rt.alloc_object(Object::new_ordinary());
        rt.global_object = Some(global);
        let module =
            rusty_js_bytecode::compile_module("var alias = 1;").expect("compile alias probe");
        let mut frame = Frame::new_module(&module);
        let slot = frame
            .locals_names
            .iter()
            .position(|desc| {
                desc.name == "alias" && matches!(desc.kind, rusty_js_ast::VariableKind::Var)
            })
            .expect("compiled module should have alias var local");
        while frame.locals.len() <= slot {
            frame.locals.push(Value::Undefined);
        }
        while frame.local_cells.len() <= slot {
            frame.local_cells.push(None);
        }
        frame.locals[slot] = Value::Number(1.0);
        frame.local_cells[slot] = Some(new_upvalue_cell(Value::Number(1.0)));
        frame.eval_var_env_is_global = true;

        {
            let _alias_guard = ActiveFrameAliasGuard::push(&mut frame);
            rt.object_set(global, "alias".to_string(), Value::Number(7.0));
        }

        assert_eq!(frame.locals[slot], Value::Number(7.0));
        let cell = frame.local_cells[slot]
            .as_ref()
            .expect("alias cell should remain installed");
        assert_eq!(*cell.borrow(), Value::Number(7.0));
    }
}
