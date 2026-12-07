use super::{is_engine_completion_temp, Frame, Runtime, RuntimeError};
use crate::value::{PropertyKey, Value};
use rusty_js_bytecode::op::{
    decode_u16, op_from_byte, Op, SCRIPT_GLOBAL_BIND_ASSIGN, SCRIPT_GLOBAL_BIND_DELETABLE,
    SCRIPT_GLOBAL_BIND_INITIALIZE, SCRIPT_GLOBAL_BIND_PREDECLARE,
};
use rusty_js_bytecode::Constant;

pub(super) fn materialize_dispatch_global_property_lazy_bindings(
    rt: &mut Runtime,
    receiver: &Value,
    key: &str,
) {
    if let Value::Object(id) = receiver {
        if rt.global_object == Some(*id) {
            if rt.lazy_host_modules.contains_key(key) {
                rt.materialize_lazy_host_module(key);
            }
            if !rt.lazy_prelude_globals.is_empty() {
                if let Some(&tag) = rt.lazy_prelude_globals.get(key) {
                    rt.materialize_lazy_prelude(tag);
                }
            }
        }
    }
}

pub(super) fn execute_dispatch_loadglobal_op(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
) -> Result<bool, RuntimeError> {
    let idx = decode_u16(&frame.bytecode, frame.pc);
    frame.pc += 2;
    let name = rt.constant_name(frame, idx)?;
    if !frame.eval_var_shadow_cells.is_empty() {
        if let Some(cell) = frame.eval_var_shadow_cells.get(&name) {
            let shadow = cell.borrow().clone();
            if !rt.is_eval_deleted_value(&shadow) {
                frame.last_property_lookup = Some(format!("<eval-var>{}", name));
                frame.last_local_hint = None;
                frame.push(shadow);
                return Ok(true);
            }
        }
    }
    if !rt.lazy_prelude_globals.is_empty() {
        if let Some(&tag) = rt.lazy_prelude_globals.get(&name) {
            rt.materialize_lazy_prelude(tag);
        }
    }
    if !rt.lazy_host_modules.is_empty() && rt.lazy_host_modules.contains_key(&name) {
        rt.materialize_lazy_host_module(&name);
    }
    let mut v = if rt.global_lexical_bindings.is_empty() {
        None
    } else {
        rt.global_lexical_bindings
            .get(&name)
            .cloned()
            .and_then(|lex| {
                if matches!(lex, Value::Undefined)
                    && rt.global_object.is_some_and(|gt| {
                        let key = PropertyKey::String(name.clone());
                        rt.obj(gt)
                            .properties
                            .get(&key)
                            .map(|desc| !desc.configurable)
                            .unwrap_or(false)
                    })
                {
                    None
                } else {
                    Some(lex)
                }
            })
    };
    if v.is_none()
        && name == "__script_var_global_bind"
        && rt
            .global_object
            .is_none_or(|gt| rt.obj(gt).get_own_str_borrowed(&name).is_none())
    {
        v = rt.engine_helpers.get(&name).cloned();
    }
    if v.is_none() {
        v = rt.global_object_get_binding(&name)?;
    }
    let v = v.or_else(|| rt.engine_helpers.get(&name).cloned());
    let v = match v {
        Some(val) => val,
        None => {
            return Err(RuntimeError::ReferenceError(format!(
                "{} is not defined",
                name
            )));
        }
    };

    if name == "__createRegExp"
        && rt
            .engine_helpers
            .get(&name)
            .is_some_and(|helper| helper == &v)
        && op_from_byte(*frame.bytecode.get(frame.pc).unwrap_or(&0)) == Some(Op::PushConst)
        && op_from_byte(*frame.bytecode.get(frame.pc + 3).unwrap_or(&0)) == Some(Op::PushConst)
        && op_from_byte(*frame.bytecode.get(frame.pc + 6).unwrap_or(&0)) == Some(Op::Call)
        && frame.bytecode.get(frame.pc + 7) == Some(&2)
    {
        let pattern_idx = decode_u16(&frame.bytecode, frame.pc + 1);
        let flags_idx = decode_u16(&frame.bytecode, frame.pc + 4);
        if let (Some(Constant::String(pattern)), Some(Constant::String(flags))) = (
            frame.constants.get(pattern_idx),
            frame.constants.get(flags_idx),
        ) {
            let (pattern, flags) = (pattern.clone(), flags.clone());
            frame.pc += 8;
            let id = crate::regexp::new_regexp(rt, &pattern, &flags)?;
            frame.last_property_lookup = Some("<engine:regexp-literal>".to_string());
            frame.last_local_hint = None;
            frame.push(Value::Object(id));
            return Ok(true);
        }
    }
    frame.last_property_lookup = Some(format!("<global>{}", name));
    frame.last_local_hint = None;
    frame.push(v);
    Ok(false)
}

pub(super) fn execute_dispatch_script_global_bind_op(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
) -> Result<(), RuntimeError> {
    let name_idx = decode_u16(&frame.bytecode, frame.pc);
    frame.pc += 2;
    let local_slot = decode_u16(&frame.bytecode, frame.pc);
    frame.pc += 2;
    let mode = *frame.bytecode.get(frame.pc).ok_or_else(|| {
        RuntimeError::TypeError("truncated ScriptGlobalBind bytecode".to_string())
    })?;
    frame.pc += 1;
    let name = rt.constant_name(frame, name_idx)?;
    let deletable = mode & SCRIPT_GLOBAL_BIND_DELETABLE != 0;
    let (has_initializer, arg_count, cached_slot_update) =
        match mode & !SCRIPT_GLOBAL_BIND_DELETABLE {
            SCRIPT_GLOBAL_BIND_PREDECLARE => (false, 4, false),
            SCRIPT_GLOBAL_BIND_INITIALIZE => (true, 4, false),
            SCRIPT_GLOBAL_BIND_ASSIGN => (true, 3, true),
            _ => {
                return Err(RuntimeError::TypeError(
                    "invalid ScriptGlobalBind mode".to_string(),
                ))
            }
        };
    if (has_initializer && local_slot == u16::MAX) || (!has_initializer && local_slot != u16::MAX) {
        return Err(RuntimeError::TypeError(
            "invalid ScriptGlobalBind local contract".to_string(),
        ));
    }
    let value = if local_slot == u16::MAX {
        Value::Undefined
    } else {
        frame.read_local(local_slot as usize)
    };
    rt.execute_script_global_bind(
        &name,
        value,
        deletable,
        has_initializer,
        arg_count,
        cached_slot_update,
    )?;
    Ok(())
}

pub(super) fn execute_dispatch_loadglobal_or_undef_op(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
) -> Result<bool, RuntimeError> {
    let idx = decode_u16(&frame.bytecode, frame.pc);
    frame.pc += 2;
    let name = rt.constant_name(frame, idx)?;
    if !frame.eval_var_shadow_cells.is_empty() {
        if let Some(cell) = frame.eval_var_shadow_cells.get(&name) {
            let shadow = cell.borrow().clone();
            if !rt.is_eval_deleted_value(&shadow) {
                frame.last_property_lookup = Some(format!("<eval-var>{}", name));
                frame.last_local_hint = None;
                frame.push(shadow);
                return Ok(true);
            }
        }
    }
    let mut v = if rt.global_lexical_bindings.is_empty() {
        None
    } else {
        rt.global_lexical_bindings
            .get(&name)
            .cloned()
            .and_then(|lex| {
                if matches!(lex, Value::Undefined)
                    && rt.global_object.is_some_and(|gt| {
                        let key = PropertyKey::String(name.clone());
                        rt.obj(gt)
                            .properties
                            .get(&key)
                            .map(|desc| !desc.configurable)
                            .unwrap_or(false)
                    })
                {
                    None
                } else {
                    Some(lex)
                }
            })
    };
    if v.is_none()
        && name == "__script_var_global_bind"
        && rt
            .global_object
            .is_none_or(|gt| rt.obj(gt).get_own_str_borrowed(&name).is_none())
    {
        v = rt.engine_helpers.get(&name).cloned();
    }
    if v.is_none() {
        v = rt.global_object_get_binding(&name)?;
    }
    let v = v
        .or_else(|| rt.engine_helpers.get(&name).cloned())
        .unwrap_or(Value::Undefined);
    frame.last_property_lookup = Some(format!("<global>{}", name));
    frame.last_local_hint = None;
    frame.push(v);
    Ok(false)
}

pub(super) fn execute_dispatch_storeglobal_op(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
) -> Result<bool, RuntimeError> {
    let idx = decode_u16(&frame.bytecode, frame.pc);
    frame.pc += 2;
    let name = rt.constant_name(frame, idx)?;
    let v = frame.pop()?;
    if let Some(cell) = frame.eval_var_shadow_cells.get(&name) {
        let shadow = cell.borrow().clone();
        if !rt.is_eval_deleted_value(&shadow) {
            *cell.borrow_mut() = v;
            return Ok(true);
        }
    }

    if let std::collections::hash_map::Entry::Occupied(mut entry) =
        rt.global_lexical_bindings.entry(name.clone())
    {
        if rt.global_immutable_lexical_bindings.contains(&name) {
            return Err(RuntimeError::TypeError(format!(
                "Assignment to constant global binding '{}'",
                name
            )));
        }
        entry.insert(v);
        return Ok(true);
    }
    if frame.strict && !is_engine_completion_temp(&name) {

        let declared_on_object = rt.global_object_has_binding(&name)?;
        let declared = declared_on_object
            || rt.global_lexical_bindings.contains_key(&name)
            || rt.engine_helpers.contains_key(&name);
        if !declared {
            return Err(RuntimeError::ReferenceError(format!(
                "{} is not defined",
                name
            )));
        }

    }

    if name != "globalThis" {
        match rt.global_object_set_binding(&name, v.clone())? {
            Some(true) => vm_context_write_through(rt, &name, &v)?,
            Some(false) => {
                if frame.strict {
                    return Err(RuntimeError::TypeError(format!(
                        "Cannot assign to read only global '{}'",
                        name
                    )));
                }
            }
            None => {
                rt.set_unresolvable_global_binding(&name, v.clone())?;
                vm_context_write_through(rt, &name, &v)?;
            }
        }
    }
    Ok(false)
}

fn vm_context_write_through(
    rt: &mut Runtime,
    name: &str,
    value: &Value,
) -> Result<(), RuntimeError> {
    if crate::realm_adapter::is_engine_global_temp(name) {
        return Ok(());
    }
    let Some(global) = rt.global_object else {
        return Ok(());
    };
    let Some(context) = rt.vm_context_for_backing_global(global) else {
        return Ok(());
    };
    let key = Value::String(std::rc::Rc::new(crate::value::JsString::from(
        name.to_string(),
    )));
    rt.reflect_set_via(&Value::Object(context), &key, value)?;
    rt.vm_live_keys.insert((context, name.to_string()));
    Ok(())
}
