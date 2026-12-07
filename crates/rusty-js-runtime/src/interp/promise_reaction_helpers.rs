use super::lejit_telemetry::record_promise_lazy_arrow_then_handler_value;
use super::{Runtime, RuntimeError};
use crate::value::{
    InternalKind, ObjectRef, PromiseLazyArrowHandler, PromiseReactionHandler, Value,
};

impl Runtime {

    pub(crate) fn remember_pending_promise_reaction_edges(
        &mut self,
        promise: ObjectRef,
        reaction: &crate::value::PromiseReaction,
    ) {
        self.remember_new_value_edge(promise, &Value::Object(reaction.chain));
        if let Some(value) = &reaction.cap_resolve {
            self.remember_new_value_edge(promise, value);
        }
        if let Some(value) = &reaction.cap_reject {
            self.remember_new_value_edge(promise, value);
        }
        for (key, value) in &reaction.async_context {
            self.remember_new_value_edge(promise, &Value::Object(*key));
            self.remember_new_value_edge(promise, value);
        }
        match &reaction.handler {
            Some(PromiseReactionHandler::Callable(value)) => {
                self.remember_new_value_edge(promise, value);
            }
            Some(PromiseReactionHandler::LazyArrow(lazy)) => {
                if let Some(id) = lazy.creation_global {
                    self.remember_new_value_edge(promise, &Value::Object(id));
                }
                if let Some(id) = lazy.import_meta {
                    self.remember_new_value_edge(promise, &Value::Object(id));
                }
                for cell in &lazy.upvalues {
                    self.remember_new_value_edge(promise, &cell.borrow());
                }
                for binding in &lazy.captured_bindings {
                    match binding {
                        crate::value::CapturedBinding::Cell(cell)
                        | crate::value::CapturedBinding::EvalVarShadow { cell, .. }
                        | crate::value::CapturedBinding::ImmutableSelfName { cell, .. } => {
                            self.remember_new_value_edge(promise, &cell.borrow());
                        }
                        crate::value::CapturedBinding::GlobalObject { .. }
                        | crate::value::CapturedBinding::ScriptGlobalVar { .. } => {}
                    }
                }
                if let Some(value) = &lazy.bound_this {
                    self.remember_new_value_edge(promise, value);
                }
                if let Some(cell) = &lazy.bound_this_cell {
                    self.remember_new_value_edge(promise, &cell.borrow());
                }
                if let Some(value) = &lazy.bound_derived_initial_this {
                    self.remember_new_value_edge(promise, value);
                }
                if let Some(id) = lazy.bound_executing_function {
                    self.remember_new_value_edge(promise, &Value::Object(id));
                }
                if let Some(value) = &lazy.bound_new_target {
                    self.remember_new_value_edge(promise, value);
                }
                for id in &lazy.captured_with_env_stack {
                    self.remember_new_value_edge(promise, &Value::Object(*id));
                }
            }
            Some(PromiseReactionHandler::LazyArrowOneCell(lazy)) => {
                if let Some(id) = lazy.creation_global {
                    self.remember_new_value_edge(promise, &Value::Object(id));
                }
                self.remember_new_value_edge(promise, &lazy.upvalue.borrow());
                if let Some(value) = &lazy.bound_this {
                    self.remember_new_value_edge(promise, value);
                }
                if let Some(id) = lazy.bound_executing_function {
                    self.remember_new_value_edge(promise, &Value::Object(id));
                }
            }
            Some(PromiseReactionHandler::AsyncAwaitContinuation {
                promise: nested,
                snapshot,
            }) => {
                self.remember_new_value_edge(promise, &Value::Object(*nested));
                let mut roots = Vec::new();
                snapshot.trace_object_refs(&mut roots);
                for id in roots {
                    self.remember_new_value_edge(promise, &Value::Object(id));
                }
            }
            None => {}
        }
    }

    pub(crate) fn register_pending_lazy_reaction_cells(
        &mut self,
        promise: ObjectRef,
        upvalues: &[crate::value::UpvalueCell],
        bound_this_cell: Option<&crate::value::UpvalueCell>,
    ) {
        for cell in upvalues {
            self.register_upvalue_cell_owner(promise, cell);
        }
        if let Some(cell) = bound_this_cell {
            self.register_upvalue_cell_owner(promise, cell);
        }
    }

    fn promise_reaction_async_context(&self) -> std::collections::HashMap<ObjectRef, Value> {
        let mut async_context = self.als_context_snapshot();
        let process = match self.engine_helpers.get("__cruft_host_process") {
            Some(Value::Object(process)) => Some(*process),
            _ => match self.global_get("process") {
                Value::Object(process) => Some(process),
                _ => None,
            },
        };
        if let Some(process) = process {
            async_context.insert(process, self.object_get(process, "domain"));
        }
        async_context
    }

    pub fn drain_unhandled_rejections(&mut self) -> Vec<(rusty_js_gc::ObjectId, Value)> {
        let ids: Vec<_> = self.pending_unhandled.drain().collect();
        self.reported_unhandled.extend(ids.iter().copied());
        ids.into_iter()
            .filter_map(|id| match &self.heap.get(id)?.internal_kind {
                InternalKind::Promise(ps)
                    if matches!(ps.status, crate::value::PromiseStatus::Rejected) =>
                {
                    Some((id, ps.value.clone()))
                }
                _ => None,
            })
            .collect()
    }

    pub fn mark_rejection_handled(&mut self, id: rusty_js_gc::ObjectId) {
        self.pending_unhandled.remove(&id);
        if self.reported_unhandled.remove(&id) {
            self.pending_rejection_handled.push(id);
        }
    }

    pub fn has_pending_ticks_or_microtasks(&self) -> bool {
        !self.job_queue.nexttick.is_empty() || !self.job_queue.microtasks.is_empty()
    }

    pub fn drain_rejection_handled(&mut self) -> Vec<rusty_js_gc::ObjectId> {
        std::mem::take(&mut self.pending_rejection_handled)
            .into_iter()
            .filter(|id| {
                matches!(
                    self.heap.get(*id).map(|o| &o.internal_kind),
                    Some(InternalKind::Promise(_))
                )
            })
            .collect()
    }

    pub fn unhandled_rejection_checkpoint(
        &self,
    ) -> std::collections::HashSet<rusty_js_gc::ObjectId> {
        self.pending_unhandled.clone()
    }

    pub fn suppress_unhandled_rejections_since(
        &mut self,
        checkpoint: &std::collections::HashSet<rusty_js_gc::ObjectId>,
    ) {
        self.pending_unhandled.retain(|id| checkpoint.contains(id));
    }

    pub(crate) fn suppress_unhandled_rejection_reason(&mut self, reason: &Value) {
        let ids: Vec<_> = self.pending_unhandled.iter().copied().collect();
        for id in ids {
            let matches_reason = match self.heap.get(id).map(|o| &o.internal_kind) {
                Some(InternalKind::Promise(ps))
                    if matches!(ps.status, crate::value::PromiseStatus::Rejected) =>
                {
                    crate::abstract_ops::same_value(&ps.value, reason)
                }
                _ => false,
            };
            if matches_reason {
                self.pending_unhandled.remove(&id);
            }
        }
    }

    pub fn new_promise_capability(
        &mut self,
        ctor: &Value,
    ) -> Result<(Value, Value, Value), RuntimeError> {

        if !self.value_is_constructor(ctor) {
            return Err(RuntimeError::TypeError(
                "NewPromiseCapability: C is not a constructor".into(),
            ));
        }
        let default_promise = self.global_get("Promise");
        if ctor == &default_promise {
            let promise_id = crate::promise::new_promise(self);
            let (resolve_id, reject_id) =
                crate::promise::create_resolving_functions(self, promise_id);
            return Ok((
                Value::Object(promise_id),
                Value::Object(resolve_id),
                Value::Object(reject_id),
            ));
        }

        let cell: std::rc::Rc<std::cell::RefCell<(Value, Value)>> = std::rc::Rc::new(
            std::cell::RefCell::new((Value::Undefined, Value::Undefined)),
        );
        let cell_for_exec = cell.clone();

        let executor = crate::intrinsics::make_native_non_ctor("", 2, move |rt, args| {
            let r = args.first().cloned().unwrap_or(Value::Undefined);
            let j = args.get(1).cloned().unwrap_or(Value::Undefined);
            let mut slot = cell_for_exec.borrow_mut();
            if !matches!(slot.0, Value::Undefined) {
                return Err(RuntimeError::TypeError(
                    "GetCapabilitiesExecutor: [[Resolve]] is already set".into(),
                ));
            }
            if !matches!(slot.1, Value::Undefined) {
                return Err(RuntimeError::TypeError(
                    "GetCapabilitiesExecutor: [[Reject]] is already set".into(),
                ));
            }
            *slot = (r, j);
            rt.promise_capability_roots.push(slot.0.clone());
            rt.promise_capability_roots.push(slot.1.clone());
            Ok(Value::Undefined)
        });
        let exec_id = self.alloc_object(executor);
        let capability_root_start = self.promise_capability_roots.len();
        let _capability_roots =
            self.push_temporary_value_roots(&[ctor.clone(), Value::Object(exec_id)]);
        let promise = self.construct(ctor.clone(), vec![Value::Object(exec_id)]);
        drop(_capability_roots);
        let promise = match promise {
            Ok(value) => value,
            Err(e) => {
                self.promise_capability_roots
                    .truncate(capability_root_start);
                return Err(e);
            }
        };
        let (resolve, reject) = cell.borrow().clone();
        let _returned_capability_roots =
            self.push_temporary_value_roots(&[promise.clone(), resolve.clone(), reject.clone()]);
        self.promise_capability_roots
            .truncate(capability_root_start);
        if !self.is_callable(&resolve) {
            return Err(RuntimeError::TypeError(
                "NewPromiseCapability: resolve is not callable".into(),
            ));
        }
        if !self.is_callable(&reject) {
            return Err(RuntimeError::TypeError(
                "NewPromiseCapability: reject is not callable".into(),
            ));
        }
        Ok((promise, resolve, reject))
    }

    pub fn new_promise_value_via(&mut self) -> Result<Value, RuntimeError> {
        Ok(Value::Object(crate::promise::new_promise(self)))
    }

    pub fn promise_resolve_via(&mut self, v: &Value) -> Result<Value, RuntimeError> {
        self.promise_resolve_via_with_async_trigger(v, None)
    }

    pub fn promise_reject_via(&mut self, v: &Value) -> Result<Value, RuntimeError> {
        let p = crate::promise::new_promise(self);
        crate::promise::reject_promise(self, p, v.clone());
        Ok(Value::Object(p))
    }

    pub fn promise_settle_fulfilled_via(
        &mut self,
        promise: &Value,
        value: &Value,
    ) -> Result<Value, RuntimeError> {
        if let Value::Object(id) = promise {
            crate::promise::resolve_promise(self, *id, value.clone());
        }
        Ok(Value::Undefined)
    }

    pub fn promise_settle_rejected_via(
        &mut self,
        promise: &Value,
        value: &Value,
    ) -> Result<Value, RuntimeError> {
        if let Value::Object(id) = promise {
            crate::promise::reject_promise(self, *id, value.clone());
        }
        Ok(Value::Undefined)
    }

    pub(crate) fn promise_resolve_via_with_async_trigger(
        &mut self,
        v: &Value,
        trigger: Option<Value>,
    ) -> Result<Value, RuntimeError> {
        let _input_roots = self.push_temporary_value_roots(std::slice::from_ref(v));
        if let Value::Object(id) = v {
            if matches!(
                self.obj(*id).internal_kind,
                crate::value::InternalKind::Promise(_)
            ) {
                let ctor = self.spec_get(v, "constructor")?;
                if matches!((&ctor, &self.global_get("Promise")), (Value::Object(a), Value::Object(b)) if a == b)
                {
                    return Ok(v.clone());
                }
            }
        }
        let p = crate::promise::new_promise_with_async_trigger(self, trigger);
        let _resolve_roots = self.push_temporary_value_roots(&[Value::Object(p), v.clone()]);
        crate::promise::resolve_promise(self, p, v.clone());
        Ok(Value::Object(p))
    }

    pub(super) fn promise_then_species_constructor(
        &mut self,
        source: ObjectRef,
        default_promise: &Value,
    ) -> Result<Value, RuntimeError> {
        let ctor_v = self.spec_get(&Value::Object(source), "constructor")?;
        if matches!(ctor_v, Value::Undefined) {
            Ok(default_promise.clone())
        } else if !matches!(ctor_v, Value::Object(_)) {
            Err(RuntimeError::TypeError(
                "Promise.prototype.then: constructor is not an Object".into(),
            ))
        } else {
            let species = match &ctor_v {
                Value::Object(cid) => {
                    let species_sym = match self.global_get("Symbol") {
                        Value::Object(sid) => {
                            let s = self.object_get(sid, "species");
                            if matches!(s, Value::Symbol(_)) {
                                Some(s)
                            } else {
                                None
                            }
                        }
                        _ => None,
                    };
                    let by_symbol = match &species_sym {
                        Some(sym) => self.get_via(&Value::Object(*cid), sym)?,
                        None => Value::Undefined,
                    };
                    if matches!(by_symbol, Value::Undefined) {
                        self.spec_get(&Value::Object(*cid), "@@species")?
                    } else {
                        by_symbol
                    }
                }
                _ => Value::Undefined,
            };
            if matches!(species, Value::Undefined | Value::Null) {
                Ok(ctor_v)
            } else if self.is_callable(&species) {
                Ok(species)
            } else {
                Err(RuntimeError::TypeError(
                    "Promise.prototype.then: constructor[@@species] is not a constructor".into(),
                ))
            }
        }
    }

    pub(super) fn promise_then_chain_capability(
        &mut self,
        source: ObjectRef,
        species_ctor: &Value,
        default_promise_id: Option<ObjectRef>,
    ) -> Result<(ObjectRef, Option<Value>, Option<Value>), RuntimeError> {
        match species_ctor {
            Value::Object(cid) if Some(*cid) == default_promise_id => {
                let trigger = match self.object_get(source, "__async_id__") {
                    Value::Number(n) if n.is_finite() && n >= 1.0 => Some(Value::Number(n)),
                    _ => None,
                };
                Ok((
                    crate::promise::new_promise_with_async_trigger_and_parent(
                        self,
                        trigger,
                        Some(source),
                    ),
                    None,
                    None,
                ))
            }
            _ => {
                let (cap_promise, resolve, reject) = self.new_promise_capability(species_ctor)?;
                match cap_promise {
                    Value::Object(id) => Ok((id, Some(resolve), Some(reject))),
                    _ => Err(RuntimeError::TypeError(
                        "Promise.prototype.then: capability promise is not an object".into(),
                    )),
                }
            }
        }
    }

    pub(super) fn promise_then_push_pending_reactions(
        &mut self,
        source: ObjectRef,
        on_fulfilled: Option<PromiseReactionHandler>,
        on_rejected: Option<PromiseReactionHandler>,
        chain: ObjectRef,
        cap_resolve: Option<Value>,
        cap_reject: Option<Value>,
    ) {
        let async_context = self.promise_reaction_async_context();
        let fulfill = crate::value::PromiseReaction {
            handler: on_fulfilled,
            chain,
            cap_resolve: cap_resolve.clone(),
            cap_reject: cap_reject.clone(),
            async_context: async_context.clone(),
        };
        let reject = crate::value::PromiseReaction {
            handler: on_rejected,
            chain,
            cap_resolve,
            cap_reject,
            async_context,
        };
        self.remember_pending_promise_reaction_edges(source, &fulfill);
        self.remember_pending_promise_reaction_edges(source, &reject);
        let src = self.obj_mut(source);
        if let crate::value::InternalKind::Promise(ps) = &mut src.internal_kind {
            ps.fulfill_reactions.push(fulfill);
            ps.reject_reactions.push(reject);
        }
    }

    pub fn promise_then_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let source = match args.first() {
            Some(Value::Object(id)) => *id,
            _ => {
                return Err(RuntimeError::TypeError(
                    "Promise.then: first arg must be a Promise".into(),
                ))
            }
        };

        if !matches!(self.obj(source).internal_kind, InternalKind::Promise(_)) {
            return Err(RuntimeError::TypeError(
                "Promise.prototype.then called on a non-Promise".into(),
            ));
        }
        let on_fulfilled = args
            .get(1)
            .cloned()
            .filter(|v| self.is_callable(v))
            .map(PromiseReactionHandler::Callable);
        let on_rejected = args
            .get(2)
            .cloned()
            .filter(|v| self.is_callable(v))
            .map(PromiseReactionHandler::Callable);
        record_promise_lazy_arrow_then_handler_value(
            match on_fulfilled.as_ref() {
                Some(PromiseReactionHandler::Callable(value)) => Some(value),
                _ => None,
            },
            match on_rejected.as_ref() {
                Some(PromiseReactionHandler::Callable(value)) => Some(value),
                _ => None,
            },
        );

        let default_promise = self.global_get("Promise");
        let default_promise_id = match &default_promise {
            Value::Object(id) => Some(*id),
            _ => None,
        };

        let species_ctor = self.promise_then_species_constructor(source, &default_promise)?;

        let (chain, cap_resolve, cap_reject) =
            self.promise_then_chain_capability(source, &species_ctor, default_promise_id)?;
        let (status, value) = {
            let s = self.obj(source);
            if let crate::value::InternalKind::Promise(ps) = &s.internal_kind {
                (ps.status, ps.value.clone())
            } else {
                return Err(RuntimeError::TypeError(
                    "Promise.then: first arg not a Promise object".into(),
                ));
            }
        };
        let async_context = self.promise_reaction_async_context();
        match status {
            crate::value::PromiseStatus::Pending => {
                self.promise_then_push_pending_reactions(
                    source,
                    on_fulfilled,
                    on_rejected,
                    chain,
                    cap_resolve,
                    cap_reject,
                );
            }
            crate::value::PromiseStatus::Fulfilled => {
                crate::promise::enqueue_reaction(
                    self,
                    on_fulfilled,
                    value,
                    chain,
                    cap_resolve,
                    cap_reject,
                    false,
                    crate::promise::promise_creation_realm(self, source),
                    async_context,
                );
            }
            crate::value::PromiseStatus::Rejected => {
                self.mark_rejection_handled(source);
                crate::promise::enqueue_reaction(
                    self,
                    on_rejected,
                    value,
                    chain,
                    cap_resolve,
                    cap_reject,
                    true,
                    crate::promise::promise_creation_realm(self, source),
                    async_context,
                );
            }
        }
        Ok(Value::Object(chain))
    }

    pub(crate) fn promise_then_lazy_arrow_via(
        &mut self,
        source: ObjectRef,
        on_fulfilled: PromiseLazyArrowHandler,
    ) -> Result<Value, RuntimeError> {
        if !matches!(self.obj(source).internal_kind, InternalKind::Promise(_)) {
            return Err(RuntimeError::TypeError(
                "Promise.prototype.then called on a non-Promise".into(),
            ));
        }
        let default_promise = self.global_get("Promise");
        let default_promise_id = match &default_promise {
            Value::Object(id) => Some(*id),
            _ => None,
        };
        let species_ctor = self.promise_then_species_constructor(source, &default_promise)?;
        let (chain, cap_resolve, cap_reject) =
            self.promise_then_chain_capability(source, &species_ctor, default_promise_id)?;
        let (status, value) = {
            let s = self.obj(source);
            if let crate::value::InternalKind::Promise(ps) = &s.internal_kind {
                (ps.status, ps.value.clone())
            } else {
                return Err(RuntimeError::TypeError(
                    "Promise.then: first arg not a Promise object".into(),
                ));
            }
        };
        let async_context = self.promise_reaction_async_context();
        match status {
            crate::value::PromiseStatus::Pending => {
                self.register_pending_lazy_reaction_cells(
                    source,
                    &on_fulfilled.upvalues,
                    on_fulfilled.bound_this_cell.as_ref(),
                );
                self.promise_then_push_pending_reactions(
                    source,
                    Some(on_fulfilled.into_reaction_handler()),
                    None,
                    chain,
                    cap_resolve,
                    cap_reject,
                );
            }
            crate::value::PromiseStatus::Fulfilled => {
                crate::promise::enqueue_reaction(
                    self,
                    Some(on_fulfilled.into_reaction_handler()),
                    value,
                    chain,
                    cap_resolve,
                    cap_reject,
                    false,
                    crate::promise::promise_creation_realm(self, source),
                    async_context,
                );
            }
            crate::value::PromiseStatus::Rejected => {
                self.mark_rejection_handled(source);
                crate::promise::enqueue_reaction(
                    self,
                    None,
                    value,
                    chain,
                    cap_resolve,
                    cap_reject,
                    true,
                    crate::promise::promise_creation_realm(self, source),
                    async_context,
                );
            }
        }
        Ok(Value::Object(chain))
    }

    pub fn promise_catch_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let source = args.first().cloned().unwrap_or(Value::Undefined);
        let on_rejected = args.get(1).cloned().unwrap_or(Value::Undefined);

        if matches!(source, Value::Undefined | Value::Null) {
            return Err(RuntimeError::TypeError(
                "Promise.prototype.catch: this is null or undefined".into(),
            ));
        }
        let receiver = match &source {
            Value::Object(_) => source.clone(),
            _ => self.to_object(&source)?,
        };
        let then_fn = self.get_via(
            &receiver,
            &Value::String(std::rc::Rc::new(crate::value::JsString::from("then"))),
        )?;
        self.call_function(then_fn, receiver, vec![Value::Undefined, on_rejected])
    }

    pub fn promise_resolve_with_ctor(
        &mut self,
        c: &Value,
        x: Value,
    ) -> Result<Value, RuntimeError> {
        if let Value::Object(xid) = &x {
            if matches!(self.obj(*xid).internal_kind, InternalKind::Promise(_)) {
                let xc = self.spec_get(&x, "constructor")?;
                if matches!((&xc, c), (Value::Object(a), Value::Object(b)) if a == b) {
                    return Ok(x);
                }
            }
        }
        let (promise, resolve, _reject) = self.new_promise_capability(c)?;
        self.call_function(resolve, Value::Undefined, vec![x])?;
        Ok(promise)
    }

    pub fn promise_finally_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let source = args.first().cloned().unwrap_or(Value::Undefined);
        if matches!(source, Value::Undefined | Value::Null) {
            return Err(RuntimeError::TypeError(
                "Promise.prototype.finally: this is null or undefined".into(),
            ));
        }
        let receiver = match &source {
            Value::Object(_) => source.clone(),
            _ => self.to_object(&source)?,
        };
        let on_finally = args.get(1).cloned().unwrap_or(Value::Undefined);
        let (then_arg, catch_arg) = if !self.is_callable(&on_finally) {

            (on_finally.clone(), on_finally)
        } else {

            let default_promise = self.global_get("Promise");
            let species = self.species_constructor(&receiver, default_promise)?;

            let of_then = on_finally.clone();
            let c_then = species.clone();
            let then_fn_roots = {
                let mut roots = Vec::new();
                if let Value::Object(id) = &of_then {
                    roots.push(*id);
                }
                if let Value::Object(id) = &c_then {
                    roots.push(*id);
                }
                roots
            };
            let mut then_fn = crate::intrinsics::make_native_non_ctor("", 1, move |rt, args| {
                let value = args.first().cloned().unwrap_or(Value::Undefined);
                let result = rt.call_function(of_then.clone(), Value::Undefined, Vec::new())?;
                let p = rt.promise_resolve_with_ctor(&c_then, result)?;
                let v = value.clone();
                let thunk =
                    crate::intrinsics::make_native_non_ctor("", 0, move |_rt, _a| Ok(v.clone()));
                let thunk_id = rt.alloc_object(thunk);
                let _finally_roots = rt.push_temporary_value_roots(&[
                    value.clone(),
                    p.clone(),
                    Value::Object(thunk_id),
                ]);
                let then = rt.get_via(
                    &p,
                    &Value::String(std::rc::Rc::new(crate::value::JsString::from("then"))),
                )?;
                rt.call_function(then, p, vec![Value::Object(thunk_id)])
            });
            if let InternalKind::Function(f) = &mut then_fn.internal_kind {
                f.roots = then_fn_roots;
            }
            let then_id = self.alloc_object(then_fn);

            let of_catch = on_finally.clone();
            let c_catch = species;
            let catch_fn_roots = {
                let mut roots = Vec::new();
                if let Value::Object(id) = &of_catch {
                    roots.push(*id);
                }
                if let Value::Object(id) = &c_catch {
                    roots.push(*id);
                }
                roots
            };
            let mut catch_fn = crate::intrinsics::make_native_non_ctor("", 1, move |rt, args| {
                let reason = args.first().cloned().unwrap_or(Value::Undefined);
                let result = rt.call_function(of_catch.clone(), Value::Undefined, Vec::new())?;
                let p = rt.promise_resolve_with_ctor(&c_catch, result)?;
                let r = reason.clone();
                let thrower = crate::intrinsics::make_native_non_ctor("", 0, move |_rt, _a| {
                    Err(RuntimeError::Thrown(r.clone()))
                });
                let thrower_id = rt.alloc_object(thrower);
                let _finally_roots = rt.push_temporary_value_roots(&[
                    reason.clone(),
                    p.clone(),
                    Value::Object(thrower_id),
                ]);
                let then = rt.get_via(
                    &p,
                    &Value::String(std::rc::Rc::new(crate::value::JsString::from("then"))),
                )?;
                rt.call_function(then, p, vec![Value::Object(thrower_id)])
            });
            if let InternalKind::Function(f) = &mut catch_fn.internal_kind {
                f.roots = catch_fn_roots;
            }
            let catch_id = self.alloc_object(catch_fn);
            (Value::Object(then_id), Value::Object(catch_id))
        };
        let then_fn = self.get_via(
            &receiver,
            &Value::String(std::rc::Rc::new(crate::value::JsString::from("then"))),
        )?;
        self.call_function(then_fn, receiver, vec![then_arg, catch_arg])
    }
}
