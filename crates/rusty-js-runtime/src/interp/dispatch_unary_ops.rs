use super::{
    lejit_env::lejit_acorn_site564_cursor_writeback_witness_enabled,
    lejit_osr_invoke_telemetry::trace_site564_cursor_denormal_tonumeric, Frame, Runtime,
    RuntimeError,
};
use crate::value::{JsString, PropertyKey, Value};
use std::rc::Rc;

pub(super) fn execute_dispatch_typeof_op(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
) -> Result<(), RuntimeError> {
    let v = frame.pop()?;
    let t = rt.type_of_value(&v);
    frame.push(Value::String(Rc::new(JsString::from(t.to_string()))));
    Ok(())
}

pub(super) fn execute_dispatch_void_op(
    _rt: &mut Runtime,
    frame: &mut Frame<'_>,
) -> Result<(), RuntimeError> {
    let _ = frame.pop()?;
    frame.push(Value::Undefined);
    Ok(())
}

pub(super) fn execute_dispatch_tostring_op(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
) -> Result<(), RuntimeError> {
    let v = frame.pop()?;
    let s = match v {

        Value::String(s) => s,
        value => Rc::new(JsString::from(rt.to_string_strict(&value)?)),
    };
    frame.push(Value::String(s));
    Ok(())
}

pub(super) fn execute_dispatch_require_object_coercible_op(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
) -> Result<(), RuntimeError> {
    let v = frame.pop()?;
    rt.require_object_coercible(&v)
}

pub(super) fn execute_dispatch_topropertykey_op(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
) -> Result<(), RuntimeError> {
    let v = frame.pop()?;
    let key = rt.to_property_key(&v)?;
    let key_value = match key {
        PropertyKey::Symbol(rc) => Value::Symbol(rc),
        PropertyKey::String(s) => Value::String(Rc::new(JsString::from(s))),
    };
    frame.push(key_value);
    Ok(())
}

pub(super) fn execute_dispatch_tonumeric_op(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
) -> Result<(), RuntimeError> {
    let site_pc = frame.pc - 1;
    let v = frame.pop()?;
    let numeric = rt.to_numeric_primitive_for_operator(&v)?;
    if lejit_acorn_site564_cursor_writeback_witness_enabled()
        && matches!(
            numeric,
            Value::Number(n) if n != 0.0 && n.abs() < 1.0e-300
        )
    {
        trace_site564_cursor_denormal_tonumeric(rt, frame, site_pc, &v, &numeric);
    }
    frame.push(numeric);
    Ok(())
}
