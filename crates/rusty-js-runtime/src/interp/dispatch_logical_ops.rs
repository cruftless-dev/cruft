use super::{Frame, Runtime, RuntimeError};
use crate::value::Value;

pub(super) fn execute_dispatch_not_op(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
) -> Result<(), RuntimeError> {
    let popped = frame.pop()?;
    let v = rt.value_to_boolean(&popped);
    frame.push(Value::Boolean(!v));
    Ok(())
}
