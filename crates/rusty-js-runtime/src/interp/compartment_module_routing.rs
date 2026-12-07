use crate::value::ObjectRef;
use std::collections::HashMap;
use std::collections::HashSet;
use std::time::Instant;

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct CompartmentModuleExecutionPolicy {
    pub(crate) compartment_id: u64,
    pub(crate) timeout_ms: Option<f64>,
    pub(crate) step_budget: Option<u64>,

    pub(crate) deadline: Option<Instant>,
}

#[derive(Default)]
pub(crate) struct RuntimeCompartmentModuleRouting {
    package_realms: HashMap<String, usize>,
    modules_by_realm: HashMap<usize, ObjectRef>,
    effective_level_by_realm: HashMap<usize, u8>,
    execution_policy_by_realm: HashMap<usize, CompartmentModuleExecutionPolicy>,
    closed_compartments: HashSet<u64>,
}

impl RuntimeCompartmentModuleRouting {
    pub(crate) fn package_realm(&self, key: &str) -> Option<usize> {
        self.package_realms.get(key).copied()
    }

    pub(crate) fn insert_package_realm(&mut self, key: String, realm: usize) {
        self.package_realms.insert(key, realm);
    }

    pub(crate) fn contains_package_realm(&self, key: &str) -> bool {
        self.package_realms.contains_key(key)
    }

    pub(crate) fn package_realm_count(&self) -> usize {
        self.package_realms.len()
    }

    pub(crate) fn package_realms_is_empty(&self) -> bool {
        self.package_realms.is_empty()
    }

    pub(crate) fn package_realm_is(&self, key: &str, realm: usize) -> bool {
        self.package_realm(key) == Some(realm)
    }

    pub(crate) fn any_package_realm_is(&self, realm: usize) -> bool {
        self.package_realms.values().any(|&idx| idx == realm)
    }

    pub(crate) fn modules_for_realm(&self, realm: usize) -> Option<ObjectRef> {
        self.modules_by_realm.get(&realm).copied()
    }

    pub(crate) fn insert_modules_for_realm(&mut self, realm: usize, modules: ObjectRef) {
        self.modules_by_realm.insert(realm, modules);
    }

    pub(crate) fn execution_policy(
        &self,
        realm: usize,
    ) -> Option<CompartmentModuleExecutionPolicy> {
        self.execution_policy_by_realm.get(&realm).copied()
    }

    pub(crate) fn insert_execution_policy(
        &mut self,
        realm: usize,
        policy: CompartmentModuleExecutionPolicy,
    ) {
        self.execution_policy_by_realm.insert(realm, policy);
    }

    pub(crate) fn mark_compartment_closed(&mut self, compartment_id: u64) {
        self.closed_compartments.insert(compartment_id);
    }

    pub(crate) fn is_compartment_closed(&self, compartment_id: u64) -> bool {
        self.closed_compartments.contains(&compartment_id)
    }

    pub(crate) fn set_execution_deadline(&mut self, realm: usize, deadline: Instant) {
        if let Some(policy) = self.execution_policy_by_realm.get_mut(&realm) {
            policy.deadline = Some(deadline);
        }
    }

    pub(crate) fn contains_modules_for_realm(&self, realm: usize) -> bool {
        self.modules_by_realm.contains_key(&realm)
    }

    pub(crate) fn module_roots(&self) -> impl Iterator<Item = ObjectRef> + '_ {
        self.modules_by_realm.values().copied()
    }

    pub(crate) fn effective_level(&self, realm: usize) -> Option<u8> {
        self.effective_level_by_realm.get(&realm).copied()
    }

    pub(crate) fn effective_level_or(&self, realm: usize, default: u8) -> u8 {
        self.effective_level(realm).unwrap_or(default)
    }

    pub(crate) fn insert_effective_level(&mut self, realm: usize, level: u8) {
        self.effective_level_by_realm.insert(realm, level);
    }

    pub(crate) fn contains_effective_level_for_realm(&self, realm: usize) -> bool {
        self.effective_level_by_realm.contains_key(&realm)
    }

    pub(crate) fn remove_realm(&mut self, realm: usize) {
        self.modules_by_realm.remove(&realm);
        self.effective_level_by_realm.remove(&realm);
        self.execution_policy_by_realm.remove(&realm);
        self.package_realms.retain(|_, idx| *idx != realm);
    }

    pub(crate) fn realm_has_compartment_metadata(&self, realm: usize) -> bool {
        self.contains_effective_level_for_realm(realm)
            || self.contains_modules_for_realm(realm)
            || self.execution_policy_by_realm.contains_key(&realm)
            || self.any_package_realm_is(realm)
    }
}
