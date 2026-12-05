use crate::value::{ObjectRef, Value};

#[derive(Default)]
pub(super) struct JsonStringifyState {
    replacer_stack: Vec<Value>,
    property_list_stack: Vec<Option<Vec<String>>>,
    stringify_stack: Vec<ObjectRef>,
    gap: String,
}

impl JsonStringifyState {
    pub(super) fn push_replacer(&mut self, value: Value) {
        self.replacer_stack.push(value);
    }

    pub(super) fn pop_replacer(&mut self) -> Option<Value> {
        self.replacer_stack.pop()
    }

    pub(super) fn last_replacer(&self) -> Option<&Value> {
        self.replacer_stack.last()
    }

    pub(super) fn push_property_list(&mut self, list: Option<Vec<String>>) {
        self.property_list_stack.push(list);
    }

    pub(super) fn pop_property_list(&mut self) -> Option<Option<Vec<String>>> {
        self.property_list_stack.pop()
    }

    pub(super) fn last_property_list(&self) -> Option<&Option<Vec<String>>> {
        self.property_list_stack.last()
    }

    pub(super) fn take_stringify_stack(&mut self) -> Vec<ObjectRef> {
        std::mem::take(&mut self.stringify_stack)
    }

    pub(super) fn restore_stringify_stack(&mut self, stack: Vec<ObjectRef>) {
        self.stringify_stack = stack;
    }

    pub(super) fn stringify_stack_snapshot(&self) -> Vec<ObjectRef> {
        self.stringify_stack.clone()
    }

    pub(super) fn contains_stringify_object(&self, id: ObjectRef) -> bool {
        self.stringify_stack.contains(&id)
    }

    pub(super) fn push_stringify_object(&mut self, id: ObjectRef) {
        self.stringify_stack.push(id);
    }

    pub(super) fn pop_stringify_object(&mut self) -> Option<ObjectRef> {
        self.stringify_stack.pop()
    }

    pub(super) fn stringify_depth(&self) -> usize {
        self.stringify_stack.len()
    }

    pub(super) fn gap(&self) -> &str {
        &self.gap
    }

    pub(super) fn set_gap(&mut self, gap: String) {
        self.gap = gap;
    }

    pub(super) fn clone_gap(&self) -> String {
        self.gap.clone()
    }

    pub(super) fn restore_gap(&mut self, gap: String) {
        self.gap = gap;
    }

    pub(super) fn collect_roots(&self, roots: &mut Vec<ObjectRef>) {
        roots.extend(self.stringify_stack.iter().copied());
        for value in &self.replacer_stack {
            if let Value::Object(id) = value {
                roots.push(*id);
            }
        }
    }
}
