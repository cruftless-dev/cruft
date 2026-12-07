use super::runtime_types::RealmRecord;
use super::Runtime;
use crate::value::Value;

impl Runtime {

    const PRIMORDIAL_TEMPLATE_OWNER: usize = usize::MAX;

    pub(crate) fn capture_primordial_realm_templates(&mut self) {
        if !self.primordial_realm_templates.is_empty() {
            return;
        }

        let mut memo = std::collections::HashMap::new();
        for name in [
            "Array",
            "Object",
            "Function",
            "Promise",
            "String",
            "Number",
            "Boolean",
            "BigInt",
            "Symbol",
            "RegExp",
            "Error",
            "Iterator",
            "ArrayBuffer",
            "DataView",
            "SharedArrayBuffer",
            "Atomics",
            "Proxy",
            "JSON",
            "TypeError",
            "RangeError",
            "SyntaxError",
            "ReferenceError",
            "URIError",
            "EvalError",
            "AggregateError",
            "SuppressedError",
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
        ] {
            if let Value::Object(source) = self.global_get(name) {
                let template = self.clone_intrinsic_proto_memoized(
                    source,
                    Self::PRIMORDIAL_TEMPLATE_OWNER,
                    &mut memo,
                );
                self.primordial_realm_templates
                    .insert(name.to_string(), Value::Object(template));
            }
        }
    }

    #[inline]
    fn realm_template_global(&self, name: &str) -> Value {
        self.primordial_realm_templates
            .get(name)
            .cloned()
            .unwrap_or_else(|| self.global_get(name))
    }

    fn realm_template_prototype(&self, name: &str) -> Option<rusty_js_gc::ObjectId> {
        let Value::Object(ctor) = self.realm_template_global(name) else {
            return None;
        };
        let Value::Object(proto) = self.object_get(ctor, "prototype") else {
            return None;
        };
        Some(proto)
    }

    fn clone_realm_template_prototype(&mut self, name: &str) -> Option<rusty_js_gc::ObjectId> {
        let prototype = self.realm_template_prototype(name)?;
        Some(self.clone_intrinsic_proto(prototype))
    }

    pub(crate) fn clone_intrinsic_proto(
        &mut self,
        source: rusty_js_gc::ObjectId,
    ) -> rusty_js_gc::ObjectId {
        let target_realm = self.realms.len();
        let mut memo: std::collections::HashMap<rusty_js_gc::ObjectId, rusty_js_gc::ObjectId> =
            std::collections::HashMap::new();
        self.clone_intrinsic_proto_memoized(source, target_realm, &mut memo)
    }

    pub fn clone_host_namespace_into_realm(
        &mut self,
        source: rusty_js_gc::ObjectId,
        target_realm: usize,
    ) -> rusty_js_gc::ObjectId {
        let mut memo = std::collections::HashMap::new();
        let cloned = self.clone_intrinsic_proto_memoized(source, target_realm, &mut memo);
        let function_proto = self.realms[target_realm].function_prototype;
        self.retarget_descriptor_functions_to_realm(cloned, target_realm, function_proto);
        cloned
    }

    pub(crate) fn clone_intrinsic_proto_memoized(
        &mut self,
        source: rusty_js_gc::ObjectId,
        target_realm: usize,
        memo: &mut std::collections::HashMap<rusty_js_gc::ObjectId, rusty_js_gc::ObjectId>,
    ) -> rusty_js_gc::ObjectId {
        if let Some(&existing) = memo.get(&source) {
            return existing;
        }

        let (
            src_proto,
            src_shape_values,
            src_private_fields,
            src_private_home,
            src_private_outer_homes,
            src_private_pending_homes,
            src_dense_elements,
        );
        let new_id = {
            let (
                shell,
                proto,
                shape_values,
                private_fields,
                private_home,
                outer_homes,
                pending,
                dense,
            ) = {
                let src = self.obj(source);
                use crate::value::InternalKind as IK;
                let new_internal_kind = match &src.internal_kind {
                    IK::Function(fi) => IK::Function(Box::new(crate::value::FunctionInternals {
                        name: fi.name.clone(),
                        length: fi.length,
                        native: fi.native.clone(),
                        call_effect: fi.call_effect,
                        is_constructor: fi.is_constructor,
                        creation_realm: target_realm,
                        roots: Vec::new(),
                    })),
                    IK::Ordinary => IK::Ordinary,
                    IK::Array => IK::Array,
                    IK::Error => IK::Error,
                    IK::RegExp(re) => IK::RegExp(Box::new(crate::value::RegExpInternals {
                        source: re.source.clone(),
                        flags: re.flags.clone(),
                        compiled: re.compiled.clone(),
                        last_index: re.last_index,
                    })),
                    _ => IK::Ordinary,
                };
                let mut shell = crate::value::Object::new_ordinary();
                shell.extensible = src.extensible;
                shell.shape = src.shape.clone();

                shell.properties = src.properties.clone();
                shell.shape_values = src.shape_values.clone();
                shell.private_members = src.private_members.clone();
                shell.private_home = src.private_home;
                shell.private_outer_homes = src.private_outer_homes.clone();
                shell.private_pending_homes = src.private_pending_homes.clone();
                shell.dense_elements = src.dense_elements.clone();

                shell.internal_kind = new_internal_kind;
                (
                    shell,
                    src.proto,
                    src.shape_values.clone(),
                    src.private_members()
                        .map(|pm| pm.fields.clone())
                        .unwrap_or_default(),
                    src.private_home,
                    src.private_outer_homes.clone(),
                    src.private_pending_homes.clone(),
                    src.dense_elements.clone(),
                )
            };
            src_proto = proto;
            src_shape_values = shape_values;
            src_private_fields = private_fields;
            src_private_home = private_home;
            src_private_outer_homes = outer_homes;
            src_private_pending_homes = pending;
            src_dense_elements = dense;
            let new_id = self.heap.alloc_with_owner(shell, target_realm);

            self.reset_object_content_epoch_slot(new_id);
            self.refresh_inline_ic_heap_base_after_alloc();
            if self.heap.should_collect() {
                self.request_collect();
            }

            memo.insert(source, new_id);
            new_id
        };

        let new_proto =
            src_proto.map(|id| self.clone_intrinsic_object_edge(id, target_realm, memo));
        let new_shape_values: Vec<Value> = src_shape_values
            .iter()
            .map(|value| match value {
                Value::Object(id) => {
                    Value::Object(self.clone_intrinsic_object_edge(*id, target_realm, memo))
                }
                other => other.clone(),
            })
            .collect();
        let new_private_fields: indexmap::IndexMap<String, Value> = src_private_fields
            .iter()
            .map(|(key, value)| {
                let value = match value {
                    Value::Object(id) => {
                        Value::Object(self.clone_intrinsic_object_edge(*id, target_realm, memo))
                    }
                    other => other.clone(),
                };
                (key.clone(), value)
            })
            .collect();
        let new_private_home =
            src_private_home.map(|id| self.clone_intrinsic_object_edge(id, target_realm, memo));
        let new_private_outer_homes: Vec<_> = src_private_outer_homes
            .iter()
            .map(|id| self.clone_intrinsic_object_edge(*id, target_realm, memo))
            .collect();
        let new_private_pending_homes: Vec<_> = src_private_pending_homes
            .iter()
            .map(|id| self.clone_intrinsic_object_edge(*id, target_realm, memo))
            .collect();
        let new_dense_elements: Vec<Value> = src_dense_elements
            .iter()
            .map(|value| match value {
                Value::Object(id) => {
                    Value::Object(self.clone_intrinsic_object_edge(*id, target_realm, memo))
                }
                other => other.clone(),
            })
            .collect();
        {
            let out = self.obj_mut(new_id);
            out.proto = new_proto;
            out.shape_values = new_shape_values;
            if !new_private_fields.is_empty() {
                out.private_members_mut().fields = new_private_fields;
            }
            out.private_home = new_private_home;
            out.private_outer_homes = new_private_outer_homes;
            out.private_pending_homes = new_private_pending_homes;
            out.dense_elements = new_dense_elements;
        }
        let keys: Vec<crate::value::PropertyKey> =
            self.obj(new_id).properties.keys().cloned().collect();
        for key in keys {
            let (val, getter, setter) = {
                let d = &self.obj(new_id).properties[&key];
                (d.value.clone(), d.getter.clone(), d.setter.clone())
            };
            let new_val = match val {
                Value::Object(id) => Some(Value::Object(self.clone_intrinsic_object_edge(
                    id,
                    target_realm,
                    memo,
                ))),
                _ => None,
            };
            let new_getter =
                match getter {
                    Some(Value::Object(id)) => Some(Value::Object(
                        self.clone_intrinsic_object_edge(id, target_realm, memo),
                    )),
                    _ => None,
                };
            let new_setter =
                match setter {
                    Some(Value::Object(id)) => Some(Value::Object(
                        self.clone_intrinsic_object_edge(id, target_realm, memo),
                    )),
                    _ => None,
                };
            if new_val.is_some() || new_getter.is_some() || new_setter.is_some() {
                if let Some(d) = self.obj_mut(new_id).properties.get_mut(&key) {
                    if let Some(v) = new_val {
                        d.value = v;
                    }
                    if new_getter.is_some() {
                        d.getter = new_getter;
                    }
                    if new_setter.is_some() {
                        d.setter = new_setter;
                    }
                }
            }
        }
        new_id
    }

    fn clone_intrinsic_object_edge(
        &mut self,
        id: rusty_js_gc::ObjectId,
        target_realm: usize,
        memo: &mut std::collections::HashMap<rusty_js_gc::ObjectId, rusty_js_gc::ObjectId>,
    ) -> rusty_js_gc::ObjectId {
        if self.heap.owner(id) == Some(target_realm) {
            return id;
        }
        if self.heap.get(id).is_none() {
            return id;
        }
        self.clone_intrinsic_proto_memoized(id, target_realm, memo)
    }

    pub fn compartment_realm_for(&mut self, name: &str, version: &str) -> usize {
        let key = format!("{name}@{version}");
        if let Some(idx) = self.compartment_module_routing.package_realm(&key) {
            return idx;
        }

        let allow: std::collections::HashSet<&'static str> =
            Self::intrinsic_name_allowlist().iter().copied().collect();
        let endow: std::collections::HashMap<String, Value> = self
            .snapshot_global_string_props()
            .into_iter()
            .filter(|(k, _)| !allow.contains(k.as_str()))
            .collect();
        let idx = self.allocate_compartment_realm(endow);
        self.compartment_module_routing
            .insert_package_realm(key, idx);
        idx
    }

    pub fn allocate_compartment_realm(
        &mut self,
        endowments: std::collections::HashMap<String, Value>,
    ) -> usize {
        let idx = self.allocate_realm();
        for (k, v) in endowments {
            self.realms[idx].globals_overrides.insert(k, v);
        }

        self.realms[idx].ambient_denied = true;
        idx
    }

    pub fn allocate_realm(&mut self) -> usize {
        let target_realm = self.realms.len();
        let array_p = self.clone_realm_template_prototype("Array");
        let object_p = self.clone_realm_template_prototype("Object");
        if let Some(o) = object_p {
            self.obj_mut(o).proto = None;
        }
        let function_p = self.clone_realm_template_prototype("Function");
        if let (Some(f), Some(o)) = (function_p, object_p) {
            self.obj_mut(f).proto = Some(o);
        }
        let async_function_p = self
            .async_function_prototype
            .map(|id| self.clone_intrinsic_proto(id));
        if let (Some(f), Some(function_proto)) = (async_function_p, function_p) {
            self.obj_mut(f).proto = Some(function_proto);
        }
        let iterator_p = self.clone_realm_template_prototype("Iterator");
        let array_iterator_p = self
            .array_iterator_prototype
            .map(|id| self.clone_intrinsic_proto(id));
        let string_iterator_p = self
            .string_iterator_prototype
            .map(|id| self.clone_intrinsic_proto(id));
        let regexp_string_iterator_p = self
            .regexp_string_iterator_prototype
            .map(|id| self.clone_intrinsic_proto(id));
        if let (Some(i), Some(o)) = (iterator_p, object_p) {
            self.obj_mut(i).proto = Some(o);
        }
        if let (Some(a), Some(i)) = (array_iterator_p, iterator_p) {
            self.obj_mut(a).proto = Some(i);
        }
        if let (Some(s), Some(i)) = (string_iterator_p, iterator_p) {
            self.obj_mut(s).proto = Some(i);
        }
        if let (Some(r), Some(i)) = (regexp_string_iterator_p, iterator_p) {
            self.obj_mut(r).proto = Some(i);
        }
        let generator_p = self
            .generator_prototype
            .map(|id| self.clone_intrinsic_proto(id));
        if let (Some(g), Some(i)) = (generator_p, iterator_p) {
            self.obj_mut(g).proto = Some(i);
        }
        let generator_function_p = self
            .generator_function_prototype
            .map(|id| self.clone_intrinsic_proto(id));
        if let (Some(f), Some(function_proto)) = (generator_function_p, function_p) {
            self.obj_mut(f).proto = Some(function_proto);
        }
        if let (Some(f), Some(g)) = (generator_function_p, generator_p) {
            self.obj_mut(f)
                .set_own_internal("prototype".into(), Value::Object(g));
        }

        if let Some(f) = generator_function_p {
            if let Value::Object(orig_ctor) = self.object_get(f, "constructor") {
                let cloned_ctor = self.clone_intrinsic_proto(orig_ctor);
                if let Some(fp) = function_p {
                    self.obj_mut(cloned_ctor).proto = Some(fp);
                }
                self.obj_mut(cloned_ctor)
                    .set_own_frozen("prototype".into(), Value::Object(f));
                self.obj_mut(f)
                    .set_own_internal("constructor".into(), Value::Object(cloned_ctor));
            }
        }
        let async_iterator_p = self
            .async_iterator_prototype
            .map(|id| self.clone_intrinsic_proto(id));
        if let (Some(i), Some(iterator_proto)) = (async_iterator_p, iterator_p) {
            self.obj_mut(i).proto = Some(iterator_proto);
        }
        let async_generator_p = self
            .async_generator_prototype
            .map(|id| self.clone_intrinsic_proto(id));
        if let (Some(g), Some(i)) = (async_generator_p, async_iterator_p) {
            self.obj_mut(g).proto = Some(i);
        }
        let async_generator_function_p = self
            .async_generator_function_prototype
            .map(|id| self.clone_intrinsic_proto(id));
        if let (Some(f), Some(function_proto)) = (async_generator_function_p, function_p) {
            self.obj_mut(f).proto = Some(function_proto);
        }
        if let (Some(f), Some(g)) = (async_generator_function_p, async_generator_p) {
            self.obj_mut(f)
                .set_own_internal("prototype".into(), Value::Object(g));
        }

        if let Some(f) = async_generator_function_p {
            if let Value::Object(orig_ctor) = self.object_get(f, "constructor") {
                let cloned_ctor = self.clone_intrinsic_proto(orig_ctor);
                if let Some(fp) = function_p {
                    self.obj_mut(cloned_ctor).proto = Some(fp);
                }
                self.obj_mut(cloned_ctor)
                    .set_own_frozen("prototype".into(), Value::Object(f));
                self.obj_mut(f)
                    .set_own_internal("constructor".into(), Value::Object(cloned_ctor));
            }
        }
        let promise_p = self.clone_realm_template_prototype("Promise");
        let string_p = self.clone_realm_template_prototype("String");
        let number_p = self.clone_realm_template_prototype("Number");
        let boolean_p = self.clone_realm_template_prototype("Boolean");
        let bigint_p = self.clone_realm_template_prototype("BigInt");
        let symbol_p = self.clone_realm_template_prototype("Symbol");
        let regexp_p = self.clone_realm_template_prototype("RegExp");
        if let (Some(re), Some(object_proto)) = (regexp_p, object_p) {
            let cloned = self.obj_mut(re);
            cloned.proto = Some(object_proto);
            cloned.properties.clear();
            cloned.shape = None;
            cloned.shape_values.clear();
            crate::regexp::install_regexp_proto(self, re);
            self.retarget_descriptor_functions_to_realm(re, target_realm, function_p);
        }
        let error_p = match self.realm_template_global("Error") {
            Value::Object(error_ctor) => match self.object_get(error_ctor, "prototype") {
                Value::Object(error_proto) => Some(self.clone_intrinsic_proto(error_proto)),
                _ => None,
            },
            _ => None,
        };
        if let Some(error_proto) = error_p {

            if let Some(object_proto) = object_p {
                self.obj_mut(error_proto).proto = Some(object_proto);
            }
            crate::intrinsics::install_error_stack_accessor(self, error_proto);
            self.retarget_descriptor_functions_to_realm(error_proto, target_realm, function_p);
        }

        for intrinsic_proto in [
            array_p, object_p, function_p, promise_p, string_p, number_p, boolean_p, bigint_p,
            symbol_p, regexp_p, error_p, iterator_p,
        ]
        .into_iter()
        .flatten()
        {
            self.retarget_descriptor_functions_to_realm(intrinsic_proto, target_realm, function_p);
        }
        let mut overrides = std::collections::HashMap::new();
        for (name, new_proto) in [
            ("Array", array_p),
            ("Object", object_p),
            ("Function", function_p),
            ("Promise", promise_p),
            ("String", string_p),
            ("Number", number_p),
            ("Boolean", boolean_p),
            ("BigInt", bigint_p),
            ("Symbol", symbol_p),
            ("RegExp", regexp_p),
            ("Error", error_p),
            ("Iterator", iterator_p),
        ] {

            let global_ctor = self.realm_template_global(name);
            if let (false, Some(new_proto)) = (matches!(global_ctor, Value::Undefined), new_proto) {
                if let Value::Object(orig_ctor_id) = global_ctor {
                    let cloned_ctor = self.clone_intrinsic_proto(orig_ctor_id);
                    self.obj_mut(cloned_ctor)
                        .set_own_frozen("prototype".into(), Value::Object(new_proto));
                    if let crate::value::InternalKind::Function(function) =
                        &mut self.obj_mut(cloned_ctor).internal_kind
                    {
                        function.creation_realm = target_realm;
                        self.heap.set_owner(cloned_ctor, target_realm);
                        self.obj_mut(cloned_ctor).proto = function_p.or(self.function_prototype);
                    }
                    self.obj_mut(new_proto)
                        .set_own_internal("constructor".into(), Value::Object(cloned_ctor));
                    if name == "RegExp" {
                        crate::regexp::install_legacy_regexp_accessors(self, cloned_ctor);
                        self.retarget_descriptor_functions_to_realm(
                            cloned_ctor,
                            target_realm,
                            function_p,
                        );
                    }
                    overrides.insert(name.to_string(), Value::Object(cloned_ctor));
                }
            }
        }

        for name in ["ArrayBuffer", "DataView", "SharedArrayBuffer"] {
            let global_ctor = self.realm_template_global(name);
            let Value::Object(orig_ctor_id) = global_ctor else {
                continue;
            };
            let cloned_ctor = self.clone_intrinsic_proto(orig_ctor_id);
            if let Some(function_proto) = function_p {
                self.obj_mut(cloned_ctor).proto = Some(function_proto);
            }
            if let Value::Object(cloned_proto) = self.object_get(cloned_ctor, "prototype") {
                self.obj_mut(cloned_proto)
                    .set_own_internal("constructor".into(), Value::Object(cloned_ctor));
                if let Some(object_proto) = object_p {
                    if self.obj(cloned_proto).proto == self.object_prototype {
                        self.obj_mut(cloned_proto).proto = Some(object_proto);
                    }
                }
                self.set_descriptor_function_creation_realm(cloned_proto, target_realm);
            }
            self.set_descriptor_function_creation_realm(cloned_ctor, target_realm);
            overrides.insert(name.to_string(), Value::Object(cloned_ctor));
        }

        if let Value::Object(proxy_ctor) = self.realm_template_global("Proxy") {
            let cloned_proxy = self.clone_intrinsic_proto(proxy_ctor);
            if let Some(function_proto) = function_p {
                self.obj_mut(cloned_proxy).proto = Some(function_proto);
            }
            if let Value::Object(proxy_proto) = self.object_get(cloned_proxy, "prototype") {
                self.obj_mut(proxy_proto)
                    .set_own_internal("constructor".into(), Value::Object(cloned_proxy));
                if let Some(object_proto) = object_p {
                    if self.obj(proxy_proto).proto == self.object_prototype {
                        self.obj_mut(proxy_proto).proto = Some(object_proto);
                    }
                }
                self.set_descriptor_function_creation_realm(proxy_proto, target_realm);
            }
            self.set_descriptor_function_creation_realm(cloned_proxy, target_realm);
            overrides.insert("Proxy".to_string(), Value::Object(cloned_proxy));
        }

        {
            let mut memo: std::collections::HashMap<rusty_js_gc::ObjectId, rusty_js_gc::ObjectId> =
                std::collections::HashMap::new();
            if let (Some(root_fp), Some(cloned_fp)) = (self.function_prototype, function_p) {
                memo.insert(root_fp, cloned_fp);
            }
            if let (Some(root_op), Some(cloned_op)) = (self.object_prototype, object_p) {
                memo.insert(root_op, cloned_op);
            }
            for name in [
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
            ] {
                let Value::Object(orig_ctor_id) = self.realm_template_global(name) else {
                    continue;
                };
                let cloned_ctor =
                    self.clone_intrinsic_proto_memoized(orig_ctor_id, target_realm, &mut memo);
                self.set_descriptor_function_creation_realm(cloned_ctor, target_realm);
                if let Value::Object(cloned_proto) = self.object_get(cloned_ctor, "prototype") {
                    self.obj_mut(cloned_proto)
                        .set_own_internal("constructor".into(), Value::Object(cloned_ctor));
                    self.set_descriptor_function_creation_realm(cloned_proto, target_realm);
                }
                overrides.insert(name.to_string(), Value::Object(cloned_ctor));
            }
        }
        for name in [
            "TypeError",
            "RangeError",
            "SyntaxError",
            "ReferenceError",
            "URIError",
            "EvalError",
            "AggregateError",
            "SuppressedError",
        ] {
            let global_ctor = self.realm_template_global(name);
            let Value::Object(orig_ctor_id) = global_ctor else {
                continue;
            };
            let Some(error_proto) = error_p else {
                continue;
            };
            let Value::Object(orig_proto_id) = self.object_get(orig_ctor_id, "prototype") else {
                continue;
            };
            let cloned_proto = self.clone_intrinsic_proto(orig_proto_id);
            self.obj_mut(cloned_proto).proto = Some(error_proto);
            let cloned_ctor = self.clone_intrinsic_proto(orig_ctor_id);
            self.obj_mut(cloned_ctor)
                .set_own_frozen("prototype".into(), Value::Object(cloned_proto));
            self.obj_mut(cloned_proto)
                .set_own_internal("constructor".into(), Value::Object(cloned_ctor));

            let native = match &self.obj(cloned_ctor).internal_kind {
                crate::value::InternalKind::Function(fi) => fi.native.clone(),
                _ => continue,
            };
            if let crate::value::InternalKind::Function(fi) =
                &mut self.obj_mut(cloned_ctor).internal_kind
            {
                let fallback_ctor = cloned_ctor;
                fi.native = std::rc::Rc::new(move |rt, args| {
                    if rt.current_new_target.is_some() {
                        return native(rt, args);
                    }
                    let prior = std::mem::replace(
                        &mut rt.current_new_target,
                        Some(Value::Object(fallback_ctor)),
                    );

                    let prior_this = std::mem::replace(&mut rt.current_this, Value::Undefined);
                    let result = native(rt, args);
                    rt.current_this = prior_this;
                    rt.current_new_target = prior;
                    result
                });
            }

            if name != "Error" {
                if let Some(Value::Object(realm_error_ctor)) = overrides.get("Error") {
                    self.obj_mut(cloned_ctor).proto = Some(*realm_error_ctor);
                }
            }
            overrides.insert(name.to_string(), Value::Object(cloned_ctor));
        }

        for name in ["Math", "JSON", "Reflect", "Atomics"] {
            let Value::Object(template_ns) = self.realm_template_global(name) else {
                continue;
            };
            let cloned_ns = self.clone_intrinsic_proto(template_ns);
            if let Some(object_proto) = object_p {
                self.obj_mut(cloned_ns).proto = Some(object_proto);
            }
            self.retarget_descriptor_functions_to_realm(cloned_ns, target_realm, function_p);
            overrides.insert(name.to_string(), Value::Object(cloned_ns));
        }
        self.realms.push(RealmRecord {
            global: None,
            vm_context: None,
            vm_global_baseline: std::collections::HashMap::new(),
            object_prototype: object_p,
            array_prototype: array_p,
            function_prototype: function_p,
            async_function_prototype: async_function_p,
            promise_prototype: promise_p,
            promise_prototype_then: promise_p.and_then(|proto| {
                match self.object_get(proto, "then") {
                    Value::Object(id) => Some(id),
                    _ => None,
                }
            }),
            string_prototype: string_p,
            number_prototype: number_p,
            boolean_prototype: boolean_p,
            bigint_prototype: bigint_p,
            symbol_prototype: symbol_p,
            regexp_prototype: regexp_p,
            iterator_prototype: iterator_p,
            array_iterator_prototype: array_iterator_p,
            string_iterator_prototype: string_iterator_p,
            regexp_string_iterator_prototype: regexp_string_iterator_p,
            generator_prototype: generator_p,
            generator_function_prototype: generator_function_p,
            async_iterator_prototype: async_iterator_p,
            async_generator_prototype: async_generator_p,
            async_generator_function_prototype: async_generator_function_p,
            globals_overrides: overrides,
            membrane_roots: Vec::new(),
            global_lexical_bindings: std::collections::HashMap::new(),
            global_immutable_lexical_bindings: std::collections::HashSet::new(),
            global_var_names: std::collections::HashSet::new(),
            primordial_snapshot: Vec::new(),
            ambient_denied: false,
            independent_gc_allowed: false,
            primordial_full_snapshot: Vec::new(),
            capability_mode: crate::caps::CapMode::Compat,
            intl_fallback_symbol: None,
            microtask_mode_after_evaluate: false,
            code_generation_strings_disallowed: false,
            code_generation_wasm_disallowed: false,
        });
        let idx = self.realms.len() - 1;

        let ctor_ids: Vec<rusty_js_gc::ObjectId> = self.realms[idx]
            .globals_overrides
            .values()
            .filter_map(|v| match v {
                Value::Object(id) => Some(*id),
                _ => None,
            })
            .collect();
        for ctor in ctor_ids {
            if let crate::value::InternalKind::Function(fi) = &mut self.obj_mut(ctor).internal_kind
            {
                fi.creation_realm = idx;
            }
            self.set_descriptor_function_creation_realm(ctor, idx);
            if let Value::Object(proto) = self.object_get(ctor, "prototype") {
                self.set_descriptor_function_creation_realm(proto, idx);
            }
        }

        for proto in [regexp_p, array_p, object_p, string_p]
            .into_iter()
            .flatten()
        {
            self.set_descriptor_function_creation_realm(proto, idx);
        }
        idx
    }

    fn retarget_descriptor_functions_to_realm(
        &mut self,
        object: rusty_js_gc::ObjectId,
        realm_idx: usize,
        function_proto: Option<rusty_js_gc::ObjectId>,
    ) {
        let mut function_ids = Vec::new();
        for desc in self.obj(object).properties.values() {
            if let Value::Object(id) = desc.value {
                function_ids.push(id);
            }
            if let Some(Value::Object(id)) = desc.getter {
                function_ids.push(id);
            }
            if let Some(Value::Object(id)) = desc.setter {
                function_ids.push(id);
            }
        }
        for id in function_ids {
            if let crate::value::InternalKind::Function(fi) = &mut self.obj_mut(id).internal_kind {
                fi.creation_realm = realm_idx;
                self.heap.set_owner(id, realm_idx);
                self.obj_mut(id).proto = function_proto.or(self.function_prototype);
            }
        }
    }

    fn set_descriptor_function_creation_realm(
        &mut self,
        object: rusty_js_gc::ObjectId,
        realm_idx: usize,
    ) {
        let mut function_ids = Vec::new();
        for desc in self.obj(object).properties.values() {
            if let Value::Object(id) = desc.value {
                function_ids.push(id);
            }
            if let Some(Value::Object(id)) = desc.getter {
                function_ids.push(id);
            }
            if let Some(Value::Object(id)) = desc.setter {
                function_ids.push(id);
            }
        }
        for id in function_ids {
            if let crate::value::InternalKind::Function(fi) = &mut self.obj_mut(id).internal_kind {
                fi.creation_realm = realm_idx;
            }
        }
    }

    pub(super) fn shared_intrinsic_prototype_name_for_current_realm(
        &self,
        id: rusty_js_gc::ObjectId,
    ) -> Option<(usize, &'static str)> {
        let realm_idx = self.effective_intrinsic_write_realm()?;
        if realm_idx == 0 || self.heap.owner(id) == Some(realm_idx) {
            return None;
        }
        let realm = self.realms.get(realm_idx)?;
        if realm.object_prototype == Some(id) && self.object_prototype == Some(id) {
            Some((realm_idx, "Object"))
        } else if realm.array_prototype == Some(id) && self.array_prototype == Some(id) {
            Some((realm_idx, "Array"))
        } else if realm.function_prototype == Some(id) && self.function_prototype == Some(id) {
            Some((realm_idx, "Function"))
        } else if realm.promise_prototype == Some(id) && self.promise_prototype == Some(id) {
            Some((realm_idx, "Promise"))
        } else if realm.string_prototype == Some(id) && self.string_prototype == Some(id) {
            Some((realm_idx, "String"))
        } else if realm.number_prototype == Some(id) && self.number_prototype == Some(id) {
            Some((realm_idx, "Number"))
        } else if realm.boolean_prototype == Some(id) && self.boolean_prototype == Some(id) {
            Some((realm_idx, "Boolean"))
        } else if realm.bigint_prototype == Some(id) && self.bigint_prototype == Some(id) {
            Some((realm_idx, "BigInt"))
        } else if realm.symbol_prototype == Some(id) && self.symbol_prototype == Some(id) {
            Some((realm_idx, "Symbol"))
        } else if realm.regexp_prototype == Some(id) && self.regexp_prototype == Some(id) {
            Some((realm_idx, "RegExp"))
        } else if realm.iterator_prototype == Some(id) && self.iterator_prototype == Some(id) {
            Some((realm_idx, "Iterator"))
        } else {
            None
        }
    }

    pub(super) fn shared_intrinsic_global_name_for_current_realm(
        &self,
        id: rusty_js_gc::ObjectId,
    ) -> Option<(usize, &'static str)> {
        let realm_idx = self.effective_intrinsic_write_realm()?;
        if realm_idx == 0 || self.heap.owner(id) == Some(realm_idx) {
            return None;
        }
        let gt = self.realms.get(realm_idx)?.global?;
        for name in Self::intrinsic_name_allowlist() {

            if *name == "globalThis" {
                continue;
            }
            if matches!(self.object_get(gt, name), Value::Object(obj) if obj == id) {
                return Some((realm_idx, name));
            }
            if matches!(self.engine_helpers.get(*name), Some(Value::Object(obj)) if *obj == id) {
                return Some((realm_idx, name));
            }
        }
        None
    }

    fn effective_intrinsic_write_realm(&self) -> Option<usize> {
        if self.current_realm != 0 {
            return Some(self.current_realm);
        }
        let gt = self.global_object?;
        self.realms
            .iter()
            .enumerate()
            .find_map(|(idx, realm)| (idx != 0 && realm.global == Some(gt)).then_some(idx))
    }

    fn set_current_realm_intrinsic_prototype(
        &mut self,
        realm_idx: usize,
        name: &str,
        cloned_proto: rusty_js_gc::ObjectId,
    ) {
        match name {
            "Object" => {
                self.realms[realm_idx].object_prototype = Some(cloned_proto);
                self.object_prototype = Some(cloned_proto);
            }
            "Array" => {
                self.realms[realm_idx].array_prototype = Some(cloned_proto);
                self.array_prototype = Some(cloned_proto);
            }
            "Function" => {
                self.realms[realm_idx].function_prototype = Some(cloned_proto);
                self.function_prototype = Some(cloned_proto);
            }
            "Promise" => {
                self.realms[realm_idx].promise_prototype = Some(cloned_proto);
                self.promise_prototype = Some(cloned_proto);
            }
            "String" => {
                self.realms[realm_idx].string_prototype = Some(cloned_proto);
                self.string_prototype = Some(cloned_proto);
            }
            "Number" => {
                self.realms[realm_idx].number_prototype = Some(cloned_proto);
                self.number_prototype = Some(cloned_proto);
            }
            "Boolean" => {
                self.realms[realm_idx].boolean_prototype = Some(cloned_proto);
                self.boolean_prototype = Some(cloned_proto);
            }
            "BigInt" => {
                self.realms[realm_idx].bigint_prototype = Some(cloned_proto);
                self.bigint_prototype = Some(cloned_proto);
            }
            "Symbol" => {
                self.realms[realm_idx].symbol_prototype = Some(cloned_proto);
                self.symbol_prototype = Some(cloned_proto);
            }
            "RegExp" => {
                self.realms[realm_idx].regexp_prototype = Some(cloned_proto);
                self.regexp_prototype = Some(cloned_proto);
            }
            "Iterator" => {
                self.realms[realm_idx].iterator_prototype = Some(cloned_proto);
                self.iterator_prototype = Some(cloned_proto);
            }
            _ => {}
        }
    }

    pub(super) fn detach_current_realm_intrinsic_target_for_write(
        &mut self,
        id: rusty_js_gc::ObjectId,
    ) -> rusty_js_gc::ObjectId {
        if let Some((realm_idx, name)) = self.shared_intrinsic_global_name_for_current_realm(id) {
            let mut memo = std::collections::HashMap::new();
            let cloned = self.clone_intrinsic_proto_memoized(id, realm_idx, &mut memo);
            self.realms[realm_idx]
                .globals_overrides
                .insert(name.to_string(), Value::Object(cloned));
            if let Some(gt) = self.realms[realm_idx].global {
                self.obj_mut(gt).dict_mut().insert(
                    crate::value::PropertyKey::String(name.to_string()),
                    crate::value::PropertyDescriptor {
                        value: Value::Object(cloned),
                        writable: true,
                        enumerable: false,
                        configurable: true,
                        getter: None,
                        setter: None,
                    },
                );
            }
            return cloned;
        }

        let Some((realm_idx, name)) = self.shared_intrinsic_prototype_name_for_current_realm(id)
        else {
            return id;
        };
        let mut memo = std::collections::HashMap::new();
        let cloned_proto = self.clone_intrinsic_proto_memoized(id, realm_idx, &mut memo);
        self.set_current_realm_intrinsic_prototype(realm_idx, name, cloned_proto);

        if let Value::Object(cloned_ctor) = self.object_get(cloned_proto, "constructor") {
            self.obj_mut(cloned_ctor)
                .set_own_frozen("prototype".into(), Value::Object(cloned_proto));
            self.obj_mut(cloned_proto)
                .set_own_internal("constructor".into(), Value::Object(cloned_ctor));
            self.realms[realm_idx]
                .globals_overrides
                .insert(name.to_string(), Value::Object(cloned_ctor));
            if let Some(gt) = self.realms[realm_idx].global {
                self.obj_mut(gt).dict_mut().insert(
                    crate::value::PropertyKey::String(name.to_string()),
                    crate::value::PropertyDescriptor {
                        value: Value::Object(cloned_ctor),
                        writable: true,
                        enumerable: false,
                        configurable: true,
                        getter: None,
                        setter: None,
                    },
                );
            }
        }

        cloned_proto
    }

    pub fn intrinsic_name_allowlist() -> &'static [&'static str] {
        &[

            "Object",
            "Function",
            "Boolean",
            "Symbol",
            "Error",
            "AggregateError",
            "EvalError",
            "RangeError",
            "ReferenceError",
            "SyntaxError",
            "TypeError",
            "URIError",

            "Number",
            "BigInt",
            "Math",
            "Date",
            "JSON",

            "Array",
            "TypedArray",
            "String",
            "RegExp",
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
            "ArrayBuffer",
            "DataView",
            "SharedArrayBuffer",
            "Atomics",

            "Map",
            "Set",
            "WeakMap",
            "WeakRef",
            "WeakSet",
            "FinalizationRegistry",
            "Composite",

            "Proxy",
            "Reflect",

            "Promise",

            "TextEncoder",
            "TextDecoder",

            "Iterator",
            "AsyncIterator",
            "ShadowRealm",

            "globalThis",
            "undefined",
            "NaN",
            "Infinity",
            "eval",
            "parseInt",
            "parseFloat",
            "isNaN",
            "isFinite",
            "encodeURI",
            "encodeURIComponent",
            "decodeURI",
            "decodeURIComponent",

            "__destr_array_rest",
            "__destr_object_rest",
            "__destr_object_check",
            "__destr_iter_open",
            "__destr_iter_step",
            "__destr_iter_rest",
            "__destr_iter_close",
            "__array_extend",
            "__await",
            "__yield_push__",
            "__yield_delegate__",
            "__install_method__",
            "__install_method_obj__",
            "__install_accessor__",
            "__install_accessor_obj__",
            "__super_get_home",
            "__super_base_home",
            "__super_get_base",
            "__super_set",
            "__super_delete",
            "__cruft_tolerate",
            "__post_eval_trace",
        ]
    }

    pub fn enter_realm(&mut self, idx: usize) -> usize {
        let prior = self.current_realm;
        self.clear_global_var_property_slots();
        self.clear_recent_global_var_names();
        let ambient_denied = self.realms[idx].ambient_denied;

        let mut ambient_global_swap: Option<(bool, Option<rusty_js_gc::ObjectId>)> = None;
        if ambient_denied {

            let own_global = self.realms[idx].global;
            let swapped = own_global.filter(|g| self.global_object != Some(*g));
            let active = self.global_object;
            if let Some(global) = swapped {
                self.global_object = Some(global);
            }
            let full = self.snapshot_global_string_descriptors();

            self.realms[idx].primordial_full_snapshot.push(full);
            let allow: std::collections::HashSet<&'static str> =
                Self::intrinsic_name_allowlist().iter().copied().collect();
            self.retain_global_string_props(&allow);
            ambient_global_swap = Some((swapped.is_some(), active));
        }
        let (over_keys, over_values): (Vec<String>, Vec<Value>) = {
            let r = &self.realms[idx];
            (
                r.globals_overrides.keys().cloned().collect(),
                r.globals_overrides.values().cloned().collect(),
            )
        };

        let _override_value_roots = self.push_temporary_value_roots(&over_values);
        let mut snapshot = std::collections::HashMap::new();
        for (k, v) in over_keys.iter().zip(over_values.iter().cloned()) {
            let prev = self.global_get(k);
            if !matches!(prev, Value::Undefined) {
                snapshot.insert(k.clone(), prev);
            }
            self.define_global_property(k, v);
        }
        self.realms[idx].primordial_snapshot.push(snapshot);

        if let Some((true, active)) = ambient_global_swap {
            self.global_object = active;
        }
        self.current_realm = idx;
        let r = &self.realms[idx];
        self.array_prototype = r.array_prototype;
        self.object_prototype = r.object_prototype;
        self.function_prototype = r.function_prototype;
        self.async_function_prototype = r.async_function_prototype;
        self.promise_prototype = r.promise_prototype;
        self.promise_prototype_then = r.promise_prototype_then;
        self.string_prototype = r.string_prototype;
        self.number_prototype = r.number_prototype;
        self.boolean_prototype = r.boolean_prototype;
        self.bigint_prototype = r.bigint_prototype;
        self.symbol_prototype = r.symbol_prototype;
        self.regexp_prototype = r.regexp_prototype;
        self.iterator_prototype = r.iterator_prototype;
        self.array_iterator_prototype = r.array_iterator_prototype;
        self.string_iterator_prototype = r.string_iterator_prototype;
        self.regexp_string_iterator_prototype = r.regexp_string_iterator_prototype;
        self.generator_prototype = r.generator_prototype;
        self.generator_function_prototype = r.generator_function_prototype;
        self.async_iterator_prototype = r.async_iterator_prototype;
        self.async_generator_prototype = r.async_generator_prototype;
        self.async_generator_function_prototype = r.async_generator_function_prototype;
        prior
    }

    pub(crate) fn swap_realm_intrinsics_only(&mut self, idx: usize) -> RealmRecord {
        let snapshot = RealmRecord {
            object_prototype: self.object_prototype,
            array_prototype: self.array_prototype,
            function_prototype: self.function_prototype,
            async_function_prototype: self.async_function_prototype,
            promise_prototype: self.promise_prototype,
            promise_prototype_then: self.promise_prototype_then,
            string_prototype: self.string_prototype,
            number_prototype: self.number_prototype,
            boolean_prototype: self.boolean_prototype,
            bigint_prototype: self.bigint_prototype,
            symbol_prototype: self.symbol_prototype,
            regexp_prototype: self.regexp_prototype,
            iterator_prototype: self.iterator_prototype,
            array_iterator_prototype: self.array_iterator_prototype,
            string_iterator_prototype: self.string_iterator_prototype,
            regexp_string_iterator_prototype: self.regexp_string_iterator_prototype,
            generator_prototype: self.generator_prototype,
            generator_function_prototype: self.generator_function_prototype,
            async_iterator_prototype: self.async_iterator_prototype,
            async_generator_prototype: self.async_generator_prototype,
            async_generator_function_prototype: self.async_generator_function_prototype,
            ..RealmRecord::default()
        };
        let r = &self.realms[idx];
        self.object_prototype = r.object_prototype;
        self.array_prototype = r.array_prototype;
        self.function_prototype = r.function_prototype;
        self.async_function_prototype = r.async_function_prototype;
        self.promise_prototype = r.promise_prototype;
        self.promise_prototype_then = r.promise_prototype_then;
        self.string_prototype = r.string_prototype;
        self.number_prototype = r.number_prototype;
        self.boolean_prototype = r.boolean_prototype;
        self.bigint_prototype = r.bigint_prototype;
        self.symbol_prototype = r.symbol_prototype;
        self.regexp_prototype = r.regexp_prototype;
        self.iterator_prototype = r.iterator_prototype;
        self.array_iterator_prototype = r.array_iterator_prototype;
        self.string_iterator_prototype = r.string_iterator_prototype;
        self.regexp_string_iterator_prototype = r.regexp_string_iterator_prototype;
        self.generator_prototype = r.generator_prototype;
        self.generator_function_prototype = r.generator_function_prototype;
        self.async_iterator_prototype = r.async_iterator_prototype;
        self.async_generator_prototype = r.async_generator_prototype;
        self.async_generator_function_prototype = r.async_generator_function_prototype;
        snapshot
    }

    pub(crate) fn restore_realm_intrinsics_only(&mut self, snapshot: RealmRecord) {
        self.object_prototype = snapshot.object_prototype;
        self.array_prototype = snapshot.array_prototype;
        self.function_prototype = snapshot.function_prototype;
        self.async_function_prototype = snapshot.async_function_prototype;
        self.promise_prototype = snapshot.promise_prototype;
        self.promise_prototype_then = snapshot.promise_prototype_then;
        self.string_prototype = snapshot.string_prototype;
        self.number_prototype = snapshot.number_prototype;
        self.boolean_prototype = snapshot.boolean_prototype;
        self.bigint_prototype = snapshot.bigint_prototype;
        self.symbol_prototype = snapshot.symbol_prototype;
        self.regexp_prototype = snapshot.regexp_prototype;
        self.iterator_prototype = snapshot.iterator_prototype;
        self.array_iterator_prototype = snapshot.array_iterator_prototype;
        self.string_iterator_prototype = snapshot.string_iterator_prototype;
        self.regexp_string_iterator_prototype = snapshot.regexp_string_iterator_prototype;
        self.generator_prototype = snapshot.generator_prototype;
        self.generator_function_prototype = snapshot.generator_function_prototype;
        self.async_iterator_prototype = snapshot.async_iterator_prototype;
        self.async_generator_prototype = snapshot.async_generator_prototype;
        self.async_generator_function_prototype = snapshot.async_generator_function_prototype;
    }

    pub fn exit_realm(&mut self, prior: usize) {
        let cur = self.current_realm;

        if let Some(full) = self.realms[cur].primordial_full_snapshot.pop() {

            let own_global = self.realms[cur].global;
            let swapped = own_global.filter(|g| self.global_object != Some(*g));
            let active = self.global_object;
            if let Some(global) = swapped {
                self.global_object = Some(global);
            }
            self.replace_global_string_descriptors(full);
            if swapped.is_some() {
                self.global_object = active;
            }
        } else {
            let snapshot = self.realms[cur]
                .primordial_snapshot
                .pop()
                .unwrap_or_default();
            for (k, v) in snapshot {
                self.define_global_property(&k, v);
            }
        }
        self.current_realm = prior;
        self.clear_global_var_property_slots();
        self.clear_recent_global_var_names();
        let r = &self.realms[prior];
        self.array_prototype = r.array_prototype;
        self.object_prototype = r.object_prototype;
        self.function_prototype = r.function_prototype;
        self.async_function_prototype = r.async_function_prototype;
        self.promise_prototype = r.promise_prototype;
        self.promise_prototype_then = r.promise_prototype_then;
        self.string_prototype = r.string_prototype;
        self.number_prototype = r.number_prototype;
        self.boolean_prototype = r.boolean_prototype;
        self.bigint_prototype = r.bigint_prototype;
        self.symbol_prototype = r.symbol_prototype;
        self.regexp_prototype = r.regexp_prototype;
        self.iterator_prototype = r.iterator_prototype;
        self.array_iterator_prototype = r.array_iterator_prototype;
        self.string_iterator_prototype = r.string_iterator_prototype;
        self.regexp_string_iterator_prototype = r.regexp_string_iterator_prototype;
        self.generator_prototype = r.generator_prototype;
        self.generator_function_prototype = r.generator_function_prototype;
        self.async_iterator_prototype = r.async_iterator_prototype;
        self.async_generator_prototype = r.async_generator_prototype;
        self.async_generator_function_prototype = r.async_generator_function_prototype;
    }
}
