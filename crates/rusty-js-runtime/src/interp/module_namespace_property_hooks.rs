use super::runtime_profiles::{record_setindex_phase_profile, SetIndexPhaseClass};
use super::{Runtime, RuntimeError};
use crate::value::{InternalKind, ObjectRef, PropertyDescriptor, Value};

pub(super) fn export_descriptor(
    rt: &Runtime,
    namespace_id: ObjectRef,
    key: &str,
) -> Option<PropertyDescriptor> {
    if !is_namespace_export_key(rt, namespace_id, key) {
        return None;
    }
    let url = rt.module_namespace_urls.get(&namespace_id)?;
    let cell = rt.module_export_cell(url.as_str(), key)?;
    let value = cell.borrow().clone();
    Some(PropertyDescriptor {
        value,
        writable: true,
        enumerable: true,
        configurable: false,
        getter: None,
        setter: None,
    })
}

pub(super) fn export_value_or_tdz(
    rt: &Runtime,
    namespace_id: ObjectRef,
    key: &str,
) -> Result<Option<Value>, RuntimeError> {
    if !is_namespace_export_key(rt, namespace_id, key) {
        return Ok(None);
    }
    let Some(url) = rt.module_namespace_urls.get(&namespace_id) else {
        return Ok(None);
    };
    let Some(cell) = rt.module_export_cell(url.as_str(), key) else {
        return Ok(None);
    };
    let value = cell.borrow().clone();
    if let Value::Symbol(ref s) = value {
        if std::rc::Rc::ptr_eq(s, &rt.tdz_sentinel) {
            return Err(RuntimeError::ReferenceError(format!(
                "Cannot access '{}' before initialization",
                key
            )));
        }
    }
    Ok(Some(value))
}

pub(super) fn reject_namespace_tdz_sentinel_result(
    rt: &Runtime,
    receiver: &Value,
    value: &Value,
    key: &str,
) -> Result<(), RuntimeError> {
    let (Value::Object(id), Value::Symbol(s)) = (receiver, value) else {
        return Ok(());
    };
    if std::rc::Rc::ptr_eq(s, &rt.tdz_sentinel)
        && matches!(rt.obj(*id).internal_kind, InternalKind::ModuleNamespace)
    {
        return Err(RuntimeError::ReferenceError(format!(
            "Cannot access '{}' before initialization",
            key
        )));
    }
    Ok(())
}

pub(super) fn descriptor_reflection_value_or_tdz(
    rt: &mut Runtime,
    namespace_id: ObjectRef,
    key: &str,
) -> Result<Option<Value>, RuntimeError> {
    if !matches!(
        rt.obj(namespace_id).internal_kind,
        InternalKind::ModuleNamespace
    ) || key == "@@toStringTag"
        || key.starts_with("__")
    {
        return Ok(None);
    }
    if rt.deferred_module_namespace_should_trigger(namespace_id, key) {
        rt.trigger_deferred_module_namespace(namespace_id)?;
    }
    export_value_or_tdz(rt, namespace_id, key)
}

pub(super) fn force_deferred_namespace_property_get(
    rt: &mut Runtime,
    receiver: &Value,
    key: &str,
) -> Result<(), RuntimeError> {
    if let Value::Object(id) = receiver {
        if !rt.deferred_namespaces.is_empty()
            && rt.deferred_module_namespace_should_trigger(*id, key)
        {
            rt.trigger_deferred_module_namespace(*id)?;
        }
    }
    Ok(())
}

pub(super) fn dispatch_setindex_module_namespace_write(
    rt: &Runtime,
    obj_id: ObjectRef,
    key: &str,
    effective_strict: bool,
) -> Result<bool, RuntimeError> {
    if !matches!(rt.obj(obj_id).internal_kind, InternalKind::ModuleNamespace) {
        return Ok(false);
    }
    record_setindex_phase_profile(SetIndexPhaseClass::ModuleNamespace);
    if effective_strict {
        return Err(RuntimeError::TypeError(format!(
            "Cannot assign to module namespace property '{}'",
            key
        )));
    }
    Ok(true)
}

pub(super) fn export_names(rt: &Runtime, namespace_id: ObjectRef) -> Vec<String> {
    if !matches!(
        rt.obj(namespace_id).internal_kind,
        InternalKind::ModuleNamespace
    ) {
        return Vec::new();
    }
    rt.module_namespace_urls
        .get(&namespace_id)
        .map(|url| rt.module_export_cell_names(url.as_str()))
        .unwrap_or_default()
}

pub(super) fn has_export(rt: &Runtime, namespace_id: ObjectRef, key: &str) -> bool {
    export_descriptor(rt, namespace_id, key).is_some()
}

fn is_namespace_export_key(rt: &Runtime, namespace_id: ObjectRef, key: &str) -> bool {
    matches!(
        rt.obj(namespace_id).internal_kind,
        InternalKind::ModuleNamespace
    ) && !key.starts_with("__")
        && key != "@@toStringTag"
}
