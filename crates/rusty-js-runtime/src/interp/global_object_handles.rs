use std::rc::Rc;

use super::frame::{Frame, ACTIVE_FRAME_ALIASES};
use super::lejit_osr_types::OsrScriptGlobalCalleePreload;
use super::runtime_types::RealmRecord;
use super::{Runtime, RuntimeError};
use crate::value::{
    BorrowedStringPropertyKey, CapturedBinding, ObjectRef, PropertyDescriptor, PropertyKey, Value,
};

pub(crate) struct RuntimeRealmGlobalSwapSnapshot {
    current_realm: usize,
    global_object: Option<ObjectRef>,
    current_this: Value,
    intrinsics: RealmRecord,
}

#[cfg(test)]
mod realm_global_context_tests {
    use super::*;

    #[test]
    fn nested_realm_global_context_restores_intrinsics() {
        let mut rt = Runtime::new();
        rt.install_intrinsics();
        let host = rt.string_prototype.expect("host string prototype");
        let outer = rt.allocate_realm();
        let inner = rt.allocate_realm();
        let outer_string = rt.realms[outer].string_prototype.expect("outer prototype");
        let inner_string = rt.realms[inner].string_prototype.expect("inner prototype");
        let outer_snapshot = rt.enter_realm_global_context(outer, None);
        assert_eq!(rt.string_prototype, Some(outer_string));
        let inner_snapshot = rt.enter_realm_global_context(inner, None);
        assert_eq!(rt.string_prototype, Some(inner_string));
        rt.restore_realm_global_context(inner_snapshot);
        assert_eq!(rt.string_prototype, Some(outer_string));
        rt.restore_realm_global_context(outer_snapshot);
        assert_eq!(rt.string_prototype, Some(host));
    }

    #[test]
    fn realm_global_object_context_swaps_and_restores_intrinsics() {
        let mut rt = Runtime::new();
        rt.install_intrinsics();
        let host = rt.promise_prototype.expect("host promise prototype");
        let realm = rt.allocate_realm();
        let realm_promise = rt.realms[realm]
            .promise_prototype
            .expect("realm promise prototype");
        let global = rt.global_object.expect("host global");

        let snapshot = rt.enter_realm_global_object_context(realm, global);
        assert_eq!(rt.promise_prototype, Some(realm_promise));
        rt.restore_realm_global_object_context(snapshot);
        assert_eq!(rt.promise_prototype, Some(host));
    }
}

pub(crate) struct RuntimeRealmGlobalObjectSwapSnapshot {
    current_realm: usize,
    global_object: Option<ObjectRef>,
    intrinsics: RealmRecord,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ScriptGlobalCalleeCapability {
    pub(super) slot: usize,
    pub(super) binding_name: String,
    pub(super) global_object: ObjectRef,
    pub(super) global_epoch: u64,
    pub(super) callee: ObjectRef,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ArrayIteratorStepCapability {
    pub(super) array_prototype: ObjectRef,
    pub(super) array_prototype_epoch: u64,
    pub(super) iterator_method: ObjectRef,
    pub(super) iterator_prototype: ObjectRef,
    pub(super) iterator_prototype_epoch: u64,
    pub(super) next_method: ObjectRef,
}

impl Runtime {

    pub(super) fn regexp_string_iterator_step_capability(&self) -> bool {
        let Some(prototype) = self.regexp_string_iterator_prototype else {
            return false;
        };
        if self.chain_has_proxy(prototype) {
            return false;
        }
        let Some(descriptor) = self.obj(prototype).get_own_str_borrowed("next") else {
            return false;
        };
        descriptor.getter.is_none()
            && descriptor.setter.is_none()
            && matches!(descriptor.value, Value::Object(id) if Some(id) == self.intrinsic_regexp_string_iterator_next_method_id)
    }

    fn current_array_prototype(&self) -> Option<ObjectRef> {
        self.realms
            .get(self.current_realm)
            .and_then(|realm| realm.array_prototype)
            .or(self.array_prototype)
    }

    fn current_array_iterator_prototype(&self) -> Option<ObjectRef> {
        self.realms
            .get(self.current_realm)
            .and_then(|realm| realm.array_iterator_prototype)
            .or(self.array_iterator_prototype)
    }

    pub(super) fn array_iterator_step_capability(&self) -> Option<ArrayIteratorStepCapability> {
        let array_prototype = self.current_array_prototype()?;
        let iterator_prototype = self.current_array_iterator_prototype()?;
        if self.chain_has_proxy(array_prototype) || self.chain_has_proxy(iterator_prototype) {
            return None;
        }
        let iterator_descriptor = self
            .obj(array_prototype)
            .get_own_str_borrowed("@@iterator")?;
        let next_descriptor = self.obj(iterator_prototype).get_own_str_borrowed("next")?;
        if iterator_descriptor.getter.is_some()
            || iterator_descriptor.setter.is_some()
            || next_descriptor.getter.is_some()
            || next_descriptor.setter.is_some()
        {
            return None;
        }
        let Value::Object(iterator_method) = iterator_descriptor.value else {
            return None;
        };
        let Value::Object(next_method) = next_descriptor.value else {
            return None;
        };
        if Some(iterator_method) != self.intrinsic_array_iterator_method_id
            || Some(next_method) != self.intrinsic_array_iterator_next_method_id
        {
            return None;
        }
        Some(ArrayIteratorStepCapability {
            array_prototype,
            array_prototype_epoch: self.object_content_epoch(array_prototype),
            iterator_method,
            iterator_prototype,
            iterator_prototype_epoch: self.object_content_epoch(iterator_prototype),
            next_method,
        })
    }

    pub(super) fn array_iterator_step_capability_is_current(
        &self,
        capability: &ArrayIteratorStepCapability,
    ) -> bool {
        self.current_array_prototype() == Some(capability.array_prototype)
            && self.current_array_iterator_prototype() == Some(capability.iterator_prototype)
            && self.object_content_epoch(capability.array_prototype)
                == capability.array_prototype_epoch
            && self.object_content_epoch(capability.iterator_prototype)
                == capability.iterator_prototype_epoch
            && self.array_iterator_step_capability().as_ref() == Some(capability)
    }

    pub fn array_iterator_step_capability_summary(&self) -> String {
        let Some(capability) = self.array_iterator_step_capability() else {
            return "array_iterator_step_capability=false first_missing=intrinsic-or-own-data-identity".to_string();
        };
        let current = self.array_iterator_step_capability_is_current(&capability);
        format!(
            "array_iterator_step_capability=true current={} array_prototype={} array_epoch={} iterator_method={} iterator_prototype={} iterator_epoch={} next_method={} result_ownership=false execution_admitted=false",
            current,
            capability.array_prototype.0,
            capability.array_prototype_epoch,
            capability.iterator_method.0,
            capability.iterator_prototype.0,
            capability.iterator_prototype_epoch,
            capability.next_method.0,
        )
    }

    pub(super) fn script_global_callee_capability(
        &self,
        frame: &Frame<'_>,
        slot: usize,
    ) -> Option<ScriptGlobalCalleeCapability> {
        let local = frame.locals_names.get(slot)?;
        if !local.script_global_var || local.depth != 0 {
            return None;
        }
        let Value::Object(callee) = frame.locals.get(slot)? else {
            return None;
        };
        let global_object = self.active_global_binding_object()?;
        if self.chain_has_proxy(global_object) {
            return None;
        }
        let descriptor = self.obj(global_object).get_own_str_borrowed(&local.name)?;
        if descriptor.getter.is_some()
            || descriptor.setter.is_some()
            || !matches!(descriptor.value, Value::Object(id) if id == *callee)
        {
            return None;
        }
        Some(ScriptGlobalCalleeCapability {
            slot,
            binding_name: local.name.clone(),
            global_object,
            global_epoch: self.object_content_epoch(global_object),
            callee: *callee,
        })
    }

    pub(super) fn script_global_callee_preload_is_current(
        &self,
        frame: &Frame<'_>,
        preload: &OsrScriptGlobalCalleePreload,
    ) -> bool {
        let Some(capability) =
            self.script_global_callee_capability(frame, usize::from(preload.local_slot))
        else {
            return false;
        };
        if capability.binding_name != preload.binding_name
            || capability.global_object != preload.global_object
            || capability.global_epoch != preload.global_epoch
            || capability.callee != preload.callee_id
        {
            return false;
        }
        let object = self.obj(capability.callee);
        let crate::value::InternalKind::Closure(callee) = &object.internal_kind else {
            return false;
        };
        std::rc::Rc::as_ptr(&callee.proto) as usize == preload.callee_proto_key
    }

    pub(super) fn script_global_callee_preload_global_is_current(
        &self,
        preload: &OsrScriptGlobalCalleePreload,
    ) -> bool {
        if self.active_global_binding_object() != Some(preload.global_object)
            || self.chain_has_proxy(preload.global_object)
            || self.object_content_epoch(preload.global_object) != preload.global_epoch
        {
            return false;
        }
        let Some(descriptor) = self
            .obj(preload.global_object)
            .get_own_str_borrowed(&preload.binding_name)
        else {
            return false;
        };
        if descriptor.getter.is_some()
            || descriptor.setter.is_some()
            || !matches!(descriptor.value, Value::Object(id) if id == preload.callee_id)
        {
            return false;
        }
        let object = self.obj(preload.callee_id);
        let crate::value::InternalKind::Closure(callee) = &object.internal_kind else {
            return false;
        };
        std::rc::Rc::as_ptr(&callee.proto) as usize == preload.callee_proto_key
    }

    pub(super) fn script_global_callee_preload_candidate(
        &self,
        frame: &Frame<'_>,
        slot: usize,
    ) -> Option<OsrScriptGlobalCalleePreload> {
        let capability = self.script_global_callee_capability(frame, slot)?;
        let object = self.obj(capability.callee);
        let crate::value::InternalKind::Closure(callee) = &object.internal_kind else {
            return None;
        };
        Some(OsrScriptGlobalCalleePreload {
            local_slot: u16::try_from(capability.slot).ok()?,
            binding_name: capability.binding_name,
            global_object: capability.global_object,
            global_epoch: capability.global_epoch,
            callee_id: capability.callee,
            callee_proto_key: std::rc::Rc::as_ptr(&callee.proto) as usize,
        })
    }

    pub fn current_this(&self) -> Value {
        self.current_this.clone()
    }

    pub fn global_get(&self, name: &str) -> Value {

        if let Some(gt) = self.active_global_binding_object() {
            let v = self.object_get(gt, name);
            if !matches!(v, Value::Undefined) {
                return v;
            }
            if self.obj(gt).has_own_str(name) {
                return Value::Undefined;
            }
        }
        Value::Undefined
    }

    pub fn global_get_binding(&mut self, name: &str) -> Value {

        self.materialize_lazy_global(name);
        if self.lazy_host_modules.contains_key(name) {
            self.materialize_lazy_host_module(name);
        }
        self.global_object_get_binding(name)
            .ok()
            .flatten()
            .unwrap_or(Value::Undefined)
    }

    pub(crate) fn active_global_binding_object(&self) -> Option<rusty_js_gc::ObjectId> {
        let realm = self.realms.get(self.current_realm);
        realm
            .and_then(|realm| match realm.globals_overrides.get("globalThis") {
                Some(Value::Object(id)) => Some(*id),
                _ => None,
            })
            .or_else(|| realm.and_then(|realm| realm.global))
            .or(self.global_object)
    }

    pub(crate) fn enter_realm_global_context(
        &mut self,
        realm_idx: usize,
        global_this: Option<ObjectRef>,
    ) -> RuntimeRealmGlobalSwapSnapshot {
        let intrinsics = self.swap_realm_intrinsics_only(realm_idx);
        let snapshot = RuntimeRealmGlobalSwapSnapshot {
            current_realm: self.current_realm,
            global_object: self.global_object,
            current_this: std::mem::replace(&mut self.current_this, Value::Undefined),
            intrinsics,
        };
        self.current_realm = realm_idx;
        if let Some(gt) = global_this {
            self.global_object = Some(gt);
            self.current_this = Value::Object(gt);
        } else {
            self.current_this = snapshot.current_this.clone();
        }
        snapshot
    }

    pub(crate) fn restore_realm_global_context(
        &mut self,
        snapshot: RuntimeRealmGlobalSwapSnapshot,
    ) {
        self.current_realm = snapshot.current_realm;
        self.global_object = snapshot.global_object;
        self.current_this = snapshot.current_this;
        self.restore_realm_intrinsics_only(snapshot.intrinsics);
    }

    pub(crate) fn enter_realm_global_object_context(
        &mut self,
        realm_idx: usize,
        global_object: ObjectRef,
    ) -> RuntimeRealmGlobalObjectSwapSnapshot {
        let snapshot = RuntimeRealmGlobalObjectSwapSnapshot {
            current_realm: self.current_realm,
            global_object: self.global_object,
            intrinsics: self.swap_realm_intrinsics_only(realm_idx),
        };
        self.current_realm = realm_idx;
        self.global_object = Some(global_object);
        snapshot
    }

    pub(crate) fn restore_realm_global_object_context(
        &mut self,
        snapshot: RuntimeRealmGlobalObjectSwapSnapshot,
    ) {
        self.current_realm = snapshot.current_realm;
        self.global_object = snapshot.global_object;
        self.restore_realm_intrinsics_only(snapshot.intrinsics);
    }

    pub(crate) fn global_object_has_binding(&mut self, name: &str) -> Result<bool, RuntimeError> {
        match self.active_global_binding_object() {
            Some(gt) if self.chain_has_proxy(gt) => self.has_with_proxy_chain(gt, name),
            Some(gt) => self.has_property_with_proxy(gt, name),
            None => Ok(false),
        }
    }

    pub(crate) fn global_object_get_binding(
        &mut self,
        name: &str,
    ) -> Result<Option<Value>, RuntimeError> {
        let Some(gt) = self.active_global_binding_object() else {
            return Ok(None);
        };
        if !self.chain_has_proxy(gt) {
            if let Some(desc) = self.obj(gt).get_own_str_borrowed(name) {
                if desc.getter.is_none() && desc.setter.is_none() {
                    return Ok(Some(desc.value.clone()));
                }
            }
        }
        if !self.global_object_has_binding(name)? {
            return Ok(None);
        }
        let key = Value::String(Rc::new(crate::value::JsString::from(name.to_string())));
        let value = self.reflect_get_via_receiver(&Value::Object(gt), &key, &Value::Object(gt))?;
        Ok(Some(value))
    }

    pub(crate) fn global_object_set_binding(
        &mut self,
        name: &str,
        value: Value,
    ) -> Result<Option<bool>, RuntimeError> {
        let Some(gt) = self.active_global_binding_object() else {
            return Ok(None);
        };
        if !self.global_object_has_binding(name)? {
            return Ok(None);
        }
        let key = Value::String(Rc::new(crate::value::JsString::from(name.to_string())));
        let accepted =
            self.reflect_set_via_receiver(&Value::Object(gt), &key, &value, &Value::Object(gt))?;
        let accepted = crate::abstract_ops::to_boolean(&accepted);
        if accepted {
            self.sync_script_global_cells_reachable_from_global(gt, name, &value);
            self.mirror_global_write_to_script_aliases(gt, name, value, std::ptr::null_mut());
        }
        Ok(Some(accepted))
    }

    pub fn define_global_property(&mut self, name: &str, value: Value) {
        let gt = self
            .global_object
            .expect("global_object eager-allocated in Runtime::new");
        self.remember_new_value_edge(gt, &value);
        self.obj_mut(gt).dict_mut().insert(
            PropertyKey::String(name.to_string()),
            PropertyDescriptor {
                value,
                writable: true,
                enumerable: false,
                configurable: true,
                getter: None,
                setter: None,
            },
        );
    }

    pub fn set_global_property_enumerable(&mut self, name: &str, enumerable: bool) {
        let gt = self
            .global_object
            .expect("global_object eager-allocated in Runtime::new");
        if let Some(descriptor) = self
            .obj_mut(gt)
            .dict_mut()
            .get_mut(&PropertyKey::String(name.to_string()))
        {
            descriptor.enumerable = enumerable;
        }
    }

    pub fn global_object_has_own_property(&self, name: &str) -> bool {
        self.global_object
            .is_some_and(|global| self.obj(global).has_own_str(name))
    }

    pub fn define_global_immutable_value(&mut self, name: &str, value: Value) {
        let gt = self
            .global_object
            .expect("global_object eager-allocated in Runtime::new");
        self.remember_new_value_edge(gt, &value);
        self.obj_mut(gt).dict_mut().insert(
            PropertyKey::String(name.to_string()),
            PropertyDescriptor {
                value,
                writable: false,
                enumerable: false,
                configurable: false,
                getter: None,
                setter: None,
            },
        );
    }

    pub(crate) fn define_sloppy_assignment_global(&mut self, name: &str, value: Value) {
        let gt = self
            .global_object
            .expect("global_object eager-allocated in Runtime::new");

        if !self.obj(gt).extensible {
            return;
        }
        self.remember_new_value_edge(gt, &value);
        self.obj_mut(gt).dict_mut().insert(
            PropertyKey::String(name.to_string()),
            PropertyDescriptor {
                value,
                writable: true,
                enumerable: true,
                configurable: true,
                getter: None,
                setter: None,
            },
        );
    }

    pub(crate) fn set_unresolvable_global_binding(
        &mut self,
        name: &str,
        value: Value,
    ) -> Result<(), RuntimeError> {
        if self
            .realms
            .get(self.current_realm)
            .and_then(|realm| realm.vm_context)
            .is_some()
        {
            self.define_sloppy_assignment_global(name, value);
            return Ok(());
        }
        self.define_sloppy_assignment_global(name, value);
        Ok(())
    }

    pub(super) fn mirror_eval_global_var(&mut self, name: &str, value: Value) {
        if self.try_mirror_eval_global_var_cached(name, value.clone(), false) {
            return;
        }
        self.define_eval_global_binding(name, value, false);
    }

    fn try_mirror_eval_global_var_cached(
        &mut self,
        name: &str,
        value: Value,
        require_nonconfigurable: bool,
    ) -> bool {
        if let Some(gt) = self.global_object {
            if let Some(index) = self.cached_global_var_property_slot(name) {
                let accepts =
                    self.obj(gt)
                        .properties
                        .get_index(index)
                        .is_some_and(|(key, desc)| {
                            matches!(key, PropertyKey::String(s) if s == name)
                                && desc.getter.is_none()
                                && desc.setter.is_none()
                                && desc.writable
                                && (!require_nonconfigurable || !desc.configurable)
                        });
                if accepts {
                    self.remember_new_value_edge(gt, &value);
                    self.obj_mut(gt)
                        .properties
                        .get_index_mut(index)
                        .expect("validated cached global property index")
                        .1
                        .value = value;
                    return true;
                }
                self.forget_global_var_property_slot(name);
            }
            let query = BorrowedStringPropertyKey(name);
            let hit = self
                .obj(gt)
                .properties
                .position_by_hash_match(
                    &query,
                    |pk| matches!(pk, PropertyKey::String(s) if s == name),
                )
                .filter(|index| {
                    self.obj(gt)
                        .properties
                        .get_index(*index)
                        .is_some_and(|(_, desc)| {
                            desc.getter.is_none()
                                && desc.setter.is_none()
                                && desc.writable
                                && (!require_nonconfigurable || !desc.configurable)
                        })
                });
            if let Some(index) = hit {
                self.remember_new_value_edge(gt, &value);
                self.obj_mut(gt)
                    .properties
                    .get_index_mut(index)
                    .expect("validated global property index")
                    .1
                    .value = value;
                self.remember_global_var_property_slot(name, index);
                return true;
            }
        }
        false
    }

    pub(super) fn try_script_global_nonconfigurable_mirror_update(
        &mut self,
        name: &str,
        value: Value,
    ) -> bool {
        self.try_mirror_eval_global_var_cached(name, value, true)
    }

    fn record_script_global_bind_churn(
        &mut self,
        started: Option<std::time::Instant>,
        fast_path: bool,
    ) {
        let Some(started) = started else {
            return;
        };
        let elapsed_ns = started.elapsed().as_nanos();
        self.runtime_churn.script_global_bind_calls += 1;
        if fast_path {
            self.runtime_churn.script_global_bind_fast_hits += 1;
            self.runtime_churn.script_global_bind_fast_ns += elapsed_ns;
        } else {
            self.runtime_churn.script_global_bind_fallback_hits += 1;
            self.runtime_churn.script_global_bind_fallback_ns += elapsed_ns;
        }
    }

    pub(super) fn execute_script_global_bind(
        &mut self,
        name: &str,
        value: crate::value::Value,
        deletable: bool,
        has_initializer: bool,
        arg_count: usize,
        cached_slot_update: bool,
    ) -> Result<crate::value::Value, crate::interp::RuntimeError> {
        let churn_started = self.runtime_churn_trace.then(std::time::Instant::now);

        if !self.lazy_prelude_globals.is_empty() {
            if let Some(&tag) = self.lazy_prelude_globals.get(name) {
                self.materialize_lazy_prelude(tag);
            }
        }
        if !self.lazy_host_modules.is_empty() && self.lazy_host_modules.contains_key(name) {
            self.materialize_lazy_host_module(name);
        }
        if cached_slot_update {
            if self.try_script_global_nonconfigurable_mirror_update(name, value.clone()) {
                crate::interp::lejit_telemetry::record_script_var_global_bind_fast_path_trace(
                    name,
                    arg_count,
                    true,
                    false,
                    Some("in-place-cached-slot"),
                );
                self.record_script_global_bind_churn(churn_started, true);
                return Ok(crate::value::Value::Undefined);
            }
        }
        if has_initializer && arg_count == 3 && !deletable {
            if self.try_script_global_nonconfigurable_mirror_update(name, value.clone()) {
                if !self.global_var_names.contains(name) {
                    self.global_var_names.insert(name.to_string());
                }
                crate::interp::lejit_telemetry::record_script_var_global_bind_fast_path_trace(
                    name,
                    arg_count,
                    has_initializer,
                    deletable,
                    Some("in-place-nonconfig-data"),
                );
                self.record_script_global_bind_churn(churn_started, true);
                return Ok(crate::value::Value::Undefined);
            }
        }
        if has_initializer {
            self.define_eval_global_binding(name, value, deletable);
        } else {
            self.create_eval_global_var_binding(name, deletable);
        }
        crate::interp::lejit_telemetry::record_script_var_global_bind_fast_path_trace(
            name,
            arg_count,
            has_initializer,
            deletable,
            None,
        );
        self.record_script_global_bind_churn(churn_started, false);
        Ok(crate::value::Value::Undefined)
    }

    pub(super) fn record_global_var_name(&mut self, name: &str) {
        self.global_var_names.record(name);
    }

    pub(crate) fn global_var_names_contains(&self, name: &str) -> bool {
        self.global_var_names.contains(name)
    }

    pub(crate) fn take_global_var_names(&mut self) -> std::collections::HashSet<String> {
        self.global_var_names.take_names()
    }

    pub(crate) fn replace_global_var_names(&mut self, names: std::collections::HashSet<String>) {
        self.global_var_names.replace_names(names);
    }

    pub(super) fn is_any_realm_global_object(&self, id: ObjectRef) -> bool {
        self.global_object == Some(id) || self.realms.iter().any(|realm| realm.global == Some(id))
    }

    pub fn snapshot_global_string_props(&self) -> std::collections::HashMap<String, Value> {
        let mut out = std::collections::HashMap::new();
        if let Some(gt) = self.global_object {
            for (k, desc) in self.obj(gt).properties.iter() {
                if let crate::value::PropertyKey::String(s) = k {
                    out.insert(s.clone(), desc.value.clone());
                }
            }
        }
        out
    }

    pub fn snapshot_global_string_descriptors(
        &self,
    ) -> std::collections::HashMap<String, PropertyDescriptor> {
        let mut out = std::collections::HashMap::new();
        if let Some(gt) = self.global_object {
            for (key, desc) in self.obj(gt).properties.iter() {
                if let PropertyKey::String(name) = key {
                    out.insert(name.clone(), desc.clone());
                }
            }
        }
        out
    }

    pub fn retain_global_string_props(&mut self, allow: &std::collections::HashSet<&'static str>) {
        if let Some(gt) = self.global_object {
            let to_remove: Vec<String> = self
                .obj(gt)
                .properties
                .iter()
                .filter_map(|(k, _)| match k {
                    crate::value::PropertyKey::String(s) if !allow.contains(s.as_str()) => {
                        Some(s.clone())
                    }
                    _ => None,
                })
                .collect();
            for name in to_remove {
                self.obj_mut(gt).remove_str(&name);
            }
        }
    }

    pub fn replace_global_string_props(
        &mut self,
        snapshot: std::collections::HashMap<String, Value>,
    ) {
        if let Some(gt) = self.global_object {
            let to_remove: Vec<String> = self
                .obj(gt)
                .properties
                .iter()
                .filter_map(|(k, _)| match k {
                    crate::value::PropertyKey::String(s) => Some(s.clone()),
                    _ => None,
                })
                .collect();
            for name in to_remove {
                self.obj_mut(gt).remove_str(&name);
            }
        }
        for (k, v) in snapshot {
            self.define_global_property(&k, v);
        }
    }

    pub fn replace_global_string_descriptors(
        &mut self,
        snapshot: std::collections::HashMap<String, PropertyDescriptor>,
    ) {
        if let Some(gt) = self.global_object {
            let to_remove: Vec<String> = self
                .obj(gt)
                .properties
                .iter()
                .filter_map(|(key, _)| match key {
                    PropertyKey::String(name) => Some(name.clone()),
                    _ => None,
                })
                .collect();
            for name in to_remove {
                self.obj_mut(gt).remove_str(&name);
            }
            for (name, descriptor) in snapshot {
                self.remember_property_descriptor_edges(gt, &descriptor);
                self.obj_mut(gt)
                    .dict_mut()
                    .insert(PropertyKey::String(name), descriptor);
            }
        }
    }

    pub(super) fn mirror_global_write_to_script_aliases(
        &self,
        target: ObjectRef,
        name: &str,
        value: Value,
        skip_frame: *mut Frame<'_>,
    ) {
        if self.global_object != Some(target) {
            return;
        }
        ACTIVE_FRAME_ALIASES.with(|frames| {
            for raw in frames.borrow().iter().copied() {
                let frame_ptr = raw.cast::<Frame<'_>>();
                if frame_ptr == skip_frame {
                    continue;
                }
                let frame = unsafe { &mut *frame_ptr };
                if !frame.eval_var_env_is_global {
                    continue;
                }
                for (slot, desc) in frame.locals_names.iter().enumerate() {
                    if desc.name == name && matches!(desc.kind, rusty_js_ast::VariableKind::Var) {
                        if slot < frame.locals.len() {
                            frame.locals[slot] = value.clone();
                        }
                        if let Some(Some(cell)) = frame.local_cells.get(slot) {
                            *cell.borrow_mut() = value.clone();
                        }
                    }
                }
            }
        });
    }

    pub(super) fn sync_script_global_cells_reachable_from_global(
        &self,
        global: ObjectRef,
        name: &str,
        value: &Value,
    ) {

        if !self.script_global_var_captures_exist() {
            return;
        }
        let mut seen = std::collections::HashSet::new();
        let mut stack = vec![global];
        while let Some(id) = stack.pop() {
            if !seen.insert(id) || seen.len() > 4096 {
                continue;
            }

            if self.heap.get(id).is_none() {
                continue;
            }
            let mut next = Vec::new();
            {
                let obj = self.obj(id);
                if let crate::value::InternalKind::Closure(c) = &obj.internal_kind {
                    for (slot, binding) in c.captured_bindings.iter().enumerate() {
                        if matches!(
                            binding,
                            CapturedBinding::ScriptGlobalVar { name: n } if n == name
                        ) {
                            if let Some(cell) = c.upvalues.get(slot) {
                                *cell.borrow_mut() = value.clone();
                            }
                        }
                    }
                }

                if !obj.has_own_str("__weak_collection_storage") {
                    for (key, desc) in &obj.properties {
                        if key.as_str() == "__weakref_target" {
                            continue;
                        }
                        if let Value::Object(child) = &desc.value {
                            next.push(*child);
                        }
                        if let Some(Value::Object(child)) = &desc.getter {
                            next.push(*child);
                        }
                        if let Some(Value::Object(child)) = &desc.setter {
                            next.push(*child);
                        }
                    }
                }
            }
            stack.extend(next);
        }
    }

    pub(crate) fn global_binding_exists_snapshot(&self, name: &str) -> bool {
        self.global_lexical_contains(name)
            || self
                .global_object
                .map(|gt| self.obj(gt).has_own_str(name))
                .unwrap_or(false)
            || self.engine_helpers.contains_key(name)
    }

    pub(crate) fn strict_store_global_if_resolved(
        &mut self,
        name: &str,
        was_resolved: bool,
        value: Value,
    ) -> Result<(), RuntimeError> {
        if !was_resolved {
            return Err(RuntimeError::ReferenceError(format!(
                "{} is not defined",
                name
            )));
        }
        if self.global_lexical_contains(name) {
            if self.global_lexical_is_immutable(name) {
                return Err(RuntimeError::TypeError(format!(
                    "Assignment to constant global binding '{}'",
                    name
                )));
            }
            self.set_global_lexical_binding(name.to_string(), value);
        } else {
            let gt = self
                .global_object
                .expect("global_object eager-allocated in Runtime::new");
            if self.obj(gt).has_own_str(name) {
                self.object_set_strict(gt, name.to_string(), value)?;
            } else {
                return Err(RuntimeError::ReferenceError(format!(
                    "{} is not defined",
                    name
                )));
            }
        }
        Ok(())
    }
}
