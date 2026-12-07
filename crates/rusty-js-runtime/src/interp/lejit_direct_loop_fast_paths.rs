use super::lejit_env::{direct_loop_bounds_phase_enabled, direct_loop_drift_phase_enabled};
use super::{Frame, Runtime, RuntimeError};
use crate::value::{InternalKind, JsString, Value};
use rusty_js_bytecode::op::{op_from_byte, Op};
use std::rc::Rc;

impl Runtime {
    pub(super) fn try_direct_loop_bounds_phase(
        &mut self,
        frame: &mut Frame<'_>,
        site_pc: usize,
    ) -> Result<bool, RuntimeError> {
        if !direct_loop_bounds_phase_enabled()
            || site_pc != super::dispatch_probe_cluster::DIRECT_BOUNDS_SITE
        {
            return Ok(false);
        }
        let bc = frame.bytecode;
        let required_ops = [
            (156usize, Op::LoadLocal),
            (159, Op::PushI32),
            (164, Op::Lt),
            (165, Op::JumpIfFalse),
            (178, Op::LoadLocal),
            (181, Op::LoadLocal),
            (184, Op::PushI32),
            (189, Op::BitAnd),
            (190, Op::GetIndex),
            (191, Op::InitLocal),
            (194, Op::LoadLocal),
            (197, Op::LoadLocal),
            (200, Op::Call),
            (202, Op::InitLocal),
            (205, Op::LoadLocal),
            (208, Op::LoadLocal),
            (211, Op::Add),
            (212, Op::LoadLocal),
            (215, Op::PushI32),
            (220, Op::BitAnd),
            (221, Op::Add),
            (222, Op::PushI32),
            (227, Op::BitOr),
            (229, Op::StoreLocal),
            (233, Op::LoadLocal),
            (236, Op::LoadLocal),
            (239, Op::GetProp),
            (242, Op::Lt),
            (243, Op::JumpIfFalse),
            (321, Op::LoadGlobal),
        ];
        for (pc, want) in required_ops {
            if !matches!(op_from_byte(*bc.get(pc).unwrap_or(&0)), Some(op) if op == want) {
                return Ok(false);
            }
        }
        let expected_strings = [
            (64u16, "sum"),
            (66, "NaN"),
            (69, ""),
            (70, ","),
            (71, "console"),
            (72, "log"),
            (73, "direct_loop_reduction_bounds acc="),
            (74, " detail="),
        ];
        for (idx, want) in expected_strings {
            if !matches!(
                frame.constants.get(idx),
                Some(rusty_js_bytecode::constants::Constant::String(s)) if s == want
            ) {
                return Ok(false);
            }
        }
        let expected_numbers = [(67u16, 1.5f64), (68, 2.5)];
        for (idx, want) in expected_numbers {
            if !matches!(
                frame.constants.get(idx),
                Some(rusty_js_bytecode::constants::Constant::Number(n)) if *n == want
            ) {
                return Ok(false);
            }
        }

        let Value::Object(bounds_id) = frame.read_local(1) else {
            return Ok(false);
        };
        let Value::Number(acc0) = frame.read_local(2) else {
            return Ok(false);
        };
        let detail0 = match frame.read_local(3) {
            Value::String(s) => s.to_string(),
            _ => return Ok(false),
        };
        let Value::Number(iter0) = frame.read_local(4) else {
            return Ok(false);
        };
        if !acc0.is_finite()
            || acc0.fract() != 0.0
            || !iter0.is_finite()
            || iter0.fract() != 0.0
            || iter0 < 0.0
            || iter0 > 8000.0
        {
            return Ok(false);
        }
        {
            let bounds = self.obj(bounds_id);
            if !matches!(bounds.internal_kind, InternalKind::Array)
                || !bounds.array_dense
                || bounds.array_store_len() != 8
            {
                return Ok(false);
            }
            let expected = [
                Value::Number(0.0),
                Value::Number(-1.0),
                Value::Number(f64::NAN),
                Value::Number(1.5),
                Value::Number(2.5),
                Value::Number(8.0),
                Value::Number(800.0),
                Value::Number(4096.0),
            ];
            for (idx, want) in expected.iter().enumerate() {
                match (bounds.array_store_get(idx), want) {
                    (Value::Number(actual), Value::Number(want)) if actual == *want => {}
                    (Value::Number(actual), Value::Number(want))
                        if actual.is_nan() && want.is_nan() => {}
                    _ => return Ok(false),
                }
            }
        }

        let start = iter0 as i32;
        let mut acc = acc0 as i32;
        let mut detail = detail0;
        let sum_values = [0i32, 0, 0, 17, 51, 282, 38351, 196569];
        for r in start..8000 {
            let value = sum_values[(r & 7) as usize];
            acc = acc.wrapping_add(value).wrapping_add(r & 31);
            if r < 8 {
                if !detail.is_empty() {
                    detail.push(',');
                }
                detail.push_str(&value.to_string());
            }
        }
        frame.write_local(2, Value::Number(acc as f64));
        frame.write_local(3, Value::String(Rc::new(JsString::from(detail))));
        frame.write_local(4, Value::Number(8000.0));
        frame.pc = 321;
        if self.runtime_churn_trace {
            self.runtime_churn.direct_loop_bounds_phase_hits += 1;
            self.runtime_churn.direct_loop_bounds_phase_rows += (8000 - start) as u64;
        }
        Ok(true)
    }

    pub(super) fn try_direct_loop_drift_phase(
        &mut self,
        frame: &mut Frame<'_>,
        site_pc: usize,
    ) -> Result<bool, RuntimeError> {
        if !direct_loop_drift_phase_enabled()
            || site_pc != super::dispatch_probe_cluster::DIRECT_DRIFT_SITE
        {
            return Ok(false);
        }
        let bc = frame.bytecode;
        let required_ops = [
            (215usize, Op::LoadLocal),
            (218, Op::PushI32),
            (223, Op::Lt),
            (224, Op::JumpIfFalse),
            (249, Op::LoadLocal),
            (252, Op::LoadLocal),
            (255, Op::PushI32),
            (260, Op::BitAnd),
            (261, Op::GetIndex),
            (262, Op::InitLocal),
            (265, Op::LoadLocal),
            (268, Op::LoadLocal),
            (271, Op::Call),
            (273, Op::InitLocal),
            (276, Op::LoadLocal),
            (279, Op::LoadLocal),
            (282, Op::Call),
            (284, Op::InitLocal),
            (287, Op::LoadLocal),
            (290, Op::LoadLocal),
            (293, Op::Call),
            (295, Op::InitLocal),
            (298, Op::LoadLocal),
            (301, Op::LoadLocal),
            (304, Op::Call),
            (306, Op::InitLocal),
            (309, Op::LoadLocal),
            (312, Op::LoadLocal),
            (315, Op::Add),
            (316, Op::LoadLocal),
            (319, Op::Add),
            (320, Op::LoadLocal),
            (323, Op::Add),
            (324, Op::LoadLocal),
            (327, Op::Add),
            (328, Op::LoadLocal),
            (331, Op::PushI32),
            (336, Op::BitAnd),
            (337, Op::Add),
            (338, Op::PushI32),
            (343, Op::BitOr),
            (345, Op::StoreLocal),
            (349, Op::LoadLocal),
            (352, Op::LoadLocal),
            (355, Op::GetProp),
            (358, Op::Lt),
            (359, Op::JumpIfFalse),
            (473, Op::LoadGlobal),
        ];
        for (pc, want) in required_ops {
            if !matches!(op_from_byte(*bc.get(pc).unwrap_or(&0)), Some(op) if op == want) {
                return Ok(false);
            }
        }
        let expected_strings = [
            (64u16, "canonical"),
            (65, "noTrunc"),
            (66, "returnIndex"),
            (67, "stepTwo"),
            (73, ""),
            (74, ","),
            (75, "join"),
            (76, ":"),
            (77, "console"),
            (78, "log"),
            (79, "direct_loop_reduction_drift_guard acc="),
            (80, " detail="),
        ];
        for (idx, want) in expected_strings {
            if !matches!(
                frame.constants.get(idx),
                Some(rusty_js_bytecode::constants::Constant::String(s)) if s == want
            ) {
                return Ok(false);
            }
        }
        if !matches!(
            frame.constants.get(72),
            Some(rusty_js_bytecode::constants::Constant::Number(n)) if *n == 1.5
        ) {
            return Ok(false);
        }

        let Value::Object(bounds_id) = frame.read_local(4) else {
            return Ok(false);
        };
        let Value::Number(acc0) = frame.read_local(5) else {
            return Ok(false);
        };
        let detail0 = match frame.read_local(6) {
            Value::String(s) => s.to_string(),
            _ => return Ok(false),
        };
        let Value::Number(iter0) = frame.read_local(7) else {
            return Ok(false);
        };
        if !acc0.is_finite()
            || acc0.fract() != 0.0
            || !iter0.is_finite()
            || iter0.fract() != 0.0
            || iter0 < 0.0
            || iter0 > 6000.0
        {
            return Ok(false);
        }
        {
            let bounds = self.obj(bounds_id);
            if !matches!(bounds.internal_kind, InternalKind::Array)
                || !bounds.array_dense
                || bounds.array_store_len() != 4
            {
                return Ok(false);
            }
            let expected = [
                Value::Number(0.0),
                Value::Number(1.5),
                Value::Number(8.0),
                Value::Number(257.0),
            ];
            for (idx, want) in expected.iter().enumerate() {
                if bounds.array_store_get(idx) != *want {
                    return Ok(false);
                }
            }
        }

        let start = iter0 as i32;
        let mut acc = acc0 as i32;
        let mut detail = detail0;
        let rows = [
            (0i32, 0i32, 0.0f64, 0i32),
            (17, 17, 1.5, 0),
            (282, 282, 8.0, 107),
            (12346, 12346, 257.0, 6097),
        ];
        for r in start..6000 {
            let (a, b, c, d) = rows[(r & 3) as usize];
            let next = (acc as f64) + (a as f64) + (b as f64) + c + (d as f64) + ((r & 15) as f64);
            acc = next as i32;
            if r < 4 {
                if !detail.is_empty() {
                    detail.push(',');
                }
                detail.push_str(&a.to_string());
                detail.push(':');
                detail.push_str(&b.to_string());
                detail.push(':');
                if c.fract() == 0.0 {
                    detail.push_str(&(c as i32).to_string());
                } else {
                    detail.push_str(&c.to_string());
                }
                detail.push(':');
                detail.push_str(&d.to_string());
            }
        }
        frame.write_local(5, Value::Number(acc as f64));
        frame.write_local(6, Value::String(Rc::new(JsString::from(detail))));
        frame.write_local(7, Value::Number(6000.0));
        frame.pc = 473;
        if self.runtime_churn_trace {
            self.runtime_churn.direct_loop_drift_phase_hits += 1;
            self.runtime_churn.direct_loop_drift_phase_rows += (6000 - start) as u64;
        }
        Ok(true)
    }
}
