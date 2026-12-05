use super::{RealmRecord, Runtime, RuntimeError};
use crate::value::{
    InternalKind, Object, ObjectRef, PropertyDescriptor, PropertyKey, ProxyInternals, Value,
};

pub(super) fn prototype_from_new_target_or(
    rt: &mut Runtime,
    default_proto: ObjectRef,
) -> Result<ObjectRef, RuntimeError> {
    proto_from_new_target_or(rt, default_proto)
}

pub(super) fn proto_from_new_target_or(
    rt: &mut Runtime,
    fallback: ObjectRef,
) -> Result<ObjectRef, RuntimeError> {
    if let Some(Value::Object(nt)) = rt.current_new_target.clone() {
        match rt.spec_get(&Value::Object(nt), "prototype")? {
            Value::Object(pid) => return Ok(pid),
            _ => {
                if rt.proxy_is_revoked(nt) {
                    return Err(RuntimeError::TypeError(
                        "Cannot perform operation on a revoked Proxy".into(),
                    ));
                }
                if let Some(realm) = rt.constructor_creation_realm(nt) {
                    if let Some(proto) =
                        matching_intrinsic_default_proto_in_realm(rt, fallback, realm)
                    {
                        return Ok(proto);
                    }
                }
            }
        }
    }
    Ok(fallback)
}

pub(super) fn matching_intrinsic_default_proto_in_realm(
    rt: &Runtime,
    fallback: ObjectRef,
    realm: usize,
) -> Option<ObjectRef> {
    let rr = rt.realms.get(realm)?;
    let candidates = [
        (rt.object_prototype, rr.object_prototype),
        (rt.array_prototype, rr.array_prototype),
        (rt.function_prototype, rr.function_prototype),
        (rt.async_function_prototype, rr.async_function_prototype),
        (rt.promise_prototype, rr.promise_prototype),
        (rt.string_prototype, rr.string_prototype),
        (rt.number_prototype, rr.number_prototype),
        (rt.boolean_prototype, rr.boolean_prototype),
        (rt.bigint_prototype, rr.bigint_prototype),
        (rt.symbol_prototype, rr.symbol_prototype),
        (rt.iterator_prototype, rr.iterator_prototype),
        (rt.generator_prototype, rr.generator_prototype),
        (
            rt.generator_function_prototype,
            rr.generator_function_prototype,
        ),
        (rt.async_iterator_prototype, rr.async_iterator_prototype),
        (rt.async_generator_prototype, rr.async_generator_prototype),
        (
            rt.async_generator_function_prototype,
            rr.async_generator_function_prototype,
        ),
        (rt.array_iterator_prototype, rr.array_iterator_prototype),
        (rt.string_iterator_prototype, rr.string_iterator_prototype),
        (
            rt.regexp_string_iterator_prototype,
            rr.regexp_string_iterator_prototype,
        ),
        (rt.regexp_prototype, rr.regexp_prototype),
    ];
    candidates
        .into_iter()
        .find_map(|(current, target)| {
            if current == Some(fallback) {
                target
            } else {
                None
            }
        })

        .or_else(|| {
            for name in ["Date", "Map", "Set", "WeakMap", "WeakSet"] {

                let fallback_matches = if name == "Date" {
                    rt.intrinsic_date_prototype_id == Some(fallback)
                } else {
                    let Value::Object(current_ctor) = rt.global_get(name) else {
                        continue;
                    };
                    matches!(
                        rt.obj(current_ctor).get_own("prototype"),
                        Some(descriptor) if descriptor.value == Value::Object(fallback)
                    )
                };
                if !fallback_matches {
                    continue;
                }
                let Some(Value::Object(realm_ctor)) = rr.globals_overrides.get(name) else {
                    continue;
                };
                let Some(realm_prototype) = rt.obj(*realm_ctor).get_own("prototype") else {
                    continue;
                };
                if let Value::Object(realm_proto) = realm_prototype.value {
                    return Some(realm_proto);
                }
            }
            None
        })
}

pub(super) fn get_prototype_from_constructor(
    rt: &mut Runtime,
    new_target: ObjectRef,
    realm_proto: impl Fn(&RealmRecord) -> Option<ObjectRef>,
    current_fallback: ObjectRef,
) -> Result<ObjectRef, RuntimeError> {
    if let Value::Object(pid) = rt.spec_get(&Value::Object(new_target), "prototype")? {
        return Ok(pid);
    }
    if matches!(
        rt.obj(new_target).internal_kind,
        InternalKind::Proxy(ProxyInternals { revoked: true, .. })
    ) {
        return Err(RuntimeError::TypeError(
            "Cannot perform operation on a revoked Proxy".into(),
        ));
    }
    let r = rt.function_realm(new_target);
    Ok(rt
        .realms
        .get(r)
        .and_then(realm_proto)
        .unwrap_or(current_fallback))
}

impl Runtime {
    pub(super) fn superclass_prototype_value(
        &mut self,
        superclass: Value,
    ) -> Result<Value, RuntimeError> {
        match superclass {
            Value::Null => Ok(Value::Null),
            Value::Object(id) => {
                let prototype = self.spec_get(&Value::Object(id), "prototype")?;
                if matches!(prototype, Value::Object(_) | Value::Null) {
                    Ok(prototype)
                } else {
                    Err(RuntimeError::TypeError(
                        "Class extends value does not have valid prototype property".into(),
                    ))
                }
            }
            _ => Err(RuntimeError::TypeError(
                "Class extends value is not a constructor or null".into(),
            )),
        }
    }

    pub(super) fn install_class_constructor_prototype_property(
        &mut self,
        ctor: &Value,
        proto: Value,
    ) -> bool {
        let Value::Object(ctor_id) = ctor else {
            return false;
        };
        self.obj_mut(*ctor_id).dict_mut().insert(
            PropertyKey::String("prototype".into()),
            PropertyDescriptor {
                value: proto,
                writable: false,
                enumerable: false,
                configurable: false,
                getter: None,
                setter: None,
            },
        );
        true
    }

    pub(super) fn apply_class_constructor_parent(&mut self, ctor: &Value, parent: &Value) -> bool {
        let Value::Object(ctor_id) = ctor else {
            return false;
        };
        let parent_id = match parent {
            Value::Object(id) => Some(*id),
            Value::Null => self.function_prototype,
            _ => return false,
        };
        self.obj_mut(*ctor_id).proto = parent_id;
        true
    }

    pub fn function_realm(&self, f: ObjectRef) -> usize {

        self.constructor_creation_realm(f)
            .unwrap_or(self.current_realm)
    }

    pub fn prototype_from_new_target_or(
        &mut self,
        default_proto: rusty_js_gc::ObjectId,
    ) -> Result<rusty_js_gc::ObjectId, RuntimeError> {
        prototype_from_new_target_or(self, default_proto)
    }

    pub fn species_constructor(
        &mut self,
        o: &Value,
        default_ctor: Value,
    ) -> Result<Value, RuntimeError> {
        let _initial_root_guard =
            self.push_temporary_value_roots(&[o.clone(), default_ctor.clone()]);
        let o_id = match o {
            Value::Object(id) => *id,
            _ => {
                return Err(RuntimeError::TypeError(
                    "SpeciesConstructor: this is not an Object".into(),
                ))
            }
        };
        let c = self.spec_get(&Value::Object(o_id), "constructor")?;
        if matches!(c, Value::Undefined) {
            return Ok(default_ctor);
        }
        let c_id = match &c {
            Value::Object(id) => *id,
            _ => {
                return Err(RuntimeError::TypeError(
                    "SpeciesConstructor: constructor is not an Object".into(),
                ))
            }
        };
        let _constructor_root_guard =
            self.push_temporary_value_roots(&[o.clone(), default_ctor.clone(), c.clone()]);
        let s = self.lookup_well_known_method(c_id, "@@species")?;
        if matches!(s, Value::Undefined | Value::Null) {
            return Ok(default_ctor);
        }
        if !self.is_callable(&s) {
            return Err(RuntimeError::TypeError(
                "SpeciesConstructor: @@species is not a constructor".into(),
            ));
        }
        Ok(s)
    }

    pub fn value_is_constructor(&self, v: &Value) -> bool {
        let id = match v {
            Value::Object(id) => *id,
            _ => return false,
        };
        match &self.obj(id).internal_kind {
            InternalKind::Function(fi) => fi.is_constructor,
            InternalKind::Closure(ci) => {
                !(ci.is_arrow || ci.proto.is_async || ci.proto.is_generator || ci.proto.is_method)
            }
            InternalKind::BoundFunction(b) => self.value_is_constructor(&Value::Object(b.target)),
            InternalKind::Proxy(p) if !p.revoked => {
                self.value_is_constructor(&Value::Object(p.target))
            }
            _ => false,
        }
    }

    pub fn proto_from_new_target_or(
        &mut self,
        fallback: ObjectRef,
    ) -> Result<ObjectRef, RuntimeError> {
        proto_from_new_target_or(self, fallback)
    }

    fn matching_intrinsic_default_proto_in_realm(
        &self,
        fallback: ObjectRef,
        realm: usize,
    ) -> Option<ObjectRef> {
        matching_intrinsic_default_proto_in_realm(self, fallback, realm)
    }

    pub fn get_prototype_from_constructor(
        &mut self,
        new_target: ObjectRef,
        realm_proto: impl Fn(&RealmRecord) -> Option<ObjectRef>,
        current_fallback: ObjectRef,
    ) -> Result<ObjectRef, RuntimeError> {
        get_prototype_from_constructor(self, new_target, realm_proto, current_fallback)
    }

    pub(crate) fn instance_object_for_construct(
        &self,
        ctor: &Value,
        proto_override: Option<rusty_js_gc::ObjectId>,
    ) -> Object {
        let is_array_subclass = self.constructor_is_array_subclass(ctor);
        let mut o = if is_array_subclass {
            Object::new_array()
        } else {
            Object::new_ordinary()
        };
        if proto_override.is_some() {
            o.proto = proto_override;
        }
        o
    }

    fn constructor_is_array_subclass(&self, ctor: &Value) -> bool {
        let Value::Object(mut class_id) = ctor else {
            return false;
        };
        loop {
            match &self.obj(class_id).internal_kind {
                InternalKind::Proxy(proxy) if !proxy.revoked => class_id = proxy.target,
                InternalKind::BoundFunction(bound) => class_id = bound.target,
                InternalKind::Closure(closure) if closure.proto.is_class_constructor => break,
                _ => return false,
            }
        }

        let Value::Object(array_ctor) = self.global_get("Array") else {
            return false;
        };
        let mut parent = self.obj(class_id).proto;
        for _ in 0..=32 {
            let Some(id) = parent else {
                return false;
            };
            if id == array_ctor {
                return true;
            }
            parent = match &self.obj(id).internal_kind {
                InternalKind::Proxy(proxy) if !proxy.revoked => Some(proxy.target),
                InternalKind::BoundFunction(bound) => Some(bound.target),
                _ => self.obj(id).proto,
            };
        }
        false
    }

    pub(crate) fn constructor_creation_realm(&self, id: rusty_js_gc::ObjectId) -> Option<usize> {
        match &self.obj(id).internal_kind {
            InternalKind::Function(f) => Some(f.creation_realm),
            InternalKind::Closure(c) => Some(c.creation_realm),
            InternalKind::BoundFunction(b) => self.constructor_creation_realm(b.target),
            InternalKind::Proxy(p) if !p.revoked => self.constructor_creation_realm(p.target),
            _ => None,
        }
    }

    pub(super) fn ordinary_construct_proto_override(
        &mut self,
        ctor: &Value,
    ) -> Result<Option<rusty_js_gc::ObjectId>, RuntimeError> {
        if let Some(proto) = self.ordinary_construct_fast_own_prototype(ctor) {
            return Ok(Some(proto));
        }
        if self.constructor_defers_new_target_prototype(ctor) {
            return Ok(None);
        }
        let Value::Object(cid) = ctor else {
            return Ok(None);
        };
        match self.spec_get(ctor, "prototype")? {
            Value::Object(p) => Ok(Some(p)),
            _ => {
                if self.proxy_is_revoked(*cid) {
                    return Err(RuntimeError::TypeError(
                        "Cannot perform operation on a revoked Proxy".into(),
                    ));
                }
                Ok(self
                    .constructor_creation_realm(*cid)
                    .and_then(|realm| self.realms.get(realm))
                    .and_then(|realm| realm.object_prototype)
                    .or(self.object_prototype))
            }
        }
    }

    pub(super) fn ordinary_construct_fast_own_prototype(
        &self,
        ctor: &Value,
    ) -> Option<rusty_js_gc::ObjectId> {
        let Value::Object(cid) = ctor else {
            return None;
        };
        if let InternalKind::Function(fi) = &self.obj(*cid).internal_kind {
            if matches!(
                fi.name.as_str(),
                "Function"
                    | "AsyncFunction"
                    | "GeneratorFunction"
                    | "AsyncGeneratorFunction"
                    | "Array"
                    | "TypedArray"
                    | "Uint8Array"
                    | "Uint8ClampedArray"
                    | "Int8Array"
                    | "Uint16Array"
                    | "Int16Array"
                    | "Uint32Array"
                    | "Int32Array"
                    | "Float32Array"
                    | "Float64Array"
                    | "BigInt64Array"
                    | "BigUint64Array"
            ) {
                return None;
            }
            let desc = self.obj(*cid).get_own("prototype")?;
            if desc.getter.is_none() && desc.setter.is_none() {
                if let Value::Object(proto) = desc.value {
                    return Some(proto);
                }
            }
        }
        None
    }

    pub(crate) fn constructor_defers_new_target_prototype(&self, ctor: &Value) -> bool {
        let Some(global) = self.global_object else {
            return false;
        };
        let Value::Object(mut cur) = ctor else {
            return false;
        };
        let mut depth = 0usize;
        loop {
            if depth > 32 {
                return false;
            }
            depth += 1;
            match &self.obj(cur).internal_kind {
                InternalKind::Function(fi) => {
                    if matches!(
                        fi.name.as_str(),
                        "Function"
                            | "AsyncFunction"
                            | "GeneratorFunction"
                            | "AsyncGeneratorFunction"
                            | "Error"
                            | "TypeError"
                            | "RangeError"
                            | "SyntaxError"
                            | "ReferenceError"
                            | "URIError"
                            | "EvalError"
                            | "AggregateError"
                            | "SuppressedError"
                    ) {
                        return true;
                    }
                    return matches!(self.object_get(global, "RegExp"), Value::Object(gid) if gid == cur)
                        || matches!(self.object_get(global, "DataView"), Value::Object(gid) if gid == cur)
                        || matches!(
                            self.object_get(global, "ArrayBuffer"),
                            Value::Object(gid) if gid == cur
                        )
                        || matches!(
                            self.object_get(global, "SharedArrayBuffer"),
                            Value::Object(gid) if gid == cur
                        )
                        || matches!(
                            self.object_get(global, "Promise"),
                            Value::Object(gid) if gid == cur
                        )
                        || [
                            "Int8Array",
                            "Uint8Array",
                            "Uint8ClampedArray",
                            "Int16Array",
                            "Uint16Array",
                            "Int32Array",
                            "Uint32Array",
                            "Float16Array",
                            "Float32Array",
                            "Float64Array",
                            "BigInt64Array",
                            "BigUint64Array",
                        ]
                        .iter()
                        .any(|name| {
                            matches!(self.object_get(global, name), Value::Object(gid) if gid == cur)
                        });
                }
                InternalKind::BoundFunction(b) => cur = b.target,
                InternalKind::Proxy(p) if !p.revoked => cur = p.target,
                _ => return false,
            }
        }
    }
}
