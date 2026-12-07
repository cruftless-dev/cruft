use super::object_property_ops::{is_hidden_promise_async_slot, wellknown_symbol_canonical_key};
use super::{module_namespace_property_hooks, Runtime, RuntimeError};
use crate::value::{InternalKind, Object, ObjectRef, PropertyDescriptor, PropertyKey, Value};
use std::rc::Rc;

pub(super) type ReflectedOwnStringDescriptorEntry = (
    String,
    Value,
    bool,
    bool,
    bool,
    Option<Value>,
    Option<Value>,
);

pub(super) type ReflectedOwnSymbolDescriptorEntry = (
    Rc<String>,
    Value,
    bool,
    bool,
    bool,
    Option<Value>,
    Option<Value>,
);

#[derive(Debug, Clone)]
pub(super) struct OdpDescriptor {
    pub(super) value: Option<Value>,
    pub(super) writable: Option<bool>,
    pub(super) enumerable: Option<bool>,
    pub(super) configurable: Option<bool>,
    pub(super) getter: Option<Value>,
    pub(super) setter: Option<Value>,
}

impl OdpDescriptor {
    pub(super) fn is_accessor_descriptor(&self) -> bool {
        self.getter.is_some() || self.setter.is_some()
    }

    pub(super) fn is_data_descriptor(&self) -> bool {
        self.value.is_some() || self.writable.is_some()
    }

    pub(super) fn is_generic_descriptor(&self) -> bool {
        !self.is_accessor_descriptor() && !self.is_data_descriptor()
    }
}

impl Runtime {
    fn process_env_define_error(&mut self, message: &str) -> RuntimeError {
        match crate::intrinsics::make_error_instance(self, "TypeError", message) {
            Some(error) => {
                self.object_set(
                    error,
                    "code".to_string(),
                    Value::String(Rc::new(crate::value::JsString::from(
                        "ERR_INVALID_OBJECT_DEFINE_PROPERTY",
                    ))),
                );
                RuntimeError::Thrown(Value::Object(error))
            }
            None => RuntimeError::TypeError(message.to_string()),
        }
    }

    pub(super) fn get_own_property_descriptor_pk(
        &self,
        target: ObjectRef,
        key: &crate::value::PropertyKey,
    ) -> Option<crate::value::PropertyDescriptor> {
        match key {
            crate::value::PropertyKey::String(s) => {
                if is_hidden_promise_async_slot(self.obj(target), s.as_str()) {

                    return None;
                }
                if matches!(
                    self.obj(target).internal_kind,
                    crate::value::InternalKind::ModuleNamespace
                ) {
                    if let Some(desc) =
                        module_namespace_property_hooks::export_descriptor(self, target, s)
                    {
                        return Some(desc);
                    }
                }
                self.obj(target).get_own(s).cloned().or_else(|| {
                    if self.obj(target).has_own_str(s) {
                        Some(crate::value::PropertyDescriptor {
                            value: self.object_get(target, s),
                            writable: true,
                            enumerable: true,
                            configurable: true,
                            getter: None,
                            setter: None,
                        })
                    } else {
                        None
                    }
                })
            }
            crate::value::PropertyKey::Symbol(rc) => self
                .obj(target)
                .properties
                .get(&crate::value::PropertyKey::Symbol(rc.clone()))
                .cloned()
                .or_else(|| {
                    self.obj(target)
                        .properties
                        .iter()
                        .find_map(|(pk, d)| match pk {
                            crate::value::PropertyKey::Symbol(existing)
                                if existing.as_str() == rc.as_str() =>
                            {
                                Some(d.clone())
                            }
                            _ => None,
                        })
                })
                .or_else(|| self.obj(target).get_own(rc.as_str()).cloned())
                .or_else(|| {
                    wellknown_symbol_canonical_key(rc.as_str())
                        .and_then(|canon| self.obj(target).get_own(&canon).cloned())
                }),
        }
    }

    pub fn object_define_property_via(
        &mut self,
        target_v: &Value,
        key_v: &Value,
        desc_v: &Value,
    ) -> Result<Value, RuntimeError> {
        let result = self.object_define_property_via_unintercepted(target_v, key_v, desc_v)?;

        if let Value::Object(target) = target_v {
            if let Some(context) = self
                .vm_context_for_backing_global(*target)
                .filter(|_| !self.vm_sync_in_progress)
            {
                let key = match key_v {
                    Value::String(s) => Some(s.as_str().to_string()),
                    _ => None,
                };
                if let Some(name) =
                    key.filter(|name| !crate::realm_adapter::is_engine_global_temp(name))
                {
                    let resulting = self.object_get_own_property_descriptor_via(target_v, key_v)?;
                    if matches!(resulting, Value::Object(_)) {
                        self.object_define_property_via_unintercepted(
                            &Value::Object(context),
                            key_v,
                            &resulting,
                        )?;
                        self.vm_live_keys.insert((context, name));
                    }
                }
            }
        }
        Ok(result)
    }

    fn object_define_property_via_unintercepted(
        &mut self,
        target_v: &Value,
        key_v: &Value,
        desc_v: &Value,
    ) -> Result<Value, RuntimeError> {
        let mut target = match target_v {
            Value::Object(id) => *id,
            other => {
                return Err(RuntimeError::TypeError(format!(
                    "Object.defineProperty: target must be an object (got {})",
                    match other {
                        Value::Undefined => "undefined",
                        Value::Null => "null",
                        Value::Boolean(_) => "boolean",
                        Value::Number(_) => "number",
                        Value::String(_) => "string",
                        _ => "other",
                    }
                )))
            }
        };
        let _entry_roots =
            self.push_temporary_value_roots(&[target_v.clone(), key_v.clone(), desc_v.clone()]);

        self.obj_mut(target).array_densify_migrate();

        let coerced_key = match key_v {
            Value::Object(_) => {
                let prim = self.to_primitive(key_v, "string")?;

                match prim {
                    Value::Symbol(_) => prim,
                    _ => Value::String(std::rc::Rc::new(crate::value::JsString::from(
                        crate::abstract_ops::to_string(&prim),
                    ))),
                }
            }
            other => other.clone(),
        };

        let key_pk = crate::interp::property_key(&coerced_key);
        let key = key_pk.as_str().to_string();
        let desc_id = match desc_v {
            Value::Object(id) => *id,
            _ => {
                return Err(RuntimeError::TypeError(
                    "Object.defineProperty: descriptor must be an object".into(),
                ))
            }
        };
        if let Some((proxy_target, handler)) = self.proxy_target_handler_checked(target)? {
            let trap = self.proxy_trap_get(handler, "defineProperty")?;
            if !matches!(trap, Value::Undefined) {
                if !self.is_callable(&trap) {
                    return Err(RuntimeError::TypeError(
                        "Proxy 'defineProperty' trap is not callable".into(),
                    ));
                }
                let trap_desc = self.proxy_define_property_descriptor_object(desc_v)?;
                let trap_result = self.call_function(
                    trap,
                    Value::Object(handler),
                    vec![
                        Value::Object(proxy_target),
                        coerced_key.clone(),
                        trap_desc.clone(),
                    ],
                )?;
                let accepted = self.value_to_boolean(&trap_result);
                if !accepted {
                    return Err(RuntimeError::TypeError(
                        "Proxy 'defineProperty' trap returned falsy".into(),
                    ));
                }
                self.apply_proxy_define_property_invariant(proxy_target, &coerced_key, &trap_desc)?;
                return Ok(Value::Boolean(true));
            }
            return self.object_define_property_via(
                &Value::Object(proxy_target),
                &coerced_key,
                desc_v,
            );
        }
        if matches!(key_pk, crate::value::PropertyKey::String(_))
            && self.deferred_module_namespace_should_trigger(target, &key)
        {
            self.trigger_deferred_module_namespace(target)?;
        }
        target = self.detach_current_realm_intrinsic_target_for_write(target);

        if key == "length"
            && matches!(
                self.obj(target).internal_kind,
                crate::value::InternalKind::Array
            )
        {
            return self.array_set_length_define_property_via(target, desc_id);
        }

        let has_get_key = self.has_property(desc_id, "get");
        let has_set_key = self.has_property(desc_id, "set");
        let getter = if has_get_key {
            self.read_property(desc_id, "get")?
        } else {
            Value::Undefined
        };
        let setter = if has_set_key {
            self.read_property(desc_id, "set")?
        } else {
            Value::Undefined
        };
        if has_get_key && !matches!(getter, Value::Undefined) && !self.is_callable(&getter) {
            return Err(RuntimeError::TypeError(
                "Invalid property descriptor: getter must be callable".into(),
            ));
        }
        if has_set_key && !matches!(setter, Value::Undefined) && !self.is_callable(&setter) {
            return Err(RuntimeError::TypeError(
                "Invalid property descriptor: setter must be callable".into(),
            ));
        }
        let has_value_key =
            self.has_property(desc_id, "value") || self.has_property(desc_id, "writable");
        let has_accessor_key = has_get_key || has_set_key;
        if has_value_key && has_accessor_key {
            return Err(RuntimeError::TypeError(
                "Invalid property descriptor: cannot both specify accessors and a value or writable attribute".into()));
        }
        let read_bool_via = |rt: &mut Runtime, name: &str| -> Result<Option<bool>, RuntimeError> {
            if !rt.has_property(desc_id, name) {
                return Ok(None);
            }
            let v = rt.read_property(desc_id, name)?;
            Ok(Some(crate::abstract_ops::to_boolean(&v)))
        };
        let has_value = self.has_property(desc_id, "value");
        let writable = read_bool_via(self, "writable")?;
        let enumerable = read_bool_via(self, "enumerable")?;
        let configurable = read_bool_via(self, "configurable")?;

        if let Some(result) = self.typed_array_define_property_integer_index_via(
            target,
            &key,
            desc_id,
            has_get_key || has_set_key,
            has_value,
            writable,
            enumerable,
            configurable,
        )? {
            return Ok(result);
        }

        let mut desc = OdpDescriptor {
            value: if has_value {
                Some(self.read_property(desc_id, "value")?)
            } else {
                None
            },
            writable,
            enumerable,
            configurable,
            getter: if has_get_key { Some(getter) } else { None },
            setter: if has_set_key { Some(setter) } else { None },
        };
        if self.is_process_env_object(target) {
            if has_get_key || has_set_key {
                return Err(self.process_env_define_error(
                    "'process.env' does not accept an accessor(getter/setter) descriptor",
                ));
            }
            if desc.value.is_none()
                || desc.writable != Some(true)
                || desc.enumerable != Some(true)
                || desc.configurable != Some(true)
            {
                return Err(self.process_env_define_error(
                    "'process.env' only accepts a configurable, writable, and enumerable data descriptor",
                ));
            }
            if let Some(value) = desc.value.clone() {
                desc.value = Some(self.process_env_coerce_value(&value)?);
            }
        }
        self.mapped_arguments_prepare_define_descriptor(target, &key_pk, &mut desc);

        self.apply_define_property_descriptor_write_via(target, key_pk, &key, desc)
    }

    pub fn number_to_string_key_via(&mut self, n: &Value) -> Result<Value, RuntimeError> {
        let num = self.coerce_to_number(n)?;
        Ok(Value::String(std::rc::Rc::new(
            crate::value::JsString::from((num as u32).to_string()),
        )))
    }

    pub fn object_define_properties_via(
        &mut self,
        target_v: &Value,
        props_v: &Value,
    ) -> Result<Value, RuntimeError> {
        let target = match target_v {
            Value::Object(id) => *id,
            _ => {
                return Err(RuntimeError::TypeError(
                    "Object.defineProperties: target must be an object".into(),
                ))
            }
        };

        let props_v = self.to_object_strict_via(props_v)?;
        let mut descriptor_roots = vec![Value::Object(target), props_v.clone()];

        let keys_v = {
            let _roots = self.push_temporary_value_roots(&descriptor_roots);
            self.reflect_own_keys_via(&props_v)?
        };
        descriptor_roots.push(keys_v.clone());
        let len = {
            let _roots = self.push_temporary_value_roots(&descriptor_roots);
            self.length_of_array_like(&keys_v)?
        };

        let mut descriptors: Vec<(Value, Value)> = Vec::new();
        for i in 0..len {
            let key = {
                let _roots = self.push_temporary_value_roots(&descriptor_roots);
                self.spec_get(&keys_v, &i.to_string())?
            };
            descriptor_roots.push(key.clone());
            let keep = {
                let _roots = self.push_temporary_value_roots(&descriptor_roots);
                self.is_enumerable_own_via(&props_v, &key)?
            };
            if matches!(keep, Value::Boolean(true)) {
                let desc_obj = {
                    let _roots = self.push_temporary_value_roots(&descriptor_roots);
                    self.get_via(&props_v, &key)?
                };
                descriptor_roots.push(desc_obj.clone());
                descriptors.push((key, desc_obj));
            }
        }

        for (key, desc_obj) in descriptors {
            let _roots = self.push_temporary_value_roots(&descriptor_roots);
            self.object_define_property_via(&Value::Object(target), &key, &desc_obj)?;
        }
        Ok(Value::Object(target))
    }

    pub fn object_get_own_property_descriptor_via(
        &mut self,
        obj_v: &Value,
        key_v: &Value,
    ) -> Result<Value, RuntimeError> {

        let id = match obj_v {
            Value::Object(id) => *id,
            Value::Undefined | Value::Null => {
                return Err(RuntimeError::TypeError(
                    "Object.getOwnPropertyDescriptor: argument is not coercible to Object".into(),
                ))
            }
            _ => match self.to_object(obj_v)? {
                Value::Object(id) => id,
                _ => return Ok(Value::Undefined),
            },
        };
        let coerced_key = match key_v {
            Value::Object(_) => {
                let prim = self.to_primitive(key_v, "string")?;
                match prim {
                    Value::Symbol(_) => prim,
                    _ => Value::String(std::rc::Rc::new(crate::value::JsString::from(
                        crate::abstract_ops::to_string(&prim),
                    ))),
                }
            }
            other => other.clone(),
        };
        let key_pk = crate::interp::property_key(&coerced_key);
        let key = key_pk.as_str().to_string();
        if let Some((target, handler)) = self.proxy_target_handler_checked(id)? {
            return self.proxy_get_own_property_descriptor_via(
                target,
                handler,
                &coerced_key,
                key_v,
            );
        }
        if self.is_reflection_hidden_own_key(id, &key_pk) {
            return Ok(Value::Undefined);
        }

        let is_array_length = key == "length"
            && matches!(
                self.obj(id).internal_kind,
                crate::value::InternalKind::Array
            );

        if let Some(desc) = self.typed_array_get_own_property_descriptor_integer_index_via(id, &key)
        {
            return Ok(desc);
        }
        if matches!(key_pk, crate::value::PropertyKey::String(_)) {
            if let Some(value) =
                module_namespace_property_hooks::descriptor_reflection_value_or_tdz(self, id, &key)?
            {
                return Ok(self
                    .property_descriptor_object_from_parts(value, true, true, false, None, None));
            }
        }
        let (has, value, writable, enumerable, configurable, getter, setter) = if is_array_length {
            let len_v = self.object_get(id, "length");
            if let Some(d) = self.obj(id).get_own("length") {
                (
                    true,
                    len_v,
                    d.writable,
                    d.enumerable,
                    d.configurable,
                    d.getter.clone(),
                    d.setter.clone(),
                )
            } else {
                (true, len_v, true, false, false, None, None)
            }
        } else {

            match self.get_own_property_descriptor_pk(id, &key_pk) {
                Some(d) => (
                    true,
                    self.mapped_arguments_descriptor_reflection_value(id, &key_pk, d.value.clone()),
                    d.writable,
                    d.enumerable,
                    d.configurable,
                    d.getter.clone(),
                    d.setter.clone(),
                ),
                None => (false, Value::Undefined, false, false, false, None, None),
            }
        };
        if !has {
            return Ok(Value::Undefined);
        }
        Ok(self.property_descriptor_object_from_parts(
            value,
            writable,
            enumerable,
            configurable,
            getter,
            setter,
        ))
    }

    pub fn object_get_own_property_descriptors_via(
        &mut self,
        obj_v: &Value,
    ) -> Result<Value, RuntimeError> {
        let id = match obj_v {
            Value::Object(id) => *id,
            Value::Undefined | Value::Null => {
                return Err(RuntimeError::TypeError(
                    "Object.getOwnPropertyDescriptors: argument is not coercible to Object".into(),
                ))
            }
            _ => match self.to_object(obj_v)? {
                Value::Object(id) => id,

                _ => {
                    return Ok(Value::Object(
                        self.alloc_object(crate::value::Object::new_ordinary()),
                    ))
                }
            },
        };
        if let Some((target, handler)) = self.proxy_target_handler_checked(id)? {
            let entries =
                self.proxy_get_own_property_descriptor_entries_via(id, target, handler)?;
            let out = self.alloc_object(crate::value::Object::new_ordinary());
            let proxy_out_roots = [Value::Object(id), Value::Object(target), Value::Object(out)];
            let _proxy_out_roots = self.push_temporary_value_roots(&proxy_out_roots);
            for (key, desc) in entries {
                let key_root = key.clone();
                let desc_roots = [
                    Value::Object(id),
                    Value::Object(target),
                    Value::Object(out),
                    key_root.clone(),
                    desc.clone(),
                ];
                let _desc_roots = self.push_temporary_value_roots(&desc_roots);
                let key_str = match &key {
                    Value::String(s) => s.as_str().to_string(),
                    Value::Symbol(s) => s.as_str().to_string(),
                    _ => continue,
                };
                match &key {
                    Value::Symbol(rc) => {
                        self.obj_mut(out).dict_mut().insert(
                            crate::value::PropertyKey::Symbol(rc.clone()),
                            crate::value::PropertyDescriptor {
                                value: desc,
                                writable: true,
                                enumerable: true,
                                configurable: true,
                                getter: None,
                                setter: None,
                            },
                        );
                    }
                    _ => {
                        self.object_set(out, key_str, desc);
                    }
                }
            }
            return Ok(Value::Object(out));
        }

        let (entries, symbol_entries) = self.collect_ordinary_own_property_descriptor_entries(id);
        let out = self.alloc_object(crate::value::Object::new_ordinary());
        for (k, v, w, e, c, getter, setter) in entries {
            let mut desc_roots = vec![Value::Object(id), Value::Object(out), v.clone()];
            if let Some(g) = getter.as_ref() {
                desc_roots.push(g.clone());
            }
            if let Some(s) = setter.as_ref() {
                desc_roots.push(s.clone());
            }
            let _desc_roots = self.push_temporary_value_roots(&desc_roots);

            let desc = self.property_descriptor_object_from_parts(v, w, e, c, getter, setter);
            self.object_set(out, k, desc);
        }

        for (rc, v, w, e, c, getter, setter) in symbol_entries {
            let mut desc_roots = vec![Value::Object(id), Value::Object(out), v.clone()];
            if let Some(g) = getter.as_ref() {
                desc_roots.push(g.clone());
            }
            if let Some(s) = setter.as_ref() {
                desc_roots.push(s.clone());
            }
            let _desc_roots = self.push_temporary_value_roots(&desc_roots);
            let desc = self.property_descriptor_object_from_parts(v, w, e, c, getter, setter);
            self.obj_mut(out).dict_mut().insert(
                crate::value::PropertyKey::Symbol(rc),
                crate::value::PropertyDescriptor {
                    value: desc,
                    writable: true,
                    enumerable: true,
                    configurable: true,
                    getter: None,
                    setter: None,
                },
            );
        }
        Ok(Value::Object(out))
    }

    pub fn object_create_via(
        &mut self,
        proto_v: &Value,
        props_v: &Value,
    ) -> Result<Value, RuntimeError> {
        let mut obj = Object::new_ordinary();
        let explicit_null = matches!(proto_v, Value::Null);
        obj.proto = match proto_v {
            Value::Object(id) => Some(*id),
            Value::Null => None,
            _ => {
                return Err(RuntimeError::TypeError(
                    "Object.create: prototype must be object or null".into(),
                ))
            }
        };
        let id = if explicit_null {
            self.alloc_object_with_explicit_null_proto(obj)
        } else {
            self.alloc_object(obj)
        };
        if !matches!(props_v, Value::Undefined) {
            let _roots = self.push_temporary_value_roots(&[
                Value::Object(id),
                proto_v.clone(),
                props_v.clone(),
            ]);
            self.object_define_properties_via(&Value::Object(id), props_v)?;
        }
        Ok(Value::Object(id))
    }

    pub fn object_proto_define_getter_via(
        &mut self,
        this_v: &Value,
        key_v: &Value,
        fn_v: &Value,
    ) -> Result<Value, RuntimeError> {
        let this_obj = self.to_object(this_v)?;
        let this = match this_obj {
            Value::Object(id) => id,
            _ => {
                return Err(RuntimeError::TypeError(
                    "__defineGetter__: receiver is not coercible to Object".into(),
                ))
            }
        };

        if !self.is_callable(fn_v) {
            return Err(RuntimeError::TypeError(
                "__defineGetter__: getter must be callable".into(),
            ));
        }
        let key_coerced = self.legacy_accessor_property_key_value(key_v)?;
        let desc = self.alloc_object(Object::new_ordinary());
        self.object_set(desc, "get".into(), fn_v.clone());
        self.object_set(desc, "enumerable".into(), Value::Boolean(true));
        self.object_set(desc, "configurable".into(), Value::Boolean(true));
        if let Some((target, handler)) = self.proxy_target_handler_checked(this)? {
            let trap = self.proxy_trap_get(handler, "defineProperty")?;
            if !matches!(trap, Value::Undefined) {
                if !self.is_callable(&trap) {
                    return Err(RuntimeError::TypeError(
                        "Proxy 'defineProperty' trap is not callable".into(),
                    ));
                }
                let r = self.call_function(
                    trap,
                    Value::Object(handler),
                    vec![
                        Value::Object(target),
                        key_coerced.clone(),
                        Value::Object(desc),
                    ],
                )?;
                if !self.value_to_boolean(&r) {
                    return Err(RuntimeError::TypeError(
                        "Proxy 'defineProperty' trap returned falsy".into(),
                    ));
                }
                self.apply_proxy_define_property_invariant(
                    target,
                    &key_coerced,
                    &Value::Object(desc),
                )?;
                return Ok(Value::Undefined);
            }
            self.object_define_property_via(
                &Value::Object(target),
                &key_coerced,
                &Value::Object(desc),
            )?;
            return Ok(Value::Undefined);
        }
        self.object_define_property_via(&Value::Object(this), &key_coerced, &Value::Object(desc))?;
        Ok(Value::Undefined)
    }

    pub fn object_proto_define_setter_via(
        &mut self,
        this_v: &Value,
        key_v: &Value,
        fn_v: &Value,
    ) -> Result<Value, RuntimeError> {
        let this_obj = self.to_object(this_v)?;
        let this = match this_obj {
            Value::Object(id) => id,
            _ => {
                return Err(RuntimeError::TypeError(
                    "__defineSetter__: receiver is not coercible to Object".into(),
                ))
            }
        };

        if !self.is_callable(fn_v) {
            return Err(RuntimeError::TypeError(
                "__defineSetter__: setter must be callable".into(),
            ));
        }
        let key_coerced = self.legacy_accessor_property_key_value(key_v)?;
        let desc = self.alloc_object(Object::new_ordinary());
        self.object_set(desc, "set".into(), fn_v.clone());
        self.object_set(desc, "enumerable".into(), Value::Boolean(true));
        self.object_set(desc, "configurable".into(), Value::Boolean(true));
        if let Some((target, handler)) = self.proxy_target_handler_checked(this)? {
            let trap = self.proxy_trap_get(handler, "defineProperty")?;
            if !matches!(trap, Value::Undefined) {
                if !self.is_callable(&trap) {
                    return Err(RuntimeError::TypeError(
                        "Proxy 'defineProperty' trap is not callable".into(),
                    ));
                }
                let r = self.call_function(
                    trap,
                    Value::Object(handler),
                    vec![
                        Value::Object(target),
                        key_coerced.clone(),
                        Value::Object(desc),
                    ],
                )?;
                if !self.value_to_boolean(&r) {
                    return Err(RuntimeError::TypeError(
                        "Proxy 'defineProperty' trap returned falsy".into(),
                    ));
                }
                self.apply_proxy_define_property_invariant(
                    target,
                    &key_coerced,
                    &Value::Object(desc),
                )?;
                return Ok(Value::Undefined);
            }
            self.object_define_property_via(
                &Value::Object(target),
                &key_coerced,
                &Value::Object(desc),
            )?;
            return Ok(Value::Undefined);
        }
        self.object_define_property_via(&Value::Object(this), &key_coerced, &Value::Object(desc))?;
        Ok(Value::Undefined)
    }

    pub fn object_proto_lookup_getter_via(
        &mut self,
        this_v: &Value,
        key_v: &Value,
    ) -> Result<Value, RuntimeError> {
        let this_obj = self.to_object(this_v)?;
        let this = match this_obj {
            Value::Object(id) => id,
            _ => {
                return Err(RuntimeError::TypeError(
                    "__lookupGetter__: receiver is not coercible to Object".into(),
                ))
            }
        };

        let key_coerced = self.legacy_accessor_property_key_value(key_v)?;
        let mut cur = Value::Object(this);
        loop {
            let desc = self.object_get_own_property_descriptor_via(&cur, &key_coerced)?;
            if let Value::Object(desc_id) = desc {
                let g = self.object_get(desc_id, "get");
                if !matches!(g, Value::Undefined) {
                    return Ok(g);
                }
                return Ok(Value::Undefined);
            }
            match self.reflect_get_prototype_of_via(&cur)? {
                Value::Object(proto) => cur = Value::Object(proto),
                Value::Null => break,
                _ => unreachable!("Reflect.getPrototypeOf returns object or null"),
            }
        }
        Ok(Value::Undefined)
    }

    pub fn object_proto_lookup_setter_via(
        &mut self,
        this_v: &Value,
        key_v: &Value,
    ) -> Result<Value, RuntimeError> {
        let this_obj = self.to_object(this_v)?;
        let this = match this_obj {
            Value::Object(id) => id,
            _ => {
                return Err(RuntimeError::TypeError(
                    "__lookupSetter__: receiver is not coercible to Object".into(),
                ))
            }
        };
        let key_coerced = self.legacy_accessor_property_key_value(key_v)?;
        let mut cur = Value::Object(this);
        loop {
            let desc = self.object_get_own_property_descriptor_via(&cur, &key_coerced)?;
            if let Value::Object(desc_id) = desc {
                let s = self.object_get(desc_id, "set");
                if !matches!(s, Value::Undefined) {
                    return Ok(s);
                }
                return Ok(Value::Undefined);
            }
            match self.reflect_get_prototype_of_via(&cur)? {
                Value::Object(proto) => cur = Value::Object(proto),
                Value::Null => break,
                _ => unreachable!("Reflect.getPrototypeOf returns object or null"),
            }
        }
        Ok(Value::Undefined)
    }

    pub(super) fn collect_ordinary_own_property_descriptor_entries(
        &self,
        id: ObjectRef,
    ) -> (
        Vec<ReflectedOwnStringDescriptorEntry>,
        Vec<ReflectedOwnSymbolDescriptorEntry>,
    ) {
        let o = self.obj(id);

        let mut out: Vec<ReflectedOwnStringDescriptorEntry> = Vec::new();
        if let Some(shape) = o.shape.as_ref() {
            for (name, slot) in shape.iter_slots() {
                let idx = slot as usize;
                if let Some(v) = o.shape_values.get(idx) {
                    out.push((name.to_string(), v.clone(), true, true, true, None, None));
                }
            }
        }
        out.extend(
            o.properties
                .iter()
                .filter(|(k, _)| {
                    !matches!(k, PropertyKey::Symbol(_))
                        && !super::is_hidden_own_key(o, &k.to_string_content())
                })
                .map(|(k, d)| {
                    (
                        k.to_string_content(),
                        d.value.clone(),
                        d.writable,
                        d.enumerable,
                        d.configurable,
                        d.getter.clone(),
                        d.setter.clone(),
                    )
                }),
        );

        let syms: Vec<ReflectedOwnSymbolDescriptorEntry> = o
            .properties
            .iter()
            .filter_map(|(k, d)| match k {
                PropertyKey::Symbol(rc) => Some((
                    rc.clone(),
                    d.value.clone(),
                    d.writable,
                    d.enumerable,
                    d.configurable,
                    d.getter.clone(),
                    d.setter.clone(),
                )),
                _ => None,
            })
            .collect();
        (out, syms)
    }

    pub(super) fn property_descriptor_object_from_parts(
        &mut self,
        value: Value,
        writable: bool,
        enumerable: bool,
        configurable: bool,
        getter: Option<Value>,
        setter: Option<Value>,
    ) -> Value {
        let out = self.alloc_object(crate::value::Object::new_ordinary());
        let mut roots = vec![Value::Object(out), value.clone()];
        if let Some(g) = getter.as_ref() {
            roots.push(g.clone());
        }
        if let Some(s) = setter.as_ref() {
            roots.push(s.clone());
        }
        let _roots = self.push_temporary_value_roots(&roots);
        if getter.is_some() || setter.is_some() {
            self.object_set(out, "get".into(), getter.unwrap_or(Value::Undefined));
            self.object_set(out, "set".into(), setter.unwrap_or(Value::Undefined));
        } else {
            self.object_set(out, "value".into(), value);
            self.object_set(out, "writable".into(), Value::Boolean(writable));
        }
        self.object_set(out, "enumerable".into(), Value::Boolean(enumerable));
        self.object_set(out, "configurable".into(), Value::Boolean(configurable));
        Value::Object(out)
    }

    pub(super) fn validate_and_apply_property_descriptor(
        &mut self,
        target: crate::value::ObjectRef,
        key: crate::value::PropertyKey,
        desc: OdpDescriptor,
    ) -> Result<bool, RuntimeError> {
        let current = self.get_own_property_descriptor_pk(target, &key);
        if matches!(
            self.obj(target).internal_kind,
            InternalKind::ModuleNamespace
        ) {
            let Some(current) = current else {
                return Ok(false);
            };
            if desc.is_accessor_descriptor() {
                return Ok(false);
            }
            if desc.configurable == Some(true) {
                return Ok(false);
            }
            if let Some(enumerable) = desc.enumerable {
                if enumerable != current.enumerable {
                    return Ok(false);
                }
            }
            if current.writable && desc.writable == Some(false) {
                return Ok(false);
            }
            if let Some(value) = &desc.value {
                if !crate::abstract_ops::same_value(value, &current.value) {
                    return Ok(false);
                }
            }
            return Ok(true);
        }
        if current.is_none() {
            if !self.obj(target).extensible {
                return Ok(false);
            }
            let new_desc = if desc.is_accessor_descriptor() {
                PropertyDescriptor {
                    value: Value::Undefined,
                    writable: false,
                    enumerable: desc.enumerable.unwrap_or(false),
                    configurable: desc.configurable.unwrap_or(false),
                    getter: desc.getter,
                    setter: desc.setter,
                }
            } else {
                PropertyDescriptor {
                    value: desc.value.unwrap_or(Value::Undefined),
                    writable: desc.writable.unwrap_or(false),
                    enumerable: desc.enumerable.unwrap_or(false),
                    configurable: desc.configurable.unwrap_or(false),
                    getter: None,
                    setter: None,
                }
            };
            self.remember_property_descriptor_edges(target, &new_desc);
            self.obj_mut(target).dict_mut().insert(key, new_desc);
            return Ok(true);
        }

        let current = current.unwrap();
        let current_is_accessor = current.getter.is_some() || current.setter.is_some();
        let desc_is_accessor = desc.is_accessor_descriptor();
        let desc_is_data = desc.is_data_descriptor();

        if !current.configurable {
            if desc.configurable == Some(true) {
                return Ok(false);
            }
            if let Some(enumerable) = desc.enumerable {
                if enumerable != current.enumerable {
                    return Ok(false);
                }
            }
            if !desc.is_generic_descriptor() {
                if desc_is_accessor != current_is_accessor {
                    return Ok(false);
                }
                if !current_is_accessor && desc_is_data {
                    if !current.writable {
                        if desc.writable == Some(true) {
                            return Ok(false);
                        }
                        if let Some(value) = &desc.value {
                            if !crate::abstract_ops::same_value(value, &current.value) {
                                return Ok(false);
                            }
                        }
                    }
                } else if current_is_accessor && desc_is_accessor {
                    if let Some(getter) = &desc.getter {
                        let same_getter = match (&current.getter, getter) {
                            (None, Value::Undefined) => true,
                            (Some(a), b) => crate::abstract_ops::same_value(a, b),
                            _ => false,
                        };
                        if !same_getter {
                            return Ok(false);
                        }
                    }
                    if let Some(setter) = &desc.setter {
                        let same_setter = match (&current.setter, setter) {
                            (None, Value::Undefined) => true,
                            (Some(a), b) => crate::abstract_ops::same_value(a, b),
                            _ => false,
                        };
                        if !same_setter {
                            return Ok(false);
                        }
                    }
                }
            }
        }

        let new_desc = if current_is_accessor {
            if desc_is_data {
                PropertyDescriptor {
                    value: desc.value.unwrap_or(Value::Undefined),
                    writable: desc.writable.unwrap_or(false),
                    enumerable: desc.enumerable.unwrap_or(current.enumerable),
                    configurable: desc.configurable.unwrap_or(current.configurable),
                    getter: None,
                    setter: None,
                }
            } else {
                PropertyDescriptor {
                    value: Value::Undefined,
                    writable: false,
                    enumerable: desc.enumerable.unwrap_or(current.enumerable),
                    configurable: desc.configurable.unwrap_or(current.configurable),
                    getter: desc.getter.or(current.getter),
                    setter: desc.setter.or(current.setter),
                }
            }
        } else if desc_is_accessor {
            PropertyDescriptor {
                value: Value::Undefined,
                writable: false,
                enumerable: desc.enumerable.unwrap_or(current.enumerable),
                configurable: desc.configurable.unwrap_or(current.configurable),
                getter: desc.getter,
                setter: desc.setter,
            }
        } else {
            PropertyDescriptor {
                value: desc.value.unwrap_or(current.value),
                writable: desc.writable.unwrap_or(current.writable),
                enumerable: desc.enumerable.unwrap_or(current.enumerable),
                configurable: desc.configurable.unwrap_or(current.configurable),
                getter: None,
                setter: None,
            }
        };
        self.remember_property_descriptor_edges(target, &new_desc);
        self.obj_mut(target).dict_mut().insert(key, new_desc);
        Ok(true)
    }

    pub(super) fn remember_property_descriptor_edges(
        &mut self,
        target: crate::value::ObjectRef,
        desc: &PropertyDescriptor,
    ) {
        self.remember_new_value_edge(target, &desc.value);
        if let Some(getter) = &desc.getter {
            self.remember_new_value_edge(target, getter);
        }
        if let Some(setter) = &desc.setter {
            self.remember_new_value_edge(target, setter);
        }
    }

    pub(super) fn apply_define_property_descriptor_write_via(
        &mut self,
        target: crate::value::ObjectRef,
        key_pk: PropertyKey,
        key: &str,
        desc: OdpDescriptor,
    ) -> Result<Value, RuntimeError> {
        if matches!(
            self.obj(target).internal_kind,
            crate::value::InternalKind::Array
        ) {
            if let Some(idx) = Self::canonical_array_index_key(key) {
                let old_len = self.try_array_length(target)?;
                let length_writable = self
                    .obj(target)
                    .get_own("length")
                    .map(|d| d.writable)
                    .unwrap_or(true);
                if idx >= old_len && !length_writable {
                    return Err(RuntimeError::TypeError(format!(
                        "Cannot define array index '{}': length is non-writable",
                        key
                    )));
                }

                if !self.validate_and_apply_property_descriptor(target, key_pk, desc)? {
                    return Err(RuntimeError::TypeError(format!(
                        "Cannot define property '{}'",
                        key
                    )));
                }
                self.note_indexed_prototype_mutation(target, key);
                if idx >= old_len {
                    self.array_length_set_internal_via(
                        &Value::Object(target),
                        &Value::Number((idx + 1) as f64),
                        &Value::Boolean(length_writable),
                    )?;
                }
                return Ok(Value::Object(target));
            }
        }

        let redefining_non_configurable = self
            .obj(target)
            .get_own(key)
            .is_some_and(|existing| !existing.configurable);
        if !self.validate_and_apply_property_descriptor(target, key_pk.clone(), desc.clone())? {
            let message = if redefining_non_configurable {
                format!("Cannot redefine property: {key}")
            } else {
                format!("Cannot define property '{key}'")
            };
            return Err(RuntimeError::TypeError(format!("{message}")));
        }
        self.note_indexed_prototype_mutation(target, key);
        self.mapped_arguments_sync_after_define(target, &key_pk, &desc);
        Ok(Value::Object(target))
    }

    pub(super) fn to_property_descriptor_record(
        &mut self,
        desc_v: &Value,
    ) -> Result<OdpDescriptor, RuntimeError> {
        let desc_id = match desc_v {
            Value::Object(id) => *id,
            _ => {
                return Err(RuntimeError::TypeError(
                    "Object.defineProperty: descriptor must be an object".into(),
                ))
            }
        };
        let desc_obj = Value::Object(desc_id);
        let _descriptor_root = self.push_temporary_value_roots(&[desc_obj.clone()]);
        let has_enumerable = self.has_property_with_proxy(desc_id, "enumerable")?;
        let enumerable = if has_enumerable {
            let v = self.spec_get(&desc_obj, "enumerable")?;
            Some(self.value_to_boolean(&v))
        } else {
            None
        };
        let has_configurable = self.has_property_with_proxy(desc_id, "configurable")?;
        let configurable = if has_configurable {
            let v = self.spec_get(&desc_obj, "configurable")?;
            Some(self.value_to_boolean(&v))
        } else {
            None
        };
        let has_value = self.has_property_with_proxy(desc_id, "value")?;
        let value = if has_value {
            Some(self.spec_get(&desc_obj, "value")?)
        } else {
            None
        };
        let _value_root =
            self.push_temporary_value_roots(&[value.clone().unwrap_or(Value::Undefined)]);
        let has_writable = self.has_property_with_proxy(desc_id, "writable")?;
        let writable = if has_writable {
            let v = self.spec_get(&desc_obj, "writable")?;
            Some(self.value_to_boolean(&v))
        } else {
            None
        };
        let has_get_key = self.has_property_with_proxy(desc_id, "get")?;
        let getter = if has_get_key {
            self.spec_get(&desc_obj, "get")?
        } else {
            Value::Undefined
        };
        let _getter_root = self.push_temporary_value_roots(&[getter.clone()]);
        if has_get_key && !matches!(getter, Value::Undefined) && !self.is_callable(&getter) {
            return Err(RuntimeError::TypeError(
                "Invalid property descriptor: getter must be callable".into(),
            ));
        }
        let has_set_key = self.has_property_with_proxy(desc_id, "set")?;
        let setter = if has_set_key {
            self.spec_get(&desc_obj, "set")?
        } else {
            Value::Undefined
        };
        if has_set_key && !matches!(setter, Value::Undefined) && !self.is_callable(&setter) {
            return Err(RuntimeError::TypeError(
                "Invalid property descriptor: setter must be callable".into(),
            ));
        }
        let has_value_key = has_value || has_writable;
        let has_accessor_key = has_get_key || has_set_key;
        if has_value_key && has_accessor_key {
            return Err(RuntimeError::TypeError(
                "Invalid property descriptor: cannot both specify accessors and a value or writable attribute".into()));
        }
        Ok(OdpDescriptor {
            value,
            writable,
            enumerable,
            configurable,
            getter: if has_get_key { Some(getter) } else { None },
            setter: if has_set_key { Some(setter) } else { None },
        })
    }

    pub(super) fn from_property_descriptor_object(
        &mut self,
        desc: &OdpDescriptor,
    ) -> Result<Value, RuntimeError> {
        let mut roots = Vec::new();
        if let Some(value) = desc.value.as_ref() {
            roots.push(value.clone());
        }
        if let Some(getter) = desc.getter.as_ref() {
            roots.push(getter.clone());
        }
        if let Some(setter) = desc.setter.as_ref() {
            roots.push(setter.clone());
        }
        let _roots = self.push_temporary_value_roots(&roots);
        let id = self.alloc_object(crate::value::Object::new_ordinary());
        let _object_root = self.push_temporary_value_roots(&[Value::Object(id)]);
        if desc.is_accessor_descriptor() {
            if let Some(getter) = desc.getter.as_ref() {
                self.object_set(id, "get".into(), getter.clone());
            }
            if let Some(setter) = desc.setter.as_ref() {
                self.object_set(id, "set".into(), setter.clone());
            }
        } else {
            if let Some(value) = desc.value.as_ref() {
                self.object_set(id, "value".into(), value.clone());
            }
            if let Some(writable) = desc.writable {
                self.object_set(id, "writable".into(), Value::Boolean(writable));
            }
        }
        if let Some(enumerable) = desc.enumerable {
            self.object_set(id, "enumerable".into(), Value::Boolean(enumerable));
        }
        if let Some(configurable) = desc.configurable {
            self.object_set(id, "configurable".into(), Value::Boolean(configurable));
        }
        Ok(Value::Object(id))
    }

    pub fn proxy_define_property_descriptor_object(
        &mut self,
        desc_v: &Value,
    ) -> Result<Value, RuntimeError> {
        let desc = self.to_property_descriptor_record(desc_v)?;
        self.from_property_descriptor_object(&desc)
    }
}
