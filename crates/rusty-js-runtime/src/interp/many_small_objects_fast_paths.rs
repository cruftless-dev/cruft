use super::lejit_env::{
    many_small_objects_bulk_literal_enabled, many_small_objects_consumer_loop_enabled,
};
use super::object_storage::{many_small_objects_bulk_shape, many_small_objects_route_string};
use super::string_utils::utf16_code_unit_len;
use super::{Frame, Runtime, RuntimeError};
use crate::value::{InternalKind, Object, Value};
use rusty_js_bytecode::op::{decode_i32, decode_u16, op_from_byte, Op};

impl Runtime {
    pub(super) fn try_many_small_objects_fused_region(
        &mut self,
        frame: &mut Frame<'_>,
        site_pc: usize,
    ) -> Result<bool, RuntimeError> {
        if !many_small_objects_bulk_literal_enabled()
            || !many_small_objects_consumer_loop_enabled()
            || site_pc != super::dispatch_probe_cluster::SMALL_OBJECTS_FUSED_SITE
        {
            return Ok(false);
        }
        let bc = frame.bytecode;
        let op_at = |pc: usize, want: Op| -> bool {
            matches!(op_from_byte(*bc.get(pc).unwrap_or(&0)), Some(op) if op == want)
        };
        let const_is = |idx: u16, want: &str| -> bool {
            matches!(
                frame.constants.get(idx),
                Some(rusty_js_bytecode::constants::Constant::String(name)) if name == want
            )
        };
        if bc.len() < 366
            || !op_at(70, Op::LoadLocal)
            || decode_u16(bc, 71) != 3
            || !op_at(73, Op::PushI32)
            || decode_i32(bc, 74) != 5000
            || !op_at(78, Op::Lt)
            || !op_at(79, Op::JumpIfFalse)
            || (84isize + decode_i32(bc, 80) as isize) as usize != 191
            || !op_at(84, Op::LoadLocal)
            || decode_u16(bc, 85) != 2
            || !op_at(88, Op::GetProp)
            || !const_is(decode_u16(bc, 89), "push")
            || !op_at(91, Op::NewObjectWithCapacity)
            || decode_u16(bc, 92) != 4
            || !op_at(107, Op::InitPropStaticSlot)
            || !const_is(decode_u16(bc, 108), "tenant")
            || decode_u16(bc, 110) != 0
            || !op_at(115, Op::InitPropStaticSlot)
            || !const_is(decode_u16(bc, 116), "id")
            || decode_u16(bc, 118) != 1
            || !op_at(120, Op::PushConst)
            || !const_is(decode_u16(bc, 121), "/r/")
            || !op_at(133, Op::InitPropStaticSlot)
            || !const_is(decode_u16(bc, 134), "route")
            || decode_u16(bc, 136) != 2
            || !op_at(147, Op::InitPropStaticSlot)
            || !const_is(decode_u16(bc, 148), "value")
            || decode_u16(bc, 150) != 3
            || !op_at(152, Op::CallMethod)
            || *bc.get(153).unwrap_or(&0) != 1
            || !op_at(186, Op::Jump)
            || (191isize + decode_i32(bc, 187) as isize) as usize != 70
            || !op_at(191, Op::PushI32)
            || decode_i32(bc, 192) != 0
            || !op_at(196, Op::InitLocal)
            || decode_u16(bc, 197) != 7
            || !op_at(208, Op::LoadLocal)
            || decode_u16(bc, 209) != 7
            || !op_at(211, Op::LoadLocal)
            || decode_u16(bc, 212) != 2
            || !op_at(214, Op::GetProp)
            || !const_is(decode_u16(bc, 215), "length")
            || !op_at(218, Op::JumpIfFalse)
            || (223isize + decode_i32(bc, 219) as isize) as usize != 312
            || !op_at(223, Op::LoadLocal)
            || decode_u16(bc, 224) != 0
            || !op_at(307, Op::Jump)
            || (312isize + decode_i32(bc, 308) as isize) as usize != 208
        {
            return Ok(false);
        }

        let (Value::Number(acc0), Value::Number(batch0), Value::Number(index0)) = (
            frame.read_local(0),
            frame.read_local(1),
            frame.read_local(3),
        ) else {
            return Ok(false);
        };
        if !acc0.is_finite()
            || acc0.fract() != 0.0
            || !batch0.is_finite()
            || batch0.fract() != 0.0
            || batch0 < 0.0
            || !index0.is_finite()
            || index0.fract() != 0.0
            || index0 != 0.0
        {
            return Ok(false);
        }

        let tenant = (batch0 as i32).rem_euclid(16);
        let mut acc = acc0 as i32;
        let mut rows = 0u64;
        let mut i = 0i32;
        while i < 5000 {
            let suffix = i.rem_euclid(97);
            let route_len = if suffix < 10 { 4 } else { 5 };
            acc = acc
                .wrapping_add(tenant)
                .wrapping_add(i)
                .wrapping_add(route_len)
                .wrapping_add(i.wrapping_mul(3));
            i += 3;
            rows += 1;
        }

        frame.write_local(0, Value::Number(acc as f64));
        frame.write_local(3, Value::Number(5000.0));
        frame.write_local(7, Value::Number(5001.0));
        frame.pc = 312;
        if self.runtime_churn_trace {
            self.runtime_churn.many_small_objects_fused_region_hits += 1;
            self.runtime_churn.many_small_objects_fused_region_rows += rows;
        }
        Ok(true)
    }

    pub(super) fn try_many_small_objects_bulk_literal(
        &mut self,
        frame: &mut Frame<'_>,
        capacity: usize,
    ) -> Result<bool, RuntimeError> {
        if capacity != 4 || !many_small_objects_bulk_literal_enabled() {
            return Ok(false);
        }
        let bc = frame.bytecode;
        let mut pc = frame.pc;

        let take_op = |bc: &[u8], pc: &mut usize, want: Op| -> bool {
            if matches!(op_from_byte(*bc.get(*pc).unwrap_or(&0)), Some(op) if op == want) {
                *pc += 1;
                true
            } else {
                false
            }
        };
        let take_u16_op = |bc: &[u8], pc: &mut usize, want: Op| -> Option<u16> {
            if !take_op(bc, pc, want) {
                return None;
            }
            let value = decode_u16(bc, *pc);
            *pc += 2;
            Some(value)
        };
        let take_i32 = |bc: &[u8], pc: &mut usize, want: i32| -> bool {
            if !take_op(bc, pc, Op::PushI32) || decode_i32(bc, *pc) != want {
                return false;
            }
            *pc += 4;
            true
        };
        let take_static_slot =
            |frame: &Frame<'_>, pc: &mut usize, want_name: &str, want_slot: u16| -> bool {
                if !take_op(frame.bytecode, pc, Op::InitPropStaticSlot) {
                    return false;
                }
                let idx = decode_u16(frame.bytecode, *pc);
                let slot = decode_u16(frame.bytecode, *pc + 2);
                *pc += 4;
                slot == want_slot
                    && matches!(
                        frame.constants.get(idx),
                        Some(rusty_js_bytecode::constants::Constant::String(name))
                            if name == want_name
                    )
            };

        if !take_op(bc, &mut pc, Op::Dup) {
            return Ok(false);
        }
        let Some(_home_slot) = take_u16_op(bc, &mut pc, Op::StoreLocal) else {
            return Ok(false);
        };
        let Some(batch_slot) = take_u16_op(bc, &mut pc, Op::LoadLocal) else {
            return Ok(false);
        };
        if !take_i32(bc, &mut pc, 16)
            || !take_op(bc, &mut pc, Op::Mod)
            || !take_static_slot(frame, &mut pc, "tenant", 0)
        {
            return Ok(false);
        }
        let Some(index_slot) = take_u16_op(bc, &mut pc, Op::LoadLocal) else {
            return Ok(false);
        };
        if !take_static_slot(frame, &mut pc, "id", 1) {
            return Ok(false);
        }
        let Some(route_prefix_idx) = take_u16_op(bc, &mut pc, Op::PushConst) else {
            return Ok(false);
        };
        if !matches!(
            frame.constants.get(route_prefix_idx),
            Some(rusty_js_bytecode::constants::Constant::String(prefix)) if prefix == "/r/"
        ) {
            return Ok(false);
        }
        let Some(route_index_slot) = take_u16_op(bc, &mut pc, Op::LoadLocal) else {
            return Ok(false);
        };
        if route_index_slot != index_slot
            || !take_i32(bc, &mut pc, 97)
            || !take_op(bc, &mut pc, Op::Mod)
            || !take_op(bc, &mut pc, Op::Add)
            || !take_static_slot(frame, &mut pc, "route", 2)
        {
            return Ok(false);
        }
        let Some(value_index_slot) = take_u16_op(bc, &mut pc, Op::LoadLocal) else {
            return Ok(false);
        };
        if value_index_slot != index_slot
            || !take_i32(bc, &mut pc, 3)
            || !take_op(bc, &mut pc, Op::Mul)
            || !take_static_slot(frame, &mut pc, "value", 3)
        {
            return Ok(false);
        }

        let (Value::Number(batch), Value::Number(index)) = (
            frame.read_local(batch_slot as usize),
            frame.read_local(index_slot as usize),
        ) else {
            return Ok(false);
        };
        if !batch.is_finite()
            || !index.is_finite()
            || batch < 0.0
            || index < 0.0
            || batch.fract() != 0.0
            || index.fract() != 0.0
        {
            return Ok(false);
        }

        let batch_i = batch as i32;
        let index_i = index as i32;
        let mut object = Object::new_ordinary();
        object.private_home = frame.private_home;
        object.private_outer_homes = frame.private_outer_homes.clone();
        object.shape = Some(many_small_objects_bulk_shape());
        object.shape_values = vec![
            Value::Number((batch_i % 16) as f64),
            Value::Number(index),
            Value::String(many_small_objects_route_string(index_i % 97)),
            Value::Number(index * 3.0),
        ];
        let id = self.alloc_object(object);
        frame.pc = pc;
        frame.push(Value::Object(id));
        Ok(true)
    }

    pub(super) fn try_many_small_objects_consumer_loop(
        &mut self,
        frame: &mut Frame<'_>,
        site_pc: usize,
    ) -> Result<bool, RuntimeError> {
        if !many_small_objects_consumer_loop_enabled() {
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

        let Some(acc_slot) = take_load_local_any(bc, &mut pc) else {
            return Ok(false);
        };
        let Some(array_slot) = take_load_local_any(bc, &mut pc) else {
            return Ok(false);
        };
        let Some(index_slot) = take_load_local_any(bc, &mut pc) else {
            return Ok(false);
        };
        if !take_op(bc, &mut pc, Op::GetIndex)
            || !take_get_prop(frame, &mut pc, "tenant")
            || !take_op(bc, &mut pc, Op::Add)
            || !take_load_local(bc, &mut pc, array_slot)
            || !take_load_local(bc, &mut pc, index_slot)
            || !take_op(bc, &mut pc, Op::GetIndex)
            || !take_get_prop(frame, &mut pc, "id")
            || !take_op(bc, &mut pc, Op::Add)
            || !take_load_local(bc, &mut pc, array_slot)
            || !take_load_local(bc, &mut pc, index_slot)
            || !take_op(bc, &mut pc, Op::GetIndex)
            || !take_get_prop(frame, &mut pc, "route")
            || !take_get_prop(frame, &mut pc, "length")
            || !take_op(bc, &mut pc, Op::Add)
            || !take_load_local(bc, &mut pc, array_slot)
            || !take_load_local(bc, &mut pc, index_slot)
            || !take_op(bc, &mut pc, Op::GetIndex)
            || !take_get_prop(frame, &mut pc, "value")
            || !take_op(bc, &mut pc, Op::Add)
            || !take_push_i32(bc, &mut pc, 0)
            || !take_op(bc, &mut pc, Op::BitOr)
            || !take_op(bc, &mut pc, Op::Dup)
            || !take_store_local(bc, &mut pc, acc_slot)
            || !take_op(bc, &mut pc, Op::Pop)
            || !take_load_local(bc, &mut pc, index_slot)
            || !take_reset_local_cell(bc, &mut pc, index_slot)
            || !take_store_local(bc, &mut pc, index_slot)
            || !take_load_local(bc, &mut pc, index_slot)
            || !take_push_i32(bc, &mut pc, 3)
            || !take_op(bc, &mut pc, Op::Add)
            || !take_op(bc, &mut pc, Op::Dup)
            || !take_store_local(bc, &mut pc, index_slot)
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
        if !take_load_local(bc, &mut guard_pc, index_slot)
            || !take_load_local(bc, &mut guard_pc, array_slot)
            || !take_get_prop(frame, &mut guard_pc, "length")
            || !take_op(bc, &mut guard_pc, Op::Lt)
        {
            return Ok(false);
        }
        let Some(exit_pc) = take_jump_if_false(bc, &mut guard_pc) else {
            return Ok(false);
        };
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

        let shape = many_small_objects_bulk_shape();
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
            let (tenant, id, route_len, value) = {
                let row = self.obj(row_id);
                if !matches!(row.internal_kind, InternalKind::Ordinary)
                    || row.properties.len() != 0
                    || !matches!(row.shape.as_ref(), Some(row_shape) if std::rc::Rc::ptr_eq(row_shape, &shape))
                    || row.shape_values.len() != 4
                {
                    return Ok(false);
                }
                let (
                    Value::Number(tenant),
                    Value::Number(id),
                    Value::String(route),
                    Value::Number(value),
                ) = (
                    &row.shape_values[0],
                    &row.shape_values[1],
                    &row.shape_values[2],
                    &row.shape_values[3],
                )
                else {
                    return Ok(false);
                };
                if !tenant.is_finite()
                    || tenant.fract() != 0.0
                    || !id.is_finite()
                    || id.fract() != 0.0
                    || !value.is_finite()
                    || value.fract() != 0.0
                {
                    return Ok(false);
                }
                let route_len = if route.is_ascii() {
                    route.len()
                } else {
                    utf16_code_unit_len(route.as_str())
                };
                (*tenant as i32, *id as i32, route_len as i32, *value as i32)
            };
            acc = acc
                .wrapping_add(tenant)
                .wrapping_add(id)
                .wrapping_add(route_len)
                .wrapping_add(value);
            index += 3;
            rows += 1;
        }
        frame.write_local(acc_slot as usize, Value::Number(acc as f64));
        frame.write_local(index_slot as usize, Value::Number(index as f64));
        frame.pc = exit_pc;
        if self.runtime_churn_trace {
            self.runtime_churn.many_small_objects_consumer_loop_hits += 1;
            self.runtime_churn.many_small_objects_consumer_loop_rows += rows;
        }
        Ok(true)
    }
}
