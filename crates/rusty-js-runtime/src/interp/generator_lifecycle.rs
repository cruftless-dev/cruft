use super::frame::{inject_return_into_frame, RootSource};
use super::{
    inject_delegate_return_into_frame, inject_throw_into_frame, is_return_finally_sentinel,
    AsyncResume, Frame, FrameSnapshot, Runtime, RuntimeError,
};
use crate::value::{
    AsyncGenRequest, AsyncGenRequestKind, GeneratorObject, GeneratorState, InternalKind, Object,
    ObjectRef, PromiseReactionHandler, Value,
};
use std::rc::Rc;

impl Runtime {
    pub fn new_generator_scaffold(&mut self) -> ObjectRef {
        let mut obj = Object::new_ordinary();
        obj.proto = self.generator_prototype;
        obj.internal_kind = InternalKind::Generator(Box::new(GeneratorObject {
            state: GeneratorState::SuspendedStart,
            continuation: None,
            yielded_value: None,
            yielded_delegate_result: false,
            pending_return: None,
            delegate: None,
            request_queue: std::collections::VecDeque::new(),
            is_async: false,
        }));
        let generator = self.alloc_object(obj);
        generator
    }

    pub(super) fn new_generator_with_continuation(
        &mut self,
        snapshot: FrameSnapshot,
        instance_proto: Option<ObjectRef>,
    ) -> ObjectRef {
        let generator = self.new_generator_scaffold();
        if let Some(proto) = instance_proto {
            self.obj_mut(generator).proto = Some(proto);
        }
        if let InternalKind::Generator(g) = &mut self.obj_mut(generator).internal_kind {
            g.continuation = Some(Box::new(snapshot));
        }
        generator
    }

    pub(super) fn new_async_generator_with_continuation(
        &mut self,
        snapshot: FrameSnapshot,
    ) -> ObjectRef {
        let mut obj = Object::new_ordinary();
        obj.proto = self.async_generator_prototype;
        obj.internal_kind = InternalKind::Generator(Box::new(GeneratorObject {
            state: GeneratorState::SuspendedStart,
            continuation: Some(Box::new(snapshot)),
            yielded_value: None,
            yielded_delegate_result: false,
            pending_return: None,
            delegate: None,
            request_queue: std::collections::VecDeque::new(),
            is_async: true,
        }));
        let generator = self.alloc_object(obj);
        generator
    }

    pub(super) fn new_async_generator_with_continuation_in_realm(
        &mut self,
        snapshot: FrameSnapshot,
        realm_idx: usize,
        instance_proto: Option<ObjectRef>,
    ) -> ObjectRef {
        let mut obj = Object::new_ordinary();
        obj.proto = instance_proto.or_else(|| {
            self.realms
                .get(realm_idx)
                .and_then(|realm| realm.async_generator_prototype)
                .or(self.async_generator_prototype)
        });
        obj.internal_kind = InternalKind::Generator(Box::new(GeneratorObject {
            state: GeneratorState::SuspendedStart,
            continuation: Some(Box::new(snapshot)),
            yielded_value: None,
            yielded_delegate_result: false,
            pending_return: None,
            delegate: None,
            request_queue: std::collections::VecDeque::new(),
            is_async: true,
        }));
        let generator = self.alloc_object(obj);
        generator
    }

    pub fn with_active_generator_for_yield<F, T>(
        &mut self,
        generator: ObjectRef,
        f: F,
    ) -> Result<T, RuntimeError>
    where
        F: FnOnce(&mut Self) -> Result<T, RuntimeError>,
    {
        let prior = self.active_generator_for_yield.replace(generator);
        let result = f(self);
        self.active_generator_for_yield = prior;
        result
    }

    pub(super) fn settle_async_gen_promise(
        &mut self,
        p: ObjectRef,
        outcome: Result<Value, RuntimeError>,
    ) {
        match outcome {
            Ok(result_obj) => crate::promise::resolve_promise(self, p, result_obj),
            Err(RuntimeError::Thrown(v)) => crate::promise::reject_promise(self, p, v),
            Err(e) => {

                let (kind, msg) = match &e {
                    RuntimeError::TypeError(m) => ("TypeError", m.clone()),
                    RuntimeError::RangeError(m) => ("RangeError", m.clone()),
                    RuntimeError::ReferenceError(m) => ("ReferenceError", m.clone()),
                    RuntimeError::SyntaxError(m) => ("SyntaxError", m.clone()),
                    other => ("Error", format!("{:?}", other)),
                };
                let reason = match crate::intrinsics::make_error_instance(self, kind, &msg) {
                    Some(id) => Value::Object(id),
                    None => Value::String(Rc::new(crate::value::JsString::from(format!(
                        "{}({})",
                        kind, msg
                    )))),
                };
                crate::promise::reject_promise(self, p, reason);
            }
        }
    }

    fn async_generator_settle(
        &mut self,
        outcome: Result<Value, RuntimeError>,
    ) -> Result<Value, RuntimeError> {
        let p = crate::promise::new_promise(self);
        self.settle_async_gen_promise(p, outcome);
        Ok(Value::Object(p))
    }

    pub(crate) fn is_async_generator_object(&self, generator: ObjectRef) -> bool {
        let Some(ag_proto) = self.async_generator_prototype else {
            return false;
        };
        let mut cur = self.obj(generator).proto;
        while let Some(c) = cur {
            if c == ag_proto {
                return true;
            }
            cur = self.obj(c).proto;
        }
        false
    }

    pub(super) fn pop_async_generator_front_promise(
        &mut self,
        generator: ObjectRef,
        fallback: ObjectRef,
    ) -> ObjectRef {
        if let InternalKind::Generator(g) = &mut self.obj_mut(generator).internal_kind {
            if let Some(front) = g.request_queue.pop_front() {
                return front.promise;
            }
        }
        fallback
    }

    pub(crate) fn async_generator_step_or_enqueue(
        &mut self,
        generator: ObjectRef,
        kind: AsyncGenRequestKind,
        value: Value,
    ) -> Value {
        let executing = matches!(
            &self.obj(generator).internal_kind,
            InternalKind::Generator(g)
                if matches!(
                    g.state,
                    GeneratorState::Executing | GeneratorState::AwaitingYield
                )
        );
        let p = crate::promise::new_promise(self);
        let should_schedule =
            if let InternalKind::Generator(g) = &mut self.obj_mut(generator).internal_kind {
                let was_empty = g.request_queue.is_empty();
                g.request_queue.push_back(AsyncGenRequest {
                    kind,
                    value,
                    promise: p,
                });
                was_empty && !executing
            } else {
                false
            };
        if should_schedule {
            if matches!(kind, AsyncGenRequestKind::Next) {
                self.start_async_generator_front_request(generator);
            } else {
                self.enqueue_microtask_rooted(
                    "AsyncGeneratorDrainQueue",
                    vec![generator],
                    move |rt| {
                        rt.drain_async_generator_queue(generator);
                        Ok(())
                    },
                );
            }
        }
        Value::Object(p)
    }

    pub(super) fn push_completion_roots(
        completion: &Result<Value, RuntimeError>,
        roots: &mut Vec<ObjectRef>,
    ) {
        match completion {
            Ok(value)
            | Err(RuntimeError::Thrown(value))
            | Err(RuntimeError::AsyncHookFatal(value)) => Self::push_value_root(value, roots),
            Err(RuntimeError::AsyncAwaitSuspended(snapshot, awaited))
            | Err(RuntimeError::ModuleAwaitSuspended(snapshot, awaited)) => {
                snapshot.collect_roots(roots);
                Self::push_value_root(awaited, roots);
            }
            Err(_) => {}
        }
    }

    pub(super) fn settle_async_generator_front_and_drain(
        &mut self,
        generator: ObjectRef,
        req: AsyncGenRequest,
        outcome: Result<Value, RuntimeError>,
    ) {
        let promise = self.pop_async_generator_front_promise(generator, req.promise);
        self.settle_async_gen_promise(promise, outcome);
        self.drain_async_generator_queue(generator);
    }

    fn start_async_generator_front_request(&mut self, generator: ObjectRef) {
        let req = if let InternalKind::Generator(g) = &self.obj(generator).internal_kind {
            g.request_queue.front().cloned()
        } else {
            None
        };
        let Some(req) = req else { return };
        let outcome = self.run_async_gen_request(generator, req.kind, req.value.clone());
        match outcome {
            Err(RuntimeError::AsyncAwaitSuspended(snapshot, awaited)) => {
                if let InternalKind::Generator(g) = &mut self.obj_mut(generator).internal_kind {
                    g.state = GeneratorState::AwaitingYield;
                }
                self.park_async_generator_await(generator, req, snapshot, awaited);
            }
            other => {
                if matches!(req.kind, AsyncGenRequestKind::Next)
                    && matches!(
                        &other,
                        Ok(Value::Object(result_id))
                            if matches!(self.object_get(*result_id, "done"), Value::Boolean(true))
                    )
                {
                    self.settle_async_generator_front_and_drain(generator, req, other);
                    return;
                }
                let mut roots = vec![generator, req.promise];
                Self::push_value_root(&req.value, &mut roots);

                Self::push_completion_roots(&other, &mut roots);
                self.enqueue_microtask_rooted("AsyncGeneratorDrainQueue", roots, move |rt| {
                    rt.settle_async_generator_front_and_drain(generator, req, other);
                    Ok(())
                });
            }
        }
    }

    pub(super) fn drain_async_generator_queue(&mut self, generator: ObjectRef) {
        loop {
            let req = if let InternalKind::Generator(g) = &mut self.obj_mut(generator).internal_kind
            {
                g.request_queue.pop_front()
            } else {
                None
            };
            let Some(req) = req else { break };
            let outcome = self.run_async_gen_request(generator, req.kind, req.value.clone());
            match outcome {
                Err(RuntimeError::AsyncAwaitSuspended(snapshot, awaited)) => {
                    if let InternalKind::Generator(g) = &mut self.obj_mut(generator).internal_kind {
                        g.request_queue.push_front(req.clone());
                        g.state = GeneratorState::AwaitingYield;
                    }
                    self.park_async_generator_await(generator, req, snapshot, awaited);
                    break;
                }
                other => self.settle_async_gen_promise(req.promise, other),
            }
        }
    }

    fn finish_async_generator_resumed_frame(
        &mut self,
        generator: ObjectRef,
        result: Result<Value, RuntimeError>,
    ) -> Result<Value, RuntimeError> {
        match result {
            Ok(value) => {
                let (yielded, delegated_result) = match &self.obj(generator).internal_kind {
                    InternalKind::Generator(g)
                        if matches!(g.state, GeneratorState::SuspendedYield) =>
                    {
                        (true, g.yielded_delegate_result)
                    }
                    _ => (false, false),
                };
                if yielded {
                    if delegated_result {
                        Ok(value)
                    } else {
                        Ok(self.generator_result_object(value, false))
                    }
                } else {
                    if let InternalKind::Generator(g) = &mut self.obj_mut(generator).internal_kind {
                        g.state = GeneratorState::Completed;
                        g.continuation = None;
                        g.delegate = None;
                        g.yielded_delegate_result = false;
                        g.pending_return = None;
                    }
                    Ok(self.generator_result_object(value, true))
                }
            }
            Err(RuntimeError::AsyncAwaitSuspended(snapshot, awaited)) => {
                Err(RuntimeError::AsyncAwaitSuspended(snapshot, awaited))
            }
            Err(e) => {
                if let RuntimeError::Thrown(v) = &e {
                    if is_return_finally_sentinel(v) {
                        if let InternalKind::Generator(g) =
                            &mut self.obj_mut(generator).internal_kind
                        {
                            let return_value = g.pending_return.take().unwrap_or(Value::Undefined);
                            g.state = GeneratorState::Completed;
                            g.continuation = None;
                            g.delegate = None;
                            return Ok(self.generator_result_object(return_value, true));
                        }
                    }
                }
                if let InternalKind::Generator(g) = &mut self.obj_mut(generator).internal_kind {
                    g.state = GeneratorState::Completed;
                    g.continuation = None;
                    g.delegate = None;
                    g.yielded_delegate_result = false;
                }
                Err(e)
            }
        }
    }

    fn resume_async_generator_await(
        &mut self,
        generator: ObjectRef,
        req: AsyncGenRequest,
        snapshot: FrameSnapshot,
        resume: AsyncResume,
    ) {
        let mut frame = Frame::from(&snapshot);
        let injected = match resume {
            AsyncResume::Value(v) => {
                frame.push(v);
                Ok(())
            }
            AsyncResume::Throw(reason) => inject_throw_into_frame(&mut frame, reason),
        };
        let outcome = match injected {
            Ok(()) => {
                let prior_global = self.global_object;
                if let Some(global) = snapshot.creation_global {
                    self.global_object = Some(global);
                }
                let result = self.run_snapshot_frame_with_module_url(&snapshot, |rt| {
                    rt.with_active_generator_for_yield(generator, |rt| rt.run_frame(&mut frame))
                });
                self.global_object = prior_global;
                self.finish_async_generator_resumed_frame(generator, result)
            }
            Err(e) => {
                if let InternalKind::Generator(g) = &mut self.obj_mut(generator).internal_kind {
                    g.state = GeneratorState::Completed;
                    g.continuation = None;
                    g.delegate = None;
                    g.pending_return = None;
                    g.yielded_delegate_result = false;
                }
                Err(e)
            }
        };
        match outcome {
            Err(RuntimeError::AsyncAwaitSuspended(snapshot, awaited)) => {
                if let InternalKind::Generator(g) = &mut self.obj_mut(generator).internal_kind {
                    g.state = GeneratorState::AwaitingYield;
                }
                self.park_async_generator_await(generator, req, snapshot, awaited);
            }
            other => self.settle_async_generator_front_and_drain(generator, req, other),
        }
    }

    pub(super) fn park_async_generator_await(
        &mut self,
        generator: ObjectRef,
        req: AsyncGenRequest,
        snapshot: FrameSnapshot,
        awaited: Value,
    ) {
        let awaited_promise = match self.promise_resolve_via(&awaited) {
            Ok(Value::Object(id)) => id,
            _ => {
                let np = crate::promise::new_promise(self);
                crate::promise::resolve_promise(self, np, awaited);
                np
            }
        };
        let (status, value) = match &self.obj(awaited_promise).internal_kind {
            InternalKind::Promise(ps) => (ps.status, ps.value.clone()),
            _ => (crate::value::PromiseStatus::Pending, Value::Undefined),
        };
        match status {
            crate::value::PromiseStatus::Fulfilled => {
                self.mark_rejection_handled(awaited_promise);
                let mut roots = vec![generator, req.promise, awaited_promise];
                Self::push_value_root(&req.value, &mut roots);
                Self::push_value_root(&value, &mut roots);
                snapshot.collect_roots(&mut roots);
                self.enqueue_microtask_rooted("AsyncGeneratorAwaitResume", roots, move |rt| {
                    rt.resume_async_generator_await(
                        generator,
                        req,
                        snapshot,
                        AsyncResume::Value(value),
                    );
                    Ok(())
                });
            }
            crate::value::PromiseStatus::Rejected => {
                self.mark_rejection_handled(awaited_promise);
                let mut roots = vec![generator, req.promise, awaited_promise];
                Self::push_value_root(&req.value, &mut roots);
                Self::push_value_root(&value, &mut roots);
                snapshot.collect_roots(&mut roots);
                self.enqueue_microtask_rooted("AsyncGeneratorAwaitResumeThrow", roots, move |rt| {
                    rt.resume_async_generator_await(
                        generator,
                        req,
                        snapshot,
                        AsyncResume::Throw(value),
                    );
                    Ok(())
                });
            }
            crate::value::PromiseStatus::Pending => {

                let mut root_ids = vec![generator, req.promise, awaited_promise];
                Self::push_value_root(&req.value, &mut root_ids);
                snapshot.collect_roots(&mut root_ids);
                let root_vals: Vec<Value> = root_ids.into_iter().map(Value::Object).collect();
                static ASYNCGEN_AWAIT_SEQ: std::sync::atomic::AtomicU64 =
                    std::sync::atomic::AtomicU64::new(0);
                let root_key = format!(
                    "asyncgen.await.pending.{}",
                    ASYNCGEN_AWAIT_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
                );
                self.retain_host_roots(root_key.clone(), root_vals);
                let req_f = req.clone();
                let snap_f = snapshot.clone();
                let key_f = root_key.clone();
                let fulfill = crate::intrinsics::make_native_with_length("", 1, move |rt, args| {
                    rt.release_host_roots(&key_f);
                    let v = args.first().cloned().unwrap_or(Value::Undefined);
                    rt.resume_async_generator_await(
                        generator,
                        req_f.clone(),
                        snap_f.clone(),
                        AsyncResume::Value(v),
                    );
                    Ok(Value::Undefined)
                });
                let key_r = root_key;
                let reject = crate::intrinsics::make_native_with_length("", 1, move |rt, args| {
                    rt.release_host_roots(&key_r);
                    let reason = args.first().cloned().unwrap_or(Value::Undefined);
                    rt.resume_async_generator_await(
                        generator,
                        req.clone(),
                        snapshot.clone(),
                        AsyncResume::Throw(reason),
                    );
                    Ok(Value::Undefined)
                });
                let fid = self.alloc_object(fulfill);
                let rid = self.alloc_object(reject);
                let fulfill_reaction = crate::value::PromiseReaction {
                    handler: Some(PromiseReactionHandler::Callable(Value::Object(fid))),
                    chain: awaited_promise,
                    cap_resolve: None,
                    cap_reject: None,
                    async_context: Default::default(),
                };
                let reject_reaction = crate::value::PromiseReaction {
                    handler: Some(PromiseReactionHandler::Callable(Value::Object(rid))),
                    chain: awaited_promise,
                    cap_resolve: None,
                    cap_reject: None,
                    async_context: Default::default(),
                };
                self.remember_pending_promise_reaction_edges(awaited_promise, &fulfill_reaction);
                self.remember_pending_promise_reaction_edges(awaited_promise, &reject_reaction);
                if let InternalKind::Promise(ps) = &mut self.obj_mut(awaited_promise).internal_kind
                {
                    ps.fulfill_reactions.push(fulfill_reaction);
                    ps.reject_reactions.push(reject_reaction);
                }
            }
        }
    }

    pub(super) fn get_async_iterator_for_yield_delegate(
        &mut self,
        iterable: Value,
    ) -> Result<(ObjectRef, Value, bool), RuntimeError> {
        let receiver = match &iterable {
            Value::Object(id) => *id,
            Value::Undefined | Value::Null => {
                let err = crate::intrinsics::make_error_instance(
                    self,
                    "TypeError",
                    "yield* cannot iterate undefined or null",
                );
                return Err(match err {
                    Some(id) => RuntimeError::Thrown(Value::Object(id)),
                    None => {
                        RuntimeError::TypeError("yield* cannot iterate undefined or null".into())
                    }
                });
            }
            other => match self.to_object(other)? {
                Value::Object(id) => id,
                _ => {
                    return Err(RuntimeError::TypeError(
                        "yield* iterable cannot be converted to object".into(),
                    ))
                }
            },
        };
        let async_method = self.get_method(&Value::Object(receiver), "@@asyncIterator")?;
        let mut async_from_sync = false;
        let method = if matches!(async_method, Value::Undefined | Value::Null) {
            async_from_sync = true;
            self.get_method(&Value::Object(receiver), "@@iterator")?
        } else if !self.is_callable(&async_method) {
            let err = crate::intrinsics::make_error_instance(
                self,
                "TypeError",
                "yield* @@asyncIterator is not callable",
            );
            return Err(match err {
                Some(id) => RuntimeError::Thrown(Value::Object(id)),
                None => RuntimeError::TypeError("yield* @@asyncIterator is not callable".into()),
            });
        } else {
            async_method
        };
        if !self.is_callable(&method) {
            let err = crate::intrinsics::make_error_instance(
                self,
                "TypeError",
                "yield* iterator method is not callable",
            );
            return Err(match err {
                Some(id) => RuntimeError::Thrown(Value::Object(id)),
                None => RuntimeError::TypeError("yield* iterator method is not callable".into()),
            });
        }
        let iterator = self.call_function(method, Value::Object(receiver), Vec::new())?;
        let iterator = match iterator {
            Value::Object(id) => id,
            _ => {
                return Err(RuntimeError::TypeError(
                    "yield* iterator is not an object".into(),
                ))
            }
        };
        let next = self.spec_get(&Value::Object(iterator), "next")?;
        if !self.is_callable(&next) {
            return Err(RuntimeError::TypeError(
                "yield* iterator next is not callable".into(),
            ));
        }
        Ok((iterator, next, async_from_sync))
    }

    pub(super) fn get_sync_iterator_for_yield_delegate(
        &mut self,
        iterable: Value,
    ) -> Result<(ObjectRef, Value), RuntimeError> {
        let receiver = match iterable {
            Value::Object(id) => id,
            Value::Undefined | Value::Null => {
                return Err(RuntimeError::TypeError(
                    "yield* cannot iterate undefined or null".into(),
                ))
            }
            ref other => match self.to_object(other)? {
                Value::Object(id) => id,
                _ => {
                    return Err(RuntimeError::TypeError(
                        "yield* iterable cannot be converted to object".into(),
                    ))
                }
            },
        };
        let method = self.get_method(&Value::Object(receiver), "@@iterator")?;
        if !self.is_callable(&method) {
            return Err(RuntimeError::TypeError(
                "yield* iterator method is not callable".into(),
            ));
        }
        let iterator = self.call_function(method, Value::Object(receiver), Vec::new())?;
        let iterator = match iterator {
            Value::Object(id) => id,
            _ => {
                return Err(RuntimeError::TypeError(
                    "yield* iterator is not an object".into(),
                ))
            }
        };
        let next = self.spec_get(&Value::Object(iterator), "next")?;
        if !self.is_callable(&next) {
            return Err(RuntimeError::TypeError(
                "yield* iterator next is not callable".into(),
            ));
        }
        Ok((iterator, next))
    }

    pub(super) fn yield_delegate_next(
        &mut self,
        iterator: ObjectRef,
        next: Value,
        is_async: bool,
        async_from_sync: bool,
        args: Vec<Value>,
    ) -> Result<(bool, Value), RuntimeError> {
        let result = self.call_function(next, Value::Object(iterator), args)?;
        self.yield_delegate_result_done_value(iterator, result, is_async, async_from_sync)
    }

    pub(super) fn yield_delegate_result_done_value(
        &mut self,
        iterator: ObjectRef,
        result: Value,
        is_async: bool,
        async_from_sync: bool,
    ) -> Result<(bool, Value), RuntimeError> {
        let result = if is_async {
            let await_fn = self
                .engine_helpers
                .get("__await")
                .cloned()
                .unwrap_or(Value::Undefined);
            if self.is_callable(&await_fn) {
                let _await_roots = self.push_temporary_value_roots(&[
                    Value::Object(iterator),
                    await_fn.clone(),
                    result.clone(),
                ]);
                self.call_function(await_fn, Value::Undefined, vec![result])?
            } else {
                result
            }
        } else {
            result
        };
        let result = match result {
            Value::Object(id) => id,
            _ => return Err(self.make_type_error_throw("yield* iterator result is not an object")),
        };
        let _result_roots =
            self.push_temporary_value_roots(&[Value::Object(iterator), Value::Object(result)]);
        let done = crate::abstract_ops::to_boolean(&self.spec_get(&Value::Object(result), "done")?);
        if !is_async && !done {
            return Ok((false, Value::Object(result)));
        }
        let raw_value = self.spec_get(&Value::Object(result), "value")?;
        let _value_roots = self.push_temporary_value_roots(&[
            Value::Object(iterator),
            Value::Object(result),
            raw_value.clone(),
        ]);
        let value = if async_from_sync {
            let await_fn = self
                .engine_helpers
                .get("__await")
                .cloned()
                .unwrap_or(Value::Undefined);
            if self.is_callable(&await_fn) {
                let _await_value_roots = self.push_temporary_value_roots(&[
                    Value::Object(iterator),
                    Value::Object(result),
                    await_fn.clone(),
                    raw_value.clone(),
                ]);
                match self.call_function(await_fn, Value::Undefined, vec![raw_value]) {
                    Ok(value) => value,
                    Err(e) => {
                        if async_from_sync && !done {
                            if let RuntimeError::Thrown(reason) = &e {
                                self.suppress_unhandled_rejection_reason(reason);
                            }
                            let _ = self.iterator_close_object(iterator);
                        }
                        return Err(e);
                    }
                }
            } else {
                raw_value
            }
        } else {
            raw_value
        };
        Ok((done, value))
    }

    pub(super) fn resume_generator_after_delegate_error(
        &mut self,
        generator: ObjectRef,
        snapshot: &FrameSnapshot,
        err: RuntimeError,
    ) -> Result<Value, RuntimeError> {
        match err {
            RuntimeError::Thrown(v) => {
                self.resume_generator_after_delegate_abrupt(generator, snapshot, v)
            }
            RuntimeError::TypeError(msg) => match self.make_type_error_throw(&msg) {
                RuntimeError::Thrown(v) => {
                    self.resume_generator_after_delegate_abrupt(generator, snapshot, v)
                }
                e => Err(e),
            },
            e => Err(e),
        }
    }

    pub(super) fn async_generator_await_return_value(
        &mut self,
        generator: ObjectRef,
        value: Value,
    ) -> Result<Value, RuntimeError> {
        if !self.is_async_generator_object(generator) {
            return Ok(value);
        }
        let await_fn = self
            .engine_helpers
            .get("__await")
            .cloned()
            .unwrap_or(Value::Undefined);
        let awaited = if self.is_callable(&await_fn) {
            self.call_function(await_fn, Value::Undefined, vec![value])?
        } else {
            value
        };
        let _ = crate::job_queue::pump_one_microtask(self)?;
        Ok(awaited)
    }

    pub(super) fn resume_generator_after_delegate_completion(
        &mut self,
        generator: ObjectRef,
        snapshot: &FrameSnapshot,
        value: Value,
    ) -> Result<Value, RuntimeError> {
        let mut frame = Frame::from(snapshot);
        frame.pc = frame.pc.saturating_add(1);
        if !frame.operand_stack.is_empty() {
            let _ = frame.pop()?;
        }
        frame.push(value);
        let result = self.with_active_generator_for_yield(generator, |rt| rt.run_frame(&mut frame));
        match result {
            Ok(mut out) => {
                let yielded = matches!(
                    &self.obj(generator).internal_kind,
                    InternalKind::Generator(g) if matches!(g.state, GeneratorState::SuspendedYield)
                );
                if yielded {
                    Ok(self.generator_result_object(out, false))
                } else {
                    if let InternalKind::Generator(g) = &mut self.obj_mut(generator).internal_kind {
                        g.state = GeneratorState::Completed;
                        g.continuation = None;
                        g.delegate = None;
                        if let Some(return_value) = g.pending_return.take() {
                            out = return_value;
                        }
                    }
                    Ok(self.generator_result_object(out, true))
                }
            }
            Err(e) => {
                if let RuntimeError::Thrown(v) = &e {
                    if is_return_finally_sentinel(v) {
                        if let InternalKind::Generator(g) =
                            &mut self.obj_mut(generator).internal_kind
                        {
                            let return_value = g.pending_return.take().unwrap_or(Value::Undefined);
                            g.state = GeneratorState::Completed;
                            g.continuation = None;
                            g.delegate = None;
                            return Ok(self.generator_result_object(return_value, true));
                        }
                    }
                }
                if let InternalKind::Generator(g) = &mut self.obj_mut(generator).internal_kind {
                    g.state = GeneratorState::Completed;
                    g.continuation = None;
                    g.pending_return = None;
                    g.delegate = None;
                }
                Err(e)
            }
        }
    }

    pub(super) fn resume_generator_after_delegate_abrupt(
        &mut self,
        generator: ObjectRef,
        snapshot: &FrameSnapshot,
        thrown: Value,
    ) -> Result<Value, RuntimeError> {
        if let InternalKind::Generator(g) = &mut self.obj_mut(generator).internal_kind {
            g.delegate = None;
            g.pending_return = None;
        }
        let mut frame = Frame::from(snapshot);
        if let Err(e) = inject_throw_into_frame(&mut frame, thrown) {
            if let InternalKind::Generator(g) = &mut self.obj_mut(generator).internal_kind {
                g.state = GeneratorState::Completed;
                g.continuation = None;
                g.pending_return = None;
                g.delegate = None;
            }
            return Err(e);
        }
        let result = self.with_active_generator_for_yield(generator, |rt| rt.run_frame(&mut frame));
        match result {
            Ok(value) => {
                let yielded = matches!(
                    &self.obj(generator).internal_kind,
                    InternalKind::Generator(g) if matches!(g.state, GeneratorState::SuspendedYield)
                );
                if yielded {
                    Ok(self.generator_result_object(value, false))
                } else {
                    if let InternalKind::Generator(g) = &mut self.obj_mut(generator).internal_kind {
                        g.state = GeneratorState::Completed;
                        g.continuation = None;
                        g.delegate = None;
                        g.pending_return = None;
                    }
                    Ok(self.generator_result_object(value, true))
                }
            }
            Err(e) => {
                if let InternalKind::Generator(g) = &mut self.obj_mut(generator).internal_kind {
                    g.state = GeneratorState::Completed;
                    g.continuation = None;
                    g.pending_return = None;
                    g.delegate = None;
                }
                Err(e)
            }
        }
    }

    pub(super) fn resume_generator_after_delegate_return(
        &mut self,
        generator: ObjectRef,
        snapshot: &FrameSnapshot,
        value: Value,
    ) -> Result<Value, RuntimeError> {
        if let InternalKind::Generator(g) = &mut self.obj_mut(generator).internal_kind {
            g.pending_return = Some(value.clone());
            g.delegate = None;
        }
        let mut frame = Frame::from(snapshot);
        if !inject_delegate_return_into_frame(&mut frame) {
            if let InternalKind::Generator(g) = &mut self.obj_mut(generator).internal_kind {
                g.state = GeneratorState::Completed;
                g.continuation = None;
                g.pending_return = None;
                g.delegate = None;
            }
            return Ok(self.generator_result_object(value, true));
        }

        let result = self.with_active_generator_for_yield(generator, |rt| rt.run_frame(&mut frame));
        match result {
            Ok(out) => {
                let yielded = matches!(
                    &self.obj(generator).internal_kind,
                    InternalKind::Generator(g) if matches!(g.state, GeneratorState::SuspendedYield)
                );
                if yielded {
                    Ok(self.generator_result_object(out, false))
                } else {
                    if let InternalKind::Generator(g) = &mut self.obj_mut(generator).internal_kind {
                        let return_value = g.pending_return.take().unwrap_or(out);
                        g.state = GeneratorState::Completed;
                        g.continuation = None;
                        g.delegate = None;
                        g.yielded_delegate_result = false;
                        return Ok(self.generator_result_object(return_value, true));
                    }
                    Ok(self.generator_result_object(out, true))
                }
            }
            Err(e) => {
                if let RuntimeError::Thrown(v) = &e {
                    if is_return_finally_sentinel(v) {
                        if let InternalKind::Generator(g) =
                            &mut self.obj_mut(generator).internal_kind
                        {
                            let return_value = g.pending_return.take().unwrap_or(Value::Undefined);
                            g.state = GeneratorState::Completed;
                            g.continuation = None;
                            g.delegate = None;
                            g.yielded_delegate_result = false;
                            return Ok(self.generator_result_object(return_value, true));
                        }
                    }
                }
                if let InternalKind::Generator(g) = &mut self.obj_mut(generator).internal_kind {
                    g.state = GeneratorState::Completed;
                    g.continuation = None;
                    g.pending_return = None;
                    g.delegate = None;
                    g.yielded_delegate_result = false;
                }
                Err(e)
            }
        }
    }

    pub(super) fn install_async_generator_lifecycle_methods(&mut self, generator: ObjectRef) {
        let next_fn = crate::intrinsics::make_native("next", |rt, args| {
            let this_id = match rt.current_this() {
                Value::Object(o) => o,
                _ => return Ok(Value::Undefined),
            };
            let sent = args.first().cloned().unwrap_or(Value::Undefined);
            Ok(rt.async_generator_step_or_enqueue(this_id, AsyncGenRequestKind::Next, sent))
        });
        let next_id = self.alloc_object(next_fn);
        self.set_engine_sentinel(generator, "next", Value::Object(next_id));

        let return_fn = crate::intrinsics::make_native("return", |rt, args| {
            let this_id = match rt.current_this() {
                Value::Object(o) => o,
                _ => return Ok(Value::Undefined),
            };
            let value = args.first().cloned().unwrap_or(Value::Undefined);
            Ok(rt.async_generator_step_or_enqueue(this_id, AsyncGenRequestKind::Return, value))
        });
        let return_id = self.alloc_object(return_fn);
        self.set_engine_sentinel(generator, "return", Value::Object(return_id));

        let throw_fn = crate::intrinsics::make_native("throw", |rt, args| {
            let this_id = match rt.current_this() {
                Value::Object(o) => o,
                _ => return Ok(Value::Undefined),
            };
            let thrown = args.first().cloned().unwrap_or(Value::Undefined);
            Ok(rt.async_generator_step_or_enqueue(this_id, AsyncGenRequestKind::Throw, thrown))
        });
        let throw_id = self.alloc_object(throw_fn);
        self.set_engine_sentinel(generator, "throw", Value::Object(throw_id));

        let self_iter = generator;
        let aiter_fn = crate::intrinsics::make_native("@@asyncIterator", move |_rt, _args| {
            Ok(Value::Object(self_iter))
        });
        let aiter_id = self.alloc_object(aiter_fn);
        self.set_engine_sentinel(generator, "@@asyncIterator", Value::Object(aiter_id));
    }

    pub fn generator_next_scaffold(
        &mut self,
        generator: ObjectRef,
        sent: Value,
    ) -> Result<Value, RuntimeError> {
        let (snapshot, inject_sent_value) = {
            let obj = self.obj_mut(generator);
            match &mut obj.internal_kind {
                crate::value::InternalKind::Generator(g) => {
                    if matches!(g.state, crate::value::GeneratorState::Executing) {
                        return Err(RuntimeError::TypeError(
                            "Generator.prototype.next: generator is already executing".into(),
                        ));
                    }
                    if matches!(g.state, crate::value::GeneratorState::Completed) {
                        return Ok(self.generator_result_object(Value::Undefined, true));
                    }
                    let inject_sent_value =
                        matches!(g.state, crate::value::GeneratorState::SuspendedYield);
                    g.state = crate::value::GeneratorState::Executing;
                    g.yielded_value = None;
                    g.yielded_delegate_result = false;
                    (g.continuation.take(), inject_sent_value)
                }
                _ => {
                    return Err(RuntimeError::TypeError(
                        "Generator.prototype.next: receiver is not a Generator object".into(),
                    ))
                }
            }
        };
        let Some(mut snapshot) = snapshot else {
            if let crate::value::InternalKind::Generator(g) =
                &mut self.obj_mut(generator).internal_kind
            {
                g.state = crate::value::GeneratorState::Completed;
            }
            return Ok(self.generator_result_object(Value::Undefined, true));
        };
        if inject_sent_value {
            if let Some(slot) = snapshot.operand_stack.last_mut() {
                *slot = sent;
            } else {
                snapshot.operand_stack.push(sent);
            }
        }

        let snapshot_root = self.push_frame_snapshot_roots(*snapshot);
        let creation_global = snapshot_root._snapshot.creation_global;
        let mut frame = Frame::from(snapshot_root._snapshot.as_ref());
        let prior_global = self.global_object;
        if let Some(global) = creation_global {
            self.global_object = Some(global);
        }
        let result = self
            .run_snapshot_frame_with_module_url(snapshot_root._snapshot.as_ref(), |rt| {
                rt.with_active_generator_for_yield(generator, |rt| rt.run_frame(&mut frame))
            });
        self.global_object = prior_global;
        match result {
            Ok(mut value) => {
                let (yielded, delegated_result) = match &self.obj(generator).internal_kind {
                    crate::value::InternalKind::Generator(g)
                        if matches!(g.state, crate::value::GeneratorState::SuspendedYield) =>
                    {
                        (true, g.yielded_delegate_result)
                    }
                    _ => (false, false),
                };
                if yielded {
                    if delegated_result {
                        Ok(value)
                    } else {
                        Ok(self.generator_result_object(value, false))
                    }
                } else {
                    if let crate::value::InternalKind::Generator(g) =
                        &mut self.obj_mut(generator).internal_kind
                    {
                        g.state = crate::value::GeneratorState::Completed;
                        g.continuation = None;
                        g.delegate = None;
                        g.yielded_delegate_result = false;
                        if let Some(return_value) = g.pending_return.take() {
                            value = return_value;
                        }
                    }
                    Ok(self.generator_result_object(value, true))
                }
            }
            Err(e) => {
                if let RuntimeError::Thrown(v) = &e {
                    if is_return_finally_sentinel(v) {
                        if let crate::value::InternalKind::Generator(g) =
                            &mut self.obj_mut(generator).internal_kind
                        {
                            let return_value = g.pending_return.take().unwrap_or(Value::Undefined);
                            g.state = crate::value::GeneratorState::Completed;
                            g.continuation = None;
                            g.delegate = None;
                            return Ok(self.generator_result_object(return_value, true));
                        }
                    }
                }
                if let crate::value::InternalKind::Generator(g) =
                    &mut self.obj_mut(generator).internal_kind
                {
                    g.state = crate::value::GeneratorState::Completed;
                    g.continuation = None;
                    g.delegate = None;
                    g.yielded_delegate_result = false;
                }
                Err(e)
            }
        }
    }

    pub fn generator_throw_scaffold(
        &mut self,
        generator: ObjectRef,
        thrown: Value,
    ) -> Result<Value, RuntimeError> {
        let (snapshot, delegate) = {
            let obj = self.obj_mut(generator);
            match &mut obj.internal_kind {
                crate::value::InternalKind::Generator(g) => {
                    if matches!(g.state, crate::value::GeneratorState::Executing) {
                        return Err(RuntimeError::TypeError(
                            "Generator.prototype.throw: generator is already executing".into(),
                        ));
                    }
                    if !matches!(g.state, crate::value::GeneratorState::SuspendedYield) {
                        g.state = crate::value::GeneratorState::Completed;
                        g.continuation = None;
                        g.yielded_value = None;
                        g.pending_return = None;
                        g.delegate = None;
                        return Err(RuntimeError::Thrown(thrown));
                    }
                    g.state = crate::value::GeneratorState::Executing;
                    g.yielded_value = None;
                    g.yielded_delegate_result = false;
                    (g.continuation.take(), g.delegate.clone())
                }
                _ => {
                    return Err(RuntimeError::TypeError(
                        "Generator.prototype.throw: receiver is not a Generator object".into(),
                    ))
                }
            }
        };
        let Some(snapshot) = snapshot else {
            if let crate::value::InternalKind::Generator(g) =
                &mut self.obj_mut(generator).internal_kind
            {
                g.state = crate::value::GeneratorState::Completed;
                g.pending_return = None;
                g.delegate = None;
            }
            return Err(RuntimeError::Thrown(thrown));
        };

        if let Some(delegate) = delegate {

            let throw_method = match self.read_property(delegate.iterator, "throw") {
                Ok(value) => value,
                Err(e) => {
                    return self.resume_generator_after_delegate_error(
                        generator,
                        snapshot.as_ref(),
                        e,
                    )
                }
            };
            if matches!(throw_method, Value::Undefined | Value::Null) {

                if let Err(e) = self.iterator_close_object(delegate.iterator) {
                    return self.resume_generator_after_delegate_error(
                        generator,
                        snapshot.as_ref(),
                        e,
                    );
                }
                let err =
                    self.make_type_error_throw("yield* delegate iterator has no throw method");
                return match err {
                    RuntimeError::Thrown(v) => {
                        self.resume_generator_after_delegate_abrupt(generator, snapshot.as_ref(), v)
                    }
                    e => Err(e),
                };
            }
            if !self.is_callable(&throw_method) {
                return self.resume_generator_after_delegate_error(
                    generator,
                    snapshot.as_ref(),
                    RuntimeError::TypeError("yield* iterator throw is not callable".into()),
                );
            }
            let result = match self.call_function(
                throw_method,
                Value::Object(delegate.iterator),
                vec![thrown],
            ) {
                Ok(value) => value,
                Err(e) => {
                    return self.resume_generator_after_delegate_error(
                        generator,
                        snapshot.as_ref(),
                        e,
                    )
                }
            };
            let (done, value) = match self.yield_delegate_result_done_value(
                delegate.iterator,
                result,
                delegate.is_async,
                delegate.async_from_sync,
            ) {
                Ok(pair) => pair,
                Err(RuntimeError::Thrown(thrown)) => {
                    return self.resume_generator_after_delegate_abrupt(
                        generator,
                        snapshot.as_ref(),
                        thrown,
                    )
                }
                Err(e) => return Err(e),
            };
            if done {
                if let crate::value::InternalKind::Generator(g) =
                    &mut self.obj_mut(generator).internal_kind
                {
                    g.delegate = None;
                }
                return self.resume_generator_after_delegate_completion(
                    generator,
                    snapshot.as_ref(),
                    value,
                );
            }
            if let crate::value::InternalKind::Generator(g) =
                &mut self.obj_mut(generator).internal_kind
            {
                let is_sync_delegate = !delegate.is_async;
                g.state = crate::value::GeneratorState::SuspendedYield;
                g.yielded_value = Some(value.clone());
                g.yielded_delegate_result = is_sync_delegate;
                g.continuation = Some(snapshot);
                g.delegate = Some(delegate);
                return if is_sync_delegate {
                    Ok(value)
                } else {
                    Ok(self.generator_result_object(value, false))
                };
            }
            return Ok(self.generator_result_object(value, false));
        }

        let mut frame = Frame::from(snapshot.as_ref());
        if let Err(e) = inject_throw_into_frame(&mut frame, thrown) {
            if let crate::value::InternalKind::Generator(g) =
                &mut self.obj_mut(generator).internal_kind
            {
                g.state = crate::value::GeneratorState::Completed;
                g.continuation = None;
                g.pending_return = None;
                g.delegate = None;
            }
            return Err(e);
        }
        let result = self.with_active_generator_for_yield(generator, |rt| rt.run_frame(&mut frame));
        match result {
            Ok(value) => {
                let yielded = match &self.obj(generator).internal_kind {
                    crate::value::InternalKind::Generator(g)
                        if matches!(g.state, crate::value::GeneratorState::SuspendedYield) =>
                    {
                        true
                    }
                    _ => false,
                };
                if yielded {
                    Ok(self.generator_result_object(value, false))
                } else {
                    if let crate::value::InternalKind::Generator(g) =
                        &mut self.obj_mut(generator).internal_kind
                    {
                        g.state = crate::value::GeneratorState::Completed;
                        g.continuation = None;
                        g.pending_return = None;
                        g.delegate = None;
                    }
                    Ok(self.generator_result_object(value, true))
                }
            }
            Err(e) => {
                if let RuntimeError::Thrown(v) = &e {
                    if is_return_finally_sentinel(v) {
                        if let crate::value::InternalKind::Generator(g) =
                            &mut self.obj_mut(generator).internal_kind
                        {
                            let return_value = g.pending_return.take().unwrap_or(Value::Undefined);
                            g.state = crate::value::GeneratorState::Completed;
                            g.continuation = None;
                            g.delegate = None;
                            return Ok(self.generator_result_object(return_value, true));
                        }
                    }
                }
                if let crate::value::InternalKind::Generator(g) =
                    &mut self.obj_mut(generator).internal_kind
                {
                    g.state = crate::value::GeneratorState::Completed;
                    g.continuation = None;
                    g.pending_return = None;
                    g.delegate = None;
                }
                Err(e)
            }
        }
    }

    pub fn generator_return_scaffold(
        &mut self,
        generator: ObjectRef,
        value: Value,
    ) -> Result<Value, RuntimeError> {
        let (snapshot, delegate, direct_complete) = {
            let obj = self.obj_mut(generator);
            match &mut obj.internal_kind {
                crate::value::InternalKind::Generator(g) => {
                    if matches!(g.state, crate::value::GeneratorState::Executing) {
                        return Err(RuntimeError::TypeError(
                            "Generator.prototype.return: generator is already executing".into(),
                        ));
                    }
                    if !matches!(g.state, crate::value::GeneratorState::SuspendedYield) {
                        (None, None, true)
                    } else {
                        g.state = crate::value::GeneratorState::Executing;
                        g.yielded_value = None;
                        g.yielded_delegate_result = false;
                        g.pending_return = Some(value.clone());
                        (g.continuation.take(), g.delegate.clone(), false)
                    }
                }
                _ => {
                    return Err(RuntimeError::TypeError(format!(
                        "{}: receiver is not a Generator object",
                        "Generator.prototype.return"
                    )))
                }
            }
        };
        if direct_complete {
            let value = self.async_generator_await_return_value(generator, value)?;
            if let crate::value::InternalKind::Generator(g) =
                &mut self.obj_mut(generator).internal_kind
            {
                g.state = crate::value::GeneratorState::Completed;
                g.continuation = None;
                g.yielded_value = None;
                g.pending_return = None;
                g.delegate = None;
            }
            return Ok(self.generator_result_object(value, true));
        }
        let Some(snapshot) = snapshot else {
            let value = self.async_generator_await_return_value(generator, value)?;
            if let crate::value::InternalKind::Generator(g) =
                &mut self.obj_mut(generator).internal_kind
            {
                g.state = crate::value::GeneratorState::Completed;
                g.pending_return = None;
                g.delegate = None;
            }
            return Ok(self.generator_result_object(value, true));
        };

        if let Some(delegate) = delegate {
            let value = self.async_generator_await_return_value(generator, value)?;

            let return_method = match self.read_property(delegate.iterator, "return") {
                Ok(value) => value,
                Err(e) => {
                    return self.resume_generator_after_delegate_error(
                        generator,
                        snapshot.as_ref(),
                        e,
                    )
                }
            };
            if matches!(return_method, Value::Undefined | Value::Null) {
                let value = self.async_generator_await_return_value(generator, value)?;
                return self.resume_generator_after_delegate_return(
                    generator,
                    snapshot.as_ref(),
                    value,
                );
            }
            if !self.is_callable(&return_method) {
                return self.resume_generator_after_delegate_error(
                    generator,
                    snapshot.as_ref(),
                    RuntimeError::TypeError("yield* iterator return is not callable".into()),
                );
            }
            let result = match self.call_function(
                return_method,
                Value::Object(delegate.iterator),
                vec![value.clone()],
            ) {
                Ok(value) => value,
                Err(e) => {
                    return self.resume_generator_after_delegate_error(
                        generator,
                        snapshot.as_ref(),
                        e,
                    )
                }
            };
            let (done, out) = match self.yield_delegate_result_done_value(
                delegate.iterator,
                result,
                delegate.is_async,
                delegate.async_from_sync,
            ) {
                Ok(pair) => pair,
                Err(RuntimeError::Thrown(thrown)) => {
                    return self.resume_generator_after_delegate_abrupt(
                        generator,
                        snapshot.as_ref(),
                        thrown,
                    )
                }
                Err(e) => return Err(e),
            };
            if done {
                return self.resume_generator_after_delegate_return(
                    generator,
                    snapshot.as_ref(),
                    out,
                );
            }
            if let crate::value::InternalKind::Generator(g) =
                &mut self.obj_mut(generator).internal_kind
            {
                let is_sync_delegate = !delegate.is_async;
                g.state = crate::value::GeneratorState::SuspendedYield;
                g.yielded_value = Some(out.clone());
                g.yielded_delegate_result = is_sync_delegate;
                g.continuation = Some(snapshot);
                g.delegate = Some(delegate);
                return if is_sync_delegate {
                    Ok(out)
                } else {
                    Ok(self.generator_result_object(out, false))
                };
            }
            return Ok(self.generator_result_object(out, false));
        }

        let value = match self.async_generator_await_return_value(generator, value) {
            Ok(value) => value,
            Err(e) => {
                let mut frame = Frame::from(snapshot.as_ref());
                let thrown = match e {
                    RuntimeError::Thrown(v) => v,
                    other => crate::module::runtime_error_to_rejection_value(self, &other),
                };
                if let Err(e) = inject_throw_into_frame(&mut frame, thrown) {
                    if let crate::value::InternalKind::Generator(g) =
                        &mut self.obj_mut(generator).internal_kind
                    {
                        g.state = crate::value::GeneratorState::Completed;
                        g.continuation = None;
                        g.pending_return = None;
                        g.delegate = None;
                    }
                    return Err(e);
                }
                let result =
                    self.with_active_generator_for_yield(generator, |rt| rt.run_frame(&mut frame));
                return match result {
                    Ok(out) => {
                        if let crate::value::InternalKind::Generator(g) =
                            &mut self.obj_mut(generator).internal_kind
                        {
                            g.state = crate::value::GeneratorState::Completed;
                            g.continuation = None;
                            g.delegate = None;
                            g.pending_return = None;
                        }
                        Ok(self.generator_result_object(out, true))
                    }
                    Err(e) => {
                        if let crate::value::InternalKind::Generator(g) =
                            &mut self.obj_mut(generator).internal_kind
                        {
                            g.state = crate::value::GeneratorState::Completed;
                            g.continuation = None;
                            g.pending_return = None;
                            g.delegate = None;
                        }
                        Err(e)
                    }
                };
            }
        };
        if let crate::value::InternalKind::Generator(g) = &mut self.obj_mut(generator).internal_kind
        {
            g.pending_return = Some(value.clone());
        }
        let mut frame = Frame::from(snapshot.as_ref());
        if !inject_return_into_frame(&mut frame) {
            if let crate::value::InternalKind::Generator(g) =
                &mut self.obj_mut(generator).internal_kind
            {
                g.state = crate::value::GeneratorState::Completed;
                g.continuation = None;
                g.pending_return = None;
                g.delegate = None;
            }
            return Ok(self.generator_result_object(value, true));
        }

        let result = self.with_active_generator_for_yield(generator, |rt| rt.run_frame(&mut frame));
        match result {
            Ok(out) => {
                let yielded = match &self.obj(generator).internal_kind {
                    crate::value::InternalKind::Generator(g)
                        if matches!(g.state, crate::value::GeneratorState::SuspendedYield) =>
                    {
                        true
                    }
                    _ => false,
                };
                if yielded {
                    Ok(self.generator_result_object(out, false))
                } else {
                    if let crate::value::InternalKind::Generator(g) =
                        &mut self.obj_mut(generator).internal_kind
                    {
                        g.state = crate::value::GeneratorState::Completed;
                        g.continuation = None;
                        g.delegate = None;
                        g.pending_return = None;
                    }
                    Ok(self.generator_result_object(out, true))
                }
            }
            Err(RuntimeError::AsyncAwaitSuspended(snapshot, awaited)) => {
                Err(RuntimeError::AsyncAwaitSuspended(snapshot, awaited))
            }
            Err(e) => {
                if let RuntimeError::Thrown(v) = &e {
                    if is_return_finally_sentinel(v) {
                        if let crate::value::InternalKind::Generator(g) =
                            &mut self.obj_mut(generator).internal_kind
                        {
                            let return_value = g.pending_return.take().unwrap_or(Value::Undefined);
                            g.state = crate::value::GeneratorState::Completed;
                            g.continuation = None;
                            g.delegate = None;
                            return Ok(self.generator_result_object(return_value, true));
                        }
                    }
                }
                if let crate::value::InternalKind::Generator(g) =
                    &mut self.obj_mut(generator).internal_kind
                {
                    g.state = crate::value::GeneratorState::Completed;
                    g.continuation = None;
                    g.pending_return = None;
                    g.delegate = None;
                }
                Err(e)
            }
        }
    }

    pub(super) fn install_generator_lifecycle_methods(&mut self, generator: ObjectRef) {
        let next_fn = crate::intrinsics::make_native("next", |rt, args| {
            let this_id = match rt.current_this() {
                Value::Object(o) => o,
                _ => return Ok(Value::Undefined),
            };
            let sent = args.first().cloned().unwrap_or(Value::Undefined);
            rt.generator_next_scaffold(this_id, sent)
        });
        let next_id = self.alloc_object(next_fn);
        self.set_engine_sentinel(generator, "next", Value::Object(next_id));

        let return_fn = crate::intrinsics::make_native("return", |rt, args| {
            let this_id = match rt.current_this() {
                Value::Object(o) => o,
                _ => return Ok(Value::Undefined),
            };
            let value = args.first().cloned().unwrap_or(Value::Undefined);
            rt.generator_return_scaffold(this_id, value)
        });
        let return_id = self.alloc_object(return_fn);
        self.set_engine_sentinel(generator, "return", Value::Object(return_id));

        let throw_fn = crate::intrinsics::make_native("throw", |rt, args| {
            let this_id = match rt.current_this() {
                Value::Object(o) => o,
                _ => return Ok(Value::Undefined),
            };
            let thrown = args.first().cloned().unwrap_or(Value::Undefined);
            rt.generator_throw_scaffold(this_id, thrown)
        });
        let throw_id = self.alloc_object(throw_fn);
        self.set_engine_sentinel(generator, "throw", Value::Object(throw_id));

        let self_iter = generator;
        let iter_fn = crate::intrinsics::make_native("@@iterator", move |_rt, _args| {
            Ok(Value::Object(self_iter))
        });
        let iter_id = self.alloc_object(iter_fn);
        self.set_engine_sentinel(generator, "@@iterator", Value::Object(iter_id));
    }

    pub(super) fn generator_result_object(&mut self, value: Value, done: bool) -> Value {
        let mut o = Object::new_ordinary();
        o.set_own("value".into(), value);
        o.set_own("done".into(), Value::Boolean(done));
        Value::Object(self.alloc_object(o))
    }
}
