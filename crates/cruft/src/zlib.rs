
use crate::press::{self, PressFormat};
use crate::register::{make_callable, make_subclassable, new_object, register_method};
use rusty_js_deflate::{
    inflate_member_with_limit, zlib_inflate_member_with_limit, CompressionFormat, StreamCodec,
};
use rusty_js_runtime::value::{Object as RtObject, ObjectRef};
use rusty_js_runtime::{HostEnqueuePhase, Runtime, RuntimeError, Value};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Instant;

const ZLIB_LISTENERS_SLOT: &str = "__zlib_listeners";
const ZLIB_INPUT_SLOT: &str = "__zlib_input";
const ZLIB_FORMAT_SLOT: &str = "__zlib_format";
const ZLIB_DECODE_SLOT: &str = "__zlib_decode";
const ZLIB_BROTLI_SLOT: &str = "__zlib_brotli";
const ZLIB_PIPES_SLOT: &str = "__zlib_pipes";
const ZLIB_CHUNKS_SLOT: &str = "__zlib_chunks";
const ZLIB_ENDED_SLOT: &str = "__zlib_ended";
const ZLIB_END_REQUESTED_SLOT: &str = "__zlib_end_requested";
const ZLIB_TERMINAL_FINISH_SCHEDULED_SLOT: &str = "__zlib_terminal_finish_scheduled";
const ZLIB_CLOSED_SLOT: &str = "__zlib_closed";
const ZLIB_WRITE_PENDING_SLOT: &str = "__zlib_write_pending";
const ZLIB_ZSTD_PLEDGED_SRC_SIZE_SLOT: &str = "__zlib_zstd_pledged_src_size";
const ZLIB_ZSTD_D_WINDOW_LOG_MAX_SLOT: &str = "__zlib_zstd_d_window_log_max";
const ZLIB_ENCODING_SLOT: &str = "__zlib_encoding";
const ZLIB_PARAMS_BOUNDARY_SLOT: &str = "__zlib_params_boundary";
const ZLIB_PARAMS_LEVEL_SLOT: &str = "__zlib_params_level";
const ZLIB_FLUSH_BOUNDARY_SLOT: &str = "__zlib_flush_boundary";
const ZLIB_FLUSH_HEADER_EMITTED_SLOT: &str = "__zlib_flush_header_emitted";

const ZLIB_STREAM_HEADER_LEN_SLOT: &str = "__zlib_stream_header_len";
const ZLIB_STREAM_FLUSHED_SLOT: &str = "__zlib_stream_flushed";
const ZLIB_GZIP_RESET_POISON_SLOT: &str = "__zlib_gzip_reset_poison";
const ZLIB_WRITE_CALLBACKS_SLOT: &str = "__zlib_write_callbacks";

const ZLIB_BR_QUALITY_SLOT: &str = "__zlib_br_quality";
const ZLIB_BR_LGWIN_SLOT: &str = "__zlib_br_lgwin";
const ZLIB_BR_MODE_SLOT: &str = "__zlib_br_mode";
const ZLIB_BR_SIZEHINT_SLOT: &str = "__zlib_br_sizehint";
const ZLIB_BR_LARGEWIN_SLOT: &str = "__zlib_br_largewin";
const ZLIB_BR_DICTIONARY_SLOT: &str = "__zlib_br_dictionary";
const ZLIB_MIN_CHUNK: usize = 64;

const ZLIB_STREAM_EXTERNAL_BYTES: usize = 64 * 1024;
const ZLIB_DEFAULT_MAX_OUTPUT: usize = 64 * 1024 * 1024;

const ZLIB_STREAM_MAX_INPUT: usize = 64 * 1024 * 1024;

pub(crate) const STARTUP_SNAPSHOT_ZLIB_ZIP_FACADE_ARTIFACT: &str =
    "node:internal/zlib-zip-facade-factory";

pub(crate) fn startup_snapshot_zip_facade_factory_record() -> Result<Vec<u8>, String> {
    rusty_js_bytecode::compiler::set_template_source_salt(Some(
        "startup-snapshot:zlib-zip-facade-factory".to_owned(),
    ));
    rusty_js_bytecode::compiler::set_eval_expression_completion_return(true);
    let compiled = rusty_js_bytecode::compile_script_goal_with_url(
        include_str!("zlib_zip_facade.js"),
        "node:internal/zlib-zip-facade",
    );
    rusty_js_bytecode::compiler::set_eval_expression_completion_return(false);
    rusty_js_bytecode::compiler::set_template_source_salt(None);
    let compiled = compiled.map_err(|error| error.message)?;
    rusty_js_bytecode::StartupSnapshotScriptFactoryRecord::capture(&compiled)
        .and_then(|record| record.encode())
        .map_err(|error| format!("{error:?}"))
}

thread_local! {

    static ZLIB_INFLATE_CHUNKERS: RefCell<HashMap<u64, rusty_compression::InflateChunker>> = RefCell::new(HashMap::new());
    static ZLIB_INFLATE_NEXT_ID: std::cell::Cell<u64> = std::cell::Cell::new(1);

    static ZLIB_INFLATE_STREAMS: RefCell<HashMap<ObjectRef, rusty_compression::InflateChunker>> = RefCell::new(HashMap::new());
    static ZLIB_BROTLI_DECODERS: RefCell<HashMap<ObjectRef, rusty_compression::OwnedGeneratedBrotliStreamDecoder>> = RefCell::new(HashMap::new());
}

fn remove_inflate_stream(stream: ObjectRef) {
    ZLIB_INFLATE_STREAMS.with(|all| {
        all.borrow_mut().remove(&stream);
    });
}

fn pump_inflate_stream(rt: &mut Runtime, stream: ObjectRef) {
    let chunk_size = match rt.object_get(stream, "_chunkSize") {
        Value::Number(n) if n.is_finite() && n > 0.0 => n as usize,
        _ => 16 * 1024,
    };
    loop {
        let step = ZLIB_INFLATE_STREAMS.with(|all| {
            all.borrow_mut()
                .get_mut(&stream)
                .map(|chunker| chunker.next_chunk(chunk_size))
        });
        let Some(step) = step else { return };
        match step {
            Ok(bytes) if !bytes.is_empty() => {
                let chunk = zlib_output_chunk(rt, stream, &bytes);
                let accepted = zlib_push_output(rt, stream, chunk.clone());
                if zlib_write_pipes(rt, stream, &chunk) {
                    rt.enqueue_microtask_rooted(
                        "zlib inflate pipe drain",
                        vec![stream],
                        move |rt| {
                            pump_inflate_stream(rt, stream);
                            Ok(())
                        },
                    );
                    return;
                }
                if !accepted {
                    return;
                }
            }
            Ok(_) => {

                remove_inflate_stream(stream);
                zlib_emit(rt, stream, "finish", Vec::new());
                zlib_finish_readable(rt, stream);
                zlib_finish_pipes(rt, stream);
                return;
            }
            Err(err) => {
                remove_inflate_stream(stream);
                let ev = zlib_error_value(rt, "stream", err.to_string());
                zlib_emit(rt, stream, "error", vec![ev]);
                return;
            }
        }
    }
}

fn remove_brotli_decoder(stream: ObjectRef) {
    ZLIB_BROTLI_DECODERS.with(|decoders| {
        decoders.borrow_mut().remove(&stream);
    });
}

fn install_brotli_decoder(
    stream: ObjectRef,
    decoder: rusty_compression::OwnedGeneratedBrotliStreamDecoder,
) {
    ZLIB_BROTLI_DECODERS.with(|decoders| {
        decoders.borrow_mut().insert(stream, decoder);
    });
}

fn with_brotli_decoder<T>(
    stream: ObjectRef,
    f: impl FnOnce(&mut rusty_compression::OwnedGeneratedBrotliStreamDecoder) -> T,
) -> Option<T> {
    ZLIB_BROTLI_DECODERS.with(|decoders| decoders.borrow_mut().get_mut(&stream).map(f))
}

fn brotli_param_num(rt: &mut Runtime, params: ObjectRef, key: &str) -> Option<f64> {
    match rt.object_get(params, key) {
        Value::Number(n) => Some(n),
        Value::Boolean(value) => Some(if value { 1.0 } else { 0.0 }),
        _ => None,
    }
}

fn validate_brotli_params(rt: &mut Runtime, opts: Option<&Value>) -> Result<(), RuntimeError> {
    let Some(Value::Object(opts)) = opts else {
        return Ok(());
    };
    for name in ["flush", "finishFlush"] {
        let value = rt.object_get(*opts, name);
        if !matches!(value, Value::Undefined) {
            match value {
                Value::Number(n)
                    if n.is_finite() && n.fract() == 0.0 && (0.0..=3.0).contains(&n) => {}
                _ => return Err(zlib_option_error(rt, name, &value, 0.0, 3.0)),
            }
        }
    }
    let Value::Object(params) = rt.object_get(*opts, "params") else {
        return Ok(());
    };
    for key in rt.ordinary_own_enumerable_string_keys(params) {
        let number = key.as_str().parse::<i32>().ok();
        let canonical = number
            .map(|value| value.to_string())
            .unwrap_or_else(|| key.as_str().to_string());
        if !matches!(number, Some(0..=8)) || canonical != key.as_str() {
            return Err(zstd_option_error(
                rt,
                "RangeError",
                "ERR_BROTLI_INVALID_PARAM",
                format!("{} is not a valid Brotli parameter", key.as_str()),
            ));
        }
        let value = rt.object_get(params, key.as_str());
        if !matches!(
            value,
            Value::Undefined | Value::Number(_) | Value::Boolean(_)
        ) {
            return Err(zlib_brotli_param_type_error(rt, &value));
        }
        if matches!(number, Some(4))
            && !matches!(
                value,
                Value::Undefined | Value::Boolean(_) | Value::Number(0.0 | 1.0)
            )
        {
            return Err(zstd_option_error(
                rt,
                "Error",
                "ERR_ZLIB_INITIALIZATION_FAILED",
                "Initialization failed".to_string(),
            ));
        }
    }
    Ok(())
}

fn parse_brotli_params(rt: &mut Runtime, opts: Option<&Value>) -> rusty_compression::BrotliParams {
    let mut p = rusty_compression::BrotliParams::default();
    if let Some(Value::Object(o)) = opts {
        if let Value::Object(params) = rt.object_get(*o, "params") {
            if let Some(v) = brotli_param_num(rt, params, "1") {
                p.quality = v.max(0.0) as u32;
            }
            if let Some(v) = brotli_param_num(rt, params, "2") {
                p.lgwin = v.max(0.0) as u32;
            }
            if let Some(v) = brotli_param_num(rt, params, "0") {
                p.mode = v.max(0.0) as u32;
            }
            if let Some(v) = brotli_param_num(rt, params, "5") {
                p.size_hint = v.max(0.0) as usize;
            }
            if let Some(v) = brotli_param_num(rt, params, "6") {
                p.large_window = v != 0.0;
            }
        }
    }
    p
}

fn brotli_dictionary(rt: &mut Runtime, opts: Option<&Value>) -> Result<Vec<u8>, RuntimeError> {
    let Some(Value::Object(opts)) = opts else {
        return Ok(Vec::new());
    };
    let dictionary = rt.object_get(*opts, "dictionary");
    if matches!(dictionary, Value::Undefined) {
        return Ok(Vec::new());
    }
    match dictionary {
        Value::Object(id)
            if rt.typed_array_views.contains_key(&id)
                || rt.obj(id).is_buffer
                || rt.array_buffers.contains_key(&id) =>
        {
            bytes_from_value(rt, &Value::Object(id))
        }
        _ => Err(zlib_dictionary_error(rt, &dictionary)),
    }
}

fn brotli_stream_dictionary(rt: &mut Runtime, stream: ObjectRef) -> Vec<u8> {
    match rt.object_get(stream, ZLIB_BR_DICTIONARY_SLOT) {
        Value::Object(id) => bytes_from_value(rt, &Value::Object(id)).unwrap_or_default(),
        _ => Vec::new(),
    }
}

fn zstd_compress_raw(input: &[u8]) -> Vec<u8> {
    let mut out = vec![0x28u8, 0xB5, 0x2F, 0xFD];
    let l = input.len() as u64;

    if l < 256 {
        out.push(0x20);
        out.push(l as u8);
    } else if l < 65536 + 256 {
        out.push(0x60);
        let v = (l - 256) as u16;
        out.extend_from_slice(&v.to_le_bytes());
    } else if l < 0x1_0000_0000 {
        out.push(0xA0);
        out.extend_from_slice(&(l as u32).to_le_bytes());
    } else {
        out.push(0xE0);
        out.extend_from_slice(&l.to_le_bytes());
    }
    const MAX_BLOCK: usize = 128 * 1024;
    let push_block = |out: &mut Vec<u8>, chunk: &[u8], last: bool| {

        let bh: u32 = ((chunk.len() as u32) << 3) | (last as u32);
        out.push((bh & 0xFF) as u8);
        out.push(((bh >> 8) & 0xFF) as u8);
        out.push(((bh >> 16) & 0xFF) as u8);
        out.extend_from_slice(chunk);
    };
    if input.is_empty() {
        push_block(&mut out, &[], true);
    } else {
        let mut i = 0;
        while i < input.len() {
            let end = (i + MAX_BLOCK).min(input.len());
            push_block(&mut out, &input[i..end], end == input.len());
            i = end;
        }
    }
    out
}

#[derive(Debug, PartialEq, Eq)]
struct ZstdLz77Match {
    literal_len: usize,
    offset: usize,
    match_len: usize,
}

fn zstd_plan_lz77_matches(input: &[u8], window_size: usize) -> Vec<ZstdLz77Match> {
    const MIN_MATCH: usize = 3;
    const MAX_MATCH: usize = 131_074;
    const TABLE_SIZE: usize = 1 << 16;

    if input.len() < MIN_MATCH || window_size < MIN_MATCH {
        return Vec::new();
    }

    let mut latest = vec![usize::MAX; TABLE_SIZE];
    let mut matches = Vec::new();
    let mut literal_start = 0;
    let mut index = 0;

    while index + MIN_MATCH <= input.len() {
        let key = ((usize::from(input[index]) << 8)
            ^ (usize::from(input[index + 1]) << 4)
            ^ usize::from(input[index + 2]))
            & (TABLE_SIZE - 1);
        let previous = latest[key];
        latest[key] = index;

        if previous == usize::MAX
            || index - previous > window_size
            || input[previous..previous + MIN_MATCH] != input[index..index + MIN_MATCH]
        {
            index += 1;
            continue;
        }

        let max_len = (input.len() - index).min(MAX_MATCH);
        let mut match_len = MIN_MATCH;
        while match_len < max_len && input[previous + match_len] == input[index + match_len] {
            match_len += 1;
        }

        matches.push(ZstdLz77Match {
            literal_len: index - literal_start,
            offset: index - previous,
            match_len,
        });
        index += match_len;
        literal_start = index;
    }

    matches
}

fn zstd_match_length_code(length: usize) -> Option<(u16, u32)> {
    if (3..=34).contains(&length) {
        return Some(((length - 3) as u16, 0));
    }
    const BASE: [usize; 21] = [
        35, 37, 39, 41, 43, 47, 51, 59, 67, 83, 99, 131, 259, 515, 1027, 2051, 4099, 8195, 16387,
        32771, 65539,
    ];
    const BITS: [u8; 21] = [
        1, 1, 1, 1, 2, 2, 3, 3, 4, 4, 5, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16,
    ];
    BASE.iter().enumerate().find_map(|(index, &base)| {
        let extra = length.checked_sub(base)?;
        (extra < (1usize << BITS[index])).then_some((32 + index as u16, extra as u32))
    })
}

fn zstd_literal_length_code(length: usize) -> Option<(u16, u32)> {
    if length <= 15 {
        return Some((length as u16, 0));
    }
    const BASE: [usize; 20] = [
        16, 18, 20, 22, 24, 28, 32, 40, 48, 64, 128, 256, 512, 1024, 2048, 4096, 8192, 16384,
        32768, 65536,
    ];
    const BITS: [u8; 20] = [
        1, 1, 1, 1, 2, 2, 3, 3, 4, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16,
    ];
    BASE.iter().enumerate().find_map(|(index, &base)| {
        let extra = length.checked_sub(base)?;
        (extra < (1usize << BITS[index])).then_some((16 + index as u16, extra as u32))
    })
}

fn zstd_raw_literal_section(literals: &[u8]) -> Option<Vec<u8>> {
    let length = literals.len();
    let mut section = Vec::with_capacity(length + 3);
    match length {
        0..=31 => section.push((length as u8) << 3),
        32..=4095 => {
            section.push(((length as u8 & 0x0f) << 4) | 0x04);
            section.push((length >> 4) as u8);
        }
        4096..=0x0f_ffff => {
            section.push(((length as u8 & 0x0f) << 4) | 0x0c);
            section.push((length >> 4) as u8);
            section.push((length >> 12) as u8);
        }
        _ => return None,
    }
    section.extend_from_slice(literals);
    Some(section)
}

fn zstd_sequence_count_section(count: usize) -> Option<Vec<u8>> {
    match count {
        0..=127 => Some(vec![count as u8]),
        128..=0x7eff => Some(vec![0x80 | (count >> 8) as u8, count as u8]),
        0x7f00..=0x17eff => {
            let tail = count - 0x7f00;
            Some(vec![0xff, tail as u8, (tail >> 8) as u8])
        }
        _ => None,
    }
}

fn zstd_sequence_offset_code(offset: usize, _literal_len: usize) -> Option<(u16, u32)> {
    let value = offset.checked_add(3)?;
    let code = (usize::BITS - 1 - value.leading_zeros()) as u16;
    Some((code, (value - (1usize << code)) as u32))
}

fn zstd_predefined_multi_match_frame(input: &[u8], matches: &[ZstdLz77Match]) -> Option<Vec<u8>> {
    if matches.is_empty() || input.len() >= 65_792 {
        return None;
    }
    let mut cursor = 0usize;
    let mut literals = Vec::new();
    let mut ll_codes = Vec::with_capacity(matches.len());
    let mut of_codes = Vec::with_capacity(matches.len());
    let mut ml_codes = Vec::with_capacity(matches.len());
    let mut of_extras = Vec::with_capacity(matches.len());
    let mut ml_extras = Vec::with_capacity(matches.len());
    for planned in matches {
        let literal_end = cursor.checked_add(planned.literal_len)?;
        literals.extend_from_slice(input.get(cursor..literal_end)?);
        cursor = literal_end.checked_add(planned.match_len)?;
        if cursor > input.len() {
            return None;
        }
        let (of_code, of_extra) = zstd_sequence_offset_code(planned.offset, planned.literal_len)?;
        let (ml_code, ml_extra) = zstd_match_length_code(planned.match_len)?;
        let (ll_code, _) = zstd_literal_length_code(planned.literal_len)?;
        ll_codes.push(ll_code);
        of_codes.push(of_code);
        ml_codes.push(ml_code);
        of_extras.push(of_extra);
        ml_extras.push(ml_extra);
    }
    literals.extend_from_slice(input.get(cursor..)?);
    let (ll_states, ll_transitions) = zstd_predefined_fse_state_chain(0, &ll_codes)?;
    let (of_states, of_transitions) = zstd_predefined_fse_state_chain(1, &of_codes)?;
    let (ml_states, ml_transitions) = zstd_predefined_fse_state_chain(2, &ml_codes)?;

    let mut fields = vec![
        (ll_states[0] as u32, 6u8),
        (of_states[0] as u32, 5u8),
        (ml_states[0] as u32, 6u8),
    ];
    for index in 0..matches.len() {
        fields.push((of_extras[index], of_codes[index] as u8));
        fields.push((
            ml_extras[index],
            zstd_match_length_bits(ml_codes[index]).ok()?,
        ));
        let literal_len = matches[index].literal_len;
        let (_, ll_extra) = zstd_literal_length_code(literal_len)?;
        fields.push((ll_extra, zstd_literal_length_bits(ll_codes[index]).ok()?));
        if index + 1 < matches.len() {
            let (value, bits) = ll_transitions[index]?;
            fields.push((value, bits));
            let (value, bits) = ml_transitions[index]?;
            fields.push((value, bits));
            let (value, bits) = of_transitions[index]?;
            fields.push((value, bits));
        }
    }
    let mut stream = ZstdReverseBitWriter::new();
    for (value, bits) in fields.into_iter().rev() {
        stream.write(value, bits).ok()?;
    }

    let mut block = zstd_raw_literal_section(&literals)?;
    block.reserve(5);
    block.extend_from_slice(&zstd_sequence_count_section(matches.len())?);
    block.push(0);
    block.extend_from_slice(&stream.finish().ok()?);

    let mut out = vec![0x28u8, 0xB5, 0x2F, 0xFD];
    if input.len() < 256 {
        out.extend_from_slice(&[0x20, input.len() as u8]);
    } else {
        out.push(0x60);
        out.extend_from_slice(&((input.len() - 256) as u16).to_le_bytes());
    }
    let header = ((block.len() as u32) << 3) | 0b101;
    out.extend_from_slice(&header.to_le_bytes()[..3]);
    out.extend_from_slice(&block);
    Some(out)
}

fn zstd_predefined_single_match_frame(input: &[u8]) -> Option<Vec<u8>> {
    let matches = zstd_plan_lz77_matches(input, 128 * 1024);
    let [planned] = matches.as_slice() else {
        return None;
    };
    if planned.literal_len > 15 || input.len() >= 65_792 {
        return None;
    }
    let match_start = planned.literal_len;
    let match_end = match_start.checked_add(planned.match_len)?;
    let suffix = input.get(match_end..)?;
    let literal_len = planned.literal_len.checked_add(suffix.len())?;
    if literal_len > 31 {
        return None;
    }
    let (of_code, of_extra) = zstd_sequence_offset_code(planned.offset, planned.literal_len)?;
    let (ml_code, ml_extra) = zstd_match_length_code(planned.match_len)?;
    let ll_code = planned.literal_len as u16;
    let ll_state = zstd_predefined_fse_state_for_symbol(0, ll_code)?;
    let of_state = zstd_predefined_fse_state_for_symbol(1, of_code)?;
    let ml_state = zstd_predefined_fse_state_for_symbol(2, ml_code)?;

    let mut stream = ZstdReverseBitWriter::new();
    stream
        .write(0, zstd_literal_length_bits(ll_code).ok()?)
        .ok()?;
    stream
        .write(ml_extra, zstd_match_length_bits(ml_code).ok()?)
        .ok()?;
    stream.write(of_extra, of_code as u8).ok()?;
    stream.write(ml_state as u32, 6).ok()?;
    stream.write(of_state as u32, 5).ok()?;
    stream.write(ll_state as u32, 6).ok()?;

    let mut block = Vec::with_capacity(literal_len + 5);
    block.push((literal_len as u8) << 3);
    block.extend_from_slice(&input[..planned.literal_len]);
    block.extend_from_slice(suffix);
    block.push(1);
    block.push(0);
    block.extend_from_slice(&stream.finish().ok()?);

    let mut out = vec![0x28u8, 0xB5, 0x2F, 0xFD];
    let length = input.len();
    if length < 256 {
        out.extend_from_slice(&[0x20, length as u8]);
    } else {
        out.push(0x60);
        out.extend_from_slice(&((length - 256) as u16).to_le_bytes());
    }
    let header = ((block.len() as u32) << 3) | 0b101;
    out.extend_from_slice(&header.to_le_bytes()[..3]);
    out.extend_from_slice(&block);
    Some(out)
}

fn zstd_compress(input: &[u8]) -> Vec<u8> {
    zstd_compress_at_level(input, 3)
}

fn zstd_compress_at_level(input: &[u8], compression_level: i32) -> Vec<u8> {

    if compression_level <= 1 {
        return zstd_compress_raw(input);
    }
    let matches = zstd_plan_lz77_matches(input, 128 * 1024);
    zstd_predefined_multi_match_frame(input, &matches)
        .or_else(|| zstd_predefined_single_match_frame(input))
        .unwrap_or_else(|| zstd_compress_raw(input))
}

fn zstd_raw_literal_header(block: &[u8]) -> Result<(usize, usize), String> {
    let first = *block
        .first()
        .ok_or_else(|| "zstd: truncated literals header".to_string())?;
    if (first & 3) != 0 {
        return Err("zstd: compressed literal blocks are not yet supported".into());
    }
    let size_format = (first >> 2) & 3;
    match size_format {
        0 | 2 => Ok((1, usize::from(first >> 3))),
        1 => {
            let second = *block
                .get(1)
                .ok_or_else(|| "zstd: truncated literals header".to_string())?;
            Ok((2, usize::from(first >> 4) | (usize::from(second) << 4)))
        }
        3 => {
            let second = *block
                .get(1)
                .ok_or_else(|| "zstd: truncated literals header".to_string())?;
            let third = *block
                .get(2)
                .ok_or_else(|| "zstd: truncated literals header".to_string())?;
            Ok((
                3,
                usize::from(first >> 4) | (usize::from(second) << 4) | (usize::from(third) << 12),
            ))
        }
        _ => unreachable!("two-bit literal size format"),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ZstdFseDecodeEntry {
    symbol: u16,
    bits: u8,
    baseline: u16,
}

struct ZstdForwardBitReader<'a> {
    bytes: &'a [u8],
    bit: usize,
}

impl<'a> ZstdForwardBitReader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, bit: 0 }
    }

    fn read(&mut self, count: u8) -> Result<u32, String> {
        if count > 24 || self.bit.checked_add(count as usize).is_none() {
            return Err("zstd: invalid FSE bit count".into());
        }
        let end = self.bit + count as usize;
        if end > self.bytes.len() * 8 {
            return Err("zstd: truncated FSE table description".into());
        }
        let mut value = 0u32;
        for shift in 0..count {
            let absolute = self.bit + shift as usize;
            value |= u32::from((self.bytes[absolute / 8] >> (absolute % 8)) & 1) << shift;
        }
        self.bit = end;
        Ok(value)
    }

    fn consumed_bytes(&self) -> usize {
        self.bit.div_ceil(8)
    }
}

struct ZstdReverseBitReader<'a> {
    bytes: &'a [u8],
    end_bit: usize,
}

struct ZstdReverseBitWriter {
    bytes: Vec<u8>,
    bit: usize,
}

impl ZstdReverseBitWriter {
    fn new() -> Self {
        Self {
            bytes: Vec::new(),
            bit: 0,
        }
    }

    fn write(&mut self, value: u32, count: u8) -> Result<(), String> {
        if count > 24 || count < 32 && value >= (1u32 << count) {
            return Err("zstd: reverse FSE value exceeds bit width".into());
        }
        let end = self
            .bit
            .checked_add(count as usize)
            .ok_or_else(|| "zstd: reverse FSE bitstream overflow".to_string())?;
        let required = end.div_ceil(8);
        if self.bytes.len() < required {
            self.bytes.resize(required, 0);
        }
        for offset in 0..count as usize {
            if value & (1u32 << offset) != 0 {
                self.bytes[(self.bit + offset) / 8] |= 1 << ((self.bit + offset) % 8);
            }
        }
        self.bit = end;
        Ok(())
    }

    fn finish(mut self) -> Result<Vec<u8>, String> {
        let end = self
            .bit
            .checked_add(1)
            .ok_or_else(|| "zstd: reverse FSE bitstream overflow".to_string())?;
        let required = end.div_ceil(8);
        if self.bytes.len() < required {
            self.bytes.resize(required, 0);
        }
        self.bytes[self.bit / 8] |= 1 << (self.bit % 8);
        Ok(self.bytes)
    }
}

impl<'a> ZstdReverseBitReader<'a> {
    fn new(bytes: &'a [u8]) -> Result<Self, String> {
        let last = *bytes
            .last()
            .ok_or_else(|| "zstd: missing reverse bitstream end marker".to_string())?;
        if last == 0 {
            return Err("zstd: missing reverse bitstream end marker".into());
        }
        let marker = 7usize - last.leading_zeros() as usize;
        Ok(Self {
            bytes,
            end_bit: (bytes.len() - 1) * 8 + marker,
        })
    }

    fn read(&mut self, count: u8) -> Result<u32, String> {
        if count > 24 || count as usize > self.end_bit {
            return Err("zstd: truncated reverse bitstream".into());
        }
        let start = self.end_bit - count as usize;
        let mut value = 0u32;
        for shift in 0..count {
            let absolute = start + shift as usize;
            value |= u32::from((self.bytes[absolute / 8] >> (absolute % 8)) & 1) << shift;
        }
        self.end_bit = start;
        Ok(value)
    }

    fn is_exhausted(&self) -> bool {
        self.end_bit == 0
    }
}

fn zstd_read_fse_normalized_counts(
    bytes: &[u8],
    max_symbol: usize,
    max_accuracy_log: u8,
) -> Result<(Vec<i16>, u8, usize), String> {
    let mut bits = ZstdForwardBitReader::new(bytes);
    let accuracy_log = bits.read(4)? as u8 + 5;
    if accuracy_log > max_accuracy_log {
        return Err("zstd: FSE accuracy log exceeds symbol limit".into());
    }
    let mut remaining = (1i32 << accuracy_log) + 1;
    let mut threshold = 1i32 << accuracy_log;
    let mut width = accuracy_log + 1;
    let mut normalized = vec![0i16; max_symbol + 1];
    let mut symbol = 0usize;
    let mut previous_zero = false;

    while remaining > 1 {
        if previous_zero {
            loop {
                let repeat = bits.read(2)? as usize;
                symbol = symbol
                    .checked_add(repeat)
                    .ok_or_else(|| "zstd: FSE zero-run overflow".to_string())?;
                if repeat != 3 {
                    break;
                }
            }
        }
        if symbol > max_symbol {
            return Err("zstd: FSE table exceeds symbol alphabet".into());
        }

        let max = (2 * threshold - 1) - remaining;
        let low = bits.read(width - 1)? as i32;
        let value = if low < max {
            low
        } else {
            let high = bits.read(1)? as i32;
            let field = low | (high << (width - 1));
            if field >= threshold {
                field - max
            } else {
                field
            }
        };
        let count = value - 1;
        normalized[symbol] = count as i16;
        symbol += 1;
        remaining -= count;
        previous_zero = count == 0;

        if remaining < threshold {
            if remaining <= 1 {
                break;
            }
            width = (i32::BITS - remaining.leading_zeros()) as u8;
            threshold = 1i32 << (width - 1);
        }
    }
    if remaining != 1 {
        return Err("zstd: malformed normalized FSE distribution".into());
    }
    Ok((normalized, accuracy_log, bits.consumed_bytes()))
}

fn zstd_build_fse_decode_table(
    normalized: &[i16],
    accuracy_log: u8,
) -> Result<Vec<ZstdFseDecodeEntry>, String> {
    if !(2..=9).contains(&accuracy_log) {
        return Err("zstd: invalid FSE accuracy log".into());
    }
    let table_size = 1usize << accuracy_log;
    let mut total = 0usize;
    for &count in normalized {
        if count < -1 {
            return Err("zstd: invalid normalized FSE count".into());
        }
        total += if count == -1 { 1 } else { count as usize };
    }
    if total != table_size {
        return Err("zstd: normalized FSE counts do not fill table".into());
    }

    let mut symbols = vec![None; table_size];
    let mut next = vec![0usize; normalized.len()];
    let mut high = table_size - 1;
    for (symbol, &count) in normalized.iter().enumerate() {
        if count == -1 {
            symbols[high] = Some(symbol as u16);
            next[symbol] = 1;
            high = high
                .checked_sub(1)
                .ok_or_else(|| "zstd: invalid FSE low-probability rows".to_string())?;
        } else {
            next[symbol] = count as usize;
        }
    }

    let step = (table_size >> 1) + (table_size >> 3) + 3;
    let mask = table_size - 1;
    let mut position = 0usize;
    for (symbol, &count) in normalized.iter().enumerate() {
        for _ in 0..count.max(0) as usize {
            while position > high {
                position = (position + step) & mask;
            }
            if symbols[position].replace(symbol as u16).is_some() {
                return Err("zstd: overlapping FSE table rows".into());
            }
            position = (position + step) & mask;
        }
    }
    if symbols.iter().any(Option::is_none) {
        return Err("zstd: normalized FSE counts leave table rows".into());
    }

    symbols
        .into_iter()
        .map(|symbol| {
            let symbol = symbol.expect("FSE rows checked above") as usize;
            let state = next[symbol];
            next[symbol] += 1;
            let bits = accuracy_log - (usize::BITS - 1 - state.leading_zeros()) as u8;
            let baseline = (state << bits) - table_size;
            Ok(ZstdFseDecodeEntry {
                symbol: symbol as u16,
                bits,
                baseline: baseline as u16,
            })
        })
        .collect()
}

fn zstd_predefined_fse_decode_table(index: usize) -> Result<Vec<ZstdFseDecodeEntry>, String> {
    const LL: [i16; 36] = [
        4, 3, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 3, 2, 1, 1, 1,
        1, 1, -1, -1, -1, -1,
    ];
    const OF: [i16; 29] = [
        1, 1, 1, 1, 1, 1, 2, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, -1, -1, -1, -1, -1,
    ];
    const ML: [i16; 53] = [
        1, 4, 3, 2, 2, 2, 2, 2,
        2, 1, 1, 1, 1, 1, 1, 1,
        1, 1, 1, 1, 1, 1, 1, 1,
        1, 1, 1, 1, 1, 1, 1, 1,
        1, 1, 1, 1, 1, 1, 1, 1,
        1, 1, 1, 1, 1, 1, -1, -1,
        -1, -1, -1, -1, -1,
    ];
    match index {
        0 => zstd_build_fse_decode_table(&LL, 6),
        1 => zstd_build_fse_decode_table(&OF, 5),
        2 => zstd_build_fse_decode_table(&ML, 6),
        _ => Err("zstd: invalid predefined FSE table index".into()),
    }
}

fn zstd_predefined_fse_state_for_symbol(index: usize, symbol: u16) -> Option<usize> {
    zstd_predefined_fse_decode_table(index)
        .ok()?
        .iter()
        .position(|entry| entry.symbol == symbol)
}

fn zstd_predefined_fse_state_chain(
    index: usize,
    symbols: &[u16],
) -> Option<(Vec<usize>, Vec<Option<(u32, u8)>>)> {
    let table = zstd_predefined_fse_decode_table(index).ok()?;
    let mut states = vec![0; symbols.len()];
    let mut transitions = vec![None; symbols.len()];
    let last = symbols.len().checked_sub(1)?;
    states[last] = table
        .iter()
        .position(|entry| entry.symbol == symbols[last])?;
    for sequence in (0..last).rev() {
        let target = states[sequence + 1];
        let (state, entry) = table.iter().enumerate().find(|(_, entry)| {
            entry.symbol == symbols[sequence]
                && target >= usize::from(entry.baseline)
                && target < usize::from(entry.baseline) + (1usize << entry.bits)
        })?;
        states[sequence] = state;
        transitions[sequence] = Some(((target - usize::from(entry.baseline)) as u32, entry.bits));
    }
    Some((states, transitions))
}

fn zstd_fse_step(
    table: &[ZstdFseDecodeEntry],
    state: &mut usize,
    stream: &mut ZstdReverseBitReader<'_>,
) -> Result<u16, String> {
    let symbol = zstd_fse_symbol(table, *state)?;
    zstd_fse_advance(table, state, stream)?;
    Ok(symbol)
}

fn zstd_fse_advance(
    table: &[ZstdFseDecodeEntry],
    state: &mut usize,
    stream: &mut ZstdReverseBitReader<'_>,
) -> Result<(), String> {
    let entry = *table
        .get(*state)
        .ok_or_else(|| "zstd: FSE state outside decoding table".to_string())?;
    let next = usize::from(entry.baseline) + stream.read(entry.bits)? as usize;
    if next >= table.len() {
        return Err("zstd: FSE transition outside decoding table".into());
    }
    *state = next;
    Ok(())
}

fn zstd_fse_symbol(table: &[ZstdFseDecodeEntry], state: usize) -> Result<u16, String> {
    table
        .get(state)
        .map(|entry| entry.symbol)
        .ok_or_else(|| "zstd: FSE state outside decoding table".to_string())
}

fn zstd_literal_length(code: u16, extra: u32) -> Result<usize, String> {
    const BASE: [usize; 20] = [
        16, 18, 20, 22, 24, 28, 32, 40, 48, 64, 128, 256, 512, 1024, 2048, 4096, 8192, 16384,
        32768, 65536,
    ];
    const BITS: [u8; 20] = [
        1, 1, 1, 1, 2, 2, 3, 3, 4, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16,
    ];
    if code <= 15 {
        return Ok(code as usize);
    }
    let index = (code - 16) as usize;
    let bits = *BITS
        .get(index)
        .ok_or_else(|| "zstd: invalid literal-length code".to_string())?;
    if extra >= (1u32 << bits) {
        return Err("zstd: literal-length extra bits overflow".into());
    }
    Ok(BASE[index] + extra as usize)
}

fn zstd_literal_length_bits(code: u16) -> Result<u8, String> {
    const BITS: [u8; 20] = [
        1, 1, 1, 1, 2, 2, 3, 3, 4, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16,
    ];
    if code <= 15 {
        return Ok(0);
    }
    BITS.get((code - 16) as usize)
        .copied()
        .ok_or_else(|| "zstd: invalid literal-length code".to_string())
}

fn zstd_match_length(code: u16, extra: u32) -> Result<usize, String> {
    const BASE: [usize; 21] = [
        35, 37, 39, 41, 43, 47, 51, 59, 67, 83, 99, 131, 259, 515, 1027, 2051, 4099, 8195, 16387,
        32771, 65539,
    ];
    const BITS: [u8; 21] = [
        1, 1, 1, 1, 2, 2, 3, 3, 4, 4, 5, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16,
    ];
    if code <= 31 {
        return Ok(code as usize + 3);
    }
    let index = (code - 32) as usize;
    let bits = *BITS
        .get(index)
        .ok_or_else(|| "zstd: invalid match-length code".to_string())?;
    if extra >= (1u32 << bits) {
        return Err("zstd: match-length extra bits overflow".into());
    }
    Ok(BASE[index] + extra as usize)
}

fn zstd_match_length_bits(code: u16) -> Result<u8, String> {
    const BITS: [u8; 21] = [
        1, 1, 1, 1, 2, 2, 3, 3, 4, 4, 5, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16,
    ];
    if code <= 31 {
        return Ok(0);
    }
    BITS.get((code - 32) as usize)
        .copied()
        .ok_or_else(|| "zstd: invalid match-length code".to_string())
}

fn zstd_offset_value(code: u16, extra: u32) -> Result<usize, String> {
    if code > 28 || extra >= (1u32 << code) {
        return Err("zstd: invalid offset code".into());
    }
    Ok((1usize << code) + extra as usize)
}

fn zstd_copy_match(out: &mut Vec<u8>, offset: usize, length: usize) -> Result<(), String> {
    if offset == 0 || offset > out.len() {
        return Err("zstd: invalid match offset".into());
    }
    let end = out
        .len()
        .checked_add(length)
        .ok_or_else(|| "zstd: decoded output overflow".to_string())?;
    if end > ZLIB_DEFAULT_MAX_OUTPUT {
        return Err("zstd: decoded output exceeds limit".into());
    }
    for _ in 0..length {
        let b = out[out.len() - offset];
        out.push(b);
    }
    Ok(())
}

fn zstd_read_sequence_count(bytes: &[u8]) -> Result<(usize, usize), String> {
    let first = *bytes
        .first()
        .ok_or_else(|| "zstd: truncated sequences section".to_string())?;
    match first {
        0..=127 => Ok((first as usize, 1)),
        128..=254 => Ok((
            (((first - 0x80) as usize) << 8)
                | *bytes
                    .get(1)
                    .ok_or_else(|| "zstd: truncated sequence count".to_string())?
                    as usize,
            2,
        )),
        255 => Ok((
            0x7f00
                + *bytes
                    .get(1)
                    .ok_or_else(|| "zstd: truncated sequence count".to_string())?
                    as usize
                + ((*bytes
                    .get(2)
                    .ok_or_else(|| "zstd: truncated sequence count".to_string())?
                    as usize)
                    << 8),
            3,
        )),
    }
}

struct ZstdFseSequenceInput<'a> {
    count: usize,
    tables: [Vec<ZstdFseDecodeEntry>; 3],
    states: [usize; 3],
    bitstream: &'a [u8],
    bitstream_end_bit: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ZstdSequence {
    literal_len: usize,
    offset_code: u16,
    offset_value: usize,
    match_len: usize,
}

impl<'a> ZstdFseSequenceInput<'a> {
    fn reader(&self) -> ZstdReverseBitReader<'a> {
        ZstdReverseBitReader {
            bytes: self.bitstream,
            end_bit: self.bitstream_end_bit,
        }
    }
}

fn zstd_decode_fse_sequence(
    input: &ZstdFseSequenceInput<'_>,
    states: &mut [usize; 3],
    stream: &mut ZstdReverseBitReader<'_>,
    sequence_index: usize,
) -> Result<ZstdSequence, String> {
    if sequence_index >= input.count {
        return Err("zstd: sequence index outside declared count".into());
    }
    let literal_code = zstd_fse_symbol(&input.tables[0], states[0])?;
    let offset_code = zstd_fse_symbol(&input.tables[1], states[1])?;
    let match_code = zstd_fse_symbol(&input.tables[2], states[2])?;

    let offset_extra = stream
        .read(u8::try_from(offset_code).map_err(|_| "zstd: invalid offset code".to_string())?)?;
    let match_extra = stream.read(zstd_match_length_bits(match_code)?)?;
    let literal_extra = stream.read(zstd_literal_length_bits(literal_code)?)?;
    let sequence = ZstdSequence {
        literal_len: zstd_literal_length(literal_code, literal_extra)?,
        offset_code,
        offset_value: zstd_offset_value(offset_code, offset_extra)?,
        match_len: zstd_match_length(match_code, match_extra)?,
    };

    if sequence_index + 1 < input.count {
        zstd_fse_advance(&input.tables[0], &mut states[0], stream)?;
        zstd_fse_advance(&input.tables[2], &mut states[2], stream)?;
        zstd_fse_advance(&input.tables[1], &mut states[1], stream)?;
    }
    Ok(sequence)
}

fn zstd_decode_fse_sequences(
    input: &ZstdFseSequenceInput<'_>,
) -> Result<Vec<ZstdSequence>, String> {
    let mut states = input.states;
    let mut stream = input.reader();
    let mut sequences = Vec::with_capacity(input.count);
    for sequence_index in 0..input.count {
        sequences.push(zstd_decode_fse_sequence(
            input,
            &mut states,
            &mut stream,
            sequence_index,
        )?);
    }
    if !stream.is_exhausted() {
        return Err("zstd: trailing bits after FSE sequence stream".into());
    }
    Ok(sequences)
}

fn zstd_extend_output(out: &mut Vec<u8>, bytes: &[u8]) -> Result<(), String> {
    let end = out
        .len()
        .checked_add(bytes.len())
        .ok_or_else(|| "zstd: decoded output overflow".to_string())?;
    if end > ZLIB_DEFAULT_MAX_OUTPUT {
        return Err("zstd: decoded output exceeds limit".into());
    }
    out.extend_from_slice(bytes);
    Ok(())
}

fn zstd_resolve_repeat_offset(
    offset_value: usize,
    literal_len: usize,
    repeats: &[usize; 3],
) -> Result<usize, String> {
    if offset_value > 3 {
        return Ok(offset_value - 3);
    }
    match (literal_len == 0, offset_value) {
        (false, 1) => Ok(repeats[0]),
        (false, 2) => Ok(repeats[1]),
        (false, 3) => Ok(repeats[2]),
        (true, 1) => Ok(repeats[1]),
        (true, 2) => Ok(repeats[2]),
        (true, 3) => repeats[0]
            .checked_sub(1)
            .filter(|&offset| offset != 0)
            .ok_or_else(|| "zstd: invalid zero-literal repeat offset".to_string()),
        _ => Err("zstd: invalid repeat offset value".into()),
    }
}

fn zstd_update_repeat_offsets(
    repeats: &mut [usize; 3],
    offset_value: usize,
    literal_len: usize,
    resolved_offset: usize,
) {
    match (literal_len == 0, offset_value) {
        (_, value) if value > 3 => *repeats = [resolved_offset, repeats[0], repeats[1]],
        (true, 3) => *repeats = [resolved_offset, repeats[0], repeats[1]],
        (false, 1) => {}
        (true, 1) | (false, 2) => repeats.swap(0, 1),
        (true, 2) | (false, 3) => {
            let third = repeats[2];
            repeats[2] = repeats[1];
            repeats[1] = repeats[0];
            repeats[0] = third;
        }
        _ => unreachable!("repeat offset values are constrained above"),
    }
}

fn zstd_execute_sequences(
    literals: &[u8],
    sequences: &[ZstdSequence],
    out: &mut Vec<u8>,
    repeats: &mut [usize; 3],
) -> Result<(), String> {
    let mut literal_pos = 0usize;
    for sequence in sequences {
        let literal_end = literal_pos
            .checked_add(sequence.literal_len)
            .ok_or_else(|| "zstd: literal cursor overflow".to_string())?;
        let literal_run = literals
            .get(literal_pos..literal_end)
            .ok_or_else(|| "zstd: sequence consumes missing literals".to_string())?;
        zstd_extend_output(out, literal_run)?;
        literal_pos = literal_end;

        let offset =
            zstd_resolve_repeat_offset(sequence.offset_value, sequence.literal_len, repeats)?;
        zstd_copy_match(out, offset, sequence.match_len)?;
        zstd_update_repeat_offsets(repeats, sequence.offset_value, sequence.literal_len, offset);
    }
    zstd_extend_output(
        out,
        literals
            .get(literal_pos..)
            .ok_or_else(|| "zstd: literal cursor outside section".to_string())?,
    )
}

fn zstd_parse_fse_sequence_input(bytes: &[u8]) -> Result<ZstdFseSequenceInput<'_>, String> {
    let (count, count_len) = zstd_read_sequence_count(bytes)?;
    if count == 0 {
        return Err("zstd: FSE carrier requires a nonzero sequence count".into());
    }
    let modes = *bytes
        .get(count_len)
        .ok_or_else(|| "zstd: truncated sequence modes".to_string())?;
    if modes & 3 != 0 {
        return Err("zstd: reserved sequence mode bits".into());
    }
    let mut pos = count_len + 1;
    let mut logs = [0u8; 3];
    let mut tables: [Option<Vec<ZstdFseDecodeEntry>>; 3] = [None, None, None];
    for (index, (mode, max_symbol, max_log, predefined_log)) in [
        (modes >> 6, 35usize, 9u8, 6u8),
        ((modes >> 4) & 3, 28usize, 8u8, 5u8),
        ((modes >> 2) & 3, 52usize, 9u8, 6u8),
    ]
    .into_iter()
    .enumerate()
    {
        logs[index] = match mode {
            0 => {
                tables[index] = Some(zstd_predefined_fse_decode_table(index)?);
                predefined_log
            }
            1 => {
                let symbol = *bytes
                    .get(pos)
                    .ok_or_else(|| "zstd: truncated RLE sequence table".to_string())?;
                if usize::from(symbol) > max_symbol {
                    return Err("zstd: RLE sequence symbol exceeds alphabet".into());
                }
                tables[index] = Some(vec![ZstdFseDecodeEntry {
                    symbol: u16::from(symbol),
                    bits: 0,
                    baseline: 0,
                }]);
                pos += 1;
                0
            }
            2 => {
                let (counts, log, used) = zstd_read_fse_normalized_counts(
                    bytes
                        .get(pos..)
                        .ok_or_else(|| "zstd: truncated FSE table description".to_string())?,
                    max_symbol,
                    max_log,
                )?;
                tables[index] = Some(zstd_build_fse_decode_table(&counts, log)?);
                pos += used;
                log
            }
            3 => return Err("zstd: repeated FSE sequence tables are not yet supported".into()),
            _ => unreachable!("two-bit sequence mode"),
        };
        if pos > bytes.len() {
            return Err("zstd: truncated sequence table".into());
        }
    }
    let mut stream = ZstdReverseBitReader::new(
        bytes
            .get(pos..)
            .ok_or_else(|| "zstd: missing reverse FSE bitstream".to_string())?,
    )?;

    let states = [
        stream.read(logs[0])? as usize,
        stream.read(logs[1])? as usize,
        stream.read(logs[2])? as usize,
    ];
    Ok(ZstdFseSequenceInput {
        count,
        tables: [
            tables[0]
                .take()
                .ok_or_else(|| "zstd: predefined LL FSE table is not yet supported".to_string())?,
            tables[1]
                .take()
                .ok_or_else(|| "zstd: predefined OF FSE table is not yet supported".to_string())?,
            tables[2]
                .take()
                .ok_or_else(|| "zstd: predefined ML FSE table is not yet supported".to_string())?,
        ],
        states,
        bitstream: bytes
            .get(pos..)
            .ok_or_else(|| "zstd: missing reverse FSE bitstream".to_string())?,
        bitstream_end_bit: stream.end_bit,
    })
}

fn zstd_decompress_raw_literal_block_into(
    block: &[u8],
    out: &mut Vec<u8>,
    repeats: &mut [usize; 3],
) -> Result<(), String> {
    let (header_len, literal_len) = zstd_raw_literal_header(block)?;
    let literal_end = header_len
        .checked_add(literal_len)
        .ok_or_else(|| "zstd: literal size overflow".to_string())?;
    let literals = block
        .get(header_len..literal_end)
        .ok_or_else(|| "zstd: truncated raw literals".to_string())?;
    let sequences = block
        .get(literal_end..)
        .ok_or_else(|| "zstd: truncated sequences section".to_string())?;
    let (sequence_count, count_len) = zstd_read_sequence_count(sequences)?;
    if sequence_count != 0 {
        let input = zstd_parse_fse_sequence_input(sequences)?;
        let decoded = zstd_decode_fse_sequences(&input)?;
        return zstd_execute_sequences(literals, &decoded, out, repeats);
    }
    if count_len != 1 || literal_end + count_len != block.len() {
        return Err("zstd: trailing data after zero-sequence block".into());
    }
    zstd_extend_output(out, literals)
}

fn zstd_decompress_raw_literal_block(block: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    zstd_decompress_raw_literal_block_into(block, &mut out, &mut [1, 4, 8])?;
    Ok(out)
}

fn zstd_decompress_raw_frame(input: &[u8]) -> Result<(Vec<u8>, usize), String> {
    if input.len() < 5 || input[0..4] != [0x28, 0xB5, 0x2F, 0xFD] {
        return Err("zstd: invalid frame magic".into());
    }
    let mut pos = 4usize;
    let fhd = input[pos];
    pos += 1;
    let single_segment = (fhd & 0x20) != 0;
    let dict_id_flag = fhd & 0x03;
    let fcs_flag = fhd >> 6;
    if !single_segment {
        pos += 1;
    }
    pos += match dict_id_flag {
        0 => 0,
        1 => 1,
        2 => 2,
        _ => 4,
    };
    pos += match fcs_flag {
        0 => usize::from(single_segment),
        1 => 2,
        2 => 4,
        _ => 8,
    };
    let mut out = Vec::new();
    let mut repeats = [1, 4, 8];
    loop {
        if pos + 3 > input.len() {
            return Err("zstd: truncated block header".into());
        }
        let bh =
            (input[pos] as u32) | ((input[pos + 1] as u32) << 8) | ((input[pos + 2] as u32) << 16);
        pos += 3;
        let last = (bh & 1) != 0;
        let btype = (bh >> 1) & 3;
        let bsize = (bh >> 3) as usize;
        match btype {
            0 => {
                if pos + bsize > input.len() {
                    return Err("zstd: truncated raw block".into());
                }
                zstd_extend_output(&mut out, &input[pos..pos + bsize])?;
                pos += bsize;
            }
            1 => {
                if pos >= input.len() {
                    return Err("zstd: truncated RLE block".into());
                }
                let b = input[pos];
                pos += 1;
                let repeated = vec![b; bsize];
                zstd_extend_output(&mut out, &repeated)?;
            }
            2 => {
                let end = pos
                    .checked_add(bsize)
                    .ok_or_else(|| "zstd: compressed block size overflow".to_string())?;
                let block = input
                    .get(pos..end)
                    .ok_or_else(|| "zstd: truncated compressed block".to_string())?;
                zstd_decompress_raw_literal_block_into(block, &mut out, &mut repeats)?;
                pos = end;
            }
            _ => return Err("zstd: reserved block type".into()),
        }
        if last {
            break;
        }
    }
    Ok((out, pos))
}

fn zstd_decompress_raw(input: &[u8]) -> Result<Vec<u8>, String> {
    let mut offset = 0usize;
    let mut output = Vec::new();
    loop {
        let (frame, consumed) = zstd_decompress_raw_frame(&input[offset..])?;
        output.extend(frame);
        offset = offset
            .checked_add(consumed)
            .ok_or_else(|| "zstd: frame offset overflow".to_string())?;
        if input.get(offset..offset + 4) != Some(&[0x28, 0xB5, 0x2F, 0xFD]) {
            break;
        }
    }
    Ok(output)
}

fn zstd_declared_content_size(input: &[u8]) -> Option<usize> {
    if input.len() < 6 || input[0..4] != [0x28, 0xB5, 0x2F, 0xFD] {
        return None;
    }
    let fhd = input[4];
    let single = fhd & 0x20 != 0;
    let dict = match fhd & 3 {
        0 => 0,
        1 => 1,
        2 => 2,
        _ => 4,
    };
    let pos = 5 + if single { 0 } else { 1 } + dict;
    let n = match fhd >> 6 {
        0 if single => 1,
        0 => 0,
        1 => 2,
        2 => 4,
        _ => 8,
    };
    if n == 0 || pos + n > input.len() {
        return None;
    }
    let mut value = 0usize;
    for i in 0..n {
        value |= (input[pos + i] as usize) << (8 * i);
    }
    Some(if n == 2 && (fhd >> 6) == 1 {
        value + 256
    } else {
        value
    })
}

fn zstd_over_buffer_limit(rt: &mut Runtime, input: &[u8]) -> bool {
    let limit = match rt.global_get("__cruft_zlib_kmax_length") {
        Value::Number(n) => n as usize,
        _ => usize::MAX,
    };
    zstd_declared_content_size(input).is_some_and(|size| size > limit)
}

fn zstd_buffer_limit_error(rt: &mut Runtime) -> Value {
    rusty_js_runtime::intrinsics::make_error_instance(
        rt,
        "RangeError",
        "Cannot create a Buffer larger than kMaxLength",
    )
    .map(Value::Object)
    .unwrap_or_else(|| {
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            "RangeError: Cannot create a Buffer larger than kMaxLength",
        )))
    })
}

fn zlib_max_output_error(rt: &mut Runtime, limit: usize) -> Value {
    let message = format!("Cannot create a Buffer larger than {limit} bytes");
    match rusty_js_runtime::intrinsics::make_error_instance(rt, "RangeError", &message) {
        Some(id) => {
            rt.object_set(
                id,
                "code".into(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                    "ERR_BUFFER_TOO_LARGE",
                ))),
            );
            Value::Object(id)
        }
        None => Value::String(Rc::new(rusty_js_runtime::value::JsString::from(message))),
    }
}

fn zlib_output_within_captured_buffer_limit(
    rt: &mut Runtime,
    output_len: usize,
) -> Result<(), RuntimeError> {
    let limit = match rt.global_get("__cruft_zlib_kmax_length") {
        Value::Number(n) if n >= 0.0 => n as usize,
        _ => usize::MAX,
    };
    if output_len <= limit {
        return Ok(());
    }
    let error = zstd_buffer_limit_error(rt);
    if let Value::Object(id) = error {
        rt.object_set(
            id,
            "code".into(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                "ERR_BUFFER_TOO_LARGE",
            ))),
        );
        return Err(RuntimeError::Thrown(Value::Object(id)));
    }
    Err(RuntimeError::RangeError(
        "Cannot create a Buffer larger than kMaxLength".into(),
    ))
}

fn zstd_compress_res(input: &[u8]) -> Result<Vec<u8>, String> {
    Ok(zstd_compress(input))
}

fn zstd_decode_window_log_max(rt: &mut Runtime, opts: Option<&Value>) -> Option<u32> {
    let Value::Object(opts) = opts? else {
        return None;
    };
    let Value::Object(params) = rt.object_get(*opts, "params") else {
        return None;
    };
    match rt.object_get(params, "100") {
        Value::Number(value) if value.is_finite() && value.fract() == 0.0 && value >= 0.0 => {
            Some(value as u32)
        }
        _ => None,
    }
}

fn zstd_compression_level(rt: &mut Runtime, opts: Option<&Value>) -> i32 {
    let Some(Value::Object(opts)) = opts else {
        return 3;
    };
    let Value::Object(params) = rt.object_get(*opts, "params") else {
        return 3;
    };
    match rt.object_get(params, "100") {
        Value::Number(value) if value.is_finite() && value.fract() == 0.0 => value as i32,
        _ => 3,
    }
}

fn zstd_option_error(rt: &mut Runtime, kind: &str, code: &str, message: String) -> RuntimeError {
    if let Some(id) = rusty_js_runtime::intrinsics::make_error_instance(rt, kind, &message) {
        rt.object_set(
            id,
            "code".into(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(code))),
        );
        RuntimeError::Thrown(Value::Object(id))
    } else {
        RuntimeError::TypeError(message)
    }
}

fn validate_zstd_options(
    rt: &mut Runtime,
    opts: Option<&Value>,
    decode: bool,
) -> Result<(), RuntimeError> {
    let Some(Value::Object(opts)) = opts else {
        return Ok(());
    };

    let dictionary = rt.object_get(*opts, "dictionary");
    if !matches!(dictionary, Value::Undefined) {
        match dictionary {
            Value::Object(id)
                if rt.typed_array_views.contains_key(&id)
                    || rt.obj(id).is_buffer
                    || rt.array_buffers.contains_key(&id) => {}
            _ => return Err(zlib_dictionary_error(rt, &dictionary)),
        }
    }
    if !decode {
        let _ = zstd_pledged_src_size(rt, *opts)?;
    }
    for name in ["flush", "finishFlush"] {
        let value = rt.object_get(*opts, name);
        if !matches!(value, Value::Undefined) {
            match value {
                Value::Number(n)
                    if n.is_finite() && n.fract() == 0.0 && (0.0..=2.0).contains(&n) => {}
                _ => {
                    let received = rusty_js_runtime::abstract_ops::to_string(&value)
                        .as_str()
                        .to_string();
                    return Err(zstd_option_error(
                        rt,
                        "RangeError",
                        "ERR_OUT_OF_RANGE",
                        format!(
                            "The value of \"options.{name}\" is out of range. It must be >= 0 and <= 2. Received {received}"
                        ),
                    ));
                }
            }
        }
    }
    let Value::Object(params) = rt.object_get(*opts, "params") else {
        return Ok(());
    };
    let mut seen = HashSet::new();
    for key in rt.ordinary_own_enumerable_string_keys(params) {
        let number = key.as_str().parse::<i32>().ok();
        let canonical = number
            .map(|value| value.to_string())
            .unwrap_or_else(|| key.as_str().to_string());
        if !seen.insert(canonical) {
            return Err(zstd_option_error(
                rt,
                "RangeError",
                "ERR_ZSTD_INVALID_PARAM",
                format!("{} is not a valid zstd parameter", key.as_str()),
            ));
        }
        let valid = match number {
            Some(0) => true,
            Some(100) if decode => true,
            Some(100..=107 | 160..=164 | 200..=202 | 400..=402) if !decode => true,
            _ => false,
        };
        if !valid {
            return Err(zstd_option_error(
                rt,
                "RangeError",
                "ERR_ZSTD_INVALID_PARAM",
                format!("{} is not a valid zstd parameter", key.as_str()),
            ));
        }
        let value = rt.object_get(params, key.as_str());

        if !matches!(value, Value::Number(_)) {
            return Err(zlib_brotli_param_type_error(rt, &value));
        }
        let invalid_value = match number {
            Some(107) => {
                !matches!(value, Value::Number(n) if n.is_finite() && n.fract() == 0.0 && (1.0..=9.0).contains(&n))
            }
            Some(100) if decode => {
                !matches!(value, Value::Number(n) if n.is_finite() && n.fract() == 0.0 && (10.0..=31.0).contains(&n))
            }
            _ => false,
        };
        if invalid_value {
            return Err(zstd_option_error(
                rt,
                "Error",
                "ERR_ZLIB_INITIALIZATION_FAILED",
                "Setting parameter failed".to_string(),
            ));
        }
    }
    Ok(())
}

fn zstd_pledged_src_size(rt: &mut Runtime, opts: ObjectRef) -> Result<Option<usize>, RuntimeError> {
    match rt.object_get(opts, "pledgedSrcSize") {
        Value::Undefined => Ok(None),
        Value::Number(size)
            if size.is_finite()
                && size.fract() == 0.0
                && (0.0..=9_007_199_254_740_991.0).contains(&size) =>
        {
            Ok(Some(size as usize))
        }
        Value::Number(size) => Err(zstd_option_error(
            rt,
            "RangeError",
            "ERR_OUT_OF_RANGE",
            format!("The value of \"options.pledgedSrcSize\" is out of range. Received {size}"),
        )),
        value => Err(zstd_option_error(
            rt,
            "TypeError",
            "ERR_INVALID_ARG_TYPE",
            format!(
                "The \"options.pledgedSrcSize\" property must be of type number. Received {}",
                rusty_js_runtime::abstract_ops::to_string(&value).as_str()
            ),
        )),
    }
}

fn zstd_pledged_src_size_error(rt: &mut Runtime) -> Value {
    rusty_js_runtime::intrinsics::make_error_instance(
        rt,
        "Error",
        "Source size does not match pledgedSrcSize",
    )
    .map(|id| {
        rt.object_set(
            id,
            "code".into(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                "ZSTD_error_srcSize_wrong",
            ))),
        );
        rt.object_set(id, "errno".into(), Value::Number(72.0));
        Value::Object(id)
    })
    .unwrap_or_else(|| {
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            "Source size does not match pledgedSrcSize",
        )))
    })
}

fn zstd_window_too_large_error(rt: &mut Runtime) -> Value {
    let message = "Frame requires a larger window than the configured maximum";
    let error = rusty_js_runtime::intrinsics::make_error_instance(rt, "Error", message)
        .map(Value::Object)
        .unwrap_or_else(|| {
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(message)))
        });
    if let Value::Object(id) = &error {
        rt.object_set(
            *id,
            "code".into(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                "ZSTD_error_frameParameter_windowTooLarge",
            ))),
        );
    }
    error
}

fn zlib_arg_type_error(rt: &mut Runtime, value: &Value) -> RuntimeError {
    let received = match value {
        Value::Null => "null".to_string(),
        Value::Undefined => "undefined".to_string(),
        Value::Number(_) => format!(
            "type number ({})",
            rusty_js_runtime::abstract_ops::to_string(value).as_str()
        ),
        Value::Boolean(b) => format!("type boolean ({b})"),
        Value::Object(id) => {
            let ctor = match rt.object_get(*id, "constructor") {
                Value::Object(c) => match rt.object_get(c, "name") {
                    Value::String(s) => s.as_str().to_string(),
                    _ => "Object".to_string(),
                },
                _ => "Object".to_string(),
            };
            format!("an instance of {ctor}")
        }
        other => format!(
            "type {}",
            rusty_js_runtime::abstract_ops::to_string(other).as_str()
        ),
    };
    let msg = format!(
        "The \"buffer\" argument must be of type string or an instance of Buffer, \
         TypedArray, DataView, or ArrayBuffer. Received {received}"
    );
    let ctor = rt.global_get("TypeError");
    if let Ok(Value::Object(id)) = rt.construct(
        ctor,
        vec![Value::String(Rc::new(
            rusty_js_runtime::value::JsString::from(msg.clone()),
        ))],
    ) {
        rt.object_set(
            id,
            "code".into(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                "ERR_INVALID_ARG_TYPE",
            ))),
        );
        return RuntimeError::Thrown(Value::Object(id));
    }
    RuntimeError::TypeError(msg)
}

fn zlib_crc32_seed_error(rt: &mut Runtime, value: &Value) -> RuntimeError {
    let message = match value {
        Value::Number(n) if !n.is_finite() || n.fract() != 0.0 => format!(
            "The value of \"value\" is out of range. It must be an integer. Received {}",
            rusty_js_runtime::abstract_ops::to_string(value).as_str()
        ),
        Value::Number(n) => format!(
            "The value of \"value\" is out of range. It must be >= 0 && <= 4294967295. Received {}",
            rusty_js_runtime::abstract_ops::to_string(value).as_str()
        ),
        _ => format!(
            "The \"value\" argument must be of type number. Received {}",
            match value {
                Value::String(s) => format!("type string ('{}')", s.as_str()),
                Value::Null => "null".to_string(),
                Value::Boolean(b) => format!("type boolean ({b})"),
                _ => "an instance of Object".to_string(),
            }
        ),
    };
    let (kind, code) = match value {
        Value::Number(_) => ("RangeError", "ERR_OUT_OF_RANGE"),
        _ => ("TypeError", "ERR_INVALID_ARG_TYPE"),
    };
    if let Some(id) = rusty_js_runtime::intrinsics::make_error_instance(rt, kind, &message) {
        rt.object_set(
            id,
            "code".into(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(code))),
        );
        return RuntimeError::Thrown(Value::Object(id));
    }
    RuntimeError::TypeError(message)
}

fn zlib_option_error(
    rt: &mut Runtime,
    name: &str,
    value: &Value,
    min: f64,
    max: f64,
) -> RuntimeError {
    let received = rusty_js_runtime::abstract_ops::to_string(value)
        .as_str()
        .to_string();
    let (kind, code, message) = match value {
        Value::Number(n) if !n.is_finite() => (
            "RangeError",
            "ERR_OUT_OF_RANGE",
            format!("The value of \"options.{name}\" is out of range. It must be a finite number. Received {received}"),
        ),
        Value::Number(n) if *n < min || *n > max || n.fract() != 0.0 => (
            "RangeError",
            "ERR_OUT_OF_RANGE",
            if max.is_infinite() {
                format!("The value of \"options.{name}\" is out of range. It must be >= {min:.0}. Received {received}")
            } else {
                format!("The value of \"options.{name}\" is out of range. It must be >= {min:.0} and <= {max:.0}. Received {received}")
            },
        ),
        Value::Number(_) => unreachable!("valid numeric options do not produce errors"),
        _ => (
            "TypeError",
            "ERR_INVALID_ARG_TYPE",
            format!("The \"options.{name}\" property must be of type number. Received type {}", match value {
                Value::String(s) => format!("string ('{}')", s.as_str()),
                Value::Boolean(b) => format!("boolean ({b})"),
                Value::Null => "object (null)".to_string(),
                _ => "object".to_string(),
            }),
        ),
    };
    let id = rusty_js_runtime::intrinsics::make_error_instance(rt, kind, &message);
    if let Some(id) = id {
        rt.object_set(
            id,
            "code".into(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(code))),
        );
        RuntimeError::Thrown(Value::Object(id))
    } else {
        RuntimeError::TypeError(message)
    }
}

fn zlib_brotli_param_type_error(rt: &mut Runtime, value: &Value) -> RuntimeError {
    let received = match value {
        Value::String(s) => format!("string ('{}')", s.as_str()),
        Value::Null => "object (null)".to_string(),
        _ => "object".to_string(),
    };
    let message = format!(
        "The \"options.params[key]\" property must be of type number. Received type {received}"
    );
    if let Some(id) = rusty_js_runtime::intrinsics::make_error_instance(rt, "TypeError", &message) {
        rt.object_set(
            id,
            "code".into(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                "ERR_INVALID_ARG_TYPE",
            ))),
        );
        RuntimeError::Thrown(Value::Object(id))
    } else {
        RuntimeError::TypeError(message)
    }
}

fn zlib_params_error(
    rt: &mut Runtime,
    name: &str,
    value: &Value,
    min: f64,
    max: f64,
) -> RuntimeError {
    let received = rusty_js_runtime::abstract_ops::to_string(value)
        .as_str()
        .to_string();
    let (kind, code, message) = match value {
        Value::Number(n) if !n.is_finite() => (
            "RangeError", "ERR_OUT_OF_RANGE",
            format!("The value of \"{name}\" is out of range. It must be a finite number. Received {received}"),
        ),
        Value::Number(n) if *n < min || *n > max || n.fract() != 0.0 => (
            "RangeError", "ERR_OUT_OF_RANGE",
            format!("The value of \"{name}\" is out of range. It must be >= {min:.0} and <= {max:.0}. Received {received}"),
        ),
        Value::Number(_) => unreachable!("valid params do not produce errors"),
        _ => (
            "TypeError", "ERR_INVALID_ARG_TYPE",
            format!("The \"{name}\" argument must be of type number. Received type {}", match value {
                Value::String(s) => format!("string ('{}')", s.as_str()),
                Value::Boolean(b) => format!("boolean ({b})"),
                Value::Null => "object (null)".to_string(),
                _ => "object".to_string(),
            }),
        ),
    };
    if let Some(id) = rusty_js_runtime::intrinsics::make_error_instance(rt, kind, &message) {
        rt.object_set(
            id,
            "code".into(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(code))),
        );
        RuntimeError::Thrown(Value::Object(id))
    } else {
        RuntimeError::TypeError(message)
    }
}

fn zlib_dictionary_error(rt: &mut Runtime, value: &Value) -> RuntimeError {
    let received = match value {
        Value::String(s) => format!("type string ('{}')", s.as_str()),
        Value::Null => "null".to_string(),
        Value::Number(_) | Value::Boolean(_) => format!(
            "type {} ({})",
            if matches!(value, Value::Number(_)) {
                "number"
            } else {
                "boolean"
            },
            rusty_js_runtime::abstract_ops::to_string(value).as_str()
        ),
        _ => "an instance of Object".to_string(),
    };
    let message = format!("The \"options.dictionary\" property must be an instance of Buffer, TypedArray, DataView, or ArrayBuffer. Received {received}");
    if let Some(id) = rusty_js_runtime::intrinsics::make_error_instance(rt, "TypeError", &message) {
        rt.object_set(
            id,
            "code".into(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                "ERR_INVALID_ARG_TYPE",
            ))),
        );
        RuntimeError::Thrown(Value::Object(id))
    } else {
        RuntimeError::TypeError(message)
    }
}

fn validate_deflate_options(
    rt: &mut Runtime,
    opts: Option<&Value>,
    format: &str,
    decode: bool,
) -> Result<(), RuntimeError> {
    let Some(Value::Object(opts)) = opts else {
        return Ok(());
    };

    let window_floor = if format == "gzip" && !decode {
        9.0
    } else {
        8.0
    };
    for (name, min, max) in [
        ("chunkSize", ZLIB_MIN_CHUNK as f64, f64::INFINITY),
        ("windowBits", window_floor, 15.0),
        ("level", -1.0, 9.0),
        ("memLevel", 1.0, 9.0),
        ("strategy", 0.0, 4.0),
    ] {
        let value = rt.object_get(*opts, name);
        if !matches!(value, Value::Undefined) {
            match value {
                Value::Number(n)
                    if n.is_nan()
                        || (name == "windowBits"
                            && decode
                            && format != "deflate-raw"
                            && n == 0.0)
                        || (n.is_finite() && n >= min && n <= max) => {}
                _ => return Err(zlib_option_error(rt, name, &value, min, max)),
            }
        }
    }
    for name in ["flush", "finishFlush"] {
        let value = rt.object_get(*opts, name);
        if !matches!(value, Value::Undefined) {
            match value {
                Value::Number(n)
                    if n.is_nan()
                        || (n.is_finite() && n.fract() == 0.0 && (0.0..=5.0).contains(&n)) => {}
                _ => return Err(zlib_option_error(rt, name, &value, 0.0, 5.0)),
            }
        }
    }
    let max_output = rt.object_get(*opts, "maxOutputLength");
    if !matches!(max_output, Value::Undefined) {
        match max_output {
            Value::Number(n) if n.is_finite() && n >= 1.0 && n <= 9007199254740991.0 => {}
            _ => {
                return Err(zlib_option_error(
                    rt,
                    "maxOutputLength",
                    &max_output,
                    1.0,
                    9007199254740991.0,
                ))
            }
        }
    }
    let dictionary = rt.object_get(*opts, "dictionary");
    if !matches!(dictionary, Value::Undefined) {
        match dictionary {
            Value::Object(id)
                if rt.typed_array_views.contains_key(&id)
                    || rt.obj(id).is_buffer
                    || rt.array_buffers.contains_key(&id) => {}
            _ => return Err(zlib_dictionary_error(rt, &dictionary)),
        }
    }
    Ok(())
}

fn validate_deflate_params(rt: &mut Runtime, args: &[Value]) -> Result<(), RuntimeError> {
    for (index, name, min, max) in [(0, "level", -1.0, 9.0), (1, "strategy", 0.0, 4.0)] {
        let Some(value) = args.get(index) else {
            continue;
        };
        match value {
            Value::Number(n) if n.is_finite() && n.fract() == 0.0 && *n >= min && *n <= max => {}
            _ => return Err(zlib_params_error(rt, name, value, min, max)),
        }
    }
    Ok(())
}

fn zlib_flush_kind_error(rt: &mut Runtime, value: &Value, max: f64) -> RuntimeError {
    let received = rusty_js_runtime::abstract_ops::to_string(value)
        .as_str()
        .to_string();
    let (kind, code, message) = match value {
        Value::Number(n) if n.fract() == 0.0 && (*n < 0.0 || *n > max) => (
            "RangeError",
            "ERR_OUT_OF_RANGE",
            format!(
                "The value of \"kind\" is out of range. It must be >= 0 and <= {max:.0}. Received {received}"
            ),
        ),
        _ => (
            "TypeError",
            "ERR_INVALID_ARG_TYPE",
            format!(
                "The \"kind\" argument must be of type number. Received type {}",
                match value {
                    Value::String(s) => format!("string ('{}')", s.as_str()),
                    Value::Boolean(b) => format!("boolean ({b})"),
                    Value::Null => "object (null)".to_string(),
                    _ => "object".to_string(),
                }
            ),
        ),
    };
    if let Some(id) = rusty_js_runtime::intrinsics::make_error_instance(rt, kind, &message) {
        rt.object_set(
            id,
            "code".into(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(code))),
        );
        RuntimeError::Thrown(Value::Object(id))
    } else {
        RuntimeError::TypeError(message)
    }
}

fn validate_zlib_flush_kind(rt: &mut Runtime, args: &[Value]) -> Result<(), RuntimeError> {
    let Some(kind) = args.first() else {
        return Ok(());
    };

    if rt.is_callable(kind)
        || matches!(kind, Value::Undefined)
        || matches!(kind, Value::Number(n) if n.is_nan())
    {
        return Ok(());
    }
    let this = match rt.current_this() {
        Value::Object(id) => id,
        _ => return Ok(()),
    };
    let max = if matches!(rt.object_get(this, ZLIB_BROTLI_SLOT), Value::Boolean(true)) {
        3.0
    } else if matches!(rt.object_get(this, ZLIB_FORMAT_SLOT), Value::String(ref s) if s.as_str() == "zstd")
    {
        2.0
    } else {
        5.0
    };
    match kind {
        Value::Number(n) if n.is_finite() && n.fract() == 0.0 && (0.0..=max).contains(n) => Ok(()),
        _ => Err(zlib_flush_kind_error(rt, kind, max)),
    }
}

fn zlib_buffer_out_of_bounds_error(rt: &mut Runtime, message: &str) -> RuntimeError {
    if let Some(id) = rusty_js_runtime::intrinsics::make_error_instance(rt, "RangeError", message) {
        rt.object_set(
            id,
            "code".into(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                "ERR_OUT_OF_RANGE",
            ))),
        );
        RuntimeError::Thrown(Value::Object(id))
    } else {
        RuntimeError::RangeError(message.into())
    }
}

fn zlib_view_input_bytes(rt: &mut Runtime, id: ObjectRef) -> Result<Option<Vec<u8>>, RuntimeError> {
    let Some(bytes) = rt.typed_array_view_bytes(id) else {
        return Ok(None);
    };
    let actual_len = bytes.len();

    for property in ["length", "byteLength"] {

        match rt.spec_get(&Value::Object(id), property)? {
            Value::Number(length)
                if !length.is_finite() || length < 0.0 || length > actual_len as f64 =>
            {
                return Err(zlib_buffer_out_of_bounds_error(
                    rt,
                    "input buffer is out of bounds",
                ));
            }
            _ => {}
        }
    }
    Ok(Some(bytes))
}

fn bytes_from_value(rt: &mut Runtime, value: &Value) -> Result<Vec<u8>, RuntimeError> {
    match value {
        Value::String(s) => Ok(s.as_bytes().to_vec()),
        Value::Object(id) => {

            let is_view = rt.typed_array_views.contains_key(id) || rt.obj(*id).is_buffer;
            if is_view {
                if let Some(bytes) = zlib_view_input_bytes(rt, *id)? {
                    return Ok(bytes);
                }
                let len = match rt.object_get(*id, "length") {
                    Value::Number(n) if n >= 0.0 => n as usize,
                    _ => 0,
                };
                let mut bytes = Vec::with_capacity(len);
                for i in 0..len {
                    let b = match rt.object_get(*id, &i.to_string()) {
                        Value::Number(n) => n as u8,
                        Value::String(s) if !s.is_empty() => s.as_bytes()[0],
                        _ => 0,
                    };
                    bytes.push(b);
                }
                return Ok(bytes);
            }
            if let Some(rec) = rt.array_buffers.get(id) {
                return Ok(rec.data.clone());
            }
            Err(zlib_arg_type_error(rt, value))
        }
        _ => Err(zlib_arg_type_error(rt, value)),
    }
}

fn buffer_from_bytes(rt: &mut Runtime, bytes: &[u8]) -> Value {
    crate::node_stubs::intrinsic_buffer_from_bytes(rt, bytes)
}

fn numeric_option(rt: &mut Runtime, opts: Option<&Value>, name: &str) -> Option<f64> {
    match opts {
        Some(Value::Object(id)) => match rt.object_get(*id, name) {
            Value::Number(n) if n.is_finite() => Some(n),
            _ => None,
        },
        _ => None,
    }
}

fn validate_zlib_window_bits(
    _rt: &mut Runtime,
    _opts: Option<&Value>,
    _format: &str,
    _decode: bool,
) -> Result<(), RuntimeError> {
    Ok(())
}

fn zlib_chunk_size(rt: &mut Runtime, opts: Option<&Value>) -> usize {
    numeric_option(rt, opts, "chunkSize")
        .filter(|n| *n >= 0.0)
        .map(|n| n as usize)
        .unwrap_or(16 * 1024)
        .max(ZLIB_MIN_CHUNK)
}

fn write_bytes_into_buffer(rt: &mut Runtime, out: ObjectRef, offset: usize, bytes: &[u8]) {
    for (i, byte) in bytes.iter().enumerate() {
        rt.object_set(out, (offset + i).to_string(), Value::Number(*byte as f64));
    }
}

fn zlib_decode_error(rt: &mut Runtime, method: &str, err: impl std::fmt::Display) -> RuntimeError {
    RuntimeError::Thrown(zlib_error_value(rt, method, err))
}

fn zlib_decode_limit_for_input(_input_len: usize) -> usize {

    ZLIB_DEFAULT_MAX_OUTPUT
}

fn check_zlib_stream_input_len(input_len: usize) -> Result<(), String> {
    if input_len > ZLIB_STREAM_MAX_INPUT {
        Err(format!(
            "compressed input exceeded node:zlib stream limit: {input_len} > {ZLIB_STREAM_MAX_INPUT}"
        ))
    } else {
        Ok(())
    }
}

fn check_zlib_decode_ratio(input_len: usize, output_len: usize) -> Result<(), String> {
    let max = zlib_decode_limit_for_input(input_len);
    if output_len > max {
        Err(format!(
            "decompressed output exceeded node:zlib ratio limit: {output_len} > {max}"
        ))
    } else {
        Ok(())
    }
}

fn finish_zlib_codec_with_policy(
    codec: StreamCodec,
    input_len: usize,
    decode: bool,
) -> Result<Vec<u8>, String> {
    let out = if decode {
        codec
            .finish_with_limit(zlib_decode_limit_for_input(input_len))
            .map_err(|err| err.to_string())?
    } else {
        codec.finish().map_err(|err| err.to_string())?
    };
    if decode {
        check_zlib_decode_ratio(input_len, out.len())?;
    }
    Ok(out)
}

fn completed_stream_member(
    rt: &mut Runtime,
    stream: ObjectRef,
    input: &[u8],
) -> Option<Result<(Vec<u8>, usize), String>> {
    if !matches!(
        rt.object_get(stream, ZLIB_DECODE_SLOT),
        Value::Boolean(true)
    ) {
        return None;
    }
    let limit = zlib_decode_limit_for_input(input.len());
    if matches!(
        rt.object_get(stream, ZLIB_BROTLI_SLOT),
        Value::Boolean(true)
    ) {

        let dictionary = brotli_stream_dictionary(rt, stream);
        return Some(
            rusty_compression::brotli_decode_member_with_dictionary(input, &dictionary)
                .map_err(|err| err.to_string())
                .and_then(|(output, consumed)| {
                    if output.len() > limit {
                        return Err("maximum size exceeded".to_string());
                    }
                    Ok((output, consumed))
                }),
        );
    }
    match stream_compression_format(rt, stream, input) {
        CompressionFormat::Raw => Some(
            inflate_member_with_limit(input, limit)
                .map(|member| (member.output, member.consumed))
                .map_err(|err| err.to_string()),
        ),
        CompressionFormat::Zlib => Some(
            zlib_inflate_member_with_limit(input, limit)
                .map(|member| (member.output, member.consumed))
                .map_err(|err| err.to_string()),
        ),
        CompressionFormat::Gzip => None,
    }
}

fn schedule_completed_stream_if_ready(rt: &mut Runtime, stream: ObjectRef) {
    if matches!(
        rt.object_get(stream, ZLIB_TERMINAL_FINISH_SCHEDULED_SLOT),
        Value::Boolean(true)
    ) {
        return;
    }
    let input = match rt.object_get(stream, ZLIB_INPUT_SLOT) {
        Value::Object(id) => bytes_from_value(rt, &Value::Object(id)).unwrap_or_default(),
        _ => return,
    };
    if !matches!(completed_stream_member(rt, stream, &input), Some(Ok(_))) {
        return;
    }
    rt.object_set(
        stream,
        ZLIB_TERMINAL_FINISH_SCHEDULED_SLOT.into(),
        Value::Boolean(true),
    );
    rt.enqueue_host_phase_rooted(
        HostEnqueuePhase::HostCompletionMacrotask,
        "zlib completed decode member",
        vec![stream],
        move |rt| {
            finish_stream(rt, stream);
            Ok(())
        },
    );
}

fn zlib_error_value(rt: &mut Runtime, method: &str, message: impl std::fmt::Display) -> Value {

    let raw = format!("{message}");
    let is_truncation = raw == "unexpected end of file";
    let is_brotli_dictionary_failure = raw == "brotli: brotli dictionary required";

    let is_node_header_verbatim = matches!(
        raw.as_str(),
        "incorrect header check" | "unknown compression method" | "invalid window size"
    );
    let (code, errno) = if is_brotli_dictionary_failure {
        ("ERR__ERROR_FORMAT_DICTIONARY", -3.0)
    } else if is_truncation {
        ("Z_BUF_ERROR", -5.0)
    } else {
        ("Z_DATA_ERROR", -3.0)
    };
    let msg = if is_node_header_verbatim {
        raw.clone()
    } else {
        format!("node:zlib.{method} failed: {message}")
    };
    match rusty_js_runtime::intrinsics::make_error_instance(rt, "Error", &msg) {
        Some(id) => {
            rt.object_set(
                id,
                "code".into(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(code))),
            );
            rt.object_set(id, "errno".into(), Value::Number(errno));
            Value::Object(id)
        }
        None => Value::String(Rc::new(rusty_js_runtime::value::JsString::from(msg))),
    }
}

fn zlib_write_after_end_error(rt: &mut Runtime) -> Value {
    let msg = "write after end";
    match rusty_js_runtime::intrinsics::make_error_instance(rt, "Error", msg) {
        Some(id) => {
            rt.object_set(
                id,
                "code".into(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                    "ERR_STREAM_WRITE_AFTER_END",
                ))),
            );
            Value::Object(id)
        }
        None => Value::String(Rc::new(rusty_js_runtime::value::JsString::from(msg))),
    }
}

fn zlib_stream_destroyed_error(rt: &mut Runtime) -> Value {
    let msg = "Cannot call write after a stream was destroyed";
    match rusty_js_runtime::intrinsics::make_error_instance(rt, "Error", msg) {
        Some(id) => {
            rt.object_set(
                id,
                "code".into(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                    "ERR_STREAM_DESTROYED",
                ))),
            );
            Value::Object(id)
        }
        None => Value::String(Rc::new(rusty_js_runtime::value::JsString::from(msg))),
    }
}

fn zlib_reject_garbage_after_end(
    rt: &mut Runtime,
    opts: Option<&Value>,
    format: &str,
    input: &[u8],
) -> Result<(), RuntimeError> {
    let Some(Value::Object(opts)) = opts else {
        return Ok(());
    };
    if !matches!(
        rt.object_get(*opts, "rejectGarbageAfterEnd"),
        Value::Boolean(true)
    ) {
        return Ok(());
    }
    let format = match format {
        "zlib" => "deflate",
        other => other,
    };
    match rusty_compression::compressed_stream_len(format, input) {
        Ok(len) if len < input.len() => {
            let message = "Trailing junk found after the end of the compressed stream";
            match rusty_js_runtime::intrinsics::make_error_instance(rt, "TypeError", message) {
                Some(id) => {
                    rt.object_set(
                        id,
                        "code".into(),
                        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                            "ERR_TRAILING_JUNK_AFTER_STREAM_END",
                        ))),
                    );
                    Err(RuntimeError::Thrown(Value::Object(id)))
                }
                None => Err(RuntimeError::TypeError(message.into())),
            }
        }
        _ => Ok(()),
    }
}

fn register_sync_method(
    rt: &mut Runtime,
    host: rusty_js_runtime::ObjectRef,
    name: &'static str,
    op: fn(&[u8]) -> Result<Vec<u8>, String>,
) {
    register_method(rt, host, name, move |rt, args| {
        let info = zlib_options_info(rt, args);
        validate_zlib_window_bits(rt, args.get(1), zlib_stream_format_for_method(name), true)?;
        if !name.starts_with("brotli") && !name.starts_with("zstd") {
            validate_deflate_options(rt, args.get(1), zlib_stream_format_for_method(name), true)?;
        }
        let input = bytes_from_value(rt, &args.first().cloned().unwrap_or(Value::Undefined))?;
        zlib_reject_garbage_after_end(
            rt,
            args.get(1),
            zlib_stream_format_for_method(name),
            &input,
        )?;
        let out = op(&input).map_err(|err| zlib_decode_error(rt, name, err))?;
        zlib_output_within_captured_buffer_limit(rt, out.len())?;
        if info {
            Ok(zlib_info_result(
                rt,
                host,
                &out,
                zlib_engine_class(name, true),
                zlib_stream_format_for_method(name),
                true,
                name.starts_with("brotli"),
            ))
        } else {
            Ok(buffer_from_bytes(rt, &out))
        }
    });
}

fn register_sync_encoder(
    rt: &mut Runtime,
    host: rusty_js_runtime::ObjectRef,
    name: &'static str,
    op: fn(&[u8]) -> Result<Vec<u8>, String>,
) {
    register_method(rt, host, name, move |rt, args| {
        let info = zlib_options_info(rt, args);
        validate_zlib_window_bits(rt, args.get(1), zlib_stream_format_for_method(name), false)?;
        if !name.starts_with("brotli") && !name.starts_with("zstd") {
            validate_deflate_options(rt, args.get(1), zlib_stream_format_for_method(name), false)?;
        }
        let input = bytes_from_value(rt, &args.first().cloned().unwrap_or(Value::Undefined))?;
        let out = op(&input).map_err(|err| zlib_decode_error(rt, name, err))?;
        if info {
            Ok(zlib_info_result(
                rt,
                host,
                &out,
                zlib_engine_class(name, false),
                zlib_stream_format_for_method(name),
                false,
                name.starts_with("brotli"),
            ))
        } else {
            Ok(buffer_from_bytes(rt, &out))
        }
    });
}

fn gzip_header_error(bytes: &[u8]) -> Option<&'static str> {
    if bytes.len() >= 2 && (bytes[0] != 0x1f || bytes[1] != 0x8b) {
        return Some("incorrect header check");
    }
    if bytes.len() >= 3 && bytes[2] != 8 {
        return Some("unknown compression method");
    }
    None
}

fn zlib_header_error(bytes: &[u8]) -> Option<&'static str> {
    if bytes.len() >= 2 {
        let cmf = bytes[0];
        let flg = bytes[1];
        if ((cmf as u16) * 256 + flg as u16) % 31 != 0 {
            return Some("incorrect header check");
        }
        if (cmf & 0x0f) != 8 {
            return Some("unknown compression method");
        }
        if (cmf >> 4) > 7 {
            return Some("invalid window size");
        }
    }
    None
}

fn squeeze_gzip(bytes: &[u8]) -> Result<Vec<u8>, String> {
    press::squeeze_bytes(bytes, PressFormat::Gzip)
}

fn juice_gzip(bytes: &[u8]) -> Result<Vec<u8>, String> {
    if let Some(e) = gzip_header_error(bytes) {
        return Err(e.to_string());
    }
    press::juice_bytes_with_limit(bytes, PressFormat::Gzip, ZLIB_DEFAULT_MAX_OUTPUT).map_err(
        |error| match error.as_str() {

            "unsupported gzip compression method (only deflate=8)" => {
                "unknown compression method".to_string()
            }
            _ => error,
        },
    )
}

fn juice_unzip_auto(bytes: &[u8]) -> Result<Vec<u8>, String> {
    if bytes.starts_with(&[0x1f, 0x8b]) {
        juice_gzip(bytes)
    } else {
        juice_zlib(bytes)
    }
}

fn squeeze_zlib(bytes: &[u8]) -> Result<Vec<u8>, String> {
    press::squeeze_bytes(bytes, PressFormat::Zlib)
}

fn juice_zlib(bytes: &[u8]) -> Result<Vec<u8>, String> {
    if let Some(e) = zlib_header_error(bytes) {
        return Err(e.to_string());
    }
    press::juice_bytes_with_limit(bytes, PressFormat::Zlib, ZLIB_DEFAULT_MAX_OUTPUT)
}

fn squeeze_deflate(bytes: &[u8]) -> Result<Vec<u8>, String> {
    press::squeeze_bytes(bytes, PressFormat::Deflate)
}

fn juice_deflate(bytes: &[u8]) -> Result<Vec<u8>, String> {
    press::juice_bytes_with_limit(bytes, PressFormat::Deflate, ZLIB_DEFAULT_MAX_OUTPUT)
}

fn juice_brotli(bytes: &[u8]) -> Result<Vec<u8>, String> {
    press::juice_bytes_with_limit(bytes, PressFormat::Brotli, ZLIB_DEFAULT_MAX_OUTPUT)
}

fn brotli_decode_with_dictionary(bytes: &[u8], dictionary: &[u8]) -> Result<Vec<u8>, String> {
    rusty_compression::brotli_decode_with_dictionary(bytes, dictionary)
        .map_err(|err| err.to_string())
        .and_then(|out| {
            check_zlib_decode_ratio(bytes.len(), out.len())?;
            Ok(out)
        })
}

fn brotli_decode_with_output_limit(
    bytes: &[u8],
    dictionary: &[u8],
    limit: usize,
) -> Result<Vec<u8>, String> {

    let out = brotli_decode_with_dictionary(bytes, dictionary)?;
    if out.len() > limit {
        return Err("maximum size exceeded".into());
    }
    Ok(out)
}

fn brotli_encode_with_dictionary(
    bytes: &[u8],
    dictionary: &[u8],
    params: &rusty_compression::BrotliParams,
) -> Result<Vec<u8>, String> {
    rusty_compression::brotli_encode_with_dictionary(bytes, dictionary, params)
        .map_err(|err| err.to_string())
}

fn trailing_callback(rt: &Runtime, args: &[Value]) -> Option<Value> {
    args.last().cloned().filter(|v| rt.is_callable(v))
}

fn required_zlib_callback(rt: &mut Runtime, args: &[Value]) -> Result<Value, RuntimeError> {
    if let Some(callback) = trailing_callback(rt, args) {
        return Ok(callback);
    }

    let received = args.get(2).cloned().unwrap_or(Value::Undefined);
    let received = match received {
        Value::Undefined => "undefined".to_string(),
        Value::Null => "null".to_string(),
        Value::Object(_) => "an instance of Object".to_string(),
        value => format!(
            "type {}",
            rusty_js_runtime::abstract_ops::to_string(&value).as_str()
        ),
    };
    let message =
        format!("The \"callback\" argument must be of type function. Received {received}");
    if let Some(id) = rusty_js_runtime::intrinsics::make_error_instance(rt, "TypeError", &message) {
        rt.object_set(
            id,
            "code".into(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                "ERR_INVALID_ARG_TYPE",
            ))),
        );
        Err(RuntimeError::Thrown(Value::Object(id)))
    } else {
        Err(RuntimeError::TypeError(message))
    }
}

fn callback_roots(callback: &Option<Value>) -> Vec<ObjectRef> {
    match callback {
        Some(Value::Object(o)) => vec![*o],
        _ => Vec::new(),
    }
}

fn deliver_node_callback(
    rt: &mut Runtime,
    callback: &Option<Value>,
    args: Vec<Value>,
) -> Result<(), RuntimeError> {
    if let Some(cb) = callback.clone() {
        crate::host_callback::deliver_user_callback(rt, cb, Value::Undefined, args, None)?;
    }
    Ok(())
}

fn zlib_options_info(rt: &mut Runtime, args: &[Value]) -> bool {
    matches!(
        args.get(1),
        Some(Value::Object(opts)) if matches!(rt.object_get(*opts, "info"), Value::Boolean(true))
    )
}

fn zlib_stream_format_for_method(name: &str) -> &'static str {
    match name {
        "deflate" | "inflate" | "deflateSync" | "inflateSync" => "zlib",
        "deflateRaw" | "inflateRaw" | "deflateRawSync" | "inflateRawSync" => "deflate-raw",
        "gzip" | "gunzip" | "gzipSync" | "gunzipSync" => "gzip",
        "unzip" | "unzipSync" => "auto",
        "zstdCompress" | "zstdDecompress" | "zstdCompressSync" | "zstdDecompressSync" => "zstd",
        "brotliCompress" | "brotliDecompress" | "brotliCompressSync" | "brotliDecompressSync" => {
            "brotli"
        }
        _ => "zlib",
    }
}

fn zlib_class_for(format: &str, decode: bool, brotli: bool) -> &'static str {
    match (format, decode, brotli) {
        ("gzip", false, _) => "Gzip",
        ("gzip", true, _) => "Gunzip",
        ("deflate", false, _) => "Deflate",
        ("deflate", true, _) => "Inflate",
        ("deflate-raw", false, _) => "DeflateRaw",
        ("deflate-raw", true, _) => "InflateRaw",
        ("auto", _, _) => "Unzip",
        ("brotli", false, true) => "BrotliCompress",
        ("brotli", true, true) => "BrotliDecompress",
        ("zstd", false, _) => "ZstdCompress",
        ("zstd", true, _) => "ZstdDecompress",
        _ => "Zlib",
    }
}

fn zlib_link_stream_class(
    rt: &mut Runtime,
    stream: ObjectRef,
    format: &str,
    decode: bool,
    brotli: bool,
) {
    let class = zlib_class_for(format, decode, brotli);
    let z = match rt.global_get("zlib") {
        Value::Object(z) => z,
        _ => return,
    };
    let ctor = match rt.object_get(z, class) {
        Value::Object(c) => c,
        _ => return,
    };
    let class_proto = match rt.object_get(ctor, "prototype") {
        Value::Object(p) => p,
        _ => return,
    };

    if let Value::Object(se) = rt.global_get("stream") {
        if let Value::Object(tctor) = rt.object_get(se, "Transform") {
            if let Value::Object(tproto) = rt.object_get(tctor, "prototype") {
                if !matches!(rt.obj(class_proto).proto, Some(p) if p == tproto) {
                    rt.set_object_prototype_internal(class_proto, Some(tproto));
                }
            }
        }
    }
    rt.set_object_prototype_internal(stream, Some(class_proto));
}

fn zlib_engine_class(name: &str, decode: bool) -> &'static str {
    match (name, decode) {
        ("gzip" | "gzipSync", false) => "Gzip",
        ("gunzip" | "gunzipSync", true) => "Gunzip",
        ("unzip" | "unzipSync", true) => "Unzip",
        ("deflate" | "deflateSync", false) => "Deflate",
        ("inflate" | "inflateSync", true) => "Inflate",
        ("deflateRaw" | "deflateRawSync", false) => "DeflateRaw",
        ("inflateRaw" | "inflateRawSync", true) => "InflateRaw",
        ("brotliCompress" | "brotliCompressSync", false) => "BrotliCompress",
        ("brotliDecompress" | "brotliDecompressSync", true) => "BrotliDecompress",
        ("zstdCompress" | "zstdCompressSync", false) => "ZstdCompress",
        ("zstdDecompress" | "zstdDecompressSync", true) => "ZstdDecompress",
        _ => "Zlib",
    }
}

fn zlib_info_result(
    rt: &mut Runtime,
    host: ObjectRef,
    bytes: &[u8],
    class_name: &str,
    format: &'static str,
    decode: bool,
    brotli: bool,
) -> Value {
    let out = new_object(rt);
    let out_value = Value::Object(out);

    let _out_root = rt.push_temporary_value_roots(std::slice::from_ref(&out_value));
    let buffer = buffer_from_bytes(rt, bytes);
    let _result_roots = rt.push_temporary_value_roots(&[out_value.clone(), buffer.clone()]);
    let engine = make_zlib_stream(rt, format, decode, brotli, None);
    if let Value::Object(ctor) = rt.object_get(host, class_name) {
        if let Value::Object(proto) = rt.object_get(ctor, "prototype") {
            rt.set_object_prototype_internal(engine, Some(proto));
        }
    }
    rt.object_set(out, "buffer".into(), buffer);
    rt.object_set(out, "engine".into(), Value::Object(engine));
    Value::Object(out)
}

fn register_async_encoder(
    rt: &mut Runtime,
    host: ObjectRef,
    name: &'static str,
    op: fn(&[u8]) -> Result<Vec<u8>, String>,
) {
    register_method(rt, host, name, move |rt, args| {
        let callback = Some(required_zlib_callback(rt, args)?);
        let info = zlib_options_info(rt, args);
        if name.starts_with("zstd") {
            validate_zstd_options(rt, args.get(1), false)?;
        }
        if !name.starts_with("brotli") && !name.starts_with("zstd") {
            validate_zlib_window_bits(rt, args.get(1), zlib_stream_format_for_method(name), false)?;
            validate_deflate_options(rt, args.get(1), zlib_stream_format_for_method(name), false)?;
        }
        let input = bytes_from_value(rt, &args.first().cloned().unwrap_or(Value::Undefined))?;
        crate::node_stubs::trace_threadpool_work("zlib");
        let roots = callback_roots(&callback);
        rt.enqueue_host_phase_rooted(
            HostEnqueuePhase::HostCompletionMacrotask,
            "zlib async encode completion",
            roots,
            move |rt| {
                match op(&input) {
                    Ok(bytes) => {
                        if let Err(error) =
                            zlib_output_within_captured_buffer_limit(rt, bytes.len())
                        {
                            let error = match error {
                                RuntimeError::Thrown(value) => value,
                                RuntimeError::RangeError(message) => {
                                    rusty_js_runtime::intrinsics::make_error_instance(
                                        rt,
                                        "RangeError",
                                        &message,
                                    )
                                    .map(Value::Object)
                                    .unwrap_or_else(|| {
                                        Value::String(Rc::new(
                                            rusty_js_runtime::value::JsString::from(message),
                                        ))
                                    })
                                }
                                _ => zstd_buffer_limit_error(rt),
                            };
                            deliver_node_callback(rt, &callback, vec![error])?;
                            return Ok(());
                        }
                        let out = if info {
                            zlib_info_result(
                                rt,
                                host,
                                &bytes,
                                zlib_engine_class(name, false),
                                zlib_stream_format_for_method(name),
                                false,
                                name.starts_with("brotli"),
                            )
                        } else {
                            buffer_from_bytes(rt, &bytes)
                        };
                        deliver_node_callback(rt, &callback, vec![Value::Null, out])?;
                    }
                    Err(err) => {
                        let ev = zlib_error_value(rt, name, err);
                        deliver_node_callback(rt, &callback, vec![ev])?;
                    }
                }
                Ok(())
            },
        );
        Ok(Value::Undefined)
    });
}

fn register_async_decoder(
    rt: &mut Runtime,
    host: ObjectRef,
    name: &'static str,
    op: fn(&[u8]) -> Result<Vec<u8>, String>,
) {
    register_method(rt, host, name, move |rt, args| {
        let callback = Some(required_zlib_callback(rt, args)?);
        let info = zlib_options_info(rt, args);
        if !name.starts_with("brotli") && !name.starts_with("zstd") {
            validate_zlib_window_bits(rt, args.get(1), zlib_stream_format_for_method(name), true)?;
            validate_deflate_options(rt, args.get(1), zlib_stream_format_for_method(name), true)?;
        }
        let input = bytes_from_value(rt, &args.first().cloned().unwrap_or(Value::Undefined))?;
        crate::node_stubs::trace_threadpool_work("zlib");
        let roots = callback_roots(&callback);
        rt.enqueue_host_phase_rooted(
            HostEnqueuePhase::HostCompletionMacrotask,
            "zlib async decode completion",
            roots,
            move |rt| {
                match op(&input) {
                    Ok(bytes) => {
                        let out = if info {
                            zlib_info_result(
                                rt,
                                host,
                                &bytes,
                                zlib_engine_class(name, true),
                                zlib_stream_format_for_method(name),
                                true,
                                name.starts_with("brotli"),
                            )
                        } else {
                            buffer_from_bytes(rt, &bytes)
                        };
                        deliver_node_callback(rt, &callback, vec![Value::Null, out])?;
                    }
                    Err(err) => {
                        let ev = zlib_error_value(rt, name, err);
                        deliver_node_callback(rt, &callback, vec![ev])?;
                    }
                }
                Ok(())
            },
        );
        Ok(Value::Undefined)
    });
}

fn value_to_string_lossy(v: &Value) -> String {
    rusty_js_runtime::abstract_ops::to_string(v)
        .as_str()
        .to_string()
}

fn install_zlib_emitter(rt: &mut Runtime, obj: ObjectRef) {
    let registry = new_object(rt);
    rt.set_engine_sentinel(obj, ZLIB_LISTENERS_SLOT, Value::Object(registry));
    let on_impl = |rt: &mut Runtime, args: &[Value]| -> Result<Value, RuntimeError> {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let event = args.first().map(value_to_string_lossy).unwrap_or_default();
        let listener = args.get(1).cloned().unwrap_or(Value::Undefined);
        if !rt.is_callable(&listener) {
            return Ok(Value::Object(this));
        }

        if event == "data" {
            rt.object_set(this, "__flowing".into(), Value::Boolean(true));
            rt.object_set(this, "readableFlowing".into(), Value::Boolean(true));
        }
        let registry = match rt.object_get(this, ZLIB_LISTENERS_SLOT) {
            Value::Object(id) => id,
            _ => return Ok(Value::Object(this)),
        };
        let arr = match rt.object_get(registry, &event) {
            Value::Object(id) => id,
            _ => {
                let id = rt.alloc_object(RtObject::new_array());
                rt.object_set(id, "length".into(), Value::Number(0.0));
                rt.object_set(registry, event.clone(), Value::Object(id));
                id
            }
        };
        let len = rt.array_length(arr);
        rt.object_set(arr, len.to_string(), listener);
        rt.object_set(arr, "length".into(), Value::Number((len + 1) as f64));
        Ok(Value::Object(this))
    };
    register_method(rt, obj, "on", on_impl);
    register_method(rt, obj, "once", on_impl);
    register_method(rt, obj, "addListener", on_impl);

    register_method(rt, obj, "emit", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Boolean(false)),
        };
        let event = args.first().map(value_to_string_lossy).unwrap_or_default();
        zlib_emit_checked(rt, this, &event, args.iter().skip(1).cloned().collect())?;
        Ok(Value::Boolean(true))
    });
    register_method(rt, obj, "removeListener", |rt, _args| Ok(rt.current_this()));
    register_method(rt, obj, "removeAllListeners", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let registry = match rt.object_get(this, ZLIB_LISTENERS_SLOT) {
            Value::Object(id) => id,
            _ => return Ok(Value::Object(this)),
        };
        if let Some(event) = args.first() {
            let event = value_to_string_lossy(event);
            let empty = rt.alloc_object(RtObject::new_array());
            rt.object_set(empty, "length".into(), Value::Number(0.0));
            rt.object_set(registry, event, Value::Object(empty));
        } else {
            let empty_registry = rt.alloc_object(RtObject::new_ordinary());
            rt.set_engine_sentinel(
                this,
                ZLIB_LISTENERS_SLOT.into(),
                Value::Object(empty_registry),
            );
        }
        Ok(Value::Object(this))
    });
}

fn zlib_emit(rt: &mut Runtime, obj: ObjectRef, event: &str, args: Vec<Value>) {
    if event == "data" {
        if let Some(chunk) = args.first() {
            if let Value::Object(chunks) = rt.object_get(obj, ZLIB_CHUNKS_SLOT) {
                let len = rt.array_length(chunks);
                rt.object_set(chunks, len.to_string(), chunk.clone());
                rt.object_set(chunks, "length".into(), Value::Number((len + 1) as f64));
            }
        }
    } else if event == "end" {
        rt.object_set(obj, ZLIB_ENDED_SLOT.into(), Value::Boolean(true));
    } else if event == "error" {

        remove_brotli_decoder(obj);
        remove_inflate_stream(obj);
        rt.object_set(obj, ZLIB_CLOSED_SLOT.into(), Value::Boolean(true));
        rt.object_set(obj, "_closed".into(), Value::Boolean(true));
    }
    let registry = match rt.object_get(obj, ZLIB_LISTENERS_SLOT) {
        Value::Object(id) => id,
        _ => return,
    };
    let arr = match rt.object_get(registry, event) {
        Value::Object(id) => id,
        _ => return,
    };
    let len = rt.array_length(arr);
    for i in 0..len {
        let cb = rt.object_get(arr, &i.to_string());
        if rt.is_callable(&cb) {
            let _ = rt.call_function(cb, Value::Object(obj), args.clone());
        }
    }
}

fn zlib_emit_checked(
    rt: &mut Runtime,
    obj: ObjectRef,
    event: &str,
    args: Vec<Value>,
) -> Result<(), RuntimeError> {
    if event == "data" {
        if let Some(chunk) = args.first() {
            if let Value::Object(chunks) = rt.object_get(obj, ZLIB_CHUNKS_SLOT) {
                let len = rt.array_length(chunks);
                rt.object_set(chunks, len.to_string(), chunk.clone());
                rt.object_set(chunks, "length".into(), Value::Number((len + 1) as f64));
            }
        }
    } else if event == "end" {
        rt.object_set(obj, ZLIB_ENDED_SLOT.into(), Value::Boolean(true));
    } else if event == "error" {
        remove_brotli_decoder(obj);
        remove_inflate_stream(obj);
        rt.object_set(obj, ZLIB_CLOSED_SLOT.into(), Value::Boolean(true));
        rt.object_set(obj, "_closed".into(), Value::Boolean(true));
    }
    let Value::Object(registry) = rt.object_get(obj, ZLIB_LISTENERS_SLOT) else {
        return Ok(());
    };
    let Value::Object(arr) = rt.object_get(registry, event) else {
        return Ok(());
    };
    for i in 0..rt.array_length(arr) {
        let cb = rt.object_get(arr, &i.to_string());
        if rt.is_callable(&cb) {
            deliver_node_callback(rt, &Some(cb), args.clone())?;
        }
    }
    Ok(())
}

fn zlib_output_chunk(rt: &mut Runtime, stream: ObjectRef, bytes: &[u8]) -> Value {
    match rt.object_get(stream, ZLIB_ENCODING_SLOT) {
        Value::String(encoding) if encoding.as_str() == "utf8" || encoding.as_str() == "utf-8" => {
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                String::from_utf8_lossy(bytes).into_owned(),
            )))
        }
        _ => buffer_from_bytes(rt, bytes),
    }
}

fn zlib_push_output(rt: &mut Runtime, stream: ObjectRef, chunk: Value) -> bool {
    let push = rt.object_get(stream, "push");
    if rt.is_callable(&push) {
        matches!(
            rt.call_function(push, Value::Object(stream), vec![chunk]),
            Ok(Value::Boolean(true))
        )
    } else {
        zlib_emit(rt, stream, "data", vec![chunk]);
        false
    }
}

fn zlib_write_pipes(rt: &mut Runtime, stream: ObjectRef, chunk: &Value) -> bool {
    let Value::Object(pipes) = rt.object_get(stream, ZLIB_PIPES_SLOT) else {
        return false;
    };
    let len = rt.array_length(pipes);
    let mut accepted = false;
    for index in 0..len {
        let dst = rt.object_get(pipes, &index.to_string());
        if let Value::Object(dst) = dst {
            let write = rt.object_get(dst, "write");
            if rt.is_callable(&write) {
                accepted = true;
                if !matches!(
                    rt.call_function(write, Value::Object(dst), vec![chunk.clone()]),
                    Ok(Value::Boolean(true))
                ) {
                    return false;
                }
            }
        }
    }
    accepted
}

fn zlib_finish_pipes(rt: &mut Runtime, stream: ObjectRef) {
    let Value::Object(pipes) = rt.object_get(stream, ZLIB_PIPES_SLOT) else {
        return;
    };
    let len = rt.array_length(pipes);
    for index in 0..len {
        let dst = rt.object_get(pipes, &index.to_string());
        if let Value::Object(dst) = dst {
            let end = rt.object_get(dst, "end");
            if rt.is_callable(&end) {
                let _ = rt.call_function(end, Value::Object(dst), Vec::new());
            }
        }
    }
}

fn pump_generated_brotli_stream(rt: &mut Runtime, stream: ObjectRef) {
    let chunk_size = match rt.object_get(stream, "_chunkSize") {
        Value::Number(n) if n.is_finite() && n > 0.0 => n as usize,
        _ => 16 * 1024,
    };
    loop {
        let step = with_brotli_decoder(stream, |decoder| decoder.next_chunk(chunk_size));
        let Some(step) = step else { return };
        match step {
            Ok(Some(bytes)) => {
                let chunk = zlib_output_chunk(rt, stream, &bytes);
                let accepted = zlib_push_output(rt, stream, chunk.clone());
                if zlib_write_pipes(rt, stream, &chunk) {

                    rt.enqueue_microtask_rooted(
                        "zlib brotli pipe drain",
                        vec![stream],
                        move |rt| {
                            pump_generated_brotli_stream(rt, stream);
                            Ok(())
                        },
                    );
                    return;
                }
                if !accepted {
                    return;
                }
            }
            Ok(None) => {
                zlib_finish_readable(rt, stream);
                zlib_finish_pipes(rt, stream);
                return;
            }
            Err(err) => {
                let ev = zlib_error_value(rt, "stream", err);
                zlib_emit(rt, stream, "error", vec![ev]);
                return;
            }
        }
    }
}

fn zlib_drain_write_callbacks(rt: &mut Runtime, stream: ObjectRef) -> Result<(), RuntimeError> {
    let Value::Object(callbacks) = rt.object_get(stream, ZLIB_WRITE_CALLBACKS_SLOT) else {
        return Ok(());
    };
    let len = rt.array_length(callbacks);
    let pending: Vec<Value> = (0..len)
        .map(|index| rt.object_get(callbacks, &index.to_string()))
        .collect();

    rt.object_set(callbacks, "length".into(), Value::Number(0.0));
    rt.object_set(
        stream,
        ZLIB_WRITE_PENDING_SLOT.into(),
        Value::Boolean(false),
    );
    for callback in pending {
        if rt.is_callable(&callback) {
            deliver_node_callback(rt, &Some(callback), Vec::new())?;
        }
    }
    Ok(())
}

fn zlib_finish_readable(rt: &mut Runtime, stream: ObjectRef) {
    let push = rt.object_get(stream, "push");
    if rt.is_callable(&push) {
        let _ = rt.call_function(push, Value::Object(stream), vec![Value::Null]);
    } else {
        zlib_emit(rt, stream, "end", Vec::new());
        zlib_emit(rt, stream, "close", Vec::new());
    }
    remove_brotli_decoder(stream);
    remove_inflate_stream(stream);
}

fn zlib_adler32(bytes: &[u8]) -> u32 {
    const MOD_ADLER: u32 = 65_521;
    let (mut a, mut b) = (1u32, 0u32);
    for byte in bytes {
        a = (a + u32::from(*byte)) % MOD_ADLER;
        b = (b + a) % MOD_ADLER;
    }
    (b << 16) | a
}

fn zlib_stored_blocks(bytes: &[u8], final_block: bool) -> Vec<u8> {
    const MAX_BLOCK: usize = u16::MAX as usize;
    let mut output = Vec::with_capacity(bytes.len() + 5 * (bytes.len() / MAX_BLOCK + 1));
    if bytes.is_empty() {
        output.extend_from_slice(if final_block {
            &[1, 0, 0, 0xff, 0xff]
        } else {
            &[0, 0, 0, 0xff, 0xff]
        });
        return output;
    }
    for (index, block) in bytes.chunks(MAX_BLOCK).enumerate() {
        let is_final = final_block && index + 1 == bytes.chunks(MAX_BLOCK).len();
        output.push(u8::from(is_final));
        let len = block.len() as u16;
        output.extend_from_slice(&len.to_le_bytes());
        output.extend_from_slice(&(!len).to_le_bytes());
        output.extend_from_slice(block);
    }
    output
}

fn zlib_level_zero_prefix(bytes: &[u8]) -> Vec<u8> {
    let mut output = vec![0x78, 0x01];
    output.extend(zlib_stored_blocks(bytes, false));
    output
}

fn zlib_level_zero_continuation(full_input: &[u8], boundary: usize) -> Vec<u8> {
    let boundary = boundary.min(full_input.len());

    let mut output = if boundary == 0 {
        vec![0x78, 0x01]
    } else {
        Vec::new()
    };
    output.extend(zlib_stored_blocks(&full_input[boundary..], false));
    output.extend_from_slice(&[1, 0, 0, 0xff, 0xff]);
    output.extend_from_slice(&zlib_adler32(full_input).to_be_bytes());
    output
}

fn zlib_framed_encoder_format(rt: &mut Runtime, stream: ObjectRef) -> Option<&'static str> {
    if matches!(
        rt.object_get(stream, ZLIB_DECODE_SLOT),
        Value::Boolean(true)
    ) || matches!(
        rt.object_get(stream, ZLIB_BROTLI_SLOT),
        Value::Boolean(true)
    ) {
        return None;
    }
    let format = match rt.object_get(stream, ZLIB_FORMAT_SLOT) {
        Value::String(value) => match value.as_str() {
            "gzip" => "gzip",
            "zlib" | "deflate" => "zlib",
            "deflate-raw" => "deflate-raw",
            "zstd" => "zstd",
            _ => return None,
        },
        _ => return None,
    };
    if format == "zlib"
        && matches!(rt.object_get(stream, ZLIB_PARAMS_LEVEL_SLOT), Value::Number(n) if n == 0.0)
    {
        return None;
    }
    Some(format)
}

fn zlib_slot_usize(rt: &mut Runtime, stream: ObjectRef, slot: &str) -> usize {
    match rt.object_get(stream, slot) {
        Value::Number(n) if n.is_finite() && n > 0.0 => n as usize,
        _ => 0,
    }
}

fn zlib_push_and_pipe(rt: &mut Runtime, stream: ObjectRef, bytes: &[u8]) {
    let chunk = zlib_output_chunk(rt, stream, bytes);
    zlib_push_output(rt, stream, chunk.clone());
    zlib_write_pipes(rt, stream, &chunk);
}

fn zlib_emit_stream_header(rt: &mut Runtime, stream: ObjectRef) {
    let Some(format) = zlib_framed_encoder_format(rt, stream) else {
        return;
    };
    if zlib_slot_usize(rt, stream, ZLIB_STREAM_HEADER_LEN_SLOT) > 0 {
        return;
    }
    let header: &[u8] = match format {
        "gzip" => &[0x1f, 0x8b, 0x08, 0, 0, 0, 0, 0, 0, 0x03],
        "zlib" => &[0x78, 0x9c],
        _ => return,
    };
    rt.object_set(
        stream,
        ZLIB_STREAM_HEADER_LEN_SLOT.into(),
        Value::Number(header.len() as f64),
    );
    zlib_push_and_pipe(rt, stream, header);
}

fn zlib_stream_sync_flush(rt: &mut Runtime, stream: ObjectRef) -> bool {
    let Some(_) = zlib_framed_encoder_format(rt, stream) else {
        return false;
    };
    let input = match rt.object_get(stream, ZLIB_INPUT_SLOT) {
        Value::Object(id) => bytes_from_value(rt, &Value::Object(id)).unwrap_or_default(),
        _ => Vec::new(),
    };
    let flushed = zlib_slot_usize(rt, stream, ZLIB_STREAM_FLUSHED_SLOT).min(input.len());
    if flushed == input.len() {
        return true;
    }
    if zlib_framed_encoder_format(rt, stream) == Some("zstd") {
        zstd_emit_raw_blocks(rt, stream, &input, input.len());
        return true;
    }
    zlib_emit_stream_header(rt, stream);
    let mut out = zlib_stored_blocks(&input[flushed..], false);
    out.extend(zlib_stored_blocks(&[], false));
    rt.object_set(
        stream,
        ZLIB_STREAM_FLUSHED_SLOT.into(),
        Value::Number(input.len() as f64),
    );
    zlib_push_and_pipe(rt, stream, &out);
    true
}

const ZSTD_STREAM_FRAME_HEADER: [u8; 6] = [0x28, 0xb5, 0x2f, 0xfd, 0x00, 0x38];
const ZSTD_MAX_BLOCK: usize = 128 * 1024;

fn zstd_raw_blocks(data: &[u8], last: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + 3 * (data.len() / ZSTD_MAX_BLOCK + 1));
    let mut pieces: Vec<&[u8]> = data.chunks(ZSTD_MAX_BLOCK).collect();
    if pieces.is_empty() && last {
        pieces.push(&[]);
    }
    let count = pieces.len();
    for (index, piece) in pieces.into_iter().enumerate() {
        let header = ((piece.len() as u32) << 3) | u32::from(last && index + 1 == count);
        out.extend_from_slice(&header.to_le_bytes()[..3]);
        out.extend_from_slice(piece);
    }
    out
}

fn zstd_emit_raw_blocks(rt: &mut Runtime, stream: ObjectRef, input: &[u8], upto: usize) {
    let flushed = zlib_slot_usize(rt, stream, ZLIB_STREAM_FLUSHED_SLOT).min(upto);
    if flushed == upto {
        return;
    }
    let mut out = Vec::new();
    if zlib_slot_usize(rt, stream, ZLIB_STREAM_HEADER_LEN_SLOT) == 0 {
        out.extend_from_slice(&ZSTD_STREAM_FRAME_HEADER);
        rt.object_set(
            stream,
            ZLIB_STREAM_HEADER_LEN_SLOT.into(),
            Value::Number(ZSTD_STREAM_FRAME_HEADER.len() as f64),
        );
    }
    out.extend(zstd_raw_blocks(&input[flushed..upto], false));
    rt.object_set(
        stream,
        ZLIB_STREAM_FLUSHED_SLOT.into(),
        Value::Number(upto as f64),
    );
    zlib_push_and_pipe(rt, stream, &out);
}

fn zlib_frame_finished_encoding(
    rt: &mut Runtime,
    stream: ObjectRef,
    input: &[u8],
    bytes: Vec<u8>,
) -> Vec<u8> {
    let Some(format) = zlib_framed_encoder_format(rt, stream) else {
        return bytes;
    };
    let header_len = zlib_slot_usize(rt, stream, ZLIB_STREAM_HEADER_LEN_SLOT);
    let flushed = zlib_slot_usize(rt, stream, ZLIB_STREAM_FLUSHED_SLOT).min(input.len());
    if format == "zstd" {
        if header_len == 0 {
            return bytes;
        }
        return zstd_raw_blocks(&input[flushed..], true);
    }
    if flushed == 0 {
        return bytes
            .get(header_len..)
            .map(|rest| rest.to_vec())
            .unwrap_or(bytes);
    }
    let mut out = Vec::new();
    if header_len == 0 {
        match format {
            "gzip" => out.extend_from_slice(&[0x1f, 0x8b, 0x08, 0, 0, 0, 0, 0, 0, 0x03]),
            "zlib" => out.extend_from_slice(&[0x78, 0x9c]),
            _ => {}
        }
    }
    match squeeze_deflate(&input[flushed..]) {
        Ok(body) => out.extend(body),
        Err(_) => out.extend(zlib_stored_blocks(&input[flushed..], true)),
    }
    match format {
        "gzip" => {
            out.extend_from_slice(&rusty_compression::crc32(input).to_le_bytes());
            out.extend_from_slice(&(input.len() as u32).to_le_bytes());
        }
        "zlib" => out.extend_from_slice(&zlib_adler32(input).to_be_bytes()),
        _ => {}
    }
    out
}

fn append_stream_input(rt: &mut Runtime, stream: ObjectRef, bytes: &[u8]) -> Result<(), String> {
    let mut input = match rt.object_get(stream, ZLIB_INPUT_SLOT) {
        Value::Object(id) => bytes_from_value(rt, &Value::Object(id)).unwrap_or_default(),
        _ => Vec::new(),
    };
    let next_len = input
        .len()
        .checked_add(bytes.len())
        .ok_or_else(|| "compressed input length overflow".to_string())?;
    check_zlib_stream_input_len(next_len)?;
    input.extend_from_slice(bytes);
    let buf = buffer_from_bytes(rt, &input);
    rt.object_set(stream, ZLIB_INPUT_SLOT.into(), buf);
    if !bytes.is_empty() {
        zlib_emit_stream_header(rt, stream);
        if zlib_framed_encoder_format(rt, stream) == Some("zstd") {
            let flushed = zlib_slot_usize(rt, stream, ZLIB_STREAM_FLUSHED_SLOT);
            let pending = input.len().saturating_sub(flushed);
            if pending >= ZSTD_MAX_BLOCK {
                let upto = flushed + pending / ZSTD_MAX_BLOCK * ZSTD_MAX_BLOCK;
                zstd_emit_raw_blocks(rt, stream, &input, upto);
            }
        }
    }
    Ok(())
}

fn zlib_conclusive_write_error(rt: &mut Runtime, stream: ObjectRef) -> Option<String> {
    if !matches!(
        rt.object_get(stream, ZLIB_DECODE_SLOT),
        Value::Boolean(true)
    ) {
        return None;
    }
    let Value::String(format) = rt.object_get(stream, ZLIB_FORMAT_SLOT) else {
        return None;
    };
    let Value::Object(input) = rt.object_get(stream, ZLIB_INPUT_SLOT) else {
        return None;
    };
    let bytes = bytes_from_value(rt, &Value::Object(input)).ok()?;
    if format.as_str() == "zstd" {
        return zstd_decompress_raw(&bytes).err();
    }
    if format.as_str() == "gzip" {
        return (bytes.len() >= 2 && !bytes.starts_with(&[0x1f, 0x8b]))
            .then_some("incorrect header check".to_string());
    }
    completed_stream_member(rt, stream, &bytes).and_then(|result| result.err())
}

fn finish_stream(rt: &mut Runtime, stream: ObjectRef) {
    if let Value::String(message) = rt.object_get(stream, ZLIB_GZIP_RESET_POISON_SLOT) {
        let message = message.as_str().to_string();
        if let Some(id) = rusty_js_runtime::intrinsics::make_error_instance(rt, "Error", &message) {
            rt.object_set(
                id,
                "code".into(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                    "ERR_ZLIB_INCOMPLETE_FRAME",
                ))),
            );
            rt.object_set(id, "errno".into(), Value::Number(-2.0));
            zlib_emit(rt, stream, "error", vec![Value::Object(id)]);
        }
        return;
    }
    let input = match rt.object_get(stream, ZLIB_INPUT_SLOT) {
        Value::Object(id) => bytes_from_value(rt, &Value::Object(id)).unwrap_or_default(),
        _ => Vec::new(),
    };
    let brotli = matches!(
        rt.object_get(stream, ZLIB_BROTLI_SLOT),
        Value::Boolean(true)
    );
    let decode = matches!(
        rt.object_get(stream, ZLIB_DECODE_SLOT),
        Value::Boolean(true)
    );
    let is_zstd = matches!(
        rt.object_get(stream, ZLIB_FORMAT_SLOT),
        Value::String(ref s) if s.as_str() == "zstd"
    );

    let completed_brotli_member =
        brotli && decode && matches!(completed_stream_member(rt, stream, &input), Some(Ok(_)));
    if brotli && decode && !completed_brotli_member {
        let dictionary = brotli_stream_dictionary(rt, stream);
        match rusty_compression::brotli_owned_generated_stream_decoder(input.clone(), dictionary) {
            Ok(mut decoder) => {
                if decoder.admit_generated_member().is_err() {

                } else {
                    install_brotli_decoder(stream, decoder);
                    let reader = make_callable(rt, "zlib.brotliReadableRead", move |rt, _args| {
                        pump_generated_brotli_stream(rt, stream);
                        Ok(Value::Undefined)
                    });
                    rt.object_set(stream, "_read".into(), Value::Object(reader));
                    zlib_emit(rt, stream, "finish", Vec::new());
                    pump_generated_brotli_stream(rt, stream);
                    return;
                }
            }
            Err(_) => {}
        }
    }
    if is_zstd && !decode {
        if let Value::Number(pledged) = rt.object_get(stream, ZLIB_ZSTD_PLEDGED_SRC_SIZE_SLOT) {
            if pledged >= 0.0 && pledged as usize != input.len() {
                let error = zstd_pledged_src_size_error(rt);
                zlib_emit(rt, stream, "error", vec![error]);
                return;
            }
        }
    }

    let end_requested = matches!(
        rt.object_get(stream, ZLIB_END_REQUESTED_SLOT),
        Value::Boolean(true)
    );
    if end_requested && decode && !brotli && !is_zstd && !input.is_empty() {
        let format = match rt.object_get(stream, ZLIB_FORMAT_SLOT) {
            Value::String(value) => match value.as_str() {
                "gzip" => Some(("gzip", rusty_compression::InflateFormat::Gzip)),
                "zlib" | "deflate" => Some(("deflate", rusty_compression::InflateFormat::Zlib)),
                "deflate-raw" => Some(("deflate-raw", rusty_compression::InflateFormat::Raw)),
                _ => None,
            },
            _ => None,
        };
        if let Some((name, kind)) = format {
            if matches!(rusty_compression::compressed_stream_len(name, &input), Ok(len) if len == input.len())
            {
                if let Ok(chunker) = rusty_compression::InflateChunker::new(kind, input.clone()) {
                    rt.object_set(
                        stream,
                        "bytesWritten".into(),
                        Value::Number(input.len() as f64),
                    );
                    ZLIB_INFLATE_STREAMS.with(|all| all.borrow_mut().insert(stream, chunker));
                    let reader = make_callable(rt, "zlib.inflateReadableRead", move |rt, _args| {
                        pump_inflate_stream(rt, stream);
                        Ok(Value::Undefined)
                    });
                    rt.object_set(stream, "_read".into(), Value::Object(reader));
                    pump_inflate_stream(rt, stream);
                    return;
                }
            }
        }
    }
    let mut consumed_member = None;
    let out = if matches!(
        rt.object_get(stream, ZLIB_PARAMS_LEVEL_SLOT),
        Value::Number(0.0)
    ) {
        let boundary = match rt.object_get(stream, ZLIB_PARAMS_BOUNDARY_SLOT) {
            Value::Number(value) if value.is_finite() && value >= 0.0 => value as usize,
            _ => 0,
        };
        Ok(zlib_level_zero_continuation(&input, boundary))
    } else if is_zstd {

        if decode {
            zstd_decompress_raw(&input)
        } else {
            zstd_compress_res(&input)
        }
    } else if let Some(result) = completed_stream_member(rt, stream, &input) {
        result.map(|(output, consumed)| {
            consumed_member = Some(consumed);
            output
        })
    } else if brotli {

        let dictionary = brotli_stream_dictionary(rt, stream);
        if decode {
            brotli_decode_with_dictionary(&input, &dictionary)
        } else {

            let num = |rt: &mut Runtime, slot: &str, dflt: f64| match rt.object_get(stream, slot) {
                Value::Number(n) => n,
                _ => dflt,
            };
            let params = rusty_compression::BrotliParams {
                quality: num(rt, ZLIB_BR_QUALITY_SLOT, 11.0) as u32,
                lgwin: num(rt, ZLIB_BR_LGWIN_SLOT, 22.0) as u32,
                mode: num(rt, ZLIB_BR_MODE_SLOT, 0.0) as u32,
                size_hint: num(rt, ZLIB_BR_SIZEHINT_SLOT, 0.0) as usize,
                large_window: matches!(
                    rt.object_get(stream, ZLIB_BR_LARGEWIN_SLOT),
                    Value::Boolean(true)
                ),
            };
            brotli_encode_with_dictionary(&input, &dictionary, &params)
        }
    } else {
        let format = rt.object_get(stream, ZLIB_FORMAT_SLOT);
        let is_auto = matches!(&format, Value::String(value) if value.as_str() == "auto");
        let is_gzip = matches!(&format, Value::String(value) if value.as_str() == "gzip");
        if decode && is_auto {
            juice_unzip_auto(&input)
        } else if decode && is_gzip {
            juice_gzip(&input)
        } else {
            let format = stream_compression_format(rt, stream, &input);
            if decode {
                if let Some(result) = completed_stream_member(rt, stream, &input) {
                    result.map(|(output, consumed)| {
                        consumed_member = Some(consumed);
                        output
                    })
                } else {
                    let mut codec = StreamCodec::new(format, decode);
                    codec
                        .push(&input)
                        .map_err(|err| err.to_string())
                        .and_then(|_| finish_zlib_codec_with_policy(codec, input.len(), decode))
                }
            } else {
                let mut codec = StreamCodec::new(format, decode);
                codec
                    .push(&input)
                    .map_err(|err| err.to_string())
                    .and_then(|_| finish_zlib_codec_with_policy(codec, input.len(), decode))
            }
        }
    };
    match out {
        Ok(bytes) => {
            if let Some(consumed) = consumed_member {
                rt.object_set(
                    stream,
                    "bytesWritten".into(),
                    Value::Number(consumed as f64),
                );
            }
            if is_zstd && decode {
                if let Value::Number(window_log_max) =
                    rt.object_get(stream, ZLIB_ZSTD_D_WINDOW_LOG_MAX_SLOT)
                {
                    let max_window = 1usize
                        .checked_shl(window_log_max as u32)
                        .unwrap_or(usize::MAX);
                    if bytes.len() > max_window {
                        let error = zstd_window_too_large_error(rt);
                        zlib_emit(rt, stream, "error", vec![error]);
                        return;
                    }
                }
            }
            let bytes = zlib_frame_finished_encoding(rt, stream, &input, bytes);
            if !bytes.is_empty() {

                let piece = if matches!(rt.object_get(stream, ZLIB_ENCODING_SLOT), Value::String(_))
                {
                    bytes.len()
                } else {
                    match rt.object_get(stream, "_chunkSize") {
                        Value::Number(n) if n.is_finite() && n >= 1.0 => n as usize,
                        _ => 16 * 1024,
                    }
                };
                for part in bytes.chunks(piece.max(1)) {
                    let chunk = zlib_output_chunk(rt, stream, part);
                    zlib_push_output(rt, stream, chunk.clone());
                    let pipes = match rt.object_get(stream, ZLIB_PIPES_SLOT) {
                        Value::Object(id) => id,
                        _ => return,
                    };
                    let len = rt.array_length(pipes);
                    for i in 0..len {
                        let dst = rt.object_get(pipes, &i.to_string());
                        if let Value::Object(dst_id) = dst {
                            let write = rt.object_get(dst_id, "write");
                            if rt.is_callable(&write) {
                                let _ = rt.call_function(
                                    write,
                                    Value::Object(dst_id),
                                    vec![chunk.clone()],
                                );
                            }
                        }
                    }
                }
            }
            zlib_emit(rt, stream, "finish", Vec::new());
            zlib_finish_readable(rt, stream);
            let pipes = match rt.object_get(stream, ZLIB_PIPES_SLOT) {
                Value::Object(id) => id,
                _ => return,
            };
            let len = rt.array_length(pipes);
            for i in 0..len {
                let dst = rt.object_get(pipes, &i.to_string());
                if let Value::Object(dst_id) = dst {
                    let end = rt.object_get(dst_id, "end");
                    if rt.is_callable(&end) {
                        let _ = rt.call_function(end, Value::Object(dst_id), Vec::new());
                    }
                }
            }
        }
        Err(err) => {
            let ev = zlib_error_value(rt, "stream", err);
            zlib_emit(rt, stream, "error", vec![ev])
        }
    }
}

fn stream_compression_format(
    rt: &mut Runtime,
    stream: ObjectRef,
    input: &[u8],
) -> CompressionFormat {
    match rt.object_get(stream, ZLIB_FORMAT_SLOT) {
        Value::String(s) if s.as_str() == "gzip" => CompressionFormat::Gzip,
        Value::String(s) if s.as_str() == "deflate-raw" => CompressionFormat::Raw,
        Value::String(s) if s.as_str() == "auto" && input.starts_with(&[0x1f, 0x8b]) => {
            CompressionFormat::Gzip
        }
        _ => CompressionFormat::Zlib,
    }
}

fn compression_format_from_label(label: &str) -> CompressionFormat {
    match label {
        "gzip" => CompressionFormat::Gzip,
        "deflate-raw" => CompressionFormat::Raw,
        _ => CompressionFormat::Zlib,
    }
}

fn install_zlib_receiver_internals(
    rt: &mut Runtime,
    stream: ObjectRef,
    format: &'static str,
    decode: bool,
    brotli: bool,
    opts: Option<&Value>,
) {
    let chunk_size = zlib_chunk_size(rt, opts);
    install_zlib_emitter(rt, stream);
    let out_buffer = buffer_from_bytes(rt, &vec![0; chunk_size]);
    rt.object_set(
        stream,
        "_chunkSize".into(),
        Value::Number(chunk_size as f64),
    );
    rt.object_set(stream, "_outOffset".into(), Value::Number(0.0));
    rt.object_set(stream, "_offset".into(), Value::Number(0.0));
    rt.object_set(stream, "_outBuffer".into(), out_buffer.clone());
    rt.object_set(stream, "_buffer".into(), out_buffer);
    rt.object_set(stream, "_hadError".into(), Value::Boolean(false));
    rt.object_set(stream, "_finishFlushFlag".into(), Value::Number(4.0));
    let level = numeric_option(rt, opts, "level")
        .filter(|value| !value.is_nan())
        .unwrap_or(-1.0);
    let strategy = numeric_option(rt, opts, "strategy")
        .filter(|value| !value.is_nan())
        .unwrap_or(0.0);
    rt.object_set(stream, "_level".into(), Value::Number(level));
    rt.object_set(stream, "_strategy".into(), Value::Number(strategy));
    if let Some(max_length) = numeric_option(rt, opts, "maxLength") {
        rt.object_set(stream, "_maxLength".into(), Value::Number(max_length));
    }

    let handle = new_object(rt);
    rt.obj_mut(handle)
        .set_own_internal("__zlib_handle__".into(), Value::Boolean(true));
    register_method(rt, handle, "writeSync", move |rt, args| {
        let input = args
            .get(1)
            .map(|value| bytes_from_value(rt, value))
            .transpose()?
            .unwrap_or_default();
        let in_off = match args.get(2) {
            Some(Value::Number(n)) if *n >= 0.0 => *n as usize,
            _ => 0,
        };
        let in_len = match args.get(3) {
            Some(Value::Number(n)) if *n >= 0.0 => *n as usize,
            _ => input.len().saturating_sub(in_off),
        };
        let out = match args.get(4) {
            Some(Value::Object(id)) => Some(*id),
            _ => None,
        };
        let out_off = match args.get(5) {
            Some(Value::Number(n)) if *n >= 0.0 => *n as usize,
            _ => 0,
        };
        let out_len = match args.get(6) {
            Some(Value::Number(n)) if *n >= 0.0 => *n as usize,
            _ => 0,
        };
        let start = in_off.min(input.len());
        let end = start.saturating_add(in_len).min(input.len());
        let input = &input[start..end];
        let decoded = if brotli {
            if decode {
                check_zlib_stream_input_len(input.len()).and_then(|_| {
                    press::juice_bytes_with_limit(
                        input,
                        PressFormat::Brotli,
                        zlib_decode_limit_for_input(input.len()),
                    )
                    .and_then(|out| {
                        check_zlib_decode_ratio(input.len(), out.len())?;
                        Ok(out)
                    })
                })
            } else {
                press::squeeze_bytes(input, PressFormat::Brotli)
            }
        } else {
            (if decode {
                check_zlib_stream_input_len(input.len())
            } else {
                Ok(())
            })
            .and_then(|_| {
                let mut codec = StreamCodec::new(compression_format_from_label(format), decode);
                codec
                    .push(input)
                    .map_err(|err| err.to_string())
                    .and_then(|_| finish_zlib_codec_with_policy(codec, input.len(), decode))
            })
        }
        .map_err(|err| zlib_decode_error(rt, "writeSync", err))?;
        let have = decoded.len().min(out_len);
        if let Some(out) = out {
            write_bytes_into_buffer(rt, out, out_off, &decoded[..have]);
        }
        let res = rt.alloc_object(RtObject::new_array());
        rt.object_set(res, "0".into(), Value::Number(0.0));
        rt.object_set(
            res,
            "1".into(),
            Value::Number(out_len.saturating_sub(have) as f64),
        );
        rt.object_set(res, "length".into(), Value::Number(2.0));
        Ok(Value::Object(res))
    });
    for m in ["write", "close", "init", "params"] {
        register_method(rt, handle, m, |_rt, _args| Ok(Value::Undefined));
    }

    register_method(rt, handle, "reset", move |rt, _args| {
        if matches!(
            rt.object_get(stream, ZLIB_WRITE_PENDING_SLOT),
            Value::Boolean(true)
        ) {
            return Err(RuntimeError::TypeError(
                "Cannot reset zlib stream while a write is in progress".into(),
            ));
        }
        Ok(Value::Undefined)
    });
    rt.object_set(handle, "onerror".into(), Value::Null);
    let zlib_ctor = make_callable(rt, "Zlib", |_rt, _args| Ok(Value::Undefined));
    make_subclassable(rt, zlib_ctor, None);
    rt.object_set(handle, "constructor".into(), Value::Object(zlib_ctor));
    rt.object_set(stream, "_handle".into(), Value::Object(handle));
}

fn make_zlib_stream(
    rt: &mut Runtime,
    format: &'static str,
    decode: bool,
    brotli: bool,
    opts: Option<&Value>,
) -> ObjectRef {
    crate::stream::ensure_installed(rt);
    let stream = new_object(rt);
    rt.host_external_bytes
        .insert(stream, ZLIB_STREAM_EXTERNAL_BYTES);
    rt.obj_mut(stream)
        .set_own_internal("__zlib_stream__".into(), Value::Boolean(true));
    install_zlib_emitter(rt, stream);
    let pipes = rt.alloc_object(RtObject::new_array());
    rt.object_set(pipes, "length".into(), Value::Number(0.0));
    rt.object_set(stream, ZLIB_PIPES_SLOT.into(), Value::Object(pipes));
    let chunks = rt.alloc_object(RtObject::new_array());
    rt.object_set(chunks, "length".into(), Value::Number(0.0));
    rt.object_set(stream, ZLIB_CHUNKS_SLOT.into(), Value::Object(chunks));
    let callbacks = rt.alloc_object(RtObject::new_array());
    rt.object_set(callbacks, "length".into(), Value::Number(0.0));
    rt.object_set(
        stream,
        ZLIB_WRITE_CALLBACKS_SLOT.into(),
        Value::Object(callbacks),
    );
    rt.object_set(stream, ZLIB_ENDED_SLOT.into(), Value::Boolean(false));
    rt.object_set(
        stream,
        ZLIB_WRITE_PENDING_SLOT.into(),
        Value::Boolean(false),
    );
    rt.object_set(stream, ZLIB_CLOSED_SLOT.into(), Value::Boolean(false));
    rt.object_set(stream, "_closed".into(), Value::Boolean(false));
    rt.object_set(
        stream,
        ZLIB_END_REQUESTED_SLOT.into(),
        Value::Boolean(false),
    );
    rt.object_set(
        stream,
        ZLIB_TERMINAL_FINISH_SCHEDULED_SLOT.into(),
        Value::Boolean(false),
    );
    let empty = buffer_from_bytes(rt, &[]);
    rt.object_set(stream, ZLIB_INPUT_SLOT.into(), empty);
    rt.object_set(
        stream,
        ZLIB_FORMAT_SLOT.into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            format.to_string(),
        ))),
    );
    rt.object_set(stream, ZLIB_DECODE_SLOT.into(), Value::Boolean(decode));
    rt.object_set(stream, ZLIB_BROTLI_SLOT.into(), Value::Boolean(brotli));
    rt.object_set(stream, ZLIB_ENCODING_SLOT.into(), Value::Undefined);
    rt.object_set(stream, ZLIB_PARAMS_BOUNDARY_SLOT.into(), Value::Undefined);
    let initial_level = numeric_option(rt, opts, "level")
        .map(Value::Number)
        .unwrap_or(Value::Undefined);
    rt.object_set(stream, ZLIB_PARAMS_LEVEL_SLOT.into(), initial_level);
    rt.object_set(stream, ZLIB_FLUSH_BOUNDARY_SLOT.into(), Value::Number(0.0));
    rt.object_set(
        stream,
        ZLIB_FLUSH_HEADER_EMITTED_SLOT.into(),
        Value::Boolean(false),
    );
    install_zlib_receiver_internals(rt, stream, format, decode, brotli, opts);

    register_method(rt, stream, "write", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Boolean(false)),
        };
        if matches!(rt.object_get(this, ZLIB_CLOSED_SLOT), Value::Boolean(true)) {
            let error = zlib_stream_destroyed_error(rt);
            if let Some(callback) = args
                .iter()
                .rev()
                .find(|value| rt.is_callable(value))
                .cloned()
            {
                deliver_node_callback(rt, &Some(callback), vec![error])?;
            }
            return Ok(Value::Boolean(false));
        }
        if matches!(
            rt.object_get(this, ZLIB_END_REQUESTED_SLOT),
            Value::Boolean(true)
        ) || matches!(rt.object_get(this, ZLIB_ENDED_SLOT), Value::Boolean(true))
        {
            let error = zlib_write_after_end_error(rt);
            zlib_emit(rt, this, "error", vec![error]);
            return Ok(Value::Boolean(false));
        }
        let bytes = match args.first() {
            Some(v) => bytes_from_value(rt, v)?,
            None => Vec::new(),
        };
        let prior = match rt.object_get(this, "bytesWritten") {
            Value::Number(n) => n,
            _ => 0.0,
        };
        rt.object_set(
            this,
            "bytesWritten".into(),
            Value::Number(prior + bytes.len() as f64),
        );
        append_stream_input(rt, this, &bytes).map_err(|err| zlib_decode_error(rt, "write", err))?;
        if let Some(error) = zlib_conclusive_write_error(rt, this) {
            let error = zlib_error_value(rt, "stream", error);
            zlib_emit(rt, this, "error", vec![error]);
            return Ok(Value::Boolean(false));
        }
        schedule_completed_stream_if_ready(rt, this);
        let callback = args
            .iter()
            .rev()
            .find(|value| rt.is_callable(value))
            .cloned();
        rt.object_set(this, ZLIB_WRITE_PENDING_SLOT.into(), Value::Boolean(true));
        let has_write_callback = callback.is_some();
        if let Some(callback) = callback {
            if let Value::Object(callbacks) = rt.object_get(this, ZLIB_WRITE_CALLBACKS_SLOT) {
                let len = rt.array_length(callbacks);
                rt.object_set(callbacks, len.to_string(), callback);
                rt.object_set(callbacks, "length".into(), Value::Number((len + 1) as f64));
            }
        }

        if has_write_callback {
            rt.enqueue_host_phase_rooted(
                HostEnqueuePhase::HostCompletionMacrotask,
                "zlib stream write completion",
                vec![this],
                move |rt| {
                    zlib_drain_write_callbacks(rt, this)?;
                    Ok(())
                },
            );
        }
        Ok(Value::Boolean(true))
    });
    register_method(rt, stream, "_processChunk", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(buffer_from_bytes(rt, &[])),
        };
        let chunk_size = match rt.object_get(this, "_chunkSize") {
            Value::Number(size) => size,
            _ => 0.0,
        };
        let out_offset = match rt.object_get(this, "_outOffset") {
            Value::Number(offset) => offset,
            _ => 0.0,
        };

        if !out_offset.is_finite() || out_offset < 0.0 || out_offset > chunk_size {
            return Err(zlib_buffer_out_of_bounds_error(
                rt,
                "output buffer is out of bounds",
            ));
        }
        let bytes = match args.first() {
            Some(v) => bytes_from_value(rt, v)?,
            None => Vec::new(),
        };
        append_stream_input(rt, this, &bytes)
            .map_err(|err| zlib_decode_error(rt, "_processChunk", err))?;
        let flush_flag = match args.get(1) {
            Some(Value::Number(n)) => *n as i32,
            _ => 0,
        };
        if flush_flag != 4 {
            return Ok(buffer_from_bytes(rt, &[]));
        }
        let input = match rt.object_get(this, ZLIB_INPUT_SLOT) {
            Value::Object(id) => bytes_from_value(rt, &Value::Object(id)).unwrap_or_default(),
            _ => Vec::new(),
        };
        let brotli = matches!(rt.object_get(this, ZLIB_BROTLI_SLOT), Value::Boolean(true));
        let decode = matches!(rt.object_get(this, ZLIB_DECODE_SLOT), Value::Boolean(true));
        let out = if brotli {
            let dictionary = brotli_stream_dictionary(rt, this);
            if decode {
                brotli_decode_with_dictionary(&input, &dictionary)
            } else {
                let num = |rt: &mut Runtime, slot: &str, dflt: f64| match rt.object_get(this, slot)
                {
                    Value::Number(n) => n,
                    _ => dflt,
                };
                let params = rusty_compression::BrotliParams {
                    quality: num(rt, ZLIB_BR_QUALITY_SLOT, 11.0) as u32,
                    lgwin: num(rt, ZLIB_BR_LGWIN_SLOT, 22.0) as u32,
                    mode: num(rt, ZLIB_BR_MODE_SLOT, 0.0) as u32,
                    size_hint: num(rt, ZLIB_BR_SIZEHINT_SLOT, 0.0) as usize,
                    large_window: matches!(
                        rt.object_get(this, ZLIB_BR_LARGEWIN_SLOT),
                        Value::Boolean(true)
                    ),
                };
                brotli_encode_with_dictionary(&input, &dictionary, &params)
            }
        } else {
            let format = rt.object_get(this, ZLIB_FORMAT_SLOT);
            let is_auto = matches!(&format, Value::String(value) if value.as_str() == "auto");
            let is_gzip = matches!(&format, Value::String(value) if value.as_str() == "gzip");
            if decode && is_auto {
                juice_unzip_auto(&input)
            } else if decode && is_gzip {
                juice_gzip(&input)
            } else {
                let format = stream_compression_format(rt, this, &input);
                let mut codec = StreamCodec::new(format, decode);
                codec
                    .push(&input)
                    .map_err(|err| err.to_string())
                    .and_then(|_| finish_zlib_codec_with_policy(codec, input.len(), decode))
            }
        };
        match out {
            Ok(bytes) => {
                let empty = buffer_from_bytes(rt, &[]);
                rt.object_set(this, ZLIB_INPUT_SLOT.into(), empty);
                Ok(buffer_from_bytes(rt, &bytes))
            }
            Err(err) => Err(zlib_decode_error(rt, "_processChunk", err)),
        }
    });
    register_method(rt, stream, "end", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };

        if matches!(rt.object_get(this, ZLIB_CLOSED_SLOT), Value::Boolean(true)) {
            return Ok(Value::Undefined);
        }
        if let Some(v) = args.first() {
            if !rt.is_callable(v) {
                let bytes = bytes_from_value(rt, v)?;
                let prior = match rt.object_get(this, "bytesWritten") {
                    Value::Number(n) => n,
                    _ => 0.0,
                };
                rt.object_set(
                    this,
                    "bytesWritten".into(),
                    Value::Number(prior + bytes.len() as f64),
                );
                append_stream_input(rt, this, &bytes)
                    .map_err(|err| zlib_decode_error(rt, "end", err))?;
            }
        }
        rt.object_set(this, ZLIB_END_REQUESTED_SLOT.into(), Value::Boolean(true));
        if matches!(
            rt.object_get(this, ZLIB_TERMINAL_FINISH_SCHEDULED_SLOT),
            Value::Boolean(true)
        ) {
            return Ok(Value::Undefined);
        }
        let callback = args
            .iter()
            .rev()
            .find(|value| rt.is_callable(value))
            .cloned();
        let mut roots = callback_roots(&callback);
        roots.push(this);
        rt.enqueue_host_phase_rooted(
            HostEnqueuePhase::HostCompletionMacrotask,
            "zlib stream finish",
            roots,
            move |rt| {
                zlib_drain_write_callbacks(rt, this)?;
                finish_stream(rt, this);
                deliver_node_callback(rt, &callback, Vec::new())?;
                Ok(())
            },
        );
        Ok(Value::Undefined)
    });
    register_method(rt, stream, "pipe", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let dst = args.first().cloned().unwrap_or(Value::Undefined);
        if matches!(dst, Value::Object(_)) {
            let pipes = match rt.object_get(this, ZLIB_PIPES_SLOT) {
                Value::Object(id) => id,
                _ => return Ok(dst),
            };
            let len = rt.array_length(pipes);
            rt.object_set(pipes, len.to_string(), dst.clone());
            rt.object_set(pipes, "length".into(), Value::Number((len + 1) as f64));
        }
        Ok(dst)
    });
    register_method(rt, stream, "toArray", |rt, _args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };

        rt.object_set(this, "__flowing".into(), Value::Boolean(true));
        rt.object_set(this, "readableFlowing".into(), Value::Boolean(true));
        let promise = rusty_js_runtime::promise::new_promise(rt);
        let chunks = match rt.object_get(this, ZLIB_CHUNKS_SLOT) {
            Value::Object(id) => id,
            _ => {
                let id = rt.alloc_object(RtObject::new_array());
                rt.object_set(id, "length".into(), Value::Number(0.0));
                id
            }
        };
        if matches!(rt.object_get(this, ZLIB_ENDED_SLOT), Value::Boolean(true)) {
            rusty_js_runtime::promise::resolve_promise(rt, promise, Value::Object(chunks));
            return Ok(Value::Object(promise));
        }
        let resolve_on_end = crate::register::make_callable_rooted(
            rt,
            "zlibToArrayResolve",
            vec![promise, chunks],
            move |rt, _args| {
                rusty_js_runtime::promise::resolve_promise(rt, promise, Value::Object(chunks));
                Ok(Value::Undefined)
            },
        );
        let on = rt.object_get(this, "once");
        if rt.is_callable(&on) {
            let _ = rt.call_function(
                on,
                Value::Object(this),
                vec![
                    Value::String(Rc::new(rusty_js_runtime::value::JsString::from("end"))),
                    Value::Object(resolve_on_end),
                ],
            );
        }
        Ok(Value::Object(promise))
    });
    register_method(rt, stream, "destroy", |rt, _args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        rt.object_set(this, ZLIB_CLOSED_SLOT.into(), Value::Boolean(true));
        rt.object_set(this, "_closed".into(), Value::Boolean(true));
        rt.object_set(this, "_handle".into(), Value::Null);
        rt.enqueue_host_phase_rooted(
            HostEnqueuePhase::HostCompletionMacrotask,
            "zlib stream destroy close",
            vec![this],
            move |rt| {
                zlib_emit(rt, this, "close", Vec::new());
                Ok(())
            },
        );
        Ok(Value::Object(this))
    });
    register_method(rt, stream, "pause", |rt, _args| {
        if let Value::Object(this) = rt.current_this() {
            rt.object_set(this, "__flowing".into(), Value::Boolean(false));
            rt.object_set(this, "readableFlowing".into(), Value::Boolean(false));
        }
        Ok(rt.current_this())
    });
    register_method(rt, stream, "resume", |rt, _args| {
        if let Value::Object(this) = rt.current_this() {
            rt.object_set(this, "__flowing".into(), Value::Boolean(true));
            rt.object_set(this, "readableFlowing".into(), Value::Boolean(true));
        }
        Ok(rt.current_this())
    });
    register_method(rt, stream, "setEncoding", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let encoding = match args.first() {
            Some(Value::String(value)) => Value::String(value.clone()),
            _ => Value::String(Rc::new(rusty_js_runtime::value::JsString::from("utf8"))),
        };
        rt.object_set(this, ZLIB_ENCODING_SLOT.into(), encoding);
        Ok(Value::Undefined)
    });

    rt.object_set(stream, "bytesWritten".into(), Value::Number(0.0));
    register_method(rt, stream, "flush", |rt, args| {
        validate_zlib_flush_kind(rt, args)?;
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let kind = match args.first() {
            Some(Value::Number(value)) => *value as i32,
            _ => 2,
        };
        let decode = matches!(rt.object_get(this, ZLIB_DECODE_SLOT), Value::Boolean(true));
        let brotli = matches!(rt.object_get(this, ZLIB_BROTLI_SLOT), Value::Boolean(true));
        let format = match rt.object_get(this, ZLIB_FORMAT_SLOT) {
            Value::String(value) => value.as_str().to_string(),
            _ => String::new(),
        };
        let input = match rt.object_get(this, ZLIB_INPUT_SLOT) {
            Value::Object(id) => bytes_from_value(rt, &Value::Object(id)).unwrap_or_default(),
            _ => Vec::new(),
        };
        let boundary = match rt.object_get(this, ZLIB_FLUSH_BOUNDARY_SLOT) {
            Value::Number(value) if value >= 0.0 => value as usize,
            _ => 0,
        }
        .min(input.len());
        if !decode
            && !brotli
            && matches!(format.as_str(), "zlib" | "deflate")
            && matches!(
                rt.object_get(this, ZLIB_PARAMS_LEVEL_SLOT),
                Value::Number(0.0)
            )
        {
            let mut out = Vec::new();
            if !matches!(
                rt.object_get(this, ZLIB_FLUSH_HEADER_EMITTED_SLOT),
                Value::Boolean(true)
            ) {
                out.extend_from_slice(&[0x78, 0x01]);
                rt.object_set(
                    this,
                    ZLIB_FLUSH_HEADER_EMITTED_SLOT.into(),
                    Value::Boolean(true),
                );
            }
            if kind != 0 {
                out.extend(zlib_stored_blocks(&input[boundary..], false));
                out.extend(zlib_stored_blocks(&[], false));
                rt.object_set(
                    this,
                    ZLIB_FLUSH_BOUNDARY_SLOT.into(),
                    Value::Number(input.len() as f64),
                );
            }
            if !out.is_empty() {
                let chunk = buffer_from_bytes(rt, &out);
                zlib_push_output(rt, this, chunk.clone());
                zlib_write_pipes(rt, this, &chunk);
            }
        } else if kind != 0 && !decode && !brotli {
            let _ = (boundary, &format);
            zlib_stream_sync_flush(rt, this);
        }
        zlib_drain_write_callbacks(rt, this)?;
        zlib_stream_trailing_cb(rt, args)
    });
    register_method(rt, stream, "params", |rt, args| {
        validate_deflate_params(rt, args)?;
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let level = match args.first() {
            Some(Value::Number(value)) => *value,
            _ => return Ok(Value::Undefined),
        };
        if level == 0.0 {
            let input = match rt.object_get(this, ZLIB_INPUT_SLOT) {
                Value::Object(id) => bytes_from_value(rt, &Value::Object(id)).unwrap_or_default(),
                _ => Vec::new(),
            };

            if !input.is_empty() {
                let prefix = buffer_from_bytes(rt, &zlib_level_zero_prefix(&input));
                zlib_push_output(rt, this, prefix);
            }
            rt.object_set(
                this,
                ZLIB_PARAMS_BOUNDARY_SLOT.into(),
                Value::Number(input.len() as f64),
            );
        }
        rt.object_set(this, ZLIB_PARAMS_LEVEL_SLOT.into(), Value::Number(level));
        zlib_stream_trailing_cb(rt, args)
    });
    register_method(rt, stream, "reset", |rt, _args| {
        let this = rt.current_this();
        let Value::Object(stream) = this else {
            return Ok(this);
        };
        if let Some(format) = zlib_framed_encoder_format(rt, stream) {

            let emitted = zlib_slot_usize(rt, stream, ZLIB_STREAM_HEADER_LEN_SLOT) > 0;
            let message = match format {
                "gzip" => "Cannot reset a gzip stream with an incomplete member; end the stream or start a new gzip compressor",
                "zstd" => "Cannot reset a zstd stream with an incomplete frame; end the frame or discard the output produced so far",
                _ => "",
            };
            if emitted && !message.is_empty() {
                rt.object_set(
                    stream,
                    ZLIB_GZIP_RESET_POISON_SLOT.into(),
                    Value::String(Rc::new(rusty_js_runtime::value::JsString::from(message))),
                );
            } else {
                let empty = buffer_from_bytes(rt, &[]);
                rt.object_set(stream, ZLIB_INPUT_SLOT.into(), empty);
                rt.object_set(stream, ZLIB_STREAM_FLUSHED_SLOT.into(), Value::Number(0.0));
                rt.object_set(
                    stream,
                    ZLIB_STREAM_HEADER_LEN_SLOT.into(),
                    Value::Number(0.0),
                );
            }
        }
        Ok(this)
    });
    register_method(rt, stream, "close", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        if matches!(rt.object_get(this, ZLIB_CLOSED_SLOT), Value::Boolean(true)) {
            zlib_stream_trailing_cb(rt, args)?;
            return Ok(Value::Undefined);
        }
        rt.object_set(this, ZLIB_CLOSED_SLOT.into(), Value::Boolean(true));
        rt.object_set(this, "_closed".into(), Value::Boolean(true));
        rt.object_set(this, "_handle".into(), Value::Null);
        zlib_stream_trailing_cb(rt, args)?;
        rt.enqueue_host_phase_rooted(
            HostEnqueuePhase::HostCompletionMacrotask,
            "zlib stream close",
            vec![this],
            move |rt| {
                zlib_emit(rt, this, "close", Vec::new());
                Ok(())
            },
        );
        Ok(Value::Undefined)
    });

    crate::stream::install_async_iterator(rt, stream);

    zlib_link_stream_class(rt, stream, format, decode, brotli);

    stream
}

fn zlib_stream_trailing_cb(
    rt: &mut Runtime,
    args: &[Value],
) -> Result<Value, rusty_js_runtime::RuntimeError> {
    if let Some(cb) = args.iter().rev().find(|v| rt.is_callable(v)).cloned() {
        let roots: Vec<_> = match &cb {
            Value::Object(id) => vec![*id],
            _ => vec![],
        };
        rt.enqueue_host_phase_rooted(
            HostEnqueuePhase::HostCompletionMacrotask,
            "zlib stream flush cb",
            roots,
            move |rt| {
                crate::host_callback::deliver_user_callback(
                    rt,
                    cb,
                    Value::Undefined,
                    vec![],
                    None,
                )?;
                Ok(())
            },
        );
    }
    Ok(Value::Undefined)
}

fn register_stream_constructor(
    rt: &mut Runtime,
    host: ObjectRef,
    name: &'static str,
    format: &'static str,
    decode: bool,
    brotli: bool,
) {
    register_method(rt, host, name, move |rt, args| {
        validate_deflate_options(rt, args.first(), format, decode)?;
        validate_zlib_window_bits(rt, args.first(), format, decode)?;
        Ok(Value::Object(make_zlib_stream(
            rt,
            format,
            decode,
            brotli,
            args.first(),
        )))
    });
}

pub fn install(rt: &mut Runtime) {
    let trace_enabled = matches!(
        std::env::var("CRUFT_STARTUP_SNAPSHOT_TRACE").as_deref(),
        Ok("1")
    );
    let mut phase_start = Instant::now();
    let mut trace_phase = |phase: &str| {
        if trace_enabled {
            eprintln!(
                "CRUFT_STARTUP_SNAPSHOT_TRACE phase=zlib.install.{phase} elapsed_ns={}",
                phase_start.elapsed().as_nanos()
            );
        }
        phase_start = Instant::now();
    };
    let captured_kmax = match rt.global_get("buffer") {
        Value::Object(id) => match rt.object_get(id, "kMaxLength") {
            Value::Number(n) => n,
            _ => f64::INFINITY,
        },
        _ => f64::INFINITY,
    };
    rt.define_global_property("__cruft_zlib_kmax_length", Value::Number(captured_kmax));
    let z = new_object(rt);
    register_async_encoder(rt, z, "deflate", squeeze_zlib);
    register_async_decoder(rt, z, "inflate", juice_zlib);
    register_async_encoder(rt, z, "gzip", squeeze_gzip);
    register_async_decoder(rt, z, "gunzip", juice_gzip);

    register_method(rt, z, "brotliCompress", move |rt, args| {
        let callback = Some(required_zlib_callback(rt, args)?);
        let info = zlib_options_info(rt, args);
        let input = bytes_from_value(rt, &args.first().cloned().unwrap_or(Value::Undefined))?;

        let opts = args
            .get(1)
            .filter(|v| matches!(v, Value::Object(_)) && !rt.is_callable(v))
            .cloned();
        validate_brotli_params(rt, opts.as_ref())?;
        let params = parse_brotli_params(rt, opts.as_ref());
        let dictionary = brotli_dictionary(rt, opts.as_ref())?;
        let roots = callback_roots(&callback);
        rt.enqueue_host_phase_rooted(
            HostEnqueuePhase::HostCompletionMacrotask,
            "zlib brotli async compress",
            roots,
            move |rt| {
                match brotli_encode_with_dictionary(&input, &dictionary, &params) {
                    Ok(bytes) => {
                        let out = if info {
                            zlib_info_result(rt, z, &bytes, "BrotliCompress", "brotli", false, true)
                        } else {
                            buffer_from_bytes(rt, &bytes)
                        };
                        deliver_node_callback(rt, &callback, vec![Value::Null, out])?;
                    }
                    Err(err) => {
                        let ev = zlib_error_value(rt, "brotliCompress", err);
                        deliver_node_callback(rt, &callback, vec![ev])?;
                    }
                }
                Ok(())
            },
        );
        Ok(Value::Undefined)
    });
    register_method(rt, z, "brotliDecompress", move |rt, args| {
        let callback = Some(required_zlib_callback(rt, args)?);
        let info = zlib_options_info(rt, args);
        let input = bytes_from_value(rt, &args.first().cloned().unwrap_or(Value::Undefined))?;
        let opts = args
            .get(1)
            .filter(|v| matches!(v, Value::Object(_)) && !rt.is_callable(v));
        let dictionary = brotli_dictionary(rt, opts)?;
        let max_output = numeric_option(rt, opts, "maxOutputLength")
            .filter(|value| *value >= 0.0)
            .map(|value| value as usize);
        let roots = callback_roots(&callback);
        rt.enqueue_host_phase_rooted(
            HostEnqueuePhase::HostCompletionMacrotask,
            "zlib brotli async decompress",
            roots,
            move |rt| {
                let decoded = match max_output {
                    Some(limit) => brotli_decode_with_output_limit(&input, &dictionary, limit),
                    None => brotli_decode_with_dictionary(&input, &dictionary),
                };
                match decoded {
                    Ok(bytes) => {
                        if let Err(error) =
                            zlib_output_within_captured_buffer_limit(rt, bytes.len())
                        {
                            let error = match error {
                                RuntimeError::Thrown(value) => value,
                                RuntimeError::RangeError(message) => {
                                    rusty_js_runtime::intrinsics::make_error_instance(
                                        rt,
                                        "RangeError",
                                        &message,
                                    )
                                    .map(Value::Object)
                                    .unwrap_or_else(|| {
                                        Value::String(Rc::new(
                                            rusty_js_runtime::value::JsString::from(message),
                                        ))
                                    })
                                }
                                _ => zstd_buffer_limit_error(rt),
                            };
                            deliver_node_callback(rt, &callback, vec![error])?;
                            return Ok(());
                        }
                        let out = if info {
                            zlib_info_result(
                                rt,
                                z,
                                &bytes,
                                "BrotliDecompress",
                                "brotli",
                                true,
                                true,
                            )
                        } else {
                            buffer_from_bytes(rt, &bytes)
                        };
                        deliver_node_callback(rt, &callback, vec![Value::Null, out])?;
                    }
                    Err(err) => {
                        let error = match max_output {
                            Some(limit) if err.contains("maximum size") => {
                                zlib_max_output_error(rt, limit)
                            }
                            _ => zlib_error_value(rt, "brotliDecompress", err),
                        };
                        deliver_node_callback(rt, &callback, vec![error])?;
                    }
                }
                Ok(())
            },
        );
        Ok(Value::Undefined)
    });
    register_sync_encoder(rt, z, "deflateSync", squeeze_zlib);
    register_sync_encoder(rt, z, "deflateRawSync", squeeze_deflate);
    register_sync_encoder(rt, z, "gzipSync", squeeze_gzip);
    register_sync_method(rt, z, "inflateSync", juice_zlib);
    register_sync_method(rt, z, "inflateRawSync", juice_deflate);
    register_sync_method(rt, z, "gunzipSync", juice_gzip);
    register_method(rt, z, "brotliDecompressSync", move |rt, args| {
        let info = zlib_options_info(rt, args);
        let input = bytes_from_value(rt, &args.first().cloned().unwrap_or(Value::Undefined))?;
        zlib_reject_garbage_after_end(rt, args.get(1), "brotli", &input)?;

        let input = match rusty_compression::compressed_stream_len("brotli", &input) {
            Ok(len) if len > 0 && len < input.len() => input[..len].to_vec(),
            _ => input,
        };
        let dictionary = brotli_dictionary(rt, args.get(1))?;
        let max_output = numeric_option(rt, args.get(1), "maxOutputLength")
            .filter(|value| *value >= 0.0)
            .map(|value| value as usize);
        let out = match max_output {
            Some(limit) => {
                brotli_decode_with_output_limit(&input, &dictionary, limit).map_err(|err| {
                    if err.contains("maximum size") {
                        RuntimeError::Thrown(zlib_max_output_error(rt, limit))
                    } else {
                        zlib_decode_error(rt, "brotliDecompressSync", err)
                    }
                })?
            }
            None => brotli_decode_with_dictionary(&input, &dictionary)
                .map_err(|err| zlib_decode_error(rt, "brotliDecompressSync", err))?,
        };
        zlib_output_within_captured_buffer_limit(rt, out.len())?;
        if info {
            Ok(zlib_info_result(
                rt,
                z,
                &out,
                "BrotliDecompress",
                "brotli",
                true,
                true,
            ))
        } else {
            Ok(buffer_from_bytes(rt, &out))
        }
    });

    register_method(rt, z, "brotliCompressSync", move |rt, args| {
        let info = zlib_options_info(rt, args);
        let input = bytes_from_value(rt, &args.first().cloned().unwrap_or(Value::Undefined))?;
        validate_brotli_params(rt, args.get(1))?;
        let params = parse_brotli_params(rt, args.get(1));
        let dictionary = brotli_dictionary(rt, args.get(1))?;
        let out = brotli_encode_with_dictionary(&input, &dictionary, &params)
            .map_err(|err| zlib_decode_error(rt, "brotliCompressSync", err))?;
        if info {
            Ok(zlib_info_result(
                rt,
                z,
                &out,
                "BrotliCompress",
                "brotli",
                false,
                true,
            ))
        } else {
            Ok(buffer_from_bytes(rt, &out))
        }
    });
    register_async_encoder(rt, z, "deflateRaw", squeeze_deflate);
    register_async_decoder(rt, z, "inflateRaw", juice_deflate);
    register_stream_constructor(rt, z, "createDeflate", "deflate", false, false);
    register_stream_constructor(rt, z, "createInflate", "deflate", true, false);
    register_stream_constructor(rt, z, "createGzip", "gzip", false, false);
    register_stream_constructor(rt, z, "createGunzip", "gzip", true, false);
    register_stream_constructor(rt, z, "createUnzip", "auto", true, false);
    register_stream_constructor(rt, z, "createDeflateRaw", "deflate-raw", false, false);
    register_stream_constructor(rt, z, "createInflateRaw", "deflate-raw", true, false);

    register_method(rt, z, "createBrotliCompress", |rt, args| {
        validate_brotli_params(rt, args.first())?;
        let dictionary = brotli_dictionary(rt, args.first())?;
        let params = parse_brotli_params(rt, args.first());
        let stream = make_zlib_stream(rt, "brotli", false, true, args.first());
        rt.object_set(
            stream,
            ZLIB_BR_QUALITY_SLOT.into(),
            Value::Number(params.quality as f64),
        );
        rt.object_set(
            stream,
            ZLIB_BR_LGWIN_SLOT.into(),
            Value::Number(params.lgwin as f64),
        );
        rt.object_set(
            stream,
            ZLIB_BR_MODE_SLOT.into(),
            Value::Number(params.mode as f64),
        );
        rt.object_set(
            stream,
            ZLIB_BR_SIZEHINT_SLOT.into(),
            Value::Number(params.size_hint as f64),
        );
        rt.object_set(
            stream,
            ZLIB_BR_LARGEWIN_SLOT.into(),
            Value::Boolean(params.large_window),
        );
        let dictionary = buffer_from_bytes(rt, &dictionary);
        rt.object_set(stream, ZLIB_BR_DICTIONARY_SLOT.into(), dictionary);
        Ok(Value::Object(stream))
    });
    register_method(rt, z, "createBrotliDecompress", |rt, args| {
        let dictionary = brotli_dictionary(rt, args.first())?;
        let stream = make_zlib_stream(rt, "brotli", true, true, args.first());
        let dictionary = buffer_from_bytes(rt, &dictionary);
        rt.object_set(stream, ZLIB_BR_DICTIONARY_SLOT.into(), dictionary);
        Ok(Value::Object(stream))
    });

    for (name, format, decode, brotli) in [
        ("Zlib", "zlib", false, false),
        ("Deflate", "zlib", false, false),
        ("Inflate", "zlib", true, false),
        ("DeflateRaw", "deflate-raw", false, false),
        ("InflateRaw", "deflate-raw", true, false),
        ("Gzip", "gzip", false, false),
        ("Gunzip", "gzip", true, false),
        ("Unzip", "auto", true, false),
        ("BrotliCompress", "brotli", false, true),
        ("BrotliDecompress", "brotli", true, true),
        ("ZstdCompress", "zstd", false, false),
        ("ZstdDecompress", "zstd", true, false),
    ] {
        register_method(rt, z, name, move |rt, args| {
            if !brotli && format != "zstd" {
                validate_deflate_options(rt, args.first(), format, decode)?;
                validate_zlib_window_bits(rt, args.first(), format, decode)?;
            }
            if format == "zstd" {
                validate_zstd_options(rt, args.first(), decode)?;
            }
            if brotli {
                validate_brotli_params(rt, args.first())?;
            }
            if name == "Gzip" && rt.current_new_target.is_none() {
                if let Value::Object(process) = rt.global_get("process") {
                    let emit_warning = rt.object_get(process, "emitWarning");
                    if rt.is_callable(&emit_warning) {
                        let options = new_object(rt);
                        rt.object_set(
                            options,
                            "type".into(),
                            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                                "DeprecationWarning",
                            ))),
                        );
                        rt.object_set(
                            options,
                            "code".into(),
                            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                                "DEP0184",
                            ))),
                        );
                        let _ = rt.call_function(
                            emit_warning,
                            Value::Object(process),
                            vec![
                                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                                    "Instantiating Gzip without the 'new' keyword has been deprecated.",
                                ))),
                                Value::Object(options),
                            ],
                        );
                    }
                }
            }
            if let Value::Object(receiver) = rt.current_this() {
                install_zlib_receiver_internals(rt, receiver, format, decode, brotli, args.first());
            }
            let stream = make_zlib_stream(rt, format, decode, brotli, args.first());
            if let Value::Object(ctor) = rt.object_get(z, name) {
                if let Value::Object(proto) = rt.object_get(ctor, "prototype") {
                    rt.set_object_prototype_internal(stream, Some(proto));
                }
            }
            Ok(Value::Object(stream))
        });
        if let Value::Object(ctor) = rt.object_get(z, name) {
            let proto = new_object(rt);
            rt.set_own_frozen_property(ctor, "prototype".into(), Value::Object(proto));
            rt.obj_mut(proto)
                .set_own_internal("constructor".into(), Value::Object(ctor));
        }
    }
    trace_phase("callables_and_stream_classes");

    let constants = new_object(rt);
    let pairs: &[(&str, f64)] = &[

        ("Z_NO_FLUSH", 0.0),
        ("Z_PARTIAL_FLUSH", 1.0),
        ("Z_SYNC_FLUSH", 2.0),
        ("Z_FULL_FLUSH", 3.0),
        ("Z_FINISH", 4.0),
        ("Z_BLOCK", 5.0),
        ("Z_TREES", 6.0),

        ("Z_OK", 0.0),
        ("Z_STREAM_END", 1.0),
        ("Z_NEED_DICT", 2.0),
        ("Z_ERRNO", -1.0),
        ("Z_STREAM_ERROR", -2.0),
        ("Z_DATA_ERROR", -3.0),
        ("Z_MEM_ERROR", -4.0),
        ("Z_BUF_ERROR", -5.0),
        ("Z_VERSION_ERROR", -6.0),

        ("Z_NO_COMPRESSION", 0.0),
        ("Z_BEST_SPEED", 1.0),
        ("Z_BEST_COMPRESSION", 9.0),
        ("Z_DEFAULT_COMPRESSION", -1.0),

        ("Z_FILTERED", 1.0),
        ("Z_HUFFMAN_ONLY", 2.0),
        ("Z_RLE", 3.0),
        ("Z_FIXED", 4.0),
        ("Z_DEFAULT_STRATEGY", 0.0),

        ("Z_BINARY", 0.0),
        ("Z_TEXT", 1.0),
        ("Z_ASCII", 1.0),
        ("Z_UNKNOWN", 2.0),
        ("Z_DEFLATED", 8.0),

        ("DEFLATE", 1.0),
        ("INFLATE", 2.0),
        ("GZIP", 3.0),
        ("GUNZIP", 4.0),
        ("DEFLATERAW", 5.0),
        ("INFLATERAW", 6.0),
        ("UNZIP", 7.0),
        ("BROTLI_DECODE", 8.0),
        ("BROTLI_ENCODE", 9.0),

        ("Z_DEFAULT_WINDOWBITS", 15.0),
        ("Z_MIN_WINDOWBITS", 8.0),
        ("Z_MAX_WINDOWBITS", 15.0),
        ("Z_MIN_CHUNK", 64.0),
        ("Z_MAX_CHUNK", f64::INFINITY),
        ("Z_DEFAULT_CHUNK", 16384.0),
        ("Z_MIN_MEMLEVEL", 1.0),
        ("Z_MAX_MEMLEVEL", 9.0),
        ("Z_DEFAULT_MEMLEVEL", 8.0),
        ("Z_MIN_LEVEL", -1.0),
        ("Z_MAX_LEVEL", 9.0),
        ("Z_DEFAULT_LEVEL", -1.0),

        ("BROTLI_OPERATION_PROCESS", 0.0),
        ("BROTLI_OPERATION_FLUSH", 1.0),
        ("BROTLI_OPERATION_FINISH", 2.0),
        ("BROTLI_OPERATION_EMIT_METADATA", 3.0),

        ("BROTLI_PARAM_MODE", 0.0),
        ("BROTLI_MODE_GENERIC", 0.0),
        ("BROTLI_MODE_TEXT", 1.0),
        ("BROTLI_MODE_FONT", 2.0),
        ("BROTLI_DEFAULT_MODE", 0.0),
        ("BROTLI_PARAM_QUALITY", 1.0),
        ("BROTLI_MIN_QUALITY", 0.0),
        ("BROTLI_MAX_QUALITY", 11.0),
        ("BROTLI_DEFAULT_QUALITY", 11.0),
        ("BROTLI_PARAM_LGWIN", 2.0),
        ("BROTLI_MIN_WINDOW_BITS", 10.0),
        ("BROTLI_MAX_WINDOW_BITS", 24.0),
        ("BROTLI_LARGE_MAX_WINDOW_BITS", 30.0),
        ("BROTLI_DEFAULT_WINDOW", 22.0),
        ("BROTLI_PARAM_LGBLOCK", 3.0),
        ("BROTLI_MIN_INPUT_BLOCK_BITS", 16.0),
        ("BROTLI_MAX_INPUT_BLOCK_BITS", 24.0),
        ("BROTLI_PARAM_DISABLE_LITERAL_CONTEXT_MODELING", 4.0),
        ("BROTLI_PARAM_SIZE_HINT", 5.0),
        ("BROTLI_PARAM_LARGE_WINDOW", 6.0),
        ("BROTLI_PARAM_NPOSTFIX", 7.0),
        ("BROTLI_PARAM_NDIRECT", 8.0),

        ("BROTLI_DECODER_RESULT_ERROR", 0.0),
        ("BROTLI_DECODER_RESULT_SUCCESS", 1.0),
        ("BROTLI_DECODER_RESULT_NEEDS_MORE_INPUT", 2.0),
        ("BROTLI_DECODER_RESULT_NEEDS_MORE_OUTPUT", 3.0),
        ("BROTLI_DECODER_PARAM_DISABLE_RING_BUFFER_REALLOCATION", 0.0),
        ("BROTLI_DECODER_PARAM_LARGE_WINDOW", 1.0),

        ("BROTLI_DECODER_NO_ERROR", 0.0),
        ("BROTLI_DECODER_SUCCESS", 1.0),
        ("BROTLI_DECODER_NEEDS_MORE_INPUT", 2.0),
        ("BROTLI_DECODER_NEEDS_MORE_OUTPUT", 3.0),
        ("BROTLI_DECODER_ERROR_FORMAT_EXUBERANT_NIBBLE", -1.0),
        ("BROTLI_DECODER_ERROR_FORMAT_RESERVED", -2.0),
        ("BROTLI_DECODER_ERROR_FORMAT_EXUBERANT_META_NIBBLE", -3.0),
        ("BROTLI_DECODER_ERROR_FORMAT_SIMPLE_HUFFMAN_ALPHABET", -4.0),
        ("BROTLI_DECODER_ERROR_FORMAT_SIMPLE_HUFFMAN_SAME", -5.0),
        ("BROTLI_DECODER_ERROR_FORMAT_CL_SPACE", -6.0),
        ("BROTLI_DECODER_ERROR_FORMAT_HUFFMAN_SPACE", -7.0),
        ("BROTLI_DECODER_ERROR_FORMAT_CONTEXT_MAP_REPEAT", -8.0),
        ("BROTLI_DECODER_ERROR_FORMAT_BLOCK_LENGTH_1", -9.0),
        ("BROTLI_DECODER_ERROR_FORMAT_BLOCK_LENGTH_2", -10.0),
        ("BROTLI_DECODER_ERROR_FORMAT_TRANSFORM", -11.0),
        ("BROTLI_DECODER_ERROR_FORMAT_DICTIONARY", -12.0),
        ("BROTLI_DECODER_ERROR_FORMAT_WINDOW_BITS", -13.0),
        ("BROTLI_DECODER_ERROR_FORMAT_PADDING_1", -14.0),
        ("BROTLI_DECODER_ERROR_FORMAT_PADDING_2", -15.0),
        ("BROTLI_DECODER_ERROR_FORMAT_DISTANCE", -16.0),
        ("BROTLI_DECODER_ERROR_FORMAT_BLOCK_SWITCH", -17.0),
        ("BROTLI_DECODER_ERROR_DICTIONARY_NOT_SET", -19.0),
        ("BROTLI_DECODER_ERROR_INVALID_ARGUMENTS", -20.0),
        ("BROTLI_DECODER_ERROR_ALLOC_CONTEXT_MODES", -21.0),
        ("BROTLI_DECODER_ERROR_ALLOC_TREE_GROUPS", -22.0),
        ("BROTLI_DECODER_ERROR_ALLOC_CONTEXT_MAP", -25.0),
        ("BROTLI_DECODER_ERROR_ALLOC_RING_BUFFER_1", -26.0),
        ("BROTLI_DECODER_ERROR_ALLOC_RING_BUFFER_2", -27.0),
        ("BROTLI_DECODER_ERROR_ALLOC_BLOCK_TYPE_TREES", -30.0),
        ("BROTLI_DECODER_ERROR_UNREACHABLE", -31.0),

        ("ZLIB_VERNUM", 4880.0),
        ("ZSTD_CLEVEL_DEFAULT", 3.0),
        ("ZSTD_COMPRESS", 10.0),
        ("ZSTD_DECOMPRESS", 11.0),
        ("ZSTD_fast", 1.0),
        ("ZSTD_dfast", 2.0),
        ("ZSTD_greedy", 3.0),
        ("ZSTD_lazy", 4.0),
        ("ZSTD_lazy2", 5.0),
        ("ZSTD_btlazy2", 6.0),
        ("ZSTD_btopt", 7.0),
        ("ZSTD_btultra", 8.0),
        ("ZSTD_btultra2", 9.0),
        ("ZSTD_c_compressionLevel", 100.0),
        ("ZSTD_c_windowLog", 101.0),
        ("ZSTD_c_hashLog", 102.0),
        ("ZSTD_c_chainLog", 103.0),
        ("ZSTD_c_searchLog", 104.0),
        ("ZSTD_c_minMatch", 105.0),
        ("ZSTD_c_targetLength", 106.0),
        ("ZSTD_c_strategy", 107.0),
        ("ZSTD_c_enableLongDistanceMatching", 160.0),
        ("ZSTD_c_ldmHashLog", 161.0),
        ("ZSTD_c_ldmMinMatch", 162.0),
        ("ZSTD_c_ldmBucketSizeLog", 163.0),
        ("ZSTD_c_ldmHashRateLog", 164.0),
        ("ZSTD_c_contentSizeFlag", 200.0),
        ("ZSTD_c_checksumFlag", 201.0),
        ("ZSTD_c_dictIDFlag", 202.0),
        ("ZSTD_c_nbWorkers", 400.0),
        ("ZSTD_c_jobSize", 401.0),
        ("ZSTD_c_overlapLog", 402.0),
        ("ZSTD_d_windowLogMax", 100.0),
        ("ZSTD_e_continue", 0.0),
        ("ZSTD_e_flush", 1.0),
        ("ZSTD_e_end", 2.0),
        ("ZSTD_error_no_error", 0.0),
        ("ZSTD_error_GENERIC", 1.0),
        ("ZSTD_error_prefix_unknown", 10.0),
        ("ZSTD_error_version_unsupported", 12.0),
        ("ZSTD_error_frameParameter_unsupported", 14.0),
        ("ZSTD_error_frameParameter_windowTooLarge", 16.0),
        ("ZSTD_error_corruption_detected", 20.0),
        ("ZSTD_error_checksum_wrong", 22.0),
        ("ZSTD_error_literals_headerWrong", 24.0),
        ("ZSTD_error_dictionary_corrupted", 30.0),
        ("ZSTD_error_dictionary_wrong", 32.0),
        ("ZSTD_error_dictionaryCreation_failed", 34.0),
        ("ZSTD_error_parameter_unsupported", 40.0),
        ("ZSTD_error_parameter_combination_unsupported", 41.0),
        ("ZSTD_error_parameter_outOfBound", 42.0),
        ("ZSTD_error_tableLog_tooLarge", 44.0),
        ("ZSTD_error_maxSymbolValue_tooLarge", 46.0),
        ("ZSTD_error_maxSymbolValue_tooSmall", 48.0),
        ("ZSTD_error_stabilityCondition_notRespected", 50.0),
        ("ZSTD_error_stage_wrong", 60.0),
        ("ZSTD_error_init_missing", 62.0),
        ("ZSTD_error_memory_allocation", 64.0),
        ("ZSTD_error_workSpace_tooSmall", 66.0),
        ("ZSTD_error_dstSize_tooSmall", 70.0),
        ("ZSTD_error_srcSize_wrong", 72.0),
        ("ZSTD_error_dstBuffer_null", 74.0),
        ("ZSTD_error_noForwardProgress_destFull", 80.0),
        ("ZSTD_error_noForwardProgress_inputEmpty", 82.0),
    ];
    let codes = new_object(rt);
    for (name, val) in pairs {
        rt.object_set(constants, name.to_string(), Value::Number(*val));
        if name.starts_with("Z_") {
            rt.object_set(codes, name.to_string(), Value::Number(*val));
            rt.set_own_frozen_property(z, name.to_string(), Value::Number(*val));
        }
    }
    let _ = rt.object_freeze_via(&Value::Object(constants));
    let _ = rt.object_freeze_via(&Value::Object(codes));

    rt.define_data_property_attrs(z, "constants", Value::Object(constants), false, true, false);
    trace_phase("constants_and_codes");
    rt.define_data_property_attrs(z, "codes", Value::Object(codes), false, true, false);

    register_method(rt, z, "crc32", |rt, args| {
        let bytes = bytes_from_value(rt, &args.first().cloned().unwrap_or(Value::Undefined))?;
        let seed = match args.get(1) {
            None | Some(Value::Undefined) => 0,
            Some(Value::Number(n))
                if n.is_finite() && n.fract() == 0.0 && (0.0..=u32::MAX as f64).contains(n) =>
            {
                *n as u32
            }
            Some(value) => return Err(zlib_crc32_seed_error(rt, value)),
        };
        Ok(Value::Number(
            rusty_compression::crc32_with_seed(&bytes, seed) as f64,
        ))
    });
    register_method(rt, z, "createZstdCompress", |rt, args| {
        validate_zstd_options(rt, args.first(), false)?;
        let stream = make_zlib_stream(rt, "zstd", false, false, args.get(1));
        if let Some(Value::Object(opts)) = args.first() {
            if let Value::Number(size) = rt.object_get(*opts, "pledgedSrcSize") {
                rt.object_set(
                    stream,
                    ZLIB_ZSTD_PLEDGED_SRC_SIZE_SLOT.into(),
                    Value::Number(size),
                );
            }
        }
        Ok(Value::Object(stream))
    });
    register_method(rt, z, "createZstdDecompress", |rt, args| {
        validate_zstd_options(rt, args.first(), true)?;
        let stream = make_zlib_stream(rt, "zstd", true, false, args.get(1));
        if let Some(window_log_max) = zstd_decode_window_log_max(rt, args.first()) {
            rt.object_set(
                stream,
                ZLIB_ZSTD_D_WINDOW_LOG_MAX_SLOT.into(),
                Value::Number(window_log_max as f64),
            );
        }
        Ok(Value::Object(stream))
    });
    register_async_decoder(rt, z, "unzip", juice_unzip_auto);
    register_sync_method(rt, z, "unzipSync", juice_unzip_auto);
    register_async_encoder(rt, z, "zstdCompress", zstd_compress_res);
    register_method(rt, z, "zstdCompressSync", move |rt, args| {
        validate_zstd_options(rt, args.get(1), false)?;
        let input = bytes_from_value(rt, &args.first().cloned().unwrap_or(Value::Undefined))?;
        if let Some(Value::Object(opts)) = args.get(1) {
            if zstd_pledged_src_size(rt, *opts)?.is_some_and(|pledged| pledged != input.len()) {
                return Err(RuntimeError::Thrown(zstd_pledged_src_size_error(rt)));
            }
        }
        let compression_level = zstd_compression_level(rt, args.get(1));
        let out = zstd_compress_at_level(&input, compression_level);
        if zlib_options_info(rt, args) {
            Ok(zlib_info_result(
                rt,
                z,
                &out,
                "ZstdCompress",
                "zstd",
                false,
                false,
            ))
        } else {
            Ok(buffer_from_bytes(rt, &out))
        }
    });
    register_method(rt, z, "zstdDecompress", move |rt, args| {
        validate_zstd_options(rt, args.get(1), true)?;
        let callback = Some(required_zlib_callback(rt, args)?);
        let info = zlib_options_info(rt, args);
        let input = bytes_from_value(rt, &args.first().cloned().unwrap_or(Value::Undefined))?;
        if zstd_over_buffer_limit(rt, &input) {
            let error = zstd_buffer_limit_error(rt);
            deliver_node_callback(rt, &callback, vec![error])?;
            return Ok(Value::Undefined);
        }
        let roots = callback_roots(&callback);
        rt.enqueue_host_phase_rooted(
            HostEnqueuePhase::HostCompletionMacrotask,
            "zstd async decode",
            roots,
            move |rt| {
                match zstd_decompress_raw(&input) {
                    Ok(out) => {
                        let result = if info {
                            zlib_info_result(rt, z, &out, "ZstdDecompress", "zstd", true, false)
                        } else {
                            buffer_from_bytes(rt, &out)
                        };
                        deliver_node_callback(rt, &callback, vec![Value::Null, result])?;
                    }
                    Err(msg) => {
                        let error = zlib_error_value(rt, "zstdDecompress", msg);
                        deliver_node_callback(rt, &callback, vec![error])?;
                    }
                }
                Ok(())
            },
        );
        Ok(Value::Undefined)
    });
    register_method(rt, z, "zstdDecompressSync", move |rt, args| {
        validate_zstd_options(rt, args.get(1), true)?;
        let input = bytes_from_value(rt, &args.first().cloned().unwrap_or(Value::Undefined))?;
        if zstd_over_buffer_limit(rt, &input) {
            return Err(RuntimeError::Thrown(zstd_buffer_limit_error(rt)));
        }
        match zstd_decompress_raw(&input) {
            Ok(out) if zlib_options_info(rt, args) => Ok(zlib_info_result(
                rt,
                z,
                &out,
                "ZstdDecompress",
                "zstd",
                true,
                false,
            )),
            Ok(out) => Ok(buffer_from_bytes(rt, &out)),
            Err(msg) => Err(RuntimeError::TypeError(format!(
                "node:zlib.zstdDecompressSync failed: {msg}"
            ))),
        }
    });
    let _ = rt.delete_own_via(
        &Value::Object(z),
        &Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            "Zlib".to_string(),
        ))),
    );
    rt.define_global_property("zlib", Value::Object(z));
    trace_phase("zstd_and_namespace_publication");
    const ZLIB_ITER_JS: &str = r#"
(() => {
  const join = (parts) => {
    let size = 0;
    for (const part of parts) size += part.byteLength;
    const output = new Uint8Array(size);
    let offset = 0;
    for (const part of parts) { output.set(part, offset); offset += part.byteLength; }
    return output;
  };
  const inflateChunker = globalThis.__cruft_zlib_inflate_chunker;
  const chunkedFormat = { gunzipSync: 'gzip', inflateSync: 'zlib', inflateRawSync: 'raw' };
  // Bounded decompression: output is produced one chunkSize piece per batch,
  // so a consumer that stops reading also stops the decoder.
  const canChunk = (method, options) => chunkedFormat[method] !== undefined &&
    !(options && (options.dictionary !== undefined || options.maxOutputLength !== undefined || options.info));
  const callCodec = (method, input, options) => {
    try {
      return globalThis.zlib[method](input, options);
    } catch (error) {
      if (method === 'brotliDecompressSync') error.code = 'ERR__ERROR_FORMAT_PADDING_2';
      if (method === 'zstdDecompressSync') {
        if (error.name !== 'Error') error = new Error(error.message);
        error.code = 'ZSTD_error_prefix_unknown';
      }
      throw error;
    }
  };
  const validateParams = (options) => {
    if (options && options.params !== undefined &&
        (options.params === null || typeof options.params !== 'object')) {
      const error = new TypeError('The "params" option must be an object');
      error.code = 'ERR_INVALID_ARG_TYPE'; throw error;
    }
  };
  const asyncFactory = (method, options) => ({
    async *transform(source, control) {
      validateParams(options);
      if (options && options.chunkSize !== undefined && options.chunkSize < 64) {
        const error = new RangeError('The value of "options.chunkSize" is out of range');
        error.code = 'ERR_OUT_OF_RANGE';
        throw error;
      }
      // The source is read by hand: stopping at the flush signal must not let a
      // failing source cleanup (a throwing return getter or return()) replace
      // the transform's successful completion.
      const parts = [];
      const iterator = source[Symbol.asyncIterator] ? source[Symbol.asyncIterator]() : source[Symbol.iterator]();
      for (;;) {
        const step = await iterator.next();
        if (step.done || step.value === null) {
          if (!step.done) {
            try { const cleanup = iterator.return; if (typeof cleanup === 'function') await cleanup.call(iterator); } catch (_) {}
          }
          break;
        }
        const batch = step.value;
        const chunks = batch instanceof Uint8Array || ArrayBuffer.isView(batch) || batch instanceof ArrayBuffer ? [batch] : batch;
        for (const part of chunks) parts.push(part instanceof Uint8Array ? part : new Uint8Array(part));
      }
      // Transform output is a batch of chunks, as every stream/iter stage yields.
      if (canChunk(method, options)) {
        const size = options && options.chunkSize !== undefined ? options.chunkSize : 16 * 1024;
        const handle = inflateChunker.open(chunkedFormat[method], join(parts));
        parts.length = 0;
        try {
          for (;;) {
            const chunk = inflateChunker.next(handle, size, method);
            if (chunk === null) break;
            yield [chunk];
          }
        } finally {
          inflateChunker.close(handle);
        }
      } else {
        yield [callCodec(method, join(parts), options)];
      }
      if (control && control.signal && control.signal.aborted) {
        const error = new Error('The operation was aborted');
        error.name = 'AbortError';
        throw error;
      }
    },
  });
  const syncFactory = (method, options) => ({
    *transform(source) {
      validateParams(options);
      if (options && options.chunkSize !== undefined && options.chunkSize < 64) {
        const error = new RangeError('The value of "options.chunkSize" is out of range');
        error.code = 'ERR_OUT_OF_RANGE';
        throw error;
      }
      const parts = [];
      const iterator = source[Symbol.iterator]();
      for (;;) {
        const step = iterator.next();
        if (step.done || step.value === null) {
          if (!step.done) {
            try { const cleanup = iterator.return; if (typeof cleanup === 'function') cleanup.call(iterator); } catch (_) {}
          }
          break;
        }
        const batch = step.value;
        const chunks = batch instanceof Uint8Array || ArrayBuffer.isView(batch) || batch instanceof ArrayBuffer ? [batch] : batch;
        for (const part of chunks) parts.push(part instanceof Uint8Array ? part : new Uint8Array(part));
      }
      yield [callCodec(method, join(parts), options)];
    },
  });
  const factoryOptions = (options) => {
    if (options !== undefined && (options === null || typeof options !== 'object')) {
      const error = new TypeError('The "options" argument must be an object');
      error.code = 'ERR_INVALID_ARG_TYPE'; throw error;
    }
    return options;
  };
  const iter = {};
  for (const [name, method] of [
    ['compressGzip', 'gzipSync'], ['compressDeflate', 'deflateSync'],
    ['compressBrotli', 'brotliCompressSync'], ['compressZstd', 'zstdCompressSync'],
    ['decompressGzip', 'gunzipSync'], ['decompressDeflate', 'inflateSync'],
    ['decompressBrotli', 'brotliDecompressSync'], ['decompressZstd', 'zstdDecompressSync'],
  ]) iter[name] = (options) => asyncFactory(method, factoryOptions(options));
  for (const [name, method] of [
    ['compressGzipSync', 'gzipSync'], ['compressDeflateSync', 'deflateSync'],
    ['compressBrotliSync', 'brotliCompressSync'], ['compressZstdSync', 'zstdCompressSync'],
    ['decompressGzipSync', 'gunzipSync'], ['decompressDeflateSync', 'inflateSync'],
    ['decompressBrotliSync', 'brotliDecompressSync'], ['decompressZstdSync', 'zstdDecompressSync'],
  ]) iter[name] = (options) => syncFactory(method, factoryOptions(options));
  Object.defineProperty(globalThis, 'zlib_iter', {
    value: iter,
    writable: true,
    configurable: true,
  });
})();
"#;

    if std::env::var_os("CRUFT_NODE_EXPERIMENTAL_STREAM_ITER").is_some() {

        let inflate = new_object(rt);
        register_method(rt, inflate, "open", |rt, args| {
            let format = match args.first() {
                Some(Value::String(f)) => match f.as_str() {
                    "gzip" => rusty_compression::InflateFormat::Gzip,
                    "zlib" => rusty_compression::InflateFormat::Zlib,
                    _ => rusty_compression::InflateFormat::Raw,
                },
                _ => rusty_compression::InflateFormat::Raw,
            };
            let method = match format {
                rusty_compression::InflateFormat::Gzip => "gunzipSync",
                rusty_compression::InflateFormat::Zlib => "inflateSync",
                rusty_compression::InflateFormat::Raw => "inflateRawSync",
            };
            let input = bytes_from_value(rt, &args.get(1).cloned().unwrap_or(Value::Undefined))?;
            let chunker = rusty_compression::InflateChunker::new(format, input)
                .map_err(|err| zlib_decode_error(rt, method, err.to_string()))?;
            let id = ZLIB_INFLATE_NEXT_ID.with(|next| {
                let id = next.get();
                next.set(id + 1);
                id
            });
            ZLIB_INFLATE_CHUNKERS.with(|all| all.borrow_mut().insert(id, chunker));
            Ok(Value::Number(id as f64))
        });
        register_method(rt, inflate, "next", |rt, args| {
            let id = match args.first() {
                Some(Value::Number(n)) => *n as u64,
                _ => return Ok(Value::Null),
            };
            let max = match args.get(1) {
                Some(Value::Number(n)) if n.is_finite() && *n >= 1.0 => *n as usize,
                _ => 16 * 1024,
            };
            let method = match args.get(2) {
                Some(Value::String(m)) => m.as_str().to_string(),
                _ => "gunzipSync".to_string(),
            };
            let step = ZLIB_INFLATE_CHUNKERS.with(|all| {
                all.borrow_mut()
                    .get_mut(&id)
                    .map(|chunker| chunker.next_chunk(max))
            });
            match step {
                None => Ok(Value::Null),
                Some(Ok(bytes)) if bytes.is_empty() => {
                    ZLIB_INFLATE_CHUNKERS.with(|all| all.borrow_mut().remove(&id));
                    Ok(Value::Null)
                }
                Some(Ok(bytes)) => Ok(buffer_from_bytes(rt, &bytes)),
                Some(Err(err)) => {
                    ZLIB_INFLATE_CHUNKERS.with(|all| all.borrow_mut().remove(&id));
                    let name: &'static str = match method.as_str() {
                        "inflateSync" => "inflateSync",
                        "inflateRawSync" => "inflateRawSync",
                        _ => "gunzipSync",
                    };
                    Err(zlib_decode_error(rt, name, err.to_string()))
                }
            }
        });
        register_method(rt, inflate, "close", |_rt, args| {
            if let Some(Value::Number(n)) = args.first() {
                let id = *n as u64;
                ZLIB_INFLATE_CHUNKERS.with(|all| all.borrow_mut().remove(&id));
            }
            Ok(Value::Undefined)
        });
        rt.define_global_property("__cruft_zlib_inflate_chunker", Value::Object(inflate));
        let _ = rt.run_script(ZLIB_ITER_JS, "cruft:internal/zlib-iter.js");
        rt.define_global_property("__cruft_zlib_inflate_chunker", Value::Undefined);
    }
    trace_phase("iter_helper_install");

    const ZLIB_ZIP_JS: &str = include_str!("zlib_zip.js");
    const ZLIB_ZIP_FACADE_JS: &str = include_str!("zlib_zip_facade.js");
    rt.define_global_property(
        "__cruft_zlib_zip_source",
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            ZLIB_ZIP_JS.to_string(),
        ))),
    );

    let factory = match rt
        .startup_snapshot_take_bootstrap_factory_artifact(STARTUP_SNAPSHOT_ZLIB_ZIP_FACADE_ARTIFACT)
    {
        Some(record) => (|| {
            let module = record.materialize().map_err(|error| {
                RuntimeError::TypeError(format!("invalid startup ZIP facade factory: {error:?}"))
            })?;
            rt.run_compiled_script(&module, "node:internal/zlib-zip-facade")
        })(),
        None => {
            let evaluate = rt.global_get("eval");
            rt.call_function(
                evaluate,
                Value::Undefined,
                vec![Value::String(Rc::new(
                    rusty_js_runtime::value::JsString::from(ZLIB_ZIP_FACADE_JS.to_string()),
                ))],
            )
        }
    };
    if let Err(e) =
        factory.and_then(|factory| rt.call_function(factory, Value::Undefined, Vec::new()))
    {
        eprintln!("[cruft] node:zlib ZIP install failed: {e:?}");
    }
    trace_phase("zip_facade_install");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zlib_stream_input_policy_rejects_over_cap_and_overflow() {
        assert!(check_zlib_stream_input_len(ZLIB_STREAM_MAX_INPUT).is_ok());
        assert!(check_zlib_stream_input_len(ZLIB_STREAM_MAX_INPUT + 1).is_err());
    }

    #[test]
    fn zlib_stream_decode_policy_is_bounded_without_ratio_rejection() {
        assert_eq!(zlib_decode_limit_for_input(1), ZLIB_DEFAULT_MAX_OUTPUT);
        assert!(check_zlib_decode_ratio(56, 30_000).is_ok());
        assert!(check_zlib_decode_ratio(1, ZLIB_DEFAULT_MAX_OUTPUT).is_ok());
        assert!(check_zlib_decode_ratio(1, ZLIB_DEFAULT_MAX_OUTPUT + 1).is_err());
    }

    #[test]
    fn zstd_compressed_block_with_raw_literals_and_no_sequences_decodes() {
        let payload = b"raw compressed-block literals";
        assert!(payload.len() <= 31);
        let mut frame = vec![0x28, 0xb5, 0x2f, 0xfd, 0x20, payload.len() as u8];
        let block_size = 1 + payload.len() + 1;
        let header = ((block_size as u32) << 3) | 0b101;
        frame.extend_from_slice(&header.to_le_bytes()[..3]);
        frame.push((payload.len() as u8) << 3);
        frame.extend_from_slice(payload);
        frame.push(0);

        assert_eq!(zstd_decompress_raw(&frame).unwrap(), payload);
    }

    #[test]
    fn zstd_compressed_block_retains_nonzero_sequence_boundary() {
        let block = [0b0000_1000, b'x', 1];
        assert_eq!(
            zstd_decompress_raw_literal_block(&block).unwrap_err(),
            "zstd: truncated sequence modes"
        );
    }

    #[test]
    fn zstd_rle_sequence_tables_decode_a_bounded_backreference() {

        let block = [1 << 3, b'a', 1, 0b01_01_01_00, 1, 0, 0, 1];
        assert_eq!(zstd_decompress_raw_literal_block(&block).unwrap(), b"aaaa");
    }

    #[test]
    fn zstd_rle_sequence_table_rejects_a_symbol_outside_its_alphabet() {
        let err = match zstd_parse_fse_sequence_input(&[1, 0b01_00_00_00, 36, 1]) {
            Ok(_) => panic!("out-of-alphabet RLE symbol was accepted"),
            Err(err) => err,
        };
        assert_eq!(err, "zstd: RLE sequence symbol exceeds alphabet");
    }

    #[test]
    fn zstd_predefined_fse_tables_decode_the_external_repeat_kat() {
        let frame = [
            0x28, 0xb5, 0x2f, 0xfd, 0x04, 0x48, 0x5d, 0x00, 0x00, 0x20, 0x61, 0x62, 0x63, 0x0a,
            0x01, 0x00, 0xf9, 0xaf, 0x1c, 0x11, 0xc1, 0x7b, 0x2e, 0xfa,
        ];
        assert_eq!(zstd_decompress_raw(&frame).unwrap(), b"abc\n".repeat(256));
    }

    #[test]
    fn zstd_predefined_single_match_frame_matches_the_external_sequence_shape() {
        let input = b"abc\n".repeat(256);
        let frame = zstd_predefined_single_match_frame(&input).unwrap();
        assert_eq!(zstd_decompress_raw(&frame).unwrap(), input);
        assert_eq!(
            &frame[10..],
            &[0x20, b'a', b'b', b'c', b'\n', 1, 0, 0xf9, 0xaf, 0x1c, 0x11]
        );
    }

    #[test]
    fn zstd_predefined_fse_state_chain_reaches_each_next_sequence_state() {
        let symbols = [4, 1, 4];
        let table = zstd_predefined_fse_decode_table(0).unwrap();
        let (states, transitions) = zstd_predefined_fse_state_chain(0, &symbols).unwrap();
        for index in 0..symbols.len() {
            assert_eq!(table[states[index]].symbol, symbols[index]);
            if let Some((bits, width)) = transitions[index] {
                let entry = table[states[index]];
                assert_eq!(width, entry.bits);
                assert_eq!(
                    usize::from(entry.baseline) + bits as usize,
                    states[index + 1]
                );
            }
        }
    }

    #[test]
    fn zstd_predefined_multi_match_frame_decodes_two_sequence_plan() {
        let input = b"abcdabcdXabcdabcd";
        let matches = [
            ZstdLz77Match {
                literal_len: 4,
                offset: 4,
                match_len: 4,
            },
            ZstdLz77Match {
                literal_len: 1,
                offset: 9,
                match_len: 8,
            },
        ];
        let frame = zstd_predefined_multi_match_frame(input, &matches).unwrap();
        assert_eq!(zstd_decompress_raw(&frame).unwrap(), input);
    }

    #[test]
    fn zstd_predefined_multi_match_frame_carries_large_raw_literal_sections() {
        let input = b"0123456789abcdefghijklmnopqrstuvwxyzABCDabcdabcd";
        let matches = [ZstdLz77Match {
            literal_len: 44,
            offset: 4,
            match_len: 4,
        }];
        let frame = zstd_predefined_multi_match_frame(input, &matches).unwrap();
        assert_eq!(zstd_decompress_raw(&frame).unwrap(), input);
    }

    #[test]
    fn zstd_lz77_planner_uses_bounded_backward_matches() {
        assert_eq!(
            zstd_plan_lz77_matches(b"abcabcabc", 128),
            vec![ZstdLz77Match {
                literal_len: 3,
                offset: 3,
                match_len: 6,
            }]
        );
        assert!(zstd_plan_lz77_matches(b"abcabc", 2).is_empty());
    }

    #[test]
    fn zstd_fse_table_spreads_normalized_symbols_and_preserves_state_ranges() {
        let table = zstd_build_fse_decode_table(&[2, 2], 2).unwrap();
        assert_eq!(
            table,
            vec![
                ZstdFseDecodeEntry {
                    symbol: 0,
                    bits: 1,
                    baseline: 0
                },
                ZstdFseDecodeEntry {
                    symbol: 0,
                    bits: 1,
                    baseline: 2
                },
                ZstdFseDecodeEntry {
                    symbol: 1,
                    bits: 1,
                    baseline: 0
                },
                ZstdFseDecodeEntry {
                    symbol: 1,
                    bits: 1,
                    baseline: 2
                },
            ]
        );
    }

    #[test]
    fn zstd_fse_table_places_low_probability_symbols_at_high_states() {
        let table = zstd_build_fse_decode_table(&[3, -1], 2).unwrap();
        assert_eq!(table[3].symbol, 1);
        assert_eq!(table[3].bits, 2);
        assert_eq!(table[3].baseline, 0);
    }

    #[test]
    fn zstd_fse_normalized_counts_read_lsb_first_and_round_to_bytes() {

        let (counts, log, used) = zstd_read_fse_normalized_counts(&[0x10, 0x3f], 1, 9).unwrap();
        assert_eq!(counts, vec![16, 16]);
        assert_eq!(log, 5);
        assert_eq!(used, 2);
    }

    #[test]
    fn zstd_fse_normalized_counts_reject_truncated_headers() {
        assert!(zstd_read_fse_normalized_counts(&[], 35, 9).is_err());
    }

    #[test]
    fn zstd_reverse_bitstream_skips_end_marker_and_preserves_little_endian_value() {
        let mut bits = ZstdReverseBitReader::new(&[0b0001_1011]).unwrap();
        assert_eq!(bits.read(4).unwrap(), 0b1011);
        assert!(bits.is_exhausted());
    }

    #[test]
    fn zstd_reverse_bit_writer_round_trips_in_reverse_field_order() {
        let mut writer = ZstdReverseBitWriter::new();
        writer.write(0b10, 2).unwrap();
        writer.write(0b101, 3).unwrap();
        let bytes = writer.finish().unwrap();
        let mut reader = ZstdReverseBitReader::new(&bytes).unwrap();
        assert_eq!(reader.read(3).unwrap(), 0b101);
        assert_eq!(reader.read(2).unwrap(), 0b10);
        assert!(reader.is_exhausted());
    }

    #[test]
    fn zstd_reverse_bit_writer_matches_the_external_predefined_sequence_kat() {
        let mut writer = ZstdReverseBitWriter::new();

        writer.write(505, 9).unwrap();
        writer.write(3, 2).unwrap();
        writer.write(21, 6).unwrap();
        writer.write(14, 5).unwrap();
        writer.write(4, 6).unwrap();
        assert_eq!(writer.finish().unwrap(), [0xf9, 0xaf, 0x1c, 0x11]);
    }

    #[test]
    fn zstd_fse_step_reads_row_width_and_stays_inside_table() {
        let table = zstd_build_fse_decode_table(&[2, 2], 2).unwrap();
        let mut stream = ZstdReverseBitReader::new(&[0b0000_0011]).unwrap();
        let mut state = 1;
        assert_eq!(zstd_fse_step(&table, &mut state, &mut stream).unwrap(), 0);
        assert_eq!(state, 3);
        assert!(stream.is_exhausted());
    }

    #[test]
    fn zstd_fse_symbol_peeks_without_advancing_state() {
        let table = zstd_build_fse_decode_table(&[2, 2], 2).unwrap();
        assert_eq!(zstd_fse_symbol(&table, 1).unwrap(), 0);
        assert!(zstd_fse_symbol(&table, 4).is_err());
    }

    #[test]
    fn zstd_sequence_decoding_interleaves_fields_then_nonfinal_state_updates() {
        let table = zstd_build_fse_decode_table(&[2, 2], 2).unwrap();
        let input = ZstdFseSequenceInput {
            count: 2,
            tables: [table.clone(), table.clone(), table],
            states: [1, 1, 1],
            bitstream: &[0b0001_1111],
            bitstream_end_bit: 4,
        };
        let mut states = input.states;
        let mut stream = input.reader();

        assert_eq!(
            zstd_decode_fse_sequence(&input, &mut states, &mut stream, 0).unwrap(),
            ZstdSequence {
                literal_len: 0,
                offset_code: 0,
                offset_value: 1,
                match_len: 3
            }
        );
        assert_eq!(states, [3, 3, 3]);
        assert_eq!(
            zstd_decode_fse_sequence(&input, &mut states, &mut stream, 1).unwrap(),
            ZstdSequence {
                literal_len: 1,
                offset_code: 1,
                offset_value: 3,
                match_len: 4
            }
        );
        assert!(stream.is_exhausted());
    }

    #[test]
    fn zstd_sequence_batch_requires_exact_reverse_stream_consumption() {
        let table = zstd_build_fse_decode_table(&[2, 2], 2).unwrap();
        let input = ZstdFseSequenceInput {
            count: 2,
            tables: [table.clone(), table.clone(), table],
            states: [1, 1, 1],
            bitstream: &[0b0001_1111],
            bitstream_end_bit: 4,
        };
        assert_eq!(
            zstd_decode_fse_sequences(&input).unwrap(),
            vec![
                ZstdSequence {
                    literal_len: 0,
                    offset_code: 0,
                    offset_value: 1,
                    match_len: 3
                },
                ZstdSequence {
                    literal_len: 1,
                    offset_code: 1,
                    offset_value: 3,
                    match_len: 4
                },
            ]
        );
    }

    #[test]
    fn zstd_sequence_execution_copies_literals_matches_and_repeat_offsets() {
        let mut out = b"abc".to_vec();
        let mut repeats = [3, 4, 8];
        let sequences = [
            ZstdSequence {
                literal_len: 1,
                offset_code: 0,
                offset_value: 1,
                match_len: 3,
            },
            ZstdSequence {
                literal_len: 0,
                offset_code: 0,
                offset_value: 1,
                match_len: 3,
            },
        ];
        zstd_execute_sequences(b"d", &sequences, &mut out, &mut repeats).unwrap();
        assert_eq!(out, b"abcdbcddbc");
        assert_eq!(repeats, [4, 3, 8]);
    }

    #[test]
    fn zstd_repeat_offsets_follow_zero_literal_shift_rules() {
        let repeats = [5, 9, 13];
        assert_eq!(zstd_resolve_repeat_offset(1, 1, &repeats).unwrap(), 5);
        assert_eq!(zstd_resolve_repeat_offset(2, 1, &repeats).unwrap(), 9);
        assert_eq!(zstd_resolve_repeat_offset(3, 1, &repeats).unwrap(), 13);
        assert_eq!(zstd_resolve_repeat_offset(1, 0, &repeats).unwrap(), 9);
        assert_eq!(zstd_resolve_repeat_offset(2, 0, &repeats).unwrap(), 13);
        assert_eq!(zstd_resolve_repeat_offset(3, 0, &repeats).unwrap(), 4);
        assert!(zstd_resolve_repeat_offset(3, 0, &[1, 4, 8]).is_err());
    }

    #[test]
    fn zstd_sequence_code_expansion_obeys_rfc_boundaries() {
        assert_eq!(zstd_literal_length(15, 0).unwrap(), 15);
        assert_eq!(zstd_literal_length(16, 1).unwrap(), 17);
        assert_eq!(zstd_literal_length(35, 65535).unwrap(), 131071);
        assert_eq!(zstd_match_length(31, 0).unwrap(), 34);
        assert_eq!(zstd_match_length(32, 1).unwrap(), 36);
        assert_eq!(zstd_match_length(52, 65535).unwrap(), 131074);
        assert_eq!(zstd_offset_value(2, 3).unwrap(), 7);
        assert_eq!(zstd_literal_length_bits(16).unwrap(), 1);
        assert_eq!(zstd_match_length_bits(32).unwrap(), 1);
        assert!(zstd_offset_value(29, 0).is_err());
    }

    #[test]
    fn zstd_match_copy_supports_overlap_and_rejects_forward_offsets() {
        let mut out = b"abc".to_vec();
        zstd_copy_match(&mut out, 3, 6).unwrap();
        assert_eq!(&out, b"abcabcabc");
        assert!(zstd_copy_match(&mut out, 0, 1).is_err());
        assert!(zstd_copy_match(&mut out, 10, 1).is_err());
    }
}
