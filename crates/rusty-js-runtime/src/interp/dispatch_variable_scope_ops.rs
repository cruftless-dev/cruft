use super::lejit_env::{
    lejit_acorn_site564_cursor_writeback_witness_enabled,
    lejit_loadlocal_object_payload_classifier_enabled, toplevel_var_pure_local_enabled,
};
use super::lejit_osr_invoke_telemetry::trace_site564_cursor_storelocal;
use super::runtime_env::runtime_env_truthy;
use super::runtime_profiles::{
    loadlocal_frame_profile_enabled, loadlocal_frame_profile_key, record_loadlocal_frame_profile,
};
use super::{
    describe_value_for_diag, trace_site564_cursor_denormal_loadlocal_fast,
    trace_site564_cursor_denormal_loadlocal_slow, CapturedBinding, Frame, Runtime, RuntimeError,
    UndefinedOrigin,
};
use crate::value::{InternalKind, Value};
use rusty_js_bytecode::op::decode_u16;

fn loadlocal_diagnostics_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        loadlocal_frame_profile_enabled()
            || lejit_acorn_site564_cursor_writeback_witness_enabled()
            || lejit_loadlocal_object_payload_classifier_enabled()
    })
}

pub(super) fn execute_dispatch_deletelocal_op(rt: &mut Runtime, frame: &mut Frame<'_>) {
    let slot = decode_u16(&frame.bytecode, frame.pc) as usize;
    frame.pc += 2;
    if let Some(Some(CapturedBinding::EvalVarShadow { cell, .. })) =
        frame.local_captured_bindings.get(slot)
    {
        *cell.borrow_mut() = Value::Symbol(std::rc::Rc::clone(&rt.eval_deleted_sentinel));
        frame.push(Value::Boolean(true));
        return;
    }
    if let Some(desc) = frame.locals_names.get(slot) {
        let name = Runtime::direct_eval_binding_name(&desc.name);
        if let Some(cell) = frame.eval_var_shadow_cells.get(&name) {
            *cell.borrow_mut() = Value::Symbol(std::rc::Rc::clone(&rt.eval_deleted_sentinel));
            frame.push(Value::Boolean(true));
            return;
        }
    }
    frame.write_local(
        slot,
        Value::Symbol(std::rc::Rc::clone(&rt.eval_deleted_sentinel)),
    );
    frame.push(Value::Boolean(true));
}

pub(super) fn execute_dispatch_loadlocal_op(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
) -> Result<(), RuntimeError> {
    let site_pc = frame.pc - 1;
    let slot = decode_u16(&frame.bytecode, frame.pc) as usize;
    frame.pc += 2;
    let v = execute_dispatch_loadlocal_value(rt, frame, site_pc, slot)?;
    frame.push(v);
    Ok(())
}

pub(super) fn execute_dispatch_loadlocal_value(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
    site_pc: usize,
    slot: usize,
) -> Result<Value, RuntimeError> {
    if frame.catch_param_names.is_empty()
        && !frame.eval_var_env_is_global
        && frame
            .local_cells
            .get(slot)
            .is_none_or(|cell| cell.is_none())
        && frame
            .local_captured_bindings
            .get(slot)
            .is_none_or(|binding| binding.is_none())
    {
        let v = frame.locals.get(slot).cloned().unwrap_or(Value::Undefined);
        frame.last_local_hint = Some(slot as u32);
        frame.last_property_lookup = None;
        if let Value::Symbol(ref s) = v {
            if std::rc::Rc::ptr_eq(s, &rt.tdz_sentinel) {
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
            if std::rc::Rc::ptr_eq(s, &rt.eval_deleted_sentinel) {
                let lname = frame
                    .locals_names
                    .get(slot)
                    .map(|d| Runtime::direct_eval_binding_name(&d.name))
                    .unwrap_or_else(|| format!("<local${}>", slot));
                return Err(RuntimeError::ReferenceError(format!(
                    "{} is not defined",
                    lname
                )));
            }
        }
        if loadlocal_diagnostics_enabled() {
            if loadlocal_frame_profile_enabled() {
                record_loadlocal_frame_profile(
                    loadlocal_frame_profile_key(rt, frame),
                    slot as u16,
                    &v,
                );
            }
            if lejit_acorn_site564_cursor_writeback_witness_enabled()
                && matches!(
                        v,
                        Value::Number(n) if n != 0.0 && n.abs() < 1.0e-300
                )
            {
                trace_site564_cursor_denormal_loadlocal_fast(
                    frame.pc,
                    site_pc,
                    slot,
                    &describe_value_for_diag(rt, &v),
                    frame.operand_stack.len(),
                    frame.locals.len(),
                    frame.source_url,
                );
            }
            rt.trace_loadlocal_object_payload_classifier(frame, slot, &v);
        }
        return Ok(v);
    }
    let mut v = frame.read_local(slot);

    if !frame.catch_param_names.is_empty() {
        if let Some(desc) = frame.locals_names.get(slot) {
            let name = Runtime::direct_eval_binding_name(&desc.name);
            if frame
                .catch_param_names
                .iter()
                .any(|n| Runtime::direct_eval_binding_name(n) == name)
            {
                if let Some(cell) = frame.eval_var_shadow_cells.get(&name) {
                    let shadow = cell.borrow().clone();
                    if !rt.is_eval_deleted_value(&shadow) {
                        v = shadow;
                    } else if rt.global_has_own_property(&name) {
                        v = rt.global_get(&name);
                    } else {
                        return Err(RuntimeError::ReferenceError(format!(
                            "{} is not defined",
                            name
                        )));
                    }
                }
            }
        }
    }
    if let Some(Some(CapturedBinding::EvalVarShadow { name, cell })) =
        frame.local_captured_bindings.get(slot)
    {
        let shadow = cell.borrow().clone();
        if !rt.is_eval_deleted_value(&shadow) {
            v = shadow;
        } else if rt.global_has_own_property(name) {
            v = rt.global_get(name);
        } else {
            return Err(RuntimeError::ReferenceError(format!(
                "{} is not defined",
                name
            )));
        }
    }
    if frame.eval_var_env_is_global
        && matches!(v, Value::Undefined)
        && !matches!(frame.local_cells.get(slot), Some(Some(_)))
    {
        if let Some(desc) = frame.locals_names.get(slot) {
            if desc.depth == 0 && matches!(desc.kind, rusty_js_ast::VariableKind::Var) {
                let name = Runtime::direct_eval_binding_name(&desc.name);

                if let Some(value) = rt.global_object_get_binding(&name)? {
                    v = value;
                }
            }
        }
    }

    frame.last_local_hint = Some(slot as u32);
    frame.last_property_lookup = None;

    if matches!(v, Value::Undefined) {
        if let Some(Some(o)) = frame.slot_origins.get(slot) {
            rt.pending_undefined_origin = Some(o.clone());
        }
    }

    if let Value::Symbol(ref s) = v {
        if std::rc::Rc::ptr_eq(s, &rt.tdz_sentinel) {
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
        if std::rc::Rc::ptr_eq(s, &rt.eval_deleted_sentinel) {
            let lname = frame
                .locals_names
                .get(slot)
                .map(|d| Runtime::direct_eval_binding_name(&d.name))
                .unwrap_or_else(|| format!("<local${}>", slot));
            return Err(RuntimeError::ReferenceError(format!(
                "{} is not defined",
                lname
            )));
        }
    }
    if loadlocal_diagnostics_enabled() {
        if loadlocal_frame_profile_enabled() {
            record_loadlocal_frame_profile(loadlocal_frame_profile_key(rt, frame), slot as u16, &v);
        }
        if lejit_acorn_site564_cursor_writeback_witness_enabled()
            && matches!(
                v,
                Value::Number(n) if n != 0.0 && n.abs() < 1.0e-300
            )
        {
            let plain_local = frame
                .locals
                .get(slot)
                .map(|value| describe_value_for_diag(rt, value))
                .unwrap_or_else(|| "<missing>".to_string());
            let local_cell = frame
                .local_cells
                .get(slot)
                .and_then(|cell| cell.as_ref())
                .map(|cell| describe_value_for_diag(rt, &cell.borrow()))
                .unwrap_or_else(|| "<none>".to_string());
            let captured_binding = frame
                .local_captured_bindings
                .get(slot)
                .and_then(|binding| binding.as_ref())
                .map(|binding| match binding {
                    CapturedBinding::Cell(cell) => {
                        format!("cell:{}", describe_value_for_diag(rt, &cell.borrow()))
                    }
                    CapturedBinding::GlobalObject { name, .. } => {
                        format!("global-object:{name}")
                    }
                    CapturedBinding::ScriptGlobalVar { name, .. } => {
                        format!("script-global-var:{name}")
                    }
                    CapturedBinding::EvalVarShadow { name, cell } => {
                        format!(
                            "eval-var-shadow:{name}:{}",
                            describe_value_for_diag(rt, &cell.borrow())
                        )
                    }
                    CapturedBinding::ImmutableSelfName { name, cell } => {
                        format!(
                            "immutable-self-name:{name}:{}",
                            describe_value_for_diag(rt, &cell.borrow())
                        )
                    }
                })
                .unwrap_or_else(|| "<none>".to_string());
            trace_site564_cursor_denormal_loadlocal_slow(
                frame.pc,
                site_pc,
                slot,
                &describe_value_for_diag(rt, &v),
                &plain_local,
                &local_cell,
                &captured_binding,
                frame.eval_var_env_is_global,
                frame.operand_stack.len(),
                frame.locals.len(),
                frame.source_url,
            );
        }
        rt.trace_loadlocal_object_payload_classifier(frame, slot, &v);
    }
    Ok(v)
}

pub(super) fn execute_dispatch_definelocal_op(frame: &mut Frame<'_>) {
    let slot = decode_u16(&frame.bytecode, frame.pc) as usize;
    frame.pc += 2;
    while frame.locals.len() <= slot {
        frame.locals.push(Value::Undefined);
    }
}

pub(super) fn execute_dispatch_storelocal_hoisted_func_op(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
) -> Result<(), RuntimeError> {

    let slot = decode_u16(&frame.bytecode, frame.pc) as usize;
    frame.pc += 2;
    let v = frame.pop()?;
    let existing = frame.read_local(slot);
    let mut updated_in_place = false;
    if let (Value::Object(hid), Value::Object(vid)) = (&existing, &v) {

        if matches!(rt.obj(*hid).internal_kind, InternalKind::Closure(_))
            && matches!(rt.obj(*vid).internal_kind, InternalKind::Closure(_))
        {
            let (fresh_proto, fresh_upvalues, fresh_captured_bindings) =
                if let InternalKind::Closure(c) = &rt.obj(*vid).internal_kind {
                    (
                        c.proto.clone(),
                        c.upvalues.clone(),
                        c.captured_bindings.clone(),
                    )
                } else {
                    unreachable!("closure identity update requires a closure source")
                };
            if let InternalKind::Closure(hc) = &mut rt.obj_mut(*hid).internal_kind {
                hc.proto = fresh_proto;
                hc.upvalues = fresh_upvalues;
                hc.captured_bindings = fresh_captured_bindings;
            }
            updated_in_place = true;
        }
    }
    if !updated_in_place {
        frame.write_local(slot, v);
    }
    Ok(())
}

pub(super) fn execute_dispatch_storelocal_op(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
    inbound_undef_origin: Option<UndefinedOrigin>,
) -> Result<(), RuntimeError> {
    let site_pc = frame.pc - 1;
    let slot = decode_u16(&frame.bytecode, frame.pc) as usize;
    frame.pc += 2;
    let v = frame.pop()?;
    execute_dispatch_storelocal_value(rt, frame, site_pc, slot, v, inbound_undef_origin)
}

pub(super) fn execute_dispatch_update_local_no_result_op(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
    increment: bool,
    inbound_undef_origin: Option<UndefinedOrigin>,
) -> Result<(), RuntimeError> {
    let site_pc = frame.pc - 1;
    let slot = decode_u16(&frame.bytecode, frame.pc) as usize;
    frame.pc += 2;
    let no_catch_params = frame.catch_param_names.is_empty();
    let no_eval_global = !frame.eval_var_env_is_global;
    let no_local_cell = frame
        .local_cells
        .get(slot)
        .is_none_or(|cell| cell.is_none());
    let no_captured_binding = frame
        .local_captured_bindings
        .get(slot)
        .is_none_or(|binding| binding.is_none());
    if no_catch_params && no_eval_global && no_local_cell && no_captured_binding {
        if let Some(Value::Number(n)) = frame.locals.get(slot).cloned() {
            let v = Value::Number(if increment { n + 1.0 } else { n - 1.0 });
            Runtime::set_slot_origin(frame, slot, inbound_undef_origin);
            frame.write_local(slot, v);
            record_update_local_numeric_fast_profile("hit", site_pc, slot);
            return Ok(());
        }
    }
    if update_local_numeric_fast_profile_enabled() {
        let reason = if !no_catch_params {
            "catch"
        } else if !no_eval_global {
            "eval-global"
        } else if !no_local_cell {
            "local-cell"
        } else if !no_captured_binding {
            "captured-binding"
        } else {
            "not-number"
        };
        record_update_local_numeric_fast_profile(reason, site_pc, slot);
    }
    let raw = execute_dispatch_loadlocal_value(rt, frame, site_pc, slot)?;
    let numeric = rt.to_numeric_primitive_for_operator(&raw)?;
    let v = if let Value::BigInt(b) = &numeric {
        let one = crate::bigint::JsBigInt::one();
        if increment {
            Value::BigInt(std::rc::Rc::new(b.add(&one)))
        } else {
            Value::BigInt(std::rc::Rc::new(b.sub(&one)))
        }
    } else {
        let n = crate::abstract_ops::to_number(&numeric);
        Value::Number(if increment { n + 1.0 } else { n - 1.0 })
    };
    execute_dispatch_storelocal_value(rt, frame, site_pc, slot, v, inbound_undef_origin)
}

fn update_local_numeric_fast_profile_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| runtime_env_truthy("CRUFT_UPDATE_LOCAL_NUMERIC_FAST_PROFILE"))
}

fn record_update_local_numeric_fast_profile(reason: &'static str, site_pc: usize, slot: usize) {
    if !update_local_numeric_fast_profile_enabled() {
        return;
    }
    static ROWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static PROFILE: std::sync::OnceLock<
        std::sync::Mutex<std::collections::BTreeMap<(&'static str, usize, usize), u64>>,
    > = std::sync::OnceLock::new();
    let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    if let Ok(mut profile) = PROFILE
        .get_or_init(|| std::sync::Mutex::new(std::collections::BTreeMap::new()))
        .lock()
    {
        *profile.entry((reason, site_pc, slot)).or_default() += 1;
        if row <= 16 || row.is_power_of_two() {
            let mut entries = profile
                .iter()
                .map(|(&(reason, site_pc, slot), &count)| (count, reason, site_pc, slot))
                .collect::<Vec<_>>();
            entries.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(b.1)));
            let summary = entries
                .into_iter()
                .take(12)
                .map(|(count, reason, site_pc, slot)| {
                    format!("{reason}@pc{site_pc}:slot{slot}={count}")
                })
                .collect::<Vec<_>>()
                .join(" ");
            eprintln!("[update-local-numeric-fast-profile] rows={row} {summary}");
        }
    }
}

pub(super) fn execute_dispatch_storelocal_value(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
    site_pc: usize,
    slot: usize,
    v: Value,
    inbound_undef_origin: Option<UndefinedOrigin>,
) -> Result<(), RuntimeError> {
    if lejit_acorn_site564_cursor_writeback_witness_enabled()
        && (matches!(
            v,
            Value::Number(n) if n != 0.0 && n.abs() < 1.0e-300
        ) || matches!(slot, 4 | 6))
    {
        trace_site564_cursor_storelocal(
            frame.pc,
            site_pc,
            slot,
            &describe_value_for_diag(rt, &v),
            frame.operand_stack.len(),
            frame.locals.len(),
            frame.source_url,
        );
    }

    if !frame.catch_param_names.is_empty() {
        if let Some(desc) = frame.locals_names.get(slot) {
            let name = Runtime::direct_eval_binding_name(&desc.name);
            if frame
                .catch_param_names
                .iter()
                .any(|n| Runtime::direct_eval_binding_name(n) == name)
            {
                if let Some(cell) = frame.eval_var_shadow_cells.get(&name).cloned() {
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
                    return Ok(());
                }
            }
        }
    }
    if let Some(Some(CapturedBinding::EvalVarShadow { name, cell })) =
        frame.local_captured_bindings.get(slot).cloned()
    {
        let previous = cell.borrow().clone();
        if rt.is_eval_deleted_value(&previous) {
            if frame
                .locals_names
                .get(slot)
                .is_some_and(|desc| Runtime::direct_eval_binding_name(&desc.name) == name)
            {
                *cell.borrow_mut() = v;
            } else if rt.global_has_own_property(&name) {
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
        return Ok(());
    }
    if let Some(Some(CapturedBinding::ImmutableSelfName { name, .. })) =
        frame.local_captured_bindings.get(slot).cloned()
    {
        Runtime::store_immutable_self_name(frame.strict, &name, v)?;
        return Ok(());
    }

    let prev = frame.read_local(slot);
    if let Value::Symbol(ref s) = prev {
        if std::rc::Rc::ptr_eq(s, &rt.tdz_sentinel) {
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
    if frame.eval_var_env_is_global || frame.eval_global_var_deletable {
        if let Some(desc) = frame.locals_names.get(slot) {
            if desc.pure_local_no_mirror
                && toplevel_var_pure_local_enabled()
                && !rt.global_has_own_property(&desc.name)
            {

            } else if desc.depth == 0
                && matches!(desc.kind, rusty_js_ast::VariableKind::Var)
                && (!frame.eval_global_var_deletable || !frame.strict)
                && (!frame.eval_global_var_deletable || rt.global_has_own_property(&desc.name))
            {
                if !frame.eval_global_var_deletable {
                    rt.record_global_var_name(&desc.name);
                }
                rt.mirror_eval_global_var(&desc.name, v.clone());
            } else if desc.top_level_lexical {
                let gname = Runtime::direct_eval_binding_name(&desc.name);
                if let std::collections::hash_map::Entry::Occupied(mut entry) =
                    rt.global_lexical_bindings.entry(gname)
                {
                    entry.insert(v.clone());
                }
            }
        }
    }
    Runtime::set_slot_origin(frame, slot, inbound_undef_origin);
    frame.write_local(slot, v);
    Ok(())
}

pub(super) fn execute_dispatch_initlocal_op(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
    inbound_undef_origin: Option<UndefinedOrigin>,
) -> Result<bool, RuntimeError> {

    let slot = decode_u16(&frame.bytecode, frame.pc) as usize;
    frame.pc += 2;
    let v = frame.pop()?;
    execute_dispatch_initlocal_value(rt, frame, slot, v, inbound_undef_origin)
}

pub(super) fn execute_dispatch_initlocal_value(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
    slot: usize,
    v: Value,
    inbound_undef_origin: Option<UndefinedOrigin>,
) -> Result<bool, RuntimeError> {
    let prev = frame.read_local(slot);
    if matches!(v, Value::Undefined) {
        if let Value::Symbol(ref s) = prev {
            if std::rc::Rc::ptr_eq(s, &rt.eval_deleted_sentinel) {
                return Ok(true);
            }
        }
    }
    if frame.eval_var_env_is_global {
        if let Some(desc) = frame.locals_names.get(slot) {
            if desc.pure_local_no_mirror
                && toplevel_var_pure_local_enabled()
                && !rt.global_has_own_property(&desc.name)
            {

            } else if desc.depth == 0
                && matches!(desc.kind, rusty_js_ast::VariableKind::Var)
                && (!frame.eval_global_var_deletable || !frame.strict)
            {
                if !frame.eval_global_var_deletable {
                    rt.record_global_var_name(&desc.name);
                }
                if !frame.eval_global_var_deletable || !matches!(v, Value::Undefined) {
                    rt.mirror_eval_global_var(&desc.name, v.clone());
                }
            } else if desc.top_level_lexical {
                let gname = Runtime::direct_eval_binding_name(&desc.name);
                if let std::collections::hash_map::Entry::Occupied(mut entry) =
                    rt.global_lexical_bindings.entry(gname)
                {
                    entry.insert(v.clone());
                }
            }
        }
    }
    Runtime::set_slot_origin(frame, slot, inbound_undef_origin);
    frame.write_local(slot, v);
    Ok(false)
}

pub(super) fn execute_dispatch_resetlocalcell_op(frame: &mut Frame<'_>) {

    let slot = decode_u16(&frame.bytecode, frame.pc) as usize;
    frame.pc += 2;
    if slot < frame.local_cells.len() {
        frame.local_cells[slot] = None;
    }
}
