use super::{Frame, Runtime, RuntimeError};
use crate::value::{ObjectRef, Value};
use rusty_js_bytecode::op::{decode_u16, Op};

impl Runtime {
    pub(super) fn execute_dispatch_with_name_op(
        &mut self,
        frame: &mut Frame<'_>,
        op: Op,
    ) -> Result<(), RuntimeError> {
        match op {
            Op::LoadWithName => {
                let idx = decode_u16(&frame.bytecode, frame.pc);
                frame.pc += 2;
                let name = self.constant_name(frame, idx)?;
                let v = self.load_with_name(frame, &name)?;
                frame.last_property_lookup = Some(format!("<with>{}", name));
                frame.last_local_hint = None;
                frame.push(v);
            }
            Op::LoadWithNameOrLocal => {
                let idx = decode_u16(&frame.bytecode, frame.pc);
                frame.pc += 2;
                let slot = decode_u16(&frame.bytecode, frame.pc) as usize;
                frame.pc += 2;
                let name = self.constant_name(frame, idx)?;
                let v = self.load_with_name_or_local(frame, &name, slot)?;
                frame.last_property_lookup = Some(format!("<with>{}", name));
                frame.last_local_hint = None;
                frame.push(v);
            }
            Op::StoreWithName => {
                let idx = decode_u16(&frame.bytecode, frame.pc);
                frame.pc += 2;
                let name = self.constant_name(frame, idx)?;
                let v = frame.pop()?;
                self.store_with_name(frame, &name, v, frame.strict)?;
            }
            Op::ResolveWithName => {
                let idx = decode_u16(&frame.bytecode, frame.pc);
                frame.pc += 2;
                let name = self.constant_name(frame, idx)?;
                let base = self
                    .resolve_with_name_base(frame, &name)?
                    .map(Value::Object)
                    .unwrap_or(Value::Undefined);
                frame.push(base);
            }
            Op::LoadWithNameRef => {
                let idx = decode_u16(&frame.bytecode, frame.pc);
                frame.pc += 2;
                let name = self.constant_name(frame, idx)?;
                if let Some(obj_id) = self.resolve_with_name_base(frame, &name)? {
                    let value = self.get_with_object_binding(obj_id, &name, frame.strict)?;
                    frame.push(Value::Object(obj_id));
                    frame.push(value);
                } else {
                    let value = self.load_name_after_with_miss(frame, &name)?;
                    frame.push(Value::Undefined);
                    frame.push(value);
                }
            }
            Op::StoreWithNameRef => {
                let idx = decode_u16(&frame.bytecode, frame.pc);
                frame.pc += 2;
                let name = self.constant_name(frame, idx)?;
                let v = frame.pop()?;
                let base = frame.pop()?;
                match base {
                    Value::Object(obj_id) => self.set_with_object_binding_after_has_binding(
                        obj_id,
                        &name,
                        v.clone(),
                        frame.strict,
                    )?,
                    _ => self.store_with_name(frame, &name, v.clone(), true)?,
                }
                frame.push(v);
            }
            _ => unreachable!("with-name dispatch helper called with non-with opcode"),
        }
        Ok(())
    }

    pub(super) fn with_object_has_binding(
        &mut self,
        obj_id: ObjectRef,
        name: &str,
    ) -> Result<bool, RuntimeError> {
        if !self.has_property_with_proxy(obj_id, name)? {
            return Ok(false);
        }

        let unscopables_key = match self.global_get("Symbol") {
            Value::Object(sym) => match self.object_get(sym, "unscopables") {
                Value::Symbol(rc) => Some(crate::value::PropertyKey::Symbol(rc)),
                _ => None,
            },
            _ => None,
        }
        .unwrap_or_else(|| crate::value::PropertyKey::String("@@unscopables".to_string()));
        let unscopables = self.spec_get_pk(obj_id, &unscopables_key)?;
        let unscopables_id = match unscopables {
            Value::Object(id) => id,
            _ => return Ok(true),
        };
        let blocked = self.spec_get(&Value::Object(unscopables_id), name)?;
        Ok(!crate::abstract_ops::to_boolean(&blocked))
    }

    pub(super) fn set_with_object_binding(
        &mut self,
        obj_id: ObjectRef,
        name: &str,
        value: Value,
        strict: bool,
    ) -> Result<(), RuntimeError> {
        if let Some((target, handler)) = self.proxy_target_handler_checked(obj_id)? {
            let trap = self.proxy_trap_get(handler, "set")?;
            if matches!(trap, Value::Object(_)) {
                let result = self.call_function(
                    trap,
                    Value::Object(handler),
                    vec![
                        Value::Object(target),
                        Value::String(std::rc::Rc::new(crate::value::JsString::from(
                            name.to_string(),
                        ))),
                        value.clone(),
                        Value::Object(obj_id),
                    ],
                )?;
                let accepted = crate::abstract_ops::to_boolean(&result);
                let key_value = Value::String(std::rc::Rc::new(crate::value::JsString::from(
                    name.to_string(),
                )));
                self.apply_proxy_set_invariant(target, &key_value, &value, accepted)?;
                if !accepted && strict {
                    return Err(RuntimeError::TypeError(format!(
                        "Proxy 'set' trap returned false for '{}'",
                        name
                    )));
                }
                return Ok(());
            }
            self.object_set(target, name.to_string(), value);
            return Ok(());
        }

        if let Some(setter) = self.find_setter(obj_id, name) {
            self.call_function(setter, Value::Object(obj_id), vec![value])?;
        } else if self.is_accessor_at(obj_id, name) {
            if strict {
                return Err(self.getter_only_assignment_error(obj_id, name));
            }
        } else if !self.obj(obj_id).has_own_str(name)
            && self.with_inherited_typed_array_numeric_index_binding(obj_id, name)
        {

        } else {
            let key = Value::String(std::rc::Rc::new(crate::value::JsString::from(
                name.to_string(),
            )));
            let accepted = self.reflect_set_via_receiver(
                &Value::Object(obj_id),
                &key,
                &value,
                &Value::Object(obj_id),
            )?;
            if strict && !crate::abstract_ops::to_boolean(&accepted) {
                return Err(RuntimeError::TypeError(format!(
                    "Cannot assign to read-only property '{}'",
                    name
                )));
            }
        }
        Ok(())
    }

    fn with_inherited_typed_array_numeric_index_binding(
        &self,
        obj_id: ObjectRef,
        name: &str,
    ) -> bool {
        if Self::classify_numeric_index_key(name).is_none() {
            return false;
        }
        let mut cur = self.obj(obj_id).proto;
        while let Some(id) = cur {
            if self.is_typed_array_view(id) {
                return true;
            }
            cur = self.obj(id).proto;
        }
        false
    }

    pub(super) fn get_with_object_binding(
        &mut self,
        obj_id: ObjectRef,
        name: &str,
        strict: bool,
    ) -> Result<Value, RuntimeError> {
        if !self.has_property_with_proxy(obj_id, name)? {
            if strict {
                return Err(RuntimeError::ReferenceError(format!(
                    "{} is not defined",
                    name
                )));
            }
            return Ok(Value::Undefined);
        }
        self.spec_get(&Value::Object(obj_id), name)
    }

    pub(super) fn set_with_object_binding_after_has_binding(
        &mut self,
        obj_id: ObjectRef,
        name: &str,
        value: Value,
        strict: bool,
    ) -> Result<(), RuntimeError> {
        if !self.has_property_with_proxy(obj_id, name)? && strict {
            return Err(RuntimeError::ReferenceError(format!(
                "{} is not defined",
                name
            )));
        }
        self.set_with_object_binding(obj_id, name, value, strict)
    }
}
