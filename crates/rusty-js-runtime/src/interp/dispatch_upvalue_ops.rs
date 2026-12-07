use super::{
    describe_value_for_diag, lejit_upvalue_read_trace_enabled, lejit_upvalue_write_trace_enabled,
    trace_lejit_upvalue_read, trace_lejit_upvalue_write, Frame, Runtime, RuntimeError,
};
use crate::value::{new_upvalue_cell, CapturedBinding, Value};
use rusty_js_bytecode::op::decode_u16;

pub(super) fn execute_dispatch_deleteupvalue_op(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
) -> Result<bool, RuntimeError> {
    let slot = decode_u16(&frame.bytecode, frame.pc) as usize;
    frame.pc += 2;
    if let Some(name) = match frame.captured_bindings.get(slot).cloned() {
        Some(CapturedBinding::GlobalObject { name })
        | Some(CapturedBinding::ScriptGlobalVar { name }) => Some(name),
        _ => None,
    } {
        let deleted = if let Some(gt) = rt.global_object {
            match rt.reflect_delete_property_via(
                &Value::Object(gt),
                &Value::String(std::rc::Rc::new(crate::value::JsString::from(name.clone()))),
            )? {
                Value::Boolean(b) => b,
                _ => true,
            }
        } else {
            true
        };
        if deleted {
            if let Some(cell) = frame.upvalues.get(slot) {
                *cell.borrow_mut() = Value::Symbol(std::rc::Rc::clone(&rt.eval_deleted_sentinel));
            }
        }
        frame.push(Value::Boolean(deleted));
        return Ok(true);
    }
    if let Some(CapturedBinding::EvalVarShadow { cell, .. }) =
        frame.captured_bindings.get(slot).cloned()
    {
        *cell.borrow_mut() = Value::Symbol(std::rc::Rc::clone(&rt.eval_deleted_sentinel));
        if let Some(upvalue_cell) = frame.upvalues.get(slot) {
            *upvalue_cell.borrow_mut() =
                Value::Symbol(std::rc::Rc::clone(&rt.eval_deleted_sentinel));
        }
        frame.push(Value::Boolean(true));
        return Ok(true);
    }
    if let Some(cell) = frame.upvalues.get(slot) {
        *cell.borrow_mut() = Value::Symbol(std::rc::Rc::clone(&rt.eval_deleted_sentinel));
    }
    frame.push(Value::Boolean(true));
    Ok(false)
}

pub(super) fn execute_dispatch_loadupvalue_op(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
) -> Result<bool, RuntimeError> {
    let slot = decode_u16(&frame.bytecode, frame.pc) as usize;
    frame.pc += 2;
    if frame.eval_var_shadow_cells.is_empty()
        && frame.eval_var_shadows.is_empty()
        && matches!(
            frame.captured_bindings.get(slot),
            None | Some(CapturedBinding::Cell(_))
        )
    {
        let v = match frame.captured_bindings.get(slot) {
            Some(CapturedBinding::Cell(cell)) => cell.borrow().clone(),
            _ => frame
                .upvalues
                .get(slot)
                .map(|cell| cell.borrow().clone())
                .unwrap_or(Value::Undefined),
        };
        if frame.upvalue_names.get(slot).is_some() {
            frame.last_local_hint = Some((1 << 31) | slot as u32);
            frame.last_property_lookup = None;
        }
        if let Value::Symbol(ref s) = v {
            if std::rc::Rc::ptr_eq(s, &rt.tdz_sentinel) {
                let nm = frame
                    .upvalue_names
                    .get(slot)
                    .map(|d| d.name.clone())
                    .unwrap_or_else(|| format!("<upvalue${}>", slot));
                return Err(RuntimeError::ReferenceError(format!(
                    "Cannot access '{}' before initialization",
                    nm
                )));
            }
            if std::rc::Rc::ptr_eq(s, &rt.eval_deleted_sentinel) {
                let nm = frame
                    .upvalue_names
                    .get(slot)
                    .map(|d| Runtime::direct_eval_binding_name(&d.name))
                    .unwrap_or_else(|| format!("<upvalue${}>", slot));
                if rt.global_has_own_property(&nm) {
                    frame.push(rt.global_get(&nm));
                    return Ok(true);
                }
                return Err(RuntimeError::ReferenceError(format!(
                    "{} is not defined",
                    nm
                )));
            }
        }
        frame.push(v);
        return Ok(true);
    }
    let upname = frame.upvalue_names.get(slot).map(|d| d.name.clone());
    let binding_name = upname
        .as_ref()
        .map(|name| Runtime::direct_eval_binding_name(name));
    let shadow_cell = binding_name
        .as_ref()
        .and_then(|name| frame.eval_var_shadow_cells.get(name).cloned());
    let shadow = binding_name
        .as_ref()
        .and_then(|name| frame.eval_var_shadows.get(name).cloned());
    let v = if let Some(cell) = shadow_cell {
        let shadow = cell.borrow().clone();
        if !rt.is_eval_deleted_value(&shadow) {
            shadow
        } else if let Some(name) = binding_name.as_ref() {
            if rt.global_has_own_property(name) {
                rt.global_get(name)
            } else {
                return Err(RuntimeError::ReferenceError(format!(
                    "{} is not defined",
                    name
                )));
            }
        } else {
            shadow
        }
    } else if let Some(v) = shadow {
        v
    } else {
        match frame.captured_bindings.get(slot) {
            Some(CapturedBinding::GlobalObject { name }) => {
                if rt.global_has_own_property(name) {
                    rt.global_get(name)
                } else {
                    return Err(RuntimeError::ReferenceError(format!(
                        "{} is not defined",
                        name
                    )));
                }
            }
            Some(CapturedBinding::ScriptGlobalVar { name }) => {
                if rt.global_has_own_property(name) {
                    rt.global_get(name)
                } else {
                    frame
                        .upvalues
                        .get(slot)
                        .map(|cell| cell.borrow().clone())
                        .unwrap_or(Value::Undefined)
                }
            }
            Some(CapturedBinding::EvalVarShadow { name, cell }) => {
                let shadow = cell.borrow().clone();
                if !rt.is_eval_deleted_value(&shadow) {
                    shadow
                } else if rt.global_has_own_property(name) {
                    rt.global_get(name)
                } else {
                    return Err(RuntimeError::ReferenceError(format!(
                        "{} is not defined",
                        name
                    )));
                }
            }
            Some(CapturedBinding::ImmutableSelfName { cell, .. }) => cell.borrow().clone(),
            Some(CapturedBinding::Cell(cell)) => cell.borrow().clone(),
            None => frame
                .upvalues
                .get(slot)
                .map(|cell| cell.borrow().clone())
                .unwrap_or(Value::Undefined),
        }
    };
    if upname.is_some() {
        frame.last_local_hint = Some((1 << 31) | slot as u32);
        frame.last_property_lookup = None;
    }
    if lejit_upvalue_read_trace_enabled() {
        static TRACE_COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let count = TRACE_COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        if count <= 256 || count.is_power_of_two() {
            let name = frame
                .upvalue_names
                .get(slot)
                .map(|desc| desc.name.as_str())
                .unwrap_or("<unnamed>");
            let (source, cell_ptr) = match frame.captured_bindings.get(slot) {
                Some(CapturedBinding::Cell(cell)) => {
                    ("binding-cell", std::rc::Rc::as_ptr(cell) as usize)
                }
                Some(CapturedBinding::EvalVarShadow { cell, .. }) => {
                    ("eval-var-shadow", std::rc::Rc::as_ptr(cell) as usize)
                }
                Some(CapturedBinding::ImmutableSelfName { cell, .. }) => {
                    ("immutable-self", std::rc::Rc::as_ptr(cell) as usize)
                }
                Some(CapturedBinding::GlobalObject { .. }) => ("global-object", 0),
                Some(CapturedBinding::ScriptGlobalVar { .. }) => ("script-global-var", 0),
                None => frame
                    .upvalues
                    .get(slot)
                    .map(|cell| ("upvalue-cell", std::rc::Rc::as_ptr(cell) as usize))
                    .unwrap_or(("missing-cell", 0)),
            };
            let value = describe_value_for_diag(rt, &v);
            trace_lejit_upvalue_read(count, slot, name, source, cell_ptr, &value);
        }
    }

    if let Value::Symbol(ref s) = v {
        if std::rc::Rc::ptr_eq(s, &rt.tdz_sentinel) {
            let nm = upname.unwrap_or_else(|| format!("<upvalue${}>", slot));
            return Err(RuntimeError::ReferenceError(format!(
                "Cannot access '{}' before initialization",
                nm
            )));
        }
        if std::rc::Rc::ptr_eq(s, &rt.eval_deleted_sentinel) {
            let nm = upname
                .map(|n| Runtime::direct_eval_binding_name(&n))
                .unwrap_or_else(|| format!("<upvalue${}>", slot));
            if rt.global_has_own_property(&nm) {
                frame.push(rt.global_get(&nm));
                return Ok(true);
            }
            return Err(RuntimeError::ReferenceError(format!(
                "{} is not defined",
                nm
            )));
        }
    }
    frame.push(v);
    Ok(false)
}

pub(super) fn execute_dispatch_storeupvalue_op(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
) -> Result<bool, RuntimeError> {
    let slot = decode_u16(&frame.bytecode, frame.pc) as usize;
    frame.pc += 2;
    let v = frame.pop()?;
    if lejit_upvalue_write_trace_enabled() {
        static TRACE_COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let count = TRACE_COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        if count <= 256 || count.is_power_of_two() {
            let name = frame
                .upvalue_names
                .get(slot)
                .map(|desc| desc.name.as_str())
                .unwrap_or("<unnamed>");
            let cell_ptr = frame
                .upvalues
                .get(slot)
                .map(|cell| std::rc::Rc::as_ptr(cell) as usize)
                .unwrap_or(0);
            let value = describe_value_for_diag(rt, &v);
            trace_lejit_upvalue_write("StoreUpvalue", count, slot, name, cell_ptr, &value);
        }
    }
    if !frame.eval_var_env_is_global
        && frame.eval_var_shadow_cells.is_empty()
        && frame.eval_var_shadows.is_empty()
        && matches!(
            frame.captured_bindings.get(slot),
            None | Some(CapturedBinding::Cell(_))
        )
    {
        if let Some(cell) = frame.upvalues.get(slot) {
            let prev = cell.borrow().clone();
            if let Value::Symbol(ref s) = prev {
                if std::rc::Rc::ptr_eq(s, &rt.tdz_sentinel) {
                    let nm = frame
                        .upvalue_names
                        .get(slot)
                        .map(|d| d.name.clone())
                        .unwrap_or_else(|| format!("<upvalue${}>", slot));
                    return Err(RuntimeError::ReferenceError(format!(
                        "Cannot access '{}' before initialization",
                        nm
                    )));
                }
            }
            rt.remember_upvalue_cell_write(cell, &v);
            *cell.borrow_mut() = v.clone();
            if frame.eval_global_var_deletable {
                if let Some(desc) = frame.upvalue_names.get(slot) {
                    let name = Runtime::direct_eval_binding_name(&desc.name);
                    if rt.global_has_own_property(&name) {
                        rt.mirror_eval_global_var(&name, v);
                    }
                }
            }
        } else {
            while frame.upvalues.len() <= slot {
                frame.upvalues.push(new_upvalue_cell(Value::Undefined));
            }
            *frame.upvalues[slot].borrow_mut() = v;
        }
        return Ok(true);
    }
    let shadow_name = frame
        .upvalue_names
        .get(slot)
        .map(|d| Runtime::direct_eval_binding_name(&d.name))
        .filter(|name| {
            frame.eval_var_shadow_cells.contains_key(name)
                || frame.eval_var_shadows.contains_key(name)
        });
    if let Some(name) = shadow_name {
        if let Some(cell) = frame.eval_var_shadow_cells.get(&name) {
            let previous = cell.borrow().clone();
            if rt.is_eval_deleted_value(&previous) {
                if rt.global_has_own_property(&name) {
                    let gt = rt
                        .global_object
                        .expect("global_object eager-allocated in Runtime::new");
                    rt.object_set(gt, name, v);
                } else {
                    rt.define_sloppy_assignment_global(&name, v);
                }
            } else {
                *cell.borrow_mut() = v;
            }
        } else {
            frame.eval_var_shadows.insert(name, v);
        }
        return Ok(true);
    }
    if let Some(name) = match frame.captured_bindings.get(slot).cloned() {
        Some(CapturedBinding::GlobalObject { name })
        | Some(CapturedBinding::ScriptGlobalVar { name }) => Some(name),
        _ => None,
    } {
        if let Some(cell) = frame.upvalues.get(slot) {
            *cell.borrow_mut() = v.clone();
        }
        if rt.global_has_own_property(&name) {
            let gt = rt
                .global_object
                .expect("global_object eager-allocated in Runtime::new");
            rt.object_set(gt, name, v);
        } else {
            rt.define_sloppy_assignment_global(&name, v);
        }
        return Ok(true);
    }
    if let Some(CapturedBinding::EvalVarShadow { name, cell }) =
        frame.captured_bindings.get(slot).cloned()
    {
        let previous = cell.borrow().clone();
        if rt.is_eval_deleted_value(&previous) {
            if rt.global_has_own_property(&name) {
                let gt = rt
                    .global_object
                    .expect("global_object eager-allocated in Runtime::new");
                rt.object_set(gt, name, v);
            } else {
                rt.define_sloppy_assignment_global(&name, v);
            }
        } else {
            *cell.borrow_mut() = v;
        }
        return Ok(true);
    }
    if let Some(CapturedBinding::ImmutableSelfName { name, .. }) =
        frame.captured_bindings.get(slot).cloned()
    {
        Runtime::store_immutable_self_name(frame.strict, &name, v)?;
        return Ok(true);
    }
    if let Some(cell) = frame.upvalues.get(slot) {

        let prev = cell.borrow().clone();
        if let Value::Symbol(ref s) = prev {
            if std::rc::Rc::ptr_eq(s, &rt.tdz_sentinel) {
                let nm = frame
                    .upvalue_names
                    .get(slot)
                    .map(|d| d.name.clone())
                    .unwrap_or_else(|| format!("<upvalue${}>", slot));
                return Err(RuntimeError::ReferenceError(format!(
                    "Cannot access '{}' before initialization",
                    nm
                )));
            }
        }
        rt.remember_upvalue_cell_write(cell, &v);
        *cell.borrow_mut() = v.clone();
    } else {
        while frame.upvalues.len() <= slot {
            frame.upvalues.push(new_upvalue_cell(Value::Undefined));
        }
        *frame.upvalues[slot].borrow_mut() = v.clone();
    }
    if let Some(desc) = frame.upvalue_names.get(slot) {
        let name = Runtime::direct_eval_binding_name(&desc.name);
        if (frame.eval_var_env_is_global || frame.eval_global_var_deletable)
            && rt.global_has_own_property(&name)
        {
            if !frame.eval_global_var_deletable {
                rt.record_global_var_name(&name);
            }
            rt.mirror_eval_global_var(&name, v);
        }
    }
    Ok(false)
}

pub(super) fn execute_dispatch_storeupvalue_raw_op(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
) -> Result<bool, RuntimeError> {
    let slot = decode_u16(&frame.bytecode, frame.pc) as usize;
    frame.pc += 2;
    let v = frame.pop()?;
    if lejit_upvalue_write_trace_enabled() {
        static TRACE_COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let count = TRACE_COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        if count <= 256 || count.is_power_of_two() {
            let name = frame
                .upvalue_names
                .get(slot)
                .map(|desc| desc.name.as_str())
                .unwrap_or("<unnamed>");
            let cell_ptr = frame
                .upvalues
                .get(slot)
                .map(|cell| std::rc::Rc::as_ptr(cell) as usize)
                .unwrap_or(0);
            let value = describe_value_for_diag(rt, &v);
            trace_lejit_upvalue_write("StoreUpvalueRaw", count, slot, name, cell_ptr, &value);
        }
    }
    if let Some(name) = match frame.captured_bindings.get(slot).cloned() {
        Some(CapturedBinding::GlobalObject { name })
        | Some(CapturedBinding::ScriptGlobalVar { name }) => Some(name),
        _ => None,
    } {
        if let Some(cell) = frame.upvalues.get(slot) {
            rt.remember_upvalue_cell_write(cell, &v);
            *cell.borrow_mut() = v.clone();
        }
        if rt.global_has_own_property(&name) {
            let gt = rt
                .global_object
                .expect("global_object eager-allocated in Runtime::new");
            rt.object_set(gt, name, v);
        } else {
            rt.define_sloppy_assignment_global(&name, v);
        }
        return Ok(true);
    }
    if let Some(CapturedBinding::EvalVarShadow { name, cell }) =
        frame.captured_bindings.get(slot).cloned()
    {
        let previous = cell.borrow().clone();
        if rt.is_eval_deleted_value(&previous) {
            if rt.global_has_own_property(&name) {
                let gt = rt
                    .global_object
                    .expect("global_object eager-allocated in Runtime::new");
                rt.object_set(gt, name, v);
            } else {
                rt.define_sloppy_assignment_global(&name, v);
            }
        } else {
            *cell.borrow_mut() = v;
        }
        return Ok(true);
    }
    if let Some(CapturedBinding::ImmutableSelfName { name, .. }) =
        frame.captured_bindings.get(slot).cloned()
    {
        Runtime::store_immutable_self_name(frame.strict, &name, v)?;
        return Ok(true);
    }
    if let Some(cell) = frame.upvalues.get(slot) {
        let prev = cell.borrow().clone();
        if let Value::Symbol(ref s) = prev {
            if std::rc::Rc::ptr_eq(s, &rt.tdz_sentinel) {
                let nm = frame
                    .upvalue_names
                    .get(slot)
                    .map(|d| d.name.clone())
                    .unwrap_or_else(|| format!("<upvalue${}>", slot));
                return Err(RuntimeError::ReferenceError(format!(
                    "Cannot access '{}' before initialization",
                    nm
                )));
            }
        }
        rt.remember_upvalue_cell_write(cell, &v);
        *cell.borrow_mut() = v.clone();
    } else {
        while frame.upvalues.len() <= slot {
            frame.upvalues.push(new_upvalue_cell(Value::Undefined));
        }
        *frame.upvalues[slot].borrow_mut() = v.clone();
    }
    if let Some(desc) = frame.upvalue_names.get(slot) {
        let name = Runtime::direct_eval_binding_name(&desc.name);
        if (frame.eval_var_env_is_global || frame.eval_global_var_deletable)
            && rt.global_has_own_property(&name)
        {
            if !frame.eval_global_var_deletable {
                rt.record_global_var_name(&name);
            }
            rt.mirror_eval_global_var(&name, v);
        }
    }
    Ok(false)
}
