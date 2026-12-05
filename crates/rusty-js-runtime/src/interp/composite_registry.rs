use super::{Runtime, RuntimeError};
use crate::abstract_ops::to_boolean;
use crate::value::{InternalKind, Object, ObjectRef, PropertyDescriptor, PropertyKey, Value};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct CompositeKey(pub(super) Vec<CompositeEntryKey>);

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct CompositeEntryKey {
    pub(super) property: String,
    pub(super) value: CompositeValueKey,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) enum CompositeValueKey {
    Undefined,
    Null,
    Boolean(bool),
    Number(u64),
    String(String),
    BigInt(String),
    Symbol(usize),
    Object(ObjectRef),
}

impl Runtime {
    pub(crate) fn is_composite_object(&self, id: ObjectRef) -> bool {
        matches!(self.obj(id).internal_kind, InternalKind::Composite)
    }

    pub(crate) fn composite_from_intrinsic_args(
        &mut self,
        args: &[Value],
    ) -> Result<Value, RuntimeError> {
        let input = args.first().cloned().unwrap_or(Value::Undefined);
        let Value::Object(input_id) = input.clone() else {
            return Err(RuntimeError::TypeError(
                "Composite: input must be an object".into(),
            ));
        };
        if self.is_composite_object(input_id) {
            return Ok(input);
        }

        let _preserve_negative_zero = if let Some(options) = args.get(1) {
            if matches!(options, Value::Undefined | Value::Null) {
                false
            } else {
                to_boolean(&self.spec_get(options, "preserveNegativeZero")?)
            }
        } else {
            false
        };

        let own_keys = self.reflect_own_keys_via(&input)?;
        let Value::Object(own_keys_id) = own_keys else {
            return Err(RuntimeError::TypeError(
                "Composite: [[OwnPropertyKeys]] returned non-object".into(),
            ));
        };

        let mut entries: Vec<(String, Value, CompositeValueKey)> = Vec::new();
        let key_count = self.array_length(own_keys_id);
        for index in 0..key_count {
            let key = self.object_get(own_keys_id, &index.to_string());
            let desc = self.object_get_own_property_descriptor_via(&input, &key)?;
            let Value::Object(desc_id) = desc else {
                continue;
            };
            if !to_boolean(&self.spec_get(&Value::Object(desc_id), "enumerable")?) {
                continue;
            }
            match key {
                Value::String(name) => {
                    let value = self.spec_get(&input, name.as_str())?;
                    let composite_value_key =
                        Self::composite_value_key(&value, _preserve_negative_zero);
                    entries.push((name.as_str().to_string(), value, composite_value_key));
                }
                Value::Symbol(_) => {
                    return Err(RuntimeError::TypeError(
                        "Composite: enumerable symbol keys are not supported".into(),
                    ));
                }
                _ => {}
            }
        }

        entries.sort_by(|(left, _, _), (right, _, _)| {
            let left_index = canonical_array_index(left);
            let right_index = canonical_array_index(right);
            match (left_index, right_index) {
                (Some(left), Some(right)) => left.cmp(&right),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => left.as_bytes().cmp(right.as_bytes()),
            }
        });

        let key = CompositeKey(
            entries
                .iter()
                .map(|(property, _, value)| CompositeEntryKey {
                    property: property.clone(),
                    value: value.clone(),
                })
                .collect(),
        );
        if let Some(existing) = self.composite_registry.get(&key).copied() {
            if self
                .heap
                .get(existing)
                .is_some_and(|object| matches!(object.internal_kind, InternalKind::Composite))
            {
                return Ok(Value::Object(existing));
            }
        }

        let composite_id = self.alloc_object(Object {
            proto: None,
            extensible: false,
            internal_kind: InternalKind::Composite,
            ..Default::default()
        });
        for (name, value, _) in entries {
            self.obj_mut(composite_id).dict_mut().insert(
                PropertyKey::String(name),
                PropertyDescriptor {
                    value,
                    writable: false,
                    enumerable: true,
                    configurable: false,
                    getter: None,
                    setter: None,
                },
            );
        }
        self.composite_registry.insert(key, composite_id);
        Ok(Value::Object(composite_id))
    }

    fn composite_value_key(value: &Value, preserve_negative_zero: bool) -> CompositeValueKey {
        match value {
            Value::Undefined => CompositeValueKey::Undefined,
            Value::Null => CompositeValueKey::Null,
            Value::Boolean(value) => CompositeValueKey::Boolean(*value),
            Value::Number(value) => {
                let bits = if value.is_nan() {
                    f64::NAN.to_bits()
                } else if *value == 0.0 && (!preserve_negative_zero || value.is_sign_positive()) {
                    0.0f64.to_bits()
                } else {
                    value.to_bits()
                };
                CompositeValueKey::Number(bits)
            }
            Value::String(value) => CompositeValueKey::String(value.as_str().to_string()),
            Value::BigInt(value) => CompositeValueKey::BigInt(value.to_decimal()),
            Value::Symbol(value) => CompositeValueKey::Symbol(std::rc::Rc::as_ptr(value) as usize),
            Value::Object(value) => CompositeValueKey::Object(*value),
        }
    }
}

fn canonical_array_index(key: &str) -> Option<u32> {
    if key.is_empty() || key.len() > 10 {
        return None;
    }
    if key.len() > 1 && key.as_bytes().first() == Some(&b'0') {
        return None;
    }
    let value = key.parse::<u32>().ok()?;
    if value == u32::MAX || value.to_string() != key {
        return None;
    }
    Some(value)
}
