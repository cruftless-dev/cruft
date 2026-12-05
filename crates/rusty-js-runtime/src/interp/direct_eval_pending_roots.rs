use crate::value::{CapturedBinding, ObjectRef, UpvalueCell, Value};

pub(super) struct PendingDirectEvalRoots<'a> {
    pub(super) outer_locals: &'a [(String, Value)],
    pub(super) outer_local_cells: &'a [(String, UpvalueCell)],
    pub(super) this_cell: Option<&'a UpvalueCell>,
    pub(super) outer_captured_bindings: &'a [(String, CapturedBinding)],
    pub(super) with_env_stack: &'a [ObjectRef],
    pub(super) executing_function: Option<ObjectRef>,
    pub(super) this_value: Option<&'a Value>,
    pub(super) derived_initial_this: Option<&'a Value>,
    pub(super) new_target: Option<&'a Value>,
    pub(super) private_home: Option<ObjectRef>,
}

pub(super) fn push_pending_direct_eval_roots(
    roots: &mut Vec<ObjectRef>,
    pending: PendingDirectEvalRoots<'_>,
) {
    for (_, value) in pending.outer_locals {
        push_value_root(value, roots);
    }
    for (_, cell) in pending.outer_local_cells {
        push_cell_root(cell, roots);
    }
    if let Some(cell) = pending.this_cell {
        push_cell_root(cell, roots);
    }
    for (_, binding) in pending.outer_captured_bindings {
        if let CapturedBinding::Cell(cell) = binding {
            push_cell_root(cell, roots);
        }
    }
    roots.extend(pending.with_env_stack.iter().copied());
    if let Some(id) = pending.executing_function {
        roots.push(id);
    }
    for value in [
        pending.this_value,
        pending.derived_initial_this,
        pending.new_target,
    ]
    .into_iter()
    .flatten()
    {
        push_value_root(value, roots);
    }
    if let Some(id) = pending.private_home {
        roots.push(id);
    }
}

fn push_value_root(value: &Value, roots: &mut Vec<ObjectRef>) {
    if let Value::Object(id) = value {
        roots.push(*id);
    }
}

fn push_cell_root(cell: &UpvalueCell, roots: &mut Vec<ObjectRef>) {
    push_value_root(&cell.borrow(), roots);
}
