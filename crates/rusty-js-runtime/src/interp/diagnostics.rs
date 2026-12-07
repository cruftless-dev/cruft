use super::bytecode_utils::op_window_trace;
use super::frame::{CallSite, PreparedCallSite, ACTIVE_FRAME_ALIASES};
use super::lejit_entry_deopt::describe_runtime_error_for_entry_deopt;
use super::lejit_osr_invoke_telemetry::trace_nullish_getprop;
use super::runtime_env::{cruft_env_var, runtime_env_truthy};
use super::runtime_profiles::{record_array_length_getprop_profile, ArrayLengthGetPropClass};
use super::{decode_u16, value_kind_name, Frame, Runtime, RuntimeError};
use crate::value::{ObjectRef, Value};
use std::rc::Rc;

const TOP_LEVEL_CALL_SITE_CACHE_CAPACITY: usize = 32;
use rusty_js_bytecode::compiler::LocalDescriptor;

#[derive(Clone, Debug)]
struct SourceMapOrigin {
    source: String,
    source_text: Option<String>,
    line: u32,
    column: u32,
}

fn source_scope_function_name(source: &str, line: u32) -> Option<String> {
    let target = source
        .lines()
        .take(line.saturating_sub(1) as usize)
        .map(|line| line.len() + 1)
        .sum::<usize>();
    let mut cursor = 0usize;
    let bytes = source.as_bytes();
    let mut scopes: Vec<(usize, String)> = Vec::new();
    let mut depth = 0usize;
    while cursor < bytes.len() && cursor <= target {
        if bytes[cursor] == b'{' {
            depth += 1;
            cursor += 1;
        } else if bytes[cursor] == b'}' {
            while scopes
                .last()
                .is_some_and(|(at_depth, _)| *at_depth == depth)
            {
                scopes.pop();
            }
            depth = depth.saturating_sub(1);
            cursor += 1;
        } else if bytes[cursor..].starts_with(b"function ") {
            let start = cursor + "function ".len();
            let mut end = start;
            while bytes
                .get(end)
                .is_some_and(|byte| byte.is_ascii_alphanumeric() || *byte == b'_' || *byte == b'$')
            {
                end += 1;
            }
            let mut body = end;
            while bytes.get(body).is_some_and(|byte| *byte != b'{') {
                body += 1;
            }
            if end > start && body < bytes.len() {
                scopes.push((depth + 1, source[start..end].to_string()));
                cursor = body;
            } else {
                cursor += 1;
            }
        } else {
            cursor += 1;
        }
    }
    scopes.last().map(|(_, name)| name.clone())
}

fn source_url(source: &str) -> Option<&str> {
    source.lines().rev().find_map(|line| {
        let line = line.trim_start();
        line.strip_prefix("//# sourceURL=")
            .or_else(|| line.strip_prefix("//@ sourceURL="))
            .map(str::trim)
            .filter(|url| !url.is_empty())
    })
}

fn source_mapping_url(source: &str) -> Option<&str> {
    source.lines().rev().find_map(|line| {
        let line = line.trim_start();
        line.strip_prefix("//# sourceMappingURL=")
            .or_else(|| line.strip_prefix("//@ sourceMappingURL="))
            .map(str::trim)
            .filter(|url| !url.is_empty())
    })
}

fn source_map_data(generated_path: &std::path::Path, generated: &str) -> Option<String> {
    let map_url = source_mapping_url(generated)?;
    if let Some(data) = map_url.strip_prefix("data:") {
        let (meta, payload) = data.split_once(',')?;
        let bytes = if meta.to_ascii_lowercase().ends_with(";base64") {
            rusty_js_basen::decode_base64(payload).ok()?
        } else {
            payload.as_bytes().to_vec()
        };
        return String::from_utf8(bytes).ok();
    }
    if map_url.contains("://") {
        return None;
    }
    let path = generated_path.parent()?.join(map_url);
    std::fs::read_to_string(path).ok()
}

fn decode_vlq(segment: &str) -> Option<Vec<i64>> {
    fn value(byte: u8) -> Option<i64> {
        match byte {
            b'A'..=b'Z' => Some((byte - b'A') as i64),
            b'a'..=b'z' => Some((byte - b'a' + 26) as i64),
            b'0'..=b'9' => Some((byte - b'0' + 52) as i64),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let mut values = Vec::new();
    let mut acc = 0i64;
    let mut shift = 0;
    for byte in segment.bytes() {
        let digit = value(byte)?;
        acc |= (digit & 31) << shift;
        if digit & 32 == 0 {
            values.push(if acc & 1 == 0 { acc >> 1 } else { -(acc >> 1) });
            acc = 0;
            shift = 0;
        } else {
            shift += 5;
        }
    }
    if shift == 0 {
        Some(values)
    } else {
        None
    }
}

fn source_map_origin_from_generated(
    generated_url: &str,
    generated: &str,
    line: u32,
    column: u32,
    use_source_url: bool,
) -> Option<SourceMapOrigin> {
    let generated_path = std::path::Path::new(
        generated_url
            .strip_prefix("file://")
            .unwrap_or(generated_url),
    );
    let map = source_map_data(generated_path, generated)?;
    let json = serde_json::from_str::<serde_json::Value>(&map).ok()?;
    let sources = json.get("sources")?.as_array()?;
    let mappings = json.get("mappings")?.as_str()?;
    let source_root = json
        .get("sourceRoot")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("");
    let line_index = line.checked_sub(1)? as usize;
    let mut source_index = 0i64;
    let mut source_line = 0i64;
    let mut source_column = 0i64;
    let mut candidate = None;
    for (current_line, encoded_line) in mappings.split(';').take(line_index + 1).enumerate() {
        let mut generated_column = 0i64;
        for segment in encoded_line
            .split(',')
            .filter(|segment| !segment.is_empty())
        {
            let fields = decode_vlq(segment)?;
            generated_column += *fields.first()?;
            if fields.len() >= 4 {
                source_index += fields[1];
                source_line += fields[2];
                source_column += fields[3];
                if current_line == line_index && generated_column <= column as i64 {
                    candidate = Some((source_index, source_line, source_column));
                } else if current_line == line_index && generated_column > column as i64 {
                    break;
                }
            }
        }
    }
    let (source_index, source_line, source_column) = candidate?;
    let source = sources.get(source_index as usize)?.as_str()?;
    let source_text = json
        .get("sourcesContent")
        .and_then(serde_json::Value::as_array)
        .and_then(|contents| contents.get(source_index as usize))
        .and_then(serde_json::Value::as_str)
        .map(str::to_string);
    let source = if use_source_url {
        if let Some(source_url) = source_url(generated) {
            if source_url.contains("://") || std::path::Path::new(source_url).is_absolute() {
                source_url.to_string()
            } else {
                std::env::current_dir()
                    .ok()?
                    .join(source_url.strip_prefix("./").unwrap_or(source_url))
                    .to_string_lossy()
                    .into_owned()
            }
        } else if source.contains("://") || std::path::Path::new(source).is_absolute() {
            source.to_string()
        } else {
            generated_path
                .parent()?
                .join(source_root)
                .join(source)
                .to_string_lossy()
                .into_owned()
        }
    } else if source.contains("://") || std::path::Path::new(source).is_absolute() {
        source.to_string()
    } else {
        generated_path
            .parent()?
            .join(source_root)
            .join(source)
            .to_string_lossy()
            .into_owned()
    };
    Some(SourceMapOrigin {
        source,
        source_text,
        line: source_line.saturating_add(1).max(1) as u32,
        column: source_column.saturating_add(1).max(1) as u32,
    })
}

fn source_map_origin_with_source_url_policy(
    url: &str,
    generated_source: Option<&str>,
    line: u32,
    column: u32,
    use_source_url: bool,
) -> Option<SourceMapOrigin> {
    const CJS_PREFIX: &str = "#cruft-cjs-prefix=";
    let generated_url = url.rsplit_once(CJS_PREFIX).map_or(url, |(base, _)| base);
    let generated_path = std::path::Path::new(
        generated_url
            .strip_prefix("file://")
            .unwrap_or(generated_url),
    );
    let generated = match generated_source {
        Some(source) => source.to_string(),
        None => std::fs::read_to_string(generated_path).ok()?,
    };
    source_map_origin_from_generated(generated_url, &generated, line, column, use_source_url)
}

fn source_map_origin(
    url: &str,
    generated_source: Option<&str>,
    line: u32,
    column: u32,
) -> Option<SourceMapOrigin> {

    let use_source_url = !(url.contains("#cruft-cjs-prefix=") && !url.contains("#indirect-eval"));
    source_map_origin_with_source_url_policy(url, generated_source, line, column, use_source_url)
}

pub(super) fn lejit_entry_deopt_invalid_opcode_trace_line(
    pc: usize,
    op_byte: u8,
    bytecode: &[u8],
    locals: &[Value],
    locals_names: &[LocalDescriptor],
    stack_len: usize,
) -> String {
    let start = pc.saturating_sub(8);
    let end = bytecode.len().min(pc.saturating_add(9));
    let byte_window = bytecode[start..end]
        .iter()
        .enumerate()
        .map(|(idx, byte)| {
            let absolute_pc = start + idx;
            if absolute_pc == pc {
                format!(">{absolute_pc}:0x{byte:02X}")
            } else {
                format!("{absolute_pc}:0x{byte:02X}")
            }
        })
        .collect::<Vec<_>>()
        .join(",");
    let local_tags = locals
        .iter()
        .enumerate()
        .take(8)
        .map(|(slot, value)| {
            let name = locals_names
                .get(slot)
                .map(|desc| desc.name.as_str())
                .unwrap_or("<unnamed>");
            format!("{slot}:{name}:{}", value_kind_name(value))
        })
        .collect::<Vec<_>>()
        .join("|");
    format!(
        "[lejit-entry-deopt-invalid-opcode] pc={pc} op_byte=0x{op_byte:02X} bytecode_len={} locals_len={} stack_len={} local_tags=[{}] byte_window=[{}] next=P-WEBTOOLING-ACORN-MICRO-STABLE-HELPER-DEOPT-RUNFRAME-PC-AND-BYTECODE-ALIGNMENT-2026-09-10",
        bytecode.len(),
        locals.len(),
        stack_len,
        local_tags,
        byte_window
    )
}

pub(super) fn trace_lejit_entry_deopt_invalid_opcode(
    pc: usize,
    op_byte: u8,
    bytecode: &[u8],
    locals: &[Value],
    locals_names: &[LocalDescriptor],
    stack_len: usize,
) {
    eprintln!(
        "{}",
        lejit_entry_deopt_invalid_opcode_trace_line(
            pc,
            op_byte,
            bytecode,
            locals,
            locals_names,
            stack_len,
        )
    );
}

pub(super) fn enrich_with_source_pos(e: RuntimeError, frame: &Frame) -> RuntimeError {
    fn enrich_msg(msg: String, frame: &Frame) -> String {
        if msg.contains(" @") || frame.source_map.is_empty() || frame.line_starts.is_empty() {
            return msg;
        }
        let pc = frame.pc.saturating_sub(1);
        let span = match frame.source_map.iter().rposition(|&(off, _)| off <= pc) {
            Some(idx) => frame.source_map[idx].1,
            None => return msg,
        };
        let (line, col) =
            rusty_js_bytecode::byte_offset_to_line_col(frame.line_starts, span.start() as u32);
        let construct = frame
            .construct_tags
            .iter()
            .rposition(|&(off, _)| off <= pc)
            .map(|i| frame.construct_tags[i].1);
        let pos = if frame.source_url.is_empty() {
            format!("@{}:{}", line, col)
        } else {
            format!("@{}:{}:{}", frame.source_url, line, col)
        };
        match construct {
            Some(c) => format!("{} [in {}] {}", msg, c, pos),
            None => format!("{} {}", msg, pos),
        }
    }
    match e {
        RuntimeError::TypeError(m) => RuntimeError::TypeError(enrich_msg(m, frame)),
        RuntimeError::RangeError(m) => RuntimeError::RangeError(enrich_msg(m, frame)),
        RuntimeError::ReferenceError(m) => RuntimeError::ReferenceError(enrich_msg(m, frame)),
        other => other,
    }
}

pub(super) fn describe_proto_chain_for_key(rt: &Runtime, receiver: &Value, key: &str) -> String {
    let mut links: Vec<String> = Vec::new();
    let start_id = match receiver {
        Value::Object(id) => Some(*id),
        Value::String(_) => rt.string_prototype,
        Value::Number(_) => rt.number_prototype,
        Value::Boolean(_) => rt.boolean_prototype,
        Value::BigInt(_) => rt.bigint_prototype,
        _ => None,
    };
    let receiver_kind = match receiver {
        Value::Object(id) => kind_tag(rt, *id),
        Value::String(_) => "String".into(),
        Value::Number(_) => "Number".into(),
        Value::Boolean(_) => "Boolean".into(),
        Value::BigInt(_) => "BigInt".into(),
        Value::Symbol(_) => "Symbol".into(),
        Value::Undefined => return "undefined".into(),
        Value::Null => return "null".into(),
    };
    links.push(receiver_kind);
    let mut cur = start_id;
    let mut depth = 0;
    let mut found_link: Option<usize> = None;
    while let Some(c) = cur {
        depth += 1;
        if depth > 16 {
            links.push("…(deep)".into());
            break;
        }
        let o = rt.obj(c);
        let kind = kind_tag(rt, c);
        if !links
            .last()
            .map(|s| s.as_str() == kind.as_str())
            .unwrap_or(false)
        {
            links.push(kind);
        }
        if o.has_own_str(key) {
            found_link = Some(links.len() - 1);
            break;
        }
        cur = o.proto;
    }
    match found_link {
        Some(i) => format!(
            "{}: '{}' slot present at link {} but value not callable",
            links.join("→"),
            key,
            i
        ),
        None => format!("{}: no '{}' slot on chain", links.join("→"), key),
    }
}

fn kind_tag(rt: &Runtime, id: rusty_js_gc::ObjectId) -> String {
    let o = rt.obj(id);
    match &o.internal_kind {
        crate::value::InternalKind::Array => "Array".into(),
        crate::value::InternalKind::Function(fi) => {
            if fi.name.is_empty() {
                "Function".into()
            } else {
                format!("Function({})", fi.name)
            }
        }
        crate::value::InternalKind::Closure(_) => "Closure".into(),
        crate::value::InternalKind::BoundFunction(_) => "BoundFunction".into(),
        crate::value::InternalKind::Promise(_) => "Promise".into(),
        crate::value::InternalKind::Error => "Error".into(),
        crate::value::InternalKind::RegExp(_) => "RegExp".into(),
        _ => {
            if rt.object_prototype == Some(id) {
                "Object.prototype".into()
            } else if rt.array_prototype == Some(id) {
                "Array.prototype".into()
            } else if rt.function_prototype == Some(id) {
                "Function.prototype".into()
            } else if rt.promise_prototype == Some(id) {
                "Promise.prototype".into()
            } else if rt.string_prototype == Some(id) {
                "String.prototype".into()
            } else if rt.number_prototype == Some(id) {
                "Number.prototype".into()
            } else if rt.boolean_prototype == Some(id) {
                "Boolean.prototype".into()
            } else if rt.bigint_prototype == Some(id) {
                "BigInt.prototype".into()
            } else if rt.regexp_prototype == Some(id) {
                "RegExp.prototype".into()
            } else {
                "Object".into()
            }
        }
    }
}

pub(super) fn describe_value_for_diag(rt: &Runtime, v: &Value) -> String {
    fn string_data_slot<'a>(
        o: &'a crate::value::Object,
        key: &str,
    ) -> Option<&'a crate::value::JsString> {
        match o.get_own(key).map(|descriptor| &descriptor.value) {
            Some(Value::String(text)) => Some(text),
            _ => None,
        }
    }

    fn compact_diag_text(text: &str, limit: usize) -> String {
        let first_line = text.lines().next().unwrap_or(text);
        if first_line.len() <= limit {
            return format!("{first_line:?}");
        }
        let mut end = limit;
        while end > 0 && !first_line.is_char_boundary(end) {
            end -= 1;
        }
        format!("{:?}...", &first_line[..end])
    }

    match v {
        Value::Undefined => "undefined".into(),
        Value::Null => "null".into(),
        Value::Boolean(b) => format!("Boolean({})", b),
        Value::Number(n) => format!("Number({})", n),
        Value::BigInt(b) => format!("BigInt({})", b.to_decimal()),
        Value::Symbol(s) => format!("Symbol({:?})", s.as_str()),
        Value::String(s) => {
            let t = s.as_str();
            if t.len() <= 24 {
                format!("String({:?})", t)
            } else {
                let mut end = 24;
                while end > 0 && !t.is_char_boundary(end) {
                    end -= 1;
                }
                format!("String({:?}…)", &t[..end])
            }
        }
        Value::Object(id) => {
            let o = rt.obj(*id);
            match &o.internal_kind {
                crate::value::InternalKind::Function(fi) => {
                    if fi.name.is_empty() {
                        "Function".to_string()
                    } else {
                        format!("Function({})", fi.name)
                    }
                }
                crate::value::InternalKind::Array => {
                    let len = match o.get_own("length") {
                        Some(d) => match &d.value {
                            Value::Number(n) => *n as usize,
                            _ => 0,
                        },
                        None => 0,
                    };
                    let mut elems = Vec::new();
                    for i in 0..len.min(2) {
                        match o.get_own(&i.to_string()).map(|d| &d.value) {
                            Some(Value::Number(n)) => elems.push(format!("{}", n)),
                            Some(Value::String(s)) => {
                                let t = s.as_str();
                                if t.len() <= 12 {
                                    elems.push(format!("{:?}", t));
                                } else {
                                    let mut end = 12;
                                    while end > 0 && !t.is_char_boundary(end) {
                                        end -= 1;
                                    }
                                    elems.push(format!("{:?}…", &t[..end]));
                                }
                            }
                            Some(Value::Boolean(b)) => elems.push(format!("{}", b)),
                            Some(Value::Null) => elems.push("null".into()),
                            Some(Value::Undefined) => elems.push("undefined".into()),
                            Some(_) => elems.push("...".into()),
                            None => elems.push("hole".into()),
                        }
                    }
                    let preview = if elems.is_empty() {
                        String::new()
                    } else {
                        format!(" [{}{}]", elems.join(","), if len > 2 { ",…" } else { "" })
                    };
                    format!("Array(len={}){}", len, preview)
                }
                crate::value::InternalKind::Error => {
                    let name = string_data_slot(o, "name")
                        .map(|text| compact_diag_text(text.as_str(), 48))
                        .unwrap_or_else(|| "<absent>".into());
                    let message = string_data_slot(o, "message")
                        .map(|text| compact_diag_text(text.as_str(), 96))
                        .unwrap_or_else(|| "<absent>".into());
                    let stack = string_data_slot(o, "__error_stack__")
                        .map(|text| compact_diag_text(text.as_str(), 120))
                        .unwrap_or_else(|| "<absent>".into());
                    format!("Error(name={name}, message={message}, stack_head={stack})")
                }
                _ => {
                    let kind = match &o.internal_kind {
                        crate::value::InternalKind::Ordinary => "Object",
                        _ => "Object",
                    };
                    let keys: Vec<String> = o
                        .properties
                        .keys()
                        .take(3)
                        .map(|k| k.as_str().to_string())
                        .collect();
                    let preview = if keys.is_empty() {
                        String::new()
                    } else {
                        format!(
                            " keys=[{}{}]",
                            keys.join(","),
                            if o.properties.len() > 3 { ",…" } else { "" }
                        )
                    };
                    format!("{}{}", kind, preview)
                }
            }
        }
    }
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub enum BpMode {
    #[default]
    Off,
    Report,
    Halt,
}

#[derive(Default, Clone, Copy)]
pub struct SemBp {

    pub coerce: BpMode,

    pub arity: BpMode,

    pub proto_miss: BpMode,
}

impl SemBp {

    pub fn from_env() -> Self {
        let mut bp = SemBp::default();
        if let Ok(s) = cruft_env_var("CRUFT_SEMBP") {
            for raw in s.split(',') {
                let e = raw.trim();
                let (name, mode) = match e.strip_suffix('!') {
                    Some(n) => (n.trim(), BpMode::Halt),
                    None => (e, BpMode::Report),
                };
                match name {
                    "coerce" => bp.coerce = mode,
                    "arity" => bp.arity = mode,
                    "proto-miss" => bp.proto_miss = mode,
                    _ => {}
                }
            }
        }
        bp
    }

    #[inline]
    pub fn any(&self) -> bool {
        self.coerce != BpMode::Off || self.arity != BpMode::Off || self.proto_miss != BpMode::Off
    }
}

#[derive(Default, Clone)]
pub struct ExecDb {
    pub on: bool,
    pub terms: Vec<String>,
}

impl ExecDb {
    pub fn from_env() -> Self {
        match cruft_env_var("CRUFT_EXECDB") {
            Ok(s) if !s.trim().is_empty() => {
                let s = s.trim();
                if s == "all" || s == "1" {
                    ExecDb {
                        on: true,
                        terms: vec![],
                    }
                } else {
                    ExecDb {
                        on: true,
                        terms: s
                            .split(',')
                            .map(|t| t.trim().to_lowercase())
                            .filter(|t| !t.is_empty())
                            .collect(),
                    }
                }
            }
            _ => ExecDb::default(),
        }
    }

    #[inline]
    pub fn matches(&self, op_name_lc: &str) -> bool {
        self.terms.is_empty() || self.terms.iter().any(|t| op_name_lc.contains(t.as_str()))
    }
}

pub enum SemEvent {
    Coerce {
        value: String,
        ty: &'static str,
        op: String,
        at: Option<(u32, u32)>,
    },
    ProtoMiss {
        property: String,
        receiver: Option<String>,
        at: Option<(u32, u32)>,
    },
    Arity {
        function: String,
        got: usize,
        expected: u16,
    },
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub enum SemBpFormat {
    #[default]
    Text,
    Json,
}

impl SemBpFormat {
    pub fn from_env() -> Self {
        match cruft_env_var("CRUFT_SEMBP_FORMAT").as_deref() {
            Ok("json") => SemBpFormat::Json,
            _ => SemBpFormat::Text,
        }
    }
}

pub(super) fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

pub struct SpecDivergence<'a> {
    pub deviation: &'a str,
    pub spec_outcome: &'a str,
    pub node_outcome: &'a str,
}

impl SpecDivergence<'_> {

    pub fn project_text(&self) -> String {
        format!(
            "depends on node-ism '{}' — spec: {}; node: {}",
            self.deviation, self.spec_outcome, self.node_outcome
        )
    }

    pub fn project_json(&self, trace: &str) -> String {
        format!(
            "{{\"diffspec\":\"{}\",\"spec\":\"{}\",\"node\":\"{}\",\"trace\":\"{}\"}}",
            json_escape(self.deviation),
            json_escape(self.spec_outcome),
            json_escape(self.node_outcome),
            json_escape(trace.trim_start())
        )
    }
}

impl SemEvent {

    pub fn name(&self) -> &'static str {
        match self {
            SemEvent::Coerce { .. } => "coerce",
            SemEvent::ProtoMiss { .. } => "proto-miss",
            SemEvent::Arity { .. } => "arity",
        }
    }

    fn pos(at: &Option<(u32, u32)>) -> String {
        at.map(|(l, c)| format!(" @{}:{}", l, c))
            .unwrap_or_default()
    }

    pub fn project_text(&self) -> String {
        match self {
            SemEvent::Coerce { value, ty, op, at } => {
                format!("{} ({}) → number in `{}`{}", value, ty, op, Self::pos(at))
            }
            SemEvent::ProtoMiss {
                property,
                receiver,
                at,
            } => {
                let recv = receiver
                    .as_ref()
                    .map(|r| format!(" on `{}`", r))
                    .unwrap_or_default();
                format!(
                    "property '{}'{} not found on the prototype chain{}",
                    property,
                    recv,
                    Self::pos(at)
                )
            }
            SemEvent::Arity {
                function,
                got,
                expected,
            } => {
                let name = if function.is_empty() {
                    "an anonymous function"
                } else {
                    function.as_str()
                };
                format!(
                    "{} called with {} arg(s), expects {} param(s)",
                    name, got, expected
                )
            }
        }
    }

    pub fn project_json(&self, trace: &str) -> String {
        let line_col = |at: &Option<(u32, u32)>| {
            at.map(|(l, c)| format!(",\"line\":{},\"col\":{}", l, c))
                .unwrap_or_default()
        };
        let body = match self {
            SemEvent::Coerce { value, ty, op, at } => format!(
                "\"value\":\"{}\",\"from\":\"{}\",\"op\":\"{}\"{}",
                json_escape(value),
                ty,
                json_escape(op),
                line_col(at)
            ),
            SemEvent::ProtoMiss {
                property,
                receiver,
                at,
            } => format!(
                "\"property\":\"{}\",\"receiver\":{}{}",
                json_escape(property),
                receiver
                    .as_ref()
                    .map(|r| format!("\"{}\"", json_escape(r)))
                    .unwrap_or_else(|| "null".to_string()),
                line_col(at)
            ),
            SemEvent::Arity {
                function,
                got,
                expected,
            } => format!(
                "\"function\":\"{}\",\"got\":{},\"expected\":{}",
                json_escape(function),
                got,
                expected
            ),
        };
        format!(
            "{{\"sembp\":\"{}\",{},\"trace\":\"{}\"}}",
            self.name(),
            body,
            json_escape(trace.trim_start())
        )
    }
}

#[derive(Clone, Debug)]
pub enum UndefinedOrigin {
    NoReturn {
        function: Option<std::rc::Rc<str>>,
        at: Option<(u32, u32)>,
    },
    ReturnOf {
        function: Option<std::rc::Rc<str>>,
        at: Option<(u32, u32)>,
    },
    MissingProperty {
        property: std::rc::Rc<str>,
        receiver: Option<std::rc::Rc<str>>,
        receiver_origin: Option<Box<UndefinedOrigin>>,
        at: Option<(u32, u32)>,
    },
    PropertyOf {
        property: std::rc::Rc<str>,
        receiver: Option<std::rc::Rc<str>>,
        receiver_origin: Option<Box<UndefinedOrigin>>,
        at: Option<(u32, u32)>,
    },
    NaNFrom {
        op: &'static str,
        operand_origin: Option<Box<UndefinedOrigin>>,
        at: Option<(u32, u32)>,
    },
    MissingParameter {
        parameter: std::rc::Rc<str>,
        at: Option<(u32, u32)>,
    },
    MissingIndex {
        key: std::rc::Rc<str>,
        receiver: Option<std::rc::Rc<str>>,
        receiver_origin: Option<Box<UndefinedOrigin>>,
        at: Option<(u32, u32)>,
    },
    Truncated,
}

pub(super) const MAX_LINEAGE_DEPTH: usize = 8;

impl UndefinedOrigin {

    pub(super) fn truncated(&self, budget: usize) -> UndefinedOrigin {
        if budget == 0 {
            return UndefinedOrigin::Truncated;
        }
        match self {
            UndefinedOrigin::MissingProperty {
                property,
                receiver,
                receiver_origin,
                at,
            } => UndefinedOrigin::MissingProperty {
                property: property.clone(),
                receiver: receiver.clone(),
                receiver_origin: receiver_origin
                    .as_ref()
                    .map(|r| Box::new(r.truncated(budget - 1))),
                at: *at,
            },
            UndefinedOrigin::MissingIndex {
                key,
                receiver,
                receiver_origin,
                at,
            } => UndefinedOrigin::MissingIndex {
                key: key.clone(),
                receiver: receiver.clone(),
                receiver_origin: receiver_origin
                    .as_ref()
                    .map(|r| Box::new(r.truncated(budget - 1))),
                at: *at,
            },
            UndefinedOrigin::PropertyOf {
                property,
                receiver,
                receiver_origin,
                at,
            } => UndefinedOrigin::PropertyOf {
                property: property.clone(),
                receiver: receiver.clone(),
                receiver_origin: receiver_origin
                    .as_ref()
                    .map(|r| Box::new(r.truncated(budget - 1))),
                at: *at,
            },
            UndefinedOrigin::NaNFrom {
                op,
                operand_origin,
                at,
            } => UndefinedOrigin::NaNFrom {
                op,
                operand_origin: operand_origin
                    .as_ref()
                    .map(|r| Box::new(r.truncated(budget - 1))),
                at: *at,
            },
            other => other.clone(),
        }
    }

    pub fn project_node(&self) -> String {
        fn pos(at: &Option<(u32, u32)>) -> String {
            at.map(|(l, c)| format!(" [at {}:{}]", l, c))
                .unwrap_or_default()
        }
        fn chain(
            s: &mut String,
            receiver: &Option<std::rc::Rc<str>>,
            receiver_origin: &Option<Box<UndefinedOrigin>>,
        ) {
            if let Some(rname) = receiver.as_ref() {
                match receiver_origin.as_deref() {
                    Some(UndefinedOrigin::Truncated) => s.push_str(&format!(
                        " (where `{}`'s lineage continues, truncated at depth {})",
                        rname, MAX_LINEAGE_DEPTH
                    )),
                    Some(ro) => {
                        s.push_str(&format!(" (where `{}` is {})", rname, ro.project_node()))
                    }
                    None => {}
                }
            }
        }
        match self {
            UndefinedOrigin::NoReturn { function, at } => {
                let f = function.as_deref().unwrap_or("an anonymous function");
                let name = if function.is_some() {
                    format!("{}()", f)
                } else {
                    f.to_string()
                };
                format!(
                    "the return value of {}, which has no return statement{}",
                    name,
                    pos(at)
                )
            }
            UndefinedOrigin::ReturnOf { function, at } => {
                let name = match function {
                    Some(f) => format!("{}()", f),
                    None => "an anonymous function".to_string(),
                };
                format!("the return value of {}{}", name, pos(at))
            }
            UndefinedOrigin::MissingProperty {
                property,
                receiver,
                receiver_origin,
                at,
            } => {
                let recv = receiver
                    .as_ref()
                    .map(|r| format!(" of `{}`", r))
                    .unwrap_or_default();
                let mut s = format!("the value of property '{}'{}{}", property, recv, pos(at));
                chain(&mut s, receiver, receiver_origin);
                s
            }
            UndefinedOrigin::PropertyOf {
                property,
                receiver,
                receiver_origin,
                at,
            } => {
                let recv = receiver
                    .as_ref()
                    .map(|r| format!(" of `{}`", r))
                    .unwrap_or_default();
                let mut s = format!("the value of property '{}'{}{}", property, recv, pos(at));
                chain(&mut s, receiver, receiver_origin);
                s
            }
            UndefinedOrigin::NaNFrom {
                op,
                operand_origin,
                at,
            } => {
                let mut s = format!(
                    "NaN, the result of a `{}` operation on an undefined operand{}",
                    op,
                    pos(at)
                );
                if let Some(oo) = operand_origin.as_deref() {
                    match oo {
                        UndefinedOrigin::Truncated => s.push_str(" (operand lineage truncated)"),
                        _ => s.push_str(&format!(" (the operand is {})", oo.project_node())),
                    }
                }
                s
            }
            UndefinedOrigin::MissingParameter { parameter, at } => {
                format!(
                    "the unpassed argument for parameter '{}'{}",
                    parameter,
                    pos(at)
                )
            }
            UndefinedOrigin::MissingIndex {
                key,
                receiver,
                receiver_origin,
                at,
            } => {
                let recv = receiver
                    .as_ref()
                    .map(|r| format!(" of `{}`", r))
                    .unwrap_or_default();
                let mut s = format!("the value at index [{}]{}{}", key, recv, pos(at));
                chain(&mut s, receiver, receiver_origin);
                s
            }
            UndefinedOrigin::Truncated => "… (lineage truncated)".to_string(),
        }
    }
}

impl Runtime {
    fn is_direct_cjs_entry_wrapper(proto: &rusty_js_bytecode::compiler::FunctionProto) -> bool {
        proto.source_url.contains("#cruft-cjs-prefix=")
            && proto
                .diagnostic_source_text
                .as_deref()
                .is_some_and(|source| {
                    source.contains("const __cruft_entry_Module = require(\"module\");")
                })
    }

    fn is_direct_cjs_entry_body(proto: &rusty_js_bytecode::compiler::FunctionProto) -> bool {
        Self::is_direct_cjs_entry_wrapper(proto)
            && proto.display_name.is_empty()
            && proto.params == 5
            && ["exports", "require", "module", "__filename", "__dirname"]
                .iter()
                .all(|name| proto.locals.iter().any(|local| local.name == *name))
    }

    fn project_source_origin(url: &str, line: u32) -> (String, u32) {
        const CJS_PREFIX: &str = "#cruft-cjs-prefix=";
        let Some((base, raw_offset)) = url.rsplit_once(CJS_PREFIX) else {
            return (url.to_string(), line);
        };
        let Ok(offset) = raw_offset.parse::<u32>() else {
            return (url.to_string(), line);
        };

        let base = if base.ends_with("/[eval]") {
            "[eval]"
        } else {
            base
        };
        (base.to_string(), line.saturating_sub(offset))
    }

    fn project_diagnostic_origin(
        &self,
        url: &str,
        generated_source: Option<&str>,
        line: u32,
        column: u32,
    ) -> (String, u32, u32) {
        if let Some(origin) =
            self.project_diagnostic_source_map_origin(url, generated_source, line, column)
        {
            return (origin.source, origin.line, origin.column);
        }
        let (url, line) = Self::project_source_origin(url, line);
        (url, line, column)
    }

    fn project_diagnostic_source_map_origin(
        &self,
        url: &str,
        generated_source: Option<&str>,
        line: u32,
        column: u32,
    ) -> Option<SourceMapOrigin> {
        let cjs_file_body = url.contains("#cruft-cjs-prefix=") && !url.contains("#indirect-eval");
        let (url, line) = Self::project_source_origin(url, line);
        let enabled = matches!(self.diagnostic_host_process(), Value::Object(id)
            if matches!(self.object_get(id, "sourceMapsEnabled"), Value::Boolean(true)));
        if enabled {
            let map_node_modules = matches!(self.diagnostic_host_process(), Value::Object(id)
                if matches!(self.object_get(id, "__cruft_source_maps_node_modules"), Value::Boolean(true)));
            let in_node_modules =
                url.contains("/node_modules/") || url.contains("\\node_modules\\");
            if !in_node_modules || map_node_modules {
                let generated_source = generated_source
                    .or_else(|| self.eval_diagnostic_sources.get(&url).map(String::as_str));
                if let Some(origin) = source_map_origin_with_source_url_policy(
                    &url,
                    generated_source,
                    line,
                    column,
                    !cjs_file_body,
                ) {
                    return Some(origin);
                }
            }
        }
        None
    }

    fn diagnostic_host_process(&self) -> Value {
        match self.engine_helpers.get("__cruft_host_process") {
            Some(Value::Object(process)) => Value::Object(*process),
            _ => self.global_get("process"),
        }
    }

    pub fn call_site_source_map_origin(
        &self,
        script_name: &str,
        line: u32,
        column: u32,
    ) -> Option<(String, u32, u32)> {
        let url = if script_name.starts_with('/') {
            format!("file://{script_name}")
        } else {
            script_name.to_string()
        };
        let origin = self.project_diagnostic_source_map_origin(&url, None, line, column)?;

        let source = if origin.source.starts_with('/') {
            format!("file://{}", origin.source)
        } else {
            origin.source
        };
        Some((source, origin.line, origin.column))
    }

    pub(super) fn publish_getprop_postlookup_origin(
        &mut self,
        frame: &Frame,
        key: &str,
        receiver: &Value,
        value: &Value,
    ) {

        if matches!(value, Value::Undefined) && !matches!(receiver, Value::Undefined | Value::Null)
        {
            let receiver_name = frame
                .last_lookup_name()
                .map(|s| std::rc::Rc::from(s.as_str()));
            let receiver_origin = frame
                .last_local_hint
                .and_then(|s| frame.slot_origins.get(s as usize))
                .and_then(|o| o.as_ref())
                .map(|o| Box::new(o.truncated(MAX_LINEAGE_DEPTH - 1)));
            if self.sembp.proto_miss != BpMode::Off && matches!(receiver, Value::Object(_)) {
                self.report_proto_miss(frame, key, receiver_name.as_deref());
                if self.sembp.proto_miss == BpMode::Halt {
                    Self::sembp_halt("proto-miss");
                }
            }
            self.pending_undefined_origin = Some(UndefinedOrigin::MissingProperty {
                property: std::rc::Rc::from(key),
                receiver: receiver_name,
                receiver_origin,
                at: Self::frame_pos(frame),
            });
        } else if matches!(value, Value::Object(_)) && matches!(receiver, Value::Object(_)) {
            let receiver_name = frame
                .last_lookup_name()
                .map(|s| std::rc::Rc::from(s.as_str()));
            let receiver_origin = frame
                .last_local_hint
                .and_then(|s| frame.slot_origins.get(s as usize))
                .and_then(|o| o.as_ref())
                .map(|o| Box::new(o.truncated(MAX_LINEAGE_DEPTH - 1)));
            self.pending_undefined_origin = Some(UndefinedOrigin::PropertyOf {
                property: std::rc::Rc::from(key),
                receiver: receiver_name,
                receiver_origin,
                at: Self::frame_pos(frame),
            });
        }
    }

    pub(super) fn dispatch_getprop_nullish_diagnostic(
        &mut self,
        frame: &mut Frame,
        key: &str,
        receiver: &Value,
        inbound_undef_origin: &Option<UndefinedOrigin>,
    ) -> Result<Value, RuntimeError> {
        if key == "length" {
            record_array_length_getprop_profile(ArrayLengthGetPropClass::Nullish);
        }
        let pc = frame.pc.saturating_sub(1);
        let construct = frame
            .construct_tags
            .iter()
            .rposition(|&(off, _)| off <= pc)
            .map(|i| frame.construct_tags[i].1);
        if key.starts_with('#')
            && matches!(construct, Some("optional-chain private-continuation"))
            && matches!(receiver, Value::Undefined)
        {
            return Ok(Value::Undefined);
        }

        let _receiver_hint = frame.last_lookup_name().map(|s| s.to_string());
        let origin = if matches!(receiver, Value::Undefined) {
            frame
                .last_local_hint
                .and_then(|s| frame.slot_origins.get(s as usize))
                .and_then(|o| o.clone())
                .or_else(|| inbound_undef_origin.clone())
        } else {
            None
        };
        let origin_hint = origin.as_ref().map(|o| o.project_node());
        let base = if matches!(receiver, Value::Undefined) {
            "undefined"
        } else {
            "null"
        };
        if runtime_env_truthy("CRUFT_LEJIT_NULLISH_GETPROP_TRACE") {
            let fault_pc = frame.pc.saturating_sub(3);
            let receiver_hint = frame
                .last_lookup_name()
                .map(|s| s.to_string())
                .unwrap_or_else(|| "none".to_string());
            let last_local_hint = frame.last_local_hint;
            let local_hint_name = last_local_hint
                .and_then(|slot| {
                    frame
                        .locals_names
                        .get(slot as usize)
                        .map(|local| local.name.as_str())
                })
                .unwrap_or("none");
            let local_kinds = frame
                .locals
                .iter()
                .enumerate()
                .take(32)
                .map(|(slot, value)| {
                    let name = frame
                        .locals_names
                        .get(slot)
                        .map(|local| local.name.as_str())
                        .unwrap_or("<missing>");
                    format!("{slot}:{name}:{}", value_kind_name(value))
                })
                .collect::<Vec<_>>()
                .join("|");
            let stack_kinds = frame
                .operand_stack
                .iter()
                .enumerate()
                .take(16)
                .map(|(slot, value)| format!("{slot}:{}", value_kind_name(value)))
                .collect::<Vec<_>>()
                .join("|");
            let op_window =
                op_window_trace(frame.bytecode, fault_pc.saturating_sub(16), 40).join("|");
            let this_summary = describe_value_for_diag(self, &frame.this_value);
            let context_summary = match self.spec_get(&frame.this_value, "context") {
                Ok(Value::Object(context_id)) => {
                    let context = self.obj(context_id);
                    let len = context.array_store_len();
                    let dense = context.array_dense;
                    let packed = context.array_packed;
                    let tail = len
                        .checked_sub(1)
                        .and_then(|idx| context.dense_elements.get(idx).cloned())
                        .unwrap_or(Value::Undefined);
                    format!(
                        "context=object:{} len={} dense={} packed={} tail={}",
                        context_id.0,
                        len,
                        dense,
                        packed,
                        describe_value_for_diag(self, &tail)
                    )
                }
                Ok(value) => format!("context={}", describe_value_for_diag(self, &value)),
                Err(error) => format!(
                    "context_error={}",
                    describe_runtime_error_for_entry_deopt(self, &error)
                ),
            };
            trace_nullish_getprop(
                fault_pc,
                key,
                &base,
                frame.param_count,
                frame.bytecode.len(),
                frame.locals.len(),
                frame.operand_stack.len(),
                &this_summary,
                &context_summary,
                &receiver_hint,
                last_local_hint,
                &local_hint_name,
                &local_kinds,
                &stack_kinds,
                &op_window,
            );
        }
        let mut message = format!("Cannot read properties of {} (reading '{}')", base, key);
        if runtime_env_truthy("CRUFT_LINEAGE") {
            if let Some(hint) = origin_hint {
                message.push_str(" (origin: ");
                message.push_str(&hint);
                message.push(')');
            }
        }
        Err(self.make_type_error_throw(&message))
    }

    pub(crate) fn make_type_error_throw(&mut self, msg: &str) -> RuntimeError {
        match crate::intrinsics::make_error_instance(self, "TypeError", msg) {
            Some(id) => RuntimeError::Thrown(Value::Object(id)),
            None => RuntimeError::TypeError(msg.into()),
        }
    }

    #[inline]
    pub(crate) fn note_call_pc(&mut self, pc: usize) {
        if let Some(c) = self.call_chain.last_mut() {
            c.pc = pc;
        }
    }

    #[inline]
    pub(crate) fn note_call_pc_framed(&mut self, frame: &Frame) {
        if let Some(c) = self.call_chain.last_mut() {
            c.pc = frame.pc;
            if !self.evaluation_top_level_call_site_first {
                return;
            }
        }

        if let Some(base) = self.evaluation_call_chain_base {
            if self.call_chain.len() != base {
                return;
            }
        }
        if frame.line_starts.is_empty() {
            return;
        }
        let pc = frame.pc.saturating_sub(1);
        let key = (frame.bytecode.as_ptr() as usize, pc);
        if self.top_level_call_site_key == Some(key) && self.top_level_call_site.is_some() {
            return;
        }
        if let Some((_, site)) = self
            .top_level_call_site_cache
            .iter()
            .find(|(cached_key, _)| *cached_key == key)
        {
            self.top_level_call_site = Some((site.0.clone(), site.1, site.2));
            self.top_level_call_site_is_esm = site.3;
            self.top_level_call_site_key = Some(key);
            return;
        }
        if let Some(i) = frame.source_map.iter().rposition(|&(off, _)| off <= pc) {
            let span = frame.source_map[i].1;
            let (line, col) =
                rusty_js_bytecode::byte_offset_to_line_col(frame.line_starts, span.start() as u32);
            let source_url = if frame.source_url.is_empty() {
                self.current_module_url.last().cloned().unwrap_or_default()
            } else {
                frame.source_url.to_string()
            };
            let is_esm = matches!(
                crate::module::detect_module_kind(&source_url),
                crate::module::ModuleKind::ESM
            );
            let (source_url, line, col) =
                self.project_diagnostic_origin(&source_url, frame.source_text, line, col);
            let site = (Rc::<str>::from(source_url), line, col);
            self.top_level_call_site = Some(site.clone());
            self.top_level_call_site_is_esm = is_esm;
            self.top_level_call_site_key = Some(key);
            if self.top_level_call_site_cache.len() >= TOP_LEVEL_CALL_SITE_CACHE_CAPACITY {
                self.top_level_call_site_cache.remove(0);
            }
            self.top_level_call_site_cache
                .push((key, (site.0, site.1, site.2, is_esm)));
        }
    }

    fn render_frame_line(
        &self,
        out: &mut String,
        proto: &rusty_js_bytecode::compiler::FunctionProto,
        pc: usize,
        display_name_override: Option<&str>,
    ) -> bool {
        if proto.line_starts.is_empty() {
            return false;
        }
        let p = pc.saturating_sub(1);
        let (line, col) = match proto.source_map.iter().rposition(|&(off, _)| off <= p) {
            Some(i) => {
                let span = proto.source_map[i].1;
                rusty_js_bytecode::byte_offset_to_line_col(&proto.line_starts, span.start() as u32)
            }
            None => return false,
        };
        let mapped = self.project_diagnostic_origin(
            &proto.source_url,
            proto.diagnostic_source_text.as_deref().map(String::as_str),
            line,
            col,
        );

        let (generated_url, _) = Self::project_source_origin(&proto.source_url, line);
        let (source_url, line, col) = if proto.display_name == "default"
            && proto.source_url.contains("#cruft-cjs-prefix=")
            && mapped.0 == generated_url
            && line > 1
        {
            let fallback = self.project_diagnostic_origin(
                &proto.source_url,
                proto.diagnostic_source_text.as_deref().map(String::as_str),
                line - 1,
                col,
            );
            (fallback.0 != generated_url)
                .then_some(fallback)
                .unwrap_or(mapped)
        } else {
            mapped
        };
        let prepared_name = self
            .prepared_call_site_from_proto(proto, pc)
            .and_then(|site| site.function_name);
        let display_name = display_name_override
            .or_else(|| (!proto.display_name.is_empty()).then_some(proto.display_name.as_str()))
            .or(prepared_name.as_deref())
            .unwrap_or("");

        let cjs_module_body = Self::is_direct_cjs_entry_body(proto);

        let is_ctor = proto.is_class_constructor && display_name_override.is_none();
        if cjs_module_body {
            out.push_str(&format!(
                "\n    at Object.<anonymous> ({}:{}:{})",
                source_url, line, col
            ));
        } else if display_name.is_empty() && !is_ctor {
            out.push_str(&format!("\n    at {}:{}:{}", source_url, line, col));
        } else {
            let label = if display_name.is_empty() {
                "<anonymous>"
            } else {
                display_name
            };
            let prefix = if is_ctor { "new " } else { "" };
            out.push_str(&format!(
                "\n    at {}{} ({}:{}:{})",
                prefix, label, source_url, line, col
            ));
        }
        true
    }

    fn render_eval_continuation(
        &self,
        out: &mut String,
        proto: &rusty_js_bytecode::compiler::FunctionProto,
        emitted: &mut usize,
        limit: usize,
    ) {
        if *emitted >= limit || proto.line_starts.is_empty() {
            return;
        }
        let Some((_, span)) = proto.source_map.first() else {
            return;
        };
        let (line, col) =
            rusty_js_bytecode::byte_offset_to_line_col(&proto.line_starts, span.start() as u32);
        let (url, line, col) = self.project_diagnostic_origin(
            &proto.source_url,
            proto.diagnostic_source_text.as_deref().map(String::as_str),
            line,
            col,
        );
        out.push_str(&format!("\n    at eval ({}:{}:{})", url, line, col));
        *emitted += 1;
    }

    pub(crate) fn direct_eval_caller_site(
        &self,
        frame: &Frame,
    ) -> Option<(String, u32, u32, bool)> {
        let pc = frame.pc.saturating_sub(1);
        let (_, span) = frame
            .source_map
            .iter()
            .rposition(|&(offset, _)| offset <= pc)
            .map(|index| frame.source_map[index])?;
        let (line, col) =
            rusty_js_bytecode::byte_offset_to_line_col(frame.line_starts, span.start() as u32);
        let (url, line, col) =
            self.project_diagnostic_origin(frame.source_url, frame.source_text, line, col);
        Some((
            url,
            line,
            col,
            frame.source_url.contains("#cruft-cjs-prefix="),
        ))
    }

    fn method_stack_label_for_this(
        &self,
        proto: &rusty_js_bytecode::compiler::FunctionProto,
        this: &Value,
    ) -> Option<String> {

        if proto.display_name.is_empty() || proto.is_class_constructor {
            return None;
        }
        let Value::Object(this_id) = this else {
            return None;
        };
        let Value::Object(constructor) = self.object_get(*this_id, "constructor") else {
            return None;
        };
        let owner = match self.object_get(constructor, "name") {
            Value::String(name) if !name.is_empty() => name.as_str().to_string(),
            _ => match &self.obj(constructor).internal_kind {
                crate::value::InternalKind::Closure(closure) => closure.proto.display_name.clone(),
                crate::value::InternalKind::Function(function) => function.name.clone(),
                _ => String::new(),
            },
        };
        (!owner.is_empty() && owner != "Object").then(|| format!("{owner}.{}", proto.display_name))
    }

    fn prepared_call_site_from_proto(
        &self,
        proto: &rusty_js_bytecode::compiler::FunctionProto,
        pc: usize,
    ) -> Option<PreparedCallSite> {
        if proto.line_starts.is_empty() {
            return None;
        }
        let p = pc.saturating_sub(1);
        let i = proto.source_map.iter().rposition(|&(off, _)| off <= p)?;
        let span = proto.source_map[i].1;
        let (line, col) =
            rusty_js_bytecode::byte_offset_to_line_col(&proto.line_starts, span.start() as u32);
        let mapped_origin = self.project_diagnostic_source_map_origin(
            &proto.source_url,
            proto.diagnostic_source_text.as_deref().map(String::as_str),
            line,
            col,
        );
        let (source_url, line, column_number) = mapped_origin
            .as_ref()
            .map(|origin| (origin.source.clone(), origin.line, origin.column))
            .unwrap_or_else(|| {
                self.project_diagnostic_origin(
                    &proto.source_url,
                    proto.diagnostic_source_text.as_deref().map(String::as_str),
                    line,
                    col,
                )
            });
        let cjs_module_body =
            proto.display_name == "default" && proto.source_url.contains("#cruft-cjs-prefix=");
        let function_name = (!proto.display_name.is_empty() && !cjs_module_body)
            .then(|| proto.display_name.clone())
            .or_else(|| {
                mapped_origin.as_ref().and_then(|origin| {
                    origin
                        .source_text
                        .as_deref()
                        .and_then(|source| source_scope_function_name(source, origin.line))
                })
            });
        Some(PreparedCallSite {
            file_name: Self::prepared_call_site_file_name(&source_url),
            line_number: line,
            column_number,
            is_toplevel: function_name.is_none() && !proto.is_method && !proto.is_class_constructor,
            function_name,
            is_constructor: proto.is_class_constructor,
        })
    }

    pub fn active_invocation_site(&self) -> Option<(String, u32, u32)> {
        let call_site = self.call_chain.last()?;
        let prepared = self.prepared_call_site_from_proto(&call_site.proto, call_site.pc)?;
        Some((
            Self::project_source_origin(&call_site.proto.source_url, prepared.line_number).0,
            prepared.line_number,
            prepared.column_number,
        ))
    }

    pub fn live_call_sites(&self) -> Vec<PreparedCallSite> {
        self.call_chain
            .iter()
            .rev()
            .filter_map(|call_site| {
                self.prepared_call_site_from_proto(&call_site.proto, call_site.pc)
                    .map(|mut site| {

                        if call_site.proto.source_url.contains("#cruft-cjs-prefix=") {
                            site.line_number = site.line_number.saturating_sub(1);
                        }
                        site
                    })
            })
            .collect()
    }

    pub fn active_invocation_expression(&self) -> Option<String> {
        fn recover(source: &str, start: usize, member_start: usize) -> Option<String> {
            let tail = source.get(start..)?;
            let mut parser = rusty_js_parser::Parser::new(tail).ok()?;
            let expression = parser.parse_assignment_expression().ok()?;
            if !matches!(expression, rusty_js_ast::Expr::Call { .. }) {
                return None;
            }
            let display_start = if source
                .get(start..member_start)
                .is_some_and(|prefix| prefix.contains(['\n', '\r']))
            {
                member_start
            } else {
                start + expression.span().start()
            };
            let text = source.get(display_start..start + expression.span().end())?;
            Some(text.lines().next()?.trim().to_string())
        }
        let live = ACTIVE_FRAME_ALIASES.with(|frames| {
            let ptr = frames.borrow().last().copied()?;

            let frame: &Frame<'_> = unsafe { &*ptr.cast::<Frame<'_>>() };
            let pc = frame.pc.saturating_sub(1);
            let (offset, span) = frame
                .source_map
                .iter()
                .rev()
                .find(|(offset, _)| *offset <= pc)?;
            let start = frame
                .call_method_sites
                .iter()
                .find(|site| site.pc == *offset)
                .map_or(span.start(), |site| site.callee_span.start());
            recover(frame.source_text?, start, span.start())
        });
        if live.is_some() {
            return live;
        }
        let call = self.call_chain.last()?;
        let proto = &call.proto;
        let pc = call.pc.saturating_sub(1);
        let (offset, span) = proto
            .source_map
            .iter()
            .rev()
            .find(|(offset, _)| *offset <= pc)?;
        let start = proto
            .call_method_sites
            .iter()
            .find(|site| site.pc == *offset)
            .map_or(span.start(), |site| site.callee_span.start());
        let source = proto.diagnostic_source_text.as_ref()?;
        recover(source, start, span.start())
    }

    pub fn active_invocation_source_context(&self) -> Option<(String, u32, u32, String)> {
        let call_site = self.call_chain.last()?;
        let prepared = self.prepared_call_site_from_proto(&call_site.proto, call_site.pc)?;
        let source = call_site.proto.diagnostic_source_text.as_ref()?;
        const CJS_PREFIX: &str = "#cruft-cjs-prefix=";
        let cjs_prefix = call_site
            .proto
            .source_url
            .rsplit_once(CJS_PREFIX)
            .and_then(|(_, offset)| offset.parse::<u32>().ok());

        let (url, line, text_line) =
            if let Some(offset) = cjs_prefix.filter(|_| source.starts_with("(function() {\n")) {
                let (url, _) = Self::project_source_origin(&call_site.proto.source_url, 1);
                (
                    url,
                    prepared.line_number,
                    prepared.line_number.saturating_add(offset),
                )
            } else {
                let (url, line) =
                    Self::project_source_origin(&call_site.proto.source_url, prepared.line_number);
                (url, line, prepared.line_number)
            };
        let text = source
            .lines()
            .nth(text_line.saturating_sub(1) as usize)?
            .to_string();
        Some((url, line, prepared.column_number, text))
    }

    pub(crate) fn error_construction_excerpt(
        &self,
        error: ObjectRef,
        throw_frame: &Frame,
    ) -> Option<String> {
        let Value::Object(origin) = self
            .obj(error)
            .get_own("__cruft_error_construction_site__")
            .map(|descriptor| descriptor.value.clone())?
        else {
            return None;
        };
        let Value::String(file) = self.object_get(origin, "file") else {
            return None;
        };
        let Value::Number(line) = self.object_get(origin, "line") else {
            return None;
        };
        let Value::Number(column) = self.object_get(origin, "column") else {
            return None;
        };
        let line = (line.is_finite() && line >= 1.0).then_some(line as usize)?;
        let _construction_column =
            (column.is_finite() && column >= 1.0).then_some(column as usize)?;
        let path = file
            .as_str()
            .strip_prefix("file://")
            .unwrap_or(file.as_str());
        let pc = throw_frame.pc.saturating_sub(1);
        let span = throw_frame
            .source_map
            .iter()
            .rposition(|&(offset, _)| offset <= pc)
            .map(|index| throw_frame.source_map[index].1)?;
        let (throw_line, throw_column) = rusty_js_bytecode::byte_offset_to_line_col(
            throw_frame.line_starts,
            span.start() as u32,
        );
        let (throw_file, throw_line, throw_column) = self.project_diagnostic_origin(
            throw_frame.source_url,
            throw_frame.source_text,
            throw_line,
            throw_column,
        );
        if throw_file.strip_prefix("file://").unwrap_or(&throw_file) != path
            || throw_line as usize != line
        {
            return None;
        }
        let text = std::fs::read_to_string(path)
            .ok()?
            .lines()
            .nth(line - 1)?
            .to_string();
        Some(format!(
            "{}:{}\n{}\n{}\n",
            path,
            line,
            text,
            " ".repeat(throw_column.saturating_sub(1) as usize) + "^"
        ))
    }

    pub(crate) fn uncaught_generated_excerpt(&self, frame: &Frame) -> Option<String> {
        let fallback_source = frame.source_text?;
        let pc = frame.pc.saturating_sub(1);
        let span = frame
            .source_map
            .iter()
            .rposition(|&(offset, _)| offset <= pc)
            .map(|index| frame.source_map[index].1)?;
        let (compiled_line, _column) =
            rusty_js_bytecode::byte_offset_to_line_col(frame.line_starts, span.start() as u32);
        let url = frame
            .source_url
            .rsplit_once("#cruft-cjs-prefix=")
            .map_or(frame.source_url, |(url, _)| url)
            .strip_prefix("file://")
            .unwrap_or(frame.source_url);

        let file_source = (!frame.source_url.contains("#indirect-eval"))
            .then(|| std::fs::read_to_string(url).ok())
            .flatten();
        let synthetic_line_offset = fallback_source.starts_with('\n') as u32;
        let mut line = compiled_line.saturating_sub(synthetic_line_offset).max(1);
        let cjs_file_body = frame.source_url.contains("#cruft-cjs-prefix=")
            && !frame.source_url.contains("#indirect-eval");
        let cjs_prefix_lines = cjs_file_body.then(|| {
            frame
                .source_url
                .rsplit_once("#cruft-cjs-prefix=")
                .and_then(|(_, value)| value.parse::<u32>().ok())
                .unwrap_or(1)
        });

        if let Some(prefix_lines) = cjs_prefix_lines {
            line = line.saturating_sub(prefix_lines).max(1);
        }
        let source = file_source.as_deref().unwrap_or(fallback_source);

        let source = match (file_source.is_none(), cjs_prefix_lines) {
            (true, Some(prefix_lines)) => source
                .splitn(prefix_lines.saturating_add(1) as usize, '\n')
                .last()
                .unwrap_or(source),
            _ => source,
        };
        let lines: Vec<&str> = source.lines().collect();

        if !lines
            .get(line.saturating_sub(1) as usize)
            .is_some_and(|text| text.contains("throw"))
        {
            if let Some(index) = (0..line.saturating_sub(1).min(lines.len() as u32) as usize)
                .rev()
                .find(|index| lines[*index].contains("throw"))
            {
                line = index as u32 + 1;
            }
        }
        let text = *lines.get(line.saturating_sub(1) as usize)?;

        let display_column = text
            .char_indices()
            .find_map(|(index, character)| (!character.is_whitespace()).then_some(index as u32 + 1))
            .unwrap_or(1);
        let mapping_column = text
            .rmatch_indices("throw")
            .next()
            .map(|(index, _)| index as u32 + 1)
            .unwrap_or(display_column);

        let (url, line, text, column) = {
            let generated_url = frame
                .source_url
                .rsplit_once("#cruft-cjs-prefix=")
                .map_or(frame.source_url, |(url, _)| url);
            let enabled = matches!(self.diagnostic_host_process(), Value::Object(id)
                if matches!(self.object_get(id, "sourceMapsEnabled"), Value::Boolean(true)));
            let map_node_modules = matches!(self.diagnostic_host_process(), Value::Object(id)
                if matches!(self.object_get(id, "__cruft_source_maps_node_modules"), Value::Boolean(true)));
            let in_node_modules = generated_url.contains("/node_modules/")
                || generated_url.contains("\\node_modules\\");

            let mapped = (enabled && (!in_node_modules || map_node_modules))
                .then(|| {
                    let (map_url, map_line) = Self::project_source_origin(generated_url, line);
                    source_map_origin_with_source_url_policy(
                        &map_url,
                        Some(source),
                        map_line,
                        mapping_column.saturating_sub(1),
                        !cjs_file_body,
                    )
                })
                .flatten();
            let (mapped_url, mapped_line, mapped_source_text) = mapped
                .map(|origin| (origin.source, origin.line, origin.source_text))
                .unwrap_or_else(|| (generated_url.to_string(), line, None));
            let mapped_path = mapped_url.strip_prefix("file://").unwrap_or(&mapped_url);
            let mapped_source =
                mapped_source_text.or_else(|| std::fs::read_to_string(mapped_path).ok());
            match mapped_source {
                Some(mapped_source) if mapped_url != url => {
                    let mapped_text = mapped_source
                        .lines()
                        .nth(mapped_line.saturating_sub(1) as usize)
                        .unwrap_or(text)
                        .to_string();
                    let mapped_marker = mapped_text
                        .chars()
                        .take_while(|character| character.is_whitespace())
                        .collect::<String>();
                    (mapped_url, mapped_line, mapped_text, mapped_marker)
                }
                _ => (
                    url.to_string(),
                    line,
                    text.to_string(),
                    " ".repeat(display_column.saturating_sub(1) as usize),
                ),
            }
        };
        Some(format!("{}:{}\n{}\n{}\n", url, line, text, column + "^"))
    }

    fn prepared_call_site_file_name(source_url: &str) -> String {
        source_url
            .strip_prefix("file://")
            .unwrap_or(source_url)
            .to_string()
    }

    fn push_prepared_call_site_for_callsite(
        &self,
        out: &mut Vec<PreparedCallSite>,
        cs: &CallSite,
        pc_override: Option<usize>,
        limit: usize,
    ) {
        if out.len() >= limit {
            return;
        }
        if let Some(site) =
            self.prepared_call_site_from_proto(&cs.proto, pc_override.unwrap_or(cs.pc))
        {
            out.push(site);
        }
        for pred in cs.tail_predecessors.iter().rev() {
            if out.len() >= limit {
                break;
            }
            if let Some(site) = self.prepared_call_site_from_proto(&pred.proto, pred.pc) {
                out.push(site);
            }
        }
    }

    fn render_call_site(
        &self,
        out: &mut String,
        cs: &CallSite,
        pc_override: Option<usize>,
        stack_label_override: Option<&str>,
        n: &mut usize,
        limit: usize,
    ) {
        if *n >= limit {
            return;
        }
        if self.render_frame_line(
            out,
            &cs.proto,
            pc_override.unwrap_or(cs.pc),
            stack_label_override.or(cs.accessor_stack_label.as_deref()),
        ) {
            *n += 1;
        }
        for pred in cs.tail_predecessors.iter().rev() {
            if *n >= limit {
                break;
            }
            if self.render_frame_line(
                out,
                &pred.proto,
                pred.pc,
                pred.accessor_stack_label.as_deref(),
            ) {
                *n += 1;
            }
        }
    }

    pub(crate) fn capture_throw_frames(&self, throw_frame: &Frame) -> String {
        const LIMIT: usize = 10;
        let mut out = String::new();
        if self.call_chain.is_empty() {

            if !throw_frame.line_starts.is_empty() {
                let pc = throw_frame.pc.saturating_sub(1);
                if let Some(i) = throw_frame
                    .source_map
                    .iter()
                    .rposition(|&(off, _)| off <= pc)
                {
                    let span = throw_frame.source_map[i].1;
                    let (line, col) = rusty_js_bytecode::byte_offset_to_line_col(
                        throw_frame.line_starts,
                        span.start() as u32,
                    );
                    let (url, line, col) = self.project_diagnostic_origin(
                        &throw_frame.source_url,
                        throw_frame.source_text,
                        line,
                        col,
                    );
                    out.push_str(&format!("\n    at {}:{}:{}", url, line, col));
                }
            }
            return out;
        }
        let mut n = 0usize;
        let last = self.call_chain.len() - 1;
        for (idx, cs) in self.call_chain.iter().enumerate().rev() {
            if n >= LIMIT {
                break;
            }

            if idx + 1 == last
                && self.call_chain[last]
                    .proto
                    .source_url
                    .contains("#indirect-eval")
                && Self::is_direct_cjs_entry_body(&cs.proto)
            {
                continue;
            }

            let pc_override = if idx == last {
                Some(throw_frame.pc)
            } else {
                None
            };
            let method_label = (idx == last)
                .then(|| self.method_stack_label_for_this(&cs.proto, &throw_frame.this_value))
                .flatten();
            let eval_label = (idx == last && cs.proto.source_url.contains("#indirect-eval"))
                .then_some("Object.eval".to_string());
            self.render_call_site(
                &mut out,
                cs,
                pc_override,
                method_label.as_deref().or(eval_label.as_deref()),
                &mut n,
                LIMIT,
            );
            if idx == last && cs.proto.source_url.contains("#indirect-eval") {
                self.render_eval_continuation(&mut out, &cs.proto, &mut n, LIMIT);
                if let Some((url, line, col, cjs_body)) = &self.pending_direct_eval_caller_site {
                    if n < LIMIT {
                        if *cjs_body {
                            out.push_str(&format!(
                                "\n    at Object.<anonymous> ({}:{}:{})",
                                url, line, col
                            ));
                        } else {
                            out.push_str(&format!("\n    at {}:{}:{}", url, line, col));
                        }
                    }
                    return out;
                }
            }
        }
        if n < LIMIT {
            if let Some((url, line, col)) = &self.top_level_call_site {
                if self.top_level_call_site_is_esm {
                    out.push_str(&format!("\n    at <anonymous> ({}:{}:{})", url, line, col));
                } else {
                    out.push_str(&format!("\n    at {}:{}:{}", url, line, col));
                }
            }
        }
        out
    }

    pub(super) fn stash_tail_predecessor(&mut self) {
        const LIMIT: usize = 10;
        if let Some(caller) = self.call_chain.last() {
            let mut preds = caller.tail_predecessors.clone();
            let mut lite = caller.clone();
            lite.tail_predecessors = Vec::new();
            preds.push(lite);
            if preds.len() > LIMIT {
                let excess = preds.len() - LIMIT;
                preds.drain(0..excess);
            }
            self.pending_tail_predecessors = Some(preds);
        }
    }

    pub(crate) fn active_frame_throw_stack(&self) -> Option<String> {
        ACTIVE_FRAME_ALIASES.with(|frames| {
            frames.borrow().last().map(|&ptr| {

                let frame: &Frame = unsafe { &*ptr.cast::<Frame<'_>>() };
                self.capture_throw_frames(frame)
            })
        })
    }

    fn active_frame_method_stack_label(
        &self,
        proto: &rusty_js_bytecode::compiler::FunctionProto,
    ) -> Option<String> {
        ACTIVE_FRAME_ALIASES.with(|frames| {
            let ptr = *frames.borrow().last()?;

            let frame: &Frame = unsafe { &*ptr.cast::<Frame<'_>>() };
            self.method_stack_label_for_this(proto, &frame.this_value)
        })
    }

    #[inline]

    pub(super) fn report_coercion(&self, frame: &Frame, op: &str, operand: &Value) -> bool {
        let (value, ty) = match operand {
            Value::String(s) => (format!("\"{}\"", s), "string"),
            Value::Boolean(b) => (b.to_string(), "boolean"),
            Value::Null => ("null".to_string(), "null"),
            _ => return false,
        };
        self.emit_sembp(SemEvent::Coerce {
            value,
            ty,
            op: op.to_string(),
            at: Self::frame_pos(frame),
        });
        true
    }

    fn emit_sembp(&self, ev: SemEvent) {
        let trace = self.format_call_frames(0);
        match self.sembp_format {
            SemBpFormat::Json => eprintln!("{}", ev.project_json(&trace)),
            SemBpFormat::Text => {
                eprintln!("[sembp {}] {}{}", ev.name(), ev.project_text(), trace)
            }
        }
    }

    pub(crate) fn report_divergence(
        &self,
        deviation: &str,
        spec_outcome: &str,
        node_outcome: &str,
    ) {
        let trace = self.format_call_frames(0);

        let div = SpecDivergence {
            deviation,
            spec_outcome,
            node_outcome,
        };
        match self.diffspec_format {
            SemBpFormat::Json => eprintln!("{}", div.project_json(&trace)),
            SemBpFormat::Text => eprintln!("[diffspec] {}{}", div.project_text(), trace),
        }

        *self
            .diffspec_seen
            .borrow_mut()
            .entry(deviation.to_string())
            .or_insert(0) += 1;
    }

    pub fn diffspec_summary(&self) {
        if !self.diffspec {
            return;
        }
        let seen = self.diffspec_seen.borrow();
        let total: usize = seen.values().sum();
        match self.diffspec_format {
            SemBpFormat::Json => {
                let devs: Vec<String> = seen
                    .iter()
                    .map(|(k, n)| format!("\"{}\":{}", json_escape(k), n))
                    .collect();
                eprintln!(
                    "{{\"diffspec_summary\":{{\"node_isms\":{},\"occurrences\":{},\"deviations\":{{{}}}}}}}",
                    seen.len(),
                    total,
                    devs.join(",")
                );
            }
            SemBpFormat::Text => {
                if seen.is_empty() {
                    eprintln!("[diffspec summary] no node-ism dependences — spec-portable on the covered forks");
                } else {
                    let items: Vec<String> =
                        seen.iter().map(|(k, n)| format!("{} ×{}", k, n)).collect();
                    eprintln!(
                        "[diffspec summary] depends on {} node-ism(s) across {} occurrence(s): {}",
                        seen.len(),
                        total,
                        items.join(", ")
                    );
                }
            }
        }
    }

    pub(super) fn tt_dump_and_halt(&self, frame: &Frame) -> ! {

        if self.tt_format == SemBpFormat::Json {
            let (line, col) = Self::frame_pos(frame).unwrap_or((0, 0));
            let locals: Vec<String> = frame
                .locals_names
                .iter()
                .enumerate()
                .filter(|(_, d)| !d.name.is_empty())
                .filter_map(|(i, d)| {
                    frame.locals.get(i).map(|v| {
                        format!(
                            "\"{}\":\"{}\"",
                            json_escape(&d.name),
                            json_escape(&format!("{:?}", v))
                        )
                    })
                })
                .collect();
            eprintln!(
                "{{\"tt\":{{\"op\":{},\"line\":{},\"col\":{},\"stack_depth\":{},\"locals\":{{{}}}}}}}",
                self.op_index,
                line,
                col,
                frame.operand_stack.len(),
                locals.join(",")
            );
            std::process::exit(71)
        }
        let pos = Self::frame_pos(frame)
            .map(|(l, c)| format!(" @{}:{}", l, c))
            .unwrap_or_default();
        eprintln!("[tt] reached op #{}{} — frame state:", self.op_index, pos);
        let mut shown = 0usize;
        for (i, desc) in frame.locals_names.iter().enumerate() {
            if desc.name.is_empty() {
                continue;
            }
            if let Some(v) = frame.locals.get(i) {
                eprintln!("  {} = {:?}", desc.name, v);
                shown += 1;
                if shown >= 64 {
                    eprintln!("  … ({} more locals)", frame.locals_names.len() - i - 1);
                    break;
                }
            }
        }
        eprintln!("  operand-stack depth: {}", frame.operand_stack.len());
        let trace = self.format_call_frames(0);
        if !trace.is_empty() {
            eprintln!("  call chain:{}", trace);
        }
        std::process::exit(71)
    }

    pub(super) fn dispatch_tail_time_travel_execdb_tick(
        &mut self,
        frame: &Frame,
        op: rusty_js_bytecode::op::Op,
    ) {
        if !(self.timetravel || self.execdb.on) {
            return;
        }

        self.op_index += 1;
        if self.tt_break == Some(self.op_index) {
            self.tt_dump_and_halt(frame);
        }
        if self.execdb.on {
            self.execdb_emit(frame, op);
        }
    }

    pub(super) fn sembp_halt(event: &str) -> ! {
        eprintln!(
            "[sembp halt] stopping at first `{}` event (semantic breakpoint)",
            event
        );
        std::process::exit(70)
    }

    pub(super) fn report_proto_miss(&self, frame: &Frame, key: &str, receiver: Option<&str>) {
        self.emit_sembp(SemEvent::ProtoMiss {
            property: key.to_string(),
            receiver: receiver.map(|r| r.to_string()),
            at: Self::frame_pos(frame),
        });
    }

    pub(super) fn report_arity(&self, fn_name: &str, got: usize, expected: u16) {
        self.emit_sembp(SemEvent::Arity {
            function: fn_name.to_string(),
            got,
            expected,
        });
    }

    #[inline]
    pub(super) fn frame_pos(frame: &Frame) -> Option<(u32, u32)> {
        if frame.source_map.is_empty() || frame.line_starts.is_empty() {
            return None;
        }
        let pc = frame.pc.saturating_sub(1);
        let idx = frame.source_map.iter().rposition(|&(off, _)| off <= pc)?;
        let span = frame.source_map[idx].1;
        Some(rusty_js_bytecode::byte_offset_to_line_col(
            frame.line_starts,
            span.start() as u32,
        ))
    }

    pub(super) fn execdb_emit(&self, frame: &Frame, op: rusty_js_bytecode::op::Op) {
        let opname = format!("{:?}", op);
        if !self.execdb.matches(&opname.to_lowercase()) {
            return;
        }
        let (line, col) = Self::frame_pos(frame).unwrap_or((0, 0));
        let namef = self
            .execdb_operand_name(frame, op)
            .map(|n| format!(",\"name\":\"{}\"", json_escape(&n)))
            .unwrap_or_default();
        eprintln!(
            "{{\"op_index\":{},\"op\":\"{}\",\"line\":{},\"col\":{}{}}}",
            self.op_index, opname, line, col, namef
        );
    }

    fn execdb_operand_name(&self, frame: &Frame, op: rusty_js_bytecode::op::Op) -> Option<String> {
        use rusty_js_bytecode::op::Op as O;
        match op {
            O::LoadLocal | O::StoreLocal | O::InitLocal => {
                let slot = decode_u16(frame.bytecode, frame.pc) as usize;
                frame
                    .locals_names
                    .get(slot)
                    .map(|d| d.name.clone())
                    .filter(|n| !n.is_empty())
            }
            O::GetProp | O::GetPropOnObject => {
                let idx = decode_u16(frame.bytecode, frame.pc);
                self.constant_name(frame, idx).ok()
            }
            _ => None,
        }
    }

    pub(super) fn set_slot_origin(frame: &mut Frame, slot: usize, origin: Option<UndefinedOrigin>) {
        if origin.is_some() || slot < frame.slot_origins.len() {
            if frame.slot_origins.len() <= slot {
                frame.slot_origins.resize(slot + 1, None);
            }
            frame.slot_origins[slot] = origin;
        }
    }

    pub(super) fn take_pending_undefined_origin_for_dispatch(&mut self) -> Option<UndefinedOrigin> {
        if self.pending_undefined_origin.is_some() {
            self.pending_undefined_origin.take()
        } else {
            None
        }
    }

    #[inline]

    pub(super) fn note_nan_origin(
        &mut self,
        frame: &Frame,
        op: &'static str,
        l: &Value,
        r: &Value,
        result: &Value,
        inbound: &Option<UndefinedOrigin>,
    ) {

        let is_nan = matches!(result, Value::Number(n) if n.is_nan());
        if !is_nan {
            return;
        }
        if !matches!(l, Value::Undefined) && !matches!(r, Value::Undefined) {
            return;
        }
        let operand_origin = inbound
            .clone()
            .or_else(|| {
                frame
                    .last_local_hint
                    .and_then(|s| frame.slot_origins.get(s as usize))
                    .and_then(|o| o.clone())
            })
            .map(|o| Box::new(o.truncated(MAX_LINEAGE_DEPTH - 1)));
        self.pending_undefined_origin = Some(UndefinedOrigin::NaNFrom {
            op,
            operand_origin,
            at: Self::frame_pos(frame),
        });
    }

    pub(crate) fn format_call_frames(&self, skip_top: usize) -> String {
        self.format_call_frames_limited(skip_top, 10)
    }

    pub fn format_call_frames_limited(&self, skip_top: usize, limit: usize) -> String {
        let mut out = String::new();
        let mut n = 0usize;

        let evaluation_base = if self.evaluation_top_level_call_site_first {
            Some(
                self.evaluation_call_chain_base
                    .unwrap_or(self.call_chain.len()),
            )
        } else {
            None
        };
        let mut evaluation_site_rendered = false;
        let render_evaluation_site = |out: &mut String, n: &mut usize| {
            if let Some((url, line, col)) = &self.top_level_call_site {
                if self.top_level_call_site_is_esm {
                    out.push_str(&format!("\n    at <anonymous> ({}:{}:{})", url, line, col));
                } else {
                    out.push_str(&format!("\n    at {}:{}:{}", url, line, col));
                }
                *n += 1;
            }
        };
        let chain_len = self.call_chain.len();
        for (ordinal, cs) in self.call_chain.iter().rev().skip(skip_top).enumerate() {
            let index = chain_len - 1 - (ordinal + skip_top);
            if let Some(base) = evaluation_base {
                if !evaluation_site_rendered && index < base {
                    if n < limit {
                        render_evaluation_site(&mut out, &mut n);
                    }
                    evaluation_site_rendered = true;
                }
            }
            if n >= limit {
                break;
            }

            let method_label = (ordinal == 0)
                .then(|| self.active_frame_method_stack_label(&cs.proto))
                .flatten();
            let host_label = (ordinal + skip_top + 1 == self.call_chain.len())
                .then_some(self.active_job_diagnostic_label)
                .flatten();
            self.render_call_site(
                &mut out,
                cs,
                None,
                method_label.as_deref().or(host_label),
                &mut n,
                limit,
            );
        }
        if evaluation_base.is_some() && !evaluation_site_rendered && n < limit {
            render_evaluation_site(&mut out, &mut n);
        }
        if n < limit && self.evaluation_top_level_call_site_first {
            if let Some((url, line, col)) = &self.evaluation_outer_top_level_call_site {
                out.push_str(&format!("\n    at {}:{}:{}", url, line, col));
                n += 1;
            }
        }

        if n < limit
            && !self.evaluation_top_level_call_site_first
            && self.active_job_diagnostic_label.is_none()
        {
            if let Some((url, line, col)) = &self.top_level_call_site {
                if self.top_level_call_site_is_esm {
                    out.push_str(&format!("\n    at <anonymous> ({}:{}:{})", url, line, col));
                } else {
                    out.push_str(&format!("\n    at {}:{}:{}", url, line, col));
                }
            }
        }
        out
    }

    pub(crate) fn format_call_frames_from_ctor(&self, ctor: Option<ObjectRef>) -> String {
        let skip = match ctor {
            Some(c) => match self.call_chain.iter().rposition(|cs| cs.function == c) {
                Some(pos) => self.call_chain.len() - pos,
                None => return String::new(),
            },
            None => 0,
        };
        self.format_call_frames(skip)
    }

    pub(crate) fn prepared_call_sites_from_ctor(
        &self,
        ctor: Option<ObjectRef>,
    ) -> Vec<PreparedCallSite> {
        self.prepared_call_sites_from_ctor_limited(ctor, Some(10))
    }

    pub(crate) fn prepared_call_sites_from_ctor_limited(
        &self,
        ctor: Option<ObjectRef>,
        limit: Option<usize>,
    ) -> Vec<PreparedCallSite> {
        let limit = limit.unwrap_or(usize::MAX);
        if limit == 0 {
            return Vec::new();
        }
        let mut collected: Vec<(ObjectRef, PreparedCallSite)> = Vec::new();
        for cs in self.call_chain.iter().rev() {
            if let Some(site) = self.prepared_call_site_from_proto(&cs.proto, cs.pc) {
                collected.push((cs.function, site));
            }
            for pred in cs.tail_predecessors.iter().rev() {
                if let Some(site) = self.prepared_call_site_from_proto(&pred.proto, pred.pc) {
                    collected.push((pred.function, site));
                }
            }
        }
        let skip = match ctor {
            Some(c) => collected
                .iter()
                .position(|(function, _)| *function == c)
                .map(|pos| pos + 1)
                .unwrap_or(usize::MAX),
            None => 0,
        };
        if skip == usize::MAX {
            return Vec::new();
        }
        let mut out: Vec<PreparedCallSite> = collected
            .into_iter()
            .skip(skip)
            .take(limit)
            .map(|(_, site)| site)
            .collect();
        if out.len() < limit {
            if let Some((url, line, col)) = &self.top_level_call_site {
                out.push(PreparedCallSite {
                    file_name: Self::prepared_call_site_file_name(url),
                    line_number: *line,
                    column_number: *col,
                    function_name: None,
                    is_toplevel: true,
                    is_constructor: false,
                });
            }
        }
        out
    }
}
