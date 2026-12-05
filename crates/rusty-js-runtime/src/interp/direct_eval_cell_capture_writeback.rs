use super::{Frame, Runtime};
use crate::value::{PropertyDescriptor, PropertyKey, UpvalueCell, Value};
use std::collections::{HashMap, HashSet};

pub(super) struct SharedCellWritebackPreparation {
    pub(super) shared_cells: Vec<(String, UpvalueCell)>,
    pub(super) function_shadow_global_snapshots: HashMap<String, Option<PropertyDescriptor>>,
}

pub(super) fn prepare_shared_cell_writeback(
    rt: &Runtime,
    caller: &Frame<'_>,
    global_backed_shared_eval_cells: &HashSet<String>,
) -> SharedCellWritebackPreparation {

    let shared_cells = rt.direct_eval_pending.outer_local_cells.clone();
    let function_shadow_global_snapshots = if caller.eval_var_env_is_global {
        HashMap::new()
    } else {
        shared_cells
            .iter()
            .filter(|(name, _)| !global_backed_shared_eval_cells.contains(name))
            .filter_map(|(name, _)| {
                rt.global_object.map(|gt| {
                    (
                        name.clone(),
                        rt.obj(gt)
                            .properties
                            .get(&PropertyKey::String(name.clone()))
                            .cloned(),
                    )
                })
            })
            .filter(|(_, desc)| desc.is_some())
            .collect()
    };

    SharedCellWritebackPreparation {
        shared_cells,
        function_shadow_global_snapshots,
    }
}

pub(super) fn commit_shared_cell_global_writeback(
    rt: &mut Runtime,
    caller: &Frame<'_>,
    shared_cells: &[(String, UpvalueCell)],
    global_backed_shared_eval_cells: &HashSet<String>,
    cell_writeback_seeds: &HashMap<String, Value>,
) {

    for (name, cell) in shared_cells {
        if !caller.eval_var_env_is_global && !global_backed_shared_eval_cells.contains(name) {
            continue;
        }
        let value = cell.borrow().clone();

        if cell_writeback_seeds
            .get(name)
            .map_or(true, |seed| !crate::abstract_ops::same_value(seed, &value))
        {
            rt.mirror_eval_global_var(name, value);
        }
    }
}

pub(super) fn restore_function_shadow_globals(
    rt: &mut Runtime,
    caller: &Frame<'_>,
    shared_cells: &[(String, UpvalueCell)],
    global_backed_shared_eval_cells: &HashSet<String>,
    function_shadow_global_snapshots: &HashMap<String, Option<PropertyDescriptor>>,
) {
    let Some(gt) = rt.global_object else {
        return;
    };
    for (name, cell) in shared_cells {
        if caller.eval_var_env_is_global || global_backed_shared_eval_cells.contains(name) {
            continue;
        }
        let Some(Some(old_desc)) = function_shadow_global_snapshots.get(name) else {
            continue;
        };
        let value = cell.borrow().clone();
        if crate::abstract_ops::same_value(&old_desc.value, &value) {
            continue;
        }
        if rt.obj(gt).has_own_str(name) {
            let current = rt.object_get(gt, name);
            if crate::abstract_ops::same_value(&current, &value) {
                rt.obj_mut(gt)
                    .dict_mut()
                    .insert(PropertyKey::String(name.clone()), old_desc.clone());
            }
        }
    }
}

pub(super) fn resync_global_var_env_locals(rt: &mut Runtime, caller: &mut Frame<'_>) {

    if !caller.eval_var_env_is_global {
        return;
    }
    let resyncs: Vec<(usize, String)> = caller
        .locals_names
        .iter()
        .enumerate()
        .filter(|(_, desc)| desc.depth == 0 && matches!(desc.kind, rusty_js_ast::VariableKind::Var))
        .map(|(slot, desc)| (slot, desc.name.clone()))
        .collect();
    let Some(gt) = rt.global_object else {
        return;
    };
    for (slot, name) in resyncs {
        if rt.obj(gt).has_own_str(&name) {
            let value = rt.object_get(gt, &name);
            if let Some(Some(cell)) = caller.local_cells.get(slot) {
                *cell.borrow_mut() = value.clone();
            }
            if let Some(local) = caller.locals.get_mut(slot) {
                *local = value;
            }
        }
    }
}

pub(super) fn resync_script_global_upvalues(rt: &mut Runtime, caller: &mut Frame<'_>) {
    let resyncs: Vec<(usize, String)> = caller
        .captured_bindings
        .iter()
        .enumerate()
        .filter_map(|(slot, binding)| match binding {
            crate::value::CapturedBinding::ScriptGlobalVar { name } => Some((slot, name.clone())),
            _ => None,
        })
        .collect();
    let Some(gt) = rt.global_object else {
        return;
    };
    for (slot, name) in resyncs {
        if rt.obj(gt).has_own_str(&name) {
            let value = rt.object_get(gt, &name);
            if let Some(cell) = caller.upvalues.get(slot) {
                rt.remember_upvalue_cell_write(cell, &value);
                *cell.borrow_mut() = value;
            }
        }
    }
}
