use crate::value::{CapturedBinding, ObjectRef, UpvalueCell, Value};
use std::collections::HashSet;

#[derive(Default)]
pub(crate) struct RuntimeDirectEvalPendingCarrier {
    pub(crate) super_context: Option<rusty_js_bytecode::DirectEvalSuperContext>,
    pub(crate) this_value: Option<Value>,
    pub(crate) this_cell: Option<UpvalueCell>,
    pub(crate) outer_locals: Vec<(String, Value)>,
    pub(crate) outer_const_locals: HashSet<String>,
    pub(crate) outer_local_cells: Vec<(String, UpvalueCell)>,
    pub(crate) outer_captured_bindings: Vec<(String, CapturedBinding)>,
    pub(crate) with_env_stack: Vec<ObjectRef>,
    pub(crate) with_active_with_count: usize,
    pub(crate) derived_initial_this: Option<Value>,
    pub(crate) executing_function: Option<ObjectRef>,
    pub(crate) new_target: Option<Value>,
    pub(crate) new_target_allowed: bool,
    pub(crate) private_home: Option<ObjectRef>,
}
