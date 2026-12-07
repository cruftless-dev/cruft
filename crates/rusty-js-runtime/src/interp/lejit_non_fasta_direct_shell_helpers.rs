use super::lejit_bytecode_shape_predicates::lcg0_normalized_return_bytecode_shape;
use super::lejit_env::lejit_captured_lcg0_direct_shell_enabled;
use super::{Runtime, RuntimeError};
use crate::value::Value;

impl Runtime {
    pub(super) fn try_captured_lcg0_direct_shell(
        &mut self,
        callee: &Value,
        args: &[Value],
    ) -> Option<Result<Value, RuntimeError>> {
        if !lejit_captured_lcg0_direct_shell_enabled()
            || self.pending_new_target.is_some()
            || !args.is_empty()
        {
            return None;
        }
        let Value::Object(callee_id) = *callee else {
            return None;
        };
        let cells = {
            let callee_obj = self.obj(callee_id);
            let crate::value::InternalKind::Closure(c) = &callee_obj.internal_kind else {
                return None;
            };
            let proto = c.proto.as_ref_if_materialized()?;
            if proto.params != 0
                || proto.upvalues.len() != 4
                || proto.upvalues.first().map(|u| u.name.as_str()) != Some("seed")
                || proto.upvalues.get(1).map(|u| u.name.as_str()) != Some("IA")
                || proto.upvalues.get(2).map(|u| u.name.as_str()) != Some("IC")
                || proto.upvalues.get(3).map(|u| u.name.as_str()) != Some("IM")
                || c.upvalues.len() != 4
                || !lcg0_normalized_return_bytecode_shape(&proto.bytecode)
            {
                return None;
            }
            [
                c.upvalues.first()?.clone(),
                c.upvalues.get(1)?.clone(),
                c.upvalues.get(2)?.clone(),
                c.upvalues.get(3)?.clone(),
            ]
        };
        let ia = match *cells[1].borrow() {
            Value::Number(n) if n.is_finite() => n,
            _ => return None,
        };
        let ic = match *cells[2].borrow() {
            Value::Number(n) if n.is_finite() => n,
            _ => return None,
        };
        let im = match *cells[3].borrow() {
            Value::Number(n) if n.is_finite() && n != 0.0 => n,
            _ => return None,
        };
        let mut seed = cells[0].borrow_mut();
        let Value::Number(seed_value) = *seed else {
            return None;
        };
        if !seed_value.is_finite() {
            return None;
        }
        let next_seed = (seed_value * ia + ic) % im;
        *seed = Value::Number(next_seed);
        Some(Ok(Value::Number(next_seed / im)))
    }
}
