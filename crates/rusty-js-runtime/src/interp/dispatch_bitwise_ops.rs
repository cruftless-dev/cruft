use super::{Frame, Runtime, RuntimeError};
use crate::abstract_ops::{to_int32, to_number, to_uint32};
use crate::value::Value;
use std::rc::Rc;

pub(super) fn execute_dispatch_bitand_op(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
) -> Result<(), RuntimeError> {
    let rv = frame.pop()?;
    let lv = frame.pop()?;
    let lnum = rt.to_numeric_primitive_for_operator(&lv)?;
    let rnum = rt.to_numeric_primitive_for_operator(&rv)?;
    if let (Value::BigInt(a), Value::BigInt(b)) = (&lnum, &rnum) {
        frame.push(Value::BigInt(Rc::new(a.bit_and(b.as_ref()))));
    } else {
        rt.ensure_no_mixed_bigint_or_symbol(&lnum, &rnum)?;
        let l = to_int32(to_number(&lnum));
        let r = to_int32(to_number(&rnum));
        frame.push(Value::Number((l & r) as f64));
    }
    Ok(())
}

pub(super) fn execute_dispatch_bitor_op(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
) -> Result<(), RuntimeError> {
    let rv = frame.pop()?;
    let lv = frame.pop()?;
    let lnum = rt.to_numeric_primitive_for_operator(&lv)?;
    let rnum = rt.to_numeric_primitive_for_operator(&rv)?;
    if let (Value::BigInt(a), Value::BigInt(b)) = (&lnum, &rnum) {
        frame.push(Value::BigInt(Rc::new(a.bit_or(b.as_ref()))));
    } else {
        rt.ensure_no_mixed_bigint_or_symbol(&lnum, &rnum)?;
        let l = to_int32(to_number(&lnum));
        let r = to_int32(to_number(&rnum));
        frame.push(Value::Number((l | r) as f64));
    }
    Ok(())
}

pub(super) fn execute_dispatch_bitxor_op(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
) -> Result<(), RuntimeError> {
    let rv = frame.pop()?;
    let lv = frame.pop()?;
    let lnum = rt.to_numeric_primitive_for_operator(&lv)?;
    let rnum = rt.to_numeric_primitive_for_operator(&rv)?;
    if let (Value::BigInt(a), Value::BigInt(b)) = (&lnum, &rnum) {
        frame.push(Value::BigInt(Rc::new(a.bit_xor(b.as_ref()))));
    } else {
        rt.ensure_no_mixed_bigint_or_symbol(&lnum, &rnum)?;
        let l = to_int32(to_number(&lnum));
        let r = to_int32(to_number(&rnum));
        frame.push(Value::Number((l ^ r) as f64));
    }
    Ok(())
}

pub(super) fn execute_dispatch_bitnot_op(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
) -> Result<(), RuntimeError> {
    let v = frame.pop()?;
    let numeric = rt.to_numeric_primitive_for_operator(&v)?;
    if let Value::BigInt(b) = &numeric {
        frame.push(Value::BigInt(Rc::new(b.bit_not())));
    } else {
        let n = to_int32(to_number(&numeric));
        frame.push(Value::Number((!n) as f64));
    }
    Ok(())
}

pub(super) fn execute_dispatch_shl_op(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
) -> Result<(), RuntimeError> {
    let rv = frame.pop()?;
    let lv = frame.pop()?;
    let lnum = rt.to_numeric_primitive_for_operator(&lv)?;
    let rnum = rt.to_numeric_primitive_for_operator(&rv)?;
    if let (Value::BigInt(a), Value::BigInt(b)) = (&lnum, &rnum) {
        match a.shl(b.as_ref()) {
            Some(p) => {
                crate::value::note_rc_payload_bytes_for_gc(p.byte_size());
                frame.push(Value::BigInt(Rc::new(p)));
            }
            None => {
                return Err(RuntimeError::TypeError(format!(
                    "BigInt << invalid shift (lhs_bits={}, n={})",
                    a.mag_bit_len(),
                    b.to_decimal()
                )))
            }
        }
    } else {
        rt.ensure_no_mixed_bigint_or_symbol(&lnum, &rnum)?;
        let l = to_int32(to_number(&lnum));
        let r = to_uint32(to_number(&rnum)) & 0x1F;
        frame.push(Value::Number((l.wrapping_shl(r)) as f64));
    }
    Ok(())
}

pub(super) fn execute_dispatch_shr_op(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
) -> Result<(), RuntimeError> {
    let rv = frame.pop()?;
    let lv = frame.pop()?;
    let lnum = rt.to_numeric_primitive_for_operator(&lv)?;
    let rnum = rt.to_numeric_primitive_for_operator(&rv)?;
    if let (Value::BigInt(a), Value::BigInt(b)) = (&lnum, &rnum) {
        match a.shr(b.as_ref()) {
            Some(p) => frame.push(Value::BigInt(Rc::new(p))),
            None => {
                return Err(RuntimeError::TypeError(format!(
                    "BigInt >> invalid shift (lhs_bits={}, n={})",
                    a.mag_bit_len(),
                    b.to_decimal()
                )))
            }
        }
    } else {
        rt.ensure_no_mixed_bigint_or_symbol(&lnum, &rnum)?;
        let l = to_int32(to_number(&lnum));
        let r = to_uint32(to_number(&rnum)) & 0x1F;
        frame.push(Value::Number((l >> r) as f64));
    }
    Ok(())
}

pub(super) fn execute_dispatch_ushr_op(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
) -> Result<(), RuntimeError> {

    let rv = frame.pop()?;
    let lv = frame.pop()?;
    let lnum = rt.to_numeric_primitive_for_operator(&lv)?;
    let rnum = rt.to_numeric_primitive_for_operator(&rv)?;
    if matches!(lnum, Value::BigInt(_)) || matches!(rnum, Value::BigInt(_)) {
        return Err(RuntimeError::TypeError(
            "BigInts have no unsigned right shift".into(),
        ));
    }
    if matches!(lnum, Value::Symbol(_)) || matches!(rnum, Value::Symbol(_)) {
        return Err(RuntimeError::TypeError(
            "Cannot convert a Symbol value to a number".into(),
        ));
    }
    let l = to_uint32(to_number(&lnum));
    let r = to_uint32(to_number(&rnum)) & 0x1F;
    frame.push(Value::Number((l >> r) as f64));
    Ok(())
}
