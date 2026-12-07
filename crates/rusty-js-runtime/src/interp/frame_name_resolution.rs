use super::{Frame, Runtime, RuntimeError};
use crate::value::{CapturedBinding, ObjectRef, Value};
use rusty_js_bytecode::op::decode_u16;
use std::rc::Rc;

impl Runtime {
    pub(super) fn execute_dispatch_deletewithname_op(
        &mut self,
        frame: &mut Frame,
    ) -> Result<(), RuntimeError> {
        let idx = decode_u16(&frame.bytecode, frame.pc);
        frame.pc += 2;
        let name = match frame.constants.get(idx) {
            Some(rusty_js_bytecode::Constant::String(s)) => s.clone(),
            _ => {
                return Err(RuntimeError::TypeError(
                    "Op::DeleteWithName: name not String constant".into(),
                ))
            }
        };
        let deleted = self.delete_with_name(frame, &name)?;
        frame.push(deleted);
        Ok(())
    }

    pub(super) fn resolve_with_name_base(
        &mut self,
        frame: &Frame,
        name: &str,
    ) -> Result<Option<ObjectRef>, RuntimeError> {
        let captured = frame
            .captured_with_env_count
            .min(frame.with_env_stack.len());
        let active_with_stack: Vec<ObjectRef> = frame.with_env_stack[captured..]
            .iter()
            .rev()
            .copied()
            .collect();
        for obj_id in active_with_stack {
            if self.with_object_has_binding(obj_id, name)? {
                return Ok(Some(obj_id));
            }
        }
        if frame.locals_names.iter().any(|desc| desc.name == name) {
            return Ok(None);
        }
        let captured_with_stack: Vec<ObjectRef> = frame.with_env_stack[..captured]
            .iter()
            .rev()
            .copied()
            .collect();
        for obj_id in captured_with_stack {
            if self.with_object_has_binding(obj_id, name)? {
                return Ok(Some(obj_id));
            }
        }
        if frame.upvalue_names.iter().any(|desc| desc.name == name) {
            return Ok(None);
        }
        Ok(None)
    }

    pub(super) fn load_with_name(
        &mut self,
        frame: &mut Frame,
        name: &str,
    ) -> Result<Value, RuntimeError> {
        let captured = frame
            .captured_with_env_count
            .min(frame.with_env_stack.len());
        let active_with_stack: Vec<ObjectRef> = frame.with_env_stack[captured..]
            .iter()
            .rev()
            .copied()
            .collect();
        for obj_id in active_with_stack {
            if self.with_object_has_binding(obj_id, name)? {
                return self.get_with_object_binding(obj_id, name, frame.strict);
            }
        }
        for (slot, desc) in frame.locals_names.iter().enumerate().rev() {
            if desc.name == name {
                return Ok(frame.read_local(slot));
            }
        }
        let captured_with_stack: Vec<ObjectRef> = frame.with_env_stack[..captured]
            .iter()
            .rev()
            .copied()
            .collect();
        for obj_id in captured_with_stack {
            if self.with_object_has_binding(obj_id, name)? {
                return self.get_with_object_binding(obj_id, name, frame.strict);
            }
        }
        for (slot, desc) in frame.upvalue_names.iter().enumerate().rev() {
            if desc.name == name {
                if let Some(CapturedBinding::GlobalObject { name }) =
                    frame.captured_bindings.get(slot)
                {
                    if self.global_has_own_property(name) {
                        return Ok(self.global_get(name));
                    }
                    return Err(RuntimeError::ReferenceError(format!(
                        "{} is not defined",
                        name
                    )));
                }
                if let Some(CapturedBinding::ScriptGlobalVar { .. }) =
                    frame.captured_bindings.get(slot)
                {
                    return Ok(frame
                        .upvalues
                        .get(slot)
                        .map(|cell| cell.borrow().clone())
                        .unwrap_or(Value::Undefined));
                }
                if let Some(CapturedBinding::EvalVarShadow { name, cell }) =
                    frame.captured_bindings.get(slot)
                {
                    let shadow = cell.borrow().clone();
                    if !self.is_eval_deleted_value(&shadow) {
                        return Ok(shadow);
                    }
                    if self.global_has_own_property(name) {
                        return Ok(self.global_get(name));
                    }
                    return Err(RuntimeError::ReferenceError(format!(
                        "{} is not defined",
                        name
                    )));
                }
                let v = frame
                    .upvalues
                    .get(slot)
                    .map(|cell| cell.borrow().clone())
                    .unwrap_or(Value::Undefined);
                if let Value::Symbol(ref s) = v {
                    if Rc::ptr_eq(s, &self.tdz_sentinel) {
                        return Err(RuntimeError::ReferenceError(format!(
                            "Cannot access '{}' before initialization",
                            desc.name
                        )));
                    }
                }
                return Ok(v);
            }
        }

        if name == "undefined" {
            return Ok(Value::Undefined);
        }
        let v = self.global_get(name);
        if !matches!(v, Value::Undefined) {
            return Ok(v);
        }
        if let Some(h) = self.engine_helpers.get(name).cloned() {
            return Ok(h);
        }
        Err(RuntimeError::ReferenceError(format!(
            "{} is not defined",
            name
        )))
    }

    pub(super) fn load_name_after_with_miss(
        &mut self,
        frame: &mut Frame,
        name: &str,
    ) -> Result<Value, RuntimeError> {
        for (slot, desc) in frame.locals_names.iter().enumerate().rev() {
            if desc.name == name {
                return Ok(frame.read_local(slot));
            }
        }
        for (slot, desc) in frame.upvalue_names.iter().enumerate().rev() {
            if desc.name == name {
                if let Some(CapturedBinding::GlobalObject { name }) =
                    frame.captured_bindings.get(slot)
                {
                    if self.global_has_own_property(name) {
                        return Ok(self.global_get(name));
                    }
                    return Err(RuntimeError::ReferenceError(format!(
                        "{} is not defined",
                        name
                    )));
                }
                if let Some(CapturedBinding::ScriptGlobalVar { .. }) =
                    frame.captured_bindings.get(slot)
                {
                    return Ok(frame
                        .upvalues
                        .get(slot)
                        .map(|cell| cell.borrow().clone())
                        .unwrap_or(Value::Undefined));
                }
                if let Some(CapturedBinding::EvalVarShadow { name, cell }) =
                    frame.captured_bindings.get(slot)
                {
                    let shadow = cell.borrow().clone();
                    if !self.is_eval_deleted_value(&shadow) {
                        return Ok(shadow);
                    }
                    if self.global_has_own_property(name) {
                        return Ok(self.global_get(name));
                    }
                    return Err(RuntimeError::ReferenceError(format!(
                        "{} is not defined",
                        name
                    )));
                }
                let v = frame
                    .upvalues
                    .get(slot)
                    .map(|cell| cell.borrow().clone())
                    .unwrap_or(Value::Undefined);
                if let Value::Symbol(ref s) = v {
                    if Rc::ptr_eq(s, &self.tdz_sentinel) {
                        return Err(RuntimeError::ReferenceError(format!(
                            "Cannot access '{}' before initialization",
                            desc.name
                        )));
                    }
                }
                return Ok(v);
            }
        }
        if name == "undefined" {
            return Ok(Value::Undefined);
        }
        let v = self.global_get(name);
        if !matches!(v, Value::Undefined) {
            return Ok(v);
        }
        if let Some(h) = self.engine_helpers.get(name).cloned() {
            return Ok(h);
        }
        Err(RuntimeError::ReferenceError(format!(
            "{} is not defined",
            name
        )))
    }

    pub(super) fn load_with_name_or_local(
        &mut self,
        frame: &mut Frame,
        name: &str,
        local_slot: usize,
    ) -> Result<Value, RuntimeError> {
        let captured = frame
            .captured_with_env_count
            .min(frame.with_env_stack.len());
        let active_with_stack: Vec<ObjectRef> = frame.with_env_stack[captured..]
            .iter()
            .rev()
            .copied()
            .collect();
        for obj_id in active_with_stack {
            if self.with_object_has_binding(obj_id, name)? {
                return self.get_with_object_binding(obj_id, name, frame.strict);
            }
        }
        self.read_local_checked(frame, local_slot)
    }

    fn read_local_checked(&self, frame: &Frame, slot: usize) -> Result<Value, RuntimeError> {
        let v = frame.read_local(slot);
        if let Value::Symbol(ref s) = v {
            if Rc::ptr_eq(s, &self.tdz_sentinel) {
                let lname = frame
                    .locals_names
                    .get(slot)
                    .map(|d| d.name.clone())
                    .unwrap_or_else(|| format!("<local${}>", slot));
                return Err(RuntimeError::ReferenceError(format!(
                    "Cannot access '{}' before initialization",
                    lname
                )));
            }
        }
        Ok(v)
    }

    pub(super) fn store_with_name(
        &mut self,
        frame: &mut Frame,
        name: &str,
        value: Value,
        bypass_with: bool,
    ) -> Result<(), RuntimeError> {

        if !bypass_with {
            let captured = frame
                .captured_with_env_count
                .min(frame.with_env_stack.len());
            let active_with_stack: Vec<ObjectRef> = frame.with_env_stack[captured..]
                .iter()
                .rev()
                .copied()
                .collect();
            for obj_id in active_with_stack {
                if self.with_object_has_binding(obj_id, name)? {
                    self.set_with_object_binding_after_has_binding(
                        obj_id,
                        name,
                        value.clone(),
                        frame.strict,
                    )?;
                    return Ok(());
                }
            }
        }
        for (slot, desc) in frame.locals_names.iter().enumerate().rev() {
            if desc.name == name {
                let mirror_global_var = frame.eval_var_env_is_global
                    && (!frame.eval_global_var_deletable || !frame.strict)
                    && desc.depth == 0
                    && matches!(desc.kind, rusty_js_ast::VariableKind::Var)
                    && self
                        .global_object
                        .map(|gt| self.obj(gt).has_own_str(name))
                        .unwrap_or(false);
                frame.write_local(slot, value.clone());
                if mirror_global_var {
                    self.define_global_property(name, value);
                }
                return Ok(());
            }
        }
        if !bypass_with {
            let captured = frame
                .captured_with_env_count
                .min(frame.with_env_stack.len());
            let captured_with_stack: Vec<ObjectRef> = frame.with_env_stack[..captured]
                .iter()
                .rev()
                .copied()
                .collect();
            for obj_id in captured_with_stack {
                if self.with_object_has_binding(obj_id, name)? {
                    self.set_with_object_binding_after_has_binding(
                        obj_id,
                        name,
                        value.clone(),
                        frame.strict,
                    )?;
                    return Ok(());
                }
            }
        }
        for (slot, desc) in frame.upvalue_names.iter().enumerate().rev() {
            if desc.name == name {
                if let Some(name) = match frame.captured_bindings.get(slot).cloned() {
                    Some(CapturedBinding::GlobalObject { name })
                    | Some(CapturedBinding::ScriptGlobalVar { name }) => Some(name),
                    _ => None,
                } {
                    if let Some(cell) = frame.upvalues.get(slot) {
                        self.remember_upvalue_cell_write(cell, &value);
                        *cell.borrow_mut() = value.clone();
                    }
                    if self.global_has_own_property(&name) {
                        let gt = self
                            .global_object
                            .expect("global_object eager-allocated in Runtime::new");
                        self.object_set(gt, name, value);
                    } else {
                        self.define_sloppy_assignment_global(&name, value);
                    }
                    return Ok(());
                }
                if let Some(CapturedBinding::EvalVarShadow { name, cell }) =
                    frame.captured_bindings.get(slot).cloned()
                {
                    let previous = cell.borrow().clone();
                    if self.is_eval_deleted_value(&previous) {
                        if self.global_has_own_property(&name) {
                            let gt = self
                                .global_object
                                .expect("global_object eager-allocated in Runtime::new");
                            self.object_set(gt, name, value);
                        } else {
                            self.define_sloppy_assignment_global(&name, value);
                        }
                    } else {
                        *cell.borrow_mut() = value;
                    }
                    return Ok(());
                }
                if let Some(cell) = frame.upvalues.get(slot) {
                    self.remember_upvalue_cell_write(cell, &value);
                    *cell.borrow_mut() = value;
                    return Ok(());
                }
            }
        }

        if frame.strict {
            let declared = self
                .global_object
                .map(|gt| self.obj(gt).has_own_str(name))
                .unwrap_or(false)
                || self.engine_helpers.contains_key(name);
            if !declared {
                return Err(RuntimeError::ReferenceError(format!(
                    "{} is not defined",
                    name
                )));
            }
        }
        self.define_global_property(name, value);
        Ok(())
    }

    pub(super) fn delete_with_name(
        &mut self,
        frame: &mut Frame,
        name: &str,
    ) -> Result<Value, RuntimeError> {
        let captured = frame
            .captured_with_env_count
            .min(frame.with_env_stack.len());
        let active_with_stack: Vec<ObjectRef> = frame.with_env_stack[captured..]
            .iter()
            .rev()
            .copied()
            .collect();
        for obj_id in active_with_stack {
            if self.with_object_has_binding(obj_id, name)? {
                return self.reflect_delete_property_via(
                    &Value::Object(obj_id),
                    &Value::String(Rc::new(crate::value::JsString::from(name.to_string()))),
                );
            }
        }
        for (slot, desc) in frame.locals_names.iter().enumerate().rev() {
            if desc.name == name {
                if let Some(Some(CapturedBinding::EvalVarShadow { cell, .. })) =
                    frame.local_captured_bindings.get(slot)
                {
                    *cell.borrow_mut() = Value::Symbol(Rc::clone(&self.eval_deleted_sentinel));
                    return Ok(Value::Boolean(true));
                }
                return Ok(Value::Boolean(false));
            }
        }
        let captured_with_stack: Vec<ObjectRef> = frame.with_env_stack[..captured]
            .iter()
            .rev()
            .copied()
            .collect();
        for obj_id in captured_with_stack {
            if self.with_object_has_binding(obj_id, name)? {
                return self.reflect_delete_property_via(
                    &Value::Object(obj_id),
                    &Value::String(Rc::new(crate::value::JsString::from(name.to_string()))),
                );
            }
        }
        for (slot, desc) in frame.upvalue_names.iter().enumerate().rev() {
            if desc.name == name {
                if let Some(name) = match frame.captured_bindings.get(slot) {
                    Some(CapturedBinding::GlobalObject { name })
                    | Some(CapturedBinding::ScriptGlobalVar { name }) => Some(name),
                    _ => None,
                } {
                    if let Some(gt) = self.global_object {
                        return self.reflect_delete_property_via(
                            &Value::Object(gt),
                            &Value::String(Rc::new(crate::value::JsString::from(name.clone()))),
                        );
                    }
                    return Ok(Value::Boolean(true));
                }
                if let Some(CapturedBinding::EvalVarShadow { cell, .. }) =
                    frame.captured_bindings.get(slot)
                {
                    *cell.borrow_mut() = Value::Symbol(Rc::clone(&self.eval_deleted_sentinel));
                    if let Some(upvalue_cell) = frame.upvalues.get(slot) {
                        *upvalue_cell.borrow_mut() =
                            Value::Symbol(Rc::clone(&self.eval_deleted_sentinel));
                    }
                    return Ok(Value::Boolean(true));
                }
                return Ok(Value::Boolean(false));
            }
        }
        if let Some(cell) = frame.eval_var_shadow_cells.get(name) {
            *cell.borrow_mut() = Value::Symbol(Rc::clone(&self.eval_deleted_sentinel));
            return Ok(Value::Boolean(true));
        }
        if let Some(gt) = self.global_object {
            if self
                .get_own_property_descriptor_pk(
                    gt,
                    &crate::value::PropertyKey::String(name.to_string()),
                )
                .is_some()
            {
                return self.reflect_delete_property_via(
                    &Value::Object(gt),
                    &Value::String(Rc::new(crate::value::JsString::from(name.to_string()))),
                );
            }
        }
        Ok(Value::Boolean(true))
    }
}
