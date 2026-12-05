use super::Runtime;

impl Runtime {
    pub(crate) fn initialize_ihi_intrinsic_identities(&mut self) {
        use crate::interp_ic_table::{IhiCachedField, IhiReceiverKind, IHI_TABLE};
        use crate::value::Value;

        let date_proto = match self.global_get("Date") {
            Value::Object(id) => self.obj(id).get_own("prototype").and_then(|desc| {
                if let Value::Object(proto) = desc.value {
                    Some(proto)
                } else {
                    None
                }
            }),
            _ => None,
        };
        let object_ctor = match self.global_get("Object") {
            Value::Object(id) => Some(id),
            _ => None,
        };
        for entry in IHI_TABLE {
            let owner = if entry.cached_id_field == IhiCachedField::ObjectKeys {
                object_ctor
            } else {
                match entry.receiver {
                    IhiReceiverKind::String => self.string_prototype,
                    IhiReceiverKind::Array => self.array_prototype,
                    IhiReceiverKind::RegExp => self.regexp_prototype,
                    IhiReceiverKind::Date => date_proto,
                    IhiReceiverKind::Buffer => self.intrinsic_buffer_prototype_id,
                    IhiReceiverKind::Number => None,
                }
            };
            let identity = owner
                .and_then(|id| self.obj(id).get_own(entry.key))
                .and_then(|desc| {
                    if desc.getter.is_none() && desc.setter.is_none() {
                        if let Value::Object(id) = desc.value {
                            return Some(id);
                        }
                    }
                    None
                });
            if let Some(id) = identity {
                self.ihi_set_cached(entry.cached_id_field, id);
            }
        }
    }

    pub fn ihi_get_cached(
        &self,
        field: crate::interp_ic_table::IhiCachedField,
    ) -> Option<rusty_js_gc::ObjectId> {
        use crate::interp_ic_table::IhiCachedField as F;
        match field {
            F::StringCharCodeAt => self.intrinsic_string_charcodeat_id,
            F::StringCharAt => self.intrinsic_string_charat_id,
            F::BufferGeneric => None,
            F::BufferWriteUInt8 => self.intrinsic_buffer_write_u8_id,
            F::BufferWriteInt8 => self.intrinsic_buffer_write_i8_id,
            F::BufferReadUInt8 => self.intrinsic_buffer_read_u8_id,
            F::BufferReadInt8 => self.intrinsic_buffer_read_i8_id,
            F::BufferWriteUInt16BE => self.intrinsic_buffer_write_u16be_id,
            F::BufferWriteUInt16LE => self.intrinsic_buffer_write_u16le_id,
            F::BufferWriteInt16BE => self.intrinsic_buffer_write_i16be_id,
            F::BufferWriteInt16LE => self.intrinsic_buffer_write_i16le_id,
            F::BufferReadUInt16BE => self.intrinsic_buffer_read_u16be_id,
            F::BufferReadUInt16LE => self.intrinsic_buffer_read_u16le_id,
            F::BufferReadInt16BE => self.intrinsic_buffer_read_i16be_id,
            F::BufferReadInt16LE => self.intrinsic_buffer_read_i16le_id,
            F::BufferWriteUInt32BE => self.intrinsic_buffer_write_u32be_id,
            F::BufferReadUInt32BE => self.intrinsic_buffer_read_u32be_id,
            F::BufferWriteUInt32LE => self.intrinsic_buffer_write_u32le_id,
            F::BufferWriteInt32BE => self.intrinsic_buffer_write_i32be_id,
            F::BufferWriteInt32LE => self.intrinsic_buffer_write_i32le_id,
            F::BufferReadUInt32LE => self.intrinsic_buffer_read_u32le_id,
            F::BufferReadInt32BE => self.intrinsic_buffer_read_i32be_id,
            F::BufferReadInt32LE => self.intrinsic_buffer_read_i32le_id,
            F::BufferWriteFloatBE => self.intrinsic_buffer_write_f32be_id,
            F::BufferWriteFloatLE => self.intrinsic_buffer_write_f32le_id,
            F::BufferWriteDoubleBE => self.intrinsic_buffer_write_f64be_id,
            F::BufferWriteDoubleLE => self.intrinsic_buffer_write_f64le_id,
            F::BufferReadFloatBE => self.intrinsic_buffer_read_f32be_id,
            F::BufferReadFloatLE => self.intrinsic_buffer_read_f32le_id,
            F::BufferReadDoubleBE => self.intrinsic_buffer_read_f64be_id,
            F::BufferReadDoubleLE => self.intrinsic_buffer_read_f64le_id,
            F::BufferWriteBigUInt64BE => self.intrinsic_buffer_write_big_u64be_id,
            F::BufferWriteBigUInt64LE => self.intrinsic_buffer_write_big_u64le_id,
            F::BufferWriteBigInt64BE => self.intrinsic_buffer_write_big_i64be_id,
            F::BufferWriteBigInt64LE => self.intrinsic_buffer_write_big_i64le_id,
            F::BufferReadBigUInt64BE => self.intrinsic_buffer_read_big_u64be_id,
            F::BufferReadBigUInt64LE => self.intrinsic_buffer_read_big_u64le_id,
            F::BufferReadBigInt64BE => self.intrinsic_buffer_read_big_i64be_id,
            F::BufferReadBigInt64LE => self.intrinsic_buffer_read_big_i64le_id,
            F::StringToLowerCase => self.intrinsic_string_to_lower_case_id,
            F::StringTrim => self.intrinsic_string_trim_id,
            F::StringIndexOf => self.intrinsic_string_index_of_id,
            F::ArrayIndexOf => self.intrinsic_array_index_of_id,
            F::ArrayPush => self.intrinsic_array_push_id,
            F::ObjectKeys => self.intrinsic_object_keys_id,
            F::StringCodePointAt => self.intrinsic_string_code_point_at_id,
            F::StringToUpperCase => self.intrinsic_string_to_upper_case_id,
            F::StringStartsWith => self.intrinsic_string_starts_with_id,
            F::StringEndsWith => self.intrinsic_string_ends_with_id,
            F::StringIncludes => self.intrinsic_string_includes_id,
            F::RegexpExec => self.intrinsic_regexp_exec_ihi_id,
            F::RegexpTest => self.intrinsic_regexp_test_ihi_id,
            F::DateGetTime => self.intrinsic_date_get_time_id,
            F::DateGetTimezoneOffset => self.intrinsic_date_get_timezone_offset_id,
            F::DateSetTime => self.intrinsic_date_set_time_id,
        }
    }

    pub fn ihi_set_cached(
        &mut self,
        field: crate::interp_ic_table::IhiCachedField,
        id: rusty_js_gc::ObjectId,
    ) {
        use crate::interp_ic_table::IhiCachedField as F;
        match field {
            F::StringCharCodeAt => self.intrinsic_string_charcodeat_id = Some(id),
            F::StringCharAt => self.intrinsic_string_charat_id = Some(id),
            F::BufferGeneric => {}
            F::BufferWriteUInt8 => self.intrinsic_buffer_write_u8_id = Some(id),
            F::BufferWriteInt8 => self.intrinsic_buffer_write_i8_id = Some(id),
            F::BufferReadUInt8 => self.intrinsic_buffer_read_u8_id = Some(id),
            F::BufferReadInt8 => self.intrinsic_buffer_read_i8_id = Some(id),
            F::BufferWriteUInt16BE => self.intrinsic_buffer_write_u16be_id = Some(id),
            F::BufferWriteUInt16LE => self.intrinsic_buffer_write_u16le_id = Some(id),
            F::BufferWriteInt16BE => self.intrinsic_buffer_write_i16be_id = Some(id),
            F::BufferWriteInt16LE => self.intrinsic_buffer_write_i16le_id = Some(id),
            F::BufferReadUInt16BE => self.intrinsic_buffer_read_u16be_id = Some(id),
            F::BufferReadUInt16LE => self.intrinsic_buffer_read_u16le_id = Some(id),
            F::BufferReadInt16BE => self.intrinsic_buffer_read_i16be_id = Some(id),
            F::BufferReadInt16LE => self.intrinsic_buffer_read_i16le_id = Some(id),
            F::BufferWriteUInt32BE => self.intrinsic_buffer_write_u32be_id = Some(id),
            F::BufferReadUInt32BE => self.intrinsic_buffer_read_u32be_id = Some(id),
            F::BufferWriteUInt32LE => self.intrinsic_buffer_write_u32le_id = Some(id),
            F::BufferWriteInt32BE => self.intrinsic_buffer_write_i32be_id = Some(id),
            F::BufferWriteInt32LE => self.intrinsic_buffer_write_i32le_id = Some(id),
            F::BufferReadUInt32LE => self.intrinsic_buffer_read_u32le_id = Some(id),
            F::BufferReadInt32BE => self.intrinsic_buffer_read_i32be_id = Some(id),
            F::BufferReadInt32LE => self.intrinsic_buffer_read_i32le_id = Some(id),
            F::BufferWriteFloatBE => self.intrinsic_buffer_write_f32be_id = Some(id),
            F::BufferWriteFloatLE => self.intrinsic_buffer_write_f32le_id = Some(id),
            F::BufferWriteDoubleBE => self.intrinsic_buffer_write_f64be_id = Some(id),
            F::BufferWriteDoubleLE => self.intrinsic_buffer_write_f64le_id = Some(id),
            F::BufferReadFloatBE => self.intrinsic_buffer_read_f32be_id = Some(id),
            F::BufferReadFloatLE => self.intrinsic_buffer_read_f32le_id = Some(id),
            F::BufferReadDoubleBE => self.intrinsic_buffer_read_f64be_id = Some(id),
            F::BufferReadDoubleLE => self.intrinsic_buffer_read_f64le_id = Some(id),
            F::BufferWriteBigUInt64BE => self.intrinsic_buffer_write_big_u64be_id = Some(id),
            F::BufferWriteBigUInt64LE => self.intrinsic_buffer_write_big_u64le_id = Some(id),
            F::BufferWriteBigInt64BE => self.intrinsic_buffer_write_big_i64be_id = Some(id),
            F::BufferWriteBigInt64LE => self.intrinsic_buffer_write_big_i64le_id = Some(id),
            F::BufferReadBigUInt64BE => self.intrinsic_buffer_read_big_u64be_id = Some(id),
            F::BufferReadBigUInt64LE => self.intrinsic_buffer_read_big_u64le_id = Some(id),
            F::BufferReadBigInt64BE => self.intrinsic_buffer_read_big_i64be_id = Some(id),
            F::BufferReadBigInt64LE => self.intrinsic_buffer_read_big_i64le_id = Some(id),
            F::StringToLowerCase => self.intrinsic_string_to_lower_case_id = Some(id),
            F::StringTrim => self.intrinsic_string_trim_id = Some(id),
            F::StringIndexOf => self.intrinsic_string_index_of_id = Some(id),
            F::ArrayIndexOf => self.intrinsic_array_index_of_id = Some(id),
            F::ArrayPush => self.intrinsic_array_push_id = Some(id),
            F::ObjectKeys => self.intrinsic_object_keys_id = Some(id),
            F::StringCodePointAt => self.intrinsic_string_code_point_at_id = Some(id),
            F::StringToUpperCase => self.intrinsic_string_to_upper_case_id = Some(id),
            F::StringStartsWith => self.intrinsic_string_starts_with_id = Some(id),
            F::StringEndsWith => self.intrinsic_string_ends_with_id = Some(id),
            F::StringIncludes => self.intrinsic_string_includes_id = Some(id),
            F::RegexpExec => self.intrinsic_regexp_exec_ihi_id = Some(id),
            F::RegexpTest => self.intrinsic_regexp_test_ihi_id = Some(id),
            F::DateGetTime => self.intrinsic_date_get_time_id = Some(id),
            F::DateGetTimezoneOffset => self.intrinsic_date_get_timezone_offset_id = Some(id),
            F::DateSetTime => self.intrinsic_date_set_time_id = Some(id),
        }
    }
}
