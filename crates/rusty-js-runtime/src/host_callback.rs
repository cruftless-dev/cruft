
use crate::{Runtime, RuntimeError, Value};

pub fn is_expected_compartment_continuation_denial(
    rt: &Runtime,
    callback: &Value,
    error: &RuntimeError,
) -> bool {
    matches!(
        callback,
        Value::Object(callback) if rt.compartment_continuation_policy(*callback).is_some()
    ) && matches!(
        error,
        RuntimeError::Interrupted | RuntimeError::StepBudgetExceeded { .. }
    )
}

pub fn deliver_user_callback(
    rt: &mut Runtime,
    callback: Value,
    this: Value,
    args: Vec<Value>,
    roots_key: Option<&str>,
) -> Result<Value, RuntimeError> {
    let continuation = match &callback {
        Value::Object(callback) => rt.compartment_continuation_policy(*callback),
        _ => None,
    };
    if let Some(policy) = continuation {
        let result = rt.run_with_compartment_continuation(policy, |rt| {
            rt.call_function(callback.clone(), this.clone(), args.clone())
        })?;
        return match result {
            Ok(value) => Ok(value),
            Err(error) => {
                if let Some(key) = roots_key {
                    rt.release_host_roots(key);
                }
                if is_expected_compartment_continuation_denial(rt, &callback, &error) {
                    Ok(Value::Undefined)
                } else {
                    Err(error)
                }
            }
        };
    }

    match rt.call_function(callback.clone(), this, args) {
        Ok(value) => Ok(value),
        Err(error) => {
            if let Some(key) = roots_key {
                rt.release_host_roots(key);
            }
            if is_expected_compartment_continuation_denial(rt, &callback, &error) {
                return Ok(Value::Undefined);
            }
            Err(error)
        }
    }
}

pub fn deliver_user_callback_swallowing(
    rt: &mut Runtime,
    callback: Value,
    this: Value,
    args: Vec<Value>,
    why: &'static str,
) {
    let _ = why;
    let _ = rt.call_function(callback, this, args);
}

#[cfg(test)]
mod tests {
    use super::{deliver_user_callback, is_expected_compartment_continuation_denial};
    use crate::interp::CompartmentContinuationPolicy;
    use crate::intrinsics::make_native;
    use crate::{Runtime, RuntimeError, Value};

    #[test]
    fn compartment_budget_denial_completes_host_callback_delivery() {
        let mut rt = Runtime::new();
        let callback = rt.alloc_object(make_native("interrupted", |_rt, _args| {
            Err(RuntimeError::Interrupted)
        }));
        rt.register_compartment_continuation_policy(
            callback,
            CompartmentContinuationPolicy {
                compartment_id: 7,
                realm: rt.current_realm,
                deadline: None,
                step_budget: Some(1),
            },
        );

        assert_eq!(
            deliver_user_callback(
                &mut rt,
                Value::Object(callback),
                Value::Undefined,
                Vec::new(),
                None,
            )
            .expect("tagged budget denial is a completed host delivery"),
            Value::Undefined
        );
    }

    #[test]
    fn compartment_step_budget_denial_completes_host_callback_delivery() {
        let mut rt = Runtime::new();
        let callback = rt.alloc_object(make_native("step-budget", |_rt, _args| {
            Err(RuntimeError::StepBudgetExceeded {
                limit: 16,
                attempted: 17,
            })
        }));
        rt.register_compartment_continuation_policy(
            callback,
            CompartmentContinuationPolicy {
                compartment_id: 7,
                realm: rt.current_realm,
                deadline: None,
                step_budget: Some(16),
            },
        );

        assert_eq!(
            deliver_user_callback(
                &mut rt,
                Value::Object(callback),
                Value::Undefined,
                Vec::new(),
                None,
            )
            .expect("tagged step-budget denial is a completed host delivery"),
            Value::Undefined
        );
    }

    #[test]
    fn untagged_callback_interruption_still_propagates() {
        let mut rt = Runtime::new();
        let callback = rt.alloc_object(make_native("interrupted", |_rt, _args| {
            Err(RuntimeError::Interrupted)
        }));

        assert!(matches!(
            deliver_user_callback(
                &mut rt,
                Value::Object(callback),
                Value::Undefined,
                Vec::new(),
                None,
            ),
            Err(RuntimeError::Interrupted)
        ));
    }

    #[test]
    fn tagged_continuation_does_not_classify_ordinary_errors_as_denial() {
        let mut rt = Runtime::new();
        let callback = rt.alloc_object(make_native("tagged", |_rt, _args| Ok(Value::Undefined)));
        rt.register_compartment_continuation_policy(
            callback,
            CompartmentContinuationPolicy {
                compartment_id: 7,
                realm: rt.current_realm,
                deadline: None,
                step_budget: Some(16),
            },
        );

        assert!(!is_expected_compartment_continuation_denial(
            &rt,
            &Value::Object(callback),
            &RuntimeError::TypeError("ordinary callback failure".to_string()),
        ));
    }
}
