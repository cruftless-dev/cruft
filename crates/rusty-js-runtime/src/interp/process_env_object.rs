use std::rc::Rc;

use super::{Runtime, RuntimeError};
use crate::value::{JsString, Object, ObjectRef, Value};

impl Runtime {
    pub(super) fn is_process_env_object(&self, id: ObjectRef) -> bool {
        matches!(
            self.obj(id).get_own("__process_env__").map(|d| &d.value),
            Some(Value::Boolean(true))
        )
    }

    pub(super) fn process_env_coerce_value(
        &mut self,
        value: &Value,
    ) -> Result<Value, RuntimeError> {
        if !matches!(
            value,
            Value::String(_) | Value::Number(_) | Value::Boolean(_)
        ) && std::env::var_os("NODE_PENDING_DEPRECATION").is_some()
        {

            if let Value::Object(global) = self.global_get("globalThis") {
                let marker = "__cruft_dep0104_process_env_assignment_emitted";
                if !matches!(self.object_get(global, marker), Value::Boolean(true)) {
                    self.object_set(global, marker.into(), Value::Boolean(true));
                    if let Value::Object(process) = self.global_get("process") {
                        let emit_warning = self.object_get(process, "emitWarning");
                        if self.is_callable(&emit_warning) {
                            let options = self.alloc_object(Object::new_ordinary());
                            self.object_set(
                                options,
                                "type".into(),
                                Value::String(Rc::new(JsString::from("DeprecationWarning"))),
                            );
                            self.object_set(
                                options,
                                "code".into(),
                                Value::String(Rc::new(JsString::from("DEP0104"))),
                            );
                            let _ = self.call_function(
                                emit_warning,
                                Value::Object(process),
                                vec![
                                    Value::String(Rc::new(JsString::from("Assigning any value other than a string, number, or boolean to a process.env property is deprecated. Please make sure to convert the value to a string before setting process.env with it."))),
                                    Value::Object(options),
                                ],
                            );
                        }
                    }
                }
            }
        }
        let primitive = match value {
            Value::Object(_) => self.to_primitive(value, "string")?,
            other => other.clone(),
        };
        Ok(Value::String(Rc::new(JsString::from(
            crate::abstract_ops::to_string(&primitive)
                .as_str()
                .to_string(),
        ))))
    }

    pub(super) fn process_env_sync_host_write(&self, key: &str, value: &Value) {
        if key == "TZ" {
            if let Value::String(value) = value {
                std::env::set_var("TZ", value.as_str());
            }
        }
    }
}
