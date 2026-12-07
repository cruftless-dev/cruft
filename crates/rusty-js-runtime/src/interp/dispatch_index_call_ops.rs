use super::{Frame, Runtime, RuntimeError};
use crate::value::Value;

pub(super) fn execute_dispatch_tonumber_index_call_op(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
) -> Result<bool, RuntimeError> {
    let key_v = frame.pop()?;
    let obj_v = frame.pop()?;
    let callee = frame.pop()?;
    let key = rt.to_property_key(&key_v)?;
    if rt.is_intrinsic_number_constructor_value(&callee) {
        if let Some(n) = rt.try_regexp_result_number_index(&obj_v, &key) {
            frame.push(Value::Number(n));
            return Ok(true);
        }
    }
    let arg = rt.materialize_index_for_number_call(obj_v, &key)?;
    let result = rt.call_function(callee, Value::Undefined, vec![arg])?;
    frame.push(result);
    Ok(false)
}
