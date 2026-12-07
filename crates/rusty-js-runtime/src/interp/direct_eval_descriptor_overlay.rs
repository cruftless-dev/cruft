use super::eval_helpers::{DirectEvalOverlay, DirectEvalOverlayTarget, EvalVarScopedDeclarations};
use super::{Frame, Runtime};
use crate::value::{PropertyDescriptor, PropertyKey, UpvalueCell, Value};
use std::collections::HashSet;

pub(super) type SavedDirectEvalOverlay = Vec<(DirectEvalOverlay, Option<PropertyDescriptor>)>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum DirectEvalDescriptorRestorePolicy {
    PersistCurrentGlobal,
    RestoreSavedDescriptor,
    RemoveTemporaryGlobal,
    KeepCurrentUpvalueNoPriorDescriptor,
}

pub(super) fn apply_direct_eval_global_descriptor_overlay(
    rt: &mut Runtime,
    overlay: Vec<DirectEvalOverlay>,
) -> SavedDirectEvalOverlay {
    let mut saved = Vec::with_capacity(overlay.len());
    for entry in overlay {
        let prev = if let Some(gt) = rt.global_object {
            rt.obj(gt)
                .properties
                .get(&PropertyKey::String(entry.name.clone()))
                .cloned()
        } else {
            None
        };
        if let (Some(gt), Some(desc)) = (rt.global_object, prev.clone()) {
            let next = PropertyDescriptor {
                value: entry.value.clone(),
                ..desc
            };
            rt.remember_property_descriptor_edges(gt, &next);
            rt.obj_mut(gt)
                .dict_mut()
                .insert(PropertyKey::String(entry.name.clone()), next);
        } else {
            rt.define_global_property(&entry.name, entry.value.clone());
        }
        saved.push((entry, prev));
    }
    saved
}

pub(super) fn restore_direct_eval_global_descriptor_overlay_entry(
    rt: &mut Runtime,
    name: &str,
    old_desc: Option<PropertyDescriptor>,
    old_value: Option<Value>,
    keep_current: bool,
) {
    if keep_current {
        return;
    }
    match old_value {
        Some(value) => {
            if let Some(gt) = rt.global_object {
                let key = PropertyKey::String(name.to_string());
                let restored = old_desc
                    .map(|desc| PropertyDescriptor {
                        value: value.clone(),
                        ..desc
                    })
                    .unwrap_or(PropertyDescriptor {
                        value,
                        writable: true,
                        enumerable: false,
                        configurable: true,
                        getter: None,
                        setter: None,
                    });
                rt.remember_property_descriptor_edges(gt, &restored);
                rt.obj_mut(gt).dict_mut().insert(key, restored);
            }
        }
        None => {
            if let Some(gt) = rt.global_object {
                rt.obj_mut(gt).remove_str(name);
            }
        }
    }
}

pub(super) fn classify_direct_eval_descriptor_restore_policy(
    rt: &Runtime,
    entry: &DirectEvalOverlay,
    old_desc: Option<&PropertyDescriptor>,
    persist_eval_var_names: &HashSet<String>,
) -> DirectEvalDescriptorRestorePolicy {
    if persist_eval_var_names.contains(&entry.name) {
        return DirectEvalDescriptorRestorePolicy::PersistCurrentGlobal;
    }
    let current_global_exists = rt
        .global_object
        .map(|gt| rt.obj(gt).has_own_str(&entry.name))
        .unwrap_or(false);
    if old_desc.is_none()
        && matches!(entry.target, DirectEvalOverlayTarget::Upvalue(_))
        && current_global_exists
    {
        return DirectEvalDescriptorRestorePolicy::KeepCurrentUpvalueNoPriorDescriptor;
    }
    if old_desc.is_none() {
        DirectEvalDescriptorRestorePolicy::RemoveTemporaryGlobal
    } else {
        DirectEvalDescriptorRestorePolicy::RestoreSavedDescriptor
    }
}

pub(super) fn direct_eval_descriptor_restore_policy_keeps_current(
    policy: DirectEvalDescriptorRestorePolicy,
) -> bool {
    matches!(
        policy,
        DirectEvalDescriptorRestorePolicy::PersistCurrentGlobal
            | DirectEvalDescriptorRestorePolicy::KeepCurrentUpvalueNoPriorDescriptor
    )
}

pub(super) fn write_back_direct_eval_overlay_values(
    rt: &mut Runtime,
    saved: &SavedDirectEvalOverlay,
    caller: &mut Frame<'_>,
    eval_var_decls: &EvalVarScopedDeclarations,
    shared_cells_writeback: &[(String, UpvalueCell)],
) {
    let shared_cell_names: HashSet<&str> = shared_cells_writeback
        .iter()
        .map(|(name, _)| name.as_str())
        .collect();
    for (entry, _) in saved.iter().rev() {
        if matches!(entry.target, DirectEvalOverlayTarget::Temporary) {
            continue;
        }
        let Some(gt) = rt.global_object else {
            continue;
        };
        if !rt.obj(gt).has_own_str(&entry.name) {
            continue;
        }
        let current = rt.object_get(gt, &entry.name);
        match &entry.target {
            DirectEvalOverlayTarget::Upvalue(cell) => {
                if shared_cell_names.contains(entry.name.as_str()) {

                } else if eval_var_decls.vars.iter().any(|var| var == &entry.name) {
                    caller.eval_var_shadows.insert(entry.name.clone(), current);
                } else {
                    *cell.borrow_mut() = current;
                }
            }
            DirectEvalOverlayTarget::Local(slot) => {

                if !shared_cell_names.contains(entry.name.as_str()) {
                    if let Some(Some(cell)) = caller.local_cells.get(*slot) {
                        *cell.borrow_mut() = current.clone();
                    }
                    if let Some(local) = caller.locals.get_mut(*slot) {
                        *local = current;
                    }
                }
            }
            DirectEvalOverlayTarget::Temporary => {}
        }
    }
}

pub(super) fn cleanup_strict_direct_eval_introduced_globals(
    rt: &mut Runtime,
    strict_eval: bool,
    introduced_names: HashSet<String>,
) {
    if !strict_eval {
        return;
    }
    let cleanup_names: Vec<String> = introduced_names.into_iter().collect();
    rt.cleanup_eval_introduced_globals(&cleanup_names);
}
