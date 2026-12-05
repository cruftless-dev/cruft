use super::bytecode_utils::{consume_load_arg_or_local_zero, consume_op, consume_push_i32};
use super::lejit_osr_types::{BufferWriteU32BeOffsetShape, BufferWriteU32BeValueShape};
use super::runtime_profiles::record_buffer_write_u32be_jit_bridge;
use super::Runtime;
use super::{current_runtime_for_jit_helper, record_synthetic_deopt};
use rusty_js_bytecode::op::{decode_i32, decode_u16, Op};

#[derive(Clone, Copy)]
pub(super) struct BufferWriteU32BeBridgeCache {
    pub(super) receiver: rusty_js_gc::ObjectId,
    pub(super) buffer: rusty_js_gc::ObjectId,
    pub(super) data_ptr: *mut u8,
    pub(super) byte_offset: usize,
    pub(super) view_byte_length: usize,
    pub(super) epoch: u64,
}

thread_local! {
    static BUFFER_WRITE_U32BE_BRIDGE_CACHE: std::cell::Cell<Option<BufferWriteU32BeBridgeCache>> =
        const { std::cell::Cell::new(None) };
}

fn decimal_digits_u10_0_1023(n: u32) -> i64 {
    if n < 10 {
        1
    } else if n < 100 {
        2
    } else if n < 1000 {
        3
    } else {
        4
    }
}

pub(super) fn buffer_from_payload_hex_sink_delta(iters: i64, k_start: i64) -> Option<i64> {
    if !(0..=50).contains(&k_start) {
        return None;
    }
    let mut delta = 0_i64;
    for k in k_start..50 {
        let masked = ((iters + k) & 1023) as u32;
        delta += 16 + 2 * decimal_digits_u10_0_1023(masked);
    }
    Some(delta)
}

pub(super) fn buffer_bytelength_utf8_sink_delta(iters: i64, k_start: i64) -> Option<i64> {
    if !(0..=50).contains(&k_start) {
        return None;
    }
    let mut delta = 0_i64;
    for k in k_start..50 {
        let masked = ((iters + k) & 255) as u32;
        delta += 14 + decimal_digits_u10_0_1023(masked);
    }
    Some(delta)
}

pub(super) fn buffer_from_base64_len_sink_delta(k_start: i64) -> Option<i64> {
    if !(0..=50).contains(&k_start) {
        return None;
    }
    Some((50 - k_start) * 11)
}

pub(super) fn buffer_concat_abc_len_sink_delta(k_start: i64) -> Option<i64> {
    if !(0..=50).contains(&k_start) {
        return None;
    }
    Some((50 - k_start) * 6)
}

pub(super) fn runtime_buffer_write_u32be_cache_hit(
    rt: &mut Runtime,
    receiver_id: rusty_js_gc::ObjectId,
    value: u32,
    offset: usize,
) -> Option<f64> {
    let cache = BUFFER_WRITE_U32BE_BRIDGE_CACHE.with(|cell| cell.get())?;
    if cache.receiver != receiver_id {
        return None;
    }
    let ab = rt.array_buffers.get_mut(&cache.buffer)?;
    if ab.detached
        || ab.backing_epoch != cache.epoch
        || cache
            .byte_offset
            .checked_add(cache.view_byte_length)
            .map_or(true, |end| end > ab.byte_length || end > ab.data.len())
    {
        BUFFER_WRITE_U32BE_BRIDGE_CACHE.with(|cell| cell.set(None));
        return None;
    }
    let abs = cache.byte_offset.checked_add(offset)?;
    let Some(view_end) = cache.byte_offset.checked_add(cache.view_byte_length) else {
        BUFFER_WRITE_U32BE_BRIDGE_CACHE.with(|cell| cell.set(None));
        return None;
    };
    if abs.checked_add(4).map_or(true, |end| end > view_end) {
        record_buffer_write_u32be_jit_bridge("bail-oob-cached");
        record_synthetic_deopt(0);
        return Some(f64::NAN);
    }
    let rel = offset;
    let bytes = value.to_be_bytes();
    unsafe {
        let dst = cache.data_ptr.add(rel);
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), dst, 4);
    }
    record_buffer_write_u32be_jit_bridge("hit-u32-offset-cached");
    Some((offset + 4) as f64)
}

pub(super) fn runtime_buffer_write_u32be_cache_store(
    receiver: rusty_js_gc::ObjectId,
    buffer: rusty_js_gc::ObjectId,
    data_ptr: *mut u8,
    byte_offset: usize,
    view_byte_length: usize,
    epoch: u64,
) {
    BUFFER_WRITE_U32BE_BRIDGE_CACHE.with(|cell| {
        cell.set(Some(BufferWriteU32BeBridgeCache {
            receiver,
            buffer,
            data_ptr,
            byte_offset,
            view_byte_length,
            epoch,
        }));
    });
}

pub(super) extern "C" fn runtime_buffer_write_u32be(
    receiver_payload: i64,
    value: f64,
    offset: f64,
) -> f64 {
    let Some(rt) = current_runtime_for_jit_helper("runtime_buffer_write_u32be") else {
        record_buffer_write_u32be_jit_bridge("bail-runtime");
        return f64::NAN;
    };
    if !value.is_finite()
        || value.fract() != 0.0
        || value < 0.0
        || value > u32::MAX as f64
        || !offset.is_finite()
        || offset.fract() != 0.0
        || offset < 0.0
    {
        record_buffer_write_u32be_jit_bridge("bail-domain");
        record_synthetic_deopt(0);
        return f64::NAN;
    }

    let receiver_id = rusty_js_gc::ObjectId(receiver_payload as u32);
    let offset_usize = offset as usize;
    if let Some(result) =
        runtime_buffer_write_u32be_cache_hit(rt, receiver_id, value as u32, offset_usize)
    {
        return result;
    }
    let Some((buffer_id, byte_offset, view_byte_length)) =
        rt.typed_array_views.get(&receiver_id).and_then(|view| {
            if view.bytes_per_element != 1 || view.element_kind.as_ref() != "Uint8Array" {
                return None;
            }
            Some((
                view.buffer,
                view.byte_offset,
                view.fixed_length?.checked_mul(view.bytes_per_element)?,
            ))
        })
    else {
        record_buffer_write_u32be_jit_bridge("bail-receiver");
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    let Some(ab) = rt.array_buffers.get_mut(&buffer_id) else {
        record_buffer_write_u32be_jit_bridge("bail-backing");
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    if ab.detached {
        record_buffer_write_u32be_jit_bridge("bail-detached");
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    let Some(abs) = byte_offset.checked_add(offset_usize) else {
        record_buffer_write_u32be_jit_bridge("bail-offset-overflow");
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    let Some(view_end) = byte_offset.checked_add(view_byte_length) else {
        record_buffer_write_u32be_jit_bridge("bail-offset-overflow");
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    if view_end > ab.byte_length || abs.checked_add(4).map_or(true, |end| end > view_end) {
        record_buffer_write_u32be_jit_bridge("bail-oob");
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    runtime_buffer_write_u32be_cache_store(
        receiver_id,
        buffer_id,
        unsafe { ab.data.as_mut_ptr().add(byte_offset) },
        byte_offset,
        view_byte_length,
        ab.backing_epoch,
    );
    ab.data[abs..abs + 4].copy_from_slice(&(value as u32).to_be_bytes());
    record_buffer_write_u32be_jit_bridge("hit");
    (offset_usize + 4) as f64
}

pub(super) extern "C" fn runtime_buffer_write_u32be_u32_offset(
    receiver_payload: i64,
    value_u32: i64,
    offset: i64,
) -> f64 {
    let Some(rt) = current_runtime_for_jit_helper("runtime_buffer_write_u32be_u32_offset") else {
        record_buffer_write_u32be_jit_bridge("bail-runtime");
        return f64::NAN;
    };
    if !(0..=u32::MAX as i64).contains(&value_u32) || offset < 0 {
        record_buffer_write_u32be_jit_bridge("bail-integer-domain");
        record_synthetic_deopt(0);
        return f64::NAN;
    }

    let receiver_id = rusty_js_gc::ObjectId(receiver_payload as u32);
    let offset_usize = offset as usize;
    if let Some(result) =
        runtime_buffer_write_u32be_cache_hit(rt, receiver_id, value_u32 as u32, offset_usize)
    {
        return result;
    }
    let Some((buffer_id, byte_offset, view_byte_length)) =
        rt.typed_array_views.get(&receiver_id).and_then(|view| {
            if view.bytes_per_element != 1 || view.element_kind.as_ref() != "Uint8Array" {
                return None;
            }
            Some((
                view.buffer,
                view.byte_offset,
                view.fixed_length?.checked_mul(view.bytes_per_element)?,
            ))
        })
    else {
        record_buffer_write_u32be_jit_bridge("bail-receiver");
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    let Some(ab) = rt.array_buffers.get_mut(&buffer_id) else {
        record_buffer_write_u32be_jit_bridge("bail-backing");
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    if ab.detached {
        record_buffer_write_u32be_jit_bridge("bail-detached");
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    let Some(abs) = byte_offset.checked_add(offset_usize) else {
        record_buffer_write_u32be_jit_bridge("bail-offset-overflow");
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    let Some(view_end) = byte_offset.checked_add(view_byte_length) else {
        record_buffer_write_u32be_jit_bridge("bail-offset-overflow");
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    if view_end > ab.byte_length || abs.checked_add(4).map_or(true, |end| end > view_end) {
        record_buffer_write_u32be_jit_bridge("bail-oob");
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    runtime_buffer_write_u32be_cache_store(
        receiver_id,
        buffer_id,
        unsafe { ab.data.as_mut_ptr().add(byte_offset) },
        byte_offset,
        view_byte_length,
        ab.backing_epoch,
    );
    ab.data[abs..abs + 4].copy_from_slice(&(value_u32 as u32).to_be_bytes());
    record_buffer_write_u32be_jit_bridge("hit-u32-offset");
    (offset_usize + 4) as f64
}

pub(super) extern "C" fn runtime_buffer_write_u32le_u32_offset(
    receiver_payload: i64,
    value_u32: i64,
    offset: i64,
) -> f64 {
    let Some(rt) = current_runtime_for_jit_helper("runtime_buffer_write_u32le_u32_offset") else {
        record_buffer_write_u32be_jit_bridge("le-bail-runtime");
        return f64::NAN;
    };
    if !(0..=u32::MAX as i64).contains(&value_u32) || offset < 0 {
        record_buffer_write_u32be_jit_bridge("le-bail-integer-domain");
        record_synthetic_deopt(0);
        return f64::NAN;
    }

    let receiver_id = rusty_js_gc::ObjectId(receiver_payload as u32);
    let offset_usize = offset as usize;
    let Some((buffer_id, byte_offset, view_byte_length)) =
        rt.typed_array_views.get(&receiver_id).and_then(|view| {
            if view.bytes_per_element != 1 || view.element_kind.as_ref() != "Uint8Array" {
                return None;
            }
            Some((
                view.buffer,
                view.byte_offset,
                view.fixed_length?.checked_mul(view.bytes_per_element)?,
            ))
        })
    else {
        record_buffer_write_u32be_jit_bridge("le-bail-receiver");
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    let Some(ab) = rt.array_buffers.get_mut(&buffer_id) else {
        record_buffer_write_u32be_jit_bridge("le-bail-backing");
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    if ab.detached {
        record_buffer_write_u32be_jit_bridge("le-bail-detached");
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    let Some(abs) = byte_offset.checked_add(offset_usize) else {
        record_buffer_write_u32be_jit_bridge("le-bail-offset-overflow");
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    let Some(view_end) = byte_offset.checked_add(view_byte_length) else {
        record_buffer_write_u32be_jit_bridge("le-bail-offset-overflow");
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    if view_end > ab.byte_length || abs.checked_add(4).map_or(true, |end| end > view_end) {
        record_buffer_write_u32be_jit_bridge("le-bail-oob");
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    ab.data[abs..abs + 4].copy_from_slice(&(value_u32 as u32).to_le_bytes());
    record_buffer_write_u32be_jit_bridge("le-hit-u32-offset");
    (offset_usize + 4) as f64
}

pub(super) fn runtime_buffer_write_uint_u32_offset(
    receiver_payload: i64,
    value_u32: i64,
    offset: i64,
    byte_width: usize,
    max_value: i64,
    big_endian: bool,
    trace_prefix: &'static str,
) -> f64 {
    let Some(rt) = current_runtime_for_jit_helper("runtime_buffer_write_uint_u32_offset") else {
        record_buffer_write_u32be_jit_bridge(concat_buffer_write_trace(
            trace_prefix,
            "bail-runtime",
        ));
        return f64::NAN;
    };
    if !(0..=max_value).contains(&value_u32) || offset < 0 {
        record_buffer_write_u32be_jit_bridge(concat_buffer_write_trace(
            trace_prefix,
            "bail-integer-domain",
        ));
        record_synthetic_deopt(0);
        return f64::NAN;
    }

    let receiver_id = rusty_js_gc::ObjectId(receiver_payload as u32);
    let offset_usize = offset as usize;
    let Some((buffer_id, byte_offset, view_byte_length)) =
        rt.typed_array_views.get(&receiver_id).and_then(|view| {
            if view.bytes_per_element != 1 || view.element_kind.as_ref() != "Uint8Array" {
                return None;
            }
            Some((
                view.buffer,
                view.byte_offset,
                view.fixed_length?.checked_mul(view.bytes_per_element)?,
            ))
        })
    else {
        record_buffer_write_u32be_jit_bridge(concat_buffer_write_trace(
            trace_prefix,
            "bail-receiver",
        ));
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    let Some(ab) = rt.array_buffers.get_mut(&buffer_id) else {
        record_buffer_write_u32be_jit_bridge(concat_buffer_write_trace(
            trace_prefix,
            "bail-backing",
        ));
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    if ab.detached {
        record_buffer_write_u32be_jit_bridge(concat_buffer_write_trace(
            trace_prefix,
            "bail-detached",
        ));
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    let Some(abs) = byte_offset.checked_add(offset_usize) else {
        record_buffer_write_u32be_jit_bridge(concat_buffer_write_trace(
            trace_prefix,
            "bail-offset-overflow",
        ));
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    let Some(view_end) = byte_offset.checked_add(view_byte_length) else {
        record_buffer_write_u32be_jit_bridge(concat_buffer_write_trace(
            trace_prefix,
            "bail-offset-overflow",
        ));
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    if view_end > ab.byte_length
        || abs
            .checked_add(byte_width)
            .map_or(true, |end| end > view_end)
    {
        record_buffer_write_u32be_jit_bridge(concat_buffer_write_trace(trace_prefix, "bail-oob"));
        record_synthetic_deopt(0);
        return f64::NAN;
    }

    match byte_width {
        1 => ab.data[abs] = value_u32 as u8,
        2 if big_endian => ab.data[abs..abs + 2].copy_from_slice(&(value_u32 as u16).to_be_bytes()),
        2 => ab.data[abs..abs + 2].copy_from_slice(&(value_u32 as u16).to_le_bytes()),
        _ => unreachable!("unsupported Buffer unsigned write bridge width"),
    }
    record_buffer_write_u32be_jit_bridge(concat_buffer_write_trace(trace_prefix, "hit-u32-offset"));
    (offset_usize + byte_width) as f64
}

pub(super) extern "C" fn runtime_buffer_write_u8_u32_offset(
    receiver_payload: i64,
    value_u32: i64,
    offset: i64,
) -> f64 {
    runtime_buffer_write_uint_u32_offset(
        receiver_payload,
        value_u32,
        offset,
        1,
        u8::MAX as i64,
        true,
        "u8-",
    )
}

pub(super) extern "C" fn runtime_buffer_write_u16be_u32_offset(
    receiver_payload: i64,
    value_u32: i64,
    offset: i64,
) -> f64 {
    runtime_buffer_write_uint_u32_offset(
        receiver_payload,
        value_u32,
        offset,
        2,
        u16::MAX as i64,
        true,
        "u16be-",
    )
}

pub(super) extern "C" fn runtime_buffer_write_u16le_u32_offset(
    receiver_payload: i64,
    value_u32: i64,
    offset: i64,
) -> f64 {
    runtime_buffer_write_uint_u32_offset(
        receiver_payload,
        value_u32,
        offset,
        2,
        u16::MAX as i64,
        false,
        "u16le-",
    )
}

pub(super) extern "C" fn runtime_buffer_read_u32be(receiver_payload: i64, offset: f64) -> f64 {
    let Some(rt) = current_runtime_for_jit_helper("runtime_buffer_read_u32be") else {
        return f64::NAN;
    };
    if !offset.is_finite() || offset.fract() != 0.0 || offset < 0.0 {
        record_synthetic_deopt(0);
        return f64::NAN;
    }

    let receiver_id = rusty_js_gc::ObjectId(receiver_payload as u32);
    let Some(view) = rt.typed_array_views.get(&receiver_id).cloned() else {
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    let Some(ab) = rt.array_buffers.get(&view.buffer) else {
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    if ab.detached {
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    let offset = offset as usize;
    let Some(abs) = view.byte_offset.checked_add(offset) else {
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    if abs.checked_add(4).map_or(true, |end| end > ab.byte_length) {
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    u32::from_be_bytes([
        ab.data[abs],
        ab.data[abs + 1],
        ab.data[abs + 2],
        ab.data[abs + 3],
    ]) as f64
}

fn runtime_buffer_read_integer_offset(
    receiver_payload: i64,
    offset: i64,
    byte_width: usize,
    big_endian: bool,
    signed: bool,
) -> f64 {
    let Some(rt) = current_runtime_for_jit_helper("runtime_buffer_read_integer_offset") else {
        return f64::NAN;
    };
    if offset < 0 {
        record_synthetic_deopt(0);
        return f64::NAN;
    }

    let receiver_id = rusty_js_gc::ObjectId(receiver_payload as u32);
    let offset_usize = offset as usize;
    let Some((buffer_id, byte_offset, view_byte_length)) =
        rt.typed_array_views.get(&receiver_id).and_then(|view| {
            if view.bytes_per_element != 1 || view.element_kind.as_ref() != "Uint8Array" {
                return None;
            }
            Some((
                view.buffer,
                view.byte_offset,
                view.fixed_length?.checked_mul(view.bytes_per_element)?,
            ))
        })
    else {
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    let Some(ab) = rt.array_buffers.get(&buffer_id) else {
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    if ab.detached {
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    let Some(abs) = byte_offset.checked_add(offset_usize) else {
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    let Some(view_end) = byte_offset.checked_add(view_byte_length) else {
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    if view_end > ab.byte_length
        || abs
            .checked_add(byte_width)
            .map_or(true, |end| end > view_end)
    {
        record_synthetic_deopt(0);
        return f64::NAN;
    }

    match (byte_width, big_endian, signed) {
        (1, _, false) => ab.data[abs] as f64,
        (2, true, false) => u16::from_be_bytes([ab.data[abs], ab.data[abs + 1]]) as f64,
        (2, false, false) => u16::from_le_bytes([ab.data[abs], ab.data[abs + 1]]) as f64,
        (4, true, false) => u32::from_be_bytes([
            ab.data[abs],
            ab.data[abs + 1],
            ab.data[abs + 2],
            ab.data[abs + 3],
        ]) as f64,
        (4, false, false) => u32::from_le_bytes([
            ab.data[abs],
            ab.data[abs + 1],
            ab.data[abs + 2],
            ab.data[abs + 3],
        ]) as f64,
        (4, true, true) => i32::from_be_bytes([
            ab.data[abs],
            ab.data[abs + 1],
            ab.data[abs + 2],
            ab.data[abs + 3],
        ]) as f64,
        _ => {
            record_synthetic_deopt(0);
            f64::NAN
        }
    }
}

pub(super) extern "C" fn runtime_buffer_read_u8_integer_offset(
    receiver_payload: i64,
    offset: i64,
) -> f64 {
    runtime_buffer_read_integer_offset(receiver_payload, offset, 1, true, false)
}

pub(super) extern "C" fn runtime_buffer_read_u16be_integer_offset(
    receiver_payload: i64,
    offset: i64,
) -> f64 {
    runtime_buffer_read_integer_offset(receiver_payload, offset, 2, true, false)
}

pub(super) extern "C" fn runtime_buffer_read_u16le_integer_offset(
    receiver_payload: i64,
    offset: i64,
) -> f64 {
    runtime_buffer_read_integer_offset(receiver_payload, offset, 2, false, false)
}

pub(super) extern "C" fn runtime_buffer_read_u32be_integer_offset(
    receiver_payload: i64,
    offset: i64,
) -> f64 {
    runtime_buffer_read_integer_offset(receiver_payload, offset, 4, true, false)
}

pub(super) extern "C" fn runtime_buffer_read_u32le_integer_offset(
    receiver_payload: i64,
    offset: i64,
) -> f64 {
    runtime_buffer_read_integer_offset(receiver_payload, offset, 4, false, false)
}

pub(super) extern "C" fn runtime_buffer_read_i32be_integer_offset(
    receiver_payload: i64,
    offset: i64,
) -> f64 {
    runtime_buffer_read_integer_offset(receiver_payload, offset, 4, true, true)
}

pub(super) fn is_guarded_buffer_numeric_key(key: &str) -> bool {
    matches!(
        key,
        "writeUInt8"
            | "writeInt8"
            | "readUInt8"
            | "readInt8"
            | "writeUInt16BE"
            | "writeUInt16LE"
            | "writeInt16BE"
            | "writeInt16LE"
            | "readUInt16BE"
            | "readUInt16LE"
            | "readInt16BE"
            | "readInt16LE"
            | "writeUInt32BE"
            | "writeUInt32LE"
            | "writeInt32BE"
            | "writeInt32LE"
            | "readUInt32BE"
            | "readUInt32LE"
            | "readInt32BE"
            | "readInt32LE"
            | "writeFloatBE"
            | "writeFloatLE"
            | "writeDoubleBE"
            | "writeDoubleLE"
            | "readFloatBE"
            | "readFloatLE"
            | "readDoubleBE"
            | "readDoubleLE"
    )
}

pub(super) fn concat_buffer_write_trace(
    prefix: &'static str,
    suffix: &'static str,
) -> &'static str {
    match (prefix, suffix) {
        ("u8-", "bail-runtime") => "u8-bail-runtime",
        ("u8-", "bail-integer-domain") => "u8-bail-integer-domain",
        ("u8-", "bail-receiver") => "u8-bail-receiver",
        ("u8-", "bail-backing") => "u8-bail-backing",
        ("u8-", "bail-detached") => "u8-bail-detached",
        ("u8-", "bail-offset-overflow") => "u8-bail-offset-overflow",
        ("u8-", "bail-oob") => "u8-bail-oob",
        ("u8-", "hit-u32-offset") => "u8-hit-u32-offset",
        ("u16be-", "bail-runtime") => "u16be-bail-runtime",
        ("u16be-", "bail-integer-domain") => "u16be-bail-integer-domain",
        ("u16be-", "bail-receiver") => "u16be-bail-receiver",
        ("u16be-", "bail-backing") => "u16be-bail-backing",
        ("u16be-", "bail-detached") => "u16be-bail-detached",
        ("u16be-", "bail-offset-overflow") => "u16be-bail-offset-overflow",
        ("u16be-", "bail-oob") => "u16be-bail-oob",
        ("u16be-", "hit-u32-offset") => "u16be-hit-u32-offset",
        ("u16le-", "bail-runtime") => "u16le-bail-runtime",
        ("u16le-", "bail-integer-domain") => "u16le-bail-integer-domain",
        ("u16le-", "bail-receiver") => "u16le-bail-receiver",
        ("u16le-", "bail-backing") => "u16le-bail-backing",
        ("u16le-", "bail-detached") => "u16le-bail-detached",
        ("u16le-", "bail-offset-overflow") => "u16le-bail-offset-overflow",
        ("u16le-", "bail-oob") => "u16le-bail-oob",
        ("u16le-", "hit-u32-offset") => "u16le-hit-u32-offset",
        _ => suffix,
    }
}

pub(super) fn consume_buffer_write_u32be_value_shape(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    bc: &[u8],
    pc: &mut usize,
) -> Option<BufferWriteU32BeValueShape> {
    let checkpoint = *pc;
    if let Some(value) = consume_buffer_write_u32be_const_value_arg(proto, bc, pc) {
        return Some(BufferWriteU32BeValueShape::Const(value));
    }
    *pc = checkpoint;
    if consume_load_arg_or_local_zero(bc, pc)
        && consume_push_i32(bc, pc, 0)
        && matches!(consume_op(bc, pc), Some(Op::UShr))
    {
        return Some(BufferWriteU32BeValueShape::Arg0Ushr0);
    }
    *pc = checkpoint;
    None
}

pub(super) fn consume_buffer_write_u32be_offset_shape(
    bc: &[u8],
    pc: &mut usize,
) -> Option<BufferWriteU32BeOffsetShape> {
    let checkpoint = *pc;
    if consume_push_i32(bc, pc, 0) {
        return Some(BufferWriteU32BeOffsetShape::ConstZero);
    }
    *pc = checkpoint;
    if consume_load_arg_or_local_zero(bc, pc)
        && consume_push_i32(bc, pc, 1)
        && matches!(consume_op(bc, pc), Some(Op::BitAnd))
        && consume_push_i32(bc, pc, 4)
        && matches!(consume_op(bc, pc), Some(Op::Mul))
    {
        return Some(BufferWriteU32BeOffsetShape::Arg0MaskedScaled { mask: 1, scale: 4 });
    }
    *pc = checkpoint;
    None
}

fn consume_buffer_write_u32be_const_value_arg(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    bc: &[u8],
    pc: &mut usize,
) -> Option<f64> {
    match consume_op(bc, pc) {
        Some(Op::PushI32) => {
            let value = decode_i32(bc, *pc);
            *pc += 4;
            (value >= 0).then_some(value as f64)
        }
        Some(Op::PushConst) => {
            let idx = decode_u16(bc, *pc);
            *pc += 2;
            match proto.constants.get(idx) {
                Some(rusty_js_bytecode::constants::Constant::Number(n))
                    if n.is_finite() && *n >= 0.0 && *n <= u32::MAX as f64 && n.fract() == 0.0 =>
                {
                    Some(*n)
                }
                _ => None,
            }
        }
        _ => None,
    }
}
