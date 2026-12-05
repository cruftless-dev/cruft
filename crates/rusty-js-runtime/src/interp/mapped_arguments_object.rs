use super::property_descriptors::OdpDescriptor;
use super::Runtime;
use crate::value::{InternalKind, ObjectRef, PropertyKey, Value};

impl Runtime {
    pub(super) fn mapped_arguments_prepare_define_descriptor(
        &self,
        target: ObjectRef,
        key_pk: &PropertyKey,
        desc: &mut OdpDescriptor,
    ) {
        let Some(cell) = self.mapped_arguments_parameter_cell(target, key_pk) else {
            return;
        };
        if !desc.is_accessor_descriptor() && desc.value.is_none() && desc.writable == Some(false) {
            desc.value = Some(cell.borrow().clone());
        }
    }

    pub(super) fn mapped_arguments_sync_after_define(
        &mut self,
        target: ObjectRef,
        key_pk: &PropertyKey,
        desc: &OdpDescriptor,
    ) {
        let crate::value::PropertyKey::String(key) = key_pk else {
            return;
        };
        let Some(cell) = self.mapped_arguments_parameter_cell(target, key_pk) else {
            return;
        };
        if let Some(value) = desc.value.clone() {
            self.remember_new_value_edge(target, &value);
            *cell.borrow_mut() = value;
        }
        if desc.is_accessor_descriptor() || desc.writable == Some(false) {
            if let InternalKind::MappedArguments { parameter_map } =
                &mut self.obj_mut(target).internal_kind
            {
                parameter_map.shift_remove(key);
            }
        }
    }

    pub(super) fn mapped_arguments_descriptor_reflection_value(
        &self,
        target: ObjectRef,
        key_pk: &PropertyKey,
        stored_value: Value,
    ) -> Value {
        self.mapped_arguments_parameter_cell(target, key_pk)
            .map(|cell| cell.borrow().clone())
            .unwrap_or(stored_value)
    }

    fn mapped_arguments_parameter_cell(
        &self,
        target: ObjectRef,
        key_pk: &PropertyKey,
    ) -> Option<crate::value::UpvalueCell> {
        let PropertyKey::String(key) = key_pk else {
            return None;
        };
        let o = self.obj(target);
        if let InternalKind::MappedArguments { parameter_map } = &o.internal_kind {
            parameter_map.get(key).cloned()
        } else {
            None
        }
    }
}
