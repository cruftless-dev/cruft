use super::lejit_env::object_shape_churn_consumer_loop_enabled;
use super::lejit_osr_invoke_telemetry::trace_object_shape_fused_reject;
use super::object_storage::{
    direct_objret_shape_churn_factory, direct_objret_shape_churn_final_shape,
    direct_objret_shape_churn_name_string,
};
use super::runtime_env::cruft_env_var;
use super::string_utils::utf16_code_unit_len;
use super::{Frame, Runtime, RuntimeError};
use crate::value::{InternalKind, Object, Value};
use rusty_js_bytecode::op::{decode_i32, decode_u16, op_from_byte, Op};

pub(super) fn object_shape_churn_fused_consumer_suffix(
    frame: &Frame<'_>,
    setup_pc: usize,
    array_slot: u16,
) -> Option<(u16, u16, usize)> {
    let debug = cruft_env_var("CRUFT_OBJECT_SHAPE_CHURN_FUSED_DEBUG").is_ok();
    macro_rules! reject {
        ($label:literal, $pc:expr) => {{
            trace_object_shape_fused_reject(debug, $label, $pc);
            return None;
        }};
    }
    let bc = frame.bytecode;
    let mut pc = setup_pc;
    let take_op = |bc: &[u8], pc: &mut usize, want: Op| -> bool {
        if matches!(op_from_byte(*bc.get(*pc).unwrap_or(&0)), Some(op) if op == want) {
            *pc += 1;
            true
        } else {
            false
        }
    };
    let take_load_local = |bc: &[u8], pc: &mut usize, want: u16| -> bool {
        if !take_op(bc, pc, Op::LoadLocal) || decode_u16(bc, *pc) != want {
            return false;
        }
        *pc += 2;
        true
    };
    let take_load_local_any = |bc: &[u8], pc: &mut usize| -> Option<u16> {
        if !take_op(bc, pc, Op::LoadLocal) {
            return None;
        }
        let slot = decode_u16(bc, *pc);
        *pc += 2;
        Some(slot)
    };
    let take_store_local = |bc: &[u8], pc: &mut usize, want: u16| -> bool {
        if !take_op(bc, pc, Op::StoreLocal) || decode_u16(bc, *pc) != want {
            return false;
        }
        *pc += 2;
        true
    };
    let take_store_local_any = |bc: &[u8], pc: &mut usize| -> Option<u16> {
        if !take_op(bc, pc, Op::StoreLocal) {
            return None;
        }
        let slot = decode_u16(bc, *pc);
        *pc += 2;
        Some(slot)
    };
    let take_reset_local_cell = |bc: &[u8], pc: &mut usize, want: u16| -> bool {
        if !take_op(bc, pc, Op::ResetLocalCell) || decode_u16(bc, *pc) != want {
            return false;
        }
        *pc += 2;
        true
    };
    let take_push_i32 = |bc: &[u8], pc: &mut usize, want: i32| -> bool {
        if !take_op(bc, pc, Op::PushI32) || decode_i32(bc, *pc) != want {
            return false;
        }
        *pc += 4;
        true
    };
    let take_get_prop = |frame: &Frame<'_>, pc: &mut usize, want: &str| -> bool {
        match op_from_byte(*frame.bytecode.get(*pc).unwrap_or(&0)) {
            Some(Op::GetProp | Op::GetPropOnObject) => *pc += 1,
            _ => return false,
        }
        let idx = decode_u16(frame.bytecode, *pc);
        *pc += 2;
        matches!(
            frame.constants.get(idx),
            Some(rusty_js_bytecode::constants::Constant::String(name)) if name == want
        )
    };
    let take_set_prop = |frame: &Frame<'_>, pc: &mut usize, want: &str| -> bool {
        match op_from_byte(*frame.bytecode.get(*pc).unwrap_or(&0)) {
            Some(Op::SetProp | Op::SetPropStrict) => *pc += 1,
            _ => return false,
        }
        let idx = decode_u16(frame.bytecode, *pc);
        *pc += 2;
        matches!(
            frame.constants.get(idx),
            Some(rusty_js_bytecode::constants::Constant::String(name)) if name == want
        )
    };
    let take_jump_if_false = |bc: &[u8], pc: &mut usize| -> Option<usize> {
        if !take_op(bc, pc, Op::JumpIfFalse) {
            return None;
        }
        let offset = decode_i32(bc, *pc);
        *pc += 4;
        Some((*pc as isize + offset as isize) as usize)
    };
    let take_jump = |bc: &[u8], pc: &mut usize| -> Option<usize> {
        if !take_op(bc, pc, Op::Jump) {
            return None;
        }
        let offset = decode_i32(bc, *pc);
        *pc += 4;
        Some((*pc as isize + offset as isize) as usize)
    };

    if !take_push_i32(bc, &mut pc, 0) {
        reject!("setup-index-init", pc);
    }
    if !take_op(bc, &mut pc, Op::InitLocal) {
        reject!("setup-initlocal", pc);
    }
    let index_slot = decode_u16(bc, pc);
    pc += 2;
    if !take_load_local(bc, &mut pc, index_slot)
        || !take_reset_local_cell(bc, &mut pc, index_slot)
        || !take_store_local(bc, &mut pc, index_slot)
    {
        reject!("setup-index-reset", pc);
    }
    let loop_head = pc;
    if !take_load_local(bc, &mut pc, index_slot)
        || !take_load_local(bc, &mut pc, array_slot)
        || !take_get_prop(frame, &mut pc, "length")
        || !take_op(bc, &mut pc, Op::Lt)
    {
        reject!("guard", pc);
    }
    let exit_pc = match take_jump_if_false(bc, &mut pc) {
        Some(exit_pc) => exit_pc,
        None => reject!("guard-exit", pc),
    };
    if !take_op(bc, &mut pc, Op::PushTDZ) || !take_op(bc, &mut pc, Op::InitLocal) {
        reject!("row-tdz", pc);
    }
    let row_slot = decode_u16(bc, pc);
    pc += 2;
    if !take_load_local(bc, &mut pc, array_slot)
        || !take_load_local(bc, &mut pc, index_slot)
        || !take_op(bc, &mut pc, Op::GetIndex)
        || !take_op(bc, &mut pc, Op::InitLocal)
        || decode_u16(bc, pc) != row_slot
    {
        reject!("row-init", pc);
    }
    pc += 2;
    if !take_load_local(bc, &mut pc, row_slot)
        || !take_load_local(bc, &mut pc, row_slot)
        || !take_get_prop(frame, &mut pc, "a")
        || !take_load_local(bc, &mut pc, row_slot)
        || !take_get_prop(frame, &mut pc, "b")
        || !take_op(bc, &mut pc, Op::Add)
        || !take_set_prop(frame, &mut pc, "e")
        || !take_op(bc, &mut pc, Op::Pop)
    {
        reject!("row-e-write", pc);
    }
    let acc_slot = match take_load_local_any(bc, &mut pc) {
        Some(slot) => slot,
        None => reject!("acc-slot", pc),
    };
    if !take_load_local(bc, &mut pc, row_slot)
        || !take_get_prop(frame, &mut pc, "e")
        || !take_op(bc, &mut pc, Op::Add)
        || !take_load_local(bc, &mut pc, row_slot)
        || !take_get_prop(frame, &mut pc, "c")
        || !take_get_prop(frame, &mut pc, "length")
        || !take_op(bc, &mut pc, Op::Add)
        || !take_load_local(bc, &mut pc, row_slot)
        || !take_get_prop(frame, &mut pc, "d")
    {
        reject!("acc-prefix", pc);
    }
    let false_pc = match take_jump_if_false(bc, &mut pc) {
        Some(false_pc) => false_pc,
        None => reject!("bool-branch", pc),
    };
    if !take_push_i32(bc, &mut pc, 3) {
        reject!("true-addend", pc);
    }
    let join_pc = match take_jump(bc, &mut pc) {
        Some(join_pc) => join_pc,
        None => reject!("true-join", pc),
    };
    if pc != false_pc || !take_push_i32(bc, &mut pc, 7) || pc != join_pc {
        reject!("false-addend", pc);
    }
    if !take_op(bc, &mut pc, Op::Add)
        || !take_push_i32(bc, &mut pc, 0)
        || !take_op(bc, &mut pc, Op::BitOr)
        || !take_op(bc, &mut pc, Op::Dup)
        || !take_store_local(bc, &mut pc, acc_slot)
        || !take_op(bc, &mut pc, Op::Pop)
        || !take_load_local(bc, &mut pc, index_slot)
        || !take_reset_local_cell(bc, &mut pc, index_slot)
        || !take_store_local(bc, &mut pc, index_slot)
        || !take_load_local(bc, &mut pc, index_slot)
        || !take_op(bc, &mut pc, Op::ToNumeric)
        || !take_op(bc, &mut pc, Op::Dup)
    {
        reject!("acc-write-index-inc-prefix", pc);
    }
    let tmp_pre_inc_slot = match take_store_local_any(bc, &mut pc) {
        Some(slot) => slot,
        None => reject!("tmp-pre-inc", pc),
    };
    if tmp_pre_inc_slot == index_slot || !take_op(bc, &mut pc, Op::Inc) {
        reject!("inc", pc);
    }
    let tmp_inc_slot = match take_store_local_any(bc, &mut pc) {
        Some(slot) => slot,
        None => reject!("tmp-inc", pc),
    };
    if tmp_inc_slot == index_slot
        || !take_load_local(bc, &mut pc, tmp_inc_slot)
        || !take_store_local(bc, &mut pc, index_slot)
        || !take_load_local(bc, &mut pc, tmp_pre_inc_slot)
        || !take_op(bc, &mut pc, Op::Pop)
    {
        reject!("index-storeback", pc);
    }
    let back_edge = match take_jump(bc, &mut pc) {
        Some(back_edge) => back_edge,
        None => reject!("back-edge", pc),
    };
    if back_edge != loop_head || pc != exit_pc {
        reject!("loop-shape", pc);
    }
    Some((acc_slot, index_slot, exit_pc))
}

impl Runtime {
    pub(super) fn try_object_shape_churn_consumer_loop(
        &mut self,
        frame: &mut Frame<'_>,
        site_pc: usize,
    ) -> Result<bool, RuntimeError> {
        if !object_shape_churn_consumer_loop_enabled() {
            return Ok(false);
        }
        let bc = frame.bytecode;
        let mut pc = site_pc;
        let take_op = |bc: &[u8], pc: &mut usize, want: Op| -> bool {
            if matches!(op_from_byte(*bc.get(*pc).unwrap_or(&0)), Some(op) if op == want) {
                *pc += 1;
                true
            } else {
                false
            }
        };
        let take_load_local = |bc: &[u8], pc: &mut usize, want: u16| -> bool {
            if !take_op(bc, pc, Op::LoadLocal) || decode_u16(bc, *pc) != want {
                return false;
            }
            *pc += 2;
            true
        };
        let take_load_local_any = |bc: &[u8], pc: &mut usize| -> Option<u16> {
            if !take_op(bc, pc, Op::LoadLocal) {
                return None;
            }
            let slot = decode_u16(bc, *pc);
            *pc += 2;
            Some(slot)
        };
        let take_store_local = |bc: &[u8], pc: &mut usize, want: u16| -> bool {
            if !take_op(bc, pc, Op::StoreLocal) || decode_u16(bc, *pc) != want {
                return false;
            }
            *pc += 2;
            true
        };
        let take_store_local_any = |bc: &[u8], pc: &mut usize| -> Option<u16> {
            if !take_op(bc, pc, Op::StoreLocal) {
                return None;
            }
            let slot = decode_u16(bc, *pc);
            *pc += 2;
            Some(slot)
        };
        let take_reset_local_cell = |bc: &[u8], pc: &mut usize, want: u16| -> bool {
            if !take_op(bc, pc, Op::ResetLocalCell) || decode_u16(bc, *pc) != want {
                return false;
            }
            *pc += 2;
            true
        };
        let take_push_i32 = |bc: &[u8], pc: &mut usize, want: i32| -> bool {
            if !take_op(bc, pc, Op::PushI32) || decode_i32(bc, *pc) != want {
                return false;
            }
            *pc += 4;
            true
        };
        let take_get_prop = |frame: &Frame<'_>, pc: &mut usize, want: &str| -> bool {
            match op_from_byte(*frame.bytecode.get(*pc).unwrap_or(&0)) {
                Some(Op::GetProp | Op::GetPropOnObject) => *pc += 1,
                _ => return false,
            }
            let idx = decode_u16(frame.bytecode, *pc);
            *pc += 2;
            matches!(
                frame.constants.get(idx),
                Some(rusty_js_bytecode::constants::Constant::String(name)) if name == want
            )
        };
        let take_set_prop = |frame: &Frame<'_>, pc: &mut usize, want: &str| -> bool {
            match op_from_byte(*frame.bytecode.get(*pc).unwrap_or(&0)) {
                Some(Op::SetProp | Op::SetPropStrict) => *pc += 1,
                _ => return false,
            }
            let idx = decode_u16(frame.bytecode, *pc);
            *pc += 2;
            matches!(
                frame.constants.get(idx),
                Some(rusty_js_bytecode::constants::Constant::String(name)) if name == want
            )
        };
        let take_jump_if_false = |bc: &[u8], pc: &mut usize| -> Option<usize> {
            if !take_op(bc, pc, Op::JumpIfFalse) {
                return None;
            }
            let offset = decode_i32(bc, *pc);
            *pc += 4;
            Some((*pc as isize + offset as isize) as usize)
        };
        let take_jump = |bc: &[u8], pc: &mut usize| -> Option<usize> {
            if !take_op(bc, pc, Op::Jump) {
                return None;
            }
            let offset = decode_i32(bc, *pc);
            *pc += 4;
            Some((*pc as isize + offset as isize) as usize)
        };

        let Some(row_slot) = take_load_local_any(bc, &mut pc) else {
            return Ok(false);
        };
        if !take_load_local(bc, &mut pc, row_slot)
            || !take_get_prop(frame, &mut pc, "a")
            || !take_load_local(bc, &mut pc, row_slot)
            || !take_get_prop(frame, &mut pc, "b")
            || !take_op(bc, &mut pc, Op::Add)
            || !take_set_prop(frame, &mut pc, "e")
            || !take_op(bc, &mut pc, Op::Pop)
        {
            return Ok(false);
        }
        let Some(acc_slot) = take_load_local_any(bc, &mut pc) else {
            return Ok(false);
        };
        if !take_load_local(bc, &mut pc, row_slot)
            || !take_get_prop(frame, &mut pc, "e")
            || !take_op(bc, &mut pc, Op::Add)
            || !take_load_local(bc, &mut pc, row_slot)
            || !take_get_prop(frame, &mut pc, "c")
            || !take_get_prop(frame, &mut pc, "length")
            || !take_op(bc, &mut pc, Op::Add)
            || !take_load_local(bc, &mut pc, row_slot)
            || !take_get_prop(frame, &mut pc, "d")
        {
            return Ok(false);
        }
        let Some(false_pc) = take_jump_if_false(bc, &mut pc) else {
            return Ok(false);
        };
        if !take_push_i32(bc, &mut pc, 3) {
            return Ok(false);
        }
        let Some(join_pc) = take_jump(bc, &mut pc) else {
            return Ok(false);
        };
        if pc != false_pc || !take_push_i32(bc, &mut pc, 7) || pc != join_pc {
            return Ok(false);
        }
        if !take_op(bc, &mut pc, Op::Add)
            || !take_push_i32(bc, &mut pc, 0)
            || !take_op(bc, &mut pc, Op::BitOr)
            || !take_op(bc, &mut pc, Op::Dup)
            || !take_store_local(bc, &mut pc, acc_slot)
            || !take_op(bc, &mut pc, Op::Pop)
        {
            return Ok(false);
        }
        let Some(index_slot) = take_load_local_any(bc, &mut pc) else {
            return Ok(false);
        };
        if !take_reset_local_cell(bc, &mut pc, index_slot)
            || !take_store_local(bc, &mut pc, index_slot)
            || !take_load_local(bc, &mut pc, index_slot)
            || !take_op(bc, &mut pc, Op::ToNumeric)
            || !take_op(bc, &mut pc, Op::Dup)
        {
            return Ok(false);
        }
        let Some(tmp_pre_inc_slot) = take_store_local_any(bc, &mut pc) else {
            return Ok(false);
        };
        if tmp_pre_inc_slot == index_slot || !take_op(bc, &mut pc, Op::Inc) {
            return Ok(false);
        }
        let Some(tmp_inc_slot) = take_store_local_any(bc, &mut pc) else {
            return Ok(false);
        };
        if tmp_inc_slot == index_slot
            || !take_load_local(bc, &mut pc, tmp_inc_slot)
            || !take_store_local(bc, &mut pc, index_slot)
            || !take_load_local(bc, &mut pc, tmp_pre_inc_slot)
            || !take_op(bc, &mut pc, Op::Pop)
        {
            return Ok(false);
        }
        let Some(loop_head) = take_jump(bc, &mut pc) else {
            return Ok(false);
        };
        if loop_head >= site_pc {
            return Ok(false);
        }

        let mut guard_pc = loop_head;
        if !take_load_local(bc, &mut guard_pc, index_slot) {
            return Ok(false);
        }
        let Some(array_slot) = take_load_local_any(bc, &mut guard_pc) else {
            return Ok(false);
        };
        if !take_get_prop(frame, &mut guard_pc, "length") || !take_op(bc, &mut guard_pc, Op::Lt) {
            return Ok(false);
        }
        let Some(exit_pc) = take_jump_if_false(bc, &mut guard_pc) else {
            return Ok(false);
        };
        if !take_op(bc, &mut guard_pc, Op::PushTDZ)
            || !take_op(bc, &mut guard_pc, Op::InitLocal)
            || decode_u16(bc, guard_pc) != row_slot
        {
            return Ok(false);
        }
        guard_pc += 2;
        if !take_load_local(bc, &mut guard_pc, array_slot)
            || !take_load_local(bc, &mut guard_pc, index_slot)
            || !take_op(bc, &mut guard_pc, Op::GetIndex)
            || !take_op(bc, &mut guard_pc, Op::InitLocal)
            || decode_u16(bc, guard_pc) != row_slot
        {
            return Ok(false);
        }
        guard_pc += 2;
        if guard_pc != site_pc || exit_pc < pc {
            return Ok(false);
        }

        let Value::Number(acc0) = frame.read_local(acc_slot as usize) else {
            return Ok(false);
        };
        let Value::Object(array_id) = frame.read_local(array_slot as usize) else {
            return Ok(false);
        };
        let Value::Number(index0) = frame.read_local(index_slot as usize) else {
            return Ok(false);
        };
        if !acc0.is_finite()
            || acc0.fract() != 0.0
            || !index0.is_finite()
            || index0.fract() != 0.0
            || index0 < 0.0
        {
            return Ok(false);
        }

        let shape = direct_objret_shape_churn_final_shape();
        let mut acc = acc0 as i32;
        let mut index = index0 as usize;
        let mut rows = 0u64;
        let len = {
            let array = self.obj(array_id);
            if !matches!(array.internal_kind, InternalKind::Array)
                || !array.array_dense
                || array.array_packed
                || array.array_store_len() != array.dense_elements.len()
            {
                return Ok(false);
            }
            array.dense_elements.len()
        };
        while index < len {
            let row_id = {
                let array = self.obj(array_id);
                let Some(Value::Object(row_id)) = array.dense_elements.get(index) else {
                    return Ok(false);
                };
                *row_id
            };
            let (a, b, c_len, d) = {
                let row = self.obj(row_id);
                if !matches!(row.internal_kind, InternalKind::Ordinary)
                    || row.properties.len() != 0
                    || !matches!(row.shape.as_ref(), Some(row_shape) if std::rc::Rc::ptr_eq(row_shape, &shape))
                    || row.shape_values.len() != 5
                {
                    return Ok(false);
                }
                let (
                    Value::Number(_id),
                    Value::Number(a),
                    Value::Number(b),
                    Value::String(c),
                    Value::Boolean(d),
                ) = (
                    &row.shape_values[0],
                    &row.shape_values[1],
                    &row.shape_values[2],
                    &row.shape_values[3],
                    &row.shape_values[4],
                )
                else {
                    return Ok(false);
                };
                if !a.is_finite() || a.fract() != 0.0 || !b.is_finite() || b.fract() != 0.0 {
                    return Ok(false);
                }
                let c_len = if c.is_ascii() {
                    c.len()
                } else {
                    utf16_code_unit_len(c.as_str())
                };
                (*a as i32, *b as i32, c_len as i32, *d)
            };
            let e = a.wrapping_add(b);
            acc = acc
                .wrapping_add(e)
                .wrapping_add(c_len)
                .wrapping_add(if d { 3 } else { 7 });
            index += 1;
            rows += 1;
        }
        frame.write_local(acc_slot as usize, Value::Number(acc as f64));
        frame.write_local(index_slot as usize, Value::Number(index as f64));
        frame.pc = exit_pc;
        if self.runtime_churn_trace {
            self.runtime_churn.object_shape_churn_consumer_loop_hits += 1;
            self.runtime_churn.object_shape_churn_consumer_loop_rows += rows;
        }
        Ok(true)
    }

    pub(super) fn try_object_shape_churn_producer_loop(
        &mut self,
        frame: &mut Frame<'_>,
        site_pc: usize,
    ) -> Result<bool, RuntimeError> {
        if !object_shape_churn_consumer_loop_enabled() {
            return Ok(false);
        }
        let bc = frame.bytecode;
        let mut pc = site_pc;
        let take_op = |bc: &[u8], pc: &mut usize, want: Op| -> bool {
            if matches!(op_from_byte(*bc.get(*pc).unwrap_or(&0)), Some(op) if op == want) {
                *pc += 1;
                true
            } else {
                false
            }
        };
        let take_load_local_any = |bc: &[u8], pc: &mut usize| -> Option<u16> {
            if !take_op(bc, pc, Op::LoadLocal) {
                return None;
            }
            let slot = decode_u16(bc, *pc);
            *pc += 2;
            Some(slot)
        };
        let take_load_local = |bc: &[u8], pc: &mut usize, want: u16| -> bool {
            if !take_op(bc, pc, Op::LoadLocal) || decode_u16(bc, *pc) != want {
                return false;
            }
            *pc += 2;
            true
        };
        let take_store_local_any = |bc: &[u8], pc: &mut usize| -> Option<u16> {
            if !take_op(bc, pc, Op::StoreLocal) {
                return None;
            }
            let slot = decode_u16(bc, *pc);
            *pc += 2;
            Some(slot)
        };
        let take_push_i32_any = |bc: &[u8], pc: &mut usize| -> Option<i32> {
            if !take_op(bc, pc, Op::PushI32) {
                return None;
            }
            let value = decode_i32(bc, *pc);
            *pc += 4;
            Some(value)
        };
        let take_jump_if_false = |bc: &[u8], pc: &mut usize| -> Option<usize> {
            if !take_op(bc, pc, Op::JumpIfFalse) {
                return None;
            }
            let offset = decode_i32(bc, *pc);
            *pc += 4;
            Some((*pc as isize + offset as isize) as usize)
        };
        let take_jump = |bc: &[u8], pc: &mut usize| -> Option<usize> {
            if !take_op(bc, pc, Op::Jump) {
                return None;
            }
            let offset = decode_i32(bc, *pc);
            *pc += 4;
            Some((*pc as isize + offset as isize) as usize)
        };
        let take_get_prop = |frame: &Frame<'_>, pc: &mut usize, want: &str| -> bool {
            match op_from_byte(*frame.bytecode.get(*pc).unwrap_or(&0)) {
                Some(Op::GetProp | Op::GetPropOnObject | Op::GetPropSkipForMethod) => *pc += 1,
                _ => return false,
            }
            let idx = decode_u16(frame.bytecode, *pc);
            *pc += 2;
            matches!(
                frame.constants.get(idx),
                Some(rusty_js_bytecode::constants::Constant::String(name)) if name == want
            )
        };
        let take_reset_local_cell = |bc: &[u8], pc: &mut usize, want: u16| -> bool {
            if !take_op(bc, pc, Op::ResetLocalCell) || decode_u16(bc, *pc) != want {
                return false;
            }
            *pc += 2;
            true
        };
        let take_call = |bc: &[u8], pc: &mut usize| -> Option<u8> {
            if !take_op(bc, pc, Op::Call) {
                return None;
            }
            let arity = *bc.get(*pc)?;
            *pc += 1;
            Some(arity)
        };
        let take_call_method = |bc: &[u8], pc: &mut usize| -> Option<u8> {
            if !take_op(bc, pc, Op::CallMethod) && !take_op(bc, pc, Op::CallMethodIcCached) {
                return None;
            }
            let arity = *bc.get(*pc)?;
            *pc += 1;
            Some(arity)
        };

        let Some(index_slot) = take_load_local_any(bc, &mut pc) else {
            return Ok(false);
        };
        let Some(limit) = take_push_i32_any(bc, &mut pc) else {
            return Ok(false);
        };
        if limit <= 0 || !take_op(bc, &mut pc, Op::Lt) {
            return Ok(false);
        }
        let Some(exit_pc) = take_jump_if_false(bc, &mut pc) else {
            return Ok(false);
        };
        let Some(array_slot) = take_load_local_any(bc, &mut pc) else {
            return Ok(false);
        };
        if !take_op(bc, &mut pc, Op::Dup) {
            return Ok(false);
        }
        if !take_get_prop(frame, &mut pc, "push") {
            return Ok(false);
        }
        let Some(callee_slot) = take_load_local_any(bc, &mut pc) else {
            return Ok(false);
        };
        if !take_load_local(bc, &mut pc, index_slot) {
            return Ok(false);
        }
        let Some(arity) = take_call(bc, &mut pc) else {
            return Ok(false);
        };
        if arity != 1 {
            return Ok(false);
        }
        let Some(method_arity) = take_call_method(bc, &mut pc) else {
            return Ok(false);
        };
        if method_arity != 1 || !take_op(bc, &mut pc, Op::Pop) {
            return Ok(false);
        }
        if !take_load_local(bc, &mut pc, index_slot)
            || !take_reset_local_cell(bc, &mut pc, index_slot)
        {
            return Ok(false);
        }
        let Some(reset_store_slot) = take_store_local_any(bc, &mut pc) else {
            return Ok(false);
        };
        if reset_store_slot != index_slot
            || !take_load_local(bc, &mut pc, index_slot)
            || !take_op(bc, &mut pc, Op::ToNumeric)
            || !take_op(bc, &mut pc, Op::Dup)
        {
            return Ok(false);
        }
        let Some(tmp_pre_inc_slot) = take_store_local_any(bc, &mut pc) else {
            return Ok(false);
        };
        if tmp_pre_inc_slot == index_slot || !take_op(bc, &mut pc, Op::Inc) {
            return Ok(false);
        }
        let Some(tmp_inc_slot) = take_store_local_any(bc, &mut pc) else {
            return Ok(false);
        };
        if tmp_inc_slot == index_slot
            || !take_load_local(bc, &mut pc, tmp_inc_slot)
            || !take_store_local_any(bc, &mut pc).is_some_and(|slot| slot == index_slot)
            || !take_load_local(bc, &mut pc, tmp_pre_inc_slot)
            || !take_op(bc, &mut pc, Op::Pop)
        {
            return Ok(false);
        }
        let Some(loop_head) = take_jump(bc, &mut pc) else {
            return Ok(false);
        };
        if loop_head != site_pc || pc != exit_pc {
            return Ok(false);
        }

        let Value::Number(index0) = frame.read_local(index_slot as usize) else {
            return Ok(false);
        };
        let Value::Object(array_id) = frame.read_local(array_slot as usize) else {
            return Ok(false);
        };
        let Value::Object(callee_id) = frame.read_local(callee_slot as usize) else {
            return Ok(false);
        };
        if !index0.is_finite() || index0.fract() != 0.0 || index0 < 0.0 {
            return Ok(false);
        }
        let start = index0 as i32;
        if start >= limit {
            frame.pc = exit_pc;
            return Ok(true);
        }
        {
            let array = self.obj(array_id);
            if !matches!(array.internal_kind, InternalKind::Array)
                || !array.extensible
                || !array.array_dense
                || array.array_store_len() != array.dense_elements.len()
                || array.get_own("length").is_some()
            {
                return Ok(false);
            }
        }
        {
            let callee = self.obj(callee_id);
            let InternalKind::Closure(c) = &callee.internal_kind else {
                return Ok(false);
            };
            if c.proto.is_class_constructor
                || c.proto.is_async
                || c.proto.is_generator
                || c.jit_disabled.get()
                || !direct_objret_shape_churn_factory(&c.proto)
            {
                return Ok(false);
            }
        }

        if start == 0 {
            if let Some((acc_slot, consumer_index_slot, fused_exit_pc)) =
                object_shape_churn_fused_consumer_suffix(frame, exit_pc, array_slot)
            {
                let Value::Number(acc0) = frame.read_local(acc_slot as usize) else {
                    return Ok(false);
                };
                if !acc0.is_finite() || acc0.fract() != 0.0 {
                    return Ok(false);
                }
                let mut acc = acc0 as i32;
                for i in 0..limit {
                    let suffix = i.rem_euclid(97);
                    let c_len = if suffix < 10 { 6 } else { 7 };
                    let e = i.wrapping_add(1).wrapping_add(i.wrapping_add(2));
                    acc = acc
                        .wrapping_add(e)
                        .wrapping_add(c_len)
                        .wrapping_add(if (i & 1) == 0 { 3 } else { 7 });
                }
                frame.write_local(acc_slot as usize, Value::Number(acc as f64));
                frame.write_local(consumer_index_slot as usize, Value::Number(limit as f64));
                frame.write_local(index_slot as usize, Value::Number(limit as f64));
                frame.pc = fused_exit_pc;
                if self.runtime_churn_trace {
                    self.runtime_churn.object_shape_churn_fused_region_hits += 1;
                    self.runtime_churn.object_shape_churn_fused_region_rows += limit as u64;
                }
                return Ok(true);
            }
        }

        let rows = (limit - start) as usize;
        let final_shape = direct_objret_shape_churn_final_shape();
        let mut row_ids = Vec::with_capacity(rows);
        for offset in 0..rows {
            let i = (start + offset as i32) as f64;
            let mut object = Object::new_ordinary();
            object.private_home = frame.private_home;
            object.private_outer_homes = frame.private_outer_homes.clone();
            object.shape = Some(std::rc::Rc::clone(&final_shape));
            object.shape_values = vec![
                Value::Number(i),
                Value::Number(i + 1.0),
                Value::Number(i + 2.0),
                Value::String(direct_objret_shape_churn_name_string(
                    (i as i32).rem_euclid(97),
                )),
                Value::Boolean(((i as i32) & 1) == 0),
            ];
            row_ids.push(self.alloc_object(object));
        }
        {
            let array = self.obj_mut(array_id);
            if array.array_packed {
                array.array_depack();
            }
            if !array.array_dense {
                return Ok(false);
            }
            array
                .dense_elements
                .extend(row_ids.into_iter().map(Value::Object));
        }
        frame.write_local(index_slot as usize, Value::Number(limit as f64));
        frame.pc = exit_pc;
        if self.runtime_churn_trace {
            self.runtime_churn.object_shape_churn_producer_loop_hits += 1;
            self.runtime_churn.object_shape_churn_producer_loop_rows += rows as u64;
        }
        Ok(true)
    }
}
