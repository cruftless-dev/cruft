
use crate::register::{new_object, register_method, set_constant};
use rusty_js_runtime::realm_adapter::{
    boundary_filter, realm_alloc, realm_evaluate, BoundaryPolicy, Endowments,
};
use rusty_js_runtime::value::ObjectRef;
use rusty_js_runtime::value::{Object as RtObject, PropertyDescriptor, PropertyKey};
use rusty_js_runtime::{Runtime, RuntimeError, Value};

pub fn contextify_in_place(rt: &mut Runtime, obj: ObjectRef) -> usize {
    contextify_in_place_with_vanilla_global(rt, obj, false)
}

pub fn contextify_in_place_with_vanilla_global(
    rt: &mut Runtime,
    obj: ObjectRef,
    vanilla_global: bool,
) -> usize {

    let realm_idx = realm_alloc(
        rt,
        true,
        Endowments::new(),
        rusty_js_runtime::caps::CapMode::Compat,
    );

    let backing_global = if vanilla_global {
        obj
    } else {

        rt.alloc_object(RtObject::new_dictionary())
    };

    let global_surface = rt.alloc_object(RtObject::new_ordinary());
    rt.set_object_prototype_internal(global_surface, rt.realms[realm_idx].object_prototype);
    rt.set_object_prototype_internal(backing_global, Some(global_surface));

    let sandbox_descriptors = rt
        .obj_mut(obj)
        .dict_mut()
        .iter()
        .map(|(key, descriptor)| (key.clone(), descriptor.clone()))
        .collect::<Vec<_>>();
    for (key, descriptor) in sandbox_descriptors {
        rt.obj_mut(backing_global)
            .dict_mut()
            .insert(key, descriptor);
    }

    if matches!(
        rt.obj(obj).internal_kind,
        rusty_js_runtime::value::InternalKind::Array
    ) {
        let length = rt.array_length(obj);
        for index in 0..length {
            rt.object_set(
                backing_global,
                index.to_string(),
                rt.object_get(obj, &index.to_string()),
            );
        }
        rt.set_engine_sentinel(backing_global, "length", Value::Number(length as f64));
    }
    for key in rt.ordinary_own_enumerable_string_keys(obj) {
        let value = rt.object_get(obj, &key);
        rt.realms[realm_idx].globals_overrides.insert(key, value);
    }
    let primordial_gt = rt.global_object;
    let mut to_install: Vec<(String, Value)> = Vec::new();
    for name in Runtime::intrinsic_name_allowlist() {

        if !matches!(rt.object_get(obj, name), Value::Undefined) {
            continue;
        }

        let cloned = rt.realms[realm_idx].globals_overrides.get(*name).cloned();
        let v = match cloned {
            Some(v) => v,
            None => match primordial_gt {
                Some(gt) => rt.object_get(gt, name),
                None => Value::Undefined,
            },
        };
        if !matches!(v, Value::Undefined) {
            to_install.push(((*name).to_string(), v));
        }
    }
    for (name, v) in to_install {

        if matches!(
            name.as_str(),
            "Composite" | "__cruft_tolerate" | "__post_eval_trace"
        ) {
            continue;
        }

        rt.realms[realm_idx]
            .globals_overrides
            .insert(name.clone(), v.clone());
        rt.define_data_property_attrs(backing_global, &name, v, true, false, true);
    }

    if matches!(rt.object_get(obj, "Intl"), Value::Undefined) {
        if let Some(gt) = primordial_gt {
            let intl = rt.object_get(gt, "Intl");
            if !matches!(intl, Value::Undefined) {
                rt.define_data_property_attrs(
                    backing_global,
                    "Intl",
                    intl.clone(),
                    true,
                    false,
                    true,
                );
                rt.realms[realm_idx]
                    .globals_overrides
                    .insert("Intl".to_string(), intl);
            }
        }
    }

    if matches!(rt.object_get(obj, "console"), Value::Undefined) {
        if let Some(gt) = primordial_gt {
            if let Value::Object(console) = rt.object_get(gt, "console") {
                let console = Value::Object(rt.clone_host_namespace_into_realm(console, realm_idx));
                rt.define_data_property_attrs(
                    backing_global,
                    "console",
                    console.clone(),
                    true,
                    false,
                    true,
                );
                rt.realms[realm_idx]
                    .globals_overrides
                    .insert("console".to_string(), console);
            }
        }
    }

    if matches!(rt.object_get(obj, "WebAssembly"), Value::Undefined) {
        if let Some(gt) = primordial_gt {
            let wasm = rt.object_get(gt, "WebAssembly");
            if let Value::Object(wasm) = wasm {
                let wasm = Value::Object(rt.clone_host_namespace_into_realm(wasm, realm_idx));
                rt.define_data_property_attrs(
                    backing_global,
                    "WebAssembly",
                    wasm.clone(),
                    true,
                    false,
                    true,
                );
                rt.realms[realm_idx]
                    .globals_overrides
                    .insert("WebAssembly".to_string(), wasm);
            }
        }
    }

    rt.define_data_property_attrs(
        backing_global,
        "undefined",
        Value::Undefined,
        false,
        false,
        false,
    );
    rt.realms[realm_idx]
        .globals_overrides
        .insert("undefined".to_string(), Value::Undefined);

    rt.set_engine_sentinel(backing_global, "globalThis", Value::Object(backing_global));
    rt.realms[realm_idx].global = Some(backing_global);
    rt.realms[realm_idx].vm_context = Some(obj);
    rt.realms[realm_idx]
        .globals_overrides
        .insert("globalThis".to_string(), Value::Object(backing_global));
    if vanilla_global {
        for name in [
            "process",
            "require",
            "module",
            "exports",
            "__filename",
            "__dirname",
        ] {
            rt.define_data_property_attrs(
                backing_global,
                name,
                Value::Undefined,
                true,
                false,
                true,
            );
            rt.realms[realm_idx]
                .globals_overrides
                .insert(name.to_string(), Value::Undefined);
        }
    }
    rt.realms[realm_idx].vm_global_baseline = rt
        .obj(backing_global)
        .properties
        .iter()
        .filter_map(|(key, descriptor)| match key {
            PropertyKey::String(name) => Some((name.clone(), descriptor.value.clone())),
            _ => None,
        })
        .collect();
    realm_idx
}

pub fn sync_context_global_after_eval(rt: &mut Runtime, ctx: ObjectRef, realm_idx: usize) {

    let Some(backing_global) = rt.realms.get(realm_idx).and_then(|realm| realm.global) else {
        return;
    };
    if backing_global != ctx {
        let baseline = rt.realms[realm_idx].vm_global_baseline.clone();
        if !rt.obj(ctx).extensible {
            let global_keys = rt
                .obj_mut(backing_global)
                .dict_mut()
                .keys()
                .filter_map(|key| matches!(key, PropertyKey::String(_)).then(|| key.clone()))
                .collect::<Vec<_>>();
            let leaked_keys = global_keys
                .into_iter()
                .filter_map(|key| match key {
                    PropertyKey::String(name) if !rt.obj(ctx).has_own_str(&name) => Some(name),
                    _ => None,
                })
                .collect::<Vec<_>>();
            for name in leaked_keys {
                rt.obj_mut(backing_global).remove_str(&name);
            }
        }
        let global_descriptors = rt
            .obj_mut(backing_global)
            .dict_mut()
            .iter()
            .filter_map(|(key, descriptor)| {
                matches!(key, PropertyKey::String(_)).then(|| (key.clone(), descriptor.clone()))
            })
            .collect::<Vec<_>>();
        let descriptors = global_descriptors
            .into_iter()
            .filter_map(|(key, descriptor)| match key {
                PropertyKey::String(name)
                    if baseline
                        .get(&name)
                        .is_none_or(|value| *value != descriptor.value)
                        || rt.realms[realm_idx].global_var_names.contains(&name) =>
                {
                    Some((name, descriptor))
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        for (name, mut descriptor) in descriptors {

            if matches!(descriptor.value, Value::Object(value) if value == backing_global) {
                descriptor.value = Value::Object(ctx);
            }

            if rt.vm_live_keys.contains(&(ctx, name.clone())) {
                continue;
            }

            if descriptor.getter.is_none()
                && descriptor.setter.is_none()
                && descriptor.writable
                && descriptor.enumerable
                && descriptor.configurable
                && rt
                    .vm_copied_in
                    .get(&(ctx, name.clone()))
                    .is_some_and(|projected| *projected == descriptor.value)
            {
                continue;
            }
            let _ = project_context_descriptor(rt, ctx, PropertyKey::String(name), descriptor);
        }
        for key in rt.ordinary_own_enumerable_string_keys(backing_global) {
            let mut value = rt.object_get(backing_global, &key);
            if matches!(value, Value::Object(id) if id == backing_global) {
                value = Value::Object(ctx);
            }
            if rt.vm_live_keys.contains(&(ctx, key.clone())) {
                continue;
            }
            if rt
                .vm_copied_in
                .get(&(ctx, key.clone()))
                .is_some_and(|projected| *projected == value)
            {
                continue;
            }
            if baseline.get(&key).is_none_or(|initial| *initial != value) {
                rt.object_set(ctx, key, value);
            }
        }
    }
    rt.realms[realm_idx]
        .globals_overrides
        .insert("globalThis".to_string(), Value::Object(backing_global));
}

fn project_context_descriptor(
    rt: &mut Runtime,
    ctx: ObjectRef,
    key: PropertyKey,
    descriptor: PropertyDescriptor,
) -> Result<(), RuntimeError> {
    let PropertyDescriptor {
        value,
        writable,
        enumerable,
        configurable,
        getter,
        setter,
    } = descriptor;
    let descriptor_obj = new_object(rt);
    let key_value = match key {
        PropertyKey::String(name) => Value::String(std::rc::Rc::new(
            rusty_js_runtime::value::JsString::from(name),
        )),
        PropertyKey::Symbol(symbol) => Value::Symbol(symbol),
    };
    let is_accessor = getter.is_some() || setter.is_some();
    let mut roots = vec![
        Value::Object(ctx),
        Value::Object(descriptor_obj),
        key_value.clone(),
    ];
    roots.push(value.clone());
    if let Some(getter) = &getter {
        roots.push(getter.clone());
    }
    if let Some(setter) = &setter {
        roots.push(setter.clone());
    }
    let _roots = rt.push_temporary_value_roots(&roots);
    if is_accessor {
        if let Some(getter) = getter {
            rt.obj_mut(descriptor_obj).set_own("get".into(), getter);
        }
        if let Some(setter) = setter {
            rt.obj_mut(descriptor_obj).set_own("set".into(), setter);
        }
    } else {
        rt.obj_mut(descriptor_obj).set_own("value".into(), value);
        rt.obj_mut(descriptor_obj)
            .set_own("writable".into(), Value::Boolean(writable));
    }
    rt.obj_mut(descriptor_obj)
        .set_own("enumerable".into(), Value::Boolean(enumerable));
    rt.obj_mut(descriptor_obj)
        .set_own("configurable".into(), Value::Boolean(configurable));
    rt.object_define_property_via(
        &Value::Object(ctx),
        &key_value,
        &Value::Object(descriptor_obj),
    )?;
    Ok(())
}

pub fn sync_context_global_before_eval(
    rt: &mut Runtime,
    ctx: ObjectRef,
    realm_idx: usize,
) -> Result<(), RuntimeError> {

    rt.vm_live_keys.retain(|(context, _)| *context != ctx);
    rt.vm_copied_in.retain(|(context, _), _| *context != ctx);
    let Some(global) = rt.realms.get(realm_idx).and_then(|realm| realm.global) else {
        return Ok(());
    };
    let context = Value::Object(ctx);
    let keys = rt.reflect_own_keys_via(&context)?;
    let len = rt.length_of_array_like(&keys)?;
    let proxy_context = matches!(
        rt.obj(ctx).internal_kind,
        rusty_js_runtime::value::InternalKind::Proxy(_)
    );
    for index in 0..len {
        let key = rt.spec_get(&keys, &index.to_string())?;

        if matches!(&key, Value::String(name) if name.as_str() == "globalThis") {
            continue;
        }
        if proxy_context {

            let name = rusty_js_runtime::abstract_ops::to_string(&key)
                .as_str()
                .to_string();
            let value = rt.spec_get(&context, &name)?;

            let unchanged = rt.obj(global).get_own(&name).is_some_and(|desc| {
                desc.getter.is_none() && desc.setter.is_none() && desc.value == value
            });
            if !unchanged {
                rt.define_data_property_attrs(global, &name, value.clone(), true, true, true);
            }
            rt.vm_copied_in.insert((ctx, name), value);
            continue;
        }
        let descriptor = rt.object_get_own_property_descriptor_via(&context, &key)?;
        let Value::Object(descriptor_id) = descriptor else {
            continue;
        };

        rt.vm_sync_in_progress = true;
        let projected = rt.object_define_property_via(
            &Value::Object(global),
            &key,
            &Value::Object(descriptor_id),
        );
        rt.vm_sync_in_progress = false;
        projected?;
        if let Value::String(ref name) = key {
            if rusty_js_runtime::abstract_ops::to_boolean(
                &rt.spec_get(&Value::Object(descriptor_id), "enumerable")?,
            ) {
                let value = rt.spec_get(&context, name.as_str())?;
                rt.realms[realm_idx]
                    .globals_overrides
                    .insert(name.as_str().to_string(), value);
            }
        }

        if let Value::String(ref name) = key {
            if matches!(rt.object_get(global, name.as_str()), Value::Object(value) if value == ctx)
            {
                rt.object_set(global, name.as_str().to_string(), Value::Object(global));
                rt.realms[realm_idx]
                    .globals_overrides
                    .insert(name.as_str().to_string(), Value::Object(global));
            }
        }
    }
    Ok(())
}

pub fn context_realm(rt: &Runtime, ctx: ObjectRef) -> Option<usize> {
    rt.realms
        .iter()
        .position(|realm| realm.vm_context == Some(ctx))
}

pub fn is_context(rt: &Runtime, ctx: ObjectRef) -> bool {
    context_realm(rt, ctx).is_some()
}

fn copy_own_enumerable(rt: &mut Runtime, src: ObjectRef, dst: ObjectRef) {
    let keys = match rt.own_enumerable_string_keys_via(&Value::Object(src)) {
        Ok(Value::Object(arr)) => arr,
        _ => return,
    };
    let len = match rt.object_get(keys, "length") {
        Value::Number(n) => n as usize,
        _ => 0,
    };
    for i in 0..len {
        if let Value::String(k) = rt.object_get(keys, &i.to_string()) {
            let v = rt.object_get(src, k.as_str());
            rt.object_set(dst, k.to_string(), v);
        }
    }
}

fn ctx_realm(rt: &Runtime, ctx: ObjectRef) -> Result<usize, RuntimeError> {
    context_realm(rt, ctx).ok_or_else(|| {
        RuntimeError::TypeError("cruft:vm: argument is not a context (use createContext)".into())
    })
}

fn source_arg(args: &[Value], who: &str) -> Result<String, RuntimeError> {
    match args.first() {
        Some(Value::String(s)) => Ok(s.as_str().to_string()),
        _ => Err(RuntimeError::TypeError(format!(
            "cruft:vm.{who}: source must be a string"
        ))),
    }
}

pub fn install_canonical(rt: &mut Runtime) {
    let ns = new_object(rt);

    register_method(rt, ns, "createContext", |rt, args| {
        let ctx = rt.alloc_object(RtObject::new_ordinary());
        if let Some(Value::Object(endow)) = args.first() {
            copy_own_enumerable(rt, *endow, ctx);
        }
        contextify_in_place(rt, ctx);
        Ok(Value::Object(ctx))
    });

    register_method(rt, ns, "run", |rt, args| {
        let source = source_arg(args, "run")?;
        let (realm_idx, global) = match args.get(1) {
            Some(Value::Object(ctx)) => (ctx_realm(rt, *ctx)?, *ctx),
            _ => {
                let ctx = rt.alloc_object(RtObject::new_ordinary());
                (contextify_in_place(rt, ctx), ctx)
            }
        };
        let url = format!("file://<cruft:vm:{}:run>", realm_idx);
        let value = realm_evaluate(rt, realm_idx, Some(global), &source, &url)?;
        boundary_filter(rt, value, BoundaryPolicy::NodeCompat)
    });

    register_method(rt, ns, "compile", |rt, args| {
        let source = source_arg(args, "compile")?;
        let handle = new_object(rt);
        set_constant(
            rt,
            handle,
            "source",
            Value::String(std::rc::Rc::new(rusty_js_runtime::value::JsString::from(
                source,
            ))),
        );
        register_method(rt, handle, "run", |rt, args| {
            let this = match rt.current_this() {
                Value::Object(id) => id,
                _ => return Err(RuntimeError::TypeError("cruft:vm: detached handle".into())),
            };
            let source = match rt.object_get(this, "source") {
                Value::String(s) => s.as_str().to_string(),
                _ => {
                    return Err(RuntimeError::TypeError(
                        "cruft:vm: handle has no source".into(),
                    ))
                }
            };
            let (realm_idx, global) = match args.first() {
                Some(Value::Object(ctx)) => (ctx_realm(rt, *ctx)?, *ctx),
                _ => {
                    let ctx = rt.alloc_object(RtObject::new_ordinary());
                    (contextify_in_place(rt, ctx), ctx)
                }
            };
            let url = format!("file://<cruft:vm:{}:compile.run>", realm_idx);
            let value = realm_evaluate(rt, realm_idx, Some(global), &source, &url)?;
            boundary_filter(rt, value, BoundaryPolicy::NodeCompat)
        });
        Ok(Value::Object(handle))
    });

    rt.define_global_property("__cruft_vm", Value::Object(ns));
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusty_js_runtime::RealmCollectionError;

    #[test]
    fn contextify_records_foreign_global_for_gc_fail_closed_guard() {
        let mut rt = Runtime::new();
        let ctx = rt.alloc_object(RtObject::new_ordinary());
        let realm_idx = contextify_in_place(&mut rt, ctx);

        assert_eq!(rt.realms[realm_idx].vm_context, Some(ctx));
        assert_eq!(rt.heap.owner(ctx), Some(0));
        let err = rt
            .collect_realm(realm_idx, std::iter::empty())
            .expect_err("node:vm foreign context global must keep per-realm GC fail-closed");
        let RealmCollectionError::CrossOwnerEdge(edge) = err else {
            panic!("expected cross-owner edge error, got {err:?}");
        };
        assert_eq!(edge.from, ctx);
        assert_eq!(edge.from_owner, realm_idx);
        assert_eq!(edge.to, ctx);
        assert_eq!(edge.to_owner, 0);
    }
}
