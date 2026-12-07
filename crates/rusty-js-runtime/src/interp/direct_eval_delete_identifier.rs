
use std::rc::Rc;

use crate::value::{CapturedBinding, Value};

use super::{simple_delete_identifier_eval_source, Frame, Runtime, RuntimeError};

pub(super) fn try_direct_eval_delete_identifier(
    rt: &mut Runtime,
    caller: &mut Frame<'_>,
    source: &str,
    strict_eval: bool,
) -> Option<Result<Value, RuntimeError>> {
    let name = simple_delete_identifier_eval_source(source)?;
    if strict_eval {
        return Some(Err(RuntimeError::SyntaxError(format!(
            "Delete of an unqualified identifier in strict mode: '{name}'"
        ))));
    }

    if let Some(cell) = caller.eval_var_shadow_cells.get(&name) {
        *cell.borrow_mut() = Value::Symbol(Rc::clone(&rt.eval_deleted_sentinel));
        return Some(Ok(Value::Boolean(true)));
    }

    for (slot, desc) in caller.locals_names.iter().enumerate().rev() {
        if Runtime::direct_eval_binding_name(&desc.name) == name {
            if let Some(Some(CapturedBinding::EvalVarShadow { cell, .. })) =
                caller.local_captured_bindings.get(slot)
            {
                *cell.borrow_mut() = Value::Symbol(Rc::clone(&rt.eval_deleted_sentinel));
                return Some(Ok(Value::Boolean(true)));
            }
            return Some(Ok(Value::Boolean(false)));
        }
    }

    for (slot, desc) in caller.upvalue_names.iter().enumerate().rev() {
        if Runtime::direct_eval_binding_name(&desc.name) == name {
            if let Some(name) = match caller.captured_bindings.get(slot).cloned() {
                Some(CapturedBinding::GlobalObject { name })
                | Some(CapturedBinding::ScriptGlobalVar { name }) => Some(name),
                _ => None,
            } {
                let deleted = if let Some(gt) = rt.global_object {
                    match rt.reflect_delete_property_via(
                        &Value::Object(gt),
                        &Value::String(Rc::new(crate::value::JsString::from(name.clone()))),
                    ) {
                        Ok(Value::Boolean(b)) => b,
                        Ok(_) => true,
                        Err(err) => return Some(Err(err)),
                    }
                } else {
                    true
                };
                if deleted {
                    if let Some(upvalue_cell) = caller.upvalues.get(slot) {
                        *upvalue_cell.borrow_mut() =
                            Value::Symbol(Rc::clone(&rt.eval_deleted_sentinel));
                    }
                }
                return Some(Ok(Value::Boolean(deleted)));
            }
            if let Some(CapturedBinding::EvalVarShadow { cell, .. }) =
                caller.captured_bindings.get(slot)
            {
                *cell.borrow_mut() = Value::Symbol(Rc::clone(&rt.eval_deleted_sentinel));
                if let Some(upvalue_cell) = caller.upvalues.get(slot) {
                    *upvalue_cell.borrow_mut() =
                        Value::Symbol(Rc::clone(&rt.eval_deleted_sentinel));
                }
                return Some(Ok(Value::Boolean(true)));
            }
            return Some(Ok(Value::Boolean(false)));
        }
    }

    None
}
