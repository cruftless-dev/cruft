use super::{lejit_value_domain::unbox_int64, Frame, Runtime, RuntimeError};
use crate::abstract_ops::{abstract_relational_compare, is_strictly_equal, RelOrder};
use crate::value::Value;
use rusty_js_bytecode::op::Op;

pub(super) fn execute_dispatch_eq_op(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
) -> Result<(), RuntimeError> {

    let r = frame.pop()?;
    let l = frame.pop()?;
    let v = rt.is_loosely_equal_rt(&l, &r)?;
    frame.push(Value::Boolean(v));
    Ok(())
}

pub(super) fn execute_dispatch_ne_op(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
) -> Result<(), RuntimeError> {
    let r = frame.pop()?;
    let l = frame.pop()?;
    let v = rt.is_loosely_equal_rt(&l, &r)?;
    frame.push(Value::Boolean(!v));
    Ok(())
}

pub(super) fn execute_dispatch_stricteq_op(frame: &mut Frame<'_>) -> Result<(), RuntimeError> {
    let r = frame.pop()?;
    let l = frame.pop()?;
    frame.push(Value::Boolean(is_strictly_equal(&l, &r)));
    Ok(())
}

pub(super) fn execute_dispatch_strictne_op(frame: &mut Frame<'_>) -> Result<(), RuntimeError> {
    let r = frame.pop()?;
    let l = frame.pop()?;
    frame.push(Value::Boolean(!is_strictly_equal(&l, &r)));
    Ok(())
}

pub(super) fn execute_dispatch_lt_i64_op(frame: &mut Frame<'_>) -> Result<(), RuntimeError> {
    let r = frame.pop()?;
    let l = frame.pop()?;
    let li = unbox_int64(&l)?;
    let ri = unbox_int64(&r)?;
    frame.push(Value::Boolean(li < ri));
    Ok(())
}

pub(super) fn execute_dispatch_le_i64_op(frame: &mut Frame<'_>) -> Result<(), RuntimeError> {
    let r = frame.pop()?;
    let l = frame.pop()?;
    let li = unbox_int64(&l)?;
    let ri = unbox_int64(&r)?;
    frame.push(Value::Boolean(li <= ri));
    Ok(())
}

pub(super) fn execute_dispatch_gt_i64_op(frame: &mut Frame<'_>) -> Result<(), RuntimeError> {
    let r = frame.pop()?;
    let l = frame.pop()?;
    let li = unbox_int64(&l)?;
    let ri = unbox_int64(&r)?;
    frame.push(Value::Boolean(li > ri));
    Ok(())
}

pub(super) fn execute_dispatch_ge_i64_op(frame: &mut Frame<'_>) -> Result<(), RuntimeError> {
    let r = frame.pop()?;
    let l = frame.pop()?;
    let li = unbox_int64(&l)?;
    let ri = unbox_int64(&r)?;
    frame.push(Value::Boolean(li >= ri));
    Ok(())
}

pub(super) fn execute_dispatch_eq_i64_op(frame: &mut Frame<'_>) -> Result<(), RuntimeError> {
    let r = frame.pop()?;
    let l = frame.pop()?;
    let li = unbox_int64(&l)?;
    let ri = unbox_int64(&r)?;
    frame.push(Value::Boolean(li == ri));
    Ok(())
}

pub(super) fn execute_dispatch_ne_i64_op(frame: &mut Frame<'_>) -> Result<(), RuntimeError> {
    let r = frame.pop()?;
    let l = frame.pop()?;
    let li = unbox_int64(&l)?;
    let ri = unbox_int64(&r)?;
    frame.push(Value::Boolean(li != ri));
    Ok(())
}

pub(super) fn execute_dispatch_relational_comparison_op(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
    op: Op,
) -> Result<(), RuntimeError> {
    let r = frame.pop()?;
    let l = frame.pop()?;
    if let (Value::Number(left), Value::Number(right)) = (&l, &r) {
        let result = match op {
            Op::Lt => left < right,
            Op::Gt => left > right,
            Op::Le => left <= right,
            Op::Ge => left >= right,
            _ => unreachable!(),
        };
        frame.push(Value::Boolean(result));
        return Ok(());
    }

    let l = if matches!(l, Value::Object(_)) {
        rt.to_primitive(&l, "number")?
    } else {
        l
    };
    let r = if matches!(r, Value::Object(_)) {
        rt.to_primitive(&r, "number")?
    } else {
        r
    };
    if matches!(l, Value::Symbol(_)) || matches!(r, Value::Symbol(_)) {
        return Err(RuntimeError::TypeError(
            "Cannot convert a Symbol value to a number".into(),
        ));
    }
    let ord = abstract_relational_compare(&l, &r);
    let result = match op {
        Op::Lt => matches!(ord, RelOrder::Less),
        Op::Gt => matches!(ord, RelOrder::Greater),
        Op::Le => matches!(ord, RelOrder::Less | RelOrder::Equal),
        Op::Ge => matches!(ord, RelOrder::Greater | RelOrder::Equal),
        _ => unreachable!(),
    };
    frame.push(Value::Boolean(result));
    Ok(())
}
