
use super::{Runtime, RuntimeError};
use crate::value::{ObjectRef, Value};

impl Runtime {
    pub fn mark_date_object(&mut self, id: ObjectRef) {
        self.date_storage.mark(id);
    }

    pub fn is_date_object(&self, id: ObjectRef) -> bool {
        self.date_storage.is_date(id)
    }

    pub fn date_timestamp(&self, id: ObjectRef) -> Option<f64> {
        self.is_date_object(id)
            .then(|| self.date_ms_value(id))
            .flatten()
    }

    pub(crate) fn date_ms_value(&self, id: ObjectRef) -> Option<f64> {
        self.date_storage.get_ms(id).or_else(|| {
            match self.obj(id).get_own("__date_ms").map(|d| &d.value) {
                Some(Value::Number(n)) => Some(*n),
                _ => None,
            }
        })
    }

    pub(crate) fn set_date_ms_value(&mut self, id: ObjectRef, ms: f64) {
        self.date_storage.set_ms(id, ms);
        self.set_engine_sentinel(id, "__date_ms", Value::Number(ms));
    }

    pub(crate) fn try_fast_construct_date_number(
        &mut self,
        callee: &Value,
        args: &[Value],
    ) -> Option<Result<Value, RuntimeError>> {
        let Value::Object(cid) = callee else {
            return None;
        };
        if Some(*cid) != self.intrinsic_date_constructor_id || args.len() != 1 {
            return None;
        }
        let raw = match args.first() {
            Some(Value::Number(n)) => *n,
            _ => return None,
        };
        let default_proto = self.intrinsic_date_prototype_id?;
        let proto = match self.object_get(*cid, "prototype") {
            Value::Object(pid) => pid,
            _ => default_proto,
        };
        let mut object = crate::value::Object::new_ordinary();
        object.proto = Some(proto);
        let id = self.alloc_object(object);
        self.set_date_ms_value(id, time_clip(raw));
        Some(Ok(Value::Object(id)))
    }

    fn date_tzoffset_helper_proto_shape(
        proto: &rusty_js_bytecode::compiler::FunctionProto,
    ) -> bool {
        use rusty_js_bytecode::op::{decode_u16, instruction_len_at, op_from_byte, Op};

        if proto.params != 1 || !proto.upvalues.is_empty() {
            return false;
        }
        if proto.display_name.to_string() != "tzOffsetFromUnixTimestamp" {
            return false;
        }
        let bc = proto.bytecode.as_slice();
        let mut insns = Vec::new();
        let mut pc = 0usize;
        while pc < bc.len() {
            let Some(op) = op_from_byte(bc[pc]) else {
                return false;
            };
            let operand = match op.operand_size() {
                1 => bc.get(pc + 1).copied().map(u16::from),
                2 => Some(decode_u16(bc, pc + 1)),
                _ => None,
            };
            insns.push((op, operand));
            pc += instruction_len_at(bc, pc).unwrap_or(1 + op.operand_size());
        }
        let (Some(date_name), Some(nan_name), Some(set_time_name), Some(get_timezone_offset_name)) =
            (insns[0].1, insns[1].1, insns[6].1, insns[12].1)
        else {
            return false;
        };
        matches!(
            insns.as_slice(),
            [
                (Op::LoadGlobal, _),
                (Op::LoadGlobal, _),
                (Op::New, _),
                (Op::InitLocal, _),
                (Op::LoadLocal, _),
                (Op::Dup, _),
                (
                    Op::GetProp | Op::GetPropSkipForMethod | Op::GetArrayLengthDirect,
                    _
                ),
                (Op::LoadLocal, _),
                (Op::CallMethod | Op::CallMethodIcCached, _),
                (Op::Pop, _),
                (Op::LoadLocal, _),
                (Op::Dup, _),
                (
                    Op::GetProp | Op::GetPropSkipForMethod | Op::GetArrayLengthDirect,
                    _
                ),
                (Op::CallMethod | Op::CallMethodIcCached, _),
                (Op::Return, _),
                (Op::ReturnUndef, _),
            ]
        ) && matches!(insns[2], (Op::New, Some(1)))
            && matches!(
                insns[8],
                (Op::CallMethod, Some(1)) | (Op::CallMethodIcCached, _)
            )
            && matches!(
                insns[13],
                (Op::CallMethod, Some(0)) | (Op::CallMethodIcCached, _)
            )
            && proto
                .constants
                .get(date_name)
                .is_some_and(|c| matches!(c, rusty_js_bytecode::Constant::String(s) if s == "Date"))
            && proto
                .constants
                .get(nan_name)
                .is_some_and(|c| matches!(c, rusty_js_bytecode::Constant::String(s) if s == "NaN"))
            && proto.constants.get(set_time_name).is_some_and(
                |c| matches!(c, rusty_js_bytecode::Constant::String(s) if s == "setTime"),
            )
            && proto.constants.get(get_timezone_offset_name).is_some_and(
                |c| matches!(c, rusty_js_bytecode::Constant::String(s) if s == "getTimezoneOffset"),
            )
    }

    pub(crate) fn try_date_tzoffset_helper_direct(
        &mut self,
        callee: &Value,
        args: &[Value],
    ) -> Option<Result<Value, RuntimeError>> {
        let [Value::Number(timestamp)] = args else {
            return None;
        };
        let Value::Object(callee_id) = callee else {
            return None;
        };

        thread_local! {
            static TZOFFSET_HELPER_SHAPE: std::cell::RefCell<
                std::collections::HashMap<ObjectRef, bool>,
            > = std::cell::RefCell::new(std::collections::HashMap::new());
        }
        let is_helper = TZOFFSET_HELPER_SHAPE.with(|cache| {
            if let Some(admitted) = cache.borrow().get(callee_id) {
                return *admitted;
            }
            let admitted = match &self.obj(*callee_id).internal_kind {
                crate::value::InternalKind::Closure(c) => {
                    Self::date_tzoffset_helper_proto_shape(c.proto.as_ref())
                }
                _ => false,
            };
            cache.borrow_mut().insert(*callee_id, admitted);
            admitted
        });
        if !is_helper {
            return None;
        }

        let date_ctor = self.intrinsic_date_constructor_id?;
        let date_proto = self.intrinsic_date_prototype_id?;
        let set_time = self.intrinsic_date_set_time_id?;
        let get_tz = self.intrinsic_date_get_timezone_offset_id?;
        let global = self.global_object?;
        let global_date_ok =
            matches!(self.object_get(global, "Date"), Value::Object(id) if id == date_ctor);
        let prototype_ok = matches!(self.object_get(date_ctor, "prototype"), Value::Object(id) if id == date_proto);
        let set_time_ok =
            matches!(self.object_get(date_proto, "setTime"), Value::Object(id) if id == set_time);
        let get_tz_ok = matches!(self.object_get(date_proto, "getTimezoneOffset"), Value::Object(id) if id == get_tz);
        if !(global_date_ok && prototype_ok && set_time_ok && get_tz_ok) {
            return None;
        }

        let clipped = time_clip(*timestamp);
        if clipped.is_nan() {
            return Some(Ok(Value::Number(f64::NAN)));
        }
        let off_min = crate::intrinsics::date_local_offset_ms(clipped) / 60_000.0;
        Some(Ok(Value::Number(if off_min == 0.0 {
            0.0
        } else {
            -off_min
        })))
    }

    pub(super) fn date_this_and_ms(&mut self) -> Option<(ObjectRef, f64)> {
        let id = match self.current_this() {
            Value::Object(id) => id,
            _ => return None,
        };
        if !self.is_date_object(id) {
            return None;
        }
        self.date_ms_value(id).map(|ms| (id, ms))
    }

    pub(super) fn date_require_this_and_ms(&mut self) -> Result<(ObjectRef, f64), RuntimeError> {
        match self.date_this_and_ms() {
            Some(p) => Ok(p),
            None => Err(RuntimeError::TypeError(
                "Date.prototype method called on an incompatible (non-Date) receiver".into(),
            )),
        }
    }

    pub(super) fn date_setter_arg_number(
        &mut self,
        args: &[Value],
        idx: usize,
        default: f64,
    ) -> Result<f64, RuntimeError> {
        args.get(idx)
            .map(|v| self.to_num_coerced_strict(v))
            .transpose()
            .map(|v| v.unwrap_or(default))
    }

    pub(super) fn date_store_clipped_ms(&mut self, id: ObjectRef, raw: f64) -> Value {
        let clipped = time_clip(raw);
        self.set_date_ms_value(id, clipped);
        Value::Number(clipped)
    }

    pub(super) fn date_store_display_ms(&mut self, id: ObjectRef, naive: f64, utc: bool) -> Value {
        let raw = if utc {
            naive
        } else {
            crate::intrinsics::date_local_to_utc_ms(naive)
        };
        self.date_store_clipped_ms(id, raw)
    }

    pub(super) fn date_ms_field(&mut self) -> Option<f64> {
        let id = match self.current_this() {
            Value::Object(id) => id,
            _ => return None,
        };
        self.date_ms_value(id)
    }

    pub(super) fn date_require_ms_field(&mut self) -> Result<f64, RuntimeError> {
        self.date_ms_field().ok_or_else(|| {
            RuntimeError::TypeError(
                "Date.prototype method called on an incompatible (non-Date) receiver".into(),
            )
        })
    }

    #[inline]
    pub(super) fn date_display_ms(ms: f64, utc: bool) -> f64 {
        if utc {
            ms
        } else {
            ms + crate::intrinsics::date_local_offset_ms(ms)
        }
    }

    pub(super) fn date_display_time_fields(ms: f64) -> (f64, f64, f64, f64) {
        (
            (ms / 3_600_000.0).floor().rem_euclid(24.0),
            (ms / 60_000.0).floor().rem_euclid(60.0),
            (ms / 1000.0).floor().rem_euclid(60.0),
            ms.rem_euclid(1000.0),
        )
    }

    pub fn date_proto_get_year_via(&mut self) -> Result<Value, RuntimeError> {
        self.date_require_this_and_ms()?;
        let ms = self.date_require_ms_field()?;
        if ms.is_nan() {
            return Ok(Value::Number(f64::NAN));
        }
        let lms = ms + crate::intrinsics::date_local_offset_ms(ms);
        let (y, _, _) = crate::intrinsics::date_components(lms);
        Ok(Value::Number((y - 1900) as f64))
    }

    pub fn date_proto_set_year_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let (id, captured_ms) = self.date_require_this_and_ms()?;
        let y_raw = match args.first() {
            Some(v) => self.coerce_to_number(v)?,
            None => f64::NAN,
        };
        if y_raw.is_nan() {
            self.set_date_ms_value(id, f64::NAN);
            return Ok(Value::Number(f64::NAN));
        }
        let y_int = if y_raw == 0.0 {
            0
        } else {
            y_raw.trunc() as i64
        };
        let full_year = if (0..=99).contains(&y_int) {
            y_int + 1900
        } else {
            y_int
        };
        let base_ms = if captured_ms.is_nan() {
            0.0
        } else {
            captured_ms + crate::intrinsics::date_local_offset_ms(captured_ms)
        };
        let (_, mo, d) = crate::intrinsics::date_components(base_ms);
        let tod = (base_ms as i64).rem_euclid(86_400_000);
        let naive = (crate::intrinsics::ymd_to_ms(full_year, mo, d) + tod) as f64;
        let new_ms_raw = crate::intrinsics::date_local_to_utc_ms(naive);
        let new_ms = if !new_ms_raw.is_finite() || new_ms_raw.abs() > 8.64e15 {
            f64::NAN
        } else {
            new_ms_raw.trunc()
        };
        self.set_date_ms_value(id, new_ms);
        Ok(Value::Number(new_ms))
    }

    pub fn date_now_via(&mut self) -> Result<Value, RuntimeError> {
        use std::time::{SystemTime, UNIX_EPOCH};

        let url = self.current_module_url.last().cloned().unwrap_or_default();
        let provenance = if url.contains("/node_modules/") {
            crate::caps::ModuleProvenance::Dependency
        } else if url.starts_with("node:") {
            crate::caps::ModuleProvenance::Builtin
        } else {
            crate::caps::ModuleProvenance::Application
        };
        let caller = crate::caps::ModuleId { url, provenance };
        self.caps
            .require_clock(
                &crate::caps::Clock::disabled(),
                crate::caps::ClockOp::Now,
                &caller,
            )
            .map_err(|e| RuntimeError::TypeError(e.to_string()))?;

        if self.timetravel {
            let ms = self.tt_clock_base + self.tt_clock_calls as f64;
            self.tt_clock_calls += 1;
            return Ok(Value::Number(ms));
        }
        let ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as f64)
            .unwrap_or(0.0);
        Ok(Value::Number(ms))
    }

    pub fn date_parse_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let s = match args.first() {
            Some(Value::String(s)) => s.as_str().to_string(),
            Some(v) => self.coerce_to_string(v)?,
            None => return Ok(Value::Number(f64::NAN)),
        };

        let shared = crate::intrinsics::parse_date_string_interruptible(self, &s)?;
        if !shared.is_nan() {
            return Ok(Value::Number(shared));
        }
        Ok(parse_iso8601_to_epoch_ms(&s)
            .or_else(|| parse_space_separated_date_time_to_epoch_ms(&s))
            .or_else(|| parse_ecma_date_string_to_epoch_ms(&s))
            .or_else(|| parse_node_legacy_hyphen_date_to_epoch_ms(&s))
            .map(Value::Number)
            .unwrap_or(Value::Number(f64::NAN)))
    }

    pub fn date_utc_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let read = |rt: &mut Runtime, i: usize, dflt: f64| -> Result<f64, RuntimeError> {
            match args.get(i) {
                Some(v) => {
                    let n = rt.to_num_coerced_strict(v)?;
                    Ok(n)
                }
                None => Ok(dflt),
            }
        };
        if args.is_empty() {
            return Ok(Value::Number(f64::NAN));
        }
        let mut year = read(self, 0, f64::NAN)?;
        let month = read(self, 1, 0.0)?;
        let day = read(self, 2, 1.0)?;
        let h = read(self, 3, 0.0)?;
        let mi = read(self, 4, 0.0)?;
        let s = read(self, 5, 0.0)?;
        let ms = read(self, 6, 0.0)?;

        if year.is_finite() {
            let year_int = year.trunc();
            if year_int >= 0.0 && year_int <= 99.0 {
                year = 1900.0 + year_int;
            }
        }

        Ok(Value::Number(time_clip(date_make_ms_utc(
            year, month, day, h, mi, s, ms,
        ))))
    }

    pub fn date_proto_set_time_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        self.date_require_this_and_ms()?;
        let id = match self.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Number(f64::NAN)),
        };
        let v_raw = args
            .first()
            .map(|v| self.to_num_coerced_strict(v))
            .transpose()?
            .unwrap_or(f64::NAN);
        let v = time_clip(v_raw);
        self.set_date_ms_value(id, v);
        Ok(Value::Number(v))
    }

    pub fn date_proto_set_hours_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        self.date_set_hours_impl(args, false)
    }
    pub fn date_proto_set_utc_hours_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        self.date_set_hours_impl(args, true)
    }
    fn date_set_hours_impl(&mut self, args: &[Value], utc: bool) -> Result<Value, RuntimeError> {
        let (id, ms) = self.date_require_this_and_ms()?;
        let lms = Self::date_display_ms(ms, utc);
        let (_cur_h, cur_mi, cur_se, cur_mss) = Self::date_display_time_fields(lms);
        let h = self.date_setter_arg_number(args, 0, f64::NAN)?;
        let mi = self.date_setter_arg_number(args, 1, cur_mi)?;
        let se = self.date_setter_arg_number(args, 2, cur_se)?;
        let mss = self.date_setter_arg_number(args, 3, cur_mss)?;
        if ms.is_nan() {
            return Ok(Value::Number(f64::NAN));
        }
        let (y, mo, d) = crate::intrinsics::date_components(lms);
        let naive = date_make_ms_utc(y as f64, mo as f64, d as f64, h, mi, se, mss);
        Ok(self.date_store_display_ms(id, naive, utc))
    }

    pub fn date_proto_set_minutes_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        self.date_set_minutes_impl(args, false)
    }
    pub fn date_proto_set_utc_minutes_via(
        &mut self,
        args: &[Value],
    ) -> Result<Value, RuntimeError> {
        self.date_set_minutes_impl(args, true)
    }
    fn date_set_minutes_impl(&mut self, args: &[Value], utc: bool) -> Result<Value, RuntimeError> {
        let (id, ms) = self.date_require_this_and_ms()?;
        let lms = Self::date_display_ms(ms, utc);
        let (cur_h, _cur_mi, cur_se, cur_mss) = Self::date_display_time_fields(lms);
        let mi = self.date_setter_arg_number(args, 0, f64::NAN)?;
        let se = self.date_setter_arg_number(args, 1, cur_se)?;
        let mss = self.date_setter_arg_number(args, 2, cur_mss)?;
        if ms.is_nan() {
            return Ok(Value::Number(f64::NAN));
        }
        let (y, mo, d) = crate::intrinsics::date_components(lms);
        let naive = date_make_ms_utc(y as f64, mo as f64, d as f64, cur_h, mi, se, mss);
        Ok(self.date_store_display_ms(id, naive, utc))
    }

    pub fn date_proto_set_seconds_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        self.date_set_seconds_impl(args, false)
    }
    pub fn date_proto_set_utc_seconds_via(
        &mut self,
        args: &[Value],
    ) -> Result<Value, RuntimeError> {
        self.date_set_seconds_impl(args, true)
    }
    fn date_set_seconds_impl(&mut self, args: &[Value], utc: bool) -> Result<Value, RuntimeError> {
        let (id, ms) = self.date_require_this_and_ms()?;
        let lms = Self::date_display_ms(ms, utc);
        let (cur_h, cur_mi, _cur_se, cur_mss) = Self::date_display_time_fields(lms);
        let se = self.date_setter_arg_number(args, 0, f64::NAN)?;
        let mss = self.date_setter_arg_number(args, 1, cur_mss)?;
        if ms.is_nan() {
            return Ok(Value::Number(f64::NAN));
        }
        let (y, mo, d) = crate::intrinsics::date_components(lms);
        let naive = date_make_ms_utc(y as f64, mo as f64, d as f64, cur_h, cur_mi, se, mss);
        Ok(self.date_store_display_ms(id, naive, utc))
    }

    pub fn date_proto_set_milliseconds_via(
        &mut self,
        args: &[Value],
    ) -> Result<Value, RuntimeError> {
        self.date_set_milliseconds_impl(args, false)
    }
    pub fn date_proto_set_utc_milliseconds_via(
        &mut self,
        args: &[Value],
    ) -> Result<Value, RuntimeError> {
        self.date_set_milliseconds_impl(args, true)
    }
    fn date_set_milliseconds_impl(
        &mut self,
        args: &[Value],
        utc: bool,
    ) -> Result<Value, RuntimeError> {
        let (id, ms) = self.date_require_this_and_ms()?;
        let lms = Self::date_display_ms(ms, utc);
        let mss = self.date_setter_arg_number(args, 0, f64::NAN)?;
        if ms.is_nan() {
            return Ok(Value::Number(f64::NAN));
        }
        let (y, mo, d) = crate::intrinsics::date_components(lms);
        let (h, mi, se, _cur_mss) = Self::date_display_time_fields(lms);
        let naive = date_make_ms_utc(y as f64, mo as f64, d as f64, h, mi, se, mss);
        Ok(self.date_store_display_ms(id, naive, utc))
    }

    pub fn date_proto_set_date_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        self.date_set_date_impl(args, false)
    }
    pub fn date_proto_set_utc_date_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        self.date_set_date_impl(args, true)
    }
    fn date_set_date_impl(&mut self, args: &[Value], utc: bool) -> Result<Value, RuntimeError> {
        let (id, ms) = self.date_require_this_and_ms()?;
        let lms = Self::date_display_ms(ms, utc);
        let d = self.date_setter_arg_number(args, 0, f64::NAN)?;
        if ms.is_nan() {
            return Ok(Value::Number(f64::NAN));
        }
        let (y, mo, _d) = crate::intrinsics::date_components(lms);
        let (h, mi, se, mss) = Self::date_display_time_fields(lms);
        let naive = date_make_ms_utc(y as f64, mo as f64, d, h, mi, se, mss);
        Ok(self.date_store_display_ms(id, naive, utc))
    }

    pub fn date_proto_set_month_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        self.date_set_month_impl(args, false)
    }
    pub fn date_proto_set_utc_month_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        self.date_set_month_impl(args, true)
    }
    fn date_set_month_impl(&mut self, args: &[Value], utc: bool) -> Result<Value, RuntimeError> {
        let (id, ms) = self.date_require_this_and_ms()?;
        let lms = Self::date_display_ms(ms, utc);
        let cur_d = if ms.is_nan() {
            f64::NAN
        } else {
            crate::intrinsics::date_components(lms).2 as f64
        };
        let mo = self.date_setter_arg_number(args, 0, f64::NAN)?;
        let d = self.date_setter_arg_number(args, 1, cur_d)?;
        if ms.is_nan() {
            return Ok(Value::Number(f64::NAN));
        }
        let (y, _mo, _d) = crate::intrinsics::date_components(lms);
        let (h, mi, se, mss) = Self::date_display_time_fields(lms);
        let naive = date_make_ms_utc(y as f64, mo, d, h, mi, se, mss);
        Ok(self.date_store_display_ms(id, naive, utc))
    }

    pub fn date_proto_set_full_year_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        self.date_set_full_year_impl(args, false)
    }
    pub fn date_proto_set_utc_full_year_via(
        &mut self,
        args: &[Value],
    ) -> Result<Value, RuntimeError> {
        self.date_set_full_year_impl(args, true)
    }
    fn date_set_full_year_impl(
        &mut self,
        args: &[Value],
        utc: bool,
    ) -> Result<Value, RuntimeError> {
        let (id, ms) = self.date_require_this_and_ms()?;
        let base_ms = if ms.is_nan() {
            0.0
        } else {
            Self::date_display_ms(ms, utc)
        };
        let (_y, mo, d) = crate::intrinsics::date_components(base_ms);
        let y = self.date_setter_arg_number(args, 0, f64::NAN)?;
        let mo2 = self.date_setter_arg_number(args, 1, mo as f64)?;
        let d2 = self.date_setter_arg_number(args, 2, d as f64)?;
        let (h, mi, se, mss) = Self::date_display_time_fields(base_ms);
        let naive = date_make_ms_utc(y, mo2, d2, h, mi, se, mss);
        Ok(self.date_store_display_ms(id, naive, utc))
    }

    pub(super) fn date_get_full_year_impl(&mut self, utc: bool) -> Result<Value, RuntimeError> {
        let ms = self.date_require_ms_field()?;
        if ms.is_nan() {
            return Ok(Value::Number(f64::NAN));
        }
        let lms = Self::date_display_ms(ms, utc);
        Ok(Value::Number(
            crate::intrinsics::date_components(lms).0 as f64,
        ))
    }

    pub(super) fn date_get_month_impl(&mut self, utc: bool) -> Result<Value, RuntimeError> {
        let ms = self.date_require_ms_field()?;
        if ms.is_nan() {
            return Ok(Value::Number(f64::NAN));
        }
        let lms = Self::date_display_ms(ms, utc);
        Ok(Value::Number(
            crate::intrinsics::date_components(lms).1 as f64,
        ))
    }

    pub(super) fn date_get_date_impl(&mut self, utc: bool) -> Result<Value, RuntimeError> {
        let ms = self.date_require_ms_field()?;
        if ms.is_nan() {
            return Ok(Value::Number(f64::NAN));
        }
        let lms = Self::date_display_ms(ms, utc);
        Ok(Value::Number(
            crate::intrinsics::date_components(lms).2 as f64,
        ))
    }

    pub(super) fn date_get_day_impl(&mut self, utc: bool) -> Result<Value, RuntimeError> {
        let ms = self.date_require_ms_field()?;
        if ms.is_nan() {
            return Ok(Value::Number(f64::NAN));
        }
        let lms = Self::date_display_ms(ms, utc);
        let days = (lms / 86_400_000.0).floor() as i64;
        Ok(Value::Number((((days % 7) + 7 + 4) % 7) as f64))
    }

    pub(super) fn date_get_hours_impl(&mut self, utc: bool) -> Result<Value, RuntimeError> {
        let ms = self.date_require_ms_field()?;
        if ms.is_nan() {
            return Ok(Value::Number(f64::NAN));
        }
        let lms = Self::date_display_ms(ms, utc);

        Ok(Value::Number(
            (lms / 3_600_000.0).floor().rem_euclid(24.0) + 0.0,
        ))
    }

    pub(super) fn date_get_minutes_impl(&mut self, utc: bool) -> Result<Value, RuntimeError> {
        let ms = self.date_require_ms_field()?;
        if ms.is_nan() {
            return Ok(Value::Number(f64::NAN));
        }
        let lms = Self::date_display_ms(ms, utc);
        Ok(Value::Number(
            (lms / 60_000.0).floor().rem_euclid(60.0) + 0.0,
        ))
    }

    pub fn date_proto_to_string_via(&mut self) -> Result<Value, RuntimeError> {
        self.date_require_this_and_ms()?;
        let ms = self.date_require_ms_field()?;
        if ms.is_nan() {
            return Ok(Value::String(std::rc::Rc::new(
                crate::value::JsString::from("Invalid Date"),
            )));
        }
        let lms = ms + crate::intrinsics::date_local_offset_ms(ms);
        Ok(Value::String(std::rc::Rc::new(
            crate::value::JsString::from(format!(
                "{} {} {}{}",
                date_string_part(lms),
                time_string_part(lms),
                date_gmt_offset_str(ms),
                crate::intrinsics::date_to_string_zone_paren(ms)
            )),
        )))
    }

    pub fn date_proto_to_json_via(&mut self) -> Result<Value, RuntimeError> {

        let this = self.current_this();
        let o = self.to_object_strict_via(&this)?;
        let tv = self.to_primitive(&o, "number")?;
        if let Value::Number(n) = &tv {
            if !n.is_finite() {
                return Ok(Value::Null);
            }
        }
        let to_iso = self.spec_get(&o, "toISOString")?;
        if !self.is_callable(&to_iso) {
            return Err(RuntimeError::TypeError(
                "Date.prototype.toJSON: toISOString is not callable".into(),
            ));
        }
        self.call_function(to_iso, o.clone(), Vec::new())
    }

    pub fn date_proto_get_full_year_via(&mut self) -> Result<Value, RuntimeError> {
        self.date_get_full_year_impl(false)
    }
    pub fn date_proto_get_utc_full_year_via(&mut self) -> Result<Value, RuntimeError> {
        self.date_get_full_year_impl(true)
    }
    pub fn date_proto_get_month_via(&mut self) -> Result<Value, RuntimeError> {
        self.date_get_month_impl(false)
    }
    pub fn date_proto_get_utc_month_via(&mut self) -> Result<Value, RuntimeError> {
        self.date_get_month_impl(true)
    }
    pub fn date_proto_get_date_via(&mut self) -> Result<Value, RuntimeError> {
        self.date_get_date_impl(false)
    }
    pub fn date_proto_get_utc_date_via(&mut self) -> Result<Value, RuntimeError> {
        self.date_get_date_impl(true)
    }
    pub fn date_proto_get_day_via(&mut self) -> Result<Value, RuntimeError> {
        self.date_get_day_impl(false)
    }
    pub fn date_proto_get_utc_day_via(&mut self) -> Result<Value, RuntimeError> {
        self.date_get_day_impl(true)
    }
    pub fn date_proto_get_hours_via(&mut self) -> Result<Value, RuntimeError> {
        self.date_get_hours_impl(false)
    }
    pub fn date_proto_get_utc_hours_via(&mut self) -> Result<Value, RuntimeError> {
        self.date_get_hours_impl(true)
    }
    pub fn date_proto_get_minutes_via(&mut self) -> Result<Value, RuntimeError> {
        self.date_get_minutes_impl(false)
    }
    pub fn date_proto_get_utc_minutes_via(&mut self) -> Result<Value, RuntimeError> {
        self.date_get_minutes_impl(true)
    }
    pub fn date_proto_get_seconds_via(&mut self) -> Result<Value, RuntimeError> {
        let ms = self.date_require_ms_field()?;
        if ms.is_nan() {
            return Ok(Value::Number(f64::NAN));
        }

        Ok(Value::Number((ms / 1000.0).floor().rem_euclid(60.0) + 0.0))
    }
    pub fn date_proto_get_milliseconds_via(&mut self) -> Result<Value, RuntimeError> {
        let ms = self.date_require_ms_field()?;
        if ms.is_nan() {
            return Ok(Value::Number(f64::NAN));
        }
        Ok(Value::Number(ms.rem_euclid(1000.0) + 0.0))
    }

    pub fn date_proto_get_time_via(&mut self) -> Result<Value, RuntimeError> {

        let (_id, ms) = self.date_require_this_and_ms()?;
        Ok(Value::Number(ms))
    }

    pub fn date_proto_value_of_via(&mut self) -> Result<Value, RuntimeError> {
        let (_id, ms) = self.date_require_this_and_ms()?;
        Ok(Value::Number(ms))
    }

    pub fn date_proto_to_iso_string_via(&mut self) -> Result<Value, RuntimeError> {
        self.date_require_this_and_ms()?;
        let ms = self.date_require_ms_field()?;

        if !ms.is_finite() {
            return Err(RuntimeError::RangeError("Invalid time value".into()));
        }
        Ok(Value::String(std::rc::Rc::new(
            crate::value::JsString::from(date_iso_string(ms)),
        )))
    }

    pub fn date_proto_to_date_string_via(&mut self) -> Result<Value, RuntimeError> {
        self.date_require_this_and_ms()?;
        let ms = self.date_require_ms_field()?;
        if ms.is_nan() {
            return Ok(Value::String(std::rc::Rc::new(
                crate::value::JsString::from("Invalid Date"),
            )));
        }
        let lms = ms + crate::intrinsics::date_local_offset_ms(ms);
        Ok(Value::String(std::rc::Rc::new(
            crate::value::JsString::from(date_string_part(lms)),
        )))
    }

    pub fn date_proto_to_time_string_via(&mut self) -> Result<Value, RuntimeError> {
        self.date_require_this_and_ms()?;
        let ms = self.date_require_ms_field()?;
        if ms.is_nan() {
            return Ok(Value::String(std::rc::Rc::new(
                crate::value::JsString::from("Invalid Date"),
            )));
        }
        let lms = ms + crate::intrinsics::date_local_offset_ms(ms);
        Ok(Value::String(std::rc::Rc::new(
            crate::value::JsString::from(format!(
                "{} {}{}",
                time_string_part(lms),
                date_gmt_offset_str(ms),
                crate::intrinsics::date_to_string_zone_paren(ms)
            )),
        )))
    }

    pub fn date_proto_to_utc_string_via(&mut self) -> Result<Value, RuntimeError> {
        self.date_require_this_and_ms()?;
        let ms = self.date_require_ms_field()?;
        if ms.is_nan() {
            return Ok(Value::String(std::rc::Rc::new(
                crate::value::JsString::from("Invalid Date"),
            )));
        }
        let (y, mo, d) = crate::intrinsics::date_components(ms);
        Ok(Value::String(std::rc::Rc::new(
            crate::value::JsString::from(format!(
                "{}, {:02} {} {} {} GMT",
                date_weekday_name(ms),
                d,
                date_month_name(mo),
                date_year_string(y),
                time_string_part(ms)
            )),
        )))
    }
}

pub(crate) fn date_weekday_name(ms: f64) -> &'static str {
    const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    let days = (ms / 86_400_000.0).floor() as i64;
    DAYS[((days + 4).rem_euclid(7)) as usize]
}

pub(crate) fn date_month_name(month_zero_based: i64) -> &'static str {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    MONTHS[month_zero_based.rem_euclid(12) as usize]
}

pub(crate) fn date_time_parts(ms: f64) -> (i64, i64, i64) {
    (
        (ms / 3_600_000.0).floor().rem_euclid(24.0) as i64,
        (ms / 60_000.0).floor().rem_euclid(60.0) as i64,
        (ms / 1000.0).floor().rem_euclid(60.0) as i64,
    )
}

pub(crate) fn date_year_string(y: i64) -> String {
    if y < 0 {
        format!("-{:04}", -y)
    } else {
        format!("{:04}", y)
    }
}

pub(crate) fn date_gmt_offset_str(ms: f64) -> String {
    let off_min = (crate::intrinsics::date_local_offset_ms(ms) / 60_000.0) as i64;
    let sign = if off_min < 0 { '-' } else { '+' };
    let abs = off_min.abs();
    format!("GMT{}{:02}{:02}", sign, abs / 60, abs % 60)
}

pub(crate) fn date_string_part(ms: f64) -> String {
    let (y, mo, d) = crate::intrinsics::date_components(ms);
    format!(
        "{} {} {:02} {}",
        date_weekday_name(ms),
        date_month_name(mo),
        d,
        date_year_string(y)
    )
}

pub(crate) fn time_string_part(ms: f64) -> String {
    let (h, mi, se) = date_time_parts(ms);
    format!("{:02}:{:02}:{:02}", h, mi, se)
}

pub(crate) fn date_iso_string(ms: f64) -> String {
    let (y, mo, d) = crate::intrinsics::date_components(ms);
    let ms_i = ms as i64;
    let h = ms_i.div_euclid(3_600_000).rem_euclid(24);
    let mi = ms_i.div_euclid(60_000).rem_euclid(60);
    let se = ms_i.div_euclid(1000).rem_euclid(60);
    let mss = ms_i.rem_euclid(1000);
    let year = if (0..=9999).contains(&y) {
        format!("{:04}", y)
    } else if y < 0 {
        format!("-{:06}", -y)
    } else {
        format!("+{:06}", y)
    };
    format!(
        "{}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        year,
        mo + 1,
        d,
        h,
        mi,
        se,
        mss
    )
}

fn utc_components_to_epoch_ms(
    year: i64,
    month: i64,
    day: i64,
    h: i64,
    mi: i64,
    s: i64,
    ms: i64,
) -> i64 {

    let total_months = year * 12 + month;
    let y = total_months.div_euclid(12);
    let m = total_months.rem_euclid(12) as i32;

    let days_from_epoch_to_year_start = |y: i64| -> i64 {

        let y_prev = y - 1;
        let days_to_y =
            365 * y_prev + y_prev.div_euclid(4) - y_prev.div_euclid(100) + y_prev.div_euclid(400);
        let days_to_1970 = 365 * 1969 + 1969 / 4 - 1969 / 100 + 1969 / 400;
        days_to_y - days_to_1970
    };
    let is_leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let month_days = [
        31,
        if is_leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    let mut days_in_year: i64 = 0;
    for i in 0..(m as usize) {
        days_in_year += month_days[i] as i64;
    }
    days_in_year += day - 1;
    let total_days = days_from_epoch_to_year_start(y) + days_in_year;
    let total_secs = total_days * 86400 + h * 3600 + mi * 60 + s;
    total_secs * 1000 + ms
}

pub(crate) fn date_make_ms_utc(
    year: f64,
    month: f64,
    day: f64,
    h: f64,
    mi: f64,
    s: f64,
    ms: f64,
) -> f64 {
    if ![year, month, day, h, mi, s, ms]
        .iter()
        .all(|n| n.is_finite())
    {
        return f64::NAN;
    }
    if year.abs() > 1_000_000.0 || month.abs() > 12_000_000.0 {
        return f64::NAN;
    }
    let day_start =
        utc_components_to_epoch_ms(year.trunc() as i64, month.trunc() as i64, 1, 0, 0, 0, 0) as f64
            / 86_400_000.0;
    let make_day = day_start + day.trunc() - 1.0;
    let make_time =
        ((h.trunc() * 3_600_000.0 + mi.trunc() * 60_000.0) + s.trunc() * 1000.0) + ms.trunc();

    make_day * 86_400_000.0 + make_time
}

pub(crate) fn time_clip(t: f64) -> f64 {
    if !t.is_finite() || t.abs() > 8_640_000_000_000_000.0 {
        return f64::NAN;
    }
    let clipped = t.trunc();
    if clipped == 0.0 {
        0.0
    } else {
        clipped
    }
}

pub fn parse_iso8601_to_epoch_ms_public(s: &str) -> Option<f64> {
    parse_iso8601_to_epoch_ms(s)
}

pub fn parse_space_separated_date_time_to_epoch_ms_public(s: &str) -> Option<f64> {
    parse_space_separated_date_time_to_epoch_ms(s)
}

pub fn parse_v8_legacy_dash_date_to_epoch_ms_public(s: &str) -> Option<f64> {
    let s = s.trim();
    let (year_str, rest) = match s.as_bytes().first() {
        Some(b'+' | b'-') => (&s[..7.min(s.len())], s.get(7..)?),
        _ => (s.get(..4)?, s.get(4..)?),
    };

    let year_digits = year_str.strip_prefix(['+', '-']).unwrap_or(year_str);
    let expected_year_len = if year_str.starts_with(['+', '-']) {
        6
    } else {
        4
    };
    if year_digits.len() != expected_year_len || !year_digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let year: i64 = year_str.parse().ok()?;

    let rest = rest.strip_prefix('-')?;
    let mut fields = rest.split('-');
    let month_str = fields.next()?;
    let day_str = fields.next();
    if fields.next().is_some() {
        return None;
    }
    let numeric = |t: &str| -> bool { !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit()) };
    if !numeric(month_str) {
        return None;
    }
    let month: i64 = month_str.parse().ok()?;
    if !(1..=12).contains(&month) {
        return None;
    }
    let day: i64 = match day_str {
        Some(d) => {
            if !numeric(d) {
                return None;
            }
            d.parse().ok()?
        }
        None => 1,
    };
    if !(1..=31).contains(&day) {
        return None;
    }
    Some(time_clip(
        utc_components_to_epoch_ms(year, month - 1, day, 0, 0, 0, 0) as f64,
    ))
}

pub(super) fn parse_iso8601_to_epoch_ms(s: &str) -> Option<f64> {
    let s = s.trim();
    let bytes = s.as_bytes();
    if bytes.len() == 4 && bytes.iter().all(|b| b.is_ascii_digit()) {
        let year: i64 = s.parse().ok()?;
        return Some(time_clip(
            utc_components_to_epoch_ms(year, 0, 1, 0, 0, 0, 0) as f64,
        ));
    }
    if bytes.len() == 7
        && bytes[0..4].iter().all(|b| b.is_ascii_digit())
        && bytes[4] == b'-'
        && bytes[5..7].iter().all(|b| b.is_ascii_digit())
    {
        let year: i64 = s[0..4].parse().ok()?;
        let month: i64 = s[5..7].parse().ok()?;
        if !(1..=12).contains(&month) {
            return None;
        }
        return Some(time_clip(
            utc_components_to_epoch_ms(year, month - 1, 1, 0, 0, 0, 0) as f64,
        ));
    }
    if bytes.len() < 10 {
        return None;
    }

    let (year_start, date_sep) = if matches!(bytes.first(), Some(b'+' | b'-')) {
        if bytes.len() < 13 {
            return None;
        }
        (0usize, 7usize)
    } else {
        (0usize, 4usize)
    };
    if bytes.first() == Some(&b'-') && &bytes[1..date_sep] == b"000000" {
        return None;
    }
    let year: i64 = std::str::from_utf8(&bytes[year_start..date_sep])
        .ok()?
        .parse()
        .ok()?;
    if bytes[date_sep] != b'-' {
        return None;
    }
    let month: i64 = std::str::from_utf8(&bytes[date_sep + 1..date_sep + 3])
        .ok()?
        .parse()
        .ok()?;
    if bytes[date_sep + 3] != b'-' {
        return None;
    }
    let day: i64 = std::str::from_utf8(&bytes[date_sep + 4..date_sep + 6])
        .ok()?
        .parse()
        .ok()?;
    if month < 1 || month > 12 || day < 1 || day > 31 {
        return None;
    }
    let (mut h, mut mi, mut sc, mut ms) = (0i64, 0i64, 0i64, 0i64);
    let mut tz_offset_min: i64 = 0;
    let mut explicit_tz = false;
    let rest = &s[date_sep + 6..];
    let has_time = !rest.is_empty();
    if !rest.is_empty() {
        let rb = rest.as_bytes();
        if rb[0] != b'T' && rb[0] != b' ' {
            return None;
        }
        if rb.len() < 6 {
            return None;
        }
        h = std::str::from_utf8(&rb[1..3]).ok()?.parse().ok()?;
        if rb[3] != b':' {
            return None;
        }
        mi = std::str::from_utf8(&rb[4..6]).ok()?.parse().ok()?;
        let mut p = 6usize;
        if p < rb.len() && rb[p] == b':' {
            if p + 3 > rb.len() {
                return None;
            }
            sc = std::str::from_utf8(&rb[p + 1..p + 3]).ok()?.parse().ok()?;
            p += 3;
        }
        if p < rb.len() && rb[p] == b'.' {
            let end = p
                + 1
                + rb[p + 1..]
                    .iter()
                    .take_while(|c| c.is_ascii_digit())
                    .count();
            if end == p + 1 {
                return None;
            }
            let frac = std::str::from_utf8(&rb[p + 1..end]).ok()?;

            let mut digits: String = frac.chars().take(3).collect();
            while digits.len() < 3 {
                digits.push('0');
            }
            ms = digits.parse().ok()?;
            p = end;
        }
        if p < rb.len() {
            match rb[p] {
                b'Z' => {
                    if p + 1 != rb.len() {
                        return None;
                    }
                    explicit_tz = true;
                }
                b'+' | b'-' => {
                    if p + 5 == rb.len() && rb[p + 1..p + 5].iter().all(|b| b.is_ascii_digit()) {
                        let sign: i64 = if rb[p] == b'+' { 1 } else { -1 };
                        let oh: i64 = std::str::from_utf8(&rb[p + 1..p + 3]).ok()?.parse().ok()?;
                        let om: i64 = std::str::from_utf8(&rb[p + 3..p + 5]).ok()?.parse().ok()?;
                        tz_offset_min = sign * (oh * 60 + om);
                    } else if p + 6 == rb.len() && rb[p + 3] == b':' {
                        let sign: i64 = if rb[p] == b'+' { 1 } else { -1 };
                        let oh: i64 = std::str::from_utf8(&rb[p + 1..p + 3]).ok()?.parse().ok()?;
                        let om: i64 = std::str::from_utf8(&rb[p + 4..p + 6]).ok()?.parse().ok()?;
                        tz_offset_min = sign * (oh * 60 + om);
                    } else {
                        return None;
                    }
                    explicit_tz = true;
                }
                _ => return None,
            }
        }
    }

    if mi > 59 || sc > 59 || h > 24 || (h == 24 && (mi != 0 || sc != 0 || ms != 0)) {
        return None;
    }

    let naive = (utc_components_to_epoch_ms(year, month - 1, day, h, mi, sc, ms)
        - tz_offset_min * 60_000) as f64;
    let epoch_ms = if has_time && !explicit_tz {
        crate::intrinsics::date_local_to_utc_ms(naive)
    } else {
        naive
    };
    let clipped = time_clip(epoch_ms);
    if clipped.is_nan() {
        None
    } else {
        Some(clipped)
    }
}

pub(super) fn parse_space_separated_date_time_to_epoch_ms(s: &str) -> Option<f64> {
    let s = s.trim();
    let (date, time) = s.split_once(' ')?;
    if time.is_empty() {
        return None;
    }
    let db = date.as_bytes();
    let (year_start, date_sep) = if matches!(db.first(), Some(b'+' | b'-')) {
        if db.len() < 9 {
            return None;
        }
        (0usize, 7usize)
    } else {
        (0usize, 4usize)
    };
    if db.len() <= date_sep {
        return None;
    }
    if db.first() == Some(&b'-') && &db[1..date_sep] == b"000000" {
        return None;
    }
    let year: i64 = std::str::from_utf8(&db[year_start..date_sep])
        .ok()?
        .parse()
        .ok()?;
    if db.get(date_sep) != Some(&b'-') {
        return None;
    }
    let mut p = date_sep + 1;
    let month = parse_ascii_i64_1_or_2(db, &mut p)?;
    if db.get(p) != Some(&b'-') {
        return None;
    }
    p += 1;
    let day = parse_ascii_i64_1_or_2(db, &mut p)?;
    if p != db.len() || month < 1 || month > 12 || day < 1 || day > 31 {
        return None;
    }

    let tb = time.as_bytes();
    let mut q = 0usize;
    let h = parse_ascii_i64_1_or_2(tb, &mut q)?;
    if tb.get(q) != Some(&b':') {
        return None;
    }
    q += 1;
    let mi = parse_ascii_i64_1_or_2(tb, &mut q)?;
    let mut sc = 0i64;
    let mut ms = 0i64;
    if tb.get(q) == Some(&b':') {
        q += 1;
        sc = parse_ascii_i64_1_or_2(tb, &mut q)?;
        if tb.get(q) == Some(&b'.') {
            q += 1;
            let frac_start = q;
            while q < tb.len() && tb[q].is_ascii_digit() {
                q += 1;
            }
            if q == frac_start {
                return None;
            }
            let frac = std::str::from_utf8(&tb[frac_start..q]).ok()?;
            let mut digits: String = frac.chars().take(3).collect();
            while digits.len() < 3 {
                digits.push('0');
            }
            ms = digits.parse().ok()?;
        }
    }
    let mut tz_offset_min = 0i64;
    if q < tb.len() {
        match tb[q] {
            b'Z' => {
                q += 1;
            }
            b'+' | b'-' => {
                let sign = if tb[q] == b'+' { 1 } else { -1 };
                q += 1;
                let oh = parse_ascii_i64_exact(tb, &mut q, 2)?;
                let om = if tb.get(q) == Some(&b':') {
                    q += 1;
                    parse_ascii_i64_exact(tb, &mut q, 2)?
                } else if q + 2 <= tb.len() && tb[q..].iter().take(2).all(|b| b.is_ascii_digit()) {
                    parse_ascii_i64_exact(tb, &mut q, 2)?
                } else {
                    0
                };
                tz_offset_min = sign * (oh * 60 + om);
            }
            _ => return None,
        }
    }
    if q != tb.len() || h > 23 || mi > 59 || sc > 59 {
        return None;
    }
    let epoch_ms = (utc_components_to_epoch_ms(year, month - 1, day, h, mi, sc, ms)
        - tz_offset_min * 60_000) as f64;
    let clipped = time_clip(epoch_ms);
    if clipped.is_nan() {
        None
    } else {
        Some(clipped)
    }
}

fn parse_ascii_i64_1_or_2(bytes: &[u8], p: &mut usize) -> Option<i64> {
    let start = *p;
    while *p < bytes.len() && *p < start + 2 && bytes[*p].is_ascii_digit() {
        *p += 1;
    }
    if *p == start {
        return None;
    }
    std::str::from_utf8(&bytes[start..*p]).ok()?.parse().ok()
}

fn parse_ascii_i64_exact(bytes: &[u8], p: &mut usize, n: usize) -> Option<i64> {
    if *p + n > bytes.len() || !bytes[*p..*p + n].iter().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let out = std::str::from_utf8(&bytes[*p..*p + n]).ok()?.parse().ok()?;
    *p += n;
    Some(out)
}

pub(super) fn parse_ecma_date_string_to_epoch_ms(s: &str) -> Option<f64> {
    let parts: Vec<&str> = s.trim().split_whitespace().collect();
    let (year, month, day, h, mi, se, offset_min) = match parts.as_slice() {

        [weekday, month, day, year, time, tz, ..] if weekday.len() == 3 => {
            let month = parse_ecma_month_name(month)?;
            let day = day.parse().ok()?;
            let year = year.parse().ok()?;
            let (h, mi, se) = parse_ecma_hms(time)?;
            let offset_min = parse_ecma_gmt_offset(tz).unwrap_or(0);
            (year, month, day, h, mi, se, offset_min)
        }

        [weekday, day, month, year, time, tz, ..]
            if weekday.ends_with(',') && tz.starts_with("GMT") =>
        {
            let month = parse_ecma_month_name(month)?;
            let day = day.parse().ok()?;
            let year = year.parse().ok()?;
            let (h, mi, se) = parse_ecma_hms(time)?;
            let offset_min = parse_ecma_gmt_offset(tz).unwrap_or(0);
            (year, month, day, h, mi, se, offset_min)
        }

        [weekday, day, month, year, time, tz, ..] if weekday.ends_with(',') => {
            let month = parse_ecma_month_name(month)?;
            let day = day.parse().ok()?;
            let year = year.parse().ok()?;
            let (h, mi, se) = parse_ecma_hms(time)?;
            let offset_min = parse_ecma_numeric_offset(tz)?;
            (year, month, day, h, mi, se, offset_min)
        }
        _ => return None,
    };
    let raw =
        (crate::intrinsics::ymd_to_ms(year, month, day) + h * 3_600_000 + mi * 60_000 + se * 1000
            - offset_min * 60_000) as f64;
    let clipped = time_clip(raw);
    if clipped.is_nan() {
        None
    } else {
        Some(clipped)
    }
}

fn parse_ecma_month_name(s: &str) -> Option<i64> {
    match s {
        "Jan" => Some(0),
        "Feb" => Some(1),
        "Mar" => Some(2),
        "Apr" => Some(3),
        "May" => Some(4),
        "Jun" => Some(5),
        "Jul" => Some(6),
        "Aug" => Some(7),
        "Sep" => Some(8),
        "Oct" => Some(9),
        "Nov" => Some(10),
        "Dec" => Some(11),
        _ => None,
    }
}

fn parse_ecma_hms(s: &str) -> Option<(i64, i64, i64)> {
    let mut parts = s.split(':');
    let h = parts.next()?.parse().ok()?;
    let mi = parts.next()?.parse().ok()?;
    let se = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((h, mi, se))
}

fn parse_ecma_gmt_offset(s: &str) -> Option<i64> {
    if s == "GMT" {
        return Some(0);
    }
    let rest = s.strip_prefix("GMT")?;
    if rest.len() != 5 {
        return None;
    }
    let sign = match rest.as_bytes()[0] {
        b'+' => 1,
        b'-' => -1,
        _ => return None,
    };
    let h: i64 = rest[1..3].parse().ok()?;
    let mi: i64 = rest[3..5].parse().ok()?;
    Some(sign * (h * 60 + mi))
}

fn parse_ecma_numeric_offset(s: &str) -> Option<i64> {
    if s.len() != 5 {
        return None;
    }
    let sign = match s.as_bytes()[0] {
        b'+' => 1,
        b'-' => -1,
        _ => return None,
    };
    let h: i64 = s[1..3].parse().ok()?;
    let mi: i64 = s[3..5].parse().ok()?;
    Some(sign * (h * 60 + mi))
}

pub(super) fn parse_node_legacy_hyphen_date_to_epoch_ms(s: &str) -> Option<f64> {
    let mut parts = s.trim().split('-');
    let a = parts.next()?;
    let b = parts.next()?;
    let c = parts.next()?;
    if parts.next().is_some()
        || a.len() != 2
        || b.len() != 2
        || c.len() != 2
        || !a.bytes().all(|ch| ch.is_ascii_digit())
        || !b.bytes().all(|ch| ch.is_ascii_digit())
        || !c.bytes().all(|ch| ch.is_ascii_digit())
    {
        return None;
    }
    let month: i64 = a.parse().ok()?;
    let day: i64 = b.parse().ok()?;
    let yy: i64 = c.parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let year = if yy <= 49 { 2000 + yy } else { 1900 + yy };
    let clipped = local_date_components_to_epoch_ms(year, month - 1, day, 0, 0, 0, 0);
    if clipped.is_nan() {
        None
    } else {
        Some(clipped)
    }
}

fn local_date_components_to_epoch_ms(
    year: i64,
    month: i64,
    day: i64,
    h: i64,
    mi: i64,
    s: i64,
    ms: i64,
) -> f64 {
    let local_wall_ns =
        utc_components_to_epoch_ms(year, month, day, h, mi, s, ms) as i128 * 1_000_000;
    let zone = crate::intrinsics::temporal_system_time_zone();
    let mut epoch_ns =
        local_wall_ns - crate::intrinsics::temporal_zone_offset_ns_at(&zone, local_wall_ns);
    let offset = crate::intrinsics::temporal_zone_offset_ns_at(&zone, epoch_ns);
    epoch_ns = local_wall_ns - offset;
    time_clip(epoch_ns as f64 / 1_000_000.0)
}

#[cfg(test)]
mod date_parse_node_parity_tests {
    use super::*;

    #[test]
    fn date_parse_accepts_iso_year_month_as_utc_month_start() {
        assert_eq!(
            parse_iso8601_to_epoch_ms("2024-06"),
            Some(1_717_200_000_000.0)
        );
    }

    #[test]
    fn date_parse_accepts_rfc2822_numeric_timezone_offset() {
        assert_eq!(
            parse_ecma_date_string_to_epoch_ms("Mon, 15 Jan 2024 12:00:00 +0000"),
            Some(1_705_320_000_000.0)
        );
    }

    #[test]
    fn date_parse_accepts_iso_colonless_timezone_offset() {
        assert_eq!(
            parse_iso8601_to_epoch_ms("2021-03-14T09:05:07+0200"),
            Some(1_615_705_507_000.0)
        );
    }

    #[test]
    fn date_parse_accepts_node_legacy_two_digit_hyphen_date() {
        assert_eq!(
            parse_node_legacy_hyphen_date_to_epoch_ms("01-02-03"),
            Some(local_date_components_to_epoch_ms(2003, 0, 2, 0, 0, 0, 0))
        );
    }

    #[test]
    fn date_parse_accepts_v8_legacy_variable_width_dash_date() {

        let jan1 = time_clip(utc_components_to_epoch_ms(2024, 0, 1, 0, 0, 0, 0) as f64);
        for s in [
            "2024-001",
            "2024-1",
            "2024-1-1",
            "2024-001-001",
            "2024-0001-01",
        ] {
            assert_eq!(
                parse_v8_legacy_dash_date_to_epoch_ms_public(s),
                Some(jan1),
                "{s}"
            );
        }
        assert_eq!(
            parse_v8_legacy_dash_date_to_epoch_ms_public("2024-05-002"),
            Some(time_clip(
                utc_components_to_epoch_ms(2024, 4, 2, 0, 0, 0, 0) as f64
            ))
        );

        for s in [
            "2024-013",
            "2024-00",
            "2024-05-32",
            "2024-01-00",
            "24-001",
            "2024-06-5T03:04:05",
        ] {
            assert_eq!(parse_v8_legacy_dash_date_to_epoch_ms_public(s), None, "{s}");
        }
    }
}
