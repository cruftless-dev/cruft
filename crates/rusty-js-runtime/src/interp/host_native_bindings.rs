use std::collections::HashMap;

use super::Runtime;
use crate::value::{InternalKind, NativeCallEffectDescriptor, ObjectRef, Value};

#[derive(Clone)]
struct HostNativeBinding {
    owner: ObjectRef,
    property: String,
    enumerable: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct HostNativeCallBindingContract {
    pub(crate) effect: NativeCallEffectDescriptor,
    pub(crate) enumerable: bool,
}

#[derive(Clone)]
struct HostNativeEsmSnapshot {
    namespace: ObjectRef,
    backing_owner: ObjectRef,
    property: String,
}

#[derive(Default)]
pub(super) struct RuntimeHostNativeBindings {
    by_function: HashMap<ObjectRef, Vec<HostNativeBinding>>,
    esm_snapshots_by_function: HashMap<ObjectRef, Vec<HostNativeEsmSnapshot>>,
}

impl RuntimeHostNativeBindings {
    fn register(
        &mut self,
        function: ObjectRef,
        owner: ObjectRef,
        property: String,
        enumerable: bool,
    ) {
        let bindings = self.by_function.entry(function).or_default();
        let binding = HostNativeBinding {
            owner,
            property,
            enumerable,
        };
        if !bindings.iter().any(|existing| {
            existing.owner == binding.owner
                && existing.property == binding.property
                && existing.enumerable == binding.enumerable
        }) {
            bindings.push(binding);
        }
    }

    fn binding(
        &self,
        function: ObjectRef,
        owner: ObjectRef,
        property: &str,
    ) -> Option<HostNativeBinding> {
        self.by_function
            .get(&function)?
            .iter()
            .find(|binding| binding.owner == owner && binding.property == property)
            .cloned()
    }

    fn register_esm_snapshot(
        &mut self,
        function: ObjectRef,
        namespace: ObjectRef,
        backing_owner: ObjectRef,
        property: String,
    ) {
        if !self.by_function.contains_key(&function) {
            return;
        }
        self.esm_snapshots_by_function
            .entry(function)
            .or_default()
            .push(HostNativeEsmSnapshot {
                namespace,
                backing_owner,
                property,
            });
    }

    fn esm_snapshots(&self, function: ObjectRef) -> Vec<HostNativeEsmSnapshot> {
        self.esm_snapshots_by_function
            .get(&function)
            .cloned()
            .unwrap_or_default()
    }
}

impl Runtime {

    pub fn register_host_native_binding(
        &mut self,
        function: ObjectRef,
        owner: ObjectRef,
        property: impl Into<String>,
        enumerable: bool,
    ) {
        self.host_native_bindings
            .register(function, owner, property.into(), enumerable);
    }

    pub fn register_host_native_esm_snapshot(
        &mut self,
        function: ObjectRef,
        namespace: ObjectRef,
        backing_owner: ObjectRef,
        property: impl Into<String>,
    ) {
        self.host_native_bindings.register_esm_snapshot(
            function,
            namespace,
            backing_owner,
            property.into(),
        );
    }

    pub(crate) fn host_native_binding_is_current(
        &self,
        function: ObjectRef,
        owner: ObjectRef,
        property: &str,
    ) -> bool {
        let Some(binding) = self.host_native_bindings.binding(function, owner, property) else {
            return false;
        };
        matches!(
            self.object_own_data_value(owner, property),
            Some(Value::Object(current)) if current == function
        )
    }

    pub(crate) fn host_native_call_binding_contract(
        &self,
        function: ObjectRef,
        owner: ObjectRef,
        property: &str,
    ) -> Option<HostNativeCallBindingContract> {
        let binding = self
            .host_native_bindings
            .binding(function, owner, property)?;
        if !self.host_native_binding_is_current(function, owner, property) {
            return None;
        }
        let InternalKind::Function(internals) = &self.obj(function).internal_kind else {
            return None;
        };
        (internals.call_effect != NativeCallEffectDescriptor::Opaque).then_some(
            HostNativeCallBindingContract {
                effect: internals.call_effect,
                enumerable: binding.enumerable,
            },
        )
    }

    pub(crate) fn host_native_binding_current_summary(&self, function: ObjectRef) -> String {
        let Some(binding) = self
            .host_native_bindings
            .by_function
            .get(&function)
            .and_then(|rows| rows.first())
            .cloned()
        else {
            return "host_binding=unregistered".to_string();
        };
        let observed = self.object_own_data_value(binding.owner, &binding.property);
        let (current, current_function) = match observed {
            Some(Value::Object(current)) => (current == function, current.0.to_string()),
            Some(_) => (false, "non-function-value".to_string()),
            None => (false, "missing-or-accessor".to_string()),
        };
        debug_assert_eq!(
            current,
            self.host_native_binding_is_current(function, binding.owner, &binding.property),
            "host-native diagnostic and admission currentness must agree"
        );
        let mut summary = if current {
            format!(
                "host_binding=current owner_id={} property={} enumerable={} expected_function={} current_function={} guard=own-data-identity",
                binding.owner.0, binding.property, binding.enumerable, function.0, current_function
            )
        } else {
            format!(
                "host_binding=stale owner_id={} property={} expected_function={} current_function={} guard=own-data-identity",
                binding.owner.0, binding.property, function.0, current_function
            )
        };
        let snapshots = self.host_native_bindings.esm_snapshots(function);
        if snapshots.is_empty() {
            summary.push_str(" esm_named_snapshot=none");
        } else {
            let rows = snapshots
                .into_iter()
                .map(|snapshot| {
                    let snapshot_current = matches!(
                        self.object_own_data_value(snapshot.namespace, &snapshot.property),
                        Some(Value::Object(current)) if current == function
                    );
                    let backing_current = matches!(
                        self.object_own_data_value(snapshot.backing_owner, &snapshot.property),
                        Some(Value::Object(current)) if current == function
                    );
                    format!(
                        "namespace_id={} property={} snapshot_current={} backing_owner_id={} backing_current={}",
                        snapshot.namespace.0,
                        snapshot.property,
                        snapshot_current,
                        snapshot.backing_owner.0,
                        backing_current
                    )
                })
                .collect::<Vec<_>>();
            summary.push_str(&format!(
                " esm_named_snapshot=count:{} [{}]",
                rows.len(),
                rows.join("; ")
            ));
        }

        if std::env::var_os("CRUFT_LEJIT_HOST_NATIVE_OWNER_CENSUS").is_some() {
            let mut live_owners = Vec::new();
            for i in 0..self.heap.len() {
                let Some(owner) = self.heap.live_id_at_index(i) else {
                    continue;
                };
                if matches!(
                    self.object_own_data_value(owner, &binding.property),
                    Some(Value::Object(current)) if current == function
                ) {
                    live_owners.push(owner.0.to_string());
                }
            }
            summary.push_str(&format!(
                " live_owners_for_property=[{}]",
                live_owners.join(",")
            ));
        }
        summary
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::intrinsics::make_native_with_length_and_call_effect;
    use crate::value::Object;

    #[test]
    fn currentness_tracks_each_owner_of_a_shared_host_native_function() {
        let mut rt = Runtime::new();
        let function = rt.alloc_object(Object::default());
        let primary = rt.alloc_object(Object::default());
        let alias = rt.alloc_object(Object::default());

        rt.object_set(primary, "isAbsolute".into(), Value::Object(function));
        rt.object_set(alias, "isAbsolute".into(), Value::Object(function));
        rt.register_host_native_binding(function, primary, "isAbsolute", true);
        rt.register_host_native_binding(function, alias, "isAbsolute", true);

        assert!(rt.host_native_binding_is_current(function, primary, "isAbsolute"));
        assert!(rt.host_native_binding_is_current(function, alias, "isAbsolute"));

        rt.object_set(alias, "isAbsolute".into(), Value::Undefined);

        assert!(rt.host_native_binding_is_current(function, primary, "isAbsolute"));
        assert!(!rt.host_native_binding_is_current(function, alias, "isAbsolute"));
    }

    #[test]
    fn callable_contract_requires_current_typed_public_binding() {
        let mut rt = Runtime::new();
        let function = rt.alloc_object(make_native_with_length_and_call_effect(
            "isAbsolute",
            1,
            NativeCallEffectDescriptor::PathIsAbsolute,
            |_rt, _args| Ok(Value::Boolean(true)),
        ));
        let owner = rt.alloc_object(Object::default());

        rt.object_set(owner, "isAbsolute".into(), Value::Object(function));
        rt.register_host_native_binding(function, owner, "isAbsolute", true);

        assert_eq!(
            rt.host_native_call_binding_contract(function, owner, "isAbsolute"),
            Some(HostNativeCallBindingContract {
                effect: NativeCallEffectDescriptor::PathIsAbsolute,
                enumerable: true,
            })
        );

        rt.object_set(owner, "isAbsolute".into(), Value::Undefined);
        assert_eq!(
            rt.host_native_call_binding_contract(function, owner, "isAbsolute"),
            None
        );
    }
}
