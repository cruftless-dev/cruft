use std::rc::Rc;

use super::{JsString, Runtime, RuntimeError, Value};

fn string_value(s: &str) -> Value {
    Value::String(Rc::new(JsString::from(s.to_string())))
}

fn type_error_message(err: RuntimeError) -> String {
    match err {
        RuntimeError::TypeError(message) => message,
        other => panic!("expected TypeError, got {other:?}"),
    }
}

#[test]
fn unified_cross_boundary_call_rejects_raw_callable_at_capability_gate() {
    let mut rt = Runtime::new();
    let raw_callable = rt.d6_test_native_function("raw", string_value("raw"));

    let err = rt
        .unified_cross_boundary_call(raw_callable, Vec::new(), None, None)
        .expect_err("raw callable must not cross D6 without BoundaryWrapper");
    let message = type_error_message(err);

    assert!(message.contains("CruftCapabilityError"));
    assert!(message.contains("unwrapped value"));
    assert!(message.contains("Compartment capability boundary"));
    assert!(
        !message.contains("boundary validation failed"),
        "capability miss must fail before boundary validation"
    );
}

#[test]
fn unified_cross_boundary_call_rejects_wrapped_value_at_boundary_layer() {
    let mut rt = Runtime::new();
    let target = rt.d6_test_native_function("target", string_value("unreachable"));
    let validator = rt.d6_test_native_function("validator", Value::Boolean(false));
    let wrapper = rt.install_boundary_wrapper(target, 1, validator);

    let err = rt
        .unified_cross_boundary_call(wrapper, Vec::new(), None, None)
        .expect_err("wrapped invalid value must fail at D6 boundary layer");
    let message = type_error_message(err);

    assert!(message.contains("CruftBoundaryError"));
    assert!(message.contains("boundary validation failed at T3"));
    assert!(message.contains("unified gate"));
}

#[test]
fn unified_cross_boundary_call_invokes_wrapped_value_after_both_gates_pass() {
    let mut rt = Runtime::new();
    let target = rt.d6_test_native_function("target", string_value("d6-ok"));
    let validator = rt.d6_test_native_function("validator", Value::Boolean(true));
    let wrapper = rt.install_boundary_wrapper(target, 1, validator);

    let result = rt
        .unified_cross_boundary_call(wrapper, Vec::new(), None, None)
        .expect("wrapped valid value should pass D6 gates");

    assert_eq!(result, string_value("d6-ok"));
}

#[test]
fn unified_cross_boundary_call_reports_capability_first_when_raw_callable_would_be_invalid() {
    let mut rt = Runtime::new();
    let raw_callable = rt.d6_test_native_function("raw", Value::Undefined);

    let err = rt
        .unified_cross_boundary_call(raw_callable, vec![Value::Undefined], None, None)
        .expect_err("raw callable with invalid argument still fails capability first");
    let message = type_error_message(err);

    assert!(message.contains("CruftCapabilityError"));
    assert!(
        !message.contains("CruftBoundaryError"),
        "both-fail raw-callable shape must report capability before boundary"
    );
}
