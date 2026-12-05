use super::{
    diagnostics::{describe_value_for_diag, BpMode},
    lejit_env::lejit_acorn_site564_cursor_writeback_witness_enabled,
    lejit_osr_invoke_telemetry::trace_site564_cursor_denormal_inc,
    lejit_value_domain::unbox_int64,
    Frame, Runtime, RuntimeError, UndefinedOrigin,
};
use crate::value::Value;
use std::rc::Rc;

pub(super) fn execute_dispatch_add_op(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
    inbound_undef_origin: &Option<UndefinedOrigin>,
) -> Result<(), RuntimeError> {

    let r = frame.pop()?;
    let l = frame.pop()?;
    if let (Value::Number(left), Value::Number(right)) = (&l, &r) {
        frame.push(Value::Number(left + right));
        return Ok(());
    }
    let v = rt.op_add_rt(&l, &r)?;

    rt.note_nan_origin(frame, "+", &l, &r, &v, inbound_undef_origin);

    if rt.sembp.coerce != BpMode::Off && matches!(v, Value::Number(_)) {
        let a = rt.report_coercion(frame, "+", &l);
        let b = rt.report_coercion(frame, "+", &r);
        if rt.sembp.coerce == BpMode::Halt && (a || b) {
            Runtime::sembp_halt("coerce");
        }
    }
    frame.push(v);
    Ok(())
}

pub(super) fn execute_dispatch_sub_op(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
    inbound_undef_origin: &Option<UndefinedOrigin>,
) -> Result<(), RuntimeError> {
    let rv = frame.pop()?;
    let lv = frame.pop()?;
    if let (Value::Number(left), Value::Number(right)) = (&lv, &rv) {
        frame.push(Value::Number(left - right));
        return Ok(());
    }
    let lnum = rt.to_numeric_primitive_for_operator(&lv)?;
    let rnum = rt.to_numeric_primitive_for_operator(&rv)?;
    if let (Value::BigInt(a), Value::BigInt(b)) = (&lnum, &rnum) {
        frame.push(Value::BigInt(Rc::new(a.sub(b.as_ref()))));
    } else {
        rt.ensure_no_mixed_bigint_or_symbol(&lnum, &rnum)?;
        if rt.sembp.coerce != BpMode::Off {
            let a = rt.report_coercion(frame, "-", &lv);
            let b = rt.report_coercion(frame, "-", &rv);
            if rt.sembp.coerce == BpMode::Halt && (a || b) {
                Runtime::sembp_halt("coerce");
            }
        }
        let l = crate::abstract_ops::to_number(&lnum);
        let r = crate::abstract_ops::to_number(&rnum);
        let v = Value::Number(l - r);
        rt.note_nan_origin(frame, "-", &lv, &rv, &v, inbound_undef_origin);
        frame.push(v);
    }
    Ok(())
}

pub(super) fn execute_dispatch_mul_op(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
    inbound_undef_origin: &Option<UndefinedOrigin>,
) -> Result<(), RuntimeError> {
    let rv = frame.pop()?;
    let lv = frame.pop()?;
    if let (Value::Number(l), Value::Number(r)) = (&lv, &rv) {
        frame.push(Value::Number(l * r));
        return Ok(());
    }
    execute_dispatch_non_number_mul_op(rt, frame, lv, rv, inbound_undef_origin)
}

#[inline(never)]
fn execute_dispatch_non_number_mul_op(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
    lv: Value,
    rv: Value,
    inbound_undef_origin: &Option<UndefinedOrigin>,
) -> Result<(), RuntimeError> {
    let lnum = rt.to_numeric_primitive_for_operator(&lv)?;
    let rnum = rt.to_numeric_primitive_for_operator(&rv)?;
    if let (Value::BigInt(a), Value::BigInt(b)) = (&lnum, &rnum) {
        let prod = a.mul(b.as_ref());
        crate::value::note_rc_payload_bytes_for_gc(prod.byte_size());
        frame.push(Value::BigInt(Rc::new(prod)));
    } else {
        rt.ensure_no_mixed_bigint_or_symbol(&lnum, &rnum)?;
        if rt.sembp.coerce != BpMode::Off {
            let a = rt.report_coercion(frame, "*", &lv);
            let b = rt.report_coercion(frame, "*", &rv);
            if rt.sembp.coerce == BpMode::Halt && (a || b) {
                Runtime::sembp_halt("coerce");
            }
        }
        let l = crate::abstract_ops::to_number(&lnum);
        let r = crate::abstract_ops::to_number(&rnum);
        let v = Value::Number(l * r);
        rt.note_nan_origin(frame, "*", &lv, &rv, &v, inbound_undef_origin);
        frame.push(v);
    }
    Ok(())
}

pub(super) fn execute_dispatch_div_op(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
    inbound_undef_origin: &Option<UndefinedOrigin>,
) -> Result<(), RuntimeError> {
    let rv = frame.pop()?;
    let lv = frame.pop()?;
    if let (Value::Number(left), Value::Number(right)) = (&lv, &rv) {
        frame.push(Value::Number(left / right));
        return Ok(());
    }
    let lnum = rt.to_numeric_primitive_for_operator(&lv)?;
    let rnum = rt.to_numeric_primitive_for_operator(&rv)?;
    if let (Value::BigInt(a), Value::BigInt(b)) = (&lnum, &rnum) {
        match a.divmod(b.as_ref()) {
            Some((q, _)) => frame.push(Value::BigInt(Rc::new(q))),
            None => return Err(RuntimeError::RangeError("Division by zero".into())),
        }
    } else {
        rt.ensure_no_mixed_bigint_or_symbol(&lnum, &rnum)?;
        if rt.sembp.coerce != BpMode::Off {
            let a = rt.report_coercion(frame, "/", &lv);
            let b = rt.report_coercion(frame, "/", &rv);
            if rt.sembp.coerce == BpMode::Halt && (a || b) {
                Runtime::sembp_halt("coerce");
            }
        }
        let l = crate::abstract_ops::to_number(&lnum);
        let r = crate::abstract_ops::to_number(&rnum);
        let v = Value::Number(l / r);
        rt.note_nan_origin(frame, "/", &lv, &rv, &v, inbound_undef_origin);
        frame.push(v);
    }
    Ok(())
}

pub(super) fn execute_dispatch_mod_op(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
    inbound_undef_origin: &Option<UndefinedOrigin>,
) -> Result<(), RuntimeError> {
    let rv = frame.pop()?;
    let lv = frame.pop()?;
    if let (Value::Number(left), Value::Number(right)) = (&lv, &rv) {
        frame.push(Value::Number(left % right));
        return Ok(());
    }
    let lnum = rt.to_numeric_primitive_for_operator(&lv)?;
    let rnum = rt.to_numeric_primitive_for_operator(&rv)?;
    if let (Value::BigInt(a), Value::BigInt(b)) = (&lnum, &rnum) {
        match a.divmod(b.as_ref()) {
            Some((_, r)) => frame.push(Value::BigInt(Rc::new(r))),
            None => return Err(RuntimeError::RangeError("Division by zero".into())),
        }
    } else {
        rt.ensure_no_mixed_bigint_or_symbol(&lnum, &rnum)?;
        if rt.sembp.coerce != BpMode::Off {
            let a = rt.report_coercion(frame, "%", &lv);
            let b = rt.report_coercion(frame, "%", &rv);
            if rt.sembp.coerce == BpMode::Halt && (a || b) {
                Runtime::sembp_halt("coerce");
            }
        }
        let l = crate::abstract_ops::to_number(&lnum);
        let r = crate::abstract_ops::to_number(&rnum);
        let v = Value::Number(l % r);
        rt.note_nan_origin(frame, "%", &lv, &rv, &v, inbound_undef_origin);
        frame.push(v);
    }
    Ok(())
}

pub(super) fn execute_dispatch_pow_op(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
) -> Result<(), RuntimeError> {
    let rv = frame.pop()?;
    let lv = frame.pop()?;
    if let (Value::Number(left), Value::Number(right)) = (&lv, &rv) {
        frame.push(Value::Number(crate::abstract_ops::number_exponentiate(
            *left, *right,
        )));
        return Ok(());
    }
    let lnum = rt.to_numeric_primitive_for_operator(&lv)?;
    let rnum = rt.to_numeric_primitive_for_operator(&rv)?;
    if let (Value::BigInt(a), Value::BigInt(b)) = (&lnum, &rnum) {
        match a.pow(b.as_ref()) {
            Some(p) => {
                crate::value::note_rc_payload_bytes_for_gc(p.byte_size());
                frame.push(Value::BigInt(Rc::new(p)));
            }
            None => return Err(RuntimeError::RangeError("Exponent must be positive".into())),
        }
    } else {
        rt.ensure_no_mixed_bigint_or_symbol(&lnum, &rnum)?;
        let l = crate::abstract_ops::to_number(&lnum);
        let r = crate::abstract_ops::to_number(&rnum);
        frame.push(Value::Number(crate::abstract_ops::number_exponentiate(
            l, r,
        )));
    }
    Ok(())
}

pub(super) fn execute_dispatch_add_i64_op(frame: &mut Frame<'_>) -> Result<(), RuntimeError> {
    let r = frame.pop()?;
    let l = frame.pop()?;
    let li = unbox_int64(&l)?;
    let ri = unbox_int64(&r)?;
    frame.push(Value::Number(li.wrapping_add(ri) as f64));
    Ok(())
}

pub(super) fn execute_dispatch_sub_i64_op(frame: &mut Frame<'_>) -> Result<(), RuntimeError> {
    let r = frame.pop()?;
    let l = frame.pop()?;
    let li = unbox_int64(&l)?;
    let ri = unbox_int64(&r)?;
    frame.push(Value::Number(li.wrapping_sub(ri) as f64));
    Ok(())
}

pub(super) fn execute_dispatch_mul_i64_op(frame: &mut Frame<'_>) -> Result<(), RuntimeError> {
    let r = frame.pop()?;
    let l = frame.pop()?;
    let li = unbox_int64(&l)?;
    let ri = unbox_int64(&r)?;
    frame.push(Value::Number(li.wrapping_mul(ri) as f64));
    Ok(())
}

pub(super) fn execute_dispatch_inc_i64_op(frame: &mut Frame<'_>) -> Result<(), RuntimeError> {
    let v = frame.pop()?;
    let i = unbox_int64(&v)?;
    frame.push(Value::Number(i.wrapping_add(1) as f64));
    Ok(())
}

pub(super) fn execute_dispatch_dec_i64_op(frame: &mut Frame<'_>) -> Result<(), RuntimeError> {
    let v = frame.pop()?;
    let i = unbox_int64(&v)?;
    frame.push(Value::Number(i.wrapping_sub(1) as f64));
    Ok(())
}

pub(super) fn execute_dispatch_neg_op(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
) -> Result<(), RuntimeError> {

    let raw = frame.pop()?;
    if let Value::Number(value) = raw {
        frame.push(Value::Number(-value));
        return Ok(());
    }
    let numeric = rt.to_numeric_primitive_for_operator(&raw)?;
    if let Value::BigInt(b) = &numeric {
        frame.push(Value::BigInt(Rc::new(b.neg())));
    } else {
        frame.push(Value::Number(-crate::abstract_ops::to_number(&numeric)));
    }
    Ok(())
}

pub(super) fn execute_dispatch_pos_op(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
) -> Result<(), RuntimeError> {

    let raw = frame.pop()?;
    if let Value::Number(value) = raw {
        frame.push(Value::Number(value));
        return Ok(());
    }
    let n = rt.to_num_coerced_strict(&raw)?;
    frame.push(Value::Number(n));
    Ok(())
}

pub(super) fn execute_dispatch_inc_op(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
) -> Result<(), RuntimeError> {
    let site_pc = frame.pc - 1;
    let raw = frame.pop()?;
    if let Value::Number(value) = &raw {
        let incremented = value + 1.0;
        if lejit_acorn_site564_cursor_writeback_witness_enabled()
            && ((*value != 0.0 && value.abs() < 1.0e-300)
                || (incremented != 0.0 && incremented.abs() < 1.0e-300))
        {
            trace_site564_cursor_denormal_inc(
                frame.pc,
                site_pc,
                &describe_value_for_diag(rt, &raw),
                &describe_value_for_diag(rt, &raw),
                *value,
                incremented,
                frame.operand_stack.len(),
                frame.locals.len(),
                frame.source_url,
            );
        }
        frame.push(Value::Number(incremented));
        return Ok(());
    }
    let numeric = rt.to_numeric_primitive_for_operator(&raw)?;
    if let Value::BigInt(b) = &numeric {
        frame.push(Value::BigInt(Rc::new(
            b.add(&crate::bigint::JsBigInt::one()),
        )));
    } else {
        let v = crate::abstract_ops::to_number(&numeric);
        let incremented = v + 1.0;
        if lejit_acorn_site564_cursor_writeback_witness_enabled()
            && ((v != 0.0 && v.abs() < 1.0e-300)
                || (incremented != 0.0 && incremented.abs() < 1.0e-300))
        {
            trace_site564_cursor_denormal_inc(
                frame.pc,
                site_pc,
                &describe_value_for_diag(rt, &raw),
                &describe_value_for_diag(rt, &numeric),
                v,
                incremented,
                frame.operand_stack.len(),
                frame.locals.len(),
                frame.source_url,
            );
        }
        frame.push(Value::Number(incremented));
    }
    Ok(())
}

pub(super) fn execute_dispatch_dec_op(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
) -> Result<(), RuntimeError> {
    let raw = frame.pop()?;
    if let Value::Number(value) = raw {
        frame.push(Value::Number(value - 1.0));
        return Ok(());
    }
    let numeric = rt.to_numeric_primitive_for_operator(&raw)?;
    if let Value::BigInt(b) = &numeric {
        frame.push(Value::BigInt(Rc::new(
            b.sub(&crate::bigint::JsBigInt::one()),
        )));
    } else {
        let v = crate::abstract_ops::to_number(&numeric);
        frame.push(Value::Number(v - 1.0));
    }
    Ok(())
}
