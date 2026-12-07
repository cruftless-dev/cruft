use super::{Frame, Runtime, RuntimeError};
use crate::value::Value;
use rusty_js_bytecode::op::{decode_i32, decode_u16, decode_u32, Op};

pub(super) fn try_consume_dispatch_stack_constant_op(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
    op: Op,
) -> Result<bool, RuntimeError> {
    match op {
        Op::PushNull => frame.push(Value::Null),
        Op::PushUndef => frame.push(Value::Undefined),
        Op::PushTDZ => frame.push(Value::Symbol(std::rc::Rc::clone(&rt.tdz_sentinel))),
        Op::PushReturnFinallySentinel => frame.push(Value::String(std::rc::Rc::new(
            crate::value::JsString::from("__cruft_internal_return_finally_sentinel__"),
        ))),
        Op::PushTrue => frame.push(Value::Boolean(true)),
        Op::PushFalse => frame.push(Value::Boolean(false)),
        Op::PushI32 => {
            let v = decode_i32(&frame.bytecode, frame.pc);
            frame.pc += 4;
            frame.push(Value::Number(v as f64));
        }
        Op::PushConst => {
            let idx = decode_u16(&frame.bytecode, frame.pc);
            frame.pc += 2;
            let v = rt.constant_to_value_u32(frame, idx as u32)?;
            frame.push(v);
        }
        Op::PushConst32 => {
            let idx = decode_u32(&frame.bytecode, frame.pc);
            frame.pc += 4;
            let v = rt.constant_to_value_u32(frame, idx)?;
            frame.push(v);
        }
        Op::PushLiteral => {
            let idx = decode_u16(&frame.bytecode, frame.pc);
            frame.pc += 2;
            let v = rt.constant_to_value_literal(frame, idx as u32)?;
            frame.push(v);
        }
        Op::PushLiteral32 => {
            let idx = decode_u32(&frame.bytecode, frame.pc);
            frame.pc += 4;
            let v = rt.constant_to_value_literal(frame, idx)?;
            frame.push(v);
        }
        Op::Pop => {
            frame.pop()?;
        }
        Op::Dup => {
            let top = frame.peek(0)?.clone();
            frame.push(top);
        }
        Op::Swap => {
            let len = frame.operand_stack.len();
            if len < 2 {
                return Err(RuntimeError::TypeError("stack underflow on Swap".into()));
            }
            frame.operand_stack.swap(len - 1, len - 2);
        }
        _ => return Ok(false),
    }

    Ok(true)
}
