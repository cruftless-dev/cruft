use super::object_property_ops::is_wellknown_symbol_lookup;
use super::runtime_profiles::{
    record_setindex_phase_profile, record_setindex_timing_profile, setindex_timing_profile_enabled,
    SetIndexPhaseClass, SetIndexTimingClass,
};
use super::{property_key, Runtime, RuntimeError};
use crate::value::{JsString, ObjectRef, PropertyKey, Value};
use std::rc::Rc;

pub(super) fn apply_proxy_has_invariant(
    rt: &Runtime,
    target_id: ObjectRef,
    key_value: &Value,
    trap_has: bool,
) -> Result<(), RuntimeError> {
    if trap_has {
        return Ok(());
    }
    let key_pk = property_key(key_value);
    let key = key_pk.as_str();
    if matches!(key_pk, PropertyKey::String(_)) && rt.obj(target_id).shape_get(key).is_some() {
        if !rt.obj(target_id).extensible {
            return Err(RuntimeError::TypeError(
                "Proxy 'has' trap returned false for an own property of a non-extensible target"
                    .into(),
            ));
        }
    } else if let Some(d) = rt.get_own_property_descriptor_pk(target_id, &key_pk) {
        if !d.configurable {
            return Err(RuntimeError::TypeError(
                "Proxy 'has' trap returned false for a non-configurable own property of target"
                    .into(),
            ));
        }
        if !rt.obj(target_id).extensible {
            return Err(RuntimeError::TypeError(
                "Proxy 'has' trap returned false for an own property of a non-extensible target"
                    .into(),
            ));
        }
    }
    Ok(())
}

pub(super) fn apply_proxy_get_invariant(
    rt: &Runtime,
    target_id: ObjectRef,
    key_value: &Value,
    trap_result: &Value,
) -> Result<(), RuntimeError> {
    let key_pk = property_key(key_value);
    if let Some(d) = rt.get_own_property_descriptor_pk(target_id, &key_pk) {
        if !d.configurable {
            let has_getter = matches!(&d.getter, Some(g) if !matches!(g, Value::Undefined));
            let is_accessor = d.getter.is_some() || d.setter.is_some();
            if !is_accessor
                && !d.writable
                && !crate::abstract_ops::same_value(trap_result, &d.value)
            {
                return Err(RuntimeError::TypeError(
                    "Proxy 'get' trap returned a value inconsistent with the non-configurable non-writable own data property of target".into()));
            }
            if is_accessor && !has_getter && !matches!(trap_result, Value::Undefined) {
                return Err(RuntimeError::TypeError(
                    "Proxy 'get' trap returned a non-undefined value for a non-configurable accessor property with undefined getter on target".into()));
            }
        }
    }
    Ok(())
}

pub(super) fn apply_proxy_set_invariant(
    rt: &Runtime,
    target_id: ObjectRef,
    key_value: &Value,
    value: &Value,
    trap_ok: bool,
) -> Result<(), RuntimeError> {
    if !trap_ok {
        return Ok(());
    }
    let key_pk = property_key(key_value);
    if let Some(d) = rt.get_own_property_descriptor_pk(target_id, &key_pk) {
        if !d.configurable {
            let has_setter = matches!(&d.setter, Some(s) if !matches!(s, Value::Undefined));
            let is_accessor = d.getter.is_some() || d.setter.is_some();
            if !is_accessor
                && !d.writable
                && !crate::abstract_ops::is_strictly_equal(value, &d.value)
            {
                return Err(RuntimeError::TypeError(
                    "Proxy 'set' trap returned true for a non-configurable non-writable own data property whose value differs".into()));
            }
            if is_accessor && !has_setter {
                return Err(RuntimeError::TypeError(
                    "Proxy 'set' trap returned true for a non-configurable accessor own property with undefined setter".into()));
            }
        }
    }
    Ok(())
}

pub(super) fn apply_proxy_delete_invariant(
    rt: &Runtime,
    target_id: ObjectRef,
    key: &str,
    trap_deleted: bool,
) -> Result<(), RuntimeError> {
    if !trap_deleted {
        return Ok(());
    }
    if rt.obj(target_id).shape_get(key).is_some() {
        if !rt.obj(target_id).extensible {
            return Err(RuntimeError::TypeError(
                "Proxy 'deleteProperty' trap returned true for an own property of a non-extensible target".into()));
        }
    } else if let Some(d) = rt.obj(target_id).get_own(key) {
        if !d.configurable {
            return Err(RuntimeError::TypeError(
                "Proxy 'deleteProperty' trap returned true for a non-configurable own property of target".into()));
        }
        if !rt.obj(target_id).extensible {
            return Err(RuntimeError::TypeError(
                "Proxy 'deleteProperty' trap returned true for an own property of a non-extensible target".into()));
        }
    }
    Ok(())
}

impl Runtime {
    pub(super) fn dispatch_getprop_proxy_get(
        &mut self,
        proxy_id: ObjectRef,
        key: &str,
        receiver: &Value,
    ) -> Result<Option<Value>, RuntimeError> {
        let Some((target, handler)) = self.proxy_target_handler_checked(proxy_id)? else {
            return Ok(None);
        };
        let well_known_get = if is_wellknown_symbol_lookup(key) {
            let short = key.strip_prefix("@@").unwrap_or(key);
            match self.global_get("Symbol") {
                Value::Object(sid) => match self.object_get(sid, short) {
                    Value::Symbol(rc) => {
                        Some(self.spec_get_pk(proxy_id, &PropertyKey::Symbol(rc))?)
                    }
                    _ => None,
                },
                _ => None,
            }
        } else {
            None
        };
        if let Some(value) = well_known_get {
            return Ok(Some(value));
        }
        let trap = self.proxy_trap_get(handler, "get")?;
        if matches!(trap, Value::Object(_)) {
            let trap_result = self.call_function(
                trap,
                Value::Object(handler),
                vec![
                    Value::Object(target),
                    Value::String(Rc::new(JsString::from(key.to_string()))),
                    receiver.clone(),
                ],
            )?;
            let key_value = Value::String(Rc::new(JsString::from(key.to_string())));
            self.apply_proxy_get_invariant(target, &key_value, &trap_result)?;
            Ok(Some(trap_result))
        } else {
            let key_value = Value::String(Rc::new(JsString::from(key.to_string())));
            self.reflect_get_via_receiver(&Value::Object(target), &key_value, receiver)
                .map(Some)
        }
    }

    pub(super) fn dispatch_getindex_proxy_get(
        &mut self,
        proxy_id: ObjectRef,
        key_pk: &PropertyKey,
    ) -> Result<Option<Value>, RuntimeError> {
        let Some((target, handler)) = self.proxy_target_handler_checked(proxy_id)? else {
            return Ok(None);
        };
        if self.runtime_churn_trace {
            self.runtime_churn.proxy_get_dispatches += 1;
        }
        let key_box_t0 = if self.runtime_churn_trace {
            Some(std::time::Instant::now())
        } else {
            None
        };
        let key_value = match key_pk {
            PropertyKey::Symbol(rc) => Value::Symbol(rc.clone()),
            PropertyKey::String(s) => Value::String(Rc::new(JsString::from(s.clone()))),
        };
        if let Some(t0) = key_box_t0 {
            self.runtime_churn.proxy_get_key_box_ns += t0.elapsed().as_nanos();
        }
        let trap_t0 = if self.runtime_churn_trace {
            Some(std::time::Instant::now())
        } else {
            None
        };
        let trap = match self.proxy_trap_get_own_data_fast(handler, "get") {
            Some(trap) if !matches!(trap, Value::Null) => trap,
            Some(_) => Value::Undefined,
            None => self.proxy_trap_get(handler, "get")?,
        };
        if let Some(t0) = trap_t0 {
            self.runtime_churn.proxy_get_trap_lookup_ns += t0.elapsed().as_nanos();
        }
        if matches!(trap, Value::Object(_)) {
            let fact_t0 = if self.runtime_churn_trace {
                Some(std::time::Instant::now())
            } else {
                None
            };
            if let Some(fast_result) =
                self.try_array_proxy_index_guard_trap_fast(&trap, target, key_pk, &key_value)?
            {
                if let Some(t0) = fact_t0 {
                    self.runtime_churn.proxy_get_fact_guard_ns += t0.elapsed().as_nanos();
                }
                if self.runtime_churn_trace {
                    self.runtime_churn.proxy_get_fast_hits += 1;
                }
                Ok(Some(fast_result))
            } else {
                if let Some(t0) = fact_t0 {
                    self.runtime_churn.proxy_get_fact_guard_ns += t0.elapsed().as_nanos();
                }
                if self.runtime_churn_trace {
                    self.runtime_churn.proxy_get_fast_misses += 1;
                }
                let call_t0 = if self.runtime_churn_trace {
                    Some(std::time::Instant::now())
                } else {
                    None
                };
                let trap_result = self.call_function(
                    trap,
                    Value::Object(handler),
                    vec![
                        Value::Object(target),
                        key_value.clone(),
                        Value::Object(proxy_id),
                    ],
                )?;
                if let Some(t0) = call_t0 {
                    self.runtime_churn.proxy_get_call_ns += t0.elapsed().as_nanos();
                }
                let invariant_t0 = if self.runtime_churn_trace {
                    Some(std::time::Instant::now())
                } else {
                    None
                };
                self.apply_proxy_get_invariant(target, &key_value, &trap_result)?;
                if let Some(t0) = invariant_t0 {
                    self.runtime_churn.proxy_get_invariant_ns += t0.elapsed().as_nanos();
                }
                Ok(Some(trap_result))
            }
        } else {
            self.reflect_get_via_receiver(
                &Value::Object(target),
                &key_value,
                &Value::Object(proxy_id),
            )
            .map(Some)
        }
    }

    pub(super) fn try_dispatch_setprop_proxy_set(
        &mut self,
        proxy_id: ObjectRef,
        key: &str,
        value: &Value,
        effective_strict: bool,
    ) -> Result<bool, RuntimeError> {
        let Some((target, handler)) = self.proxy_target_handler_checked(proxy_id)? else {
            return Ok(false);
        };
        let trap = self.proxy_trap_get(handler, "set")?;
        if matches!(trap, Value::Object(_)) {
            let trap_result = self.call_function(
                trap,
                Value::Object(handler),
                vec![
                    Value::Object(target),
                    Value::String(Rc::new(JsString::from(key.to_string()))),
                    value.clone(),
                    Value::Object(proxy_id),
                ],
            )?;
            let key_value = Value::String(Rc::new(JsString::from(key.to_string())));
            self.apply_proxy_set_invariant(
                target,
                &key_value,
                value,
                crate::abstract_ops::to_boolean(&trap_result),
            )?;
        } else {
            let key_value = Value::String(Rc::new(JsString::from(key.to_string())));
            let accepted = self.reflect_set_via_receiver(
                &Value::Object(target),
                &key_value,
                value,
                &Value::Object(proxy_id),
            )?;
            if effective_strict && !crate::abstract_ops::to_boolean(&accepted) {
                return Err(RuntimeError::TypeError(format!(
                    "Cannot assign to read-only property '{}'",
                    key
                )));
            }
        }
        Ok(true)
    }

    pub(super) fn try_dispatch_setindex_direct_proxy_set(
        &mut self,
        proxy_id: ObjectRef,
        key_pk: &PropertyKey,
        key_value: &Value,
        value: &Value,
        effective_strict: bool,
    ) -> Result<bool, RuntimeError> {
        let timing_start = setindex_timing_profile_enabled().then(std::time::Instant::now);
        let proxy_dispatch = self.proxy_target_handler_checked(proxy_id)?;
        if let Some(start) = timing_start {
            record_setindex_timing_profile(
                SetIndexTimingClass::ProxyCheck,
                start.elapsed().as_nanos() as u64,
            );
        }
        let Some((target, handler)) = proxy_dispatch else {
            return Ok(false);
        };
        record_setindex_phase_profile(SetIndexPhaseClass::Proxy);
        let trap = self.proxy_trap_get(handler, "set")?;
        if matches!(trap, Value::Object(_)) {
            let r = self.call_function(
                trap,
                Value::Object(handler),
                vec![
                    Value::Object(target),
                    key_value.clone(),
                    value.clone(),
                    Value::Object(proxy_id),
                ],
            )?;
            self.apply_proxy_set_invariant(
                target,
                key_value,
                value,
                crate::abstract_ops::to_boolean(&r),
            )?;
        } else {
            let kv = match key_pk {
                PropertyKey::Symbol(rc) => Value::Symbol(rc.clone()),
                PropertyKey::String(s) => Value::String(Rc::new(JsString::from(s.clone()))),
            };
            let accepted = self.reflect_set_via_receiver(
                &Value::Object(target),
                &kv,
                value,
                &Value::Object(proxy_id),
            )?;
            if effective_strict && !crate::abstract_ops::to_boolean(&accepted) {
                return Err(RuntimeError::TypeError(format!(
                    "Cannot assign to read-only property '{}'",
                    key_pk.as_str()
                )));
            }
        }
        Ok(true)
    }

    pub(super) fn try_dispatch_setprop_proxy_chain_set(
        &mut self,
        receiver_id: ObjectRef,
        key: &str,
        value: &Value,
        effective_strict: bool,
    ) -> Result<bool, RuntimeError> {
        if !self.chain_has_proxy(receiver_id) {
            return Ok(false);
        }
        self.set_with_proxy_chain(
            receiver_id,
            key,
            value.clone(),
            receiver_id,
            effective_strict,
        )?;
        Ok(true)
    }

    pub(super) fn try_dispatch_setindex_proxy_chain_set(
        &mut self,
        receiver_id: ObjectRef,
        key_pk: &PropertyKey,
        key_value: &Value,
        key: &str,
        value: &Value,
        effective_strict: bool,
    ) -> Result<bool, RuntimeError> {
        if !self.chain_has_proxy(receiver_id) {
            return Ok(false);
        }
        record_setindex_phase_profile(SetIndexPhaseClass::ChainProxy);
        let timing_start = setindex_timing_profile_enabled().then(std::time::Instant::now);
        if matches!(key_pk, PropertyKey::Symbol(_)) {
            let accepted = self.reflect_set_via_receiver(
                &Value::Object(receiver_id),
                key_value,
                value,
                &Value::Object(receiver_id),
            )?;
            if effective_strict && !crate::abstract_ops::to_boolean(&accepted) {
                return Err(RuntimeError::TypeError(format!(
                    "Cannot assign to read-only property '{}'",
                    key
                )));
            }
        } else {
            self.set_with_proxy_chain(
                receiver_id,
                key,
                value.clone(),
                receiver_id,
                effective_strict,
            )?;
        }
        if let Some(start) = timing_start {
            record_setindex_timing_profile(
                SetIndexTimingClass::ChainProxy,
                start.elapsed().as_nanos() as u64,
            );
        }
        Ok(true)
    }

    pub fn apply_proxy_define_property_invariant(
        &mut self,
        target_id: ObjectRef,
        key_v: &Value,
        desc: &Value,
    ) -> Result<(), RuntimeError> {

        let key_pk = property_key(key_v);
        let key = key_pk.as_str().to_string();
        let desc_obj = match desc {
            Value::Object(_) => desc.clone(),
            _ => return Ok(()),
        };

        let desc_has_configurable = self.has_property_via(&desc_obj, "configurable");
        let desc_configurable = if desc_has_configurable {
            crate::abstract_ops::to_boolean(&self.spec_get(&desc_obj, "configurable")?)
        } else {
            true
        };
        let desc_has_writable = self.has_property_via(&desc_obj, "writable");
        let desc_writable = if desc_has_writable {
            crate::abstract_ops::to_boolean(&self.spec_get(&desc_obj, "writable")?)
        } else {
            true
        };
        let desc_has_enumerable = self.has_property_via(&desc_obj, "enumerable");
        let desc_enumerable = if desc_has_enumerable {
            crate::abstract_ops::to_boolean(&self.spec_get(&desc_obj, "enumerable")?)
        } else {
            true
        };
        let desc_has_value = self.has_property_via(&desc_obj, "value");
        let desc_value = if desc_has_value {
            self.spec_get(&desc_obj, "value")?
        } else {
            Value::Undefined
        };
        let desc_has_get = self.has_property_via(&desc_obj, "get");
        let desc_getter = if desc_has_get {
            self.spec_get(&desc_obj, "get")?
        } else {
            Value::Undefined
        };
        let desc_has_set = self.has_property_via(&desc_obj, "set");
        let desc_setter = if desc_has_set {
            self.spec_get(&desc_obj, "set")?
        } else {
            Value::Undefined
        };
        let setting_config_false = desc_has_configurable && !desc_configurable;
        let target_d = match &key_pk {
            PropertyKey::Symbol(rc) => self.obj(target_id).get_own_symbol(rc).cloned(),
            PropertyKey::String(s) => self.obj(target_id).get_own(s).cloned(),
        };
        let extensible = self.obj(target_id).extensible;
        match target_d {
            None => {
                if !extensible {
                    return Err(RuntimeError::TypeError(format!(
                        "Proxy 'defineProperty' trap returned true for adding property '{}' to non-extensible target", key)));
                }
                if setting_config_false {
                    return Err(RuntimeError::TypeError(format!(
                        "Proxy 'defineProperty' trap returned true for defining non-configurable property '{}' on target without one", key)));
                }
            }
            Some(td) => {
                if setting_config_false && td.configurable {
                    return Err(RuntimeError::TypeError(format!(
                        "Proxy 'defineProperty' trap returned true for defining non-configurable property '{}' which is configurable in target", key)));
                }

                if !td.configurable && desc_has_configurable && desc_configurable {
                    return Err(RuntimeError::TypeError(format!(
                        "Proxy 'defineProperty' trap returned true for making non-configurable property '{}' configurable", key)));
                }
                let is_data = td.getter.is_none() && td.setter.is_none();
                if !td.configurable {
                    if desc_has_enumerable && desc_enumerable != td.enumerable {
                        return Err(RuntimeError::TypeError(format!(
                            "Proxy 'defineProperty' trap returned true for changing enumerable on non-configurable property '{}'", key)));
                    }
                    let desc_is_accessor = desc_has_get || desc_has_set;
                    let desc_is_data = desc_has_value || desc_has_writable;
                    if is_data && desc_is_accessor {
                        return Err(RuntimeError::TypeError(format!(
                            "Proxy 'defineProperty' trap returned true for redefining non-configurable data property '{}' as accessor", key)));
                    }
                    if !is_data && desc_is_data {
                        return Err(RuntimeError::TypeError(format!(
                            "Proxy 'defineProperty' trap returned true for redefining non-configurable accessor property '{}' as data", key)));
                    }
                    if !is_data {
                        let target_getter = td.getter.as_ref().unwrap_or(&Value::Undefined);
                        if desc_has_get
                            && !crate::abstract_ops::same_value(&desc_getter, target_getter)
                        {
                            return Err(RuntimeError::TypeError(format!(
                                "Proxy 'defineProperty' trap returned true for changing getter on non-configurable accessor property '{}'", key)));
                        }
                        let target_setter = td.setter.as_ref().unwrap_or(&Value::Undefined);
                        if desc_has_set
                            && !crate::abstract_ops::same_value(&desc_setter, target_setter)
                        {
                            return Err(RuntimeError::TypeError(format!(
                                "Proxy 'defineProperty' trap returned true for changing setter on non-configurable accessor property '{}'", key)));
                        }
                    }
                }
                if is_data && !td.configurable && td.writable && desc_has_writable && !desc_writable
                {
                    return Err(RuntimeError::TypeError(format!(
                        "Proxy 'defineProperty' trap returned true for defining property '{}' as non-writable while target's is non-configurable data + writable", key)));
                }

                if is_data && !td.configurable && !td.writable {
                    if desc_has_writable && desc_writable {
                        return Err(RuntimeError::TypeError(format!(
                            "Proxy 'defineProperty' trap returned true for making non-configurable non-writable property '{}' writable", key)));
                    }
                    if desc_has_value && !crate::abstract_ops::same_value(&desc_value, &td.value) {
                        return Err(RuntimeError::TypeError(format!(
                            "Proxy 'defineProperty' trap returned true for changing the value of non-configurable non-writable property '{}'", key)));
                    }
                }
            }
        }
        Ok(())
    }

    pub fn apply_proxy_get_own_property_descriptor_invariant(
        &mut self,
        target_id: ObjectRef,
        key_value: &Value,
        trap_result: &Value,
    ) -> Result<Value, RuntimeError> {
        let _roots = self.push_temporary_value_roots(&[
            Value::Object(target_id),
            key_value.clone(),
            trap_result.clone(),
        ]);

        let key_pk = property_key(key_value);
        let key_display: String = match key_value {
            Value::Symbol(s) => s.as_str().to_string(),
            Value::String(s) => s.as_str().to_string(),
            other => crate::abstract_ops::to_string(other).as_str().to_string(),
        };
        let key = key_display.as_str();
        if !matches!(trap_result, Value::Object(_) | Value::Undefined) {
            return Err(RuntimeError::TypeError(
                "Proxy 'getOwnPropertyDescriptor' trap returned non-Object non-Undefined".into(),
            ));
        }
        if matches!(trap_result, Value::Undefined) {

            if matches!(key_pk, PropertyKey::String(_))
                && self.obj(target_id).shape_get(key).is_some()
            {
                if !self.obj(target_id).extensible {
                    return Err(RuntimeError::TypeError(format!(
                        "Proxy 'getOwnPropertyDescriptor' trap returned undefined for own property '{}' of non-extensible target", key)));
                }
            } else if let Some(td) = self.get_own_property_descriptor_pk(target_id, &key_pk) {
                if !td.configurable {
                    return Err(RuntimeError::TypeError(format!(
                        "Proxy 'getOwnPropertyDescriptor' trap returned undefined for non-configurable own property '{}' of target", key)));
                }
                if !self.obj(target_id).extensible {
                    return Err(RuntimeError::TypeError(format!(
                        "Proxy 'getOwnPropertyDescriptor' trap returned undefined for own property '{}' of non-extensible target", key)));
                }
            }
        }

        if matches!(trap_result, Value::Object(_)) {
            let mut target_desc = self.get_own_property_descriptor_pk(target_id, &key_pk);

            if key == "length"
                && matches!(
                    self.obj(target_id).internal_kind,
                    crate::value::InternalKind::Array
                )
            {
                if let Some(td) = target_desc.as_mut() {
                    td.configurable = false;
                    td.enumerable = false;
                }
            }
            let extensible = self.obj(target_id).extensible;
            let target_roots: Vec<Value> = target_desc
                .as_ref()
                .map(|d| {
                    vec![
                        d.value.clone(),
                        d.getter.clone().unwrap_or(Value::Undefined),
                        d.setter.clone().unwrap_or(Value::Undefined),
                    ]
                })
                .unwrap_or_default();
            let _target_roots = self.push_temporary_value_roots(&target_roots);
            let mut descriptor = self.to_property_descriptor_record(trap_result)?;
            if descriptor.is_accessor_descriptor() {
                descriptor.getter.get_or_insert(Value::Undefined);
                descriptor.setter.get_or_insert(Value::Undefined);
            } else {
                descriptor.value.get_or_insert(Value::Undefined);
                descriptor.writable.get_or_insert(false);
            }
            descriptor.enumerable.get_or_insert(false);
            descriptor.configurable.get_or_insert(false);
            let result_configurable = descriptor.configurable;

            if target_desc.is_none() && !extensible {
                return Err(RuntimeError::TypeError(format!(
                    "Proxy 'getOwnPropertyDescriptor' trap returned a descriptor for non-existent property '{key}' of non-extensible target")));
            }
            let result_writable = descriptor.writable;
            let result_enumerable = descriptor.enumerable;
            let result_has_value = descriptor.value.is_some();
            let result_value = &descriptor.value;
            let result_has_get = descriptor.getter.is_some();
            let result_getter = &descriptor.getter;
            let result_has_set = descriptor.setter.is_some();
            let result_setter = &descriptor.setter;

            if !result_configurable.unwrap_or(false) {
                match &target_desc {
                    None => {
                        return Err(RuntimeError::TypeError(format!(
                            "Proxy 'getOwnPropertyDescriptor' trap reported non-configurable for non-existent property '{key}'")))
                    }
                    Some(td) if td.configurable => {
                        return Err(RuntimeError::TypeError(format!(
                            "Proxy 'getOwnPropertyDescriptor' trap reported non-configurable for configurable property '{key}' of target")))
                    }
                    Some(td) => {
                        if let Some(enumerable) = result_enumerable {
                            if enumerable != td.enumerable {
                                return Err(RuntimeError::TypeError(format!(
                                    "Proxy 'getOwnPropertyDescriptor' trap reported different enumerable for non-configurable property '{key}' of target")));
                            }
                        }
                        let target_is_accessor = td.getter.is_some() || td.setter.is_some();
                        let result_is_accessor = result_has_get || result_has_set;
                        let result_is_data = result_has_value || result_writable.is_some();
                        if target_is_accessor && result_is_data {
                            return Err(RuntimeError::TypeError(format!(
                                "Proxy 'getOwnPropertyDescriptor' trap reported data descriptor for non-configurable accessor property '{key}' of target")));
                        }
                        if !target_is_accessor && result_is_accessor {
                            return Err(RuntimeError::TypeError(format!(
                                "Proxy 'getOwnPropertyDescriptor' trap reported accessor descriptor for non-configurable data property '{key}' of target")));
                        }
                        if result_writable == Some(false) && td.writable {
                            return Err(RuntimeError::TypeError(format!(
                                "Proxy 'getOwnPropertyDescriptor' trap reported non-configurable, non-writable for writable property '{key}' of target")));
                        }
                        if !target_is_accessor && !td.writable {
                            if result_writable == Some(true) {
                                return Err(RuntimeError::TypeError(format!(
                                    "Proxy 'getOwnPropertyDescriptor' trap reported writable for non-configurable non-writable property '{key}' of target")));
                            }
                            if let Some(result_value) = &result_value {
                                if !crate::abstract_ops::same_value(result_value, &td.value) {
                                    return Err(RuntimeError::TypeError(format!(
                                        "Proxy 'getOwnPropertyDescriptor' trap reported different value for non-configurable non-writable property '{key}' of target")));
                                }
                            }
                        }
                        if target_is_accessor {
                            if let Some(result_getter) = &result_getter {
                                let target_getter = td.getter.as_ref().unwrap_or(&Value::Undefined);
                                if !crate::abstract_ops::same_value(result_getter, target_getter) {
                                    return Err(RuntimeError::TypeError(format!(
                                        "Proxy 'getOwnPropertyDescriptor' trap reported different getter for non-configurable accessor property '{key}' of target")));
                                }
                            }
                            if let Some(result_setter) = &result_setter {
                                let target_setter = td.setter.as_ref().unwrap_or(&Value::Undefined);
                                if !crate::abstract_ops::same_value(result_setter, target_setter) {
                                    return Err(RuntimeError::TypeError(format!(
                                        "Proxy 'getOwnPropertyDescriptor' trap reported different setter for non-configurable accessor property '{key}' of target")));
                                }
                            }
                        }
                    }
                }
            }

            if result_configurable == Some(true) {
                if let Some(td) = &target_desc {
                    if !td.configurable {
                        return Err(RuntimeError::TypeError(format!(
                            "Proxy 'getOwnPropertyDescriptor' trap reported configurable for non-configurable property '{key}' of target")));
                    }
                }
            }
            return self.from_property_descriptor_object(&descriptor);
        }
        Ok(Value::Undefined)
    }

    pub fn apply_proxy_own_keys_invariants(
        &mut self,
        trap_result: &Value,
        target_id: ObjectRef,
    ) -> Result<Vec<Value>, RuntimeError> {

        match trap_result {
            Value::Object(_) => {}
            _ => {
                return Err(RuntimeError::TypeError(
                    "Proxy 'ownKeys' trap returned non-Object".into(),
                ))
            }
        }
        let len = {
            let v = self.read_property_via(trap_result, "length")?;
            crate::abstract_ops::to_number(&v) as usize
        };
        let mut trap_keys: Vec<Value> = Vec::with_capacity(len);
        let mut seen = std::collections::HashSet::new();
        for i in 0..len {
            let k = self.read_property_via(trap_result, &i.to_string())?;
            match &k {
                Value::String(s) => {
                    if !seen.insert(format!("S:{}", s.as_str())) {
                        return Err(RuntimeError::TypeError(
                            "Proxy 'ownKeys' trap returned duplicate keys".into(),
                        ));
                    }
                }
                Value::Symbol(s) => {
                    if !seen.insert(format!("Y:{}", s.as_str())) {
                        return Err(RuntimeError::TypeError(
                            "Proxy 'ownKeys' trap returned duplicate keys".into(),
                        ));
                    }
                }
                _ => {
                    return Err(RuntimeError::TypeError(
                        "Proxy 'ownKeys' trap result must contain only property keys".into(),
                    ))
                }
            }
            trap_keys.push(k);
        }

        let extensible = self.obj(target_id).extensible;
        let target_keys: Vec<(String, bool)> = {
            let o = self.obj(target_id);
            let mut out: Vec<(String, bool)> = Vec::new();
            if matches!(o.internal_kind, crate::value::InternalKind::Array) {
                out.push(("length".to_string(), false));
            }
            if let Some(shape) = o.shape.as_ref() {
                for (name, _) in shape.iter_slots() {
                    out.push((name.to_string(), true));
                }
            }
            out.extend(
                o.properties
                    .iter()
                    .map(|(k, d)| (k.to_string_content(), d.configurable)),
            );
            out
        };
        let target_nonconf: std::collections::HashSet<String> = target_keys
            .iter()
            .filter(|(_, c)| !c)
            .map(|(k, _)| k.clone())
            .collect();

        let trap_key_strs: std::collections::HashSet<String> = trap_keys
            .iter()
            .filter_map(|v| match v {
                Value::String(s) => Some(s.as_str().to_string()),
                Value::Symbol(s) => Some(s.as_str().to_string()),
                _ => None,
            })
            .collect();
        for k in &target_nonconf {
            if !trap_key_strs.contains(k) {
                if matches!(
                    self.obj(target_id).internal_kind,
                    crate::value::InternalKind::Array
                ) && k == "length"
                {
                    return Err(RuntimeError::TypeError(
                        "'ownKeys' on proxy: trap result did not include 'length'".into(),
                    ));
                }
                return Err(RuntimeError::TypeError(format!(
                    "Proxy 'ownKeys' trap result must include non-configurable target key '{}'",
                    k
                )));
            }
        }

        if !extensible {
            let target_all: std::collections::HashSet<String> =
                target_keys.iter().map(|(k, _)| k.clone()).collect();
            for k in &target_all {
                if !trap_key_strs.contains(k) {
                    return Err(RuntimeError::TypeError(format!(
                        "Proxy 'ownKeys' trap result missing target key '{}' (non-extensible target)", k)));
                }
            }
            for k in &trap_key_strs {
                if !target_all.contains(k) {
                    return Err(RuntimeError::TypeError(format!(
                        "Proxy 'ownKeys' trap result added key '{}' to non-extensible target",
                        k
                    )));
                }
            }
        }
        Ok(trap_keys)
    }

    pub fn apply_proxy_has_invariant(
        &self,
        target_id: ObjectRef,
        key_value: &Value,
        trap_has: bool,
    ) -> Result<(), RuntimeError> {
        apply_proxy_has_invariant(self, target_id, key_value, trap_has)
    }

    pub fn apply_proxy_get_invariant(
        &self,
        target_id: ObjectRef,
        key_value: &Value,
        trap_result: &Value,
    ) -> Result<(), RuntimeError> {
        apply_proxy_get_invariant(self, target_id, key_value, trap_result)
    }

    pub fn apply_proxy_set_invariant(
        &self,
        target_id: ObjectRef,
        key_value: &Value,
        value: &Value,
        trap_ok: bool,
    ) -> Result<(), RuntimeError> {
        apply_proxy_set_invariant(self, target_id, key_value, value, trap_ok)
    }

    pub fn apply_proxy_delete_invariant(
        &self,
        target_id: ObjectRef,
        key: &str,
        trap_deleted: bool,
    ) -> Result<(), RuntimeError> {
        apply_proxy_delete_invariant(self, target_id, key, trap_deleted)
    }

    pub fn proxy_target_handler(&self, id: ObjectRef) -> Option<(ObjectRef, ObjectRef)> {
        if let crate::value::InternalKind::Proxy(p) = &self.obj(id).internal_kind {
            Some((p.target, p.handler))
        } else {
            None
        }
    }

    pub fn proxy_is_revoked(&self, id: ObjectRef) -> bool {
        matches!(&self.obj(id).internal_kind,
            crate::value::InternalKind::Proxy(p) if p.revoked)
    }

    pub fn proxy_target_handler_checked(
        &self,
        id: ObjectRef,
    ) -> Result<Option<(ObjectRef, ObjectRef)>, RuntimeError> {
        if let crate::value::InternalKind::Proxy(p) = &self.obj(id).internal_kind {
            if p.revoked {
                return Err(RuntimeError::TypeError(
                    "Cannot perform operation on a revoked Proxy".into(),
                ));
            }
            return Ok(Some((p.target, p.handler)));
        }
        Ok(None)
    }

    pub(super) fn proxy_trap_get(
        &mut self,
        handler: ObjectRef,
        name: &str,
    ) -> Result<Value, RuntimeError> {
        let name_v = Value::String(Rc::new(crate::value::JsString::from(name.to_string())));
        let trap = {
            let _roots = self.push_temporary_value_roots(&[Value::Object(handler), name_v.clone()]);
            self.reflect_get_via(&Value::Object(handler), &name_v)?
        };

        if matches!(trap, Value::Null | Value::Undefined) {
            return Ok(Value::Undefined);
        }

        if !self.is_callable(&trap) {
            let val_render = self.diagnostic_no_side_effects_string(&trap);
            let handler_render = self.diagnostic_no_side_effects_string(&Value::Object(handler));
            return Err(RuntimeError::TypeError(format!(
                "'{val_render}' returned for property '{name}' of object '{handler_render}' is not a function"
            )));
        }
        Ok(trap)
    }

    pub fn diagnostic_no_side_effects_string(&mut self, value: &Value) -> String {
        match value {
            Value::Number(n) => crate::abstract_ops::number_to_string(*n),
            Value::String(s) => s.as_str().to_string(),
            Value::Boolean(b) => b.to_string(),
            Value::Null => "null".to_string(),
            Value::Undefined => "undefined".to_string(),
            Value::BigInt(b) => b.to_decimal(),
            Value::Symbol(s) => {
                let body = s
                    .as_str()
                    .strip_prefix("@@sym:")
                    .unwrap_or_else(|| s.as_str());
                let desc = if body
                    .chars()
                    .next()
                    .map(|c| c.is_ascii_digit())
                    .unwrap_or(false)
                {
                    body.split_once(':').map(|(_, d)| d).unwrap_or("")
                } else {
                    body
                };
                format!("Symbol({desc})")
            }
            Value::Object(id) => {
                if self.json_internalize_is_array(*id).unwrap_or(false) {
                    return "[object Array]".to_string();
                }

                let ordinary = match self.object_get(*id, "toString") {
                    Value::Object(actual) => matches!(
                        self.engine_helpers.get(&format!("__diagnostic_object_to_string:{actual:?}")),
                        Some(Value::Object(registered)) if *registered == actual
                    ),
                    _ => false,
                };
                if !ordinary {
                    return "[object Object]".to_string();
                }
                let ctor_name = match self.object_get(*id, "constructor") {
                    Value::Object(cid) => match self.object_get(cid, "name") {
                        Value::String(s) if !s.as_str().is_empty() => s.as_str().to_string(),
                        _ => "Object".to_string(),
                    },
                    _ => return "[object Object]".to_string(),
                };
                format!("#<{ctor_name}>")
            }
            _ => "Object".to_string(),
        }
    }

    pub(super) fn proxy_trap_get_own_data_fast(
        &self,
        handler: ObjectRef,
        name: &str,
    ) -> Option<Value> {
        let handler_obj = self.obj(handler);
        if let Some(v) = handler_obj.shape_get(name) {
            return Some(v.clone());
        }
        handler_obj
            .get_own(name)
            .filter(|desc| desc.getter.is_none() && desc.setter.is_none())
            .map(|desc| desc.value.clone())
    }

    pub(super) fn proxy_get_own_property_descriptor_for_key(
        &mut self,
        id: ObjectRef,
        key: &PropertyKey,
    ) -> Result<Option<Value>, RuntimeError> {
        let Some((target, handler)) = self.proxy_target_handler_checked(id)? else {
            return Ok(None);
        };
        let key_value = match key {
            PropertyKey::String(s) => {
                Value::String(std::rc::Rc::new(crate::value::JsString::from(s.clone())))
            }
            PropertyKey::Symbol(sym) => Value::Symbol(sym.clone()),
        };
        let trap = self.proxy_trap_get(handler, "getOwnPropertyDescriptor")?;
        let desc = if matches!(trap, Value::Object(_)) {
            let result = self.call_function(
                trap,
                Value::Object(handler),
                vec![Value::Object(target), key_value.clone()],
            )?;
            self.apply_proxy_get_own_property_descriptor_invariant(target, &key_value, &result)?
        } else {
            self.object_get_own_property_descriptor_via(&Value::Object(target), &key_value)?
        };
        Ok(Some(desc))
    }

    pub(super) fn proxy_get_own_property_descriptor_entries_via(
        &mut self,
        proxy: ObjectRef,
        target: ObjectRef,
        handler: ObjectRef,
    ) -> Result<Vec<(Value, Value)>, RuntimeError> {
        let keys_trap = self.proxy_trap_get(handler, "ownKeys")?;
        let keys = if matches!(keys_trap, Value::Object(_)) {
            let result = self.call_function(
                keys_trap,
                Value::Object(handler),
                vec![Value::Object(target)],
            )?;
            self.apply_proxy_own_keys_invariants(&result, target)?
        } else {

            let keys_arr = self.reflect_own_keys_via(&Value::Object(target))?;
            match keys_arr {
                Value::Object(arr_id) => {
                    let len = self.try_array_length(arr_id)?;
                    let mut collected = Vec::with_capacity(len);
                    for i in 0..len {
                        collected.push(self.object_get(arr_id, &i.to_string()));
                    }
                    collected
                }
                _ => Vec::new(),
            }
        };
        let mut entries = Vec::new();
        let proxy_roots = [Value::Object(proxy), Value::Object(target)];
        let _proxy_roots = self.push_temporary_value_roots(&proxy_roots);
        for key in keys {

            if !matches!(key, Value::String(_) | Value::Symbol(_)) {
                continue;
            }
            let key_root = key.clone();
            let loop_roots = [
                Value::Object(proxy),
                Value::Object(target),
                key_root.clone(),
            ];
            let _loop_roots = self.push_temporary_value_roots(&loop_roots);
            let desc_trap = self.proxy_trap_get(handler, "getOwnPropertyDescriptor")?;
            let desc = if matches!(desc_trap, Value::Object(_)) {
                let result = self.call_function(
                    desc_trap,
                    Value::Object(handler),
                    vec![Value::Object(target), key.clone()],
                )?;
                let result_roots = [
                    Value::Object(proxy),
                    Value::Object(target),
                    key_root.clone(),
                    result.clone(),
                ];
                let _result_roots = self.push_temporary_value_roots(&result_roots);
                self.apply_proxy_get_own_property_descriptor_invariant(target, &key, &result)?
            } else {
                self.object_get_own_property_descriptor_via(&Value::Object(target), &key)?
            };
            if !matches!(desc, Value::Undefined) {
                entries.push((key_root, desc));
            }
        }
        Ok(entries)
    }

    pub(super) fn proxy_get_own_property_descriptor_via(
        &mut self,
        target: ObjectRef,
        handler: ObjectRef,
        coerced_key: &Value,
        key_v: &Value,
    ) -> Result<Value, RuntimeError> {
        let trap = self.proxy_trap_get(handler, "getOwnPropertyDescriptor")?;
        if !matches!(trap, Value::Undefined) {
            if !self.is_callable(&trap) {
                return Err(RuntimeError::TypeError(
                    "Proxy 'getOwnPropertyDescriptor' trap is not callable".into(),
                ));
            }
            let trap_result = self.call_function(
                trap,
                Value::Object(handler),
                vec![Value::Object(target), coerced_key.clone()],
            )?;
            return self.apply_proxy_get_own_property_descriptor_invariant(
                target,
                coerced_key,
                &trap_result,
            );
        }
        self.object_get_own_property_descriptor_via(&Value::Object(target), key_v)
    }
}
