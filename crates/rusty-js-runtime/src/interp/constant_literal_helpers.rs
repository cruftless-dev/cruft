use super::{Frame, Runtime, RuntimeError};
use crate::value::{JsString, Value};
use std::rc::Rc;

impl Runtime {
    pub(super) fn constant_to_value(&self, frame: &Frame, idx: u16) -> Result<Value, RuntimeError> {
        self.constant_to_value_u32(frame, idx as u32)
    }

    pub(super) fn constant_to_value_u32(
        &self,
        frame: &Frame,
        idx: u32,
    ) -> Result<Value, RuntimeError> {
        Self::constant_value_from(frame.constants.get_u32(idx), idx)
    }

    pub(super) fn constant_to_value_literal(
        &self,
        frame: &Frame,
        idx: u32,
    ) -> Result<Value, RuntimeError> {
        Self::constant_value_from(frame.constants.get_literal(idx), idx)
    }

    pub(super) fn constant_value_from(
        c: Option<&rusty_js_bytecode::Constant>,
        idx: u32,
    ) -> Result<Value, RuntimeError> {
        match c {
            Some(rusty_js_bytecode::Constant::Number(n)) => Ok(Value::Number(*n)),
            Some(rusty_js_bytecode::Constant::String(s)) => {
                Ok(Value::String(Rc::new(JsString::from(s.clone()))))
            }
            Some(rusty_js_bytecode::Constant::WtfString(u)) => {
                Ok(Value::String(Rc::new(JsString::from_code_units(u.clone()))))
            }
            Some(rusty_js_bytecode::Constant::BigInt(s)) => {
                match crate::bigint::JsBigInt::from_decimal(s) {
                    Some(b) => Ok(Value::BigInt(Rc::new(b))),
                    None => Err(RuntimeError::TypeError(format!(
                        "Invalid BigInt literal: {}",
                        s
                    ))),
                }
            }
            Some(rusty_js_bytecode::Constant::Regex { .. }) => Err(RuntimeError::Unimplemented(
                "Regex literals not yet supported".into(),
            )),
            Some(
                rusty_js_bytecode::Constant::Function(_)
                | rusty_js_bytecode::Constant::LazyFunction(_),
            ) => Err(RuntimeError::TypeError(
                "Function constant pushed as a value".into(),
            )),
            None => Err(RuntimeError::TypeError(format!(
                "invalid constant index {}",
                idx
            ))),
        }
    }

    pub(super) fn constant_name(&self, frame: &Frame, idx: u16) -> Result<String, RuntimeError> {
        match frame.constants.get(idx) {
            Some(rusty_js_bytecode::Constant::String(s)) => Ok(s.clone()),
            _ => Err(RuntimeError::TypeError(format!(
                "constant {} is not a name string",
                idx
            ))),
        }
    }

    pub(super) fn constant_name_ref<'a>(
        &self,
        frame: &'a Frame<'a>,
        idx: u16,
    ) -> Result<&'a str, RuntimeError> {
        match frame.constants.get(idx) {
            Some(rusty_js_bytecode::Constant::String(s)) => Ok(s.as_str()),
            _ => Err(RuntimeError::TypeError(format!(
                "constant {} is not a name string",
                idx
            ))),
        }
    }
}
