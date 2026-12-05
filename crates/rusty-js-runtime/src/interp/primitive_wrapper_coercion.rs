use super::runtime_profiles::{
    record_array_length_getprop_profile, record_setindex_phase_profile, ArrayLengthGetPropClass,
    SetIndexPhaseClass,
};
use super::{runtime_env_truthy, Runtime, RuntimeError, STRING_LENGTH_PRACTICAL_CAP};
use crate::value::{InternalKind, JsString, PropertyKey, Value};
use std::rc::Rc;

impl Runtime {
    pub(super) fn getprop_string_primitive_property(
        &mut self,
        receiver: &Value,
        text: &crate::value::JsString,
        key: &str,
    ) -> Result<Value, RuntimeError> {
        if key == "length" {
            record_array_length_getprop_profile(ArrayLengthGetPropClass::StringPrimitive);
            return Ok(Value::Number(text.code_unit_len() as f64));
        }
        if let Some(idx) = Self::canonical_array_index_key(key) {
            return Ok(text
                .code_unit_as_string(idx)
                .map(|unit| Value::String(Rc::new(unit)))
                .unwrap_or(Value::Undefined));
        }
        if let Some(proto) = self.string_prototype {
            let key_value = Value::String(Rc::new(crate::value::JsString::from(key.to_string())));
            self.reflect_get_via_receiver(&Value::Object(proto), &key_value, receiver)
        } else {
            Ok(Value::Undefined)
        }
    }

    pub(super) fn getprop_nonstring_primitive_property(
        &mut self,
        receiver: &Value,
        key: &str,
    ) -> Result<Value, RuntimeError> {
        if key == "length" {
            record_array_length_getprop_profile(ArrayLengthGetPropClass::PrimitiveOther);
        }
        let proto = match receiver {
            Value::Number(_) => self.number_prototype,
            Value::Boolean(_) => self.boolean_prototype,
            Value::BigInt(_) => self.bigint_prototype,
            Value::Symbol(_) => self.symbol_prototype,
            _ => None,
        };
        if let Some(proto) = proto {
            let key_value = Value::String(Rc::new(crate::value::JsString::from(key.to_string())));
            self.reflect_get_via_receiver(&Value::Object(proto), &key_value, receiver)
        } else {
            Ok(Value::Undefined)
        }
    }

    pub(super) fn getindex_string_primitive_property(
        &mut self,
        receiver: &Value,
        text: &JsString,
        key_pk: &PropertyKey,
        key: &str,
    ) -> Result<Value, RuntimeError> {
        if let Ok(index) = key.parse::<usize>() {
            return Ok(text
                .code_unit_as_string(index)
                .map(|unit| Value::String(Rc::new(unit)))
                .unwrap_or(Value::Undefined));
        }
        if key == "length" {
            return Ok(Value::Number(if text.is_ascii() {
                text.len() as f64
            } else {
                crate::interp::utf16_code_unit_len(text.as_str()) as f64
            }));
        }
        let Some(proto) = self.string_prototype else {
            return Ok(Value::Undefined);
        };
        let key_value = primitive_getindex_key_value(key_pk);
        self.reflect_get_via_receiver(&Value::Object(proto), &key_value, receiver)
    }

    pub(super) fn getindex_nonstring_primitive_property(
        &mut self,
        receiver: &Value,
        key_pk: &PropertyKey,
    ) -> Result<Value, RuntimeError> {
        let proto = match receiver {
            Value::Number(_) => self.number_prototype,
            Value::Boolean(_) => self.boolean_prototype,
            Value::BigInt(_) => self.bigint_prototype,
            Value::Symbol(_) => self.symbol_prototype,
            _ => None,
        };
        let Some(proto) = proto else {
            return Ok(Value::Undefined);
        };
        let key_value = primitive_getindex_key_value(key_pk);
        self.reflect_get_via_receiver(&Value::Object(proto), &key_value, receiver)
    }

    pub(super) fn dispatch_setprop_primitive_receiver_write(
        &mut self,
        receiver: &Value,
        key: &str,
        value: &Value,
        effective_strict: bool,
        lookup_target_hint: Option<String>,
    ) -> Result<(), RuntimeError> {

        if matches!(receiver, Value::Undefined | Value::Null) {
            let target_hint = lookup_target_hint
                .map(|name| format!(" (target='{}')", name))
                .unwrap_or_default();

            return Err(RuntimeError::TypeError(format!(
                "Cannot set properties of {} (setting '{}'){}",
                match receiver {
                    Value::Undefined => "undefined",
                    Value::Null => "null",
                    Value::Boolean(_) => "boolean",
                    Value::Number(_) => "number",
                    Value::String(_) => "string",
                    _ => "other",
                },
                key,
                target_hint,
            )));
        }
        let boxed = self.to_object(receiver)?;
        let key_value = Value::String(Rc::new(crate::value::JsString::from(key.to_string())));
        let accepted = self.reflect_set_via_receiver(&boxed, &key_value, value, receiver)?;
        if effective_strict && !crate::abstract_ops::to_boolean(&accepted) {
            return Err(RuntimeError::TypeError(format!(
                "Cannot assign to read-only property '{}'",
                key
            )));
        }
        Ok(())
    }

    pub(super) fn dispatch_setindex_primitive_receiver_write(
        &mut self,
        receiver: &Value,
        key: &str,
        key_value: &Value,
        value: &Value,
        effective_strict: bool,
        lookup_target_hint: Option<String>,
    ) -> Result<(), RuntimeError> {

        record_setindex_phase_profile(SetIndexPhaseClass::Primitive);
        if matches!(receiver, Value::Undefined | Value::Null) {
            let kind = match receiver {
                Value::Undefined => "undefined",
                Value::Null => "null",
                Value::Boolean(_) => "boolean",
                Value::Number(_) => "number",
                Value::String(_) => "string",
                Value::BigInt(_) => "bigint",
                Value::Symbol(_) => "symbol",
                _ => "other",
            };
            let target_hint = lookup_target_hint
                .map(|name| format!(" (target='{}')", name))
                .unwrap_or_default();
            return Err(RuntimeError::TypeError(format!(

                "Cannot set properties of {} (setting '{}'){}",
                kind, key, target_hint
            )));
        }
        let boxed = self.to_object(receiver)?;
        let accepted = self.reflect_set_via_receiver(&boxed, key_value, value, receiver)?;
        if effective_strict && !crate::abstract_ops::to_boolean(&accepted) {
            return Err(RuntimeError::TypeError(format!(
                "Cannot assign to read-only property '{}'",
                key
            )));
        }
        Ok(())
    }

    pub fn to_num_coerced(&mut self, v: &Value) -> Result<f64, RuntimeError> {
        match v {
            Value::Object(id) => {
                let vo = self.object_get(*id, "valueOf");
                if matches!(vo, Value::Object(_)) {
                    let r = self.call_function(vo, Value::Object(*id), Vec::new())?;
                    Ok(crate::abstract_ops::to_number(&r))
                } else {
                    Ok(crate::abstract_ops::to_number(v))
                }
            }
            _ => Ok(crate::abstract_ops::to_number(v)),
        }
    }

    pub fn to_num_coerced_strict(&mut self, v: &Value) -> Result<f64, RuntimeError> {

        let prim = match v {
            Value::Object(_) => self.to_primitive(v, "number")?,
            _ => v.clone(),
        };
        match prim {
            Value::Symbol(_) => Err(RuntimeError::TypeError(
                "Cannot convert a Symbol value to a number".into(),
            )),
            Value::BigInt(_) => Err(RuntimeError::TypeError(
                "Cannot mix BigInt and other types, use explicit conversions".into(),
            )),
            _ => Ok(crate::abstract_ops::to_number(&prim)),
        }
    }

    pub(super) fn to_numeric_primitive_for_operator(
        &mut self,
        v: &Value,
    ) -> Result<Value, RuntimeError> {
        let prim = match v {
            Value::Object(_) => self.to_primitive(v, "number")?,
            _ => v.clone(),
        };
        match prim {
            Value::BigInt(_) | Value::Number(_) => Ok(prim),
            Value::Symbol(_) => Err(RuntimeError::TypeError(
                "Cannot convert a Symbol value to a number".into(),
            )),
            _ => Ok(Value::Number(crate::abstract_ops::to_number(&prim))),
        }
    }

    pub(super) fn ensure_no_mixed_bigint_or_symbol(
        &self,
        l: &Value,
        r: &Value,
    ) -> Result<(), RuntimeError> {
        if matches!(l, Value::Symbol(_)) || matches!(r, Value::Symbol(_)) {
            return Err(RuntimeError::TypeError(
                "Cannot convert a Symbol value to a number".into(),
            ));
        }
        if matches!(l, Value::BigInt(_)) ^ matches!(r, Value::BigInt(_)) {
            return Err(RuntimeError::TypeError(
                "Cannot mix BigInt and other types, use explicit conversions".into(),
            ));
        }
        Ok(())
    }

    pub fn unwrap_primitive(&self, v: &Value) -> Value {
        unwrap_primitive(self, v)
    }

    pub fn coerce_to_number(&mut self, v: &Value) -> Result<f64, RuntimeError> {

        if matches!(v, Value::Symbol(_)) {
            return Err(RuntimeError::TypeError(
                "Cannot convert a Symbol value to a number".into(),
            ));
        }

        if matches!(v, Value::BigInt(_)) {
            return Err(RuntimeError::TypeError(
                "Cannot convert a BigInt value to a number".into(),
            ));
        }
        if let Value::Object(id) = v {
            let id = *id;

            let tp = self.read_property(id, "@@toPrimitive")?;

            if !matches!(tp, Value::Undefined | Value::Null) {
                if !self.is_callable(&tp) {
                    return Err(RuntimeError::TypeError(
                        "@@toPrimitive is not a function".into(),
                    ));
                }
                let r = self.call_function(
                    tp,
                    v.clone(),
                    vec![Value::String(Rc::new(crate::value::JsString::from(
                        "number",
                    )))],
                )?;
                if matches!(r, Value::Object(_)) {
                    return Err(RuntimeError::TypeError(
                        "Cannot convert object to primitive value".into(),
                    ));
                }

                return self.coerce_to_number(&r);
            }

            let vo = self.read_property(id, "valueOf")?;

            if self.is_callable(&vo) {
                let r = self.call_function(vo, v.clone(), Vec::new())?;
                if !matches!(r, Value::Object(_)) {

                    return self.coerce_to_number(&r);
                }
            }

            let ts = self.read_property(id, "toString")?;
            if self.is_callable(&ts) {
                let r = self.call_function(ts, v.clone(), Vec::new())?;
                if !matches!(r, Value::Object(_)) {

                    return self.coerce_to_number(&r);
                }
            }
            return Err(RuntimeError::TypeError(
                "Cannot convert object to primitive value".into(),
            ));
        }
        if let Value::String(string) = v {
            self.native_number_string_admission(string.as_str())?;
        }
        Ok(crate::abstract_ops::to_number(v))
    }

    pub(crate) fn native_number_string_admission(
        &mut self,
        string: &str,
    ) -> Result<(), RuntimeError> {
        let mut checksum = 0u8;
        for chunk in string.as_bytes().chunks(0x2000) {
            self.native_loop_safepoint()?;
            for byte in chunk {
                checksum ^= *byte;
            }
        }
        std::hint::black_box(checksum);
        self.native_loop_safepoint()
    }

    pub fn to_string_strict(&mut self, v: &Value) -> Result<String, RuntimeError> {
        if matches!(v, Value::Symbol(_)) {
            return Err(RuntimeError::TypeError(
                "Cannot convert a Symbol value to a string".into(),
            ));
        }
        self.coerce_to_string(v)
    }

    pub fn to_js_string_strict(
        &mut self,
        v: &Value,
    ) -> Result<Rc<crate::value::JsString>, RuntimeError> {
        if matches!(v, Value::Symbol(_)) {
            return Err(RuntimeError::TypeError(
                "Cannot convert a Symbol value to a string".into(),
            ));
        }
        let prim = self.unwrap_primitive(v);
        if let Value::String(js) = &prim {
            return Ok(js.clone());
        }
        Ok(Rc::new(crate::value::JsString::from(
            self.coerce_to_string(v)?,
        )))
    }

    pub fn require_object_coercible(&self, v: &Value) -> Result<(), RuntimeError> {
        require_object_coercible(self, v)
    }

    pub fn coerce_to_string(&mut self, v: &Value) -> Result<String, RuntimeError> {
        Ok(self.coerce_to_js_string(v)?.as_str().to_string())
    }

    pub fn coerce_to_js_string(
        &mut self,
        v: &Value,
    ) -> Result<crate::value::JsString, RuntimeError> {
        if matches!(v, Value::Symbol(_)) {
            return Err(RuntimeError::TypeError(
                "Cannot convert a Symbol value to a string".into(),
            ));
        }
        if let Value::String(s) = v {
            return Ok((**s).clone());
        }
        if let Value::Object(_id) = v {
            let mut tried = false;

            let tp = self.get_method(v, "@@toPrimitive")?;
            if !matches!(tp, Value::Undefined) {
                tried = true;
                let r = self.call_function(
                    tp,
                    v.clone(),
                    vec![Value::String(Rc::new(crate::value::JsString::from(
                        "string",
                    )))],
                )?;
                if !matches!(r, Value::Object(_)) {
                    if matches!(r, Value::Symbol(_)) {
                        return Err(RuntimeError::TypeError(
                            "Cannot convert a Symbol value to a string".into(),
                        ));
                    }
                    return Ok(crate::abstract_ops::to_js_string(&r));
                }

                return Err(RuntimeError::TypeError(
                    "Cannot convert object to primitive value".into(),
                ));
            }

            let ts = self.spec_get(v, "toString")?;
            if self.is_callable(&ts) {
                tried = true;
                let r = self.call_function(ts, v.clone(), Vec::new())?;
                if !matches!(r, Value::Object(_)) {
                    if matches!(r, Value::Symbol(_)) {
                        return Err(RuntimeError::TypeError(
                            "Cannot convert a Symbol value to a string".into(),
                        ));
                    }
                    return Ok(crate::abstract_ops::to_js_string(&r));
                }
            }

            let vo = self.spec_get(v, "valueOf")?;
            if self.is_callable(&vo) {
                tried = true;
                let r = self.call_function(vo, v.clone(), Vec::new())?;
                if !matches!(r, Value::Object(_)) {
                    if matches!(r, Value::Symbol(_)) {
                        return Err(RuntimeError::TypeError(
                            "Cannot convert a Symbol value to a string".into(),
                        ));
                    }
                    return Ok(crate::abstract_ops::to_js_string(&r));
                }
            }

            let _ = tried;
            return Err(RuntimeError::TypeError(
                "Cannot convert object to primitive value".into(),
            ));
        }
        Ok(crate::abstract_ops::to_js_string(v))
    }

    pub fn boolean_proto_value_of_via(&self, this: &Value) -> Result<Value, RuntimeError> {
        match self.unwrap_primitive(this) {
            Value::Boolean(b) => Ok(Value::Boolean(b)),
            _ => Err(RuntimeError::TypeError(
                "Boolean.prototype.valueOf: this is not a Boolean".into(),
            )),
        }
    }

    pub fn boolean_proto_to_string_via(&self, this: &Value) -> Result<Value, RuntimeError> {
        match self.unwrap_primitive(this) {
            Value::Boolean(b) => Ok(Value::String(std::rc::Rc::new(
                crate::value::JsString::from(b.to_string()),
            ))),
            _ => Err(RuntimeError::TypeError(
                "Boolean.prototype.toString: this is not a Boolean".into(),
            )),
        }
    }

    pub fn symbol_proto_to_string_via(&mut self) -> Result<Value, RuntimeError> {
        let this_v = self.current_this();
        let this = self.unwrap_primitive(&this_v);
        match this {
            Value::Symbol(s) => {

                let desc = Self::symbol_display_description(&s);
                Ok(Value::String(std::rc::Rc::new(
                    crate::value::JsString::from(format!("Symbol({})", desc)),
                )))
            }
            _ => Err(RuntimeError::TypeError(
                "Symbol.prototype.toString: this is not a Symbol".into(),
            )),
        }
    }

    pub fn bigint_proto_to_string_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {

        let this = self.current_this();
        let b = match &this {
            Value::BigInt(b) => b.clone(),
            Value::Object(id) => {
                if let crate::value::InternalKind::BigIntWrapper(Value::BigInt(b)) =
                    &self.obj(*id).internal_kind
                {
                    b.clone()
                } else {
                    return Err(RuntimeError::TypeError(
                        "BigInt.prototype.toString: this is not a BigInt".into(),
                    ));
                }
            }
            _ => {
                return Err(RuntimeError::TypeError(
                    "BigInt.prototype.toString: this is not a BigInt".into(),
                ))
            }
        };

        let radix = match args.first().cloned() {
            None | Some(Value::Undefined) => 10u32,
            Some(v) => {
                let n = self.coerce_to_number(&v)? as i32;
                if n < 2 || n > 36 {
                    return Err(RuntimeError::RangeError(
                        "BigInt.prototype.toString() radix must be between 2 and 36".into(),
                    ));
                }
                n as u32
            }
        };
        let formatted = b.to_radix_interruptible(radix, || self.native_loop_safepoint().is_ok());
        self.native_loop_safepoint()?;
        let formatted = formatted.expect("interrupted BigInt formatting is returned above");
        Ok(Value::String(std::rc::Rc::new(
            crate::value::JsString::from(formatted),
        )))
    }

    pub(crate) fn value_to_boolean(&self, v: &Value) -> bool {
        if let Value::Object(id) = v {
            if matches!(self.obj(*id).internal_kind, InternalKind::IsHtmlDda) {
                return false;
            }
        }
        crate::abstract_ops::to_boolean(v)
    }

    pub fn to_primitive(&mut self, v: &Value, hint: &str) -> Result<Value, RuntimeError> {
        crate::generated::to_primitive(
            self,
            Value::Undefined,
            &[
                v.clone(),
                Value::String(Rc::new(crate::value::JsString::from(hint))),
            ],
        )
    }

    pub fn to_property_key(
        &mut self,
        v: &Value,
    ) -> Result<crate::value::PropertyKey, RuntimeError> {
        let coerced = match v {
            Value::Object(_) => {
                let prim = self.to_primitive(v, "string")?;
                match prim {
                    Value::Symbol(_) => prim,
                    _ => Value::String(std::rc::Rc::new(crate::value::JsString::from(
                        crate::abstract_ops::to_string(&prim),
                    ))),
                }
            }
            other => other.clone(),
        };
        Ok(crate::interp::property_key(&coerced))
    }

    pub fn ordinary_to_primitive(
        &mut self,
        value: &Value,
        prefer_string: bool,
    ) -> Result<Value, RuntimeError> {
        let names: [&str; 2] = if prefer_string {
            ["toString", "valueOf"]
        } else {
            ["valueOf", "toString"]
        };
        for name in names {
            let key = Value::String(Rc::new(crate::value::JsString::from(name.to_string())));
            let m = self.get_via(value, &key)?;
            if self.is_callable(&m) {
                let r = self.call_function(m, value.clone(), vec![])?;
                if !matches!(r, Value::Object(_)) {
                    return Ok(r);
                }
            }
        }
        Err(RuntimeError::TypeError(
            "Cannot convert object to primitive value".into(),
        ))
    }

    pub fn op_add_rt(&mut self, l: &Value, r: &Value) -> Result<Value, RuntimeError> {
        if !runtime_env_truthy("CRUFT_OP_ADD_PRIMITIVE_BORROW_DISABLE")
            && !matches!(l, Value::Object(_))
            && !matches!(r, Value::Object(_))
        {
            let either_string = matches!(l, Value::String(_)) || matches!(r, Value::String(_));
            if either_string && (matches!(l, Value::Symbol(_)) || matches!(r, Value::Symbol(_))) {
                return Err(RuntimeError::TypeError(
                    "Cannot convert a Symbol value to a string".into(),
                ));
            }
            if matches!(l, Value::Symbol(_)) || matches!(r, Value::Symbol(_)) {
                return Err(RuntimeError::TypeError(
                    "Cannot convert a Symbol value to a number".into(),
                ));
            }
            if matches!(l, Value::BigInt(_)) ^ matches!(r, Value::BigInt(_)) && !either_string {
                return Err(RuntimeError::TypeError(
                    "Cannot mix BigInt and other types, use explicit conversions".into(),
                ));
            }
            if let (Value::String(ls), Value::String(rs)) = (l, r) {
                if ls.len().saturating_add(rs.len()) > STRING_LENGTH_PRACTICAL_CAP {
                    return Err(RuntimeError::RangeError("Invalid string length".into()));
                }
            }
            return Ok(crate::abstract_ops::op_add(l, r));
        }

        let lp = if matches!(l, Value::Object(_)) {
            self.to_primitive(l, "default")?
        } else {
            l.clone()
        };
        let rp = if matches!(r, Value::Object(_)) {
            self.to_primitive(r, "default")?
        } else {
            r.clone()
        };

        let either_string = matches!(lp, Value::String(_)) || matches!(rp, Value::String(_));
        if either_string && (matches!(lp, Value::Symbol(_)) || matches!(rp, Value::Symbol(_))) {
            return Err(RuntimeError::TypeError(
                "Cannot convert a Symbol value to a string".into(),
            ));
        }
        if matches!(lp, Value::Symbol(_)) || matches!(rp, Value::Symbol(_)) {
            return Err(RuntimeError::TypeError(
                "Cannot convert a Symbol value to a number".into(),
            ));
        }

        if matches!(lp, Value::BigInt(_)) ^ matches!(rp, Value::BigInt(_)) && !either_string {
            return Err(RuntimeError::TypeError(
                "Cannot mix BigInt and other types, use explicit conversions".into(),
            ));
        }

        if let (Value::String(ls), Value::String(rs)) = (&lp, &rp) {

            if ls.len().saturating_add(rs.len()) > STRING_LENGTH_PRACTICAL_CAP {
                return Err(RuntimeError::RangeError("Invalid string length".into()));
            }
        }
        Ok(crate::abstract_ops::op_add(&lp, &rp))
    }

    pub fn is_loosely_equal_rt(&mut self, a: &Value, b: &Value) -> Result<bool, RuntimeError> {

        if !matches!(a, Value::Object(_)) && !matches!(b, Value::Object(_)) {
            return Ok(crate::abstract_ops::is_loosely_equal(a, b));
        }
        if matches!(a, Value::Object(_)) && matches!(b, Value::Object(_)) {

            return Ok(crate::abstract_ops::is_strictly_equal(a, b));
        }

        if matches!(a, Value::Undefined | Value::Null)
            || matches!(b, Value::Undefined | Value::Null)
        {
            if matches!(a, Value::Object(id) if matches!(self.obj(*id).internal_kind, InternalKind::IsHtmlDda))
                || matches!(b, Value::Object(id) if matches!(self.obj(*id).internal_kind, InternalKind::IsHtmlDda))
            {
                return Ok(true);
            }

            return Ok(false);
        }

        if matches!(a, Value::Object(_)) {
            let ap = self.to_primitive(a, "default")?;
            return Ok(crate::abstract_ops::is_loosely_equal(&ap, b));
        }
        let bp = self.to_primitive(b, "default")?;
        Ok(crate::abstract_ops::is_loosely_equal(a, &bp))
    }

    pub fn to_object(&mut self, v: &Value) -> Result<Value, RuntimeError> {
        match v {
            Value::Undefined | Value::Null => {

                if self
                    .tolerated_deviations
                    .contains("to-object-coerce-nullish")
                {
                    if self.diffspec {
                        self.report_divergence(
                            "to-object-coerce-nullish",
                            "throws TypeError 'Cannot convert undefined or null to object'",
                            "returns a fresh empty object",
                        );
                    }
                    return Ok(Value::Object(
                        self.alloc_object(crate::value::Object::new_ordinary()),
                    ));
                }
                Err(RuntimeError::TypeError(
                    "Cannot convert undefined or null to object".into(),
                ))
            }
            Value::Object(_) => Ok(v.clone()),
            Value::Boolean(b) => {
                let mut o = crate::value::Object::new_ordinary();
                o.set_own_internal("__primitive__".into(), Value::Boolean(*b));

                o.internal_kind = crate::value::InternalKind::BooleanWrapper(Value::Boolean(*b));

                let proto = match self.global_get("Boolean") {
                    Value::Object(bid) => match self.object_get(bid, "prototype") {
                        Value::Object(p) => Some(p),
                        _ => None,
                    },
                    _ => None,
                }
                .or(self.boolean_prototype);
                if let Some(p) = proto {
                    o.proto = Some(p);
                }
                Ok(Value::Object(self.alloc_object(o)))
            }
            Value::Number(n) => {
                let mut o = crate::value::Object::new_ordinary();
                o.set_own_internal("__primitive__".into(), Value::Number(*n));

                o.internal_kind = crate::value::InternalKind::NumberWrapper(Value::Number(*n));
                let proto = match self.global_get("Number") {
                    Value::Object(ctor) => match self.object_get(ctor, "prototype") {
                        Value::Object(p) => Some(p),
                        _ => None,
                    },
                    _ => None,
                }
                .or(self.number_prototype);
                if let Some(p) = proto {
                    o.proto = Some(p);
                }
                Ok(Value::Object(self.alloc_object(o)))
            }
            Value::String(s) => {
                let mut o = crate::value::Object::new_ordinary();
                o.set_own_internal("__primitive__".into(), Value::String(s.clone()));

                o.internal_kind =
                    crate::value::InternalKind::StringWrapper(Value::String(s.clone()));

                let units = s.code_units();
                for (i, unit) in units.iter().enumerate() {
                    o.set_own_string_index(
                        i.to_string(),
                        Value::String(std::rc::Rc::new(crate::value::JsString::from_code_units(
                            vec![*unit],
                        ))),
                    );
                }
                o.set_own_frozen("length".into(), Value::Number(units.len() as f64));
                let proto = match self.global_get("String") {
                    Value::Object(ctor) => match self.object_get(ctor, "prototype") {
                        Value::Object(p) => Some(p),
                        _ => None,
                    },
                    _ => None,
                }
                .or(self.string_prototype);
                if let Some(p) = proto {
                    o.proto = Some(p);
                }
                Ok(Value::Object(self.alloc_object(o)))
            }
            Value::BigInt(b) => {

                let mut o = crate::value::Object::new_ordinary();
                o.set_own_internal("__primitive__".into(), Value::BigInt(b.clone()));
                o.internal_kind =
                    crate::value::InternalKind::BigIntWrapper(Value::BigInt(b.clone()));
                let proto = match self.global_get("BigInt") {
                    Value::Object(ctor) => match self.object_get(ctor, "prototype") {
                        Value::Object(p) => Some(p),
                        _ => None,
                    },
                    _ => None,
                }
                .or(self.bigint_prototype);
                if let Some(p) = proto {
                    o.proto = Some(p);
                }
                Ok(Value::Object(self.alloc_object(o)))
            }
            Value::Symbol(s) => {
                let mut o = crate::value::Object::new_ordinary();
                o.set_own_internal("__primitive__".into(), Value::Symbol(s.clone()));
                let proto = match self.global_get("Symbol") {
                    Value::Object(ctor) => match self.object_get(ctor, "prototype") {
                        Value::Object(p) => Some(p),
                        _ => None,
                    },
                    _ => None,
                }
                .or(self.symbol_prototype);
                if let Some(p) = proto {
                    o.proto = Some(p);
                }
                Ok(Value::Object(self.alloc_object(o)))
            }
        }
    }
}

fn primitive_getindex_key_value(key: &PropertyKey) -> Value {
    match key {
        PropertyKey::Symbol(rc) => Value::Symbol(rc.clone()),
        PropertyKey::String(s) => Value::String(Rc::new(JsString::from(s.clone()))),
    }
}

pub(super) fn unwrap_primitive(rt: &Runtime, v: &Value) -> Value {
    if let Value::Object(id) = v {
        if let Some(d) = rt.obj(*id).get_own("__primitive__") {
            return d.value.clone();
        }
    }
    v.clone()
}

pub(super) fn require_object_coercible(rt: &Runtime, v: &Value) -> Result<(), RuntimeError> {
    if matches!(v, Value::Undefined | Value::Null) {

        if rt.tolerated_deviations.contains("to-object-coerce-nullish") {
            if rt.diffspec {
                rt.report_divergence(
                    "to-object-coerce-nullish",
                    "throws TypeError 'Cannot convert undefined or null to object'",
                    "treats undefined/null as object-coercible (no-op)",
                );
            }
            return Ok(());
        }
        return Err(RuntimeError::TypeError(
            "Cannot convert undefined or null to object".into(),
        ));
    }
    Ok(())
}
