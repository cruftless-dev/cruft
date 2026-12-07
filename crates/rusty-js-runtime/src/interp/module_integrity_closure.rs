use crate::interp::RuntimeError;
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub(crate) struct RuntimeModuleIntegrityClosure {
    module_integrity_expectations: HashMap<String, String>,
    import_closure: Option<HashMap<String, HashSet<String>>>,
}

impl RuntimeModuleIntegrityClosure {
    pub(crate) fn register_module_integrity(&mut self, url: &str, sri: &str) {
        self.module_integrity_expectations
            .insert(url.to_string(), sri.to_string());
    }

    pub(crate) fn verify_module_integrity<F>(
        &self,
        url: &str,
        source: &str,
        compute_sri_sha512: F,
    ) -> Result<(), RuntimeError>
    where
        F: FnOnce(&[u8]) -> String,
    {
        let expected = match self.module_integrity_expectations.get(url) {
            Some(e) => e,
            None => return Ok(()),
        };
        let actual_sri = compute_sri_sha512(source.as_bytes());
        if actual_sri == *expected {
            Ok(())
        } else {
            Err(RuntimeError::TypeError(format!(
                "Integrity check failed for module {url}: recorded SRI {expected} \
                 does not match sha-512 of the loaded source ({actual_sri})"
            )))
        }
    }

    pub(crate) fn register_import_closure(&mut self, module_url: &str, allowed: Vec<String>) {
        self.import_closure
            .get_or_insert_with(HashMap::new)
            .insert(module_url.to_string(), allowed.into_iter().collect());
    }

    pub(crate) fn check_import_closure(
        &self,
        parent_url: &str,
        spec: &str,
    ) -> Result<(), RuntimeError> {
        let Some(map) = &self.import_closure else {
            return Ok(());
        };
        let Some(allowed) = map.get(parent_url) else {
            return Ok(());
        };
        if allowed.contains(spec) {
            Ok(())
        } else {
            Err(RuntimeError::TypeError(format!(
                "Import outside closure: module {parent_url} may not require '{spec}' \
                 (not in its declared import graph)"
            )))
        }
    }
}
