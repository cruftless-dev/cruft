use super::{Runtime, RuntimeError};
use crate::value::{ObjectRef, PropertyDescriptor, PropertyKey, Value};

pub(super) fn array_length_set_false_type_error(msg: &str) -> bool {
    msg.starts_with("Cannot promote Array length")
        || msg.starts_with("Cannot change non-writable Array length")
        || msg.starts_with("Cannot truncate Array: non-configurable element")
        || msg.starts_with("Array length: configurable is false")
        || msg.starts_with("Array length: enumerable is false")
        || msg.starts_with("Array length cannot be accessor")
}

pub(super) fn array_length_set_internal_via(
    rt: &mut Runtime,
    target_v: &Value,
    new_len_v: &Value,
    writable_v: &Value,
) -> Result<Value, RuntimeError> {
    let id: ObjectRef = match target_v {
        Value::Object(id) => *id,
        _ => {
            return Err(RuntimeError::TypeError(
                "array_length_set_internal_via: target is not an Array".into(),
            ))
        }
    };
    let len = match new_len_v {
        Value::Number(n) => *n,
        _ => 0.0,
    };
    let writable = matches!(writable_v, Value::Boolean(true));
    rt.obj_mut(id).dict_mut().insert(
        PropertyKey::String("length".into()),
        PropertyDescriptor {
            value: Value::Number(len),
            writable,
            enumerable: false,
            configurable: false,
            getter: None,
            setter: None,
        },
    );
    Ok(Value::Undefined)
}

impl Runtime {

    pub fn to_uint32_strict_via(&mut self, v: &Value) -> Result<Value, RuntimeError> {
        let num = self.coerce_to_number(v)?;

        let u32_val = if num.is_nan() || num == 0.0 || num.is_infinite() {
            0_u32
        } else {

            let abs = num.abs().floor();
            let signed = if num < 0.0 { -abs } else { abs };
            let modulo = signed.rem_euclid(4294967296.0);
            modulo as u32
        };
        if (u32_val as f64) != num {
            return Err(RuntimeError::RangeError(
                "Invalid array length: ToUint32 does not round-trip".into(),
            ));
        }
        Ok(Value::Number(u32_val as f64))
    }

    pub fn array_length_value_via(&mut self, target_v: &Value) -> Result<Value, RuntimeError> {
        let id = match target_v {
            Value::Object(id) => *id,
            _ => {
                return Err(RuntimeError::TypeError(
                    "array_length_value_via: target is not an Array".into(),
                ));
            }
        };
        let n = self.try_array_length(id)?;
        Ok(Value::Number(n as f64))
    }

    pub fn array_length_writable_via(&mut self, target_v: &Value) -> Result<Value, RuntimeError> {
        let id = match target_v {
            Value::Object(id) => *id,
            _ => {
                return Err(RuntimeError::TypeError(
                    "array_length_writable_via: target is not an Array".into(),
                ));
            }
        };
        Ok(Value::Boolean(
            self.obj(id)
                .get_own("length")
                .map(|d| d.writable)
                .unwrap_or(true),
        ))
    }

    pub fn array_length_set_internal_via(
        &mut self,
        target_v: &Value,
        new_len_v: &Value,
        writable_v: &Value,
    ) -> Result<Value, RuntimeError> {
        array_length_set_internal_via(self, target_v, new_len_v, writable_v)
    }

    pub(super) fn array_set_length_define_property_via(
        &mut self,
        target: ObjectRef,
        desc_id: ObjectRef,
    ) -> Result<Value, RuntimeError> {

        let prevalidated_len_v = if self.has_property(desc_id, "value") {
            let raw_value = self.read_property(desc_id, "value")?;
            let n1 = self.coerce_to_number(&raw_value)?;
            let new_len = crate::abstract_ops::to_uint32(n1);
            let number_len = self.coerce_to_number(&raw_value)?;
            if (new_len as f64) != number_len {
                return Err(RuntimeError::RangeError("Invalid array length".into()));
            }
            Some(Value::Number(new_len as f64))
        } else {
            None
        };
        if self.has_property(desc_id, "configurable")
            && crate::abstract_ops::to_boolean(&self.read_property(desc_id, "configurable")?)
        {
            return Err(RuntimeError::TypeError(
                "Array length: configurable is false".into(),
            ));
        }
        if self.has_property(desc_id, "enumerable")
            && crate::abstract_ops::to_boolean(&self.read_property(desc_id, "enumerable")?)
        {
            return Err(RuntimeError::TypeError(
                "Array length: enumerable is false".into(),
            ));
        }
        if self.has_property(desc_id, "get") || self.has_property(desc_id, "set") {
            return Err(RuntimeError::TypeError(
                "Array length cannot be accessor".into(),
            ));
        }

        let old_len = self.try_array_length(target)?;
        let cur_writable = self
            .obj(target)
            .get_own("length")
            .map(|d| d.writable)
            .unwrap_or(true);
        let requested_writable = if self.has_property(desc_id, "writable") {
            Some(crate::abstract_ops::to_boolean(
                &self.read_property(desc_id, "writable")?,
            ))
        } else {
            None
        };

        if !self.has_property(desc_id, "value") {
            if let Some(new_writable) = requested_writable {
                if !cur_writable && new_writable {
                    return Err(RuntimeError::TypeError(
                        "Cannot promote Array length to writable".into(),
                    ));
                }
                self.array_length_set_internal_via(
                    &Value::Object(target),
                    &Value::Number(old_len as f64),
                    &Value::Boolean(new_writable),
                )?;
            }
            return Ok(Value::Object(target));
        }

        let new_len_v = prevalidated_len_v
            .expect("has_property(value) was true above, so prevalidated_len_v is Some");
        let new_len = match new_len_v {
            Value::Number(n) => n as usize,
            _ => 0,
        };
        if !cur_writable && new_len != old_len {
            return Err(RuntimeError::TypeError(
                "Cannot change non-writable Array length".into(),
            ));
        }

        if !cur_writable && requested_writable == Some(true) {
            return Err(RuntimeError::TypeError(
                "Cannot promote Array length to writable".into(),
            ));
        }

        let new_writable = requested_writable.unwrap_or(cur_writable);
        if new_len < old_len {
            {
                let o = self.obj_mut(target);
                if o.array_packed {
                    o.truncate_packed_doubles(new_len.min(o.dense_doubles.len()));
                }
                if o.array_dense {
                    o.dense_elements
                        .truncate(new_len.min(o.dense_elements.len()));
                }
            }
            let mut present_indices: Vec<(usize, String, bool)> = self
                .obj(target)
                .properties
                .iter()
                .filter_map(|(key, desc)| match key {
                    crate::value::PropertyKey::String(s) => {
                        let idx = Self::canonical_array_index_key(s)?;
                        if idx >= new_len && idx < old_len {
                            Some((idx, s.clone(), desc.configurable))
                        } else {
                            None
                        }
                    }
                    crate::value::PropertyKey::Symbol(_) => None,
                })
                .collect();
            present_indices.sort_by(|a, b| b.0.cmp(&a.0));
            for (idx, key, configurable) in present_indices {
                if !configurable {

                    self.array_length_set_internal_via(
                        &Value::Object(target),
                        &Value::Number((idx + 1) as f64),
                        &Value::Boolean(new_writable),
                    )?;
                    return Err(RuntimeError::TypeError(
                        "Cannot truncate Array: non-configurable element".into(),
                    ));
                }
                self.obj_mut(target).remove_str(&key);
            }
        }

        self.array_length_set_internal_via(
            &Value::Object(target),
            &Value::Number(new_len as f64),
            &Value::Boolean(new_writable),
        )?;
        Ok(Value::Object(target))
    }
}
