use super::Runtime;
use crate::value::Value;

pub(crate) struct GlobalLexicalRealmEnvSnapshot {
    lexical: std::collections::HashMap<String, Value>,
    immutable: std::collections::HashSet<String>,
    var_names: std::collections::HashSet<String>,
}

impl Runtime {
    pub(crate) fn global_lexical_contains(&self, name: &str) -> bool {
        self.global_lexical_bindings.contains_key(name)
    }

    pub(crate) fn global_lexical_is_immutable(&self, name: &str) -> bool {
        self.global_immutable_lexical_bindings.contains(name)
    }

    pub(crate) fn set_global_lexical_binding(&mut self, name: String, value: Value) {
        self.global_lexical_bindings.insert(name, value);
    }

    pub(crate) fn ensure_global_lexical_binding(&mut self, name: String, value: Value) {
        self.global_lexical_bindings.entry(name).or_insert(value);
    }

    pub(crate) fn mark_global_lexical_immutable(&mut self, name: String) {
        self.global_immutable_lexical_bindings.insert(name);
    }

    pub(crate) fn swap_global_lexical_env_with_realm(
        &mut self,
        realm_idx: usize,
    ) -> GlobalLexicalRealmEnvSnapshot {
        let snapshot = GlobalLexicalRealmEnvSnapshot {
            lexical: std::mem::take(&mut self.global_lexical_bindings),
            immutable: std::mem::take(&mut self.global_immutable_lexical_bindings),
            var_names: self.take_global_var_names(),
        };
        self.global_lexical_bindings =
            std::mem::take(&mut self.realms[realm_idx].global_lexical_bindings);
        self.global_immutable_lexical_bindings =
            std::mem::take(&mut self.realms[realm_idx].global_immutable_lexical_bindings);
        let realm_var_names = std::mem::take(&mut self.realms[realm_idx].global_var_names);
        self.replace_global_var_names(realm_var_names);
        snapshot
    }

    pub(crate) fn restore_global_lexical_env_to_realm(
        &mut self,
        realm_idx: usize,
        snapshot: GlobalLexicalRealmEnvSnapshot,
    ) {
        self.realms[realm_idx].global_lexical_bindings =
            std::mem::replace(&mut self.global_lexical_bindings, snapshot.lexical);
        self.realms[realm_idx].global_immutable_lexical_bindings = std::mem::replace(
            &mut self.global_immutable_lexical_bindings,
            snapshot.immutable,
        );
        self.realms[realm_idx].global_var_names = self.take_global_var_names();
        self.replace_global_var_names(snapshot.var_names);
    }

    pub(crate) fn restore_global_lexical_env_discarding_realm_lexicals(
        &mut self,
        realm_idx: usize,
        snapshot: GlobalLexicalRealmEnvSnapshot,
    ) {
        let _ = std::mem::take(&mut self.global_lexical_bindings);
        let _ = std::mem::take(&mut self.global_immutable_lexical_bindings);
        self.realms[realm_idx].global_lexical_bindings = Default::default();
        self.realms[realm_idx].global_immutable_lexical_bindings = Default::default();
        self.realms[realm_idx].global_var_names = self.take_global_var_names();
        self.global_lexical_bindings = snapshot.lexical;
        self.global_immutable_lexical_bindings = snapshot.immutable;
        self.replace_global_var_names(snapshot.var_names);
    }
}
