pub(super) fn jit_ic_for_interpreter_cached_method(ihi_entry_idx: u8) -> Option<u8> {

    let key = match ihi_entry_idx {
        1 => "test",
        5 => "charCodeAt",
        10 => "writeUInt8",
        11 => "writeUInt16BE",
        12 => "writeUInt16LE",
        13 => "writeUInt32BE",
        14 => "writeUInt32LE",
        20 => "readUInt8",
        21 => "readUInt16BE",
        22 => "readUInt16LE",
        23 => "readUInt32BE",
        24 => "readUInt32LE",
        28 => "readInt32BE",
        _ => return None,
    };
    crate::ic_table::lookup_by_key(key).and_then(|idx| {
        matches!(
            crate::ic_table::IC_TABLE[idx as usize].kind,
            crate::ic_table::IcEntryKind::MethodCall { .. }
        )
        .then_some(idx)
    })
}

pub(super) fn buffer_uint_write_method_bridge_symbol(key: &str) -> Option<&'static str> {
    match key {
        "writeUInt8" => Some("jit_buffer_write_u8_u32_offset"),
        "writeUInt16BE" => Some("jit_buffer_write_u16be_u32_offset"),
        "writeUInt16LE" => Some("jit_buffer_write_u16le_u32_offset"),
        "writeUInt32BE" => Some("jit_buffer_write_u32be_u32_offset"),
        "writeUInt32LE" => Some("jit_buffer_write_u32le_u32_offset"),
        _ => None,
    }
}

pub(super) fn buffer_numeric_read_method_bridge_symbol(key: &str) -> Option<&'static str> {
    match key {
        "readUInt8" => Some("jit_buffer_read_u8_integer_offset"),
        "readUInt16BE" => Some("jit_buffer_read_u16be_integer_offset"),
        "readUInt16LE" => Some("jit_buffer_read_u16le_integer_offset"),
        "readUInt32BE" => Some("jit_buffer_read_u32be_integer_offset"),
        "readUInt32LE" => Some("jit_buffer_read_u32le_integer_offset"),
        "readInt32BE" => Some("jit_buffer_read_i32be_integer_offset"),
        _ => None,
    }
}
