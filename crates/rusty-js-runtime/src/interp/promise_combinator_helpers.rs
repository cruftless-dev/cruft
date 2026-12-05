use super::{Runtime, RuntimeError};
use crate::abstract_ops::to_boolean;
use crate::value::{JsString, Object, ObjectRef, PropertyDescriptor, PropertyKey, Value};
use std::rc::Rc;

impl Runtime {
    pub(super) fn promise_combinator_constructor_or_default(&mut self) -> Value {
        let c = self.current_this();
        let default_promise = self.global_get("Promise");
        if matches!(c, Value::Object(_)) && self.is_callable(&c) {
            c
        } else {
            default_promise
        }
    }

    pub fn promise_with_resolvers_assemble_via(
        &mut self,
        promise: &Value,
        resolve: &Value,
        reject: &Value,
    ) -> Result<Value, RuntimeError> {
        let mut out = Object::new_ordinary();
        out.set_own("promise".into(), promise.clone());
        out.set_own("resolve".into(), resolve.clone());
        out.set_own("reject".into(), reject.clone());
        Ok(Value::Object(self.alloc_object(out)))
    }

    pub fn promise_all_maybe_complete_via(
        &mut self,
        values_arr: &Value,
        remaining_cell: &Value,
        cap_resolve: &Value,
    ) -> Result<Value, RuntimeError> {
        let remaining_id = match remaining_cell {
            Value::Object(id) => *id,
            _ => {
                return Err(RuntimeError::TypeError(
                    "promise_all_maybe_complete: remaining_cell must be a cell".into(),
                ))
            }
        };
        let cur = match self.object_get(remaining_id, "0") {
            Value::Number(n) => n,
            _ => {
                return Err(RuntimeError::TypeError(
                    "promise_all_maybe_complete: cell[0] must be Number".into(),
                ))
            }
        };
        let new_n = cur - 1.0;
        self.object_set(remaining_id, "0".into(), Value::Number(new_n));
        if new_n == 0.0 {
            self.call_function(
                cap_resolve.clone(),
                Value::Undefined,
                vec![values_arr.clone()],
            )?;
        }
        Ok(Value::Undefined)
    }

    pub fn cell_array_set_via(
        &mut self,
        cell_array: &Value,
        index: &Value,
        value: &Value,
    ) -> Result<Value, RuntimeError> {
        let id = match cell_array {
            Value::Object(id) => *id,
            _ => {
                return Err(RuntimeError::TypeError(
                    "cell_array_set: cell must be Object".into(),
                ))
            }
        };
        let i = match index {
            Value::Number(n) => *n as usize,
            _ => 0,
        };
        self.object_set(id, i.to_string(), value.clone());
        Ok(Value::Undefined)
    }

    pub fn cell_check_and_set_via(&mut self, cell: &Value) -> Result<Value, RuntimeError> {
        let id = match cell {
            Value::Object(id) => *id,
            _ => {
                return Err(RuntimeError::TypeError(
                    "cell_check_and_set: cell must be Object".into(),
                ))
            }
        };
        let prev = match self.object_get(id, "0") {
            Value::Boolean(b) => b,
            _ => false,
        };
        if prev {
            return Ok(Value::Boolean(false));
        }
        self.object_set(id, "0".into(), Value::Boolean(true));
        Ok(Value::Boolean(true))
    }

    pub fn cell_array_new_via(&mut self, init: &Value) -> Result<Value, RuntimeError> {
        let arr = self.alloc_object(Object::new_array());
        self.create_data_property(&Value::Object(arr), "0", init.clone())?;
        self.object_set(arr, "length".into(), Value::Number(1.0));
        Ok(Value::Object(arr))
    }

    pub(super) fn promise_combinator_append_placeholder_and_increment_remaining(
        &mut self,
        result_array: ObjectRef,
        index: usize,
        remaining_cell: &Value,
    ) -> Result<(), RuntimeError> {
        self.create_data_property(
            &Value::Object(result_array),
            &index.to_string(),
            Value::Undefined,
        )?;
        self.object_set(
            result_array,
            "length".into(),
            Value::Number((index + 1) as f64),
        );
        let remaining_id = match remaining_cell {
            Value::Object(id) => *id,
            _ => unreachable!(),
        };
        let cur = match self.object_get(remaining_id, "0") {
            Value::Number(n) => n,
            _ => 0.0,
        };
        self.object_set(remaining_id, "0".into(), Value::Number(cur + 1.0));
        Ok(())
    }

    pub(super) fn promise_combinator_increment_remaining(&mut self, remaining_cell: &Value) {
        let remaining_id = match remaining_cell {
            Value::Object(id) => *id,
            _ => unreachable!(),
        };
        let cur = match self.object_get(remaining_id, "0") {
            Value::Number(n) => n,
            _ => 0.0,
        };
        self.object_set(remaining_id, "0".into(), Value::Number(cur + 1.0));
    }

    pub fn make_settled_fulfilled_entry_via(&mut self, v: &Value) -> Result<Value, RuntimeError> {
        let mut entry = Object::new_ordinary();
        entry.set_own(
            "status".into(),
            Value::String(Rc::new(JsString::from("fulfilled"))),
        );
        entry.set_own("value".into(), v.clone());
        Ok(Value::Object(self.alloc_object(entry)))
    }

    pub fn make_settled_rejected_entry_via(&mut self, r: &Value) -> Result<Value, RuntimeError> {
        let mut entry = Object::new_ordinary();
        entry.set_own(
            "status".into(),
            Value::String(Rc::new(JsString::from("rejected"))),
        );
        entry.set_own("reason".into(), r.clone());
        Ok(Value::Object(self.alloc_object(entry)))
    }

    pub fn make_aggregate_error_via(&mut self, errors_arr: &Value) -> Result<Value, RuntimeError> {
        let ctor = self.global_get("AggregateError");
        let proto = match &ctor {
            Value::Object(cid) => match self.object_get(*cid, "prototype") {
                Value::Object(pid) => Some(pid),
                _ => None,
            },
            _ => None,
        };
        let mut agg = Object::new_ordinary();
        agg.internal_kind = crate::value::InternalKind::Error;
        if let Some(pid) = proto {
            agg.proto = Some(pid);
        }
        agg.dict_mut().insert(
            PropertyKey::String("message".into()),
            PropertyDescriptor {
                value: Value::String(Rc::new(JsString::from("All promises were rejected"))),
                writable: true,
                enumerable: false,
                configurable: true,
                getter: None,
                setter: None,
            },
        );
        agg.dict_mut().insert(
            PropertyKey::String("errors".into()),
            PropertyDescriptor {
                value: errors_arr.clone(),
                writable: true,
                enumerable: false,
                configurable: true,
                getter: None,
                setter: None,
            },
        );
        Ok(Value::Object(self.alloc_object(agg)))
    }

    pub fn promise_any_maybe_reject_via(
        &mut self,
        errors_arr: &Value,
        remaining_cell: &Value,
        cap_reject: &Value,
    ) -> Result<Value, RuntimeError> {
        let id = match remaining_cell {
            Value::Object(id) => *id,
            _ => {
                return Err(RuntimeError::TypeError(
                    "promise_any_maybe_reject: remaining_cell must be a cell".into(),
                ))
            }
        };
        let cur = match self.object_get(id, "0") {
            Value::Number(n) => n,
            _ => {
                return Err(RuntimeError::TypeError(
                    "promise_any_maybe_reject: cell[0] must be Number".into(),
                ))
            }
        };
        let new_n = cur - 1.0;
        self.object_set(id, "0".into(), Value::Number(new_n));
        if new_n == 0.0 {
            let agg = self.make_aggregate_error_via(errors_arr)?;
            self.call_function(cap_reject.clone(), Value::Undefined, vec![agg])?;
        }
        Ok(Value::Undefined)
    }

    pub(super) fn promise_iter_get_iterator(
        &mut self,
        iter_v: Value,
    ) -> Result<ObjectRef, RuntimeError> {

        let (receiver, method) = self
            .get_well_known_method_with_receiver(&iter_v, "@@iterator")?
            .ok_or_else(|| RuntimeError::TypeError("iterable has no iterator method".into()))?;
        let iter = self.call_function(method, receiver, Vec::new())?;
        match iter {
            Value::Object(id) => Ok(id),
            _ => Err(RuntimeError::TypeError("iterator is not an object".into())),
        }
    }

    pub(crate) fn promise_reject_with_error(
        &mut self,
        cap_reject: &Value,
        err: RuntimeError,
    ) -> Result<(), RuntimeError> {
        let rejection = match err {
            RuntimeError::Thrown(v) => v,
            RuntimeError::TypeError(msg) => {
                match crate::intrinsics::make_error_instance(self, "TypeError", &msg) {
                    Some(id) => Value::Object(id),
                    None => Value::String(Rc::new(JsString::from(format!("TypeError({:?})", msg)))),
                }
            }
            RuntimeError::RangeError(msg) => {
                match crate::intrinsics::make_error_instance(self, "RangeError", &msg) {
                    Some(id) => Value::Object(id),
                    None => {
                        Value::String(Rc::new(JsString::from(format!("RangeError({:?})", msg))))
                    }
                }
            }
            RuntimeError::ReferenceError(msg) => {
                match crate::intrinsics::make_error_instance(self, "ReferenceError", &msg) {
                    Some(id) => Value::Object(id),
                    None => Value::String(Rc::new(JsString::from(format!(
                        "ReferenceError({:?})",
                        msg
                    )))),
                }
            }
            RuntimeError::SyntaxError(msg) => {
                match crate::intrinsics::make_error_instance(self, "SyntaxError", &msg) {
                    Some(id) => Value::Object(id),
                    None => {
                        Value::String(Rc::new(JsString::from(format!("SyntaxError({:?})", msg))))
                    }
                }
            }
            other => return Err(other),
        };
        let _roots = self.push_temporary_value_roots(&[cap_reject.clone(), rejection.clone()]);
        self.call_function(cap_reject.clone(), Value::Undefined, vec![rejection])?;
        Ok(())
    }

    pub(super) fn promise_reject_type_error_message(
        &mut self,
        cap_reject: &Value,
        msg: &str,
    ) -> Result<(), RuntimeError> {
        let rejection = match crate::intrinsics::make_error_instance(self, "TypeError", msg) {
            Some(id) => Value::Object(id),
            None => Value::String(Rc::new(JsString::from(format!("TypeError({:?})", msg)))),
        };
        self.call_function(cap_reject.clone(), Value::Undefined, vec![rejection])?;
        Ok(())
    }
    pub fn promise_all_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let ctor = self.promise_combinator_constructor_or_default();
        let (capability_promise, cap_resolve, cap_reject) = self.new_promise_capability(&ctor)?;
        let _capability_roots = self.push_temporary_value_roots(&[
            capability_promise.clone(),
            cap_resolve.clone(),
            cap_reject.clone(),
            ctor.clone(),
        ]);
        let promise_resolve = match self.spec_get(&ctor, "resolve") {
            Ok(v) => v,
            Err(RuntimeError::Thrown(v)) => {
                self.call_function(cap_reject.clone(), Value::Undefined, vec![v])?;
                return Ok(capability_promise);
            }
            Err(e) => return Err(e),
        };
        if !self.is_callable(&promise_resolve) {
            self.promise_reject_type_error_message(
                &cap_reject,
                "Promise.all: C.resolve is not callable",
            )?;
            return Ok(capability_promise);
        }

        let iter_v = args.first().cloned().unwrap_or(Value::Undefined);
        let _ =
            self.promise_all_interleave(iter_v, &ctor, &promise_resolve, &cap_resolve, &cap_reject);
        Ok(capability_promise)
    }

    fn promise_all_interleave(
        &mut self,
        iter_v: Value,
        ctor: &Value,
        promise_resolve: &Value,
        cap_resolve: &Value,
        cap_reject: &Value,
    ) -> Result<(), RuntimeError> {
        let iter_id = match self.promise_iter_get_iterator(iter_v) {
            Ok(id) => id,
            Err(e) => {
                self.promise_reject_with_error(cap_reject, e)?;
                return Ok(());
            }
        };
        let next_fn = self.object_get(iter_id, "next");
        let values_arr = self.alloc_object(crate::value::Object::new_array());
        self.object_set(values_arr, "length".into(), Value::Number(0.0));
        let values_v = Value::Object(values_arr);
        let remaining_v = self.cell_array_new_via(&Value::Number(1.0))?;
        let _interleave_roots = self.push_temporary_value_roots(&[
            Value::Object(iter_id),
            next_fn.clone(),
            values_v.clone(),
            remaining_v.clone(),
            ctor.clone(),
            promise_resolve.clone(),
            cap_resolve.clone(),
            cap_reject.clone(),
        ]);
        let mut index: usize = 0;
        loop {
            let _next_roots =
                self.push_temporary_value_roots(&[Value::Object(iter_id), next_fn.clone()]);
            let result =
                match self.call_function(next_fn.clone(), Value::Object(iter_id), Vec::new()) {
                    Ok(v) => v,
                    Err(e) => {

                        self.promise_reject_with_error(cap_reject, e)?;
                        return Ok(());
                    }
                };
            let rid = match result {
                Value::Object(id) => id,
                _ => {
                    let _ = crate::intrinsics::iter_close_rt(self, iter_id);
                    self.promise_reject_with_error(
                        cap_reject,
                        RuntimeError::TypeError("iterator next did not return an object".into()),
                    )?;
                    return Ok(());
                }
            };
            let _result_roots = self.push_temporary_value_roots(&[
                Value::Object(iter_id),
                next_fn.clone(),
                Value::Object(rid),
                values_v.clone(),
                remaining_v.clone(),
                cap_resolve.clone(),
                cap_reject.clone(),
            ]);

            let done = match self.get_via(
                &Value::Object(rid),
                &Value::String(Rc::new(crate::value::JsString::from("done"))),
            ) {
                Ok(v) => to_boolean(&v),
                Err(e) => {
                    self.promise_reject_with_error(cap_reject, e)?;
                    return Ok(());
                }
            };
            if done {

                if let Err(e) =
                    self.promise_all_maybe_complete_via(&values_v, &remaining_v, cap_resolve)
                {
                    self.promise_reject_with_error(cap_reject, e)?;
                }
                return Ok(());
            }

            let value = match self.get_via(
                &Value::Object(rid),
                &Value::String(Rc::new(crate::value::JsString::from("value"))),
            ) {
                Ok(v) => v,
                Err(e) => {
                    self.promise_reject_with_error(cap_reject, e)?;
                    return Ok(());
                }
            };
            let _value_roots = self.push_temporary_value_roots(&[
                Value::Object(iter_id),
                next_fn.clone(),
                Value::Object(rid),
                value.clone(),
                values_v.clone(),
                remaining_v.clone(),
                cap_resolve.clone(),
                cap_reject.clone(),
            ]);

            self.promise_combinator_append_placeholder_and_increment_remaining(
                values_arr,
                index,
                &remaining_v,
            )?;

            let already_v = match self.cell_array_new_via(&Value::Boolean(false)) {
                Ok(v) => v,
                Err(e) => {
                    let _ = crate::intrinsics::iter_close_rt(self, iter_id);
                    self.promise_reject_with_error(cap_reject, e)?;
                    return Ok(());
                }
            };
            let resolve_element = match crate::generated::promise_all_resolve_element_factory(
                self,
                Value::Undefined,
                &[
                    Value::Number(index as f64),
                    values_v.clone(),
                    already_v,
                    remaining_v.clone(),
                    cap_resolve.clone(),
                ],
            ) {
                Ok(v) => v,
                Err(e) => {
                    let _ = crate::intrinsics::iter_close_rt(self, iter_id);
                    self.promise_reject_with_error(cap_reject, e)?;
                    return Ok(());
                }
            };
            let _chain_roots = self.push_temporary_value_roots(&[
                Value::Object(iter_id),
                next_fn.clone(),
                value.clone(),
                values_v.clone(),
                remaining_v.clone(),
                resolve_element.clone(),
                ctor.clone(),
                promise_resolve.clone(),
                cap_resolve.clone(),
                cap_reject.clone(),
            ]);
            let next_promise =
                match self.call_function(promise_resolve.clone(), ctor.clone(), vec![value]) {
                    Ok(v) => v,
                    Err(e) => {
                        let _ = crate::intrinsics::iter_close_rt(self, iter_id);
                        self.promise_reject_with_error(cap_reject, e)?;
                        return Ok(());
                    }
                };
            let then_fn = match &next_promise {
                Value::Object(_) => match self.spec_get(&next_promise, "then") {
                    Ok(v) => v,
                    Err(e) => {
                        let _ = crate::intrinsics::iter_close_rt(self, iter_id);
                        self.promise_reject_with_error(cap_reject, e)?;
                        return Ok(());
                    }
                },
                _ => Value::Undefined,
            };
            let _then_roots = self.push_temporary_value_roots(&[
                Value::Object(iter_id),
                next_fn.clone(),
                next_promise.clone(),
                then_fn.clone(),
                resolve_element.clone(),
                values_v.clone(),
                remaining_v.clone(),
                cap_resolve.clone(),
                cap_reject.clone(),
            ]);
            if !self.is_callable(&then_fn) {
                let _ = crate::intrinsics::iter_close_rt(self, iter_id);
                self.promise_reject_with_error(
                    cap_reject,
                    RuntimeError::TypeError("Promise.all: next.then is not callable".into()),
                )?;
                return Ok(());
            }
            if let Err(e) = self.call_function(
                then_fn,
                next_promise,
                vec![resolve_element, cap_reject.clone()],
            ) {
                let _ = crate::intrinsics::iter_close_rt(self, iter_id);
                self.promise_reject_with_error(cap_reject, e)?;
                return Ok(());
            }
            index += 1;
        }
    }
    pub fn promise_all_settled_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let ctor = self.promise_combinator_constructor_or_default();
        let (capability_promise, cap_resolve, cap_reject) = self.new_promise_capability(&ctor)?;
        let _capability_roots = self.push_temporary_value_roots(&[
            capability_promise.clone(),
            cap_resolve.clone(),
            cap_reject.clone(),
            ctor.clone(),
        ]);
        let promise_resolve = match self.spec_get(&ctor, "resolve") {
            Ok(v) => v,
            Err(RuntimeError::Thrown(v)) => {
                self.call_function(cap_reject.clone(), Value::Undefined, vec![v])?;
                return Ok(capability_promise);
            }
            Err(e) => return Err(e),
        };
        if !self.is_callable(&promise_resolve) {
            self.promise_reject_type_error_message(
                &cap_reject,
                "Promise.allSettled: C.resolve is not callable",
            )?;
            return Ok(capability_promise);
        }

        let iter_v = args.first().cloned().unwrap_or(Value::Undefined);
        let _ = self.promise_all_settled_interleave(
            iter_v,
            &ctor,
            &promise_resolve,
            &cap_resolve,
            &cap_reject,
        );
        Ok(capability_promise)
    }

    fn promise_all_settled_interleave(
        &mut self,
        iter_v: Value,
        ctor: &Value,
        promise_resolve: &Value,
        cap_resolve: &Value,
        cap_reject: &Value,
    ) -> Result<(), RuntimeError> {
        let iter_id = match self.promise_iter_get_iterator(iter_v) {
            Ok(id) => id,
            Err(e) => {
                self.promise_reject_with_error(cap_reject, e)?;
                return Ok(());
            }
        };
        let next_fn = self.object_get(iter_id, "next");
        let values_arr = self.alloc_object(crate::value::Object::new_array());
        self.object_set(values_arr, "length".into(), Value::Number(0.0));
        let values_v = Value::Object(values_arr);
        let remaining_v = self.cell_array_new_via(&Value::Number(1.0))?;
        let _interleave_roots = self.push_temporary_value_roots(&[
            Value::Object(iter_id),
            next_fn.clone(),
            values_v.clone(),
            remaining_v.clone(),
            ctor.clone(),
            promise_resolve.clone(),
            cap_resolve.clone(),
            cap_reject.clone(),
        ]);
        let mut index: usize = 0;
        loop {
            let _next_roots =
                self.push_temporary_value_roots(&[Value::Object(iter_id), next_fn.clone()]);
            let result =
                match self.call_function(next_fn.clone(), Value::Object(iter_id), Vec::new()) {
                    Ok(v) => v,
                    Err(e) => {
                        self.promise_reject_with_error(cap_reject, e)?;
                        return Ok(());
                    }
                };
            let rid = match result {
                Value::Object(id) => id,
                _ => {
                    let _ = crate::intrinsics::iter_close_rt(self, iter_id);
                    self.promise_reject_with_error(
                        cap_reject,
                        RuntimeError::TypeError("iterator next did not return an object".into()),
                    )?;
                    return Ok(());
                }
            };
            let _result_roots = self.push_temporary_value_roots(&[
                Value::Object(iter_id),
                next_fn.clone(),
                Value::Object(rid),
                values_v.clone(),
                remaining_v.clone(),
                cap_resolve.clone(),
                cap_reject.clone(),
            ]);
            let done = match self.get_via(
                &Value::Object(rid),
                &Value::String(Rc::new(crate::value::JsString::from("done"))),
            ) {
                Ok(v) => to_boolean(&v),
                Err(e) => {
                    self.promise_reject_with_error(cap_reject, e)?;
                    return Ok(());
                }
            };
            if done {
                if let Err(e) =
                    self.promise_all_maybe_complete_via(&values_v, &remaining_v, cap_resolve)
                {
                    self.promise_reject_with_error(cap_reject, e)?;
                }
                return Ok(());
            }
            let value = match self.get_via(
                &Value::Object(rid),
                &Value::String(Rc::new(crate::value::JsString::from("value"))),
            ) {
                Ok(v) => v,
                Err(e) => {
                    self.promise_reject_with_error(cap_reject, e)?;
                    return Ok(());
                }
            };
            let _value_roots = self.push_temporary_value_roots(&[
                Value::Object(iter_id),
                next_fn.clone(),
                Value::Object(rid),
                value.clone(),
                values_v.clone(),
                remaining_v.clone(),
                cap_resolve.clone(),
                cap_reject.clone(),
            ]);

            self.promise_combinator_append_placeholder_and_increment_remaining(
                values_arr,
                index,
                &remaining_v,
            )?;
            let already_v = match self.cell_array_new_via(&Value::Boolean(false)) {
                Ok(v) => v,
                Err(e) => {
                    let _ = crate::intrinsics::iter_close_rt(self, iter_id);
                    self.promise_reject_with_error(cap_reject, e)?;
                    return Ok(());
                }
            };
            let factory_args = vec![
                Value::Number(index as f64),
                values_v.clone(),
                already_v,
                remaining_v.clone(),
                cap_resolve.clone(),
            ];
            let resolve_element =
                match crate::generated::promise_all_settled_resolve_element_factory(
                    self,
                    Value::Undefined,
                    &factory_args,
                ) {
                    Ok(v) => v,
                    Err(e) => {
                        let _ = crate::intrinsics::iter_close_rt(self, iter_id);
                        self.promise_reject_with_error(cap_reject, e)?;
                        return Ok(());
                    }
                };
            let reject_element = match crate::generated::promise_all_settled_reject_element_factory(
                self,
                Value::Undefined,
                &factory_args,
            ) {
                Ok(v) => v,
                Err(e) => {
                    let _ = crate::intrinsics::iter_close_rt(self, iter_id);
                    self.promise_reject_with_error(cap_reject, e)?;
                    return Ok(());
                }
            };
            let _chain_roots = self.push_temporary_value_roots(&[
                Value::Object(iter_id),
                next_fn.clone(),
                value.clone(),
                values_v.clone(),
                remaining_v.clone(),
                resolve_element.clone(),
                reject_element.clone(),
                ctor.clone(),
                promise_resolve.clone(),
                cap_resolve.clone(),
                cap_reject.clone(),
            ]);
            let next_promise =
                match self.call_function(promise_resolve.clone(), ctor.clone(), vec![value]) {
                    Ok(v) => v,
                    Err(e) => {
                        let _ = crate::intrinsics::iter_close_rt(self, iter_id);
                        self.promise_reject_with_error(cap_reject, e)?;
                        return Ok(());
                    }
                };
            let then_fn = match &next_promise {
                Value::Object(_) => match self.spec_get(&next_promise, "then") {
                    Ok(v) => v,
                    Err(e) => {
                        let _ = crate::intrinsics::iter_close_rt(self, iter_id);
                        self.promise_reject_with_error(cap_reject, e)?;
                        return Ok(());
                    }
                },
                _ => Value::Undefined,
            };
            let _then_roots = self.push_temporary_value_roots(&[
                Value::Object(iter_id),
                next_fn.clone(),
                next_promise.clone(),
                then_fn.clone(),
                resolve_element.clone(),
                reject_element.clone(),
                values_v.clone(),
                remaining_v.clone(),
                cap_resolve.clone(),
                cap_reject.clone(),
            ]);
            if !self.is_callable(&then_fn) {
                let _ = crate::intrinsics::iter_close_rt(self, iter_id);
                self.promise_reject_with_error(
                    cap_reject,
                    RuntimeError::TypeError("Promise.allSettled: next.then is not callable".into()),
                )?;
                return Ok(());
            }
            if let Err(e) =
                self.call_function(then_fn, next_promise, vec![resolve_element, reject_element])
            {
                let _ = crate::intrinsics::iter_close_rt(self, iter_id);
                self.promise_reject_with_error(cap_reject, e)?;
                return Ok(());
            }
            index += 1;
        }
    }
    pub fn promise_all_keyed_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let c = self.current_this();
        if !matches!(c, Value::Object(_)) {
            return Err(RuntimeError::TypeError(
                "Promise.allKeyed: this is not an Object".into(),
            ));
        }
        let (capability_promise, cap_resolve, cap_reject) = self.new_promise_capability(&c)?;
        let _capability_roots = self.push_temporary_value_roots(&[
            capability_promise.clone(),
            cap_resolve.clone(),
            cap_reject.clone(),
            c.clone(),
        ]);

        let promise_resolve = match self.spec_get(&c, "resolve") {
            Ok(v) => v,
            Err(RuntimeError::Thrown(v)) => {
                self.call_function(cap_reject.clone(), Value::Undefined, vec![v])?;
                return Ok(capability_promise);
            }
            Err(e) => return Err(e),
        };
        if !self.is_callable(&promise_resolve) {
            self.promise_reject_type_error_message(
                &cap_reject,
                "Promise.allKeyed: C.resolve is not callable",
            )?;
            return Ok(capability_promise);
        }
        let arg = args.first().cloned().unwrap_or(Value::Undefined);
        if !matches!(arg, Value::Object(_)) {
            let msg = "Promise.allKeyed: argument is not an Object";
            let rejection = match crate::intrinsics::make_error_instance(self, "TypeError", msg) {
                Some(id) => Value::Object(id),
                None => Value::String(std::rc::Rc::new(crate::value::JsString::from(format!(
                    "TypeError({:?})",
                    msg
                )))),
            };
            self.call_function(cap_reject.clone(), Value::Undefined, vec![rejection])?;
            return Ok(capability_promise);
        }

        if let Err(e) = self.promise_all_keyed_interleave(
            arg,
            &c,
            &promise_resolve,
            &cap_resolve,
            &cap_reject,
            false,
        ) {
            let _ = self.promise_reject_with_error(&cap_reject, e);
        }
        Ok(capability_promise)
    }

    pub fn promise_all_settled_keyed_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let c = self.current_this();
        if !matches!(c, Value::Object(_)) {
            return Err(RuntimeError::TypeError(
                "Promise.allSettledKeyed: this is not an Object".into(),
            ));
        }
        let (capability_promise, cap_resolve, cap_reject) = self.new_promise_capability(&c)?;
        let _capability_roots = self.push_temporary_value_roots(&[
            capability_promise.clone(),
            cap_resolve.clone(),
            cap_reject.clone(),
            c.clone(),
        ]);
        let promise_resolve = match self.spec_get(&c, "resolve") {
            Ok(v) => v,
            Err(RuntimeError::Thrown(v)) => {
                self.call_function(cap_reject.clone(), Value::Undefined, vec![v])?;
                return Ok(capability_promise);
            }
            Err(e) => return Err(e),
        };
        if !self.is_callable(&promise_resolve) {
            self.promise_reject_type_error_message(
                &cap_reject,
                "Promise.allSettledKeyed: C.resolve is not callable",
            )?;
            return Ok(capability_promise);
        }
        let arg = args.first().cloned().unwrap_or(Value::Undefined);
        if !matches!(arg, Value::Object(_)) {
            let msg = "Promise.allSettledKeyed: argument is not an Object";
            let rejection = match crate::intrinsics::make_error_instance(self, "TypeError", msg) {
                Some(id) => Value::Object(id),
                None => Value::String(std::rc::Rc::new(crate::value::JsString::from(format!(
                    "TypeError({:?})",
                    msg
                )))),
            };
            self.call_function(cap_reject.clone(), Value::Undefined, vec![rejection])?;
            return Ok(capability_promise);
        }

        if let Err(e) = self.promise_all_keyed_interleave(
            arg,
            &c,
            &promise_resolve,
            &cap_resolve,
            &cap_reject,
            true,
        ) {
            let _ = self.promise_reject_with_error(&cap_reject, e);
        }
        Ok(capability_promise)
    }

    fn promise_all_keyed_interleave(
        &mut self,
        arg: Value,
        ctor: &Value,
        promise_resolve: &Value,
        cap_resolve: &Value,
        cap_reject: &Value,
        settled: bool,
    ) -> Result<(), RuntimeError> {

        if !matches!(&arg, Value::Object(_)) {
            return Ok(());
        }

        let result_obj = self.alloc_object(crate::value::Object::new_ordinary());
        self.obj_mut(result_obj).proto = None;
        let result_v = Value::Object(result_obj);
        let remaining_v = self.cell_array_new_via(&Value::Number(1.0))?;
        let _interleave_roots = self.push_temporary_value_roots(&[
            arg.clone(),
            result_v.clone(),
            remaining_v.clone(),
            ctor.clone(),
            promise_resolve.clone(),
            cap_resolve.clone(),
            cap_reject.clone(),
        ]);

        let keys_arr = match self.reflect_own_keys_via(&arg) {
            Ok(v) => v,
            Err(e) => {
                self.promise_reject_with_error(cap_reject, e)?;
                return Ok(());
            }
        };
        let raw_keys: Vec<Value> = match &keys_arr {
            Value::Object(aid) => {
                let len = match self.object_get(*aid, "length") {
                    Value::Number(n) => n as usize,
                    _ => 0,
                };
                (0..len)
                    .map(|i| self.object_get(*aid, &i.to_string()))
                    .collect()
            }
            _ => Vec::new(),
        };
        let mut keys: Vec<Value> = Vec::new();
        for k in raw_keys {
            let _descriptor_roots = self.push_temporary_value_roots(&[
                arg.clone(),
                k.clone(),
                keys_arr.clone(),
                result_v.clone(),
                remaining_v.clone(),
                cap_reject.clone(),
            ]);
            let desc = match self.object_get_own_property_descriptor_via(&arg, &k) {
                Ok(d) => d,
                Err(e) => {
                    self.promise_reject_with_error(cap_reject, e)?;
                    return Ok(());
                }
            };
            let enumerable = match &desc {
                Value::Object(did) => {
                    matches!(self.object_get(*did, "enumerable"), Value::Boolean(true))
                }
                _ => false,
            };
            if enumerable {
                keys.push(k);
            }
        }
        if keys.is_empty() {

            let _empty_roots =
                self.push_temporary_value_roots(&[result_v.clone(), cap_resolve.clone()]);
            self.call_function(cap_resolve.clone(), Value::Undefined, vec![result_v])?;
            return Ok(());
        }

        for key in &keys {
            let _seed_roots = self.push_temporary_value_roots(&[
                result_v.clone(),
                key.clone(),
                remaining_v.clone(),
                cap_resolve.clone(),
                cap_reject.clone(),
            ]);
            let _ = self.set_via(&result_v, key, &Value::Undefined);
        }
        for key in keys {
            let _key_roots = self.push_temporary_value_roots(&[
                arg.clone(),
                key.clone(),
                result_v.clone(),
                remaining_v.clone(),
                ctor.clone(),
                promise_resolve.clone(),
                cap_resolve.clone(),
                cap_reject.clone(),
            ]);
            self.promise_combinator_increment_remaining(&remaining_v);
            let already_v = self.cell_array_new_via(&Value::Boolean(false))?;
            let _already_roots = self.push_temporary_value_roots(&[
                arg.clone(),
                key.clone(),
                result_v.clone(),
                remaining_v.clone(),
                already_v.clone(),
                ctor.clone(),
                promise_resolve.clone(),
                cap_resolve.clone(),
                cap_reject.clone(),
            ]);
            let value = match self.get_via(&arg, &key) {
                Ok(v) => v,
                Err(e) => {
                    self.promise_reject_with_error(cap_reject, e)?;
                    return Ok(());
                }
            };
            let next_promise = match self.call_function(
                promise_resolve.clone(),
                ctor.clone(),
                vec![value.clone()],
            ) {
                Ok(v) => v,
                Err(e) => {
                    self.promise_reject_with_error(cap_reject, e)?;
                    return Ok(());
                }
            };
            let then_fn = match &next_promise {
                Value::Object(_) => match self.spec_get(&next_promise, "then") {
                    Ok(v) => v,
                    Err(e) => {
                        self.promise_reject_with_error(cap_reject, e)?;
                        return Ok(());
                    }
                },
                _ => Value::Undefined,
            };
            if !self.is_callable(&then_fn) {
                self.promise_reject_with_error(
                    cap_reject,
                    RuntimeError::TypeError("Promise.allKeyed: next.then is not callable".into()),
                )?;
                return Ok(());
            }
            let _then_roots = self.push_temporary_value_roots(&[
                arg.clone(),
                key.clone(),
                result_v.clone(),
                remaining_v.clone(),
                already_v.clone(),
                ctor.clone(),
                promise_resolve.clone(),
                cap_resolve.clone(),
                cap_reject.clone(),
                value.clone(),
                next_promise.clone(),
                then_fn.clone(),
            ]);

            let key_for_resolve = key.clone();
            let already_resolve = already_v.clone();
            let result_for_resolve = result_v.clone();
            let remaining_for_resolve = remaining_v.clone();
            let cap_resolve_for_elem = cap_resolve.clone();
            let root_key_for_resolve = key_for_resolve.clone();
            let root_already_resolve = already_resolve.clone();
            let root_result_for_resolve = result_for_resolve.clone();
            let root_remaining_for_resolve = remaining_for_resolve.clone();
            let root_cap_resolve_for_elem = cap_resolve_for_elem.clone();
            let resolve_element =
                crate::intrinsics::make_native_non_ctor("", 1, move |rt, args| {
                    let already_id = match &already_resolve {
                        Value::Object(id) => *id,
                        _ => return Ok(Value::Undefined),
                    };
                    if matches!(rt.object_get(already_id, "0"), Value::Boolean(true)) {
                        return Ok(Value::Undefined);
                    }
                    rt.object_set(already_id, "0".into(), Value::Boolean(true));
                    let v = args.first().cloned().unwrap_or(Value::Undefined);
                    let slot = if settled {
                        let entry = rt.alloc_object(crate::value::Object::new_ordinary());
                        rt.object_set(
                            entry,
                            "status".into(),
                            Value::String(std::rc::Rc::new(crate::value::JsString::from(
                                "fulfilled",
                            ))),
                        );
                        rt.object_set(entry, "value".into(), v);
                        Value::Object(entry)
                    } else {
                        v
                    };
                    let _ = rt.set_via(&result_for_resolve, &key_for_resolve, &slot);
                    let remaining_id = match &remaining_for_resolve {
                        Value::Object(id) => *id,
                        _ => return Ok(Value::Undefined),
                    };
                    let cur = match rt.object_get(remaining_id, "0") {
                        Value::Number(n) => n,
                        _ => 0.0,
                    };
                    let new_n = cur - 1.0;
                    rt.object_set(remaining_id, "0".into(), Value::Number(new_n));
                    if new_n == 0.0 {
                        rt.call_function(
                            cap_resolve_for_elem.clone(),
                            Value::Undefined,
                            vec![result_for_resolve.clone()],
                        )?;
                    }
                    Ok(Value::Undefined)
                });
            let resolve_element_id = self.alloc_object(resolve_element);
            self.set_engine_sentinel(
                resolve_element_id,
                "__promise_keyed_key",
                root_key_for_resolve,
            );
            self.set_engine_sentinel(
                resolve_element_id,
                "__promise_keyed_already",
                root_already_resolve,
            );
            self.set_engine_sentinel(
                resolve_element_id,
                "__promise_keyed_result",
                root_result_for_resolve,
            );
            self.set_engine_sentinel(
                resolve_element_id,
                "__promise_keyed_remaining",
                root_remaining_for_resolve,
            );
            self.set_engine_sentinel(
                resolve_element_id,
                "__promise_keyed_cap_resolve",
                root_cap_resolve_for_elem,
            );

            let reject_arg: Value = if settled {
                let key_for_reject = key.clone();
                let already_reject = already_v.clone();
                let result_for_reject = result_v.clone();
                let remaining_for_reject = remaining_v.clone();
                let cap_resolve_for_rej = cap_resolve.clone();
                let root_key_for_reject = key_for_reject.clone();
                let root_already_reject = already_reject.clone();
                let root_result_for_reject = result_for_reject.clone();
                let root_remaining_for_reject = remaining_for_reject.clone();
                let root_cap_resolve_for_rej = cap_resolve_for_rej.clone();
                let reject_element =
                    crate::intrinsics::make_native_non_ctor("", 1, move |rt, args| {
                        let already_id = match &already_reject {
                            Value::Object(id) => *id,
                            _ => return Ok(Value::Undefined),
                        };
                        if matches!(rt.object_get(already_id, "0"), Value::Boolean(true)) {
                            return Ok(Value::Undefined);
                        }
                        rt.object_set(already_id, "0".into(), Value::Boolean(true));
                        let reason = args.first().cloned().unwrap_or(Value::Undefined);
                        let entry = rt.alloc_object(crate::value::Object::new_ordinary());
                        rt.object_set(
                            entry,
                            "status".into(),
                            Value::String(std::rc::Rc::new(crate::value::JsString::from(
                                "rejected",
                            ))),
                        );
                        rt.object_set(entry, "reason".into(), reason);
                        let _ =
                            rt.set_via(&result_for_reject, &key_for_reject, &Value::Object(entry));
                        let remaining_id = match &remaining_for_reject {
                            Value::Object(id) => *id,
                            _ => return Ok(Value::Undefined),
                        };
                        let cur = match rt.object_get(remaining_id, "0") {
                            Value::Number(n) => n,
                            _ => 0.0,
                        };
                        let new_n = cur - 1.0;
                        rt.object_set(remaining_id, "0".into(), Value::Number(new_n));
                        if new_n == 0.0 {
                            rt.call_function(
                                cap_resolve_for_rej.clone(),
                                Value::Undefined,
                                vec![result_for_reject.clone()],
                            )?;
                        }
                        Ok(Value::Undefined)
                    });
                let id = self.alloc_object(reject_element);
                self.set_engine_sentinel(id, "__promise_keyed_key", root_key_for_reject);
                self.set_engine_sentinel(id, "__promise_keyed_already", root_already_reject);
                self.set_engine_sentinel(id, "__promise_keyed_result", root_result_for_reject);
                self.set_engine_sentinel(
                    id,
                    "__promise_keyed_remaining",
                    root_remaining_for_reject,
                );
                self.set_engine_sentinel(
                    id,
                    "__promise_keyed_cap_resolve",
                    root_cap_resolve_for_rej,
                );
                Value::Object(id)
            } else {
                cap_reject.clone()
            };
            let _chain_roots = self.push_temporary_value_roots(&[
                arg.clone(),
                key.clone(),
                result_v.clone(),
                remaining_v.clone(),
                already_v.clone(),
                cap_resolve.clone(),
                cap_reject.clone(),
                next_promise.clone(),
                then_fn.clone(),
                Value::Object(resolve_element_id),
                reject_arg.clone(),
            ]);
            if let Err(e) = self.call_function(
                then_fn,
                next_promise,
                vec![Value::Object(resolve_element_id), reject_arg],
            ) {
                self.promise_reject_with_error(cap_reject, e)?;
                return Ok(());
            }
        }

        let remaining_id = match &remaining_v {
            Value::Object(id) => *id,
            _ => unreachable!(),
        };
        let cur = match self.object_get(remaining_id, "0") {
            Value::Number(n) => n,
            _ => 0.0,
        };
        let new_n = cur - 1.0;
        self.object_set(remaining_id, "0".into(), Value::Number(new_n));
        if new_n == 0.0 {
            let _final_roots =
                self.push_temporary_value_roots(&[result_v.clone(), cap_resolve.clone()]);
            self.call_function(cap_resolve.clone(), Value::Undefined, vec![result_v])?;
        }
        Ok(())
    }
    pub fn promise_any_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let ctor = self.promise_combinator_constructor_or_default();
        let (capability_promise, cap_resolve, cap_reject) = self.new_promise_capability(&ctor)?;
        let _capability_roots = self.push_temporary_value_roots(&[
            capability_promise.clone(),
            cap_resolve.clone(),
            cap_reject.clone(),
            ctor.clone(),
        ]);

        let promise_resolve = match self.spec_get(&ctor, "resolve") {
            Ok(v) => v,
            Err(RuntimeError::Thrown(v)) => {
                self.call_function(cap_reject.clone(), Value::Undefined, vec![v])?;
                return Ok(capability_promise);
            }
            Err(e) => return Err(e),
        };
        if !self.is_callable(&promise_resolve) {
            self.promise_reject_type_error_message(
                &cap_reject,
                "Promise.any: C.resolve is not callable",
            )?;
            return Ok(capability_promise);
        }
        let iter_v = args.first().cloned().unwrap_or(Value::Undefined);
        let _ =
            self.promise_any_interleave(iter_v, &ctor, &promise_resolve, &cap_resolve, &cap_reject);
        Ok(capability_promise)
    }

    fn promise_any_interleave(
        &mut self,
        iter_v: Value,
        ctor: &Value,
        promise_resolve: &Value,
        cap_resolve: &Value,
        cap_reject: &Value,
    ) -> Result<(), RuntimeError> {
        let iter_id = match self.promise_iter_get_iterator(iter_v) {
            Ok(id) => id,
            Err(e) => {
                self.promise_reject_with_error(cap_reject, e)?;
                return Ok(());
            }
        };
        let next_fn = self.object_get(iter_id, "next");
        let errors_arr = self.alloc_object(crate::value::Object::new_array());
        self.object_set(errors_arr, "length".into(), Value::Number(0.0));
        let errors_v = Value::Object(errors_arr);
        let remaining_v = self.cell_array_new_via(&Value::Number(1.0))?;
        let _interleave_roots = self.push_temporary_value_roots(&[
            Value::Object(iter_id),
            next_fn.clone(),
            errors_v.clone(),
            remaining_v.clone(),
            ctor.clone(),
            promise_resolve.clone(),
            cap_resolve.clone(),
            cap_reject.clone(),
        ]);
        let mut index: usize = 0;
        loop {
            let _next_roots =
                self.push_temporary_value_roots(&[Value::Object(iter_id), next_fn.clone()]);
            let result =
                match self.call_function(next_fn.clone(), Value::Object(iter_id), Vec::new()) {
                    Ok(v) => v,
                    Err(e) => {
                        self.promise_reject_with_error(cap_reject, e)?;
                        return Ok(());
                    }
                };
            let rid = match result {
                Value::Object(id) => id,
                _ => {
                    let _ = crate::intrinsics::iter_close_rt(self, iter_id);
                    self.promise_reject_with_error(
                        cap_reject,
                        RuntimeError::TypeError("iterator next did not return an object".into()),
                    )?;
                    return Ok(());
                }
            };
            let _result_roots = self.push_temporary_value_roots(&[
                Value::Object(iter_id),
                next_fn.clone(),
                Value::Object(rid),
                errors_v.clone(),
                remaining_v.clone(),
                cap_resolve.clone(),
                cap_reject.clone(),
            ]);
            let done = match self.get_via(
                &Value::Object(rid),
                &Value::String(Rc::new(crate::value::JsString::from("done"))),
            ) {
                Ok(v) => to_boolean(&v),
                Err(e) => {
                    self.promise_reject_with_error(cap_reject, e)?;
                    return Ok(());
                }
            };
            if done {
                self.promise_any_maybe_reject_via(&errors_v, &remaining_v, cap_reject)?;
                return Ok(());
            }
            let value = match self.get_via(
                &Value::Object(rid),
                &Value::String(Rc::new(crate::value::JsString::from("value"))),
            ) {
                Ok(v) => v,
                Err(e) => {
                    self.promise_reject_with_error(cap_reject, e)?;
                    return Ok(());
                }
            };
            let _value_roots = self.push_temporary_value_roots(&[
                Value::Object(iter_id),
                next_fn.clone(),
                Value::Object(rid),
                value.clone(),
                errors_v.clone(),
                remaining_v.clone(),
                cap_resolve.clone(),
                cap_reject.clone(),
            ]);

            self.promise_combinator_append_placeholder_and_increment_remaining(
                errors_arr,
                index,
                &remaining_v,
            )?;
            let already_v = match self.cell_array_new_via(&Value::Boolean(false)) {
                Ok(v) => v,
                Err(e) => {
                    let _ = crate::intrinsics::iter_close_rt(self, iter_id);
                    self.promise_reject_with_error(cap_reject, e)?;
                    return Ok(());
                }
            };
            let reject_element = match crate::generated::promise_any_reject_element_factory(
                self,
                Value::Undefined,
                &[
                    Value::Number(index as f64),
                    errors_v.clone(),
                    already_v,
                    remaining_v.clone(),
                    cap_reject.clone(),
                ],
            ) {
                Ok(v) => v,
                Err(e) => {
                    let _ = crate::intrinsics::iter_close_rt(self, iter_id);
                    self.promise_reject_with_error(cap_reject, e)?;
                    return Ok(());
                }
            };
            let _chain_roots = self.push_temporary_value_roots(&[
                Value::Object(iter_id),
                next_fn.clone(),
                value.clone(),
                errors_v.clone(),
                remaining_v.clone(),
                reject_element.clone(),
                ctor.clone(),
                promise_resolve.clone(),
                cap_resolve.clone(),
                cap_reject.clone(),
            ]);
            let next_promise =
                match self.call_function(promise_resolve.clone(), ctor.clone(), vec![value]) {
                    Ok(v) => v,
                    Err(e) => {
                        let _ = crate::intrinsics::iter_close_rt(self, iter_id);
                        self.promise_reject_with_error(cap_reject, e)?;
                        return Ok(());
                    }
                };
            let then_fn = match &next_promise {
                Value::Object(_) => match self.spec_get(&next_promise, "then") {
                    Ok(v) => v,
                    Err(e) => {
                        let _ = crate::intrinsics::iter_close_rt(self, iter_id);
                        self.promise_reject_with_error(cap_reject, e)?;
                        return Ok(());
                    }
                },
                _ => Value::Undefined,
            };
            let _then_roots = self.push_temporary_value_roots(&[
                Value::Object(iter_id),
                next_fn.clone(),
                next_promise.clone(),
                then_fn.clone(),
                reject_element.clone(),
                errors_v.clone(),
                remaining_v.clone(),
                cap_resolve.clone(),
                cap_reject.clone(),
            ]);
            if !self.is_callable(&then_fn) {
                let _ = crate::intrinsics::iter_close_rt(self, iter_id);
                self.promise_reject_with_error(
                    cap_reject,
                    RuntimeError::TypeError("Promise.any: next.then is not callable".into()),
                )?;
                return Ok(());
            }
            if let Err(e) = self.call_function(
                then_fn,
                next_promise,
                vec![cap_resolve.clone(), reject_element],
            ) {
                let _ = crate::intrinsics::iter_close_rt(self, iter_id);
                self.promise_reject_with_error(cap_reject, e)?;
                return Ok(());
            }
            index += 1;
        }
    }
    pub fn promise_race_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let ctor = self.promise_combinator_constructor_or_default();
        let (capability_promise, cap_resolve, cap_reject) = self.new_promise_capability(&ctor)?;
        let _capability_roots = self.push_temporary_value_roots(&[
            capability_promise.clone(),
            cap_resolve.clone(),
            cap_reject.clone(),
            ctor.clone(),
        ]);
        let promise_resolve = match self.spec_get(&ctor, "resolve") {
            Ok(v) => v,
            Err(RuntimeError::Thrown(v)) => {
                self.call_function(cap_reject.clone(), Value::Undefined, vec![v])?;
                return Ok(capability_promise);
            }
            Err(e) => return Err(e),
        };
        if !self.is_callable(&promise_resolve) {
            self.promise_reject_type_error_message(
                &cap_reject,
                "Promise.race: C.resolve is not callable",
            )?;
            return Ok(capability_promise);
        }

        let iter_v = args.first().cloned().unwrap_or(Value::Undefined);
        match self.promise_race_interleave(
            iter_v,
            &ctor,
            &promise_resolve,
            &cap_resolve,
            &cap_reject,
        ) {
            Ok(()) => {}
            Err(e) => {

                if !matches!(e, RuntimeError::Thrown(Value::Undefined)) {

                    return Err(e);
                }
            }
        }
        Ok(capability_promise)
    }

    fn promise_race_interleave(
        &mut self,
        iter_v: Value,
        ctor: &Value,
        promise_resolve: &Value,
        cap_resolve: &Value,
        cap_reject: &Value,
    ) -> Result<(), RuntimeError> {

        let iter_id = match self.promise_iter_get_iterator(iter_v) {
            Ok(id) => id,
            Err(e) => {
                self.promise_reject_with_error(cap_reject, e)?;
                return Err(RuntimeError::Thrown(Value::Undefined));
            }
        };
        let next_fn = self.object_get(iter_id, "next");
        let _interleave_roots = self.push_temporary_value_roots(&[
            Value::Object(iter_id),
            next_fn.clone(),
            ctor.clone(),
            promise_resolve.clone(),
            cap_resolve.clone(),
            cap_reject.clone(),
        ]);
        loop {
            let _next_roots =
                self.push_temporary_value_roots(&[Value::Object(iter_id), next_fn.clone()]);
            let result =
                match self.call_function(next_fn.clone(), Value::Object(iter_id), Vec::new()) {
                    Ok(v) => v,
                    Err(e) => {

                        self.promise_reject_with_error(cap_reject, e)?;
                        return Err(RuntimeError::Thrown(Value::Undefined));
                    }
                };
            let rid = match result {
                Value::Object(id) => id,
                _ => {
                    let _ = crate::intrinsics::iter_close_rt(self, iter_id);
                    self.promise_reject_with_error(
                        cap_reject,
                        RuntimeError::TypeError("iterator next did not return an object".into()),
                    )?;
                    return Err(RuntimeError::Thrown(Value::Undefined));
                }
            };
            let _result_roots = self.push_temporary_value_roots(&[
                Value::Object(iter_id),
                next_fn.clone(),
                Value::Object(rid),
                cap_resolve.clone(),
                cap_reject.clone(),
            ]);
            let done = match self.get_via(
                &Value::Object(rid),
                &Value::String(Rc::new(crate::value::JsString::from("done"))),
            ) {
                Ok(v) => to_boolean(&v),
                Err(e) => {
                    self.promise_reject_with_error(cap_reject, e)?;
                    return Ok(());
                }
            };
            if done {
                break;
            }
            let value = match self.get_via(
                &Value::Object(rid),
                &Value::String(Rc::new(crate::value::JsString::from("value"))),
            ) {
                Ok(v) => v,
                Err(e) => {
                    self.promise_reject_with_error(cap_reject, e)?;
                    return Ok(());
                }
            };
            let _value_roots = self.push_temporary_value_roots(&[
                Value::Object(iter_id),
                next_fn.clone(),
                Value::Object(rid),
                value.clone(),
                cap_resolve.clone(),
                cap_reject.clone(),
            ]);

            let _chain_roots = self.push_temporary_value_roots(&[
                Value::Object(iter_id),
                next_fn.clone(),
                value.clone(),
                ctor.clone(),
                promise_resolve.clone(),
                cap_resolve.clone(),
                cap_reject.clone(),
            ]);
            let next_promise =
                match self.call_function(promise_resolve.clone(), ctor.clone(), vec![value]) {
                    Ok(v) => v,
                    Err(e) => {
                        let _ = crate::intrinsics::iter_close_rt(self, iter_id);
                        self.promise_reject_with_error(cap_reject, e)?;
                        return Err(RuntimeError::Thrown(Value::Undefined));
                    }
                };
            let then_fn = match &next_promise {
                Value::Object(_) => match self.spec_get(&next_promise, "then") {
                    Ok(v) => v,
                    Err(e) => {
                        let _ = crate::intrinsics::iter_close_rt(self, iter_id);
                        self.promise_reject_with_error(cap_reject, e)?;
                        return Ok(());
                    }
                },
                _ => Value::Undefined,
            };
            let _then_roots = self.push_temporary_value_roots(&[
                Value::Object(iter_id),
                next_fn.clone(),
                next_promise.clone(),
                then_fn.clone(),
                cap_resolve.clone(),
                cap_reject.clone(),
            ]);
            if !self.is_callable(&then_fn) {
                let _ = crate::intrinsics::iter_close_rt(self, iter_id);
                self.promise_reject_with_error(
                    cap_reject,
                    RuntimeError::TypeError("Promise.race: next.then is not callable".into()),
                )?;
                return Err(RuntimeError::Thrown(Value::Undefined));
            }
            if let Err(e) = self.call_function(
                then_fn,
                next_promise,
                vec![cap_resolve.clone(), cap_reject.clone()],
            ) {
                let _ = crate::intrinsics::iter_close_rt(self, iter_id);
                self.promise_reject_with_error(cap_reject, e)?;
                return Err(RuntimeError::Thrown(Value::Undefined));
            }
        }
        Ok(())
    }
}
