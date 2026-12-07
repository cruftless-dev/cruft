use super::object_property_ops::is_wellknown_symbol_lookup;
use super::{Frame, Runtime, RuntimeError};
use crate::value::{JsString, PropertyKey, Value};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};

fn trace_tagged_boxed_instanceof_operator(
    runtime: &Runtime,
    frame: &Frame<'_>,
    value: &Value,
    target: &Value,
    outcome: &Result<bool, RuntimeError>,
) {
    if !super::runtime_env::runtime_env_truthy("CRUFT_THP_BOXED_INSTANCEOF_WITNESS") {
        return;
    }
    let Some(site) = runtime.call_chain.last() else {
        return;
    };
    if frame.executing_function != Some(site.function) {
        return;
    }
    let Some(plan) = rusty_js_jit::tagged_callable_boxed_instanceof_body_plan(&site.proto) else {
        return;
    };
    let pc = frame.pc.saturating_sub(1);
    let Some(global_name) = (match pc {
        6 => Some("String"),
        19 => Some("Number"),
        32 => Some("Boolean"),
        59 => Some("Symbol"),
        86 => Some("BigInt"),
        _ => None,
    }) else {
        return;
    };
    if !plan.instanceof_pcs.contains(&pc) {
        return;
    }
    static ROWS: AtomicUsize = AtomicUsize::new(0);
    let row = ROWS.fetch_add(1, Ordering::Relaxed) + 1;
    if row <= 8 || row.is_power_of_two() {
        let value_is_object = matches!(value, Value::Object(_));
        let target_is_object = matches!(target, Value::Object(_));
        let target_matches_global = runtime.global_get(global_name) == *target;
        let (normal, result) = match outcome {
            Ok(result) => (true, *result),
            Err(_) => (false, false),
        };
        eprintln!(
            "[thp-boxed-instanceof] row={row} pc={pc} global={global_name} value_object={value_is_object} target_object={target_is_object} target_matches_global={target_matches_global} normal={normal} result={result} execute=false"
        );
    }
}

impl Runtime {
    pub(super) fn execute_dispatch_instanceof_op(
        &mut self,
        frame: &mut Frame,
    ) -> Result<(), RuntimeError> {
        let ctor_v = frame.pop()?;
        let obj_v = frame.pop()?;
        let outcome = self.instanceof_operator(&obj_v, &ctor_v);
        trace_tagged_boxed_instanceof_operator(self, frame, &obj_v, &ctor_v, &outcome);
        match outcome {
            Ok(result) => {
                frame.push(Value::Boolean(result));
                Ok(())
            }
            Err(error) => Err(error),
        }
    }

    pub fn instanceof_operator(&mut self, v: &Value, target: &Value) -> Result<bool, RuntimeError> {
        if !matches!(target, Value::Object(_)) {
            return Err(RuntimeError::TypeError(
                "Right-hand side of 'instanceof' is not an object".into(),
            ));
        }
        let has_instance_sym = match self.global_get("Symbol") {
            Value::Object(sid) => self.object_get(sid, "hasInstance"),
            _ => Value::Undefined,
        };
        let handler = if matches!(has_instance_sym, Value::Symbol(_)) {
            self.get_via(target, &has_instance_sym)?
        } else {
            Value::Undefined
        };
        if !matches!(handler, Value::Undefined | Value::Null) {
            if !self.is_callable(&handler) {
                return Err(RuntimeError::TypeError(
                    "Symbol.hasInstance method is not callable".into(),
                ));
            }
            let r = self.call_function(handler, target.clone(), vec![v.clone()])?;
            return Ok(crate::abstract_ops::to_boolean(&r));
        }
        if !self.is_callable(target) {
            return Err(RuntimeError::TypeError(
                "Right-hand side of 'instanceof' is not callable".into(),
            ));
        }
        self.ordinary_has_instance(v, target)
    }

    pub fn ordinary_has_instance(
        &mut self,
        v: &Value,
        target: &Value,
    ) -> Result<bool, RuntimeError> {
        let obj_id = match v {
            Value::Object(id) => *id,
            _ => return Ok(false),
        };
        let proto_v = self.get_via(target, &Value::String(Rc::new(JsString::from("prototype"))))?;
        let target_proto = match proto_v {
            Value::Object(p) => p,
            _ => {
                return Err(RuntimeError::TypeError(
                    "Function has non-object prototype in instanceof check".into(),
                ))
            }
        };
        let mut cur = self.obj(obj_id).proto;
        while let Some(c) = cur {
            if c == target_proto {
                return Ok(true);
            }
            cur = self.obj(c).proto;
        }
        Ok(false)
    }

    pub fn get_method(&mut self, v: &Value, key: &str) -> Result<Value, RuntimeError> {
        let func = if let Value::Object(id) = v {
            if is_wellknown_symbol_lookup(key) {
                let short = key.strip_prefix("@@").unwrap_or(key);
                let sym_rc = match self.global_get("Symbol") {
                    Value::Object(sid) => match self.object_get(sid, short) {
                        Value::Symbol(rc) => Some(rc),
                        _ => None,
                    },
                    _ => None,
                };
                if let Some(rc) = sym_rc {
                    let pk = PropertyKey::Symbol(rc);
                    self.spec_get_pk(*id, &pk)?
                } else {
                    self.spec_get(v, key)?
                }
            } else {
                self.spec_get(v, key)?
            }
        } else {
            self.spec_get(v, key)?
        };
        if matches!(func, Value::Undefined | Value::Null) {
            return Ok(Value::Undefined);
        }
        if !self.is_callable(&func) {
            return Err(RuntimeError::TypeError(format!("{key} is not a function")));
        }
        Ok(func)
    }
}
