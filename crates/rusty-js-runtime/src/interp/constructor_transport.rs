use super::{CtorRegistration, CtorRegistrationMode, Runtime, RuntimeError};
use crate::value::{ObjectRef, Value};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

impl Runtime {
    pub fn ctor_id_for(
        &self,
        ctor: ObjectRef,
        mode: CtorRegistrationMode,
        explicit_token: Option<String>,
    ) -> Result<(String, String), RuntimeError> {
        let name = self.ctor_canonical_name(ctor);
        let shape_hash = self.ctor_registration_shape_hash(ctor, mode);
        let ctor_id = match explicit_token {
            Some(token) if !token.is_empty() => format!("ctor:{}:token:{token}", mode.as_str()),
            _ => format!("ctor:{}:name:{name}:{shape_hash}", mode.as_str()),
        };
        Ok((ctor_id, shape_hash))
    }

    pub fn register_ctor_id(
        &mut self,
        ctor: ObjectRef,
        mode: CtorRegistrationMode,
        explicit_token: Option<String>,
    ) -> Result<String, RuntimeError> {
        let symbol_key = mode.symbol_key();
        let cell = match self.lookup_well_known_method(ctor, symbol_key)? {
            Value::Object(id) => id,
            _ => return Err(mode.error("constructor registration cell missing")),
        };
        let reconstruct = match self.read_property(cell, "reconstruct")? {
            Value::Object(id) if self.is_callable_object(id) => id,
            _ => return Err(mode.error("constructor reconstruct is not callable")),
        };
        let (ctor_id, shape_hash) = self.ctor_id_for(ctor, mode, explicit_token)?;
        match self.ctor_id_registry.get(&ctor_id) {
            Some(existing) if existing.shape_hash != shape_hash || existing.mode != mode => {
                return Err(mode.error("Ctor_id token collision with incompatible shape"));
            }
            _ => {}
        }
        self.ctor_id_registry.insert(
            ctor_id.clone(),
            CtorRegistration {
                ctor,
                mode,
                reconstruct,
                shape_hash,
            },
        );
        self.set_engine_sentinel(
            ctor,
            "__ctor_id",
            Value::String(Rc::new(crate::value::JsString::from(ctor_id.clone()))),
        );
        Ok(ctor_id)
    }

    pub fn resolve_ctor_id(
        &self,
        ctor_id: &str,
        mode: CtorRegistrationMode,
    ) -> Result<ObjectRef, RuntimeError> {
        match self.ctor_id_registry.get(ctor_id) {
            Some(entry) if entry.mode == mode => Ok(entry.reconstruct),
            _ => Err(mode.error("class not registered in target Compartment")),
        }
    }

    fn ctor_canonical_name(&self, ctor: ObjectRef) -> String {
        match self.object_get(ctor, "name") {
            Value::String(s) if !s.is_empty() => s.as_ref().to_string(),
            _ => "<anonymous>".into(),
        }
    }

    fn ctor_registration_shape_hash(&self, ctor: ObjectRef, mode: CtorRegistrationMode) -> String {
        let mut parts = Vec::new();
        parts.push(format!("mode={}", mode.as_str()));
        parts.push(format!("name={}", self.ctor_canonical_name(ctor)));
        parts.extend(self.transport_own_shape_parts(ctor, "static"));
        if let Value::Object(proto) = self.object_get(ctor, "prototype") {
            parts.extend(self.transport_own_shape_parts(proto, "proto"));
        }
        if let Some(super_ctor) = self.obj(ctor).proto {
            if let Value::String(id) = self.object_get(super_ctor, "__ctor_id") {
                parts.push(format!("super={}", id.as_ref()));
            }
        }
        parts.sort();
        let mut hasher = DefaultHasher::new();
        for part in &parts {
            part.hash(&mut hasher);
        }
        format!("{:016x}", hasher.finish())
    }

    fn transport_own_shape_parts(&self, obj: ObjectRef, prefix: &str) -> Vec<String> {
        let mut out = Vec::new();
        let o = self.obj(obj);
        for (key, desc) in o.properties.iter() {
            let key_name = match key {
                crate::value::PropertyKey::String(s) => s.clone(),
                crate::value::PropertyKey::Symbol(s) => s.as_ref().clone(),
            };
            if key_name.starts_with("__") && key_name != "__ctor_id" {
                continue;
            }
            let kind = if desc.getter.is_some() || desc.setter.is_some() {
                "accessor"
            } else if matches!(desc.value, Value::Object(id) if self.is_callable_object(id)) {
                "callable"
            } else {
                "data"
            };
            out.push(format!(
                "{prefix}:{key_name}:{kind}:w{}e{}c{}",
                desc.writable as u8, desc.enumerable as u8, desc.configurable as u8
            ));
        }
        out
    }
}
