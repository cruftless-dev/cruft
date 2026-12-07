
use super::bytecode_utils::runtime_ic_bytecode_hash;
use super::diagnostics::UndefinedOrigin;
use super::lejit_entry_policy::{
    entry_stable_preload_fact_for_upvalue, entry_stable_preload_guards_valid,
};
use super::lejit_helper_bridge::{
    invoke_tagged_callable_entry, invoke_tagged_callable_identity_entry,
    RuntimeInvocationContextGuard, TaggedCallableEntryOutcome, TaggedValueCellCallBridgeGuard,
    TaggedValueCellPercentHexStringBridgeGuard,
};
use super::lejit_osr_types::{EntryStablePreloadGuard, EntryStablePreloadKind};
use super::{CallSite, Frame, FrameSnapshot, Runtime, RuntimeError, TemporaryValueRootGuard};
use crate::value::{InternalKind, ObjectRef, UpvalueCell, Value};
use rusty_js_bytecode::op::{decode_u16, instruction_len_at, op_from_byte, Op};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicUsize, Ordering};

struct CachedTaggedIdentityEntry {
    proto: Weak<rusty_js_bytecode::compiler::FunctionProto>,
    witness: Rc<rusty_js_jit::TaggedCallableEntryWitness>,
}

struct CachedTaggedCall1Entry {
    proto: Weak<rusty_js_bytecode::compiler::FunctionProto>,
    witness: Rc<rusty_js_jit::TaggedCallableEntryWitness>,
}

struct CachedTaggedPercentHexStringEntry {
    proto: Weak<rusty_js_bytecode::compiler::FunctionProto>,
    witness: Rc<rusty_js_jit::TaggedCallableEntryWitness>,
}

thread_local! {

    static TAGGED_IDENTITY_ENTRIES: RefCell<HashMap<usize, CachedTaggedIdentityEntry>> = RefCell::new(HashMap::new());
    static TAGGED_CALL1_ENTRIES: RefCell<HashMap<usize, CachedTaggedCall1Entry>> = RefCell::new(HashMap::new());
    static TAGGED_PERCENT_HEX_STRING_ENTRIES: RefCell<HashMap<usize, CachedTaggedPercentHexStringEntry>> = RefCell::new(HashMap::new());

    static TAGGED_SELECTED_CALLEE_PROVENANCE: RefCell<Vec<TaggedCallableSelectedCalleeProvenanceScope>> = RefCell::new(Vec::new());

    static TAGGED_SELECTED_CHILD_EDGE_SHAPES: RefCell<HashMap<(bool, usize, u16, usize, bool, bool, bool), usize>> = RefCell::new(HashMap::new());
}

fn cached_tagged_call1_entry(
    proto: &Rc<rusty_js_bytecode::compiler::FunctionProto>,
) -> Option<Rc<rusty_js_jit::TaggedCallableEntryWitness>> {
    let key = Rc::as_ptr(proto) as usize;
    if let Some(witness) = TAGGED_CALL1_ENTRIES.with(|entries| {
        let mut entries = entries.borrow_mut();
        entries.retain(|_, entry| entry.proto.strong_count() != 0);
        entries.get(&key).and_then(|entry| {
            entry
                .proto
                .upgrade()
                .filter(|owner| Rc::ptr_eq(owner, proto))
                .filter(|_| entry.witness.matches_proto(proto))
                .map(|_| entry.witness.clone())
        })
    }) {
        return Some(witness);
    }
    let witness = Rc::new(rusty_js_jit::compile_tagged_callable_call1_entry_for_proto(proto).ok()?);
    TAGGED_CALL1_ENTRIES.with(|entries| {
        entries.borrow_mut().insert(
            key,
            CachedTaggedCall1Entry {
                proto: Rc::downgrade(proto),
                witness: witness.clone(),
            },
        );
    });
    Some(witness)
}

fn cached_tagged_identity_entry(
    proto: &Rc<rusty_js_bytecode::compiler::FunctionProto>,
) -> Option<Rc<rusty_js_jit::TaggedCallableEntryWitness>> {
    let key = Rc::as_ptr(proto) as usize;
    if let Some(witness) = TAGGED_IDENTITY_ENTRIES.with(|entries| {
        let mut entries = entries.borrow_mut();
        entries.retain(|_, entry| entry.proto.strong_count() != 0);
        entries.get(&key).and_then(|entry| {
            entry
                .proto
                .upgrade()
                .filter(|owner| Rc::ptr_eq(owner, proto))
                .filter(|_| entry.witness.matches_proto(proto))
                .map(|_| entry.witness.clone())
        })
    }) {
        return Some(witness);
    }
    let witness =
        Rc::new(rusty_js_jit::compile_tagged_callable_identity_entry_for_proto(proto).ok()?);
    TAGGED_IDENTITY_ENTRIES.with(|entries| {
        entries.borrow_mut().insert(
            key,
            CachedTaggedIdentityEntry {
                proto: Rc::downgrade(proto),
                witness: witness.clone(),
            },
        );
    });
    Some(witness)
}

fn cached_tagged_percent_hex_string_entry(
    proto: &Rc<rusty_js_bytecode::compiler::FunctionProto>,
) -> Option<Rc<rusty_js_jit::TaggedCallableEntryWitness>> {
    let key = Rc::as_ptr(proto) as usize;
    if let Some(witness) = TAGGED_PERCENT_HEX_STRING_ENTRIES.with(|entries| {
        let mut entries = entries.borrow_mut();
        entries.retain(|_, entry| entry.proto.strong_count() != 0);
        entries.get(&key).and_then(|entry| {
            entry
                .proto
                .upgrade()
                .filter(|owner| Rc::ptr_eq(owner, proto))
                .filter(|_| entry.witness.matches_proto(proto))
                .map(|_| entry.witness.clone())
        })
    }) {
        return Some(witness);
    }
    let witness = Rc::new(
        rusty_js_jit::compile_tagged_callable_percent_hex_string_entry_for_proto(proto).ok()?,
    );
    TAGGED_PERCENT_HEX_STRING_ENTRIES.with(|entries| {
        entries.borrow_mut().insert(
            key,
            CachedTaggedPercentHexStringEntry {
                proto: Rc::downgrade(proto),
                witness: witness.clone(),
            },
        );
    });
    Some(witness)
}

#[cfg(test)]
fn tagged_identity_cache_len_for_tests() -> usize {
    TAGGED_IDENTITY_ENTRIES.with(|entries| entries.borrow().len())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LiveFramePacketValueLocation {
    Argument(u16),
    Local(u16),
    Upvalue(u16),
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct LiveFramePacketCallOperands {
    pub(super) callee: Value,
    pub(super) arguments: Vec<Value>,
}

impl LiveFramePacketCallOperands {
    pub(super) fn root_values(&self) -> Vec<Value> {
        let mut values = Vec::with_capacity(self.arguments.len() + 1);
        values.push(self.callee.clone());
        values.extend(self.arguments.iter().cloned());
        values
    }
}

pub(super) struct RootedLiveFramePacketCallOperands {
    pub(super) operands: LiveFramePacketCallOperands,
    _roots: TemporaryValueRootGuard,
}

pub(super) struct RootedLiveFramePacketTaggedGenericCall {
    pub(super) operands: LiveFramePacketCallOperands,
    continuation: LiveFrameCommittedCallContinuation,
    _roots: TemporaryValueRootGuard,
}

#[derive(Clone)]
pub(super) struct GenericLiveCallTargetDescriptor {
    callee: ObjectRef,
    proto: Rc<rusty_js_bytecode::compiler::FunctionProto>,
    bytecode_hash: u64,
    captures: Vec<UpvalueCell>,
    is_arrow: bool,
    creation_realm: usize,
    creation_global: Option<ObjectRef>,
    lifecycle: GenericPostPreludeCallLifecycleFacts,
}

#[derive(Clone, Debug)]
pub(super) struct GenericFormalArgumentBinding {
    pub(super) slot: usize,
    pub(super) value: Value,
    pub(super) undefined_origin: Option<UndefinedOrigin>,
}

fn undefined_origins_match(
    left: Option<&UndefinedOrigin>,
    right: Option<&UndefinedOrigin>,
) -> bool {
    match (left, right) {
        (None, None) => true,
        (
            Some(UndefinedOrigin::MissingParameter {
                parameter: left_parameter,
                at: left_at,
            }),
            Some(UndefinedOrigin::MissingParameter {
                parameter: right_parameter,
                at: right_at,
            }),
        ) => left_parameter == right_parameter && left_at == right_at,
        _ => false,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct OrdinaryOpCallPreEffectRecord {
    pub(super) caller_function: Option<ObjectRef>,
    pub(super) caller_bytecode_hash: u64,
    pub(super) site_pc: usize,
    pub(super) resume_pc: usize,
    pub(super) argc: usize,
    pub(super) callee: Value,
    pub(super) arguments: Vec<Value>,
    continuation: LiveFrameCommittedCallContinuation,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct GenericPostPreludeCallLifecycleFacts {
    pub(super) call_depth: usize,
    pub(super) depth_admitted: bool,
    pub(super) caller_realm: usize,
    pub(super) caller_global: Option<ObjectRef>,
    pub(super) caller_frame_global: Option<ObjectRef>,
    pub(super) caller_module_urls: Vec<String>,
    pub(super) caller_frame_source_urls: Vec<String>,
    pub(super) caller_eval_template_instances: Vec<String>,
    pub(super) caller_eval_arguments_forbidden: bool,
    pub(super) caller_call_chain_depth: usize,
    pub(super) caller_call_chain_top: Option<(ObjectRef, u64)>,
    pub(super) pending_new_target: bool,
    pub(super) ambient_new_target: bool,
    pub(super) pending_tail_call: bool,
    pub(super) callee_compartment_continuation: bool,
    pub(super) active_compartment_continuation: bool,
}

impl OrdinaryOpCallPreEffectRecord {

    pub(super) fn capture(
        frame: &Frame<'_>,
        site_pc: usize,
        argc: usize,
        callee: &Value,
        arguments: &[Value],
    ) -> Option<Self> {
        if argc > u8::MAX as usize
            || arguments.len() != argc
            || frame.pc != site_pc.checked_add(2)?
            || frame
                .bytecode
                .get(site_pc)
                .and_then(|byte| op_from_byte(*byte))
                != Some(Op::Call)
            || frame.bytecode.get(site_pc.checked_add(1)?) != Some(&(argc as u8))
        {
            return None;
        }
        Some(Self {
            caller_function: frame.executing_function,
            caller_bytecode_hash: super::bytecode_utils::frame_bytecode_hash(frame),
            site_pc,
            resume_pc: frame.pc,
            argc,
            callee: callee.clone(),
            arguments: arguments.to_vec(),
            continuation: LiveFrameCommittedCallContinuation::capture(frame, site_pc),
        })
    }

    pub(super) fn root(self, runtime: &mut Runtime) -> RootedOrdinaryOpCallPreEffectRecord {
        let mut values = Vec::with_capacity(self.arguments.len() + 1);
        values.push(self.callee.clone());
        values.extend(self.arguments.iter().cloned());
        let roots = runtime.push_temporary_value_roots(&values);
        RootedOrdinaryOpCallPreEffectRecord {
            record: self,
            _roots: roots,
        }
    }

    pub(super) fn lifecycle_facts(
        &self,
        runtime: &Runtime,
        frame: &Frame<'_>,
    ) -> Option<GenericPostPreludeCallLifecycleFacts> {
        (frame.executing_function == self.caller_function
            && super::bytecode_utils::frame_bytecode_hash(frame) == self.caller_bytecode_hash
            && frame.pc == self.resume_pc)
            .then(|| GenericPostPreludeCallLifecycleFacts {
                call_depth: runtime.call_depth,
                depth_admitted: !runtime.call_admission_would_exhaust_stack(),
                caller_realm: runtime.current_realm,
                caller_global: runtime.global_object,
                caller_frame_global: runtime.current_frame_global,
                caller_module_urls: runtime.current_module_url.clone(),
                caller_frame_source_urls: runtime.current_frame_source_url.clone(),
                caller_eval_template_instances: runtime.current_eval_template_instance.clone(),
                caller_eval_arguments_forbidden: runtime.eval_arguments_forbidden(),
                caller_call_chain_depth: runtime.call_chain.len(),
                caller_call_chain_top: runtime.call_chain.last().map(|site| {
                    (
                        site.function,
                        runtime_ic_bytecode_hash(&site.proto.bytecode),
                    )
                }),
                pending_new_target: runtime.pending_new_target.is_some(),
                ambient_new_target: runtime.current_new_target.is_some(),
                pending_tail_call: runtime.pending_tail_call.is_some(),
                callee_compartment_continuation: matches!(
                    &self.callee,
                    Value::Object(callable)
                        if runtime.compartment_continuation_policy(*callable).is_some()
                ),
                active_compartment_continuation: runtime
                    .active_compartment_continuation_policy()
                    .is_some(),
            })
    }

    pub(super) fn generic_live_target_descriptor(
        &self,
        runtime: &Runtime,
        frame: &Frame<'_>,
    ) -> Option<GenericLiveCallTargetDescriptor> {
        let lifecycle = self.lifecycle_facts(runtime, frame)?;
        if !lifecycle.depth_admitted
            || lifecycle.pending_new_target
            || lifecycle.ambient_new_target
            || lifecycle.pending_tail_call
            || lifecycle.callee_compartment_continuation
            || lifecycle.active_compartment_continuation
        {
            return None;
        }
        let Value::Object(callee) = self.callee else {
            return None;
        };
        let InternalKind::Closure(closure) = &runtime.obj(callee).internal_kind else {
            return None;
        };
        if closure.proto.is_class_constructor
            || closure.proto.is_async
            || closure.proto.is_generator
        {
            return None;
        }
        let proto = closure.proto.proto_rc();
        Some(GenericLiveCallTargetDescriptor {
            callee,
            bytecode_hash: runtime_ic_bytecode_hash(&proto.bytecode),
            proto,
            captures: closure.logical_capture_cells().to_vec(),
            is_arrow: closure.is_arrow,
            creation_realm: closure.creation_realm,
            creation_global: closure.creation_global,
            lifecycle,
        })
    }
}

impl GenericLiveCallTargetDescriptor {

    pub(super) fn plain_formal_argument_bindings(
        &self,
        record: &OrdinaryOpCallPreEffectRecord,
    ) -> Option<Vec<GenericFormalArgumentBinding>> {
        if record.callee != Value::Object(self.callee)
            || self.is_arrow
            || self.proto.rest_param_slot.is_some()
            || self.proto.arguments_slot.is_some()
            || self.proto.self_name_slot.is_some()
        {
            return None;
        }
        let params = usize::from(self.proto.params);
        if params > self.proto.locals.len() {
            return None;
        }
        Some(
            (0..params)
                .map(|slot| {
                    let value = record
                        .arguments
                        .get(slot)
                        .cloned()
                        .unwrap_or(Value::Undefined);
                    let undefined_origin = (slot >= record.arguments.len())
                        .then(|| self.proto.locals[slot].name.as_str())
                        .filter(|name| !name.is_empty())
                        .map(|name| UndefinedOrigin::MissingParameter {
                            parameter: Rc::from(name),
                            at: None,
                        });
                    GenericFormalArgumentBinding {
                        slot,
                        value,
                        undefined_origin,
                    }
                })
                .collect(),
        )
    }

    pub(super) fn still_valid(
        &self,
        runtime: &Runtime,
        frame: &Frame<'_>,
        record: &OrdinaryOpCallPreEffectRecord,
    ) -> bool {
        let Some(lifecycle) = record.lifecycle_facts(runtime, frame) else {
            return false;
        };
        if lifecycle != self.lifecycle {
            return false;
        }
        let Value::Object(callee) = record.callee else {
            return false;
        };
        if callee != self.callee {
            return false;
        }
        let InternalKind::Closure(closure) = &runtime.obj(callee).internal_kind else {
            return false;
        };
        let proto = closure.proto.proto_rc();
        Rc::ptr_eq(&proto, &self.proto)
            && runtime_ic_bytecode_hash(&proto.bytecode) == self.bytecode_hash
            && closure.is_arrow == self.is_arrow
            && closure.creation_realm == self.creation_realm
            && closure.creation_global == self.creation_global
            && closure.logical_capture_cells().len() == self.captures.len()
            && closure
                .logical_capture_cells()
                .iter()
                .zip(&self.captures)
                .all(|(current, captured)| Rc::ptr_eq(current, captured))
    }
}

pub(super) struct RootedOrdinaryOpCallPreEffectRecord {
    pub(super) record: OrdinaryOpCallPreEffectRecord,
    _roots: TemporaryValueRootGuard,
}

pub(super) struct RootedGenericPlainFormalArgumentBindings {
    pub(super) bindings: Vec<GenericFormalArgumentBinding>,
    record: OrdinaryOpCallPreEffectRecord,
    _roots: TemporaryValueRootGuard,
}

impl RootedOrdinaryOpCallPreEffectRecord {

    pub(super) fn into_plain_formal_argument_bindings(
        self,
        descriptor: &GenericLiveCallTargetDescriptor,
        runtime: &Runtime,
        frame: &Frame<'_>,
    ) -> Option<RootedGenericPlainFormalArgumentBindings> {
        if !descriptor.still_valid(runtime, frame, &self.record) {
            return None;
        }
        let bindings = descriptor.plain_formal_argument_bindings(&self.record)?;
        Some(RootedGenericPlainFormalArgumentBindings {
            bindings,
            record: self.record,
            _roots: self._roots,
        })
    }

    pub(super) fn commit_normal(self, frame: &mut Frame<'_>, value: Value) {
        self.record.continuation.commit_normal(frame, value);
    }

    pub(super) fn commit_abrupt(self, frame: &Frame<'_>, error: RuntimeError) -> RuntimeError {
        self.record.continuation.commit_abrupt(frame, error)
    }
}

impl RootedGenericPlainFormalArgumentBindings {

    pub(super) fn still_valid(
        &self,
        descriptor: &GenericLiveCallTargetDescriptor,
        runtime: &Runtime,
        frame: &Frame<'_>,
    ) -> bool {
        descriptor.still_valid(runtime, frame, &self.record)
            && descriptor
                .plain_formal_argument_bindings(&self.record)
                .is_some_and(|current| {
                    current.len() == self.bindings.len()
                        && current.iter().zip(&self.bindings).all(|(current, bound)| {
                            current.slot == bound.slot
                                && current.value == bound.value
                                && undefined_origins_match(
                                    current.undefined_origin.as_ref(),
                                    bound.undefined_origin.as_ref(),
                                )
                        })
                })
    }
}

impl RootedLiveFramePacketTaggedGenericCall {

    pub(super) fn invoke_and_commit(
        self,
        runtime: &mut Runtime,
        frame: &mut Frame<'_>,
        invoke: impl FnOnce(&mut Runtime, &LiveFramePacketCallOperands) -> Result<Value, RuntimeError>,
    ) -> Result<(), RuntimeError> {
        match invoke(runtime, &self.operands) {
            Ok(value) => {
                self.commit_normal(frame, value);
                Ok(())
            }
            Err(error) => Err(self.commit_abrupt(frame, error)),
        }
    }

    pub(super) fn invoke_through_ordinary_call_front_door(
        self,
        runtime: &mut Runtime,
        frame: &mut Frame<'_>,
    ) -> Result<(), RuntimeError> {
        self.invoke_and_commit(runtime, frame, |runtime, operands| {
            runtime.call_function(
                operands.callee.clone(),
                Value::Undefined,
                operands.arguments.clone(),
            )
        })
    }

    pub(super) fn commit_normal(self, frame: &mut Frame<'_>, value: Value) {
        self.continuation.commit_normal(frame, value);
    }

    pub(super) fn commit_abrupt(self, frame: &Frame<'_>, error: RuntimeError) -> RuntimeError {
        self.continuation.commit_abrupt(frame, error)
    }
}

pub(super) fn packet_identity_return_location(
    bytecode: &[u8],
) -> Option<LiveFramePacketValueLocation> {
    let op = op_from_byte(*bytecode.first()?)?;
    let load_len = instruction_len_at(bytecode, 0)?;
    if bytecode.len() < load_len {
        return None;
    }
    let location = match op {
        Op::LoadArg => LiveFramePacketValueLocation::Argument(decode_u16(bytecode, 1)),
        Op::LoadLocal => LiveFramePacketValueLocation::Local(decode_u16(bytecode, 1)),
        Op::LoadUpvalue => LiveFramePacketValueLocation::Upvalue(decode_u16(bytecode, 1)),
        _ => return None,
    };
    let return_pc = load_len;
    if op_from_byte(*bytecode.get(return_pc)?)? != Op::Return {
        return None;
    }
    let end_pc = return_pc.checked_add(instruction_len_at(bytecode, return_pc)?)?;
    if end_pc == bytecode.len() {
        return Some(location);
    }
    if op_from_byte(*bytecode.get(end_pc)?)? != Op::ReturnUndef
        || end_pc.checked_add(instruction_len_at(bytecode, end_pc)?)? != bytecode.len()
    {
        return None;
    }
    Some(location)
}

pub(super) struct LiveFramePacket {
    pub(super) snapshot: FrameSnapshot,
    pub(super) creation_realm: usize,
    pub(super) creation_global: Option<ObjectRef>,
    pub(super) call_site: Option<CallSite>,
    pub(super) eval_arguments_forbidden: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct LiveFrameCommittedCallContinuation {
    site_pc: usize,
    resume_pc: usize,
    operand_stack_len: usize,
}

pub(super) struct TaggedCallablePercentHexStringAdmission {
    pub(super) plan: rusty_js_jit::TaggedCallableUnaryPercentHexStringBodyPlan,
    callee_id: ObjectRef,
    proto: Weak<rusty_js_bytecode::compiler::FunctionProto>,
    witness: Rc<rusty_js_jit::TaggedCallableEntryWitness>,
}

impl TaggedCallablePercentHexStringAdmission {

    pub(super) fn still_valid(&self, runtime: &Runtime, callee: &Value) -> bool {
        if *callee != Value::Object(self.callee_id) {
            return false;
        }
        let Some(expected_proto) = self.proto.upgrade() else {
            return false;
        };
        let InternalKind::Closure(closure) = &runtime.obj(self.callee_id).internal_kind else {
            return false;
        };
        Rc::ptr_eq(&expected_proto, &closure.proto) && self.witness.matches_proto(&closure.proto)
    }
}

pub(super) fn tagged_callable_percent_hex_string_admission(
    runtime: &Runtime,
    callee: &Value,
) -> Option<TaggedCallablePercentHexStringAdmission> {
    let Value::Object(callee_id) = callee else {
        return None;
    };
    let InternalKind::Closure(closure) = &runtime.obj(*callee_id).internal_kind else {
        return None;
    };
    let plan = rusty_js_jit::tagged_callable_unary_percent_hex_string_body_plan(&closure.proto)?;
    let witness = cached_tagged_percent_hex_string_entry(&closure.proto)?;
    Some(TaggedCallablePercentHexStringAdmission {
        plan,
        callee_id: *callee_id,
        proto: Rc::downgrade(&closure.proto),
        witness,
    })
}

pub(super) struct RootedTaggedCallablePercentHexStringCall {
    pub(super) record: RootedOrdinaryOpCallPreEffectRecord,
    _admission: TaggedCallablePercentHexStringAdmission,
}

impl RootedTaggedCallablePercentHexStringCall {

    pub(super) fn invoke_generated(
        &self,
        runtime: &mut Runtime,
    ) -> Option<TaggedCallableEntryOutcome> {
        let input = self.record.record.arguments.first()?.clone();
        let _context = RuntimeInvocationContextGuard::publish(runtime as *mut Runtime as usize);
        let _bridge = TaggedValueCellPercentHexStringBridgeGuard::install();
        invoke_tagged_callable_entry(self._admission.witness.entry, &[input])
    }

    pub(super) fn commit_normal(self, frame: &mut Frame<'_>, value: Value) {
        self.record.commit_normal(frame, value);
    }

    pub(super) fn commit_abrupt(self, frame: &Frame<'_>, error: RuntimeError) -> RuntimeError {
        self.record.commit_abrupt(frame, error)
    }
}

pub(super) fn rooted_tagged_callable_percent_hex_string_call(
    runtime: &mut Runtime,
    admission: TaggedCallablePercentHexStringAdmission,
    record: OrdinaryOpCallPreEffectRecord,
) -> Option<RootedTaggedCallablePercentHexStringCall> {
    if record.argc != 1
        || !matches!(record.arguments.as_slice(), [Value::Number(_)])
        || !admission.still_valid(runtime, &record.callee)
    {
        return None;
    }
    Some(RootedTaggedCallablePercentHexStringCall {
        record: record.root(runtime),
        _admission: admission,
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct TaggedCallableEqualityBodyAdmission {
    pub(super) plan: rusty_js_jit::TaggedCallableEqualityBodyPlan,
    owner_id: rusty_js_gc::ObjectId,
    callee_guard: EntryStablePreloadGuard,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct TaggedCallableEqualityFirstCallLiveCells {
    pub(super) callee: Value,
    pub(super) arguments: [Value; 4],
}

impl TaggedCallableEqualityFirstCallLiveCells {
    pub(super) fn root_values(&self) -> Vec<Value> {
        let mut values = Vec::with_capacity(5);
        values.push(self.callee.clone());
        values.extend(self.arguments.iter().cloned());
        values
    }
}

pub(super) struct RootedTaggedCallableEqualityFirstCall {
    pub(super) live_cells: TaggedCallableEqualityFirstCallLiveCells,
    _roots: TemporaryValueRootGuard,
}

pub(super) struct RootedTaggedCallableEqualityCommittedEdge {
    pub(super) outer_call_index: usize,
    pub(super) continuation: LiveFrameCommittedCallContinuation,
    pub(super) callee: Value,
    pub(super) arguments: Vec<Value>,
    _roots: TemporaryValueRootGuard,
}

impl TaggedCallableEqualityBodyAdmission {

    pub(super) fn still_valid(&self, runtime: &Runtime) -> bool {
        entry_stable_preload_guards_valid(runtime, self.owner_id, &[self.callee_guard])
    }

    fn captured_callee_id(&self) -> rusty_js_gc::ObjectId {
        match self.callee_guard {
            EntryStablePreloadGuard::Callee { callee_id, .. } => callee_id,
            _ => unreachable!("equality admission retains only a captured callee guard"),
        }
    }

    pub(super) fn call_live_cells_match_stage(
        &self,
        runtime: &Runtime,
        frame: &Frame<'_>,
        call_index: usize,
    ) -> &'static str {
        let Some(call) = self.plan.calls.get(call_index).copied() else {
            return "call-index";
        };
        if !self.still_valid(runtime) {
            return "owner-stability";
        }
        if frame.executing_function != Some(self.owner_id) {
            return "owner-identity";
        }
        if frame.pc != call.call_pc.saturating_add(1) {
            return "call-pc";
        }
        if frame.params != 3 {
            return "frame-arity";
        }
        let owner = runtime.obj(self.owner_id);
        let InternalKind::Closure(closure) = &owner.internal_kind else {
            return "owner-closure";
        };
        if frame.bytecode != closure.proto.bytecode.as_slice() {
            return "owner-bytecode";
        }
        let rusty_js_jit::TaggedCallableValueLocation::Upvalue(callee_slot) = call.callee else {
            return "callee-location";
        };
        if frame.upvalues.get(usize::from(callee_slot)).is_none() {
            return "callee-upvalue";
        }
        if frame.operand_stack.len() < usize::from(call.argument_count).saturating_add(1) {
            return "operand-stack";
        }
        for location in call.arguments.iter().copied() {
            match location {
                rusty_js_jit::TaggedCallableValueLocation::Local(slot)
                    if usize::from(slot) >= frame.locals.len() =>
                {
                    return "argument-local"
                }
                rusty_js_jit::TaggedCallableValueLocation::Upvalue(slot)
                    if frame.upvalues.get(usize::from(slot)).is_none() =>
                {
                    return "argument-upvalue";
                }
                _ => {}
            }
        }
        "admitted"
    }

    pub(super) fn call_live_cells(
        &self,
        runtime: &Runtime,
        frame: &Frame<'_>,
        call_index: usize,
    ) -> Option<(Value, Vec<Value>)> {
        let call = *self.plan.calls.get(call_index)?;
        if !self.still_valid(runtime)
            || frame.executing_function != Some(self.owner_id)
            || frame.pc != call.call_pc.checked_add(1)?
            || frame.params != 3
        {
            return None;
        }
        let owner = runtime.obj(self.owner_id);
        let InternalKind::Closure(closure) = &owner.internal_kind else {
            return None;
        };
        if frame.bytecode != closure.proto.bytecode.as_slice() {
            return None;
        }
        let rusty_js_jit::TaggedCallableValueLocation::Upvalue(callee_slot) = call.callee else {
            return None;
        };
        let mut arguments = Vec::with_capacity(usize::from(call.argument_count));
        for location in call
            .arguments
            .iter()
            .take(usize::from(call.argument_count))
            .copied()
        {
            arguments.push(match location {
                rusty_js_jit::TaggedCallableValueLocation::Local(slot) => {
                    frame.read_local(usize::from(slot))
                }
                rusty_js_jit::TaggedCallableValueLocation::Upvalue(slot) => {
                    frame.upvalues.get(usize::from(slot))?.borrow().clone()
                }
            });
        }
        Some((
            frame
                .upvalues
                .get(usize::from(callee_slot))?
                .borrow()
                .clone(),
            arguments,
        ))
    }

    fn committed_call_live_cells(
        &self,
        runtime: &Runtime,
        frame: &Frame<'_>,
        call_index: usize,
    ) -> Option<(Value, Vec<Value>)> {
        let call = *self.plan.calls.get(call_index)?;
        if !self.still_valid(runtime)
            || frame.executing_function != Some(self.owner_id)
            || frame.pc != call.resume_pc
            || frame.params != 3
        {
            return None;
        }
        let owner = runtime.obj(self.owner_id);
        let InternalKind::Closure(closure) = &owner.internal_kind else {
            return None;
        };
        if frame.bytecode != closure.proto.bytecode.as_slice() {
            return None;
        }
        let rusty_js_jit::TaggedCallableValueLocation::Upvalue(callee_slot) = call.callee else {
            return None;
        };
        let mut arguments = Vec::with_capacity(usize::from(call.argument_count));
        for location in call
            .arguments
            .iter()
            .take(usize::from(call.argument_count))
            .copied()
        {
            arguments.push(match location {
                rusty_js_jit::TaggedCallableValueLocation::Local(slot) => {
                    frame.read_local(usize::from(slot))
                }
                rusty_js_jit::TaggedCallableValueLocation::Upvalue(slot) => {
                    frame.upvalues.get(usize::from(slot))?.borrow().clone()
                }
            });
        }
        Some((
            frame
                .upvalues
                .get(usize::from(callee_slot))?
                .borrow()
                .clone(),
            arguments,
        ))
    }

    pub(super) fn call_committed_continuation(
        &self,
        runtime: &Runtime,
        frame: &Frame<'_>,
        call_index: usize,
    ) -> Option<LiveFrameCommittedCallContinuation> {
        let call = *self.plan.calls.get(call_index)?;
        if !self.still_valid(runtime)
            || frame.executing_function != Some(self.owner_id)
            || frame.pc != call.resume_pc
            || frame.params != 3
        {
            return None;
        }
        let owner = runtime.obj(self.owner_id);
        let InternalKind::Closure(closure) = &owner.internal_kind else {
            return None;
        };
        (frame.bytecode == closure.proto.bytecode.as_slice())
            .then(|| LiveFrameCommittedCallContinuation::capture(frame, call.call_pc))
    }

    pub(super) fn first_call_live_cells(
        &self,
        runtime: &Runtime,
        frame: &Frame<'_>,
    ) -> Option<TaggedCallableEqualityFirstCallLiveCells> {
        let (callee, arguments) = self.call_live_cells(runtime, frame, 0)?;
        Some(TaggedCallableEqualityFirstCallLiveCells {
            callee,
            arguments: arguments.try_into().ok()?,
        })
    }

    pub(super) fn rooted_first_call_live_cells(
        &self,
        runtime: &mut Runtime,
        frame: &Frame<'_>,
    ) -> Option<RootedTaggedCallableEqualityFirstCall> {
        if !self.still_valid(runtime) {
            return None;
        }
        let live_cells = self.first_call_live_cells(runtime, frame)?;
        if live_cells.callee != Value::Object(self.captured_callee_id()) {
            return None;
        }
        let roots = runtime.push_temporary_value_roots(&live_cells.root_values());
        Some(RootedTaggedCallableEqualityFirstCall {
            live_cells,
            _roots: roots,
        })
    }

    pub(super) fn first_call_committed_continuation(
        &self,
        runtime: &Runtime,
        frame: &Frame<'_>,
    ) -> Option<LiveFrameCommittedCallContinuation> {
        self.call_committed_continuation(runtime, frame, 0)
    }
}

pub(super) fn tagged_callable_equality_body_admission(
    runtime: &Runtime,
    owner_id: rusty_js_gc::ObjectId,
) -> Option<TaggedCallableEqualityBodyAdmission> {
    let owner = runtime.obj(owner_id);
    let InternalKind::Closure(closure) = &owner.internal_kind else {
        return None;
    };
    let plan = rusty_js_jit::tagged_callable_equality_body_plan(&closure.proto)?;
    if plan
        .calls
        .iter()
        .any(|call| call.callee != rusty_js_jit::TaggedCallableValueLocation::Upvalue(0))
    {
        return None;
    }
    let (_, kind, callee_guard) =
        entry_stable_preload_fact_for_upvalue(runtime, closure, 0, &mut Vec::new())?;
    if !matches!(kind, EntryStablePreloadKind::Callee)
        || !matches!(
            callee_guard,
            EntryStablePreloadGuard::Callee {
                upvalue_slot: 0,
                ..
            }
        )
        || !entry_stable_preload_guards_valid(runtime, owner_id, &[callee_guard])
    {
        return None;
    }
    Some(TaggedCallableEqualityBodyAdmission {
        plan,
        owner_id,
        callee_guard,
    })
}

#[derive(Clone)]
pub(super) struct TaggedCallableUpvalueBranchReturnLiveCells {
    pub(super) plan: rusty_js_jit::TaggedCallableUpvalueBranchReturnPlan,
    owner_id: rusty_js_gc::ObjectId,
    lhs: Value,
    rhs: Value,
    true_cell: crate::value::UpvalueCell,
    false_cell: crate::value::UpvalueCell,
}

pub(super) struct RootedTaggedCallableUpvalueBranchReturn {
    pub(super) selected: Value,
    _roots: TemporaryValueRootGuard,
}

impl TaggedCallableUpvalueBranchReturnLiveCells {

    pub(super) fn strict_eq_result(&self, runtime: &Runtime, frame: &Frame<'_>) -> Option<bool> {
        self.matches_live(runtime, frame)
            .then(|| crate::abstract_ops::is_strictly_equal(&self.lhs, &self.rhs))
    }

    pub(super) fn rooted_selected_capture(
        &self,
        runtime: &mut Runtime,
        frame: &Frame<'_>,
    ) -> Option<RootedTaggedCallableUpvalueBranchReturn> {
        let equal = self.strict_eq_result(runtime, frame)?;
        let (on_true, on_false) = self.live_capture_values(runtime, frame)?;
        let selected = if equal { on_true } else { on_false };
        let _roots = runtime.push_temporary_value_roots(std::slice::from_ref(&selected));
        Some(RootedTaggedCallableUpvalueBranchReturn { selected, _roots })
    }

    pub(super) fn live_capture_values(
        &self,
        runtime: &Runtime,
        frame: &Frame<'_>,
    ) -> Option<(Value, Value)> {
        self.matches_live(runtime, frame).then(|| {
            (
                self.true_cell.borrow().clone(),
                self.false_cell.borrow().clone(),
            )
        })
    }

    pub(super) fn matches_live(&self, runtime: &Runtime, frame: &Frame<'_>) -> bool {
        let Some(current) =
            tagged_callable_upvalue_branch_return_live_cells(runtime, self.owner_id, frame)
        else {
            return false;
        };
        current.plan == self.plan
            && current.lhs == self.lhs
            && current.rhs == self.rhs
            && std::rc::Rc::ptr_eq(&current.true_cell, &self.true_cell)
            && std::rc::Rc::ptr_eq(&current.false_cell, &self.false_cell)
    }
}

pub(super) fn tagged_callable_upvalue_branch_return_live_cells(
    runtime: &Runtime,
    owner_id: rusty_js_gc::ObjectId,
    frame: &Frame<'_>,
) -> Option<TaggedCallableUpvalueBranchReturnLiveCells> {
    let owner = runtime.obj(owner_id);
    let InternalKind::Closure(closure) = &owner.internal_kind else {
        return None;
    };
    let plan = rusty_js_jit::tagged_callable_upvalue_branch_return_plan(&closure.proto)?;
    if frame.executing_function != Some(owner_id)
        || frame.pc != 0
        || frame.params != 2
        || frame.locals.len() != 2
        || frame.bytecode != closure.proto.bytecode.as_slice()
        || frame.upvalues.len() != closure.logical_capture_cells().len()
    {
        return None;
    }
    let true_cell = frame.upvalues.get(usize::from(plan.true_upvalue))?.clone();
    let false_cell = frame.upvalues.get(usize::from(plan.false_upvalue))?.clone();
    if !std::rc::Rc::ptr_eq(
        &true_cell,
        closure.logical_capture_cell(usize::from(plan.true_upvalue))?,
    ) || !std::rc::Rc::ptr_eq(
        &false_cell,
        closure.logical_capture_cell(usize::from(plan.false_upvalue))?,
    ) {
        return None;
    }
    Some(TaggedCallableUpvalueBranchReturnLiveCells {
        plan,
        owner_id,
        lhs: frame.read_local(usize::from(plan.lhs_local)),
        rhs: frame.read_local(usize::from(plan.rhs_local)),
        true_cell,
        false_cell,
    })
}

pub(super) fn trace_tagged_callable_equality_edge_refusal(runtime: &Runtime, frame: &Frame<'_>) {
    if !super::runtime_env::runtime_env_truthy("CRUFT_THP_EQUALITY_EDGE_REFUSAL_WITNESS") {
        return;
    }
    let Some(owner_id) = frame.executing_function else {
        return;
    };
    let Some(admission) = tagged_callable_equality_body_admission(runtime, owner_id) else {
        return;
    };
    let Some((call_index, _)) = admission
        .plan
        .calls
        .iter()
        .enumerate()
        .find(|(_, call)| frame.pc == call.call_pc.saturating_add(1))
    else {
        return;
    };
    static ROWS: AtomicUsize = AtomicUsize::new(0);
    let row = ROWS.fetch_add(1, Ordering::Relaxed) + 1;
    if row <= 8 || row.is_power_of_two() {
        let target_shape = admission
            .call_live_cells(runtime, frame, call_index)
            .and_then(|(callee, _)| match callee {
                Value::Object(id) => match &runtime.obj(id).internal_kind {
                    InternalKind::Closure(closure) => Some((
                        closure.proto.bytecode.len(),
                        closure.proto.params,
                        closure.proto.upvalues.len(),
                        rusty_js_jit::tagged_callable_multicall_branch_body_plan(&closure.proto)
                            .is_some(),
                    )),
                    _ => None,
                },
                _ => None,
            });
        eprintln!(
            "[thp-equality-edge-refusal] row={row} call_index={call_index} pc={} stack_len={} stage={} target_bytecode_len={} target_params={} target_upvalues={} target_multicall={} execute=false",
            frame.pc,
            frame.operand_stack.len(),
            admission.call_live_cells_match_stage(runtime, frame, call_index),
            target_shape.map_or(0, |shape| shape.0),
            target_shape.map_or(0, |shape| shape.1),
            target_shape.map_or(0, |shape| shape.2),
            target_shape.is_some_and(|shape| shape.3),
        );
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct TaggedCallableSelectedCalleeMulticallFrameRecord {
    pub(super) plan: rusty_js_jit::TaggedCallableMulticallBranchBodyPlan,
    selected_callee_id: rusty_js_gc::ObjectId,
    equality_admission: TaggedCallableEqualityBodyAdmission,
    outer_call_index: usize,
}

#[derive(Debug, Clone)]
pub(super) struct TaggedCallableSelectedCalleeContextCarrier {
    pub(super) selected_callee_id: rusty_js_gc::ObjectId,
    pub(super) creation_realm: usize,
    pub(super) creation_global: Option<ObjectRef>,
    pub(super) snapshot: FrameSnapshot,
}

#[derive(Debug, Clone)]
pub(super) struct TaggedCallableSelectedCalleeActivation {
    pub(super) selected_callee_id: rusty_js_gc::ObjectId,
    pub(super) creation_realm: usize,
    pub(super) creation_global: Option<ObjectRef>,
    pub(super) this_value: Value,
    pub(super) locals: [Value; 5],
    pub(super) omitted_formal_slot: u16,

    pub(super) omitted_formal_origin: UndefinedOrigin,

    pub(super) private_home: Option<ObjectRef>,
    pub(super) upvalues: Vec<crate::value::UpvalueCell>,
    pub(super) captured_bindings: Vec<crate::value::CapturedBinding>,
}

fn matches_omitted_formal_origin(
    slot_origins: &[Option<UndefinedOrigin>],
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> bool {
    matches!(
        slot_origins,
        [None, None, None, None, Some(UndefinedOrigin::MissingParameter { parameter, at: None })]
            if parameter.as_ref() == proto.locals[4].name
    )
}

fn ordinary_private_home(runtime: &Runtime, this_value: &Value) -> Option<ObjectRef> {
    match this_value {
        Value::Object(id) if runtime.obj(*id).has_private_names() => Some(*id),
        _ => None,
    }
}

#[derive(Clone)]
pub(super) struct TaggedCallableSelectedCalleeDynamicExtent {
    pub(super) creation_realm: usize,
    pub(super) creation_global: Option<ObjectRef>,
    pub(super) call_site: CallSite,
    pub(super) eval_arguments_forbidden: bool,
    pub(super) module_url: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct TaggedCallableSelectedCalleeInstalledBodyRegion {
    pub(super) record: TaggedCallableSelectedCalleeMulticallFrameRecord,
    pub(super) operand_stack_prefix_len: usize,
}

#[derive(Clone, Debug)]
pub(super) struct TaggedCallableSelectedCalleeCapturePrivateHomeCarrier {
    pub(super) record: TaggedCallableSelectedCalleeMulticallFrameRecord,
    captured_bindings: Vec<crate::value::CapturedBinding>,
    private_home: Option<ObjectRef>,
}

pub(super) struct RootedTaggedCallableSelectedCalleeCapturePrivateHomeCarrier {
    pub(super) carrier: TaggedCallableSelectedCalleeCapturePrivateHomeCarrier,
    _roots: TemporaryValueRootGuard,
}

#[derive(Clone, Copy)]
struct TaggedCallableSelectedCalleeProvenanceScope {
    record: TaggedCallableSelectedCalleeMulticallFrameRecord,
    continuation: LiveFrameCommittedCallContinuation,
}

pub(super) struct TaggedCallableSelectedCalleeProvenanceGuard;

impl Drop for TaggedCallableSelectedCalleeProvenanceGuard {
    fn drop(&mut self) {
        TAGGED_SELECTED_CALLEE_PROVENANCE.with(|records| {
            let popped = records.borrow_mut().pop();
            debug_assert!(popped.is_some(), "selected-callee provenance underflow");
        });
    }
}

pub(super) fn push_tagged_callable_selected_callee_provenance(
    record: TaggedCallableSelectedCalleeMulticallFrameRecord,
    continuation: LiveFrameCommittedCallContinuation,
) -> TaggedCallableSelectedCalleeProvenanceGuard {
    TAGGED_SELECTED_CALLEE_PROVENANCE.with(|records| {
        records
            .borrow_mut()
            .push(TaggedCallableSelectedCalleeProvenanceScope {
                record,
                continuation,
            });
    });
    TaggedCallableSelectedCalleeProvenanceGuard
}

pub(super) fn current_tagged_callable_selected_callee_provenance(
) -> Option<TaggedCallableSelectedCalleeMulticallFrameRecord> {
    TAGGED_SELECTED_CALLEE_PROVENANCE
        .with(|records| records.borrow().last().map(|scope| scope.record))
}

pub(super) fn current_tagged_callable_selected_callee_continuation(
) -> Option<LiveFrameCommittedCallContinuation> {
    TAGGED_SELECTED_CALLEE_PROVENANCE
        .with(|records| records.borrow().last().map(|scope| scope.continuation))
}

pub(super) fn current_tagged_callable_selected_callee_frame_record(
    runtime: &Runtime,
    frame: &Frame<'_>,
) -> Option<TaggedCallableSelectedCalleeMulticallFrameRecord> {
    let record = current_tagged_callable_selected_callee_provenance()?;
    record.unary_edge_live_cells(runtime, frame)?;
    Some(record)
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct TaggedCallableSelectedCalleePrimitivePrefixFallbackDescriptor {
    pub(super) record: TaggedCallableSelectedCalleeMulticallFrameRecord,
    pub(super) outer_call_pc: usize,
    pub(super) outer_resume_pc: usize,
    pub(super) fallback_call_pc: usize,
    pub(super) fallback_resume_pc: usize,
    pub(super) fallback: Value,
    pub(super) input: Value,
    pub(super) operand_stack_prefix_len: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct TaggedCallableSelectedCalleeBoxedInstanceofFallbackDescriptor {
    pub(super) fallback: TaggedCallableSelectedCalleePrimitivePrefixFallbackDescriptor,
    pub(super) instanceof_pcs: [usize; 5],
    pub(super) return_pc: usize,
}

pub(super) fn current_tagged_callable_selected_callee_primitive_prefix_fallback_descriptor(
    runtime: &Runtime,
    frame: &Frame<'_>,
) -> Option<TaggedCallableSelectedCalleePrimitivePrefixFallbackDescriptor> {
    let record = current_tagged_callable_selected_callee_frame_record(runtime, frame)?;
    let entry = record.unary_edge_table_entry(runtime, frame)?;
    if entry.target != TaggedCallableSelectedCalleeUnaryTargetKind::PrimitivePrefix
        || matches!(
            runtime.type_of_value(&entry.argument),
            "string" | "number" | "bigint" | "boolean" | "symbol"
        )
    {
        return None;
    }
    let fallback = entry.fallback.clone()?;
    let Value::Object(target_id) = &entry.callee else {
        return None;
    };
    let target = runtime.obj(*target_id);
    let InternalKind::Closure(closure) = &target.internal_kind else {
        return None;
    };
    let plan = rusty_js_jit::tagged_callable_primitive_prefix_call_body_plan(&closure.proto)?;
    let capture_private_home =
        current_tagged_callable_selected_callee_capture_private_home_carrier(runtime, frame)?;
    let extent = record.installed_child_dynamic_extent(runtime, frame, &capture_private_home)?;
    if runtime.current_realm != extent.creation_realm
        || runtime.global_object != extent.creation_global
        || runtime.current_frame_global != extent.creation_global
        || !runtime.call_chain.last().is_some_and(|site| {
            site.function == extent.call_site.function
                && std::rc::Rc::ptr_eq(&site.proto, &extent.call_site.proto)
        })
        || runtime.eval_arguments_forbidden() != extent.eval_arguments_forbidden
        || runtime.current_module_url.last() != extent.module_url.as_ref()
    {
        return None;
    }
    Some(
        TaggedCallableSelectedCalleePrimitivePrefixFallbackDescriptor {
            record,
            outer_call_pc: entry.call_pc,
            outer_resume_pc: entry.resume_pc,
            fallback_call_pc: plan.fallback_call_pc,
            fallback_resume_pc: plan.fallback_resume_pc,
            fallback,
            input: entry.argument,
            operand_stack_prefix_len: entry.operand_stack_prefix_len,
        },
    )
}

pub(super) fn current_tagged_callable_selected_callee_boxed_instanceof_fallback_descriptor(
    runtime: &Runtime,
    frame: &Frame<'_>,
) -> Option<TaggedCallableSelectedCalleeBoxedInstanceofFallbackDescriptor> {
    let fallback = current_tagged_callable_selected_callee_primitive_prefix_fallback_descriptor(
        runtime, frame,
    )?;
    let Value::Object(fallback_id) = &fallback.fallback else {
        return None;
    };
    let InternalKind::Closure(closure) = &runtime.obj(*fallback_id).internal_kind else {
        return None;
    };
    let plan = rusty_js_jit::tagged_callable_boxed_instanceof_body_plan(&closure.proto)?;
    if closure.creation_realm != runtime.current_realm
        || closure.creation_global != runtime.global_object
    {
        return None;
    }
    Some(
        TaggedCallableSelectedCalleeBoxedInstanceofFallbackDescriptor {
            fallback,
            instanceof_pcs: plan.instanceof_pcs,
            return_pc: plan.return_pc,
        },
    )
}

pub(super) fn current_tagged_callable_selected_callee_installed_body_region(
    runtime: &Runtime,
    frame: &Frame<'_>,
) -> Option<TaggedCallableSelectedCalleeInstalledBodyRegion> {
    let record = current_tagged_callable_selected_callee_frame_record(runtime, frame)?;
    let capture_private_home =
        current_tagged_callable_selected_callee_capture_private_home_carrier(runtime, frame)?;
    let extent = record.installed_child_dynamic_extent(runtime, frame, &capture_private_home)?;
    let live = record.first_unary_live_cells(runtime, frame)?;
    let operand_stack_prefix_len = frame.operand_stack.len().checked_sub(2)?;
    if frame.operand_stack.get(operand_stack_prefix_len) != Some(&live.callee)
        || frame.operand_stack.get(operand_stack_prefix_len + 1) != Some(&live.argument)
        || runtime.current_realm != extent.creation_realm
        || runtime.global_object != extent.creation_global
        || runtime.current_frame_global != extent.creation_global
        || !runtime.call_chain.last().is_some_and(|site| {
            site.function == extent.call_site.function
                && std::rc::Rc::ptr_eq(&site.proto, &extent.call_site.proto)
        })
        || runtime.eval_arguments_forbidden() != extent.eval_arguments_forbidden
        || runtime.current_module_url.last() != extent.module_url.as_ref()
    {
        return None;
    }
    Some(TaggedCallableSelectedCalleeInstalledBodyRegion {
        record,
        operand_stack_prefix_len,
    })
}

pub(super) fn current_tagged_callable_selected_callee_capture_private_home_carrier(
    runtime: &Runtime,
    frame: &Frame<'_>,
) -> Option<TaggedCallableSelectedCalleeCapturePrivateHomeCarrier> {
    let record = current_tagged_callable_selected_callee_frame_record(runtime, frame)?;
    let selected = runtime.obj(record.selected_callee_id);
    let InternalKind::Closure(closure) = &selected.internal_kind else {
        return None;
    };
    let expected_this = if closure.proto.strict {
        Value::Undefined
    } else {
        closure
            .creation_global
            .map(Value::Object)
            .unwrap_or_else(|| runtime.global_get("globalThis"))
    };
    if frame.this_value != expected_this
        || frame.private_home != ordinary_private_home(runtime, &expected_this)
        || frame.captured_bindings.len() != closure.captured_bindings.len()
        || !frame
            .captured_bindings
            .iter()
            .zip(&closure.captured_bindings)
            .all(|(frame_binding, closure_binding)| {
                captured_binding_identity_matches(frame_binding, closure_binding)
            })
    {
        return None;
    }
    Some(TaggedCallableSelectedCalleeCapturePrivateHomeCarrier {
        record,
        captured_bindings: frame.captured_bindings.clone(),
        private_home: frame.private_home,
    })
}

impl TaggedCallableSelectedCalleeCapturePrivateHomeCarrier {

    pub(super) fn root(
        self,
        runtime: &mut Runtime,
    ) -> RootedTaggedCallableSelectedCalleeCapturePrivateHomeCarrier {
        let mut values = Vec::new();
        for binding in &self.captured_bindings {
            use crate::value::CapturedBinding;
            match binding {
                CapturedBinding::Cell(cell)
                | CapturedBinding::EvalVarShadow { cell, .. }
                | CapturedBinding::ImmutableSelfName { cell, .. } => {
                    values.push(cell.borrow().clone());
                }
                CapturedBinding::GlobalObject { .. } | CapturedBinding::ScriptGlobalVar { .. } => {}
            }
        }
        if let Some(private_home) = self.private_home {
            values.push(Value::Object(private_home));
        }
        let roots = runtime.push_temporary_value_roots(&values);
        RootedTaggedCallableSelectedCalleeCapturePrivateHomeCarrier {
            carrier: self,
            _roots: roots,
        }
    }
}

pub(super) fn current_tagged_callable_selected_callee_ordinary_entry_matches(
    runtime: &Runtime,
    child_callee_id: rusty_js_gc::ObjectId,
    frame: &Frame<'_>,
    args: &[Value],
) -> bool {
    current_tagged_callable_selected_callee_provenance().is_some_and(|record| {
        record.matches_ordinary_child_entry(runtime, child_callee_id, frame, args)
    })
}

pub(super) fn current_tagged_callable_selected_callee_ordinary_entry_context(
    runtime: &Runtime,
    child_callee_id: rusty_js_gc::ObjectId,
    frame: &Frame<'_>,
    args: &[Value],
) -> Option<TaggedCallableSelectedCalleeContextCarrier> {
    current_tagged_callable_selected_callee_provenance()?.ordinary_child_entry_context(
        runtime,
        child_callee_id,
        frame,
        args,
    )
}

pub(super) fn current_tagged_callable_selected_callee_is_target(
    child_callee_id: rusty_js_gc::ObjectId,
) -> bool {
    current_tagged_callable_selected_callee_provenance()
        .is_some_and(|record| record.selected_callee_id == child_callee_id)
}

pub(super) fn current_tagged_callable_selected_callee_ordinary_entry_match_stage(
    runtime: &Runtime,
    child_callee_id: rusty_js_gc::ObjectId,
    frame: &Frame<'_>,
    args: &[Value],
) -> &'static str {
    current_tagged_callable_selected_callee_provenance()
        .map(|record| {
            record.ordinary_child_entry_match_stage(runtime, child_callee_id, frame, args)
        })
        .unwrap_or("no-provenance")
}

pub(super) fn trace_tagged_callable_selected_callee_child_edge(
    runtime: &Runtime,
    frame: &Frame<'_>,
) {
    if !super::runtime_env::runtime_env_truthy("CRUFT_THP_SELECTED_CHILD_EDGE_WITNESS") {
        return;
    }
    let Some(record) = current_tagged_callable_selected_callee_provenance() else {
        return;
    };
    if frame.executing_function != Some(record.selected_callee_id) {
        return;
    }
    let unary_index = record
        .plan
        .unary_calls
        .iter()
        .position(|call| frame.pc == call.call_pc.saturating_add(1));
    let terminal = frame.pc == record.plan.terminal_call_pc.saturating_add(1);
    let (edge, callee, expected_argc) = if unary_index.is_some() {
        ("unary", frame.read_local(2), 1_usize)
    } else if terminal {
        let rusty_js_jit::TaggedCallableValueLocation::Upvalue(slot) = record.plan.terminal_callee
        else {
            return;
        };
        let Some(callee) = frame
            .upvalues
            .get(usize::from(slot))
            .map(|cell| cell.borrow().clone())
        else {
            return;
        };
        ("terminal", callee, 4_usize)
    } else {
        return;
    };
    let target_shape = match callee {
        Value::Object(id) => match &runtime.obj(id).internal_kind {
            InternalKind::Closure(closure) => Some((
                closure.proto.bytecode.len(),
                closure.proto.params,
                closure.proto.upvalues.len(),
                rusty_js_jit::tagged_callable_nullish_predicate_body_plan(&closure.proto).is_some(),
                rusty_js_jit::tagged_callable_primitive_prefix_call_body_plan(&closure.proto)
                    .is_some(),
                rusty_js_jit::tagged_callable_object_like_predicate_body_plan(&closure.proto)
                    .is_some(),
            )),
            _ => None,
        },
        _ => None,
    };
    let installed_region_prefix =
        current_tagged_callable_selected_callee_installed_body_region(runtime, frame)
            .map(|region| region.operand_stack_prefix_len);
    let capture_private_home_carrier =
        current_tagged_callable_selected_callee_capture_private_home_carrier(runtime, frame);
    let installed_context = record.child_context_carrier(runtime, frame);
    let installed_extent = installed_context
        .as_ref()
        .and_then(|context| record.child_dynamic_extent(runtime, context));
    let installed_live = record.first_unary_live_cells(runtime, frame);
    let table_entry = record.unary_edge_table_entry(runtime, frame);
    let primitive_prefix_fallback =
        current_tagged_callable_selected_callee_primitive_prefix_fallback_descriptor(
            runtime, frame,
        );
    let boxed_instanceof_fallback =
        current_tagged_callable_selected_callee_boxed_instanceof_fallback_descriptor(
            runtime, frame,
        );
    let installed_stack_matches = installed_live.as_ref().is_some_and(|live| {
        let prefix = frame.operand_stack.len().saturating_sub(2);
        frame.operand_stack.len() >= 2
            && frame.operand_stack.get(prefix) == Some(&live.callee)
            && frame.operand_stack.get(prefix + 1) == Some(&live.argument)
    });
    let installed_runtime_matches = installed_extent.as_ref().is_some_and(|extent| {
        runtime.current_realm == extent.creation_realm
            && runtime.global_object == extent.creation_global
            && runtime.current_frame_global == extent.creation_global
            && runtime.call_chain.last().is_some_and(|site| {
                site.function == extent.call_site.function
                    && std::rc::Rc::ptr_eq(&site.proto, &extent.call_site.proto)
            })
            && runtime.eval_arguments_forbidden() == extent.eval_arguments_forbidden
            && runtime.current_module_url.last() == extent.module_url.as_ref()
    });
    static ROWS: AtomicUsize = AtomicUsize::new(0);
    let row = ROWS.fetch_add(1, Ordering::Relaxed) + 1;
    let shape_key = (
        edge == "terminal",
        target_shape.map_or(0, |shape| shape.0),
        target_shape.map_or(0, |shape| shape.1),
        target_shape.map_or(0, |shape| shape.2),
        target_shape.is_some_and(|shape| shape.3),
        target_shape.is_some_and(|shape| shape.4),
        target_shape.is_some_and(|shape| shape.5),
    );
    let (shape_count, distinct_shapes, top_shapes) =
        TAGGED_SELECTED_CHILD_EDGE_SHAPES.with(|shapes| {
            let mut shapes = shapes.borrow_mut();
            let count = {
                let count = shapes.entry(shape_key).or_insert(0);
                *count += 1;
                *count
            };
            if row <= 8 || row.is_power_of_two() {
                let mut ranked = shapes.iter().collect::<Vec<_>>();
                ranked.sort_by(|(left_shape, left_count), (right_shape, right_count)| {
                    right_count
                        .cmp(left_count)
                        .then_with(|| left_shape.cmp(right_shape))
                });
                let top = ranked
                    .into_iter()
                    .take(4)
                    .map(|(shape, count)| {
                        format!(
                            "{}:{}:{}:{}:{}:{}:{}={count}",
                            if shape.0 { "terminal" } else { "unary" },
                            shape.1,
                            shape.2,
                            shape.3,
                            shape.4,
                            shape.5,
                            shape.6
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(",");
                (count, shapes.len(), top)
            } else {
                (count, shapes.len(), String::new())
            }
        });
    if row <= 8 || row.is_power_of_two() {
        eprintln!(
            "[thp-selected-child-edge] row={row} edge={edge} unary_index={} pc={} stack_len={} installed_region_prefix={} capture_private_home_carrier={} installed_context={} installed_extent={} installed_live={} installed_stack_matches={} installed_runtime_matches={} primitive_prefix_fallback={} fallback_outer_pc={} fallback_outer_resume_pc={} fallback_call_pc={} fallback_resume_pc={} fallback_stack_prefix={} boxed_instanceof_fallback={} boxed_instanceof_count={} boxed_instanceof_return_pc={} frame_this_cell={} frame_captured_bindings={} frame_with_env={} frame_private_home={} frame_import_meta={} frame_try_depth={} frame_eval_global={} expected_argc={expected_argc} owner_valid={} target_bytecode_len={} target_params={} target_upvalues={} target_nullish={} target_primitive_prefix={} target_object_like={} table_target={:?} table_edge_index={} table_resume_pc={} table_stack_prefix={} table_retains_downstream_call={} shape_count={shape_count} distinct_shapes={distinct_shapes} top_shapes={top_shapes} execute=false",
            unary_index.map_or(usize::MAX, |index| index),
            frame.pc,
            frame.operand_stack.len(),
            installed_region_prefix.map_or(usize::MAX, |prefix| prefix),
            capture_private_home_carrier.is_some(),
            installed_context.is_some(),
            installed_extent.is_some(),
            installed_live.is_some(),
            installed_stack_matches,
            installed_runtime_matches,
            primitive_prefix_fallback.is_some(),
            primitive_prefix_fallback.as_ref().map_or(usize::MAX, |descriptor| descriptor.outer_call_pc),
            primitive_prefix_fallback.as_ref().map_or(usize::MAX, |descriptor| descriptor.outer_resume_pc),
            primitive_prefix_fallback.as_ref().map_or(usize::MAX, |descriptor| descriptor.fallback_call_pc),
            primitive_prefix_fallback.as_ref().map_or(usize::MAX, |descriptor| descriptor.fallback_resume_pc),
            primitive_prefix_fallback.as_ref().map_or(usize::MAX, |descriptor| descriptor.operand_stack_prefix_len),
            boxed_instanceof_fallback.is_some(),
            boxed_instanceof_fallback.as_ref().map_or(0, |descriptor| descriptor.instanceof_pcs.len()),
            boxed_instanceof_fallback.as_ref().map_or(usize::MAX, |descriptor| descriptor.return_pc),
            frame.this_cell.is_some(),
            frame.captured_bindings.len(),
            frame.with_env_stack.len(),
            frame.private_home.is_some(),
            frame.import_meta.is_some(),
            frame.try_stack.len(),
            frame.eval_var_env_is_global,
            record.still_valid(runtime),
            target_shape.map_or(0, |shape| shape.0),
            target_shape.map_or(0, |shape| shape.1),
            target_shape.map_or(0, |shape| shape.2),
            target_shape.is_some_and(|shape| shape.3),
            target_shape.is_some_and(|shape| shape.4),
            target_shape.is_some_and(|shape| shape.5),
            table_entry.as_ref().map(|entry| entry.target),
            table_entry.as_ref().map_or(usize::MAX, |entry| entry.edge_index),
            table_entry.as_ref().map_or(usize::MAX, |entry| entry.resume_pc),
            table_entry
                .as_ref()
                .map_or(usize::MAX, |entry| entry.operand_stack_prefix_len),
            table_entry
                .as_ref()
                .is_some_and(TaggedCallableSelectedCalleeUnaryEdgeTableEntry::retains_downstream_call),
        );
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct TaggedCallableSelectedCalleeFirstUnaryLiveCells {
    pub(super) callee: Value,
    pub(super) argument: Value,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TaggedCallableSelectedCalleeUnaryTargetKind {
    Nullish,
    PrimitivePrefix,
    ObjectLike,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct TaggedCallableSelectedCalleeUnaryEdgeTableEntry {
    pub(super) target: TaggedCallableSelectedCalleeUnaryTargetKind,
    pub(super) edge_index: usize,
    pub(super) call_pc: usize,
    pub(super) resume_pc: usize,
    pub(super) callee: Value,
    pub(super) argument: Value,
    pub(super) operand_stack_prefix_len: usize,
    pub(super) fallback: Option<Value>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct TaggedCallableSelectedCalleeUnaryEdgePreparedEntry {
    entry: TaggedCallableSelectedCalleeUnaryEdgeTableEntry,
}

pub(super) struct TaggedCallableSelectedCalleeUnaryEdgeCommittedContinuation {
    target: TaggedCallableSelectedCalleeUnaryTargetKind,
    continuation: LiveFrameCommittedCallContinuation,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct TaggedCallableSelectedCalleeNullishPredicateAdmission {
    pub(super) plan: rusty_js_jit::TaggedCallableNullishPredicateBodyPlan,
    predicate: Value,
    input: Value,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct TaggedCallableSelectedCalleeObjectLikePredicateAdmission {
    pub(super) plan: rusty_js_jit::TaggedCallableObjectLikePredicateBodyPlan,
    predicate: Value,
    input: Value,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct TaggedCallableSelectedCalleePrimitivePrefixCallAdmission {
    pub(super) plan: rusty_js_jit::TaggedCallablePrimitivePrefixCallBodyPlan,
    target: Value,
    input: Value,
    fallback: Value,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TaggedCallablePrimitivePrefixOutcome {
    ReturnTrue,
    Fallback,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct TaggedCallablePrimitivePrefixPreparedReturn {
    target: Value,
    input: Value,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct TaggedCallableSelectedCalleeUnaryBranchSequenceLiveCells {
    pub(super) predicate: Value,
    pub(super) first_input: Value,
    pub(super) second_input: Value,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum TaggedCallableSelectedCalleeUnaryBranchSequenceOutcome {
    Return(Value),
    TerminalCall {
        callee: Value,
        arguments: [Value; 4],
    },
}

pub(super) struct RootedTaggedCallableSelectedCalleeParentTerminalCall {
    pub(super) callee: Value,
    pub(super) arguments: [Value; 4],
    _continuation: LiveFrameCommittedCallContinuation,
    _roots: TemporaryValueRootGuard,
}

fn captured_binding_identity_matches(
    frame_binding: &crate::value::CapturedBinding,
    closure_binding: &crate::value::CapturedBinding,
) -> bool {
    use crate::value::CapturedBinding;

    match (frame_binding, closure_binding) {
        (CapturedBinding::Cell(frame), CapturedBinding::Cell(closure)) => {
            std::rc::Rc::ptr_eq(frame, closure)
        }
        (
            CapturedBinding::GlobalObject { name: frame },
            CapturedBinding::GlobalObject { name: closure },
        )
        | (
            CapturedBinding::ScriptGlobalVar { name: frame },
            CapturedBinding::ScriptGlobalVar { name: closure },
        ) => frame == closure,
        (
            CapturedBinding::EvalVarShadow {
                name: frame_name,
                cell: frame_cell,
            },
            CapturedBinding::EvalVarShadow {
                name: closure_name,
                cell: closure_cell,
            },
        )
        | (
            CapturedBinding::ImmutableSelfName {
                name: frame_name,
                cell: frame_cell,
            },
            CapturedBinding::ImmutableSelfName {
                name: closure_name,
                cell: closure_cell,
            },
        ) => frame_name == closure_name && std::rc::Rc::ptr_eq(frame_cell, closure_cell),
        _ => false,
    }
}

impl TaggedCallableSelectedCalleeUnaryBranchSequenceOutcome {
    pub(super) fn root_values(&self) -> Vec<Value> {
        match self {
            Self::Return(value) => vec![value.clone()],
            Self::TerminalCall { callee, arguments } => {
                let mut values = Vec::with_capacity(5);
                values.push(callee.clone());
                values.extend(arguments.iter().cloned());
                values
            }
        }
    }
}

impl TaggedCallableSelectedCalleeUnaryBranchSequenceLiveCells {
    pub(super) fn root_values(&self) -> [Value; 3] {
        [
            self.predicate.clone(),
            self.first_input.clone(),
            self.second_input.clone(),
        ]
    }
}

impl TaggedCallableSelectedCalleeNullishPredicateAdmission {

    pub(super) fn evaluate(&self) -> bool {
        matches!(self.input, Value::Undefined | Value::Null)
    }

    pub(super) fn root_values(&self) -> [Value; 2] {
        [self.predicate.clone(), self.input.clone()]
    }
}

impl TaggedCallableSelectedCalleeObjectLikePredicateAdmission {

    pub(super) fn evaluate(&self, runtime: &Runtime) -> bool {
        matches!(runtime.type_of_value(&self.input), "object" | "function")
    }

    pub(super) fn root_values(&self) -> [Value; 2] {
        [self.predicate.clone(), self.input.clone()]
    }
}

impl TaggedCallableSelectedCalleePrimitivePrefixCallAdmission {

    pub(super) fn outcome(&self, runtime: &Runtime) -> TaggedCallablePrimitivePrefixOutcome {
        if matches!(
            runtime.type_of_value(&self.input),
            "string" | "number" | "bigint" | "boolean" | "symbol"
        ) {
            TaggedCallablePrimitivePrefixOutcome::ReturnTrue
        } else {
            TaggedCallablePrimitivePrefixOutcome::Fallback
        }
    }

    pub(super) fn root_values(&self) -> [Value; 3] {
        [
            self.target.clone(),
            self.input.clone(),
            self.fallback.clone(),
        ]
    }

    pub(super) fn prepare_return(
        &self,
        runtime: &Runtime,
    ) -> Option<TaggedCallablePrimitivePrefixPreparedReturn> {
        (self.outcome(runtime) == TaggedCallablePrimitivePrefixOutcome::ReturnTrue).then(|| {
            TaggedCallablePrimitivePrefixPreparedReturn {
                target: self.target.clone(),
                input: self.input.clone(),
            }
        })
    }
}

impl TaggedCallablePrimitivePrefixPreparedReturn {

    pub(super) fn matches_post_prelude(&self, callee: &Value, args: &[Value]) -> bool {
        *callee == self.target && args == std::slice::from_ref(&self.input)
    }
}

pub(super) struct TaggedCallableSelectedCalleeFirstUnaryCommittedContinuation {
    continuation: LiveFrameCommittedCallContinuation,
}

impl TaggedCallableSelectedCalleeFirstUnaryCommittedContinuation {
    pub(super) fn commit_normal(self, frame: &mut Frame<'_>, value: Value) {
        self.continuation.commit_normal(frame, value);
    }

    pub(super) fn commit_abrupt(self, frame: &Frame<'_>, error: RuntimeError) -> RuntimeError {
        self.continuation.commit_abrupt(frame, error)
    }
}

pub(super) struct TaggedCallableSelectedCalleeFinalReturnContinuation {
    return_pc: usize,
    operand_stack_prefix_len: usize,
}

impl TaggedCallableSelectedCalleeFinalReturnContinuation {

    pub(super) fn commit(self, frame: &mut Frame<'_>, value: Value) {
        debug_assert_eq!(frame.operand_stack.len(), self.operand_stack_prefix_len + 2);
        frame.operand_stack.truncate(self.operand_stack_prefix_len);
        frame.push(value);
        frame.pc = self.return_pc;
    }
}

pub(super) struct TaggedCallableSelectedCalleeTerminalCallContinuation {
    call_pc: usize,
    operand_stack_prefix_len: usize,
}

impl TaggedCallableSelectedCalleeTerminalCallContinuation {
    pub(super) fn commit(self, frame: &mut Frame<'_>, callee: Value, arguments: [Value; 4]) {
        debug_assert_eq!(frame.operand_stack.len(), self.operand_stack_prefix_len + 2);
        frame.operand_stack.truncate(self.operand_stack_prefix_len);
        frame.push(callee);
        for argument in arguments {
            frame.push(argument);
        }
        frame.pc = self.call_pc;
    }
}

impl TaggedCallableSelectedCalleeFirstUnaryLiveCells {
    pub(super) fn root_values(&self) -> [Value; 2] {
        [self.callee.clone(), self.argument.clone()]
    }
}

impl TaggedCallableSelectedCalleeUnaryEdgeTableEntry {

    pub(super) fn pure_total_result(&self, runtime: &Runtime) -> Option<bool> {
        match self.target {
            TaggedCallableSelectedCalleeUnaryTargetKind::Nullish => {
                Some(matches!(self.argument, Value::Undefined | Value::Null))
            }
            TaggedCallableSelectedCalleeUnaryTargetKind::ObjectLike => Some(matches!(
                runtime.type_of_value(&self.argument),
                "object" | "function"
            )),
            TaggedCallableSelectedCalleeUnaryTargetKind::PrimitivePrefix => None,
        }
    }

    pub(super) fn retains_downstream_call(&self) -> bool {
        self.fallback.is_some()
    }

    pub(super) fn root_values(&self) -> Vec<Value> {
        let mut values = vec![self.callee.clone(), self.argument.clone()];
        if let Some(fallback) = &self.fallback {
            values.push(fallback.clone());
        }
        values
    }

    pub(super) fn matches_live(
        &self,
        record: &TaggedCallableSelectedCalleeMulticallFrameRecord,
        runtime: &Runtime,
        frame: &Frame<'_>,
    ) -> bool {
        record
            .unary_edge_table_entry(runtime, frame)
            .is_some_and(|entry| entry == *self)
    }

    pub(super) fn into_prepared(self) -> TaggedCallableSelectedCalleeUnaryEdgePreparedEntry {
        TaggedCallableSelectedCalleeUnaryEdgePreparedEntry { entry: self }
    }
}

impl TaggedCallableSelectedCalleeUnaryEdgePreparedEntry {
    pub(super) fn target(&self) -> TaggedCallableSelectedCalleeUnaryTargetKind {
        self.entry.target
    }

    pub(super) fn matches_post_prelude(
        &self,
        runtime: &Runtime,
        callee: &Value,
        args: &[Value],
    ) -> bool {
        if callee != &self.entry.callee || args != std::slice::from_ref(&self.entry.argument) {
            return false;
        }
        let Value::Object(target_id) = callee else {
            return false;
        };
        let target = runtime.obj(*target_id);
        let InternalKind::Closure(closure) = &target.internal_kind else {
            return false;
        };
        match self.entry.target {
            TaggedCallableSelectedCalleeUnaryTargetKind::Nullish => {
                self.entry.fallback.is_none()
                    && rusty_js_jit::tagged_callable_nullish_predicate_body_plan(&closure.proto)
                        .is_some()
            }
            TaggedCallableSelectedCalleeUnaryTargetKind::ObjectLike => {
                self.entry.fallback.is_none()
                    && rusty_js_jit::tagged_callable_object_like_predicate_body_plan(&closure.proto)
                        .is_some()
            }
            TaggedCallableSelectedCalleeUnaryTargetKind::PrimitivePrefix => {
                let Some(plan) =
                    rusty_js_jit::tagged_callable_primitive_prefix_call_body_plan(&closure.proto)
                else {
                    return false;
                };
                closure
                    .upvalues
                    .get(usize::from(plan.fallback_callee_upvalue))
                    .is_some_and(|fallback| {
                        self.entry.fallback.as_ref() == Some(&fallback.borrow().clone())
                    })
            }
        }
    }

    pub(super) fn committed_continuation(
        &self,
        frame: &Frame<'_>,
        site_pc: usize,
    ) -> Option<TaggedCallableSelectedCalleeUnaryEdgeCommittedContinuation> {
        (site_pc == self.entry.call_pc && frame.pc == self.entry.resume_pc).then_some(
            TaggedCallableSelectedCalleeUnaryEdgeCommittedContinuation {
                target: self.entry.target,
                continuation: LiveFrameCommittedCallContinuation::capture(frame, site_pc),
            },
        )
    }
}

impl TaggedCallableSelectedCalleeUnaryEdgeCommittedContinuation {
    pub(super) fn target(&self) -> TaggedCallableSelectedCalleeUnaryTargetKind {
        self.target
    }

    pub(super) fn commit_normal(self, frame: &mut Frame<'_>, value: Value) {
        self.continuation.commit_normal(frame, value);
    }

    pub(super) fn commit_abrupt(self, frame: &Frame<'_>, error: RuntimeError) -> RuntimeError {
        self.continuation.commit_abrupt(frame, error)
    }
}

impl TaggedCallableSelectedCalleeMulticallFrameRecord {

    pub(super) fn still_valid(&self, runtime: &Runtime) -> bool {
        self.equality_admission.still_valid(runtime)
    }

    pub(super) fn matches_ordinary_child_entry(
        &self,
        runtime: &Runtime,
        child_callee_id: rusty_js_gc::ObjectId,
        frame: &Frame<'_>,
        args: &[Value],
    ) -> bool {
        if !self.still_valid(runtime)
            || child_callee_id != self.selected_callee_id
            || args.len() != 4
            || frame.executing_function != Some(self.selected_callee_id)
            || frame.pc != 0
            || frame.params != 5
            || frame.locals.len() != 5
            || !frame.local_cells.is_empty()
            || !frame.local_captured_bindings.is_empty()
            || !frame.operand_stack.is_empty()
            || !frame.try_stack.is_empty()
            || frame.is_arrow
            || frame.this_cell.is_some()
            || frame.derived_initial_this.is_some()
            || frame.new_target.is_some()
            || !frame.new_target_allowed
            || !frame.private_outer_homes.is_empty()
            || !frame.with_env_stack.is_empty()
            || frame.captured_with_env_count != 0
            || frame.import_meta.is_some()
            || frame.eval_var_env_is_global
            || frame.eval_global_var_deletable
            || !frame.eval_introduced_global_var_names.is_empty()
            || !frame.eval_var_shadows.is_empty()
            || !frame.eval_var_shadow_cells.is_empty()
            || !frame.eval_var_shadow_plain_var_names.is_empty()
        {
            return false;
        }
        let selected = runtime.obj(self.selected_callee_id);
        let InternalKind::Closure(closure) = &selected.internal_kind else {
            return false;
        };
        let expected_this = if closure.proto.strict {
            Value::Undefined
        } else {
            closure
                .creation_global
                .map(Value::Object)
                .unwrap_or_else(|| runtime.global_get("globalThis"))
        };
        if closure.is_arrow
            || closure.proto.params != 5
            || closure.proto.locals.len() != 5
            || closure.proto.is_async
            || closure.proto.is_generator
            || closure.proto.rest_param_slot.is_some()
            || closure.proto.arguments_slot.is_some()
            || closure.proto.self_name_slot.is_some()
            || closure.import_meta.is_some()
            || closure.bound_new_target.is_some()
            || closure.bound_new_target_allowed
            || !closure.captured_with_env_stack.is_empty()
            || frame.bytecode != closure.proto.bytecode.as_slice()
            || !matches_omitted_formal_origin(&frame.slot_origins, closure.proto.as_ref())
            || frame.this_value != expected_this
            || frame.private_home != ordinary_private_home(runtime, &expected_this)
            || frame.locals[..4] != args[..]
            || !matches!(frame.locals[4], Value::Undefined)
            || frame.upvalues.len() != closure.upvalues.len()
            || !frame
                .upvalues
                .iter()
                .zip(&closure.upvalues)
                .all(|(frame_cell, closure_cell)| std::rc::Rc::ptr_eq(frame_cell, closure_cell))
            || frame.captured_bindings.len() != closure.captured_bindings.len()
            || !frame
                .captured_bindings
                .iter()
                .zip(&closure.captured_bindings)
                .all(|(frame_binding, closure_binding)| {
                    captured_binding_identity_matches(frame_binding, closure_binding)
                })
        {
            return false;
        }
        true
    }

    pub(super) fn ordinary_child_entry_context(
        &self,
        runtime: &Runtime,
        child_callee_id: rusty_js_gc::ObjectId,
        frame: &Frame<'_>,
        args: &[Value],
    ) -> Option<TaggedCallableSelectedCalleeContextCarrier> {
        self.matches_ordinary_child_entry(runtime, child_callee_id, frame, args)
            .then_some(())?;
        let selected = runtime.obj(self.selected_callee_id);
        let InternalKind::Closure(closure) = &selected.internal_kind else {
            return None;
        };
        let mut snapshot = FrameSnapshot::from_frame(frame, Some(closure.proto.proto_rc()));
        snapshot.creation_realm = closure.creation_realm;
        snapshot.creation_global = closure.creation_global;
        Some(TaggedCallableSelectedCalleeContextCarrier {
            selected_callee_id: self.selected_callee_id,
            creation_realm: closure.creation_realm,
            creation_global: closure.creation_global,
            snapshot,
        })
    }

    pub(super) fn ordinary_child_entry_match_stage(
        &self,
        runtime: &Runtime,
        child_callee_id: rusty_js_gc::ObjectId,
        frame: &Frame<'_>,
        args: &[Value],
    ) -> &'static str {
        if !self.still_valid(runtime) {
            return "owner-stability";
        }
        if child_callee_id != self.selected_callee_id {
            return "selected-identity";
        }
        if args.len() != 4 || frame.executing_function != Some(self.selected_callee_id) {
            return "call-identity";
        }
        macro_rules! require_frame_shape {
            ($condition:expr, $stage:literal) => {
                if $condition {
                    return $stage;
                }
            };
        }
        require_frame_shape!(frame.pc != 0, "frame-pc");
        require_frame_shape!(frame.params != 5, "frame-param-count");
        require_frame_shape!(frame.locals.len() != 5, "frame-local-count");
        require_frame_shape!(!frame.local_cells.is_empty(), "frame-local-cells");
        require_frame_shape!(
            !frame.local_captured_bindings.is_empty(),
            "frame-local-captured-bindings"
        );
        require_frame_shape!(!frame.operand_stack.is_empty(), "frame-operand-stack");
        require_frame_shape!(!frame.try_stack.is_empty(), "frame-try-stack");
        require_frame_shape!(frame.is_arrow, "frame-arrow");
        require_frame_shape!(frame.this_cell.is_some(), "frame-this-cell");
        require_frame_shape!(frame.derived_initial_this.is_some(), "frame-derived-this");
        require_frame_shape!(frame.new_target.is_some(), "frame-new-target");
        require_frame_shape!(!frame.new_target_allowed, "frame-new-target-context");
        require_frame_shape!(
            !frame.private_outer_homes.is_empty(),
            "frame-private-outer-homes"
        );
        require_frame_shape!(!frame.with_env_stack.is_empty(), "frame-with-env");
        require_frame_shape!(
            frame.captured_with_env_count != 0,
            "frame-captured-with-env"
        );
        require_frame_shape!(frame.import_meta.is_some(), "frame-import-meta");
        require_frame_shape!(frame.eval_var_env_is_global, "frame-eval-global-env");
        require_frame_shape!(
            frame.eval_global_var_deletable,
            "frame-eval-global-deletable"
        );
        require_frame_shape!(
            !frame.eval_introduced_global_var_names.is_empty(),
            "frame-eval-introduced-globals"
        );
        require_frame_shape!(!frame.eval_var_shadows.is_empty(), "frame-eval-shadows");
        require_frame_shape!(
            !frame.eval_var_shadow_cells.is_empty(),
            "frame-eval-shadow-cells"
        );
        require_frame_shape!(
            !frame.eval_var_shadow_plain_var_names.is_empty(),
            "frame-eval-shadow-plain-vars"
        );
        let selected = runtime.obj(self.selected_callee_id);
        let InternalKind::Closure(closure) = &selected.internal_kind else {
            return "closure-kind";
        };
        if closure.is_arrow
            || closure.proto.params != 5
            || closure.proto.locals.len() != 5
            || closure.proto.is_async
            || closure.proto.is_generator
            || closure.proto.rest_param_slot.is_some()
            || closure.proto.arguments_slot.is_some()
            || closure.proto.self_name_slot.is_some()
            || closure.import_meta.is_some()
            || closure.bound_new_target.is_some()
            || closure.bound_new_target_allowed
            || !closure.captured_with_env_stack.is_empty()
            || frame.bytecode != closure.proto.bytecode.as_slice()
        {
            return "closure-shape";
        }
        if !matches_omitted_formal_origin(&frame.slot_origins, closure.proto.as_ref()) {
            return "omitted-formal-origin";
        }
        let expected_this = if closure.proto.strict {
            Value::Undefined
        } else {
            closure
                .creation_global
                .map(Value::Object)
                .unwrap_or_else(|| runtime.global_get("globalThis"))
        };
        if frame.this_value != expected_this {
            return "this-binding";
        }
        if frame.private_home != ordinary_private_home(runtime, &expected_this) {
            return "private-home";
        }
        if frame.locals[..4] != args[..] || !matches!(frame.locals[4], Value::Undefined) {
            return "local-seeding";
        }
        if frame.upvalues.len() != closure.upvalues.len()
            || !frame
                .upvalues
                .iter()
                .zip(&closure.upvalues)
                .all(|(frame_cell, closure_cell)| std::rc::Rc::ptr_eq(frame_cell, closure_cell))
        {
            return "upvalue-identity";
        }
        if frame.captured_bindings.len() != closure.captured_bindings.len()
            || !frame
                .captured_bindings
                .iter()
                .zip(&closure.captured_bindings)
                .all(|(frame_binding, closure_binding)| {
                    captured_binding_identity_matches(frame_binding, closure_binding)
                })
        {
            return "captured-binding-identity";
        }
        "match"
    }

    pub(super) fn matches_outer_call_resume(
        &self,
        parent: &Frame<'_>,
        child_callee_id: rusty_js_gc::ObjectId,
    ) -> bool {
        parent.executing_function == Some(self.equality_admission.owner_id)
            && child_callee_id == self.selected_callee_id
            && self
                .equality_admission
                .plan
                .calls
                .get(self.outer_call_index)
                .is_some_and(|call| parent.pc == call.resume_pc)
    }

    pub(super) fn rooted_committed_outer_edge(
        &self,
        runtime: &mut Runtime,
        parent: &Frame<'_>,
        callee: &Value,
        arguments: &[Value],
    ) -> Option<RootedTaggedCallableEqualityCommittedEdge> {
        let Value::Object(child_callee_id) = callee else {
            return None;
        };
        if !self.still_valid(runtime) || !self.matches_outer_call_resume(parent, *child_callee_id) {
            return None;
        }
        let (expected_callee, expected_arguments) = self
            .equality_admission
            .committed_call_live_cells(runtime, parent, self.outer_call_index)?;
        if *callee != expected_callee || arguments != expected_arguments.as_slice() {
            return None;
        }
        let continuation = self.equality_admission.call_committed_continuation(
            runtime,
            parent,
            self.outer_call_index,
        )?;
        let mut root_values = Vec::with_capacity(arguments.len() + 1);
        root_values.push(callee.clone());
        root_values.extend(arguments.iter().cloned());
        let roots = runtime.push_temporary_value_roots(&root_values);
        Some(RootedTaggedCallableEqualityCommittedEdge {
            outer_call_index: self.outer_call_index,
            continuation,
            callee: callee.clone(),
            arguments: arguments.to_vec(),
            _roots: roots,
        })
    }

    pub(super) fn committed_outer_edge_match_stage(
        &self,
        runtime: &Runtime,
        parent: &Frame<'_>,
        callee: &Value,
        arguments: &[Value],
    ) -> &'static str {
        let Value::Object(child_callee_id) = callee else {
            return "callee-kind";
        };
        if !self.still_valid(runtime) {
            return "owner-stability";
        }
        if !self.matches_outer_call_resume(parent, *child_callee_id) {
            return "outer-resume";
        }
        let Some((expected_callee, expected_arguments)) = self
            .equality_admission
            .committed_call_live_cells(runtime, parent, self.outer_call_index)
        else {
            return "owner-live-cells";
        };
        if *callee != expected_callee {
            return "callee-identity";
        }
        if arguments != expected_arguments.as_slice() {
            return "argument-identity";
        }
        if self
            .equality_admission
            .call_committed_continuation(runtime, parent, self.outer_call_index)
            .is_none()
        {
            return "continuation";
        }
        "admitted"
    }

    fn outcome_from_committed_parent_call(
        &self,
        runtime: &Runtime,
        parent: &Frame<'_>,
        callee: &Value,
        arguments: &[Value],
    ) -> Option<TaggedCallableSelectedCalleeUnaryBranchSequenceOutcome> {
        let Value::Object(child_callee_id) = callee else {
            return None;
        };
        if !self.still_valid(runtime)
            || !self.matches_outer_call_resume(parent, *child_callee_id)
            || arguments.len() != 4
        {
            return None;
        }
        let Value::Object(predicate_id) = &arguments[2] else {
            return None;
        };
        let predicate = runtime.obj(*predicate_id);
        let InternalKind::Closure(predicate_closure) = &predicate.internal_kind else {
            return None;
        };
        rusty_js_jit::tagged_callable_nullish_predicate_body_plan(&predicate_closure.proto)?;
        let selected = runtime.obj(self.selected_callee_id);
        let InternalKind::Closure(selected_closure) = &selected.internal_kind else {
            return None;
        };
        match rusty_js_jit::tagged_callable_multicall_branch_sequence_outcome(
            &selected_closure.proto,
            matches!(arguments[0], Value::Undefined | Value::Null),
            matches!(arguments[1], Value::Undefined | Value::Null),
        )? {
            rusty_js_jit::TaggedCallableMulticallBranchSequenceOutcome::ReturnUpvalue(slot) => {
                Some(
                    TaggedCallableSelectedCalleeUnaryBranchSequenceOutcome::Return(
                        selected_closure
                            .upvalues
                            .get(usize::from(slot))?
                            .borrow()
                            .clone(),
                    ),
                )
            }
            rusty_js_jit::TaggedCallableMulticallBranchSequenceOutcome::TerminalCall => Some(
                TaggedCallableSelectedCalleeUnaryBranchSequenceOutcome::TerminalCall {
                    callee: selected_closure.upvalues.get(2)?.borrow().clone(),
                    arguments: [
                        arguments[0].clone(),
                        arguments[1].clone(),
                        arguments[3].clone(),
                        Value::Undefined,
                    ],
                },
            ),
        }
    }

    pub(super) fn pure_return_from_committed_parent_call(
        &self,
        runtime: &Runtime,
        parent: &Frame<'_>,
        callee: &Value,
        arguments: &[Value],
    ) -> Option<Value> {
        match self.outcome_from_committed_parent_call(runtime, parent, callee, arguments)? {
            TaggedCallableSelectedCalleeUnaryBranchSequenceOutcome::Return(value) => Some(value),
            TaggedCallableSelectedCalleeUnaryBranchSequenceOutcome::TerminalCall { .. } => None,
        }
    }

    pub(super) fn rooted_terminal_call_from_committed_parent_call(
        &self,
        runtime: &mut Runtime,
        parent: &Frame<'_>,
        site_pc: usize,
        callee: &Value,
        arguments: &[Value],
    ) -> Option<RootedTaggedCallableSelectedCalleeParentTerminalCall> {
        let TaggedCallableSelectedCalleeUnaryBranchSequenceOutcome::TerminalCall {
            callee,
            arguments,
        } = self.outcome_from_committed_parent_call(runtime, parent, callee, arguments)?
        else {
            return None;
        };
        let mut values = Vec::with_capacity(5);
        values.push(callee.clone());
        values.extend(arguments.iter().cloned());
        let roots = runtime.push_temporary_value_roots(&values);
        Some(RootedTaggedCallableSelectedCalleeParentTerminalCall {
            callee,
            arguments,
            _continuation: LiveFrameCommittedCallContinuation::capture(parent, site_pc),
            _roots: roots,
        })
    }

    pub(super) fn first_unary_live_cells(
        &self,
        runtime: &Runtime,
        frame: &Frame<'_>,
    ) -> Option<TaggedCallableSelectedCalleeFirstUnaryLiveCells> {
        let (edge_index, live) = self.unary_edge_live_cells(runtime, frame)?;
        (edge_index == 0).then_some(live)
    }

    fn unary_edge_live_cells(
        &self,
        runtime: &Runtime,
        frame: &Frame<'_>,
    ) -> Option<(usize, TaggedCallableSelectedCalleeFirstUnaryLiveCells)> {
        let (edge_index, edge) = self
            .plan
            .unary_calls
            .iter()
            .copied()
            .enumerate()
            .find(|(_, edge)| edge.call_pc.checked_add(1) == Some(frame.pc))?;
        if !self.still_valid(runtime)
            || frame.executing_function != Some(self.selected_callee_id)
            || frame.params != 5
        {
            return None;
        }
        let selected = runtime.obj(self.selected_callee_id);
        let InternalKind::Closure(closure) = &selected.internal_kind else {
            return None;
        };
        if frame.bytecode != closure.proto.bytecode.as_slice() {
            return None;
        }
        let rusty_js_jit::TaggedCallableValueLocation::Local(callee_slot) = edge.callee else {
            return None;
        };
        let rusty_js_jit::TaggedCallableValueLocation::Local(argument_slot) = edge.argument else {
            return None;
        };
        Some((
            edge_index,
            TaggedCallableSelectedCalleeFirstUnaryLiveCells {
                callee: frame.read_local(usize::from(callee_slot)),
                argument: frame.read_local(usize::from(argument_slot)),
            },
        ))
    }

    pub(super) fn unary_edge_table_entry(
        &self,
        runtime: &Runtime,
        frame: &Frame<'_>,
    ) -> Option<TaggedCallableSelectedCalleeUnaryEdgeTableEntry> {
        let (edge_index, live) = self.unary_edge_live_cells(runtime, frame)?;
        let edge = self.plan.unary_calls[edge_index];
        let prefix_len = frame.operand_stack.len().checked_sub(2)?;
        if frame.operand_stack.get(prefix_len) != Some(&live.callee)
            || frame.operand_stack.get(prefix_len + 1) != Some(&live.argument)
        {
            return None;
        }
        let Value::Object(target_id) = &live.callee else {
            return None;
        };
        let target = runtime.obj(*target_id);
        let InternalKind::Closure(closure) = &target.internal_kind else {
            return None;
        };
        let (target, fallback) = if rusty_js_jit::tagged_callable_nullish_predicate_body_plan(
            &closure.proto,
        )
        .is_some()
        {
            (TaggedCallableSelectedCalleeUnaryTargetKind::Nullish, None)
        } else if let Some(plan) =
            rusty_js_jit::tagged_callable_primitive_prefix_call_body_plan(&closure.proto)
        {
            (
                TaggedCallableSelectedCalleeUnaryTargetKind::PrimitivePrefix,
                Some(
                    closure
                        .upvalues
                        .get(usize::from(plan.fallback_callee_upvalue))?
                        .borrow()
                        .clone(),
                ),
            )
        } else if rusty_js_jit::tagged_callable_object_like_predicate_body_plan(&closure.proto)
            .is_some()
        {
            (
                TaggedCallableSelectedCalleeUnaryTargetKind::ObjectLike,
                None,
            )
        } else {
            return None;
        };
        Some(TaggedCallableSelectedCalleeUnaryEdgeTableEntry {
            target,
            edge_index,
            call_pc: edge.call_pc,
            resume_pc: edge.resume_pc,
            callee: live.callee,
            argument: live.argument,
            operand_stack_prefix_len: prefix_len,
            fallback,
        })
    }

    pub(super) fn child_context_carrier(
        &self,
        runtime: &Runtime,
        frame: &Frame<'_>,
    ) -> Option<TaggedCallableSelectedCalleeContextCarrier> {
        self.first_unary_live_cells(runtime, frame)?;
        let selected = runtime.obj(self.selected_callee_id);
        let InternalKind::Closure(closure) = &selected.internal_kind else {
            return None;
        };
        if closure.is_arrow
            || closure.proto.is_async
            || closure.proto.is_generator
            || closure.proto.rest_param_slot.is_some()
            || closure.proto.arguments_slot.is_some()
            || !closure.captured_with_env_stack.is_empty()
            || frame.is_arrow
            || frame.new_target.is_some()
            || !frame.with_env_stack.is_empty()
            || !frame.captured_bindings.is_empty()
            || frame.this_cell.is_some()
            || frame.derived_initial_this.is_some()
            || frame.private_home.is_some()
            || !frame.private_outer_homes.is_empty()
            || frame.import_meta.is_some()
            || !frame.try_stack.is_empty()
            || frame.eval_var_env_is_global
            || frame.eval_global_var_deletable
            || !frame.eval_introduced_global_var_names.is_empty()
            || !frame.eval_var_shadows.is_empty()
            || !frame.eval_var_shadow_cells.is_empty()
            || !frame.eval_var_shadow_plain_var_names.is_empty()
        {
            return None;
        }
        let mut snapshot = FrameSnapshot::from_frame(frame, Some(closure.proto.proto_rc()));
        snapshot.creation_realm = closure.creation_realm;
        snapshot.creation_global = closure.creation_global;
        Some(TaggedCallableSelectedCalleeContextCarrier {
            selected_callee_id: self.selected_callee_id,
            creation_realm: closure.creation_realm,
            creation_global: closure.creation_global,
            snapshot,
        })
    }

    pub(super) fn child_activation_from_parent(
        &self,
        runtime: &Runtime,
        parent: &Frame<'_>,
    ) -> Option<TaggedCallableSelectedCalleeActivation> {
        let first = self.equality_admission.plan.calls[0];
        if !self.still_valid(runtime)
            || parent.executing_function != Some(self.equality_admission.owner_id)
            || parent.pc != first.call_pc.checked_add(1)?
        {
            return None;
        }
        let live = self
            .equality_admission
            .first_call_live_cells(runtime, parent)?;
        let Value::Object(callee_id) = live.callee else {
            return None;
        };
        if callee_id != self.selected_callee_id {
            return None;
        }
        let selected = runtime.obj(self.selected_callee_id);
        let InternalKind::Closure(closure) = &selected.internal_kind else {
            return None;
        };
        if closure.is_arrow
            || closure.proto.params != 5
            || closure.proto.locals.len() != 5
            || closure.proto.is_async
            || closure.proto.is_generator
            || closure.proto.rest_param_slot.is_some()
            || closure.proto.arguments_slot.is_some()
            || closure.proto.self_name_slot.is_some()
            || closure.import_meta.is_some()
            || closure.bound_new_target.is_some()
            || closure.bound_new_target_allowed
            || !closure.captured_with_env_stack.is_empty()
        {
            return None;
        }
        Some(TaggedCallableSelectedCalleeActivation {
            selected_callee_id: self.selected_callee_id,
            creation_realm: closure.creation_realm,
            creation_global: closure.creation_global,

            this_value: if closure.proto.strict {
                Value::Undefined
            } else {
                closure
                    .creation_global
                    .map(Value::Object)
                    .unwrap_or_else(|| runtime.global_get("globalThis"))
            },
            locals: [
                live.arguments[0].clone(),
                live.arguments[1].clone(),
                live.arguments[2].clone(),
                live.arguments[3].clone(),
                Value::Undefined,
            ],
            omitted_formal_slot: 4,
            omitted_formal_origin: UndefinedOrigin::MissingParameter {
                parameter: Rc::from(closure.proto.locals[4].name.as_str()),
                at: None,
            },
            private_home: ordinary_private_home(
                runtime,
                &if closure.proto.strict {
                    Value::Undefined
                } else {
                    closure
                        .creation_global
                        .map(Value::Object)
                        .unwrap_or_else(|| runtime.global_get("globalThis"))
                },
            ),
            upvalues: closure.upvalues.clone(),
            captured_bindings: closure.captured_bindings.clone(),
        })
    }

    pub(super) fn first_unary_predicate_from_parent(
        &self,
        runtime: &Runtime,
        parent: &Frame<'_>,
    ) -> Option<TaggedCallableSelectedCalleeNullishPredicateAdmission> {
        let activation = self.child_activation_from_parent(runtime, parent)?;
        let first = self.plan.unary_calls[0];
        let rusty_js_jit::TaggedCallableValueLocation::Local(callee_slot) = first.callee else {
            return None;
        };
        let rusty_js_jit::TaggedCallableValueLocation::Local(input_slot) = first.argument else {
            return None;
        };
        let predicate = activation.locals.get(usize::from(callee_slot))?.clone();
        let input = activation.locals.get(usize::from(input_slot))?.clone();
        let Value::Object(predicate_id) = predicate else {
            return None;
        };
        let predicate_object = runtime.obj(predicate_id);
        let InternalKind::Closure(predicate_closure) = &predicate_object.internal_kind else {
            return None;
        };
        let plan =
            rusty_js_jit::tagged_callable_nullish_predicate_body_plan(&predicate_closure.proto)?;
        Some(TaggedCallableSelectedCalleeNullishPredicateAdmission {
            plan,
            predicate: Value::Object(predicate_id),
            input,
        })
    }

    pub(super) fn unary_branch_sequence_outcome_from_parent(
        &self,
        runtime: &Runtime,
        parent: &Frame<'_>,
    ) -> Option<TaggedCallableSelectedCalleeUnaryBranchSequenceOutcome> {
        let activation = self.child_activation_from_parent(runtime, parent)?;
        let predicate = self.first_unary_predicate_from_parent(runtime, parent)?;
        let first_truthy = predicate.evaluate();
        let second_truthy = matches!(activation.locals[1], Value::Undefined | Value::Null);
        let selected = runtime.obj(self.selected_callee_id);
        let InternalKind::Closure(closure) = &selected.internal_kind else {
            return None;
        };
        match rusty_js_jit::tagged_callable_multicall_branch_sequence_outcome(
            &closure.proto,
            first_truthy,
            second_truthy,
        )? {
            rusty_js_jit::TaggedCallableMulticallBranchSequenceOutcome::ReturnUpvalue(slot) => {
                Some(
                    TaggedCallableSelectedCalleeUnaryBranchSequenceOutcome::Return(
                        activation.upvalues.get(usize::from(slot))?.borrow().clone(),
                    ),
                )
            }
            rusty_js_jit::TaggedCallableMulticallBranchSequenceOutcome::TerminalCall => Some(
                TaggedCallableSelectedCalleeUnaryBranchSequenceOutcome::TerminalCall {
                    callee: activation.upvalues.get(2)?.borrow().clone(),
                    arguments: [
                        activation.locals[0].clone(),
                        activation.locals[1].clone(),
                        activation.locals[3].clone(),
                        activation.locals[4].clone(),
                    ],
                },
            ),
        }
    }

    pub(super) fn child_dynamic_extent(
        &self,
        runtime: &Runtime,
        context: &TaggedCallableSelectedCalleeContextCarrier,
    ) -> Option<TaggedCallableSelectedCalleeDynamicExtent> {
        if !self.still_valid(runtime) || context.selected_callee_id != self.selected_callee_id {
            return None;
        }
        let selected = runtime.obj(self.selected_callee_id);
        let InternalKind::Closure(closure) = &selected.internal_kind else {
            return None;
        };
        let proto = closure.proto.proto_rc();
        if context.creation_realm != closure.creation_realm
            || context.creation_global != closure.creation_global
            || context.snapshot.executing_function != Some(self.selected_callee_id)
            || context.snapshot.is_arrow
            || context.snapshot.new_target.is_some()
            || context
                .snapshot
                .function_proto
                .as_ref()
                .is_none_or(|saved| !std::rc::Rc::ptr_eq(saved, &proto))
            || context.snapshot.param_count != usize::from(proto.params)
            || context.snapshot.locals.len() != proto.locals.len()
        {
            return None;
        }
        Some(TaggedCallableSelectedCalleeDynamicExtent {
            creation_realm: closure.creation_realm,
            creation_global: closure.creation_global,
            call_site: CallSite {
                function: self.selected_callee_id,
                proto: proto.clone(),
                arguments_object: None,
                legacy_arguments_values: None,
                pc: 0,
                accessor_stack_label: None,
                tail_predecessors: Vec::new(),
            },
            eval_arguments_forbidden: proto.arguments_forbidden,
            module_url: proto
                .source_url
                .starts_with("file://")
                .then(|| proto.source_url.clone()),
        })
    }

    pub(super) fn installed_child_dynamic_extent(
        &self,
        runtime: &Runtime,
        frame: &Frame<'_>,
        carrier: &TaggedCallableSelectedCalleeCapturePrivateHomeCarrier,
    ) -> Option<TaggedCallableSelectedCalleeDynamicExtent> {
        if !self.still_valid(runtime) || carrier.record != *self {
            return None;
        }
        let selected = runtime.obj(self.selected_callee_id);
        let InternalKind::Closure(closure) = &selected.internal_kind else {
            return None;
        };
        let proto = closure.proto.proto_rc();
        if frame.executing_function != Some(self.selected_callee_id)
            || frame.is_arrow
            || frame.new_target.is_some()
            || frame.this_cell.is_some()
            || frame.derived_initial_this.is_some()
            || !frame.private_outer_homes.is_empty()
            || !frame.with_env_stack.is_empty()
            || frame.captured_with_env_count != 0
            || frame.import_meta.is_some()
            || !frame.try_stack.is_empty()
            || frame.eval_var_env_is_global
            || frame.eval_global_var_deletable
            || !frame.eval_introduced_global_var_names.is_empty()
            || !frame.eval_var_shadows.is_empty()
            || !frame.eval_var_shadow_cells.is_empty()
            || !frame.eval_var_shadow_plain_var_names.is_empty()
            || frame.bytecode != proto.bytecode.as_slice()
            || frame.params != proto.params
            || frame.locals.len() != proto.locals.len()
        {
            return None;
        }
        Some(TaggedCallableSelectedCalleeDynamicExtent {
            creation_realm: closure.creation_realm,
            creation_global: closure.creation_global,
            call_site: CallSite {
                function: self.selected_callee_id,
                proto: proto.clone(),
                arguments_object: None,
                legacy_arguments_values: None,
                pc: 0,
                accessor_stack_label: None,
                tail_predecessors: Vec::new(),
            },
            eval_arguments_forbidden: proto.arguments_forbidden,
            module_url: proto
                .source_url
                .starts_with("file://")
                .then(|| proto.source_url.clone()),
        })
    }

    pub(super) fn first_unary_nullish_predicate_admission(
        &self,
        runtime: &Runtime,
        frame: &Frame<'_>,
    ) -> Option<TaggedCallableSelectedCalleeNullishPredicateAdmission> {
        let live = self.first_unary_live_cells(runtime, frame)?;
        let Value::Object(predicate_id) = &live.callee else {
            return None;
        };
        let predicate = runtime.obj(*predicate_id);
        let InternalKind::Closure(closure) = &predicate.internal_kind else {
            return None;
        };
        let plan = rusty_js_jit::tagged_callable_nullish_predicate_body_plan(&closure.proto)?;
        Some(TaggedCallableSelectedCalleeNullishPredicateAdmission {
            plan,
            predicate: live.callee,
            input: live.argument,
        })
    }

    pub(super) fn first_unary_object_like_predicate_admission(
        &self,
        runtime: &Runtime,
        frame: &Frame<'_>,
    ) -> Option<TaggedCallableSelectedCalleeObjectLikePredicateAdmission> {
        let live = self.first_unary_live_cells(runtime, frame)?;
        let Value::Object(predicate_id) = &live.callee else {
            return None;
        };
        let predicate = runtime.obj(*predicate_id);
        let InternalKind::Closure(closure) = &predicate.internal_kind else {
            return None;
        };
        let plan = rusty_js_jit::tagged_callable_object_like_predicate_body_plan(&closure.proto)?;
        Some(TaggedCallableSelectedCalleeObjectLikePredicateAdmission {
            plan,
            predicate: live.callee,
            input: live.argument,
        })
    }

    pub(super) fn first_unary_primitive_prefix_call_admission(
        &self,
        runtime: &Runtime,
        frame: &Frame<'_>,
    ) -> Option<TaggedCallableSelectedCalleePrimitivePrefixCallAdmission> {
        let live = self.first_unary_live_cells(runtime, frame)?;
        let Value::Object(target_id) = &live.callee else {
            return None;
        };
        let target = runtime.obj(*target_id);
        let InternalKind::Closure(closure) = &target.internal_kind else {
            return None;
        };
        let plan = rusty_js_jit::tagged_callable_primitive_prefix_call_body_plan(&closure.proto)?;
        let fallback = closure
            .upvalues
            .get(usize::from(plan.fallback_callee_upvalue))?
            .borrow()
            .clone();
        Some(TaggedCallableSelectedCalleePrimitivePrefixCallAdmission {
            plan,
            target: live.callee,
            input: live.argument,
            fallback,
        })
    }

    pub(super) fn unary_branch_sequence_live_cells(
        &self,
        runtime: &Runtime,
        frame: &Frame<'_>,
    ) -> Option<TaggedCallableSelectedCalleeUnaryBranchSequenceLiveCells> {
        let live = self.first_unary_live_cells(runtime, frame)?;
        let Value::Object(predicate_id) = &live.callee else {
            return None;
        };
        let predicate = runtime.obj(*predicate_id);
        let InternalKind::Closure(closure) = &predicate.internal_kind else {
            return None;
        };
        rusty_js_jit::tagged_callable_nullish_predicate_body_plan(&closure.proto)?;
        Some(TaggedCallableSelectedCalleeUnaryBranchSequenceLiveCells {
            predicate: live.callee,
            first_input: live.argument,
            second_input: frame.read_local(1),
        })
    }

    pub(super) fn unary_branch_sequence_outcome(
        &self,
        runtime: &Runtime,
        frame: &Frame<'_>,
        first_truthy: bool,
        second_truthy: bool,
    ) -> Option<TaggedCallableSelectedCalleeUnaryBranchSequenceOutcome> {
        self.unary_branch_sequence_live_cells(runtime, frame)?;
        let selected = runtime.obj(self.selected_callee_id);
        let InternalKind::Closure(closure) = &selected.internal_kind else {
            return None;
        };
        match rusty_js_jit::tagged_callable_multicall_branch_sequence_outcome(
            &closure.proto,
            first_truthy,
            second_truthy,
        )? {
            rusty_js_jit::TaggedCallableMulticallBranchSequenceOutcome::ReturnUpvalue(slot) => {
                Some(
                    TaggedCallableSelectedCalleeUnaryBranchSequenceOutcome::Return(
                        frame.upvalues.get(usize::from(slot))?.borrow().clone(),
                    ),
                )
            }
            rusty_js_jit::TaggedCallableMulticallBranchSequenceOutcome::TerminalCall => Some(
                TaggedCallableSelectedCalleeUnaryBranchSequenceOutcome::TerminalCall {
                    callee: frame.upvalues.get(2)?.borrow().clone(),
                    arguments: [
                        frame.read_local(0),
                        frame.read_local(1),
                        frame.read_local(3),
                        frame.read_local(4),
                    ],
                },
            ),
        }
    }

    pub(super) fn unary_branch_sequence_selected_outcome(
        &self,
        runtime: &Runtime,
        frame: &Frame<'_>,
    ) -> Option<TaggedCallableSelectedCalleeUnaryBranchSequenceOutcome> {
        let live = self.unary_branch_sequence_live_cells(runtime, frame)?;
        let first_truthy = matches!(live.first_input, Value::Undefined | Value::Null);
        let second_truthy = matches!(live.second_input, Value::Undefined | Value::Null);
        self.unary_branch_sequence_outcome(runtime, frame, first_truthy, second_truthy)
    }

    pub(super) fn first_unary_final_return_continuation(
        &self,
        runtime: &Runtime,
        frame: &Frame<'_>,
        outcome: TaggedCallableSelectedCalleeUnaryBranchSequenceOutcome,
    ) -> Option<TaggedCallableSelectedCalleeFinalReturnContinuation> {
        let TaggedCallableSelectedCalleeUnaryBranchSequenceOutcome::Return(_) = outcome else {
            return None;
        };
        let live = self.first_unary_live_cells(runtime, frame)?;
        let operand_stack_prefix_len = frame.operand_stack.len().checked_sub(2)?;
        (frame.operand_stack.get(operand_stack_prefix_len) == Some(&live.callee)
            && frame.operand_stack.get(operand_stack_prefix_len + 1) == Some(&live.argument))
        .then_some(TaggedCallableSelectedCalleeFinalReturnContinuation {
            return_pc: self.plan.return_pc,
            operand_stack_prefix_len,
        })
    }

    pub(super) fn first_unary_terminal_call_continuation(
        &self,
        runtime: &Runtime,
        frame: &Frame<'_>,
        outcome: &TaggedCallableSelectedCalleeUnaryBranchSequenceOutcome,
    ) -> Option<TaggedCallableSelectedCalleeTerminalCallContinuation> {
        matches!(
            outcome,
            TaggedCallableSelectedCalleeUnaryBranchSequenceOutcome::TerminalCall { .. }
        )
        .then_some(())?;
        let live = self.first_unary_live_cells(runtime, frame)?;
        let operand_stack_prefix_len = frame.operand_stack.len().checked_sub(2)?;
        (frame.operand_stack.get(operand_stack_prefix_len) == Some(&live.callee)
            && frame.operand_stack.get(operand_stack_prefix_len + 1) == Some(&live.argument))
        .then_some(TaggedCallableSelectedCalleeTerminalCallContinuation {
            call_pc: self.plan.terminal_call_pc,
            operand_stack_prefix_len,
        })
    }

    pub(super) fn first_unary_committed_continuation(
        &self,
        runtime: &Runtime,
        frame: &Frame<'_>,
    ) -> Option<TaggedCallableSelectedCalleeFirstUnaryCommittedContinuation> {
        let first = self.plan.unary_calls[0];
        if !self.still_valid(runtime)
            || frame.executing_function != Some(self.selected_callee_id)
            || frame.pc != first.resume_pc
            || frame.params != 5
        {
            return None;
        }
        let selected = runtime.obj(self.selected_callee_id);
        let InternalKind::Closure(closure) = &selected.internal_kind else {
            return None;
        };
        if frame.bytecode != closure.proto.bytecode.as_slice() {
            return None;
        }
        Some(
            TaggedCallableSelectedCalleeFirstUnaryCommittedContinuation {
                continuation: LiveFrameCommittedCallContinuation::capture(frame, first.call_pc),
            },
        )
    }
}

pub(super) fn tagged_callable_selected_callee_multicall_frame_record(
    runtime: &Runtime,
    owner_id: rusty_js_gc::ObjectId,
    outer_call_index: usize,
) -> Option<TaggedCallableSelectedCalleeMulticallFrameRecord> {
    let equality_admission = tagged_callable_equality_body_admission(runtime, owner_id)?;
    let selected_callee_id = equality_admission.captured_callee_id();
    let selected = runtime.obj(selected_callee_id);
    let InternalKind::Closure(closure) = &selected.internal_kind else {
        return None;
    };
    let plan = rusty_js_jit::tagged_callable_multicall_branch_body_plan(&closure.proto)?;
    if !matches!(
        equality_admission
            .plan
            .calls
            .get(outer_call_index)?
            .argument_count,
        4 | 5
    ) || closure.proto.params != 5
    {
        return None;
    }
    Some(TaggedCallableSelectedCalleeMulticallFrameRecord {
        plan,
        selected_callee_id,
        equality_admission,
        outer_call_index,
    })
}

pub(super) fn tagged_callable_selected_callee_prelude_admission(
    runtime: &Runtime,
    frame: &Frame<'_>,
) -> Option<TaggedCallableSelectedCalleeMulticallFrameRecord> {

    if frame.params != 3 || frame.operand_stack.len() < 5 {
        return None;
    }
    let owner_id = frame.executing_function?;
    let record = (0..3).find_map(|outer_call_index| {
        let record = tagged_callable_selected_callee_multicall_frame_record(
            runtime,
            owner_id,
            outer_call_index,
        )?;
        let (callee, arguments) =
            record
                .equality_admission
                .call_live_cells(runtime, frame, outer_call_index)?;
        let expected_len = arguments.len().checked_add(1)?;
        let start = frame.operand_stack.len().checked_sub(expected_len)?;
        (frame.operand_stack.get(start) == Some(&callee)
            && frame.operand_stack.get(start + 1..) == Some(arguments.as_slice()))
        .then_some(record)
    })?;
    if super::runtime_env::runtime_env_truthy("CRUFT_THP_SELECTED_CALLEE_PRELUDE_WITNESS") {
        static ADMISSIONS: AtomicUsize = AtomicUsize::new(0);
        let row = ADMISSIONS.fetch_add(1, Ordering::Relaxed) + 1;
        if row <= 8 || row.is_power_of_two() {
            eprintln!(
                "[thp-selected-callee-prelude] row={row} params={} pc={} argc={} stack_len={} execute=false next=derive-child-body-normal-abrupt-handoff",
                frame.params,
                frame.pc,
                record.equality_admission.plan.calls[record.outer_call_index].argument_count,
                frame.operand_stack.len(),
            );
        }
    }
    Some(record)
}

impl LiveFrameCommittedCallContinuation {

    pub(super) fn capture(frame: &Frame<'_>, site_pc: usize) -> Self {
        debug_assert_eq!(frame.pc, site_pc + 2);
        Self {
            site_pc,
            resume_pc: frame.pc,
            operand_stack_len: frame.operand_stack.len(),
        }
    }

    pub(super) fn commit_normal(self, frame: &mut Frame<'_>, value: crate::value::Value) {
        debug_assert_eq!(frame.pc, self.resume_pc);
        debug_assert_eq!(frame.operand_stack.len(), self.operand_stack_len);
        debug_assert_eq!(self.resume_pc, self.site_pc + 2);
        frame.push(value);
    }

    pub(super) fn commit_abrupt(self, frame: &Frame<'_>, error: RuntimeError) -> RuntimeError {
        debug_assert_eq!(frame.pc, self.resume_pc);
        debug_assert_eq!(frame.operand_stack.len(), self.operand_stack_len);
        debug_assert_eq!(self.resume_pc, self.site_pc + 2);
        error
    }
}

impl LiveFramePacket {
    pub(super) fn from_snapshot(snapshot: FrameSnapshot) -> Self {
        Self {
            creation_realm: snapshot.creation_realm,
            creation_global: snapshot.creation_global,
            snapshot,
            call_site: None,
            eval_arguments_forbidden: false,
        }
    }

    pub(super) fn read_value_location(
        &self,
        location: LiveFramePacketValueLocation,
    ) -> Option<crate::value::Value> {
        match location {
            LiveFramePacketValueLocation::Argument(slot) => {
                self.snapshot.locals.get(usize::from(slot)).cloned()
            }
            LiveFramePacketValueLocation::Local(slot) => {
                let slot = usize::from(slot);
                if let Some(Some(cell)) = self.snapshot.local_cells.get(slot) {
                    Some(cell.borrow().clone())
                } else {
                    self.snapshot.locals.get(slot).cloned()
                }
            }
            LiveFramePacketValueLocation::Upvalue(slot) => self
                .snapshot
                .upvalues
                .get(usize::from(slot))
                .map(|cell| cell.borrow().clone()),
        }
    }

    pub(super) fn materialize_call_operands(
        &self,
        callee: LiveFramePacketValueLocation,
        arguments: &[LiveFramePacketValueLocation],
    ) -> Option<LiveFramePacketCallOperands> {
        let callee = self.read_value_location(callee)?;
        let arguments = arguments
            .iter()
            .copied()
            .map(|location| self.read_value_location(location))
            .collect::<Option<Vec<_>>>()?;
        Some(LiveFramePacketCallOperands { callee, arguments })
    }

    pub(super) fn root_materialized_call_operands(
        &self,
        runtime: &mut Runtime,
        expected_callee: &Value,
        callee: LiveFramePacketValueLocation,
        arguments: &[LiveFramePacketValueLocation],
    ) -> Option<RootedLiveFramePacketCallOperands> {
        let operands = self.materialize_call_operands(callee, arguments)?;
        if operands.callee != *expected_callee {
            return None;
        }
        let root_values = operands.root_values();
        let roots = runtime.push_temporary_value_roots(&root_values);
        Some(RootedLiveFramePacketCallOperands {
            operands,
            _roots: roots,
        })
    }

    pub(super) fn capture_rooted_tagged_generic_call(
        &self,
        runtime: &mut Runtime,
        frame: &Frame<'_>,
        site_pc: usize,
        expected_callee: &Value,
        callee: LiveFramePacketValueLocation,
        arguments: &[LiveFramePacketValueLocation],
    ) -> Option<RootedLiveFramePacketTaggedGenericCall> {
        let continuation = LiveFrameCommittedCallContinuation::capture(frame, site_pc);
        let rooted =
            self.root_materialized_call_operands(runtime, expected_callee, callee, arguments)?;
        Some(RootedLiveFramePacketTaggedGenericCall {
            operands: rooted.operands,
            continuation,
            _roots: rooted._roots,
        })
    }

    pub(super) fn invoke_generated_identity(
        &self,
        runtime: &mut Runtime,
    ) -> Option<TaggedCallableEntryOutcome> {
        let proto = self.snapshot.function_proto.as_ref()?;
        let location = packet_identity_return_location(&self.snapshot.bytecode)?;
        if !matches!(
            location,
            LiveFramePacketValueLocation::Argument(0) | LiveFramePacketValueLocation::Local(0)
        ) || !rusty_js_jit::tagged_callable_identity_bytecode_candidate(proto)
            || self.snapshot.bytecode.as_slice() != proto.bytecode.as_slice()
        {
            return None;
        }
        let input = self.read_value_location(location)?;
        invoke_generated_identity_entry(runtime, proto, input)
    }
}

fn invoke_generated_identity_entry(
    runtime: &mut Runtime,
    proto: &Rc<rusty_js_bytecode::compiler::FunctionProto>,
    input: crate::value::Value,
) -> Option<TaggedCallableEntryOutcome> {
    let witness = cached_tagged_identity_entry(proto)?;
    let _context = RuntimeInvocationContextGuard::publish(runtime as *mut Runtime as usize);
    invoke_tagged_callable_identity_entry(witness.entry, input)
}

fn invoke_generated_call1_entry(
    runtime: &mut Runtime,
    proto: &Rc<rusty_js_bytecode::compiler::FunctionProto>,
    callee: crate::value::Value,
    argument: crate::value::Value,
) -> Option<TaggedCallableEntryOutcome> {
    let witness = cached_tagged_call1_entry(proto)?;
    let _context = RuntimeInvocationContextGuard::publish(runtime as *mut Runtime as usize);
    let _bridge = TaggedValueCellCallBridgeGuard::install();
    invoke_tagged_callable_entry(witness.entry, &[callee, argument])
}

fn consume_effectful_tagged_call_completion(
    runtime: &mut Runtime,
    outcome: TaggedCallableEntryOutcome,
) -> Option<Result<crate::value::Value, RuntimeError>> {
    match outcome {
        TaggedCallableEntryOutcome::Normal(value) => Some(Ok(value)),
        TaggedCallableEntryOutcome::DeoptBeforeEffect => None,
        TaggedCallableEntryOutcome::Abrupt(value) => Some(Err(runtime
            .lejit_side_effect_call_error
            .take()
            .unwrap_or(RuntimeError::Thrown(value)))),
    }
}

fn trace_selected_callee_multicall_branch(
    runtime: &Runtime,
    arm: &'static str,
    callee: Option<&Value>,
) {
    if !super::runtime_env::runtime_env_truthy("CRUFT_THP_SELECTED_CALLEE_BRANCH_TRACE") {
        return;
    }
    static ROWS: AtomicUsize = AtomicUsize::new(0);
    let row = ROWS.fetch_add(1, Ordering::Relaxed) + 1;
    if row > 8 && !row.is_power_of_two() {
        return;
    }
    let callee_shape = match callee {
        Some(Value::Object(id)) => match &runtime.obj(*id).internal_kind {
            InternalKind::Closure(closure) => format!(
                "closure(params={},locals={},upvalues={},bytecode={})",
                closure.proto.params,
                closure.proto.locals.len(),
                closure.proto.upvalues.len(),
                closure.proto.bytecode.len(),
            ),
            _ => "non-closure-object".to_string(),
        },
        Some(_) => "non-object".to_string(),
        None => "none".to_string(),
    };
    eprintln!(
        "[thp-selected-callee-branch] row={row} arm={arm} callee={callee_shape} execute=false next=derive-terminal-callback-receiver"
    );
}

impl Runtime {

    pub(super) fn with_selected_callee_dynamic_extent<T>(
        &mut self,
        context: &TaggedCallableSelectedCalleeContextCarrier,
        extent: &TaggedCallableSelectedCalleeDynamicExtent,
        operation: impl FnOnce(&mut Runtime) -> Result<T, RuntimeError>,
    ) -> Option<Result<T, RuntimeError>> {
        let snapshot_proto = context.snapshot.function_proto.as_ref()?;
        if context.creation_realm != extent.creation_realm
            || context.creation_global != extent.creation_global
            || context.snapshot.executing_function != Some(extent.call_site.function)
            || !std::rc::Rc::ptr_eq(snapshot_proto, &extent.call_site.proto)
        {
            return None;
        }

        let _snapshot_roots = self.push_frame_snapshot_roots(context.snapshot.clone());
        let global_guard = self.capture_global_frame_guard();
        let prior_realm = self.current_realm;
        let mut entered_realm = None;
        let mut intrinsics_snapshot = None;
        if extent.creation_realm != self.current_realm {
            entered_realm = Some(self.enter_realm(extent.creation_realm));
        } else {
            intrinsics_snapshot = Some(self.swap_realm_intrinsics_only(extent.creation_realm));
        }
        if let Some(global) = extent.creation_global {
            self.apply_closure_creation_global_frame(global);
        }
        self.call_chain.push(extent.call_site.clone());
        let prior_eval_arguments_forbidden =
            self.replace_eval_arguments_forbidden(extent.eval_arguments_forbidden);
        let pushed_module_url = extent
            .module_url
            .as_ref()
            .is_some_and(|url| self.current_module_url.last() != Some(url));
        if pushed_module_url {
            self.current_module_url
                .push(extent.module_url.clone().expect("checked module URL"));
        }

        let result = operation(self);

        if pushed_module_url {
            self.current_module_url.pop();
        }
        self.set_eval_arguments_forbidden(prior_eval_arguments_forbidden);
        self.call_chain.pop();
        global_guard.restore(self);
        if let Some(prior) = entered_realm {
            self.exit_realm(prior);
        } else if let Some(snapshot) = intrinsics_snapshot {
            self.restore_realm_intrinsics_only(snapshot);
        }
        debug_assert_eq!(self.current_realm, prior_realm);
        Some(result)
    }

    pub(super) fn try_active_closure_generated_identity(
        &mut self,
        frame: &Frame<'_>,
        proto: std::rc::Rc<rusty_js_bytecode::compiler::FunctionProto>,
    ) -> Option<Result<crate::value::Value, RuntimeError>> {

        if frame.bytecode != proto.bytecode.as_slice()
            || !rusty_js_jit::tagged_callable_identity_bytecode_candidate(&proto)
            || !matches!(
                packet_identity_return_location(frame.bytecode),
                Some(
                    LiveFramePacketValueLocation::Argument(0)
                        | LiveFramePacketValueLocation::Local(0)
                )
            )
        {
            return None;
        }
        match invoke_generated_identity_entry(self, &proto, frame.read_local(0))? {
            TaggedCallableEntryOutcome::Normal(value) => Some(Ok(value)),
            TaggedCallableEntryOutcome::DeoptBeforeEffect => None,
            TaggedCallableEntryOutcome::Abrupt(value) => Some(Err(RuntimeError::Thrown(value))),
        }
    }

    pub(super) fn try_active_closure_upvalue_branch_return(
        &mut self,
        owner_id: rusty_js_gc::ObjectId,
        frame: &Frame<'_>,
    ) -> Option<Result<crate::value::Value, RuntimeError>> {
        let carrier = tagged_callable_upvalue_branch_return_live_cells(self, owner_id, frame)?;
        let rooted = carrier.rooted_selected_capture(self, frame)?;
        Some(Ok(rooted.selected))
    }

    pub(super) fn try_active_closure_generated_call1(
        &mut self,
        frame: &Frame<'_>,
        proto: std::rc::Rc<rusty_js_bytecode::compiler::FunctionProto>,
    ) -> Option<Result<crate::value::Value, RuntimeError>> {
        if frame.bytecode != proto.bytecode.as_slice()
            || !rusty_js_jit::tagged_callable_call1_bytecode_candidate(&proto)
        {
            return None;
        }
        let outcome =
            invoke_generated_call1_entry(self, &proto, frame.read_local(0), frame.read_local(1))?;
        consume_effectful_tagged_call_completion(self, outcome)
    }

    pub(super) fn try_active_selected_callee_multicall_return(
        &mut self,
        frame: &Frame<'_>,
    ) -> Option<crate::value::Value> {
        let selected = current_tagged_callable_selected_callee_provenance()?;
        match selected.unary_branch_sequence_selected_outcome(self, frame)? {
            TaggedCallableSelectedCalleeUnaryBranchSequenceOutcome::Return(value) => {
                trace_selected_callee_multicall_branch(self, "return", None);
                Some(value)
            }
            TaggedCallableSelectedCalleeUnaryBranchSequenceOutcome::TerminalCall {
                callee, ..
            } => {
                trace_selected_callee_multicall_branch(self, "terminal", Some(&callee));
                None
            }
        }
    }

    pub(super) fn active_selected_callee_branch_outcome_kind(
        &mut self,
        frame: &Frame<'_>,
    ) -> Option<&'static str> {
        let selected = current_tagged_callable_selected_callee_provenance()?;
        match selected.unary_branch_sequence_selected_outcome(self, frame)? {
            TaggedCallableSelectedCalleeUnaryBranchSequenceOutcome::Return(_) => Some("return"),
            TaggedCallableSelectedCalleeUnaryBranchSequenceOutcome::TerminalCall { .. } => {
                Some("terminal")
            }
        }
    }

    pub(super) fn try_active_selected_callee_object_like_predicate_result(
        &mut self,
        frame: &mut Frame<'_>,
    ) -> bool {
        let Some(selected) = current_tagged_callable_selected_callee_provenance() else {
            return false;
        };
        let Some(admission) = selected.first_unary_object_like_predicate_admission(self, frame)
        else {
            return false;
        };
        if frame.bytecode.get(frame.pc) != Some(&(1_u8)) {
            return false;
        }
        let Some(stack_start) = frame.operand_stack.len().checked_sub(2) else {
            return false;
        };
        let roots = admission.root_values();
        if frame.operand_stack.get(stack_start) != Some(&roots[0])
            || frame.operand_stack.get(stack_start + 1) != Some(&roots[1])
        {
            return false;
        }
        let result = Value::Boolean(admission.evaluate(self));
        frame.pc += 1;
        frame.operand_stack.truncate(stack_start);
        frame.push(result);
        true
    }

    pub(super) fn run_live_frame_packet(
        &mut self,
        packet: LiveFramePacket,
    ) -> Result<crate::value::Value, RuntimeError> {
        let LiveFramePacket {
            snapshot,
            creation_realm,
            creation_global,
            call_site,
            eval_arguments_forbidden,
        } = packet;
        let snapshot_root = self.push_frame_snapshot_roots(snapshot);
        let snapshot = snapshot_root._snapshot.as_ref();
        let mut frame = Frame::from(snapshot);
        let global_guard = self.capture_global_frame_guard();
        let prior_realm = self.current_realm;
        let mut entered_realm = None;
        let mut intrinsics_snapshot = None;
        if creation_realm != self.current_realm {
            entered_realm = Some(self.enter_realm(creation_realm));
        } else {
            intrinsics_snapshot = Some(self.swap_realm_intrinsics_only(creation_realm));
        }
        if let Some(global) = creation_global {
            self.apply_closure_creation_global_frame(global);
        }
        let pushed_call_site = call_site.is_some();
        if let Some(call_site) = call_site {
            self.call_chain.push(call_site);
        }
        let prior_eval_arguments_forbidden =
            self.replace_eval_arguments_forbidden(eval_arguments_forbidden);
        let result =
            self.run_snapshot_frame_with_module_url(snapshot, |rt| rt.run_frame(&mut frame));
        self.cleanup_eval_introduced_globals(&frame.eval_introduced_global_var_names);
        self.set_eval_arguments_forbidden(prior_eval_arguments_forbidden);
        if pushed_call_site {
            self.call_chain.pop();
        }
        global_guard.restore(self);
        if let Some(prior) = entered_realm {
            self.exit_realm(prior);
        } else if let Some(snapshot) = intrinsics_snapshot {
            self.restore_realm_intrinsics_only(snapshot);
        }
        debug_assert_eq!(self.current_realm, prior_realm);
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::{new_upvalue_cell, InternalKind, Object, Value};
    use rusty_js_bytecode::compiler::{UpvalueDescriptor, UpvalueSource};
    use rusty_js_bytecode::op::{encode_i32, encode_op, encode_u16, Op};
    use rusty_js_bytecode::{Constant, ConstantsPool};
    use std::sync::Mutex;

    static PACKET_IDENTITY_ENV_LOCK: Mutex<()> = Mutex::new(());

    fn packet_for(source: &str, rt: &Runtime) -> LiveFramePacket {
        let module = rusty_js_bytecode::compile_module(source).expect("compile packet probe");
        let mut frame = Frame::new_module(&module);
        frame.source_url = "file:///live-frame-packet.js";
        let mut snapshot = FrameSnapshot::from_frame(&frame, None);
        snapshot.creation_global = rt.global_object;
        LiveFramePacket {
            eval_arguments_forbidden: true,
            ..LiveFramePacket::from_snapshot(snapshot)
        }
    }

    #[test]
    fn upvalue_branch_carrier_requires_live_cells_and_rereads_mutation() {
        let mut rt = Runtime::new();
        rt.install_intrinsics();
        let Value::Object(owner_id) = rt
            .eval_source_globalish("(function(a, b) { return a; })".to_string())
            .expect("evaluate branch-return seed")
        else {
            panic!("branch-return seed should produce a closure");
        };
        let mut proto = match &rt.obj(owner_id).internal_kind {
            InternalKind::Closure(closure) => (**closure.proto).clone(),
            other => panic!("expected closure, got {other:?}"),
        };
        let mut bytecode = Vec::new();
        let local = |bytecode: &mut Vec<u8>, op: Op, slot| {
            encode_op(bytecode, op);
            encode_u16(bytecode, slot);
        };
        let jump = |bytecode: &mut Vec<u8>, op: Op, displacement| {
            encode_op(bytecode, op);
            encode_i32(bytecode, displacement);
        };
        local(&mut bytecode, Op::LoadLocal, 0);
        local(&mut bytecode, Op::LoadLocal, 1);
        encode_op(&mut bytecode, Op::StrictEq);
        jump(&mut bytecode, Op::JumpIfFalse, 8);
        local(&mut bytecode, Op::LoadUpvalue, 0);
        jump(&mut bytecode, Op::Jump, 3);
        local(&mut bytecode, Op::LoadUpvalue, 1);
        encode_op(&mut bytecode, Op::Return);
        encode_op(&mut bytecode, Op::ReturnUndef);
        assert_eq!(bytecode.len(), 25);
        proto.bytecode = bytecode;
        proto.params = 2;
        proto.locals.truncate(2);
        proto.upvalues = (0..2)
            .map(|slot| UpvalueDescriptor {
                source: UpvalueSource::Local(slot),
                name: format!("capture{slot}"),
                is_fn_self_name: false,
            })
            .collect();
        proto.rest_param_slot = None;
        proto.arguments_slot = None;
        proto.is_async = false;
        proto.is_generator = false;
        let upvalues = vec![
            new_upvalue_cell(Value::Number(11.0)),
            new_upvalue_cell(Value::Number(29.0)),
        ];
        let InternalKind::Closure(closure) = &mut rt.obj_mut(owner_id).internal_kind else {
            unreachable!("seed remains a closure");
        };
        closure.proto = std::rc::Rc::new(proto.clone()).into();
        closure.upvalues = upvalues.clone();
        closure.captured_bindings.clear();
        assert!(rusty_js_jit::tagged_callable_upvalue_branch_return_plan(&closure.proto).is_some());
        let module = rusty_js_bytecode::compile_module("").expect("compile empty frame seed");
        let base = Frame::new_module(&module);
        let mut snapshot = FrameSnapshot::from_frame(&base, None);
        snapshot.bytecode = proto.bytecode.clone();
        snapshot.locals = vec![Value::Number(3.0), Value::Number(3.0)];
        snapshot.param_count = 2;
        snapshot.upvalues = upvalues.clone();
        snapshot.executing_function = Some(owner_id);
        let frame = Frame::from(&snapshot);

        let carrier = tagged_callable_upvalue_branch_return_live_cells(&rt, owner_id, &frame)
            .expect("the ordinary closure frame must retain its live capture cells");
        assert_eq!(carrier.strict_eq_result(&rt, &frame), Some(true));
        assert_eq!(
            carrier.live_capture_values(&rt, &frame),
            Some((Value::Number(11.0), Value::Number(29.0)))
        );
        assert!(matches!(
            rt.try_active_closure_upvalue_branch_return(owner_id, &frame),
            Some(Ok(Value::Number(value))) if value == 11.0
        ));
        *upvalues[0].borrow_mut() = Value::Number(41.0);
        assert_eq!(
            carrier.live_capture_values(&rt, &frame),
            Some((Value::Number(41.0), Value::Number(29.0))),
            "the carrier guards capture identity and must not freeze mutable capture values"
        );

        let mut wrong_snapshot = snapshot.clone();
        wrong_snapshot.upvalues[0] = new_upvalue_cell(Value::Number(41.0));
        let wrong_frame = Frame::from(&wrong_snapshot);
        assert!(
            tagged_callable_upvalue_branch_return_live_cells(&rt, owner_id, &wrong_frame).is_none(),
            "equal capture values in a different cell cannot borrow the live carrier"
        );
        assert!(
            !carrier.matches_live(&rt, &wrong_frame),
            "the admitted carrier must reject a substituted capture cell"
        );

        let mut nan_snapshot = snapshot.clone();
        nan_snapshot.locals = vec![Value::Number(f64::NAN), Value::Number(f64::NAN)];
        let nan_frame = Frame::from(&nan_snapshot);
        let nan_carrier =
            tagged_callable_upvalue_branch_return_live_cells(&rt, owner_id, &nan_frame)
                .expect("NaN remains an admitted tagged input domain");
        assert_eq!(
            nan_carrier.strict_eq_result(&rt, &nan_frame),
            Some(false),
            "the carrier must use canonical JavaScript StrictEq rather than host float equality"
        );

        let selected_object = rt.alloc_object(Object::new_ordinary());
        *upvalues[0].borrow_mut() = Value::Object(selected_object);
        let rooted = carrier
            .rooted_selected_capture(&mut rt, &frame)
            .expect("the live true capture should root before a prospective return extent");
        rt.collect();
        assert!(rt.heap.get(selected_object).is_some());
        assert_eq!(rooted.selected, Value::Object(selected_object));
    }

    #[test]
    fn object_like_predicate_admission_uses_runtime_typeof_domain() {
        let mut rt = Runtime::new();
        let object = rt.alloc_object(Object::new_ordinary());
        let plan = rusty_js_jit::TaggedCallableObjectLikePredicateBodyPlan {
            input_local: 0,
            return_pc: 22,
        };
        let admission = TaggedCallableSelectedCalleeObjectLikePredicateAdmission {
            plan,
            predicate: Value::Undefined,
            input: Value::Object(object),
        };
        assert!(admission.evaluate(&rt));
        assert_eq!(
            admission.root_values(),
            [Value::Undefined, Value::Object(object)]
        );
        for value in [Value::Undefined, Value::Boolean(false), Value::Number(0.0)] {
            let contrast = TaggedCallableSelectedCalleeObjectLikePredicateAdmission {
                plan,
                predicate: Value::Undefined,
                input: value,
            };
            assert!(!contrast.evaluate(&rt));
        }
        let table_entry = TaggedCallableSelectedCalleeUnaryEdgeTableEntry {
            target: TaggedCallableSelectedCalleeUnaryTargetKind::ObjectLike,
            edge_index: 0,
            call_pc: 6,
            resume_pc: 8,
            callee: Value::Undefined,
            argument: Value::Object(object),
            operand_stack_prefix_len: 0,
            fallback: None,
        };
        assert_eq!(table_entry.pure_total_result(&rt), Some(true));
        let non_object = TaggedCallableSelectedCalleeUnaryEdgeTableEntry {
            argument: Value::Undefined,
            ..table_entry
        };
        assert_eq!(non_object.pure_total_result(&rt), Some(false));
    }

    #[test]
    fn primitive_prefix_outcome_retains_nonprimitive_fallback() {
        let mut rt = Runtime::new();
        let object = rt.alloc_object(Object::new_ordinary());
        let plan = rusty_js_jit::TaggedCallablePrimitivePrefixCallBodyPlan {
            input_local: 0,
            type_local: 1,
            fallback_callee_upvalue: 0,
            fallback_call_pc: 80,
            fallback_resume_pc: 82,
            primitive_return_pc: 72,
        };
        for input in [Value::Number(1.0), Value::Boolean(true)] {
            let admission = TaggedCallableSelectedCalleePrimitivePrefixCallAdmission {
                plan,
                target: Value::Undefined,
                input,
                fallback: Value::Undefined,
            };
            assert_eq!(
                admission.outcome(&rt),
                TaggedCallablePrimitivePrefixOutcome::ReturnTrue
            );
        }
        for input in [Value::Undefined, Value::Null, Value::Object(object)] {
            let admission = TaggedCallableSelectedCalleePrimitivePrefixCallAdmission {
                plan,
                target: Value::Undefined,
                input,
                fallback: Value::Undefined,
            };
            assert_eq!(
                admission.outcome(&rt),
                TaggedCallablePrimitivePrefixOutcome::Fallback
            );
        }
        let admitted = TaggedCallableSelectedCalleePrimitivePrefixCallAdmission {
            plan,
            target: Value::Boolean(false),
            input: Value::Number(1.0),
            fallback: Value::Undefined,
        };
        let prepared = admitted
            .prepare_return(&rt)
            .expect("primitive input should prepare only an identity record");
        assert!(prepared.matches_post_prelude(&Value::Boolean(false), &[Value::Number(1.0)]));
        assert!(!prepared.matches_post_prelude(&Value::Boolean(true), &[Value::Number(1.0)]));
        assert!(!prepared.matches_post_prelude(&Value::Boolean(false), &[]));
        let table_entry = TaggedCallableSelectedCalleeUnaryEdgeTableEntry {
            target: TaggedCallableSelectedCalleeUnaryTargetKind::PrimitivePrefix,
            edge_index: 0,
            call_pc: 6,
            resume_pc: 8,
            callee: Value::Undefined,
            argument: Value::Number(1.0),
            operand_stack_prefix_len: 0,
            fallback: Some(Value::Undefined),
        };
        assert_eq!(table_entry.pure_total_result(&rt), None);
    }

    #[test]
    fn percent_hex_admission_is_closure_and_proto_bound_without_execution() {
        let mut rt = Runtime::new();
        rt.install_intrinsics();
        let Value::Object(callee_id) = rt
            .eval_source_globalish("(function(code, accumulator) { return code; })".to_string())
            .expect("evaluate percent-hex seed")
        else {
            panic!("percent-hex seed should return a closure");
        };
        let mut proto = match &rt.obj(callee_id).internal_kind {
            InternalKind::Closure(closure) => (**closure.proto).clone(),
            other => panic!("expected percent-hex seed closure, got {other:?}"),
        };
        let mut bytecode = Vec::new();
        let local = |bytecode: &mut Vec<u8>, op: Op, slot| {
            encode_op(bytecode, op);
            encode_u16(bytecode, slot);
        };
        let i32 = |bytecode: &mut Vec<u8>, value| {
            encode_op(bytecode, Op::PushI32);
            encode_i32(bytecode, value);
        };
        encode_op(&mut bytecode, Op::PushLiteral);
        encode_u16(&mut bytecode, 0);
        local(&mut bytecode, Op::InitLocal, 1);
        encode_op(&mut bytecode, Op::PushLiteral);
        encode_u16(&mut bytecode, 1);
        local(&mut bytecode, Op::LoadLocal, 1);
        local(&mut bytecode, Op::LoadLocal, 0);
        i32(&mut bytecode, 4);
        encode_op(&mut bytecode, Op::Shr);
        i32(&mut bytecode, 15);
        encode_op(&mut bytecode, Op::BitAnd);
        encode_op(&mut bytecode, Op::GetIndex);
        encode_op(&mut bytecode, Op::Add);
        local(&mut bytecode, Op::LoadLocal, 1);
        local(&mut bytecode, Op::LoadLocal, 0);
        i32(&mut bytecode, 15);
        encode_op(&mut bytecode, Op::BitAnd);
        encode_op(&mut bytecode, Op::GetIndex);
        encode_op(&mut bytecode, Op::Add);
        encode_op(&mut bytecode, Op::Return);
        encode_op(&mut bytecode, Op::ReturnUndef);
        assert_eq!(bytecode.len(), 45);
        proto.bytecode = bytecode;
        proto.params = 1;
        proto.locals.truncate(2);
        let mut constants = ConstantsPool::new();
        assert_eq!(
            constants.intern_literal(Constant::String("%".to_string())),
            0
        );
        assert_eq!(
            constants.intern_literal(Constant::String("0123456789ABCDEF".to_string())),
            1
        );
        proto.constants = constants;
        proto.upvalues.clear();
        proto.rest_param_slot = None;
        proto.arguments_slot = None;
        proto.is_async = false;
        proto.is_generator = false;
        let InternalKind::Closure(closure) = &mut rt.obj_mut(callee_id).internal_kind else {
            unreachable!("seed remains a closure");
        };
        closure.proto = Rc::new(proto).into();
        let callee = Value::Object(callee_id);
        let admission = tagged_callable_percent_hex_string_admission(&rt, &callee)
            .expect("exact closure should admit");
        assert_eq!(admission.plan.return_pc, 43);
        assert!(admission.still_valid(&rt, &callee));
        assert!(tagged_callable_percent_hex_string_admission(&rt, &Value::Number(1.0)).is_none());

        let module = rusty_js_bytecode::compile_module("f(1);").expect("compile caller frame");
        let mut frame = Frame::new_module(&module);
        let site_pc = frame
            .bytecode
            .iter()
            .position(|byte| *byte == Op::Call as u8)
            .expect("ordinary call site");
        assert_eq!(frame.bytecode[site_pc + 1], 1);
        frame.pc = site_pc + 2;
        let numeric_record = OrdinaryOpCallPreEffectRecord::capture(
            &frame,
            site_pc,
            1,
            &callee,
            &[Value::Number(0x2c as f64)],
        )
        .expect("ordinary numeric call prelude");
        let rooted =
            rooted_tagged_callable_percent_hex_string_call(&mut rt, admission, numeric_record)
                .expect("exact numeric call should root");
        let generated = rooted
            .invoke_generated(&mut rt)
            .expect("generated percent-hex witness should return a status");
        let TaggedCallableEntryOutcome::Normal(result) = generated else {
            panic!("numeric percent-hex witness should complete normally");
        };
        assert!(matches!(&result, Value::String(text) if text.as_str() == "%2C"));
        rooted.commit_normal(&mut frame, result);
        assert!(
            matches!(frame.operand_stack.as_slice(), [Value::String(text)] if text.as_str() == "%2C")
        );

        let mut refusal_frame = Frame::new_module(&module);
        refusal_frame.pc = site_pc + 2;
        let string_record = OrdinaryOpCallPreEffectRecord::capture(
            &refusal_frame,
            site_pc,
            1,
            &callee,
            &[Value::String(Rc::new(crate::value::JsString::from("44")))],
        )
        .expect("ordinary string call prelude");
        let fresh_admission = tagged_callable_percent_hex_string_admission(&rt, &callee)
            .expect("exact closure remains admissible");
        assert!(rooted_tagged_callable_percent_hex_string_call(
            &mut rt,
            fresh_admission,
            string_record,
        )
        .is_none());
    }

    #[test]
    fn packet_restores_outer_context_after_normal_and_abrupt_execution() {
        let mut rt = Runtime::new();
        rt.install_intrinsics();
        let prior_global = rt.global_object;
        let prior_frame_global = rt.current_frame_global;
        let prior_realm = rt.current_realm;
        let prior_module_depth = rt.current_module_url.len();
        let prior_call_depth = rt.call_chain.len();
        assert!(!rt.eval_arguments_forbidden());

        assert!(rt.run_live_frame_packet(packet_for("1;", &rt)).is_ok());
        assert!(matches!(
            rt.run_live_frame_packet(packet_for("throw 'packet';", &rt)),
            Err(RuntimeError::Thrown(_))
        ));
        assert_eq!(rt.global_object, prior_global);
        assert_eq!(rt.current_frame_global, prior_frame_global);
        assert_eq!(rt.current_realm, prior_realm);
        assert_eq!(rt.current_module_url.len(), prior_module_depth);
        assert_eq!(rt.call_chain.len(), prior_call_depth);
        assert!(!rt.eval_arguments_forbidden());
    }

    #[test]
    fn committed_call_carrier_places_one_normal_result_at_prelude_resume() {
        let module = rusty_js_bytecode::compile_module("0;").expect("compile frame");
        let mut frame = Frame::new_module(&module);
        frame.pc = 17;
        frame.operand_stack.push(Value::Number(1.0));
        let continuation = LiveFrameCommittedCallContinuation::capture(&frame, 15);
        continuation.commit_normal(&mut frame, Value::Number(2.0));
        assert_eq!(frame.pc, 17);
        assert_eq!(
            frame.operand_stack,
            vec![Value::Number(1.0), Value::Number(2.0)]
        );
    }

    #[test]
    fn committed_call_carrier_preserves_frame_on_abrupt_completion() {
        let module = rusty_js_bytecode::compile_module("0;").expect("compile frame");
        let mut frame = Frame::new_module(&module);
        frame.pc = 40;
        frame.operand_stack.push(Value::Number(1.0));
        let continuation = LiveFrameCommittedCallContinuation::capture(&frame, 38);
        let error = continuation.commit_abrupt(
            &frame,
            RuntimeError::Thrown(Value::String(std::rc::Rc::new(
                crate::value::JsString::from("abrupt"),
            ))),
        );
        assert!(matches!(
            error,
            RuntimeError::Thrown(Value::String(value)) if value.as_str() == "abrupt"
        ));
        assert_eq!(frame.pc, 40);
        assert_eq!(frame.operand_stack, vec![Value::Number(1.0)]);
    }

    #[test]
    fn ordinary_op_call_record_binds_exact_prelude_and_single_completion() {
        let module = rusty_js_bytecode::compile_module("function f(x) { return x; } f(1);")
            .expect("compile call frame");
        let mut frame = Frame::new_module(&module);
        let site_pc = frame
            .bytecode
            .iter()
            .position(|byte| *byte == Op::Call as u8)
            .expect("ordinary call site");
        assert_eq!(frame.bytecode[site_pc + 1], 1);
        frame.pc = site_pc + 2;
        let callee = Value::Number(11.0);
        let args = [Value::Number(7.0)];
        let record = OrdinaryOpCallPreEffectRecord::capture(&frame, site_pc, 1, &callee, &args)
            .expect("exact ordinary prelude");
        assert_eq!(record.site_pc, site_pc);
        assert_eq!(record.resume_pc, site_pc + 2);
        assert_eq!(record.callee, callee);
        assert_eq!(record.arguments, args);
        assert!(
            OrdinaryOpCallPreEffectRecord::capture(&frame, site_pc, 0, &callee, &args).is_none()
        );

        let mut runtime = Runtime::new();
        assert_eq!(
            record.lifecycle_facts(&runtime, &frame),
            Some(GenericPostPreludeCallLifecycleFacts {
                call_depth: 0,
                depth_admitted: true,
                caller_realm: 0,
                caller_global: runtime.global_object,
                caller_frame_global: None,
                caller_module_urls: Vec::new(),
                caller_frame_source_urls: Vec::new(),
                caller_eval_template_instances: Vec::new(),
                caller_eval_arguments_forbidden: false,
                caller_call_chain_depth: 0,
                caller_call_chain_top: None,
                pending_new_target: false,
                ambient_new_target: false,
                pending_tail_call: false,
                callee_compartment_continuation: false,
                active_compartment_continuation: false,
            })
        );
        let policy_callee = runtime.alloc_object(Object::new_ordinary());
        let policy = crate::interp::CompartmentContinuationPolicy {
            compartment_id: 29,
            realm: 3,
            deadline: None,
            step_budget: Some(31),
        };
        runtime.register_compartment_continuation_policy(policy_callee, policy);
        let policy_record = OrdinaryOpCallPreEffectRecord::capture(
            &frame,
            site_pc,
            1,
            &Value::Object(policy_callee),
            &args,
        )
        .expect("exact policy-bearing prelude");
        assert!(
            policy_record
                .lifecycle_facts(&runtime, &frame)
                .expect("policy record remains bound")
                .callee_compartment_continuation
        );
        runtime.set_active_compartment_continuation_policy(Some(policy));
        assert!(
            policy_record
                .lifecycle_facts(&runtime, &frame)
                .expect("active policy remains observable")
                .active_compartment_continuation
        );
        runtime.set_active_compartment_continuation_policy(None);
        frame.pc += 1;
        assert!(record.lifecycle_facts(&runtime, &frame).is_none());
        frame.pc -= 1;
        runtime.pending_new_target = Some(Value::Number(17.0));
        runtime.current_new_target = Some(Value::Number(18.0));
        runtime.pending_tail_call = Some((
            Value::Number(19.0),
            Value::Undefined,
            vec![Value::Number(23.0)],
        ));
        let facts = record
            .lifecycle_facts(&runtime, &frame)
            .expect("the exact prelude record remains bound across state observation");
        assert!(facts.pending_new_target);
        assert!(facts.ambient_new_target);
        assert!(facts.pending_tail_call);
        runtime.pending_new_target = None;
        runtime.current_new_target = None;
        runtime.pending_tail_call = None;
        runtime.call_depth = 16_384;
        assert!(
            !record
                .lifecycle_facts(&runtime, &frame)
                .expect("depth refusal remains observable")
                .depth_admitted
        );
        runtime.call_depth = 0;
        record
            .root(&mut runtime)
            .commit_normal(&mut frame, Value::Number(13.0));
        assert_eq!(frame.pc, site_pc + 2);
        assert_eq!(frame.operand_stack, vec![Value::Number(13.0)]);
    }

    #[test]
    fn generic_live_target_descriptor_materializes_plain_formals_without_entry_authority() {
        let mut runtime = Runtime::new();
        runtime.install_intrinsics();
        let Value::Object(callee) = runtime
            .eval_source_globalish("(function(a, b, c, d, e) { return a; })".to_string())
            .expect("evaluate five-formal closure")
        else {
            panic!("five-formal closure should be callable");
        };
        let module = rusty_js_bytecode::compile_module("f(1, 2, 3, 4);")
            .expect("compile four-actual call frame");
        let mut frame = Frame::new_module(&module);
        let site_pc = frame
            .bytecode
            .iter()
            .position(|byte| *byte == Op::Call as u8)
            .expect("ordinary call site");
        frame.pc = site_pc + 2;
        let record = OrdinaryOpCallPreEffectRecord::capture(
            &frame,
            site_pc,
            4,
            &Value::Object(callee),
            &[
                Value::Number(1.0),
                Value::Number(2.0),
                Value::Number(3.0),
                Value::Number(4.0),
            ],
        )
        .expect("ordinary plain-call prelude");
        let descriptor = record
            .generic_live_target_descriptor(&runtime, &frame)
            .expect("plain closure should admit a read-only descriptor");
        assert!(descriptor.still_valid(&runtime, &frame, &record));
        let bindings = descriptor
            .plain_formal_argument_bindings(&record)
            .expect("plain formal slots should be describable");
        assert_eq!(bindings.len(), 5);
        for (slot, expected) in [1.0, 2.0, 3.0, 4.0].into_iter().enumerate() {
            assert_eq!(bindings[slot].slot, slot);
            assert_eq!(bindings[slot].value, Value::Number(expected));
            assert!(bindings[slot].undefined_origin.is_none());
        }
        assert_eq!(bindings[4].slot, 4);
        assert!(matches!(bindings[4].value, Value::Undefined));
        assert!(matches!(
            bindings[4].undefined_origin.as_ref(),
            Some(UndefinedOrigin::MissingParameter { parameter, at: None })
                if parameter.as_ref() == "e"
        ));
        let rooted = record
            .clone()
            .root(&mut runtime)
            .into_plain_formal_argument_bindings(&descriptor, &runtime, &frame)
            .expect("the unchanged plain-call descriptor should root its bindings");
        assert_eq!(rooted.bindings.len(), 5);
        assert!(rooted.still_valid(&descriptor, &runtime, &frame));
        let original_realm = runtime.current_realm;
        runtime.current_realm = original_realm.saturating_add(1);
        assert!(
            !rooted.still_valid(&descriptor, &runtime, &frame),
            "a rooted payload cannot outlive its caller dynamic extent"
        );
        runtime.current_realm = original_realm;
        assert!(rooted.still_valid(&descriptor, &runtime, &frame));

        let Value::Object(arrow) = runtime
            .eval_source_globalish("((a, b, c, d, e) => a)".to_string())
            .expect("evaluate five-formal arrow closure")
        else {
            panic!("five-formal arrow closure should be callable");
        };
        let arrow_record = OrdinaryOpCallPreEffectRecord::capture(
            &frame,
            site_pc,
            4,
            &Value::Object(arrow),
            &[
                Value::Number(1.0),
                Value::Number(2.0),
                Value::Number(3.0),
                Value::Number(4.0),
            ],
        )
        .expect("ordinary arrow-call prelude");
        let arrow_descriptor = arrow_record
            .generic_live_target_descriptor(&runtime, &frame)
            .expect("generic descriptor records an arrow target before a consumer selects it");
        assert!(
            arrow_descriptor
                .plain_formal_argument_bindings(&arrow_record)
                .is_none(),
            "plain formal carrier must refuse lexical-this frame construction"
        );

        let InternalKind::Closure(closure) = &mut runtime.obj_mut(callee).internal_kind else {
            panic!("plain closure remains a closure");
        };
        let mut rest_proto = (**closure.proto).clone();
        rest_proto.rest_param_slot = Some(4);
        closure.proto = Rc::new(rest_proto).into();
        let rest_descriptor = record
            .generic_live_target_descriptor(&runtime, &frame)
            .expect("rest mutation can form a fresh read-only descriptor");
        assert!(
            rest_descriptor
                .plain_formal_argument_bindings(&record)
                .is_none(),
            "rest-frame installation remains outside the plain formal carrier"
        );
    }

    #[test]
    fn generic_live_target_descriptor_revalidates_closure_cells_and_extent() {
        let mut runtime = Runtime::new();
        runtime.install_intrinsics();
        let Value::Object(callee) = runtime
            .eval_source_globalish("(function(a) { return a; })".to_string())
            .expect("evaluate captured closure")
        else {
            panic!("captured closure should be callable");
        };
        let mut proto = match &runtime.obj(callee).internal_kind {
            InternalKind::Closure(closure) => (**closure.proto).clone(),
            other => panic!("expected closure, got {other:?}"),
        };
        proto.upvalues = vec![UpvalueDescriptor {
            source: UpvalueSource::Local(0),
            name: "capture".to_string(),
            is_fn_self_name: false,
        }];
        let capture = new_upvalue_cell(Value::Number(1.0));
        let InternalKind::Closure(closure) = &mut runtime.obj_mut(callee).internal_kind else {
            panic!("seed remains a closure");
        };
        closure.proto = Rc::new(proto).into();
        closure.upvalues = vec![capture.clone()];
        closure.captured_bindings.clear();
        let module = rusty_js_bytecode::compile_module("f(1);").expect("compile call frame");
        let mut frame = Frame::new_module(&module);
        let site_pc = frame
            .bytecode
            .iter()
            .position(|byte| *byte == Op::Call as u8)
            .expect("ordinary call site");
        frame.pc = site_pc + 2;
        let record = OrdinaryOpCallPreEffectRecord::capture(
            &frame,
            site_pc,
            1,
            &Value::Object(callee),
            &[Value::Number(3.0)],
        )
        .expect("ordinary captured-closure prelude");
        let descriptor = record
            .generic_live_target_descriptor(&runtime, &frame)
            .expect("ordinary closure should admit a read-only descriptor");
        assert!(descriptor.still_valid(&runtime, &frame, &record));

        let original_cell = capture;
        *original_cell.borrow_mut() = Value::Number(2.0);
        assert!(descriptor.still_valid(&runtime, &frame, &record));
        let InternalKind::Closure(closure) = &mut runtime.obj_mut(callee).internal_kind else {
            panic!("captured closure remains a closure");
        };
        closure.upvalues[0] = new_upvalue_cell(Value::Number(2.0));
        assert!(!descriptor.still_valid(&runtime, &frame, &record));

        let descriptor = record
            .generic_live_target_descriptor(&runtime, &frame)
            .expect("replacement cell can form a fresh descriptor");
        runtime.pending_new_target = Some(Value::Number(1.0));
        assert!(!descriptor.still_valid(&runtime, &frame, &record));
        runtime.pending_new_target = None;
        assert!(descriptor.still_valid(&runtime, &frame, &record));

        let original_realm = runtime.current_realm;
        runtime.current_realm = original_realm.saturating_add(1);
        assert!(!descriptor.still_valid(&runtime, &frame, &record));
        runtime.current_realm = original_realm;

        let alternate_global = runtime.alloc_object(Object::new_ordinary());
        let original_global = runtime.global_object;
        runtime.global_object = Some(alternate_global);
        assert!(!descriptor.still_valid(&runtime, &frame, &record));
        runtime.global_object = original_global;

        let original_frame_global = runtime.current_frame_global;
        runtime.current_frame_global = Some(alternate_global);
        assert!(!descriptor.still_valid(&runtime, &frame, &record));
        runtime.current_frame_global = original_frame_global;
        assert!(descriptor.still_valid(&runtime, &frame, &record));

        runtime
            .current_module_url
            .push("file:///other.mjs".to_string());
        assert!(!descriptor.still_valid(&runtime, &frame, &record));
        runtime.current_module_url.pop();
        runtime
            .current_frame_source_url
            .push("file:///other-frame.mjs".to_string());
        assert!(!descriptor.still_valid(&runtime, &frame, &record));
        runtime.current_frame_source_url.pop();
        runtime
            .current_eval_template_instance
            .push("other-template".to_string());
        assert!(!descriptor.still_valid(&runtime, &frame, &record));
        runtime.current_eval_template_instance.pop();
        let prior_eval_arguments_forbidden = runtime.eval_arguments_forbidden();
        runtime.set_eval_arguments_forbidden(true);
        assert!(!descriptor.still_valid(&runtime, &frame, &record));
        runtime.set_eval_arguments_forbidden(prior_eval_arguments_forbidden);
        assert!(descriptor.still_valid(&runtime, &frame, &record));

        let call_chain_proto = match &runtime.obj(callee).internal_kind {
            InternalKind::Closure(closure) => closure.proto.proto_rc(),
            other => panic!("captured closure remains callable, got {other:?}"),
        };
        runtime.call_chain.push(CallSite {
            function: callee,
            proto: call_chain_proto,
            arguments_object: None,
            legacy_arguments_values: None,
            pc: 0,
            accessor_stack_label: None,
            tail_predecessors: Vec::new(),
        });
        assert!(!descriptor.still_valid(&runtime, &frame, &record));
        runtime.call_chain.pop();
        assert!(descriptor.still_valid(&runtime, &frame, &record));

        let InternalKind::Closure(closure) = &mut runtime.obj_mut(callee).internal_kind else {
            panic!("captured closure remains a closure");
        };
        closure.proto = Rc::new((**closure.proto).clone()).into();
        assert!(!descriptor.still_valid(&runtime, &frame, &record));
    }

    #[test]
    fn ordinary_op_call_record_roots_generic_values_and_preserves_abrupt_frame() {
        let module = rusty_js_bytecode::compile_module("function f(x) { return x; } f(1);")
            .expect("compile call frame");
        let mut frame = Frame::new_module(&module);
        let site_pc = frame
            .bytecode
            .iter()
            .position(|byte| *byte == Op::Call as u8)
            .expect("ordinary call site");
        frame.pc = site_pc + 2;
        frame.operand_stack.push(Value::Number(3.0));

        let mut runtime = Runtime::new();
        let callee = runtime.alloc_object(Object::new_ordinary());
        let argument = runtime.alloc_object(Object::new_ordinary());
        let record = OrdinaryOpCallPreEffectRecord::capture(
            &frame,
            site_pc,
            1,
            &Value::Object(callee),
            &[Value::Object(argument)],
        )
        .expect("exact generic prelude should capture");

        let abrupt = record.root(&mut runtime).commit_abrupt(
            &frame,
            RuntimeError::Thrown(Value::String(std::rc::Rc::new(
                crate::value::JsString::from("ordinary-record-abrupt"),
            ))),
        );
        assert!(matches!(
            abrupt,
            RuntimeError::Thrown(Value::String(value)) if value.as_str() == "ordinary-record-abrupt"
        ));
        assert_eq!(frame.pc, site_pc + 2);
        assert_eq!(frame.operand_stack, vec![Value::Number(3.0)]);

        let record = OrdinaryOpCallPreEffectRecord::capture(
            &frame,
            site_pc,
            1,
            &Value::Object(callee),
            &[Value::Object(argument)],
        )
        .expect("a second uncommitted record should still admit");
        let rooted = record.root(&mut runtime);
        runtime.collect();
        assert!(runtime.heap.get(callee).is_some());
        assert!(runtime.heap.get(argument).is_some());
        rooted.commit_normal(&mut frame, Value::Boolean(true));
        assert_eq!(frame.pc, site_pc + 2);
        assert_eq!(
            frame.operand_stack,
            vec![Value::Number(3.0), Value::Boolean(true)]
        );
    }

    #[test]
    fn packet_tagged_generic_call_carrier_roots_operands_and_handoffs_once() {
        let mut rt = Runtime::new();
        let module = rusty_js_bytecode::compile_module("0;").expect("compile packet frame");
        let mut packet_frame = Frame::new_module(&module);
        let callee = rt.alloc_object(Object::new_ordinary());
        packet_frame.locals.push(Value::Object(callee));
        packet_frame.locals.push(Value::Number(7.0));
        let packet = LiveFramePacket::from_snapshot(FrameSnapshot::from_frame(&packet_frame, None));

        let mut normal_frame = Frame::new_module(&module);
        normal_frame.pc = 22;
        normal_frame.operand_stack.push(Value::Number(1.0));
        let carrier = packet
            .capture_rooted_tagged_generic_call(
                &mut rt,
                &normal_frame,
                20,
                &Value::Object(callee),
                LiveFramePacketValueLocation::Local(0),
                &[LiveFramePacketValueLocation::Local(1)],
            )
            .expect("matching packet operands should admit the inert carrier");
        assert_eq!(carrier.operands.callee, Value::Object(callee));
        assert_eq!(carrier.operands.arguments, vec![Value::Number(7.0)]);
        rt.collect();
        assert!(
            rt.heap.get(callee).is_some(),
            "the carrier must root the callee"
        );
        let mut result = None;
        let mut normal_invocations = 0;
        carrier
            .invoke_and_commit(&mut rt, &mut normal_frame, |runtime, operands| {
                normal_invocations += 1;
                assert_eq!(operands.callee, Value::Object(callee));
                assert_eq!(operands.arguments, vec![Value::Number(7.0)]);
                runtime.collect();
                assert!(runtime.heap.get(callee).is_some());
                let value = runtime.alloc_object(Object::new_ordinary());
                result = Some(value);
                Ok(Value::Object(value))
            })
            .expect("the supplied normal invocation should commit once");
        assert_eq!(normal_invocations, 1);
        let result = result.expect("the normal invocation should produce a result");
        assert_eq!(normal_frame.pc, 22);
        assert_eq!(
            normal_frame.operand_stack,
            vec![Value::Number(1.0), Value::Object(result)]
        );

        let mut abrupt_frame = Frame::new_module(&module);
        abrupt_frame.pc = 42;
        abrupt_frame.operand_stack.push(Value::Number(3.0));
        let abrupt_carrier = packet
            .capture_rooted_tagged_generic_call(
                &mut rt,
                &abrupt_frame,
                40,
                &Value::Object(callee),
                LiveFramePacketValueLocation::Local(0),
                &[LiveFramePacketValueLocation::Local(1)],
            )
            .expect("the abrupt carrier still only captures state");
        let mut abrupt_invocations = 0;
        let abrupt = abrupt_carrier
            .invoke_and_commit(&mut rt, &mut abrupt_frame, |_runtime, operands| {
                abrupt_invocations += 1;
                assert_eq!(operands.callee, Value::Object(callee));
                Err(RuntimeError::Thrown(Value::String(std::rc::Rc::new(
                    crate::value::JsString::from("tagged-generic-abrupt"),
                ))))
            })
            .expect_err("the supplied abrupt invocation should escape");
        assert_eq!(abrupt_invocations, 1);
        assert!(matches!(
            abrupt,
            RuntimeError::Thrown(Value::String(value)) if value.as_str() == "tagged-generic-abrupt"
        ));
        assert_eq!(abrupt_frame.pc, 42);
        assert_eq!(abrupt_frame.operand_stack, vec![Value::Number(3.0)]);

        assert!(packet
            .capture_rooted_tagged_generic_call(
                &mut rt,
                &abrupt_frame,
                40,
                &Value::Number(0.0),
                LiveFramePacketValueLocation::Local(0),
                &[LiveFramePacketValueLocation::Local(1)],
            )
            .is_none());
    }

    #[test]
    fn packet_tagged_generic_call_uses_ordinary_call_front_door() {
        let mut rt = Runtime::new();
        let module = rusty_js_bytecode::compile_module("0;").expect("compile packet frame");
        let native = rt.alloc_object(crate::intrinsics::make_native(
            "packetReturn",
            |_rt, args| Ok(args.first().cloned().unwrap_or(Value::Undefined)),
        ));
        let mut packet_frame = Frame::new_module(&module);
        packet_frame.locals.push(Value::Object(native));
        packet_frame.locals.push(Value::Number(9.0));
        let packet = LiveFramePacket::from_snapshot(FrameSnapshot::from_frame(&packet_frame, None));
        let mut caller = Frame::new_module(&module);
        caller.pc = 22;
        caller.operand_stack.push(Value::Boolean(true));
        packet
            .capture_rooted_tagged_generic_call(
                &mut rt,
                &caller,
                20,
                &Value::Object(native),
                LiveFramePacketValueLocation::Local(0),
                &[LiveFramePacketValueLocation::Local(1)],
            )
            .expect("ordinary native target should admit")
            .invoke_through_ordinary_call_front_door(&mut rt, &mut caller)
            .expect("ordinary front door should complete normally");
        assert_eq!(caller.pc, 22);
        assert_eq!(
            caller.operand_stack,
            vec![Value::Boolean(true), Value::Number(9.0)]
        );
    }

    fn equality_body_bytecode() -> Vec<u8> {
        let mut bytecode = Vec::new();
        let load_local = |bytecode: &mut Vec<u8>, slot| {
            encode_op(bytecode, Op::LoadLocal);
            encode_u16(bytecode, slot);
        };
        let load_upvalue = |bytecode: &mut Vec<u8>, slot| {
            encode_op(bytecode, Op::LoadUpvalue);
            encode_u16(bytecode, slot);
        };
        let call = |bytecode: &mut Vec<u8>, argc| {
            encode_op(bytecode, Op::Call);
            bytecode.push(argc);
        };
        let branch = |bytecode: &mut Vec<u8>, offset| {
            encode_op(bytecode, Op::JumpIfTrueKeep);
            encode_i32(bytecode, offset);
        };
        for (upvalue, slot) in [(true, 0), (false, 0), (false, 1), (true, 1), (true, 2)] {
            if upvalue {
                load_upvalue(&mut bytecode, slot);
            } else {
                load_local(&mut bytecode, slot);
            }
        }
        call(&mut bytecode, 4);
        branch(&mut bytecode, 18);
        encode_op(&mut bytecode, Op::Pop);
        for (upvalue, slot) in [(true, 0), (false, 0), (false, 1), (true, 3), (true, 4)] {
            if upvalue {
                load_upvalue(&mut bytecode, slot);
            } else {
                load_local(&mut bytecode, slot);
            }
        }
        call(&mut bytecode, 4);
        branch(&mut bytecode, 21);
        encode_op(&mut bytecode, Op::Pop);
        for (upvalue, slot) in [
            (true, 0),
            (false, 0),
            (false, 1),
            (true, 5),
            (true, 6),
            (false, 2),
        ] {
            if upvalue {
                load_upvalue(&mut bytecode, slot);
            } else {
                load_local(&mut bytecode, slot);
            }
        }
        call(&mut bytecode, 5);
        branch(&mut bytecode, 4);
        encode_op(&mut bytecode, Op::Pop);
        load_upvalue(&mut bytecode, 7);
        encode_op(&mut bytecode, Op::Return);
        encode_op(&mut bytecode, Op::ReturnUndef);
        assert_eq!(bytecode.len(), 77);
        bytecode
    }

    fn multicall_body_bytecode() -> Vec<u8> {
        let mut bytecode = Vec::new();
        let load_local = |bytecode: &mut Vec<u8>, slot| {
            encode_op(bytecode, Op::LoadLocal);
            encode_u16(bytecode, slot);
        };
        let load_upvalue = |bytecode: &mut Vec<u8>, slot| {
            encode_op(bytecode, Op::LoadUpvalue);
            encode_u16(bytecode, slot);
        };
        let call = |bytecode: &mut Vec<u8>, argc| {
            encode_op(bytecode, Op::Call);
            bytecode.push(argc);
        };
        let jump = |bytecode: &mut Vec<u8>, op, offset| {
            encode_op(bytecode, op);
            encode_i32(bytecode, offset);
        };
        load_local(&mut bytecode, 2);
        load_local(&mut bytecode, 0);
        call(&mut bytecode, 1);
        encode_op(&mut bytecode, Op::Not);
        jump(&mut bytecode, Op::JumpIfFalse, 30);
        load_local(&mut bytecode, 2);
        load_local(&mut bytecode, 1);
        call(&mut bytecode, 1);
        encode_op(&mut bytecode, Op::Not);
        jump(&mut bytecode, Op::JumpIfFalse, 8);
        load_upvalue(&mut bytecode, 0);
        jump(&mut bytecode, Op::Jump, 3);
        load_upvalue(&mut bytecode, 1);
        jump(&mut bytecode, Op::Jump, 39);
        load_local(&mut bytecode, 2);
        load_local(&mut bytecode, 1);
        call(&mut bytecode, 1);
        encode_op(&mut bytecode, Op::Not);
        jump(&mut bytecode, Op::JumpIfFalse, 8);
        load_upvalue(&mut bytecode, 1);
        jump(&mut bytecode, Op::Jump, 17);
        load_upvalue(&mut bytecode, 2);
        for slot in [0, 1, 3, 4] {
            load_local(&mut bytecode, slot);
        }
        call(&mut bytecode, 4);
        encode_op(&mut bytecode, Op::Return);
        encode_op(&mut bytecode, Op::ReturnUndef);
        assert_eq!(bytecode.len(), 85);
        bytecode
    }

    #[test]
    fn equality_body_admission_revalidates_live_callee_before_commit() {
        let mut rt = Runtime::new();
        rt.install_intrinsics();
        let Value::Object(callee_seed) = rt
            .eval_source_globalish("(function(a, b, c, d, e) { return 0; })".to_string())
            .expect("evaluate selected-callee seed")
        else {
            panic!("selected-callee seed should return a closure");
        };
        let mut callee_proto = match &rt.obj(callee_seed).internal_kind {
            InternalKind::Closure(closure) => (**closure.proto).clone(),
            other => panic!("expected selected-callee seed closure, got {other:?}"),
        };
        callee_proto.bytecode = multicall_body_bytecode();
        callee_proto.params = 5;
        callee_proto.locals.truncate(5);
        callee_proto.upvalues = (0..3)
            .map(|slot| UpvalueDescriptor {
                source: UpvalueSource::Local(slot),
                name: format!("selectedUpvalue{slot}"),
                is_fn_self_name: false,
            })
            .collect();
        callee_proto.rest_param_slot = None;
        callee_proto.arguments_slot = None;
        callee_proto.is_async = false;
        callee_proto.is_generator = false;
        assert_eq!(callee_proto.locals.len(), 5);
        let selected_callee = crate::value::ClosureInternals {
            proto: std::rc::Rc::new(callee_proto).into(),
            creation_realm: 0,
            creation_global: rt.global_object,
            import_meta: None,
            upvalues: vec![
                new_upvalue_cell(Value::Number(10.0)),
                new_upvalue_cell(Value::Number(20.0)),
                new_upvalue_cell(Value::Number(30.0)),
            ],
            captured_bindings: Vec::new(),
            is_arrow: false,
            bound_this: None,
            bound_this_cell: None,
            bound_derived_initial_this: None,
            bound_executing_function: None,
            bound_new_target: None,
            bound_new_target_allowed: false,
            bound_arguments_forbidden: false,
            captured_with_env_stack: Vec::new(),
            call_count: std::cell::Cell::new(0),
            jit_disabled: std::cell::Cell::new(false),
            tb_metadata_ptr: std::cell::Cell::new(None),
            arity2_numeric_leaf_memo: std::cell::Cell::new(None),
        };
        let mut selected_callee_object = Object::new_ordinary();
        selected_callee_object.internal_kind = InternalKind::Closure(Box::new(selected_callee));
        let callee = rt.alloc_object(selected_callee_object);
        let Value::Object(replacement) = rt
            .eval_source_globalish(
                "(function(value) { return value === undefined || value === null; })".to_string(),
            )
            .expect("evaluate replacement callee")
        else {
            panic!("replacement expression should return a closure");
        };
        let Value::Object(seed) = rt
            .eval_source_globalish("(function(a, b, c) { return 0; })".to_string())
            .expect("evaluate owner seed")
        else {
            panic!("owner seed should return a closure");
        };
        let mut owner_proto = match &rt.obj(seed).internal_kind {
            InternalKind::Closure(closure) => (**closure.proto).clone(),
            other => panic!("expected seed closure, got {other:?}"),
        };
        owner_proto.bytecode = equality_body_bytecode();
        owner_proto.params = 3;
        owner_proto.locals.truncate(3);
        owner_proto.upvalues = (0..8)
            .map(|slot| UpvalueDescriptor {
                source: UpvalueSource::Local(slot),
                name: format!("upvalue{slot}"),
                is_fn_self_name: false,
            })
            .collect();
        owner_proto.rest_param_slot = None;
        owner_proto.arguments_slot = None;
        owner_proto.is_async = false;
        owner_proto.is_generator = false;
        assert_eq!(owner_proto.locals.len(), 3);
        let cell = new_upvalue_cell(Value::Object(callee));
        let owner = crate::value::ClosureInternals {
            proto: std::rc::Rc::new(owner_proto).into(),
            creation_realm: 0,
            creation_global: rt.global_object,
            import_meta: None,
            upvalues: std::iter::once(cell.clone())
                .chain((1..8).map(|_| new_upvalue_cell(Value::Object(callee))))
                .collect(),
            captured_bindings: Vec::new(),
            is_arrow: false,
            bound_this: None,
            bound_this_cell: None,
            bound_derived_initial_this: None,
            bound_executing_function: None,
            bound_new_target: None,
            bound_new_target_allowed: false,
            bound_arguments_forbidden: false,
            captured_with_env_stack: Vec::new(),
            call_count: std::cell::Cell::new(0),
            jit_disabled: std::cell::Cell::new(false),
            tb_metadata_ptr: std::cell::Cell::new(None),
            arity2_numeric_leaf_memo: std::cell::Cell::new(None),
        };
        let mut owner_object = Object::new_ordinary();
        owner_object.internal_kind = InternalKind::Closure(Box::new(owner));
        let owner_id = rt.alloc_object(owner_object);

        let admission = tagged_callable_equality_body_admission(&rt, owner_id)
            .expect("exact body with a live closure callee should admit");
        assert_eq!(admission.plan.calls[0].call_pc, 15);
        assert!(admission.still_valid(&rt));
        let (owner_proto, owner_upvalues) = match &rt.obj(owner_id).internal_kind {
            InternalKind::Closure(closure) => (closure.proto.proto_rc(), closure.upvalues.clone()),
            other => panic!("expected equality owner closure, got {other:?}"),
        };
        let child_predicate_cell = owner_upvalues[1].clone();
        let module = rusty_js_bytecode::compile_module("0;").expect("compile frame seed");
        let seed_frame = Frame::new_module(&module);
        let argument = rt.alloc_object(Object::new_ordinary());
        let mut outer_snapshot = FrameSnapshot::from_frame(&seed_frame, Some(owner_proto.clone()));
        outer_snapshot.bytecode = owner_proto.bytecode.clone();
        outer_snapshot.constants = owner_proto.constants.clone();
        outer_snapshot.source_map = owner_proto.source_map.clone();
        outer_snapshot.call_method_sites = owner_proto.call_method_sites.clone();
        outer_snapshot.line_starts = owner_proto.line_starts.to_vec();
        outer_snapshot.locals_names = owner_proto.locals.clone();
        outer_snapshot.catch_param_names = owner_proto.catch_param_names.clone();
        outer_snapshot.upvalue_names = owner_proto.upvalues.clone();
        outer_snapshot.upvalues = owner_upvalues;
        outer_snapshot.param_count = usize::from(owner_proto.params);
        outer_snapshot.locals = vec![Value::Object(argument), Value::Undefined, Value::Undefined];
        outer_snapshot.executing_function = Some(owner_id);
        outer_snapshot.pc = 16;
        let outer_frame = Frame::from(&outer_snapshot);
        let first_call = admission
            .first_call_live_cells(&rt, &outer_frame)
            .expect("the equality owner must expose its first edge before prelude consumption");
        assert!(matches!(first_call.callee, Value::Object(id) if id == callee));
        assert_eq!(
            first_call.arguments,
            [
                Value::Object(argument),
                Value::Undefined,
                Value::Object(callee),
                Value::Object(callee),
            ],
            "the omitted third actual remains the ordinary undefined formal cell"
        );
        let _owner_root =
            rt.push_temporary_value_roots(&[Value::Object(owner_id), Value::Object(callee)]);
        for (call_index, expected_arity) in [(1, 4usize), (2, 5usize)] {
            let call = admission.plan.calls[call_index];
            let mut call_snapshot = outer_snapshot.clone();
            call_snapshot.pc = call.call_pc + 1;
            let (callee_value, arguments) = admission
                .call_live_cells(&rt, &Frame::from(&call_snapshot), call_index)
                .expect("every parsed equality edge must expose its own live cells");
            assert!(matches!(callee_value, Value::Object(id) if id == callee));
            assert_eq!(arguments.len(), expected_arity);

            call_snapshot.pc = call.resume_pc;
            let selected =
                tagged_callable_selected_callee_multicall_frame_record(&rt, owner_id, call_index)
                    .expect("every parsed equality edge must retain the shared selected body");
            let rooted_edge = selected
                .rooted_committed_outer_edge(
                    &mut rt,
                    &Frame::from(&call_snapshot),
                    &callee_value,
                    &arguments,
                )
                .expect("the committed edge must retain its exact caller cells");
            assert_eq!(rooted_edge.outer_call_index, call_index);
            assert_eq!(rooted_edge.callee, callee_value);
            assert_eq!(rooted_edge.arguments, arguments);
            let mut changed_arguments = rooted_edge.arguments.clone();
            changed_arguments[0] = Value::Number(99.0);
            assert!(selected
                .rooted_committed_outer_edge(
                    &mut rt,
                    &Frame::from(&call_snapshot),
                    &rooted_edge.callee,
                    &changed_arguments,
                )
                .is_none());
            drop(rooted_edge);
            let mut committed_frame = Frame::from(&call_snapshot);
            admission
                .call_committed_continuation(&rt, &committed_frame, call_index)
                .expect("every parsed equality edge must capture only after its prelude")
                .commit_normal(&mut committed_frame, Value::Boolean(true));
            assert_eq!(committed_frame.pc, call.resume_pc);
            assert_eq!(committed_frame.operand_stack, vec![Value::Boolean(true)]);
        }
        let mut prelude_snapshot = outer_snapshot.clone();
        prelude_snapshot.operand_stack = vec![
            Value::Number(7.0),
            first_call.callee.clone(),
            first_call.arguments[0].clone(),
            first_call.arguments[1].clone(),
            first_call.arguments[2].clone(),
            first_call.arguments[3].clone(),
        ];
        let prelude_frame = Frame::from(&prelude_snapshot);
        assert_eq!(
            admission.call_live_cells_match_stage(&rt, &outer_frame, 0),
            "operand-stack",
            "the diagnostic classifier must distinguish an otherwise matching frame with no live call operands"
        );
        assert_eq!(
            admission.call_live_cells_match_stage(&rt, &prelude_frame, 0),
            "admitted",
            "the exact prelude frame must expose every future generated-call prerequisite"
        );
        let mut wrong_pc_snapshot = prelude_snapshot.clone();
        wrong_pc_snapshot.pc += 1;
        assert_eq!(
            admission.call_live_cells_match_stage(&rt, &Frame::from(&wrong_pc_snapshot), 0),
            "call-pc",
            "a diagnostic witness must not conflate a later continuation with the unconsumed call boundary"
        );
        let mut wrong_arity_snapshot = prelude_snapshot.clone();
        wrong_arity_snapshot.param_count = 2;
        assert_eq!(
            admission.call_live_cells_match_stage(&rt, &Frame::from(&wrong_arity_snapshot), 0),
            "frame-arity",
            "the equality body formal contract is part of source-neutral admission"
        );
        assert!(
            tagged_callable_selected_callee_prelude_admission(&rt, &prelude_frame).is_some(),
            "the exact unconsumed callee and four arguments must admit provenance"
        );
        prelude_snapshot.operand_stack[3] = Value::Number(99.0);
        assert!(
            tagged_callable_selected_callee_prelude_admission(&rt, &Frame::from(&prelude_snapshot))
                .is_none(),
            "a changed live argument must refuse provenance before prelude consumption"
        );
        let rooted = admission
            .rooted_first_call_live_cells(&mut rt, &outer_frame)
            .expect("the live equality edge must root only after its stable preload revalidates");
        assert_eq!(rooted.live_cells, first_call);
        let roots = [Value::Object(owner_id), Value::Object(replacement)];
        let _outer_root_scope = rt.push_temporary_value_roots(&roots);
        rt.collect();
        assert!(rt.heap.get(argument).is_some());
        assert!(rt.heap.get(callee).is_some());
        let mut after_outer_prelude = outer_snapshot.clone();
        after_outer_prelude.pc = 17;
        after_outer_prelude.operand_stack.push(Value::Number(11.0));
        let mut first_call_normal_frame = Frame::from(&after_outer_prelude);
        admission
            .first_call_committed_continuation(&rt, &first_call_normal_frame)
            .expect("the equality owner captures completion only after its first prelude")
            .commit_normal(&mut first_call_normal_frame, Value::Number(13.0));
        assert_eq!(first_call_normal_frame.pc, 17);
        assert_eq!(
            first_call_normal_frame.operand_stack,
            vec![Value::Number(11.0), Value::Number(13.0)]
        );
        let first_call_abrupt_frame = Frame::from(&after_outer_prelude);
        let first_call_abrupt = admission
            .first_call_committed_continuation(&rt, &first_call_abrupt_frame)
            .expect("the equality owner captures abrupt completion after its first prelude")
            .commit_abrupt(
                &first_call_abrupt_frame,
                RuntimeError::Thrown(Value::String(std::rc::Rc::new(
                    crate::value::JsString::from("equality-first-edge-abrupt"),
                ))),
            );
        assert!(matches!(
            first_call_abrupt,
            RuntimeError::Thrown(Value::String(value)) if value.as_str() == "equality-first-edge-abrupt"
        ));
        assert_eq!(first_call_abrupt_frame.pc, 17);
        assert_eq!(
            first_call_abrupt_frame.operand_stack,
            vec![Value::Number(11.0)]
        );
        let mut after_outer_prelude_frame = Frame::from(&after_outer_prelude);
        assert!(
            admission
                .first_call_live_cells(&rt, &after_outer_prelude_frame)
                .is_none(),
            "the first-call operands cannot be selected after the prelude consumed them"
        );
        let selected = tagged_callable_selected_callee_multicall_frame_record(&rt, owner_id, 0)
            .expect("the admitted callee should expose the exact multicall body");
        assert_eq!(selected.selected_callee_id, callee);
        assert_eq!(selected.plan.unary_calls[0].call_pc, 6);
        assert_eq!(selected.plan.unary_calls[0].resume_pc, 8);
        *child_predicate_cell.borrow_mut() = Value::Object(replacement);
        let parent_predicate = selected
            .first_unary_predicate_from_parent(&rt, &outer_frame)
            .expect("the parent must prove its selected child's live predicate before entry");
        assert!(matches!(parent_predicate.predicate, Value::Object(id) if id == replacement));
        assert!(matches!(parent_predicate.input, Value::Object(id) if id == argument));
        assert!(!parent_predicate.evaluate());
        let (parent_callee, parent_arguments) = selected
            .equality_admission
            .call_live_cells(&rt, &outer_frame, 0)
            .expect("the parent call must reread its current live capture cells");
        assert!(matches!(parent_callee, Value::Object(id) if id == callee));
        assert!(matches!(parent_arguments.get(2), Some(Value::Object(id)) if *id == replacement));
        assert_eq!(
            selected.pure_return_from_committed_parent_call(
                &rt,
                &after_outer_prelude_frame,
                &parent_callee,
                &parent_arguments,
            ),
            Some(Value::Number(20.0)),
            "the committed parent boundary must read the live predicate capture"
        );
        let terminal_arguments = [
            Value::Undefined,
            Value::Object(argument),
            parent_arguments[2].clone(),
            parent_arguments[3].clone(),
        ];
        assert!(
            selected
                .pure_return_from_committed_parent_call(
                    &rt,
                    &after_outer_prelude_frame,
                    &parent_callee,
                    &terminal_arguments,
                )
                .is_none(),
            "the terminal callback arm must retain ordinary generic dispatch"
        );
        let rooted_terminal = selected
            .rooted_terminal_call_from_committed_parent_call(
                &mut rt,
                &after_outer_prelude_frame,
                admission.plan.calls[0].call_pc,
                &parent_callee,
                &terminal_arguments,
            )
            .expect("the terminal table cell must retain a read-only parent payload");
        assert!(matches!(rooted_terminal.callee, Value::Number(30.0)));
        assert_eq!(rooted_terminal.arguments[0], Value::Undefined);
        assert!(matches!(rooted_terminal.arguments[1], Value::Object(id) if id == argument));
        rt.collect();
        assert!(rt.heap.get(argument).is_some());
        assert!(
            selected
                .rooted_terminal_call_from_committed_parent_call(
                    &mut rt,
                    &after_outer_prelude_frame,
                    admission.plan.calls[0].call_pc,
                    &parent_callee,
                    &parent_arguments,
                )
                .is_none(),
            "a pure-return table cell cannot borrow the terminal payload carrier"
        );
        assert_eq!(
            selected.unary_branch_sequence_outcome_from_parent(&rt, &outer_frame),
            Some(
                TaggedCallableSelectedCalleeUnaryBranchSequenceOutcome::Return(Value::Number(20.0))
            ),
            "the parent-derived predicate selects the parsed second return upvalue"
        );
        let activation = selected
            .child_activation_from_parent(&rt, &outer_frame)
            .expect("the live four-actual parent edge should reconstruct the child activation");
        assert_eq!(activation.selected_callee_id, callee);
        assert_eq!(activation.creation_realm, 0);
        assert_eq!(activation.creation_global, rt.global_object);
        assert_eq!(
            activation.this_value,
            Value::Object(rt.global_object.expect("test runtime owns a global object")),
            "the non-strict selected fixture receives its closure creation global"
        );
        assert_eq!(
            activation.locals,
            [
                Value::Object(argument),
                Value::Undefined,
                Value::Object(replacement),
                Value::Object(callee),
                Value::Undefined,
            ],
            "the fifth formal remains the ordinary omitted undefined cell"
        );
        assert_eq!(activation.omitted_formal_slot, 4);
        assert_eq!(activation.upvalues.len(), 3);
        assert!(activation.captured_bindings.is_empty());
        let (selected_proto, selected_upvalues) = match &rt.obj(callee).internal_kind {
            InternalKind::Closure(closure) => (closure.proto.proto_rc(), closure.upvalues.clone()),
            other => panic!("expected selected callee closure, got {other:?}"),
        };
        assert!(matches!(
            &activation.omitted_formal_origin,
            UndefinedOrigin::MissingParameter { parameter, at: None }
                if parameter.as_ref() == selected_proto.locals[4].name
        ));
        assert_eq!(
            activation.private_home,
            ordinary_private_home(&rt, &activation.this_value),
            "the activation carries the ordinary receiver-derived private home"
        );
        let mut ordinary_entry_snapshot =
            FrameSnapshot::from_frame(&seed_frame, Some(selected_proto.clone()));
        ordinary_entry_snapshot.bytecode = selected_proto.bytecode.clone();
        ordinary_entry_snapshot.constants = selected_proto.constants.clone();
        ordinary_entry_snapshot.source_map = selected_proto.source_map.clone();
        ordinary_entry_snapshot.call_method_sites = selected_proto.call_method_sites.clone();
        ordinary_entry_snapshot.line_starts = selected_proto.line_starts.to_vec();
        ordinary_entry_snapshot.locals_names = selected_proto.locals.clone();
        ordinary_entry_snapshot.catch_param_names = selected_proto.catch_param_names.clone();
        ordinary_entry_snapshot.upvalue_names = selected_proto.upvalues.clone();
        ordinary_entry_snapshot.locals = activation.locals.to_vec();
        ordinary_entry_snapshot.slot_origins = vec![
            None,
            None,
            None,
            None,
            Some(activation.omitted_formal_origin.clone()),
        ];
        ordinary_entry_snapshot.upvalues = selected_upvalues.clone();
        ordinary_entry_snapshot.this_value = activation.this_value.clone();
        ordinary_entry_snapshot.private_home = activation.private_home;
        ordinary_entry_snapshot.executing_function = Some(callee);
        ordinary_entry_snapshot.param_count = usize::from(selected_proto.params);
        ordinary_entry_snapshot.param_prologue_end = selected_proto.param_prologue_end;
        ordinary_entry_snapshot.strict = selected_proto.strict;
        ordinary_entry_snapshot.new_target_allowed = true;
        ordinary_entry_snapshot.eval_var_env_is_global = false;
        ordinary_entry_snapshot.eval_global_var_deletable = false;
        ordinary_entry_snapshot.pc = 0;
        let ordinary_entry_frame = Frame::from(&ordinary_entry_snapshot);
        assert!(
            selected.matches_ordinary_child_entry(
                &rt,
                callee,
                &ordinary_entry_frame,
                &activation.locals[..4],
            ),
            "the ordinary child frame must preserve the admitted four actuals and omitted fifth formal"
        );
        let ordinary_entry_context = selected
            .ordinary_child_entry_context(
                &rt,
                callee,
                &ordinary_entry_frame,
                &activation.locals[..4],
            )
            .expect("the exact ordinary child frame should yield an observation context");
        assert_eq!(ordinary_entry_context.selected_callee_id, callee);
        assert!(matches_omitted_formal_origin(
            &ordinary_entry_context.snapshot.slot_origins,
            selected_proto.as_ref(),
        ));
        assert_eq!(
            ordinary_entry_context.snapshot.private_home,
            activation.private_home
        );
        assert_eq!(
            ordinary_entry_context.snapshot.upvalues.len(),
            selected_upvalues.len()
        );
        assert!(ordinary_entry_context
            .snapshot
            .captured_bindings
            .iter()
            .zip(&ordinary_entry_snapshot.captured_bindings)
            .all(|(actual, expected)| captured_binding_identity_matches(actual, expected)));
        let ordinary_entry_extent = selected
            .child_dynamic_extent(&rt, &ordinary_entry_context)
            .expect("the real ordinary entry context should retain its dynamic extent");
        let prior_realm = rt.current_realm;
        let prior_global = rt.global_object;
        let prior_frame_global = rt.current_frame_global;
        let prior_call_depth = rt.call_chain.len();
        let normal = rt
            .with_selected_callee_dynamic_extent(
                &ordinary_entry_context,
                &ordinary_entry_extent,
                |rt| {
                    rt.collect();
                    assert!(rt.heap.get(callee).is_some());
                    assert!(rt.heap.get(argument).is_some());
                    Ok(Value::Object(argument))
                },
            )
            .expect("the real ordinary entry context should install its scope")
            .expect("a normal observation scope should complete");
        assert!(matches!(normal, Value::Object(id) if id == argument));
        assert_eq!(rt.current_realm, prior_realm);
        assert_eq!(rt.global_object, prior_global);
        assert_eq!(rt.current_frame_global, prior_frame_global);
        assert_eq!(rt.call_chain.len(), prior_call_depth);
        let abrupt = rt
            .with_selected_callee_dynamic_extent(
                &ordinary_entry_context,
                &ordinary_entry_extent,
                |_rt| Err::<Value, RuntimeError>(RuntimeError::Thrown(Value::Object(replacement))),
            )
            .expect("the real ordinary entry context should install an abrupt scope")
            .expect_err("an abrupt observation scope must restore before propagation");
        assert!(matches!(abrupt, RuntimeError::Thrown(Value::Object(id)) if id == replacement));
        assert_eq!(rt.current_realm, prior_realm);
        assert_eq!(rt.global_object, prior_global);
        assert_eq!(rt.current_frame_global, prior_frame_global);
        assert_eq!(rt.call_chain.len(), prior_call_depth);
        ordinary_entry_snapshot.locals[4] = Value::Number(9.0);
        assert!(
            !selected.matches_ordinary_child_entry(
                &rt,
                callee,
                &Frame::from(&ordinary_entry_snapshot),
                &activation.locals[..4],
            ),
            "a non-ordinary omitted formal must refuse the entry witness"
        );
        ordinary_entry_snapshot.locals[4] = Value::Undefined;
        ordinary_entry_snapshot.slot_origins[4] = None;
        assert!(
            !selected.matches_ordinary_child_entry(
                &rt,
                callee,
                &Frame::from(&ordinary_entry_snapshot),
                &activation.locals[..4],
            ),
            "the omitted formal origin is part of the ordinary child frame"
        );
        ordinary_entry_snapshot.slot_origins[4] = Some(activation.omitted_formal_origin.clone());
        if activation.private_home.is_some() {
            ordinary_entry_snapshot.private_home = None;
            assert!(
                !selected.matches_ordinary_child_entry(
                    &rt,
                    callee,
                    &Frame::from(&ordinary_entry_snapshot),
                    &activation.locals[..4],
                ),
                "the receiver-derived private home is part of ordinary frame entry"
            );
            ordinary_entry_snapshot.private_home = activation.private_home;
        }
        let InternalKind::Closure(closure) = &mut rt.obj_mut(callee).internal_kind else {
            panic!("selected callee remains a closure");
        };
        closure
            .captured_bindings
            .push(crate::value::CapturedBinding::Cell(new_upvalue_cell(
                Value::Object(argument),
            )));
        let captured_activation = selected
            .child_activation_from_parent(&rt, &outer_frame)
            .expect("captured bindings must remain part of the child activation");
        assert!(matches!(
            captured_activation.captured_bindings.as_slice(),
            [crate::value::CapturedBinding::Cell(cell)]
                if matches!(&*cell.borrow(), Value::Object(id) if *id == argument)
        ));
        ordinary_entry_snapshot.locals[4] = Value::Undefined;
        ordinary_entry_snapshot.captured_bindings = captured_activation.captured_bindings.clone();
        assert!(
            selected.matches_ordinary_child_entry(
                &rt,
                callee,
                &Frame::from(&ordinary_entry_snapshot),
                &activation.locals[..4],
            ),
            "an ordinary frame must retain each admitted captured binding by identity"
        );
        let mut capture_region_snapshot = ordinary_entry_snapshot.clone();
        capture_region_snapshot.pc = 7;
        capture_region_snapshot.operand_stack =
            vec![Value::Object(replacement), Value::Object(argument)];
        let capture_outer_continuation = selected
            .equality_admission
            .first_call_committed_continuation(&rt, &after_outer_prelude_frame)
            .expect("the retained outer edge should still own a continuation");
        {
            let _provenance = push_tagged_callable_selected_callee_provenance(
                selected,
                capture_outer_continuation,
            );
            let carrier = current_tagged_callable_selected_callee_capture_private_home_carrier(
                &rt,
                &Frame::from(&capture_region_snapshot),
            )
            .expect("the PC-7 frame should retain its ordinary capture identities");
            assert_eq!(carrier.record, selected);
            assert_eq!(carrier.captured_bindings.len(), 1);
            let rooted = carrier.root(&mut rt);
            rt.collect();
            assert!(rt.heap.get(argument).is_some());
            assert_eq!(rooted.carrier.captured_bindings.len(), 1);
            let mut dropped_capture_snapshot = capture_region_snapshot.clone();
            dropped_capture_snapshot.captured_bindings.clear();
            assert!(
                current_tagged_callable_selected_callee_capture_private_home_carrier(
                    &rt,
                    &Frame::from(&dropped_capture_snapshot),
                )
                .is_none(),
                "a changed capture sequence cannot borrow the installed-frame carrier"
            );
            let mut changed_private_home_snapshot = capture_region_snapshot.clone();
            changed_private_home_snapshot.private_home = Some(replacement);
            assert_ne!(
                changed_private_home_snapshot.private_home, capture_region_snapshot.private_home,
                "the control must perturb the receiver-derived private-home identity"
            );
            assert!(
                current_tagged_callable_selected_callee_capture_private_home_carrier(
                    &rt,
                    &Frame::from(&changed_private_home_snapshot),
                )
                .is_none(),
                "a changed private home cannot borrow the installed-frame carrier"
            );
        }
        ordinary_entry_snapshot.captured_bindings.clear();
        assert!(
            !selected.matches_ordinary_child_entry(
                &rt,
                callee,
                &Frame::from(&ordinary_entry_snapshot),
                &activation.locals[..4],
            ),
            "dropping a captured binding must refuse the ordinary-entry witness"
        );
        assert!(
            selected
                .child_activation_from_parent(&rt, &after_outer_prelude_frame)
                .is_none(),
            "activation cannot be reconstructed after the parent prelude consumed live operands"
        );
        assert!(selected.still_valid(&rt));
        assert!(current_tagged_callable_selected_callee_provenance().is_none());
        let outer_continuation = selected
            .equality_admission
            .first_call_committed_continuation(&rt, &after_outer_prelude_frame)
            .expect("the live outer call boundary has a committed continuation");
        {
            let _provenance =
                push_tagged_callable_selected_callee_provenance(selected, outer_continuation);
            assert_eq!(
                current_tagged_callable_selected_callee_provenance(),
                Some(selected),
                "the scoped child record must preserve its exact outer admission"
            );
            assert_eq!(
                current_tagged_callable_selected_callee_continuation(),
                Some(outer_continuation),
                "the scoped child record must retain the parent's committed completion"
            );
            {
                let _nested =
                    push_tagged_callable_selected_callee_provenance(selected, outer_continuation);
                assert_eq!(
                    current_tagged_callable_selected_callee_continuation(),
                    Some(outer_continuation),
                    "a nested scope publishes only its own top continuation"
                );
            }
            assert_eq!(
                current_tagged_callable_selected_callee_continuation(),
                Some(outer_continuation),
                "nested scope exit restores the enclosing continuation"
            );
        }
        assert!(
            current_tagged_callable_selected_callee_provenance().is_none(),
            "normal scope exit must not leak a prior caller's admission"
        );
        let mut snapshot = FrameSnapshot::from_frame(&seed_frame, Some(selected_proto.clone()));
        snapshot.bytecode = selected_proto.bytecode.clone();
        snapshot.constants = selected_proto.constants.clone();
        snapshot.source_map = selected_proto.source_map.clone();
        snapshot.call_method_sites = selected_proto.call_method_sites.clone();
        snapshot.line_starts = selected_proto.line_starts.to_vec();
        snapshot.locals_names = selected_proto.locals.clone();
        snapshot.catch_param_names = selected_proto.catch_param_names.clone();
        snapshot.upvalue_names = selected_proto.upvalues.clone();
        snapshot.upvalues = selected_upvalues;
        snapshot.param_count = usize::from(selected_proto.params);
        snapshot.locals = vec![
            Value::Object(argument),
            Value::Undefined,
            Value::Object(replacement),
            Value::Undefined,
            Value::Undefined,
        ];
        snapshot.executing_function = Some(callee);
        snapshot.pc = 7;
        let frame = Frame::from(&snapshot);
        let child_context = selected
            .child_context_carrier(&rt, &frame)
            .expect("the minimal selected child frame should admit a context carrier");
        assert_eq!(child_context.selected_callee_id, callee);
        assert_eq!(child_context.creation_realm, 0);
        assert_eq!(child_context.creation_global, rt.global_object);
        assert_eq!(child_context.snapshot.executing_function, Some(callee));
        assert_eq!(child_context.snapshot.pc, 7);
        assert_eq!(child_context.snapshot.locals, snapshot.locals);
        assert_eq!(child_context.snapshot.upvalues.len(), 3);
        let child_extent = selected
            .child_dynamic_extent(&rt, &child_context)
            .expect("the exact minimal child frame should retain an ordinary extent descriptor");
        assert_eq!(child_extent.creation_realm, 0);
        assert_eq!(child_extent.creation_global, rt.global_object);
        assert_eq!(child_extent.call_site.function, callee);
        assert!(std::rc::Rc::ptr_eq(
            &child_extent.call_site.proto,
            child_context
                .snapshot
                .function_proto
                .as_ref()
                .expect("context snapshot retains the selected prototype")
        ));
        assert_eq!(child_extent.call_site.arguments_object, None);
        assert!(!child_extent.eval_arguments_forbidden);
        assert_eq!(
            child_extent.module_url,
            child_context
                .snapshot
                .function_proto
                .as_ref()
                .and_then(|proto| proto
                    .source_url
                    .starts_with("file://")
                    .then(|| proto.source_url.clone())),
            "the child extent follows the ordinary function module-URL rule"
        );
        let prior_realm = rt.current_realm;
        let prior_global = rt.global_object;
        let prior_frame_global = rt.current_frame_global;
        let prior_call_depth = rt.call_chain.len();
        let prior_module_depth = rt.current_module_url.len();
        let prior_eval_arguments_forbidden = rt.eval_arguments_forbidden();
        let normal = rt
            .with_selected_callee_dynamic_extent(&child_context, &child_extent, |rt| {
                assert_eq!(rt.current_realm, child_extent.creation_realm);
                assert_eq!(rt.global_object, child_extent.creation_global);
                assert_eq!(rt.current_frame_global, child_extent.creation_global);
                assert_eq!(rt.call_chain.len(), prior_call_depth + 1);
                assert_eq!(rt.call_chain.last().map(|site| site.function), Some(callee));
                assert_eq!(
                    rt.current_module_url.last(),
                    child_extent.module_url.as_ref()
                );
                assert_eq!(
                    rt.eval_arguments_forbidden(),
                    child_extent.eval_arguments_forbidden
                );
                rt.collect();
                assert!(rt.heap.get(callee).is_some());
                assert!(rt.heap.get(argument).is_some());
                Ok(Value::Object(argument))
            })
            .expect("matching context and extent should install a scope")
            .expect("normal scoped operation should return normally");
        assert!(matches!(normal, Value::Object(id) if id == argument));
        assert_eq!(rt.current_realm, prior_realm);
        assert_eq!(rt.global_object, prior_global);
        assert_eq!(rt.current_frame_global, prior_frame_global);
        assert_eq!(rt.call_chain.len(), prior_call_depth);
        assert_eq!(rt.current_module_url.len(), prior_module_depth);
        assert_eq!(
            rt.eval_arguments_forbidden(),
            prior_eval_arguments_forbidden
        );
        let abrupt = rt
            .with_selected_callee_dynamic_extent(&child_context, &child_extent, |_rt| {
                Err::<Value, RuntimeError>(RuntimeError::Thrown(Value::Object(replacement)))
            })
            .expect("matching context and extent should install an abrupt scope")
            .expect_err("thrown child completion must leave the scope as an error");
        assert!(matches!(abrupt, RuntimeError::Thrown(Value::Object(id)) if id == replacement));
        assert_eq!(rt.current_realm, prior_realm);
        assert_eq!(rt.global_object, prior_global);
        assert_eq!(rt.current_frame_global, prior_frame_global);
        assert_eq!(rt.call_chain.len(), prior_call_depth);
        assert_eq!(rt.current_module_url.len(), prior_module_depth);
        assert_eq!(
            rt.eval_arguments_forbidden(),
            prior_eval_arguments_forbidden
        );
        {
            let _context_roots = rt.push_frame_snapshot_roots(child_context.snapshot.clone());
            rt.collect();
            assert!(rt.heap.get(callee).is_some());
            assert!(rt.heap.get(argument).is_some());
            assert!(rt.heap.get(replacement).is_some());
        }
        let mut private_child_snapshot = snapshot.clone();
        private_child_snapshot.private_home = Some(argument);
        assert!(
            selected
                .child_context_carrier(&rt, &Frame::from(&private_child_snapshot))
                .is_none(),
            "a private-home child must remain on the ordinary constructor path"
        );
        let mut construct_child_snapshot = snapshot.clone();
        construct_child_snapshot.new_target = Some(Value::Object(argument));
        assert!(
            selected
                .child_context_carrier(&rt, &Frame::from(&construct_child_snapshot))
                .is_none(),
            "a construct child must remain on the ordinary constructor path"
        );
        assert!(current_tagged_callable_selected_callee_frame_record(&rt, &frame).is_none());
        {
            let _provenance =
                push_tagged_callable_selected_callee_provenance(selected, outer_continuation);
            assert_eq!(
                current_tagged_callable_selected_callee_frame_record(&rt, &frame),
                Some(selected),
                "only the scoped owner admission may reach its selected child frame"
            );
            let mut unrelated_snapshot = snapshot.clone();
            unrelated_snapshot.executing_function = Some(replacement);
            let unrelated = Frame::from(&unrelated_snapshot);
            assert!(
                current_tagged_callable_selected_callee_frame_record(&rt, &unrelated).is_none(),
                "a same-shaped frame with another closure identity must refuse provenance"
            );
        }
        assert!(current_tagged_callable_selected_callee_frame_record(&rt, &frame).is_none());
        {
            let _provenance =
                push_tagged_callable_selected_callee_provenance(selected, outer_continuation);

            let mut installed_snapshot = capture_region_snapshot.clone();
            installed_snapshot.operand_stack =
                vec![Value::Object(replacement), Value::Object(argument)];
            let installed_frame = Frame::from(&installed_snapshot);
            let region = rt
                .with_selected_callee_dynamic_extent(&child_context, &child_extent, |rt| {
                    let region = current_tagged_callable_selected_callee_installed_body_region(
                        rt,
                        &installed_frame,
                    )
                    .expect("the scoped ordinary child extent should admit its PC-7 body region");
                    assert_eq!(region.record, selected);
                    assert_eq!(region.operand_stack_prefix_len, 0);

                    let mut wrong_pc_snapshot = installed_snapshot.clone();
                    wrong_pc_snapshot.pc = 8;
                    assert!(
                        current_tagged_callable_selected_callee_installed_body_region(
                            rt,
                            &Frame::from(&wrong_pc_snapshot),
                        )
                        .is_none(),
                        "post-prelude state cannot borrow the installed-region admission"
                    );
                    Ok::<_, RuntimeError>(region)
                })
                .expect("the known ordinary extent should install")
                .expect("read-only region admission cannot throw");
            assert_eq!(region.record, selected);
        }
        {
            let _provenance =
                push_tagged_callable_selected_callee_provenance(selected, outer_continuation);
            let _frame_owner_roots = rt.push_temporary_value_roots(&[
                Value::Object(owner_id),
                Value::Object(callee),
                Value::Object(replacement),
                Value::Object(argument),
            ]);
            rt.collect();
            assert_eq!(
                current_tagged_callable_selected_callee_frame_record(&rt, &frame),
                Some(selected),
                "the scoped record remains usable while its outer and child frame owners root it"
            );
            assert!(rt.heap.get(owner_id).is_some());
            assert!(rt.heap.get(callee).is_some());
        }
        let live = selected
            .first_unary_live_cells(&rt, &frame)
            .expect("the live frame should expose the first unary edge before prelude consumption");
        assert!(matches!(live.callee, Value::Object(id) if id == replacement));
        assert!(matches!(live.argument, Value::Object(id) if id == argument));
        let mut table_snapshot = FrameSnapshot::from_frame(&frame, Some(selected_proto.clone()));
        table_snapshot.operand_stack = vec![Value::Object(replacement), Value::Object(argument)];
        let table_frame = Frame::from(&table_snapshot);
        let table_entry = selected
            .unary_edge_table_entry(&rt, &table_frame)
            .expect("the exact unary predicate should occupy one table entry");
        assert_eq!(
            table_entry.target,
            TaggedCallableSelectedCalleeUnaryTargetKind::Nullish
        );
        assert_eq!(
            (
                table_entry.edge_index,
                table_entry.call_pc,
                table_entry.resume_pc
            ),
            (0, 6, 8)
        );
        assert_eq!(table_entry.operand_stack_prefix_len, 0);
        assert!(!table_entry.retains_downstream_call());
        assert_eq!(table_entry.pure_total_result(&rt), Some(false));
        let table_roots = table_entry.root_values();
        let _table_root_scope = rt.push_temporary_value_roots(&table_roots);
        rt.collect();
        assert!(
            table_entry.matches_live(&selected, &rt, &table_frame),
            "the table entry must revalidate after a collection point"
        );
        let mut changed_table_snapshot = table_snapshot.clone();
        changed_table_snapshot.operand_stack[1] = Value::Undefined;
        assert!(
            !table_entry.matches_live(&selected, &rt, &Frame::from(&changed_table_snapshot)),
            "a changed prelude suffix must refuse before operand consumption"
        );
        let prepared_table_entry = table_entry.clone().into_prepared();
        let mut post_prelude_snapshot = table_snapshot.clone();
        post_prelude_snapshot.pc = 8;
        post_prelude_snapshot.operand_stack = vec![Value::Number(11.0)];
        let mut post_prelude_frame = Frame::from(&post_prelude_snapshot);
        let continuation = prepared_table_entry
            .committed_continuation(&post_prelude_frame, 6)
            .expect("the matching table edge must admit exactly at its parsed resume PC");
        assert_eq!(
            continuation.target(),
            TaggedCallableSelectedCalleeUnaryTargetKind::Nullish
        );
        continuation.commit_normal(&mut post_prelude_frame, Value::Boolean(true));
        assert_eq!(
            post_prelude_frame.operand_stack,
            vec![Value::Number(11.0), Value::Boolean(true)]
        );
        let abrupt_frame = Frame::from(&post_prelude_snapshot);
        let abrupt = prepared_table_entry
            .committed_continuation(&abrupt_frame, 6)
            .expect("the same parsed edge owns its abrupt completion")
            .commit_abrupt(&abrupt_frame, RuntimeError::Thrown(Value::Number(17.0)));
        assert!(matches!(abrupt, RuntimeError::Thrown(Value::Number(value)) if value == 17.0));
        assert_eq!(abrupt_frame.operand_stack, vec![Value::Number(11.0)]);
        let sequence = selected
            .unary_branch_sequence_live_cells(&rt, &frame)
            .expect("the selected frame should retain one pure predicate and both branch inputs");
        assert!(matches!(sequence.predicate, Value::Object(id) if id == replacement));
        assert!(matches!(sequence.first_input, Value::Object(id) if id == argument));
        assert_eq!(sequence.second_input, Value::Undefined);
        assert_eq!(
            selected.unary_branch_sequence_outcome(&rt, &frame, false, false),
            Some(
                TaggedCallableSelectedCalleeUnaryBranchSequenceOutcome::Return(Value::Number(10.0))
            )
        );
        assert_eq!(
            selected.unary_branch_sequence_outcome(&rt, &frame, false, true),
            Some(
                TaggedCallableSelectedCalleeUnaryBranchSequenceOutcome::Return(Value::Number(20.0))
            )
        );
        assert_eq!(
            selected.unary_branch_sequence_outcome(&rt, &frame, true, true),
            Some(
                TaggedCallableSelectedCalleeUnaryBranchSequenceOutcome::Return(Value::Number(20.0))
            )
        );
        let terminal = selected
            .unary_branch_sequence_outcome(&rt, &frame, true, false)
            .expect("the final false branch should materialize its terminal payload");
        assert!(matches!(
            terminal,
            TaggedCallableSelectedCalleeUnaryBranchSequenceOutcome::TerminalCall {
                callee: Value::Number(30.0),
                ..
            }
        ));
        assert_eq!(
            selected.unary_branch_sequence_selected_outcome(&rt, &frame),
            Some(
                TaggedCallableSelectedCalleeUnaryBranchSequenceOutcome::Return(Value::Number(20.0))
            ),
            "an object then undefined selects the false/true table cell"
        );
        {
            let _provenance =
                push_tagged_callable_selected_callee_provenance(selected, outer_continuation);
            assert_eq!(
                rt.try_active_selected_callee_multicall_return(&frame),
                Some(Value::Number(20.0)),
                "only the live PC-7 return arm may complete before ordinary prelude consumption"
            );
        }
        let mut false_false_snapshot = snapshot.clone();
        false_false_snapshot.locals[1] = Value::Object(argument);
        assert_eq!(
            selected
                .unary_branch_sequence_selected_outcome(&rt, &Frame::from(&false_false_snapshot)),
            Some(
                TaggedCallableSelectedCalleeUnaryBranchSequenceOutcome::Return(Value::Number(10.0))
            ),
            "two non-nullish values select the false/false table cell"
        );
        let mut true_true_snapshot = snapshot.clone();
        true_true_snapshot.locals[0] = Value::Null;
        assert_eq!(
            selected.unary_branch_sequence_selected_outcome(&rt, &Frame::from(&true_true_snapshot)),
            Some(
                TaggedCallableSelectedCalleeUnaryBranchSequenceOutcome::Return(Value::Number(20.0))
            ),
            "two nullish values select the true/true table cell"
        );
        let mut true_false_snapshot = false_false_snapshot.clone();
        true_false_snapshot.locals[0] = Value::Undefined;
        assert!(matches!(
            selected
                .unary_branch_sequence_selected_outcome(&rt, &Frame::from(&true_false_snapshot)),
            Some(TaggedCallableSelectedCalleeUnaryBranchSequenceOutcome::TerminalCall { .. })
        ));
        {
            let _provenance =
                push_tagged_callable_selected_callee_provenance(selected, outer_continuation);
            assert!(
                rt.try_active_selected_callee_multicall_return(&Frame::from(&true_false_snapshot))
                    .is_none(),
                "the terminal callback arm must retain the ordinary call prelude"
            );
        }
        let mut final_return_snapshot = snapshot.clone();
        final_return_snapshot.operand_stack = vec![
            Value::Number(11.0),
            Value::Object(replacement),
            Value::Object(argument),
        ];
        let mut final_return_frame = Frame::from(&final_return_snapshot);
        let final_return_outcome = selected
            .unary_branch_sequence_selected_outcome(&rt, &final_return_frame)
            .expect("the selected pure sequence should choose its return payload");
        selected
            .first_unary_final_return_continuation(
                &rt,
                &final_return_frame,
                final_return_outcome.clone(),
            )
            .expect("the live unary operands must match the selected frame stack")
            .commit(
                &mut final_return_frame,
                match final_return_outcome {
                    TaggedCallableSelectedCalleeUnaryBranchSequenceOutcome::Return(value) => value,
                    TaggedCallableSelectedCalleeUnaryBranchSequenceOutcome::TerminalCall {
                        ..
                    } => {
                        unreachable!("the chosen test cell returns an upvalue")
                    }
                },
            );
        assert_eq!(final_return_frame.pc, selected.plan.return_pc);
        assert_eq!(
            final_return_frame.operand_stack,
            vec![Value::Number(11.0), Value::Number(20.0)]
        );
        assert!(
            matches!(
                rt.run_frame(&mut final_return_frame),
                Ok(Value::Number(value)) if value == 20.0
            ),
            "the ordinary selected-frame Return owns final completion"
        );
        let terminal_frame = Frame::from(&final_return_snapshot);
        assert!(
            selected
                .first_unary_final_return_continuation(&rt, &terminal_frame, terminal.clone())
                .is_none(),
            "a terminal callback cannot enter the final-return transition"
        );
        let mut terminal_transition_snapshot = true_false_snapshot.clone();
        terminal_transition_snapshot.operand_stack = vec![
            Value::Number(11.0),
            Value::Object(replacement),
            Value::Undefined,
        ];
        let mut terminal_transition_frame = Frame::from(&terminal_transition_snapshot);
        let terminal_outcome = selected
            .unary_branch_sequence_selected_outcome(&rt, &terminal_transition_frame)
            .expect("the true/false locals select the terminal payload");
        let TaggedCallableSelectedCalleeUnaryBranchSequenceOutcome::TerminalCall {
            callee: terminal_callee,
            arguments: terminal_arguments,
        } = terminal_outcome.clone()
        else {
            panic!("expected terminal branch outcome");
        };
        selected
            .first_unary_terminal_call_continuation(
                &rt,
                &terminal_transition_frame,
                &terminal_outcome,
            )
            .expect("only the terminal table cell may prepare the terminal call")
            .commit(
                &mut terminal_transition_frame,
                terminal_callee,
                terminal_arguments,
            );
        assert_eq!(terminal_transition_frame.pc, selected.plan.terminal_call_pc);
        assert_eq!(
            terminal_transition_frame.operand_stack,
            vec![
                Value::Number(11.0),
                Value::Number(30.0),
                Value::Undefined,
                Value::Object(argument),
                Value::Undefined,
                Value::Undefined,
            ]
        );
        let predicate = selected
            .first_unary_nullish_predicate_admission(&rt, &frame)
            .expect("the selected unary callee should admit its complete pure predicate body");
        assert_eq!(predicate.plan.return_pc, 16);
        assert!(!predicate.evaluate(), "an object is not nullish");
        for (value, expected) in [
            (Value::Undefined, true),
            (Value::Null, true),
            (Value::Boolean(false), false),
        ] {
            let mut contrast_snapshot = snapshot.clone();
            contrast_snapshot.locals[0] = value;
            let contrast_frame = Frame::from(&contrast_snapshot);
            assert_eq!(
                selected
                    .first_unary_nullish_predicate_admission(&rt, &contrast_frame)
                    .expect("predicate admission must remain a shape fact across value inputs")
                    .evaluate(),
                expected
            );
        }
        let mut after_prelude = Frame::from(&snapshot);
        after_prelude.pc = 8;
        assert!(
            selected
                .first_unary_live_cells(&rt, &after_prelude)
                .is_none(),
            "selection after the prelude would consume the operands twice"
        );
        let mut roots = sequence.root_values().to_vec();
        roots.extend(terminal.root_values());
        roots.extend([Value::Object(owner_id), Value::Object(callee)]);
        let _root_scope = rt.push_temporary_value_roots(&roots);
        rt.collect();
        assert!(rt.heap.get(argument).is_some());
        assert!(rt.heap.get(replacement).is_some());

        let mut post_prelude_snapshot = snapshot.clone();
        post_prelude_snapshot.pc = 8;
        post_prelude_snapshot
            .operand_stack
            .push(Value::Number(11.0));
        let mut normal_frame = Frame::from(&post_prelude_snapshot);
        selected
            .first_unary_committed_continuation(&rt, &normal_frame)
            .expect("the selected edge should capture only after its prelude")
            .commit_normal(&mut normal_frame, Value::Number(13.0));
        assert_eq!(normal_frame.pc, 8);
        assert_eq!(
            normal_frame.operand_stack,
            vec![Value::Number(11.0), Value::Number(13.0)]
        );

        let abrupt_frame = Frame::from(&post_prelude_snapshot);
        let abrupt = selected
            .first_unary_committed_continuation(&rt, &abrupt_frame)
            .expect("the selected edge should capture its abrupt completion")
            .commit_abrupt(
                &abrupt_frame,
                RuntimeError::Thrown(Value::String(std::rc::Rc::new(
                    crate::value::JsString::from("selected-edge-abrupt"),
                ))),
            );
        assert!(matches!(
            abrupt,
            RuntimeError::Thrown(Value::String(value)) if value.as_str() == "selected-edge-abrupt"
        ));
        assert_eq!(abrupt_frame.pc, 8);
        assert_eq!(abrupt_frame.operand_stack, vec![Value::Number(11.0)]);

        *cell.borrow_mut() = Value::Object(replacement);
        assert!(
            !admission.still_valid(&rt),
            "a changed captured callee must refuse before a future edge can call it"
        );
        assert!(
            admission.first_call_live_cells(&rt, &outer_frame).is_none(),
            "the first edge must refuse the changed callee before prelude consumption"
        );
        assert!(
            admission
                .rooted_first_call_live_cells(&mut rt, &outer_frame)
                .is_none(),
            "a captured-callee mutation must refuse before a new rooted generated extent exists"
        );
        assert!(
            !selected.still_valid(&rt),
            "the selected-callee frame record must refuse with its equality owner"
        );
        assert!(
            tagged_callable_equality_body_admission(&rt, owner_id).is_some(),
            "a new admission reads the current cell instead of reusing stale identity"
        );
    }

    #[test]
    fn packet_identity_classifier_reads_authoritative_local_and_upvalue_cells() {
        use rusty_js_bytecode::op::{encode_op, encode_u16};

        let module = rusty_js_bytecode::compile_module("0;").expect("compile packet frame");
        let mut frame = Frame::new_module(&module);
        frame.locals.push(Value::Number(1.0));
        frame
            .local_cells
            .push(Some(new_upvalue_cell(Value::Number(7.0))));
        frame
            .upvalues
            .push(new_upvalue_cell(Value::String(std::rc::Rc::new(
                crate::value::JsString::from("capture"),
            ))));
        let packet = LiveFramePacket::from_snapshot(FrameSnapshot::from_frame(&frame, None));

        let mut local = Vec::new();
        encode_op(&mut local, Op::LoadLocal);
        encode_u16(&mut local, 0);
        encode_op(&mut local, Op::Return);
        let local_location = packet_identity_return_location(&local).expect("local body");
        assert_eq!(local_location, LiveFramePacketValueLocation::Local(0));
        assert_eq!(
            packet.read_value_location(local_location),
            Some(Value::Number(7.0))
        );

        let mut upvalue = Vec::new();
        encode_op(&mut upvalue, Op::LoadUpvalue);
        encode_u16(&mut upvalue, 0);
        encode_op(&mut upvalue, Op::Return);
        let upvalue_location = packet_identity_return_location(&upvalue).expect("upvalue body");
        assert_eq!(upvalue_location, LiveFramePacketValueLocation::Upvalue(0));
        assert!(matches!(
            packet.read_value_location(upvalue_location),
            Some(Value::String(value)) if value.as_str() == "capture"
        ));

        local.push(Op::Return as u8);
        assert!(packet_identity_return_location(&local).is_none());
        local.pop();
        local.push(Op::ReturnUndef as u8);
        assert_eq!(
            packet_identity_return_location(&local),
            Some(LiveFramePacketValueLocation::Local(0))
        );
        assert!(packet_identity_return_location(&[Op::LoadLocal as u8]).is_none());

        let operands = packet
            .materialize_call_operands(
                LiveFramePacketValueLocation::Local(0),
                &[LiveFramePacketValueLocation::Upvalue(0)],
            )
            .expect("packet operands");
        assert_eq!(operands.callee, Value::Number(7.0));
        assert!(matches!(
            operands.arguments.as_slice(),
            [Value::String(value)] if value.as_str() == "capture"
        ));
        assert_eq!(operands.root_values().len(), 2);
        assert!(packet
            .materialize_call_operands(
                LiveFramePacketValueLocation::Local(1),
                &[LiveFramePacketValueLocation::Upvalue(0)],
            )
            .is_none());
        assert!(packet
            .root_materialized_call_operands(
                &mut Runtime::new(),
                &Value::Number(8.0),
                LiveFramePacketValueLocation::Local(0),
                &[LiveFramePacketValueLocation::Upvalue(0)],
            )
            .is_none());
        let rooted = packet
            .root_materialized_call_operands(
                &mut Runtime::new(),
                &Value::Number(7.0),
                LiveFramePacketValueLocation::Local(0),
                &[LiveFramePacketValueLocation::Upvalue(0)],
            )
            .expect("rooted packet operands");
        assert_eq!(rooted.operands.root_values().len(), 2);
    }

    #[test]
    fn packet_generated_identity_composes_exact_proto_slot_and_tls_scope() {
        let mut rt = Runtime::new();
        rt.install_intrinsics();
        let Value::Object(function) = rt
            .eval_source_globalish("(function(value) { return value; })".to_string())
            .expect("evaluate identity closure")
        else {
            panic!("identity expression should carry a closure");
        };
        let source_proto = match &rt.obj(function).internal_kind {
            InternalKind::Closure(closure) => closure.proto.proto_rc(),
            other => panic!("expected closure, got {other:?}"),
        };
        assert!(rusty_js_jit::tagged_callable_identity_bytecode_candidate(
            &source_proto
        ));
        let Value::Object(named_function) = rt
            .eval_source_globalish("(function namedIdentity(value) { return value; })".to_string())
            .expect("evaluate named identity closure")
        else {
            panic!("named identity expression should carry a closure");
        };
        let named_proto = match &rt.obj(named_function).internal_kind {
            InternalKind::Closure(closure) => closure.proto.proto_rc(),
            other => panic!("expected named closure, got {other:?}"),
        };
        assert!(
            !rusty_js_jit::tagged_callable_identity_bytecode_candidate(&named_proto),
            "named-expression binding surface must remain outside the identity alphabet"
        );

        let module = rusty_js_bytecode::compile_module("0;").expect("compile packet frame");
        let mut frame = Frame::new_module(&module);
        frame.locals = vec![Value::String(std::rc::Rc::new(
            crate::value::JsString::from("packet identity"),
        ))];
        let mut snapshot = FrameSnapshot::from_frame(&frame, Some(source_proto.clone()));
        snapshot.bytecode = source_proto.bytecode.clone();
        snapshot.constants = source_proto.constants.clone();
        snapshot.source_map = source_proto.source_map.clone();
        snapshot.call_method_sites = source_proto.call_method_sites.clone();
        snapshot.line_starts = source_proto.line_starts.to_vec();
        snapshot.locals_names = source_proto.locals.clone();
        snapshot.catch_param_names = source_proto.catch_param_names.clone();
        snapshot.upvalue_names = source_proto.upvalues.clone();
        snapshot.param_count = usize::from(source_proto.params);
        let packet = LiveFramePacket::from_snapshot(snapshot);

        let prior_runtime = rusty_js_jit::get_current_runtime();
        assert!(matches!(
            packet.invoke_generated_identity(&mut rt),
            Some(TaggedCallableEntryOutcome::Normal(Value::String(value))) if value.as_str() == "packet identity"
        ));
        let cache_len_after_first = tagged_identity_cache_len_for_tests();
        assert!(matches!(
            packet.invoke_generated_identity(&mut rt),
            Some(TaggedCallableEntryOutcome::Normal(Value::String(value))) if value.as_str() == "packet identity"
        ));
        assert_eq!(
            tagged_identity_cache_len_for_tests(),
            cache_len_after_first,
            "the same live prototype must reuse one tagged entry"
        );
        assert_eq!(rusty_js_jit::get_current_runtime(), prior_runtime);

        let mut mismatched = packet.snapshot.clone();
        mismatched.bytecode.push(Op::Return as u8);
        assert!(LiveFramePacket::from_snapshot(mismatched)
            .invoke_generated_identity(&mut rt)
            .is_none());
    }

    #[test]
    fn active_closure_identity_packet_returns_before_interpreter_entry() {
        let _env_lock = PACKET_IDENTITY_ENV_LOCK.lock().expect("environment lock");
        let mut rt = Runtime::new();
        rt.install_intrinsics();
        let Value::Object(function) = rt
            .eval_source_globalish("(function(value) { return value; })".to_string())
            .expect("evaluate identity closure")
        else {
            panic!("identity expression should carry a closure");
        };
        let proto = match &rt.obj(function).internal_kind {
            InternalKind::Closure(closure) => closure.proto.proto_rc(),
            other => panic!("expected closure, got {other:?}"),
        };
        let module = rusty_js_bytecode::compile_module("0;").expect("compile packet frame");
        let mut frame = Frame::new_module(&module);
        frame.locals = vec![Value::String(std::rc::Rc::new(
            crate::value::JsString::from("active packet"),
        ))];
        let mut snapshot = FrameSnapshot::from_frame(&frame, Some(proto.clone()));
        snapshot.bytecode = proto.bytecode.clone();
        snapshot.constants = proto.constants.clone();
        snapshot.source_map = proto.source_map.clone();
        snapshot.call_method_sites = proto.call_method_sites.clone();
        snapshot.line_starts = proto.line_starts.to_vec();
        snapshot.locals_names = proto.locals.clone();
        snapshot.catch_param_names = proto.catch_param_names.clone();
        snapshot.upvalue_names = proto.upvalues.clone();
        snapshot.param_count = usize::from(proto.params);
        let active_frame = Frame::from(&snapshot);
        assert!(matches!(
            rt.try_active_closure_generated_identity(&active_frame, proto),
            Some(Ok(Value::String(value))) if value.as_str() == "active packet"
        ));
    }

    #[test]
    fn call_dispatch_optin_uses_active_identity_packet_and_restores_context() {
        let _env_lock = PACKET_IDENTITY_ENV_LOCK.lock().expect("environment lock");
        let mut rt = Runtime::new();
        rt.install_intrinsics();
        let Value::Object(function) = rt
            .eval_source_globalish("(function(value) { return value; })".to_string())
            .expect("evaluate identity closure")
        else {
            panic!("identity expression should carry a closure");
        };
        let prior_call_depth = rt.call_chain.len();
        std::env::set_var("CRUFT_THP_LIVE_PACKET_IDENTITY_EXECUTE", "1");
        let result = rt.call_function(
            Value::Object(function),
            Value::Undefined,
            vec![Value::String(std::rc::Rc::new(
                crate::value::JsString::from("dispatch packet"),
            ))],
        );
        assert!(matches!(
            result,
            Ok(Value::String(value)) if value.as_str() == "dispatch packet"
        ));
        let object = rt.alloc_object(Object::new_ordinary());
        let object_result = rt.call_function(
            Value::Object(function),
            Value::Undefined,
            vec![Value::Object(object)],
        );
        assert!(matches!(object_result, Ok(Value::Object(id)) if id == object));
        let _result_root = rt.push_temporary_value_roots(&[Value::Object(object)]);
        rt.collect();
        assert!(rt.heap.get(object).is_some());
        std::env::remove_var("CRUFT_THP_LIVE_PACKET_IDENTITY_EXECUTE");
        assert_eq!(rt.call_chain.len(), prior_call_depth);
    }

    #[test]
    fn call_dispatch_optin_uses_active_call1_packet_and_preserves_abrupt_completion() {
        let _env_lock = PACKET_IDENTITY_ENV_LOCK.lock().expect("environment lock");
        std::thread::Builder::new()
            .name("tagged-call1-packet".into())
            .stack_size(64 * 1024 * 1024)
            .spawn(|| {
                let mut rt = Runtime::new();
                rt.install_intrinsics();
                let Value::Object(call1) = rt
                    .eval_source_globalish(
                        "(function call1(callee, value) { return callee(value); })".to_string(),
                    )
                    .expect("evaluate call1 closure")
                else {
                    panic!("call1 expression should carry a closure");
                };
                let Value::Object(identity) = rt
                    .eval_source_globalish("(function(value) { return value; })".to_string())
                    .expect("evaluate identity closure")
                else {
                    panic!("identity expression should carry a closure");
                };
                let Value::Object(nested) = rt
                    .eval_source_globalish(
                        "(function(value) { return (function(inner) { return inner(value); })(function(result) { return result; }); })".to_string(),
                    )
                    .expect("evaluate nested closure")
                else {
                    panic!("nested expression should carry a closure");
                };
                let Value::Object(thrower) = rt
                    .eval_source_globalish(
                        "(function(value) { throw 'packet-call1-error'; })".to_string(),
                    )
                    .expect("evaluate throwing closure")
                else {
                    panic!("thrower expression should carry a closure");
                };
                let prior_call_depth = rt.call_chain.len();
                std::env::set_var("CRUFT_THP_LIVE_PACKET_CALL1_EXECUTE", "1");
                let normal = rt.call_function(
                    Value::Object(call1),
                    Value::Undefined,
                    vec![
                        Value::Object(identity),
                        Value::String(std::rc::Rc::new(crate::value::JsString::from("call1 value"))),
                    ],
                );
                assert!(matches!(normal, Ok(Value::String(value)) if value.as_str() == "call1 value"));
                let nested_normal = rt.call_function(
                    Value::Object(call1),
                    Value::Undefined,
                    vec![
                        Value::Object(nested),
                        Value::String(std::rc::Rc::new(crate::value::JsString::from("nested call1 value"))),
                    ],
                );
                assert!(matches!(nested_normal, Ok(Value::String(value)) if value.as_str() == "nested call1 value"));
                let abrupt = rt.call_function(
                    Value::Object(call1),
                    Value::Undefined,
                    vec![Value::Object(thrower), Value::Undefined],
                );
                std::env::remove_var("CRUFT_THP_LIVE_PACKET_CALL1_EXECUTE");
                assert!(matches!(
                    abrupt,
                    Err(RuntimeError::Thrown(Value::String(value))) if value.as_str() == "packet-call1-error"
                ));
                assert_eq!(rt.call_chain.len(), prior_call_depth);
            })
            .expect("spawn call1 packet test")
            .join()
            .expect("call1 packet test should not panic");
    }

    #[test]
    fn effectful_tagged_completion_consumes_normal_deopt_and_abrupt_once() {
        let mut rt = Runtime::new();
        assert!(matches!(
            consume_effectful_tagged_call_completion(
                &mut rt,
                TaggedCallableEntryOutcome::Normal(Value::Number(7.0)),
            ),
            Some(Ok(Value::Number(value))) if value == 7.0
        ));
        assert!(consume_effectful_tagged_call_completion(
            &mut rt,
            TaggedCallableEntryOutcome::DeoptBeforeEffect,
        )
        .is_none());

        rt.lejit_side_effect_call_error = Some(RuntimeError::Thrown(Value::String(
            std::rc::Rc::new(crate::value::JsString::from("preserved abrupt")),
        )));
        assert!(matches!(
            consume_effectful_tagged_call_completion(
                &mut rt,
                TaggedCallableEntryOutcome::Abrupt(Value::Undefined),
            ),
            Some(Err(RuntimeError::Thrown(Value::String(value)))) if value.as_str() == "preserved abrupt"
        ));
        assert!(rt.lejit_side_effect_call_error.is_none());
    }

    #[test]
    fn generic_call_continuation_roots_object_argument_across_collection() {
        std::thread::Builder::new()
            .name("generic-call-gc-roots".into())
            .stack_size(64 * 1024 * 1024)
            .spawn(|| {
                let mut rt = Runtime::new();
                rt.install_intrinsics();
                let Value::Object(caller) = rt
                    .eval_source_globalish(
                        "(function genericCaller(callee, value) { return callee(value); })"
                            .to_string(),
                    )
                    .expect("evaluate generic caller")
                else {
                    panic!("generic caller should carry a closure");
                };
                let collector = rt.alloc_object(crate::intrinsics::make_native(
                    "collectAndReturn",
                    |rt, args| {
                        rt.collect();
                        Ok(args.first().cloned().unwrap_or(Value::Undefined))
                    },
                ));
                let object = rt.alloc_object(Object::new_ordinary());
                let result = rt.call_function(
                    Value::Object(caller),
                    Value::Undefined,
                    vec![Value::Object(collector), Value::Object(object)],
                );
                assert!(matches!(result, Ok(Value::Object(id)) if id == object));
                assert!(rt.heap.get(object).is_some());
            })
            .expect("spawn generic call GC test")
            .join()
            .expect("generic call GC test should not panic");
    }

    #[test]
    fn generic_call_continuation_preserves_realm_and_call_site_context() {
        std::thread::Builder::new()
            .name("generic-call-context".into())
            .stack_size(64 * 1024 * 1024)
            .spawn(|| {
                let mut rt = Runtime::new();
                rt.install_intrinsics();
                let Value::Object(caller) = rt
                    .eval_source_globalish(
                        "(function genericCaller(callee, value) { return callee(value); })"
                            .to_string(),
                    )
                    .expect("evaluate generic caller")
                else {
                    panic!("generic caller should carry a closure");
                };
                let prior_realm = rt.current_realm;
                let prior_depth = rt.call_chain.len();
                let observed_realm = std::rc::Rc::new(std::cell::Cell::new(usize::MAX));
                let observed_depth = std::rc::Rc::new(std::cell::Cell::new(usize::MAX));
                let native_realm = observed_realm.clone();
                let native_depth = observed_depth.clone();
                let observer = rt.alloc_object(crate::intrinsics::make_native(
                    "contextObserver",
                    move |rt, args| {
                        native_realm.set(rt.current_realm);
                        native_depth.set(rt.call_chain.len());
                        Ok(args.first().cloned().unwrap_or(Value::Undefined))
                    },
                ));
                let result = rt.call_function(
                    Value::Object(caller),
                    Value::Undefined,
                    vec![Value::Object(observer), Value::Number(7.0)],
                );
                assert!(matches!(result, Ok(Value::Number(value)) if value == 7.0));
                assert_eq!(observed_realm.get(), prior_realm);
                assert_eq!(observed_depth.get(), prior_depth + 1);
                assert_eq!(rt.current_realm, prior_realm);
                assert_eq!(rt.call_chain.len(), prior_depth);
            })
            .expect("spawn generic call context test")
            .join()
            .expect("generic call context test should not panic");
    }

    #[test]
    fn packet_call_site_is_live_during_execution_and_restores() {
        let mut rt = Runtime::new();
        rt.install_intrinsics();
        let Value::Object(function) = rt
            .eval_source_globalish("(function packetClosure() {})".to_string())
            .expect("evaluate closure for call-site probe")
        else {
            panic!("eval expression should carry the closure");
        };
        let proto = match &rt.obj(function).internal_kind {
            InternalKind::Closure(closure) => closure.proto.proto_rc(),
            other => panic!("expected closure, got {other:?}"),
        };
        let observed_call_depth = std::rc::Rc::new(std::cell::Cell::new(usize::MAX));
        let observed_call_depth_in_native = observed_call_depth.clone();
        let probe = rt.alloc_object(crate::intrinsics::make_native(
            "packetProbe",
            move |rt, _| {
                observed_call_depth_in_native.set(rt.call_chain.len());
                Ok(Value::Undefined)
            },
        ));
        let global = rt.global_object.expect("runtime has global object");
        rt.object_set(global, "packetProbe".to_string(), Value::Object(probe));
        let mut packet = packet_for("packetProbe();", &rt);
        packet.call_site = Some(CallSite {
            function,
            proto,
            arguments_object: None,
            legacy_arguments_values: None,
            pc: 0,
            accessor_stack_label: None,
            tail_predecessors: Vec::new(),
        });
        let prior_call_depth = rt.call_chain.len();

        assert!(rt.run_live_frame_packet(packet).is_ok());
        assert_eq!(observed_call_depth.get(), prior_call_depth + 1);
        assert_eq!(rt.call_chain.len(), prior_call_depth);
    }
}
