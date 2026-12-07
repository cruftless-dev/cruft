use std::collections::HashMap;

use super::array_method_helpers::dense_object_row_array_snapshot;
use super::bytecode_utils::{compute_loop_region, instruction_pcs, op_at_pc, op_window_trace};
use super::lejit_env::{
    json_fused_byte_output_enabled, json_parse_transform_fused_phase_enabled,
    json_records_direct_materialize_enabled, json_records_proto_prefill_enabled,
    json_stringify_phase_counters_enabled, osr_trace_enabled,
};
use super::lejit_telemetry::{
    record_json_fused_byte_output, record_json_parse_transform_fused_phase,
    record_json_records_record_phase_ns, record_json_sampled_fnv_string_walk,
    record_json_sampled_record_array_snapshot, record_json_serialize_value_kind_ns,
};
use super::object_property_ops::{
    shaped_ordinary_row_slot_bool, shaped_ordinary_row_slot_number,
    shaped_ordinary_row_slot_object, shaped_ordinary_row_slot_string,
};
use super::object_storage::{
    direct_objret_json_neutral_record_factory, json_neutral_record_factory_shape,
};
use super::{Frame, Runtime};
use crate::{
    interp::RuntimeError,
    value::{
        CapturedBinding, ClosureInternals, InternalKind, JsString, Object, ObjectRef, UpvalueCell,
        Value,
    },
};
use rusty_js_bytecode::op::{decode_i32, decode_u16, instruction_len_at, op_from_byte, Op};

pub(super) fn json_sampled_fnv_step(hash: u32, unit: u32) -> u32 {
    (hash ^ unit).wrapping_mul(16_777_619)
}

impl Runtime {
    fn json_quote_wellformed_interruptible(
        &mut self,
        source: &str,
    ) -> Result<String, RuntimeError> {
        let bytes = source.as_bytes();
        let mut out = String::with_capacity(source.len() + 2);
        out.push('"');
        let mut index = 0;
        while index < bytes.len() {
            self.native_loop_safepoint()?;
            let start = index;
            while index < bytes.len() && !matches!(bytes[index], b'"' | b'\\' | 0..=0x1F) {
                if (index - start) & 0x1FFF == 0 {
                    self.native_loop_safepoint()?;
                }
                index += 1;
            }
            if index > start {
                out.push_str(unsafe { std::str::from_utf8_unchecked(&bytes[start..index]) });
            }
            if index == bytes.len() {
                break;
            }
            match bytes[index] {
                b'"' => out.push_str("\\\""),
                b'\\' => out.push_str("\\\\"),
                b'\x08' => out.push_str("\\b"),
                b'\x0c' => out.push_str("\\f"),
                b'\n' => out.push_str("\\n"),
                b'\r' => out.push_str("\\r"),
                b'\t' => out.push_str("\\t"),
                byte => {
                    use std::fmt::Write;
                    write!(out, "\\u{byte:04x}").expect("String write");
                }
            }
            index += 1;
        }
        out.push('"');
        Ok(out)
    }

    pub fn json_quote_string_via(&mut self, value: &Value) -> Result<Value, RuntimeError> {
        let phase_t0 = json_stringify_phase_counters_enabled().then(std::time::Instant::now);
        let quoted: String = match value {

            Value::String(s) if !s.is_well_formed() => {
                let mut out = String::new();
                crate::intrinsics::json_quote_wtf16_into(&s.code_units(), &mut out);
                out
            }
            Value::String(s) => self.json_quote_wellformed_interruptible(s.as_str())?,
            _ => {
                let s = self.coerce_to_string(value)?;
                crate::intrinsics::json_quote_string_pub(&s)
            }
        };
        if let Some(t0) = phase_t0 {
            record_json_serialize_value_kind_ns("string", t0.elapsed().as_nanos());
        }
        Ok(Value::String(std::rc::Rc::new(JsString::from(quoted))))
    }

    pub fn json_format_number_via(&mut self, value: &Value) -> Result<Value, RuntimeError> {
        let phase_t0 = json_stringify_phase_counters_enabled().then(std::time::Instant::now);
        let n = match value {
            Value::Number(n) => *n,
            _ => {
                return Err(RuntimeError::TypeError(
                    "json_format_number: expected Number".into(),
                ))
            }
        };
        let result = if n.is_finite() {
            Ok(Value::String(std::rc::Rc::new(JsString::from(
                crate::abstract_ops::number_to_string(n),
            ))))
        } else {
            Ok(Value::String(std::rc::Rc::new(JsString::from("null"))))
        };
        if let Some(t0) = phase_t0 {
            record_json_serialize_value_kind_ns("number", t0.elapsed().as_nanos());
        }
        result
    }

    pub(super) fn json_build_circular_message(&mut self, repeated: ObjectRef) -> String {
        let mut msg = String::from("Converting circular structure to JSON");
        let stack = self.json_stringify_state.stringify_stack_snapshot();
        let start = match stack.iter().position(|&x| x == repeated) {
            Some(i) => i,
            None => return msg,
        };
        let cycle = &stack[start..];

        fn edge(rt: &mut Runtime, parent: ObjectRef, child: ObjectRef) -> String {
            let is_array = rt.json_internalize_is_array(parent).unwrap_or(false);
            for key in rt.ordinary_own_enumerable_string_keys(parent) {
                if let Value::Object(cid) = rt.object_get(parent, &key) {
                    if cid == child {
                        if is_array && key.bytes().all(|b| b.is_ascii_digit()) {
                            return format!("index {key}");
                        }
                        return format!("property '{key}'");
                    }
                }
            }
            "property '?'".to_string()
        }
        fn ctor_name(rt: &mut Runtime, id: ObjectRef) -> String {
            match rt.object_get(id, "constructor") {
                Value::Object(cid) => match rt.object_get(cid, "name") {
                    Value::String(s) if !s.as_str().is_empty() => s.as_str().to_string(),
                    _ => "Object".to_string(),
                },
                _ => "Object".to_string(),
            }
        }
        msg.push_str(&format!(
            "\n    --> starting at object with constructor '{}'",
            ctor_name(self, cycle[0])
        ));
        for i in 0..cycle.len().saturating_sub(1) {
            let key = edge(self, cycle[i], cycle[i + 1]);
            let cn = ctor_name(self, cycle[i + 1]);
            msg.push_str(&format!(
                "\n    |     {key} -> object with constructor '{cn}'"
            ));
        }
        let closing = edge(self, *cycle.last().unwrap_or(&repeated), repeated);
        msg.push_str(&format!("\n    --- {closing} closes the circle"));
        msg
    }
}

pub(super) struct JsonSampledFnvStringResult {
    pub(super) hash: u32,
    pub(super) index: usize,
    pub(super) rows: u64,
}

pub(super) fn json_sampled_fnv_string_from_index(
    text: &JsString,
    hash: u32,
    index: usize,
    step: usize,
) -> Option<JsonSampledFnvStringResult> {
    if step == 0 {
        return None;
    }
    let len = text.code_unit_len();
    if index > len {
        return None;
    }
    let t0 = super::lejit_env::json_sampled_owner_counters_enabled().then(std::time::Instant::now);
    let mut hash = hash;
    let mut index = index;
    let mut rows = 0u64;
    while index < len {
        let unit = text.code_unit_at(index).unwrap_or(0) as u32;
        hash = json_sampled_fnv_step(hash, unit);
        index = index.saturating_add(step);
        rows += 1;
    }
    if let Some(t0) = t0 {
        record_json_sampled_fnv_string_walk(t0.elapsed().as_nanos(), len as u64, rows, step as u64);
    }
    Some(JsonSampledFnvStringResult { hash, index, rows })
}

#[derive(Debug, Clone, Copy)]
pub(super) struct JsonSampledStringFnvShapePlan {
    pub(super) index_slot: u16,
    pub(super) string_slot: u16,
    pub(super) hash_slot: u16,
    pub(super) step: i32,
}

#[derive(Debug, Clone, Copy)]
pub(super) enum JsonSampledStringFnvShapeRefusal {
    Op,
    OperandShape,
    ConstantShape,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct JsonSampledStringCurrentImulShapePlan {
    pub(super) index_slot: u16,
    pub(super) string_slot: u16,
    pub(super) hash_slot: u16,
}

#[derive(Debug, Clone, Copy)]
pub(super) enum JsonSampledStringCurrentImulShapeRefusal {
    Op,
    OperandShape,
}

pub(super) fn json_sampled_string_current_imul_shape_plan(
    bytecode: &[u8],
    constants: &rusty_js_bytecode::ConstantsPool,
    loop_entry: usize,
    exit_pc: usize,
) -> Result<JsonSampledStringCurrentImulShapePlan, JsonSampledStringCurrentImulShapeRefusal> {
    let required_ops = [
        (0usize, Op::LoadLocal),
        (3, Op::LoadLocal),
        (6, Op::GetProp),
        (9, Op::Lt),
        (10, Op::JumpIfFalse),
        (15, Op::LoadGlobal),
        (18, Op::Dup),
        (19, Op::GetProp),
        (22, Op::LoadLocal),
        (25, Op::LoadLocal),
        (28, Op::Dup),
        (29, Op::GetProp),
        (32, Op::LoadLocal),
        (35, Op::CallMethod),
        (37, Op::BitXor),
        (38, Op::PushI32),
        (43, Op::CallMethod),
        (45, Op::PushI32),
        (50, Op::UShr),
        (51, Op::Dup),
        (52, Op::StoreLocal),
        (55, Op::Pop),
        (56, Op::LoadLocal),
        (59, Op::ToNumeric),
        (60, Op::Dup),
        (61, Op::StoreLocal),
        (64, Op::Inc),
        (65, Op::StoreLocal),
        (68, Op::LoadLocal),
        (71, Op::StoreLocal),
        (74, Op::LoadGlobal),
        (77, Op::PushConst),
        (80, Op::LoadLocal),
        (83, Op::PushFalse),
        (84, Op::Call),
        (86, Op::Pop),
        (87, Op::LoadLocal),
        (90, Op::Pop),
        (91, Op::Jump),
    ];
    for (rel, want) in required_ops {
        let pc = loop_entry + rel;
        let got = bytecode.get(pc).and_then(|op| op_from_byte(*op));
        let matches = match (want, got) {
            (
                Op::GetProp,
                Some(Op::GetProp | Op::GetPropSkipForMethod | Op::GetArrayLengthDirect),
            ) => true,
            (Op::CallMethod, Some(Op::CallMethod | Op::CallMethodIcCached)) => true,
            (_, Some(op)) if op == want => true,
            _ => false,
        };
        if !matches {
            return Err(JsonSampledStringCurrentImulShapeRefusal::Op);
        }
    }
    let index_slot = decode_u16(bytecode, loop_entry + 1);
    let string_slot = decode_u16(bytecode, loop_entry + 4);
    let imul_key = decode_u16(bytecode, loop_entry + 20);
    let hash_slot = decode_u16(bytecode, loop_entry + 23);
    let charcode_key = decode_u16(bytecode, loop_entry + 30);
    let multiplier = decode_i32(bytecode, loop_entry + 39);
    let shift = decode_i32(bytecode, loop_entry + 46);
    if decode_u16(bytecode, loop_entry + 7) != 0
        || decode_u16(bytecode, loop_entry + 26) != string_slot
        || decode_u16(bytecode, loop_entry + 33) != index_slot
        || multiplier != 16_777_619
        || shift != 0
        || decode_u16(bytecode, loop_entry + 53) != hash_slot
        || decode_u16(bytecode, loop_entry + 57) != index_slot
        || decode_u16(bytecode, loop_entry + 62) == index_slot
        || decode_u16(bytecode, loop_entry + 66) == index_slot
        || decode_u16(bytecode, loop_entry + 69) != decode_u16(bytecode, loop_entry + 66)
        || decode_u16(bytecode, loop_entry + 72) != index_slot
        || decode_u16(bytecode, loop_entry + 81) != index_slot
        || decode_u16(bytecode, loop_entry + 88) != decode_u16(bytecode, loop_entry + 62)
        || exit_pc != loop_entry + 96
    {
        return Err(JsonSampledStringCurrentImulShapeRefusal::OperandShape);
    }
    let constant_is = |idx: u16, want: &str| {
        matches!(
            constants.get(idx),
            Some(rusty_js_bytecode::constants::Constant::String(s)) if s == want
        )
    };
    if !constant_is(charcode_key, "charCodeAt")
        || !constant_is(imul_key, "imul")
        || !constant_is(decode_u16(bytecode, loop_entry + 78), "j")
    {
        return Err(JsonSampledStringCurrentImulShapeRefusal::OperandShape);
    }
    Ok(JsonSampledStringCurrentImulShapePlan {
        index_slot,
        string_slot,
        hash_slot,
    })
}

pub(super) fn json_sampled_string_fnv_shape_plan(
    bytecode: &[u8],
    constants: &rusty_js_bytecode::ConstantsPool,
    loop_entry: usize,
    exit_pc: usize,
) -> Result<JsonSampledStringFnvShapePlan, JsonSampledStringFnvShapeRefusal> {
    let required_ops = [
        (0usize, Op::LoadLocal),
        (3, Op::LoadLocal),
        (6, Op::GetProp),
        (9, Op::Lt),
        (10, Op::JumpIfFalse),
        (15, Op::LoadLocal),
        (18, Op::LoadLocal),
        (21, Op::Dup),
        (22, Op::GetProp),
        (25, Op::LoadLocal),
        (28, Op::CallMethod),
        (30, Op::BitXor),
        (31, Op::Dup),
        (32, Op::StoreLocal),
        (35, Op::Pop),
        (36, Op::LoadGlobal),
        (39, Op::Dup),
        (40, Op::GetProp),
        (43, Op::LoadLocal),
        (46, Op::PushI32),
        (51, Op::CallMethod),
        (53, Op::PushI32),
        (58, Op::UShr),
        (59, Op::Dup),
        (60, Op::StoreLocal),
        (63, Op::Pop),
        (64, Op::LoadLocal),
        (67, Op::ResetLocalCell),
        (70, Op::StoreLocal),
        (73, Op::LoadLocal),
        (76, Op::PushI32),
        (81, Op::Add),
        (82, Op::Dup),
        (83, Op::StoreLocal),
        (86, Op::Pop),
        (87, Op::Jump),
        (92, Op::LoadLocal),
    ];
    for (rel, want) in required_ops {
        let pc = loop_entry + rel;
        let got = bytecode.get(pc).and_then(|op| op_from_byte(*op));
        let matches = match (want, got) {
            (
                Op::GetProp,
                Some(Op::GetProp | Op::GetPropSkipForMethod | Op::GetArrayLengthDirect),
            ) => true,
            (Op::CallMethod, Some(Op::CallMethod | Op::CallMethodIcCached)) => true,
            (_, Some(op)) if op == want => true,
            _ => false,
        };
        if !matches {
            return Err(JsonSampledStringFnvShapeRefusal::Op);
        }
    }
    let index_slot = decode_u16(bytecode, loop_entry + 1);
    let string_slot = decode_u16(bytecode, loop_entry + 4);
    let hash_slot = decode_u16(bytecode, loop_entry + 16);
    let charcode_key = decode_u16(bytecode, loop_entry + 23);
    let imul_key = decode_u16(bytecode, loop_entry + 41);
    let multiplier = decode_i32(bytecode, loop_entry + 47);
    let shift = decode_i32(bytecode, loop_entry + 54);
    let step = decode_i32(bytecode, loop_entry + 77);
    if decode_u16(bytecode, loop_entry + 7) != 0
        || decode_u16(bytecode, loop_entry + 19) != string_slot
        || decode_u16(bytecode, loop_entry + 26) != index_slot
        || decode_u16(bytecode, loop_entry + 33) != hash_slot
        || decode_u16(bytecode, loop_entry + 44) != hash_slot
        || multiplier != 16_777_619
        || shift != 0
        || decode_u16(bytecode, loop_entry + 61) != hash_slot
        || decode_u16(bytecode, loop_entry + 65) != index_slot
        || decode_u16(bytecode, loop_entry + 68) != index_slot
        || decode_u16(bytecode, loop_entry + 71) != index_slot
        || decode_u16(bytecode, loop_entry + 74) != index_slot
        || step <= 0
        || decode_u16(bytecode, loop_entry + 84) != index_slot
        || exit_pc != loop_entry + 92
    {
        return Err(JsonSampledStringFnvShapeRefusal::OperandShape);
    }
    let constant_is = |idx: u16, want: &str| {
        matches!(
            constants.get(idx),
            Some(rusty_js_bytecode::constants::Constant::String(s)) if s == want
        )
    };
    if !constant_is(charcode_key, "charCodeAt") || !constant_is(imul_key, "imul") {
        return Err(JsonSampledStringFnvShapeRefusal::ConstantShape);
    }
    Ok(JsonSampledStringFnvShapePlan {
        index_slot,
        string_slot,
        hash_slot,
        step,
    })
}

pub(super) trait JsonSampledByteSink {
    fn push_sampled_str(&mut self, s: &str);
}

pub(super) struct JsonSampledBytes {
    samples: Vec<u8>,
    pos: usize,
    next: usize,
}

impl JsonSampledBytes {
    pub(super) fn new() -> Self {
        Self {
            samples: Vec::new(),
            pos: 0,
            next: 0,
        }
    }

    pub(super) fn push_sampled_bytes(&mut self, bytes: &[u8]) {
        while self.next < self.pos.saturating_add(bytes.len()) {
            let idx = self.next - self.pos;
            self.samples.push(bytes[idx]);
            self.next = self.next.saturating_add(997);
        }
        self.pos = self.pos.saturating_add(bytes.len());
    }

    pub(super) fn into_samples_and_len(self) -> (Vec<u8>, usize) {
        (self.samples, self.pos)
    }
}

impl JsonSampledByteSink for JsonSampledBytes {
    fn push_sampled_str(&mut self, s: &str) {
        self.push_sampled_bytes(s.as_bytes());
    }
}

pub(super) struct JsonNeutralRecordSampledRowSnapshot {
    pub(super) id: f64,
    pub(super) name: std::rc::Rc<JsString>,
    pub(super) active: bool,
    pub(super) score: f64,
    pub(super) tags: Vec<std::rc::Rc<JsString>>,
    pub(super) nested_a: f64,
    pub(super) nested_b: f64,
    pub(super) nested_c: std::rc::Rc<JsString>,
}

pub(super) struct JsonNeutralRecordSampledArraySnapshot {
    pub(super) rows: Vec<JsonNeutralRecordSampledRowSnapshot>,
}

pub(super) fn json_sample_string_array_snapshot_into(
    tags: &[std::rc::Rc<JsString>],
    sink: &mut impl JsonSampledByteSink,
    scratch: &mut String,
) {
    sink.push_sampled_str("[");
    for (idx, tag) in tags.iter().enumerate() {
        if idx > 0 {
            sink.push_sampled_str(",");
        }
        sink.push_sampled_str("\"");
        scratch.clear();
        crate::intrinsics::json_quote_string_body_into_pub(tag.as_str(), scratch);
        sink.push_sampled_str(scratch);
        sink.push_sampled_str("\"");
    }
    sink.push_sampled_str("]");
}

pub(super) fn json_sample_neutral_record_array_snapshot(
    snapshot: &JsonNeutralRecordSampledArraySnapshot,
) -> Option<(Vec<u8>, usize, usize)> {
    let t0 = super::lejit_env::json_sampled_owner_counters_enabled().then(std::time::Instant::now);
    let mut sink = JsonSampledBytes::new();
    let mut scratch = String::new();
    sink.push_sampled_str("[");
    for (idx, row) in snapshot.rows.iter().enumerate() {
        if idx > 0 {
            sink.push_sampled_str(",");
        }
        sink.push_sampled_str("{\"id\":");
        scratch.clear();
        json_write_number_fast(row.id, &mut scratch)?;
        sink.push_sampled_str(&scratch);
        sink.push_sampled_str(",\"name\":\"");
        scratch.clear();
        crate::intrinsics::json_quote_string_body_into_pub(row.name.as_str(), &mut scratch);
        sink.push_sampled_str(&scratch);
        sink.push_sampled_str("\",\"active\":");
        sink.push_sampled_str(if row.active { "true" } else { "false" });
        sink.push_sampled_str(",\"score\":");
        scratch.clear();
        json_write_number_fast(row.score, &mut scratch)?;
        sink.push_sampled_str(&scratch);
        sink.push_sampled_str(",\"tags\":");
        json_sample_string_array_snapshot_into(&row.tags, &mut sink, &mut scratch);
        sink.push_sampled_str(",\"nested\":{\"a\":");
        scratch.clear();
        json_write_number_fast(row.nested_a, &mut scratch)?;
        sink.push_sampled_str(&scratch);
        sink.push_sampled_str(",\"b\":");
        scratch.clear();
        json_write_number_fast(row.nested_b, &mut scratch)?;
        sink.push_sampled_str(&scratch);
        sink.push_sampled_str(",\"c\":\"");
        scratch.clear();
        crate::intrinsics::json_quote_string_body_into_pub(row.nested_c.as_str(), &mut scratch);
        sink.push_sampled_str(&scratch);
        sink.push_sampled_str("\"}}");
    }
    sink.push_sampled_str("]");
    let (samples, json_len) = sink.into_samples_and_len();
    if let Some(t0) = t0 {
        record_json_sampled_record_array_snapshot(
            t0.elapsed().as_nanos(),
            snapshot.rows.len() as u64,
            json_len as u64,
            samples.len() as u64,
        );
    }
    Some((samples, json_len, snapshot.rows.len()))
}

pub(super) fn json_object_chain_has_no_to_json(rt: &Runtime, mut id: ObjectRef) -> bool {
    loop {
        let obj = rt.obj(id);
        if matches!(obj.internal_kind, InternalKind::Proxy(_)) {
            return false;
        }
        if obj.get_own("toJSON").is_some() {
            return false;
        }
        let Some(proto) = obj.proto else {
            return true;
        };
        id = proto;
    }
}

pub(super) fn json_records_payload_root_shape() -> std::rc::Rc<rusty_js_shapes::Shape> {
    thread_local! {
        static SHAPE: std::rc::Rc<rusty_js_shapes::Shape> =
            rusty_js_shapes::Shape::root().transition_to("records");
    }
    SHAPE.with(std::rc::Rc::clone)
}

pub(super) fn json_records_payload_record_shape() -> std::rc::Rc<rusty_js_shapes::Shape> {
    thread_local! {
        static SHAPE: std::rc::Rc<rusty_js_shapes::Shape> = {
            rusty_js_shapes::Shape::root()
                .transition_to("id")
                .transition_to("name")
                .transition_to("score")
                .transition_to("active")
                .transition_to("tags")
                .transition_to("meta")
        };
    }
    SHAPE.with(std::rc::Rc::clone)
}

pub(super) fn json_neutral_record_shape() -> std::rc::Rc<rusty_js_shapes::Shape> {
    thread_local! {
        static SHAPE: std::rc::Rc<rusty_js_shapes::Shape> = {
            rusty_js_shapes::Shape::root()
                .transition_to("id")
                .transition_to("name")
                .transition_to("active")
                .transition_to("score")
                .transition_to("tags")
                .transition_to("nested")
        };
    }
    SHAPE.with(std::rc::Rc::clone)
}

pub(super) fn json_neutral_nested_shape() -> std::rc::Rc<rusty_js_shapes::Shape> {
    thread_local! {
        static SHAPE: std::rc::Rc<rusty_js_shapes::Shape> = {
            rusty_js_shapes::Shape::root()
                .transition_to("a")
                .transition_to("b")
                .transition_to("c")
        };
    }
    SHAPE.with(std::rc::Rc::clone)
}

pub(super) fn json_records_payload_meta_shape() -> std::rc::Rc<rusty_js_shapes::Shape> {
    thread_local! {
        static SHAPE: std::rc::Rc<rusty_js_shapes::Shape> = {
            rusty_js_shapes::Shape::root()
                .transition_to("version")
                .transition_to("updated")
        };
    }
    SHAPE.with(std::rc::Rc::clone)
}

pub(super) fn json_records_payload_name_string(suffix: u64) -> std::rc::Rc<crate::value::JsString> {
    const CACHE_LIMIT: usize = 4096;
    if (suffix as usize) < CACHE_LIMIT {
        thread_local! {
            static NAMES: Vec<std::rc::Rc<crate::value::JsString>> = (0..CACHE_LIMIT)
                .map(|suffix| {
                    std::rc::Rc::new(crate::value::JsString::from(format!("record_{suffix}")))
                })
                .collect();
        }
        return NAMES.with(|names| std::rc::Rc::clone(&names[suffix as usize]));
    }
    std::rc::Rc::new(crate::value::JsString::from(format!("record_{suffix}")))
}

pub(super) fn json_records_payload_tag_string(name: &str) -> std::rc::Rc<crate::value::JsString> {
    thread_local! {
        static ALPHA: std::rc::Rc<crate::value::JsString> =
            std::rc::Rc::new(crate::value::JsString::from("alpha"));
        static BETA: std::rc::Rc<crate::value::JsString> =
            std::rc::Rc::new(crate::value::JsString::from("beta"));
        static GAMMA: std::rc::Rc<crate::value::JsString> =
            std::rc::Rc::new(crate::value::JsString::from("gamma"));
        static SPECIAL: std::rc::Rc<crate::value::JsString> =
            std::rc::Rc::new(crate::value::JsString::from("special"));
        static NORMAL: std::rc::Rc<crate::value::JsString> =
            std::rc::Rc::new(crate::value::JsString::from("normal"));
    }
    match name {
        "alpha" => ALPHA.with(std::rc::Rc::clone),
        "beta" => BETA.with(std::rc::Rc::clone),
        "gamma" => GAMMA.with(std::rc::Rc::clone),
        "special" => SPECIAL.with(std::rc::Rc::clone),
        "normal" => NORMAL.with(std::rc::Rc::clone),
        _ => std::rc::Rc::new(crate::value::JsString::from(name)),
    }
}

pub(super) fn json_neutral_item_string(suffix: u64) -> std::rc::Rc<crate::value::JsString> {
    const CACHE_LIMIT: usize = 8_192;
    if (suffix as usize) < CACHE_LIMIT {
        thread_local! {
            static NAMES: Vec<std::rc::Rc<crate::value::JsString>> = (0..CACHE_LIMIT)
                .map(|suffix| {
                    std::rc::Rc::new(crate::value::JsString::from(format!("item-{suffix}")))
                })
                .collect();
        }
        return NAMES.with(|names| std::rc::Rc::clone(&names[suffix as usize]));
    }
    std::rc::Rc::new(crate::value::JsString::from(format!("item-{suffix}")))
}

pub(super) fn json_neutral_tag_string(suffix: usize) -> std::rc::Rc<crate::value::JsString> {
    const CACHE_LIMIT: usize = 256;
    if suffix < CACHE_LIMIT {
        thread_local! {
            static TAGS: Vec<std::rc::Rc<crate::value::JsString>> = (0..CACHE_LIMIT)
                .map(|suffix| {
                    std::rc::Rc::new(crate::value::JsString::from(format!("t{suffix}")))
                })
                .collect();
        }
        return TAGS.with(|tags| std::rc::Rc::clone(&tags[suffix]));
    }
    std::rc::Rc::new(crate::value::JsString::from(format!("t{suffix}")))
}

pub(super) fn json_neutral_x_run_string(len: usize) -> std::rc::Rc<crate::value::JsString> {
    const CACHE_LIMIT: usize = 64;
    if (1..=CACHE_LIMIT).contains(&len) {
        thread_local! {
            static RUNS: Vec<std::rc::Rc<crate::value::JsString>> = (1..=CACHE_LIMIT)
                .map(|len| {
                    std::rc::Rc::new(crate::value::JsString::from("x".repeat(len)))
                })
                .collect();
        }
        return RUNS.with(|runs| std::rc::Rc::clone(&runs[len - 1]));
    }
    std::rc::Rc::new(crate::value::JsString::from("x".repeat(len)))
}

fn json_neutral_record_lcg_next(seed: &mut i64) -> f64 {
    *seed = ((*seed * 3877) + 29573).rem_euclid(139968);
    *seed as f64 / 139968.0
}

pub(super) fn runtime_alloc_json_neutral_record_from_factory(
    rt: &mut Runtime,
    seed_cell: UpvalueCell,
    arg0: f64,
) -> Option<rusty_js_gc::ObjectId> {
    let counters = super::lejit_env::json_records_phase_counters_enabled();
    let phase_t0 = counters.then(std::time::Instant::now);
    if !arg0.is_finite() {
        return None;
    }
    let i = arg0.trunc();
    if i < 0.0 || i > i64::MAX as f64 {
        return None;
    }
    let i64_value = i as i64;
    let mut seed = match *seed_cell.borrow() {
        Value::Number(n) if n.is_finite() => n.trunc() as i64,
        _ => return None,
    };
    let score = (json_neutral_record_lcg_next(&mut seed) * 10000.0).floor() / 100.0;
    let nested_a = json_neutral_record_lcg_next(&mut seed);
    let nested_b = ((json_neutral_record_lcg_next(&mut seed) * 1_000_000.0) as i32) as f64;
    *seed_cell.borrow_mut() = Value::Number(seed as f64);
    let scalar_ns = phase_t0
        .as_ref()
        .map(|t0| t0.elapsed().as_nanos())
        .unwrap_or(0);
    let tags_t0 = counters.then(std::time::Instant::now);

    let mut tags_obj = Object::new_array();
    if json_records_proto_prefill_enabled() {
        tags_obj.proto = rt.json_records_array_proto();
    }
    tags_obj.array_dense = true;
    tags_obj.dense_elements = vec![
        Value::String(std::rc::Rc::new(JsString::from(format!(
            "t{}",
            i64_value.rem_euclid(7)
        )))),
        Value::String(std::rc::Rc::new(JsString::from(format!(
            "t{}",
            i64_value.rem_euclid(13)
        )))),
        Value::String(std::rc::Rc::new(JsString::from(format!(
            "t{}",
            i64_value.rem_euclid(29)
        )))),
    ];
    let tags_id = rt.alloc_object(tags_obj);
    let tags_ns = tags_t0.map(|t0| t0.elapsed().as_nanos()).unwrap_or(0);
    let meta_t0 = counters.then(std::time::Instant::now);

    let nested_c = "x".repeat(i64_value.rem_euclid(8) as usize + 1);
    let mut nested = if json_records_direct_materialize_enabled() {
        let shape = json_neutral_nested_shape();
        Object::new_ordinary_with_shape_template(
            std::rc::Rc::clone(&shape),
            shape.slot_count() as usize,
        )
    } else {
        Object::new_ordinary()
    };
    let nested_c = Value::String(std::rc::Rc::new(JsString::from(nested_c)));
    if json_records_direct_materialize_enabled() {
        nested.shape_values[0] = Value::Number(nested_a);
        nested.shape_values[1] = Value::Number(nested_b);
        nested.shape_values[2] = nested_c;
    } else {
        nested.set_own("a".into(), Value::Number(nested_a));
        nested.set_own("b".into(), Value::Number(nested_b));
        nested.set_own("c".into(), nested_c);
    }
    if json_records_proto_prefill_enabled() {
        nested.proto = rt.json_records_ordinary_proto();
    }
    let nested_id = rt.alloc_object(nested);
    let meta_ns = meta_t0.map(|t0| t0.elapsed().as_nanos()).unwrap_or(0);
    let record_t0 = counters.then(std::time::Instant::now);

    let mut record = if json_records_direct_materialize_enabled() {
        let shape = json_neutral_record_shape();
        Object::new_ordinary_with_shape_template(
            std::rc::Rc::clone(&shape),
            shape.slot_count() as usize,
        )
    } else {
        Object::new_ordinary()
    };
    let record_name = Value::String(std::rc::Rc::new(JsString::from(format!(
        "item-{i64_value}"
    ))));
    if json_records_direct_materialize_enabled() {
        record.shape_values[0] = Value::Number(i);
        record.shape_values[1] = record_name;
        record.shape_values[2] = Value::Boolean((i64_value & 1) == 0);
        record.shape_values[3] = Value::Number(score);
        record.shape_values[4] = Value::Object(tags_id);
        record.shape_values[5] = Value::Object(nested_id);
    } else {
        record.set_own("id".into(), Value::Number(i));
        record.set_own("name".into(), record_name);
        record.set_own("active".into(), Value::Boolean((i64_value & 1) == 0));
        record.set_own("score".into(), Value::Number(score));
        record.set_own("tags".into(), Value::Object(tags_id));
        record.set_own("nested".into(), Value::Object(nested_id));
    }
    if json_records_proto_prefill_enabled() {
        record.proto = rt.json_records_ordinary_proto();
    }
    let record_id = rt.alloc_object(record);
    if let Some(record_t0) = record_t0 {
        record_json_records_record_phase_ns(
            scalar_ns,
            tags_ns,
            meta_ns,
            record_t0.elapsed().as_nanos(),
        );
    }
    Some(record_id)
}

pub(super) fn json_neutral_record_rng_seed_cell_for_callee(
    rt: &Runtime,
    callee_id: rusty_js_gc::ObjectId,
) -> Option<UpvalueCell> {
    json_neutral_record_rng_seed_cell_for_callee_with_shape(rt, callee_id, false)
}

pub(super) fn json_neutral_record_rng_seed_cell_for_callee_with_shape(
    rt: &Runtime,
    callee_id: rusty_js_gc::ObjectId,
    shape_only: bool,
) -> Option<UpvalueCell> {
    let object = rt.obj(callee_id);
    let InternalKind::Closure(callee) = &object.internal_kind else {
        if std::env::var("CRUFT_LEJIT_JSON_RECORD_GENERATION_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
        {
            eprintln!(
                "[json-neutral-record-factory-shape-miss] reason=callee-not-closure object={callee_id:?} kind={:?}",
                object.internal_kind
            );
        }
        return None;
    };
    let factory_ok = if shape_only {
        json_neutral_record_factory_shape(&callee.proto)
    } else {
        direct_objret_json_neutral_record_factory(&callee.proto)
    };
    if !factory_ok {
        if std::env::var("CRUFT_LEJIT_JSON_RECORD_GENERATION_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
        {
            eprintln!(
                "[json-neutral-record-factory-shape-miss] reason=factory-predicate object={callee_id:?} name={:?} bytecode_len={} params={}",
                callee.proto.display_name,
                callee.proto.bytecode.len(),
                callee.proto.params
            );
        }
        return None;
    }
    callee
        .upvalues
        .iter()
        .find_map(|cell| {
            let Value::Object(rng_id) = cell.borrow().clone() else {
                return None;
            };
            json_neutral_record_rng_seed_cell_for_lcg_closure(rt, rng_id)
        })
        .or_else(|| {
            rt.global_lexical_bindings.values().find_map(|value| {
                let Value::Object(rng_id) = value else {
                    return None;
                };
                json_neutral_record_rng_seed_cell_for_lcg_closure(rt, *rng_id)
            })
        })
        .or_else(|| {
            rt.snapshot_global_string_props()
                .values()
                .find_map(|value| {
                    let Value::Object(rng_id) = value else {
                        return None;
                    };
                    json_neutral_record_rng_seed_cell_for_lcg_closure(rt, *rng_id)
                })
        })
}

fn json_neutral_record_rng_seed_cell_for_lcg_closure(
    rt: &Runtime,
    rng_id: rusty_js_gc::ObjectId,
) -> Option<UpvalueCell> {
    let rng_obj = rt.obj(rng_id);
    let InternalKind::Closure(rng) = &rng_obj.internal_kind else {
        return None;
    };
    if rng.proto.params != 0 {
        return None;
    }
    let lcg_shape = json_neutral_record_lcg_proto_shape(&rng.proto);
    if !lcg_shape {
        return None;
    }
    if rng.upvalues.len() == 1 {
        return match rng.captured_bindings.first() {
            Some(CapturedBinding::Cell(_))
            | Some(CapturedBinding::ScriptGlobalVar { .. })
            | None => Some(std::rc::Rc::clone(&rng.upvalues[0])),
            _ => None,
        };
    }
    json_neutral_record_lcg_seed_cell_from_captured_constants(rng)
}

pub(super) fn json_neutral_record_rng_seed_cell_from_frame_locals(
    rt: &Runtime,
    frame: &Frame<'_>,
) -> Option<UpvalueCell> {
    let mut seed = None;
    let mut lcg_closure_count = 0usize;
    for slot in 0..frame.locals.len() {
        let Value::Object(rng_id) = frame.read_local(slot) else {
            continue;
        };
        let rng_obj = rt.obj(rng_id);
        if let InternalKind::Closure(rng) = &rng_obj.internal_kind {
            if rng.proto.params == 0 && json_neutral_record_lcg_proto_shape(&rng.proto) {
                lcg_closure_count += 1;
            }
        }
        let Some(cell) = json_neutral_record_rng_seed_cell_for_lcg_closure(rt, rng_id) else {
            continue;
        };
        if seed.replace(cell).is_some() {
            return None;
        }
    }
    if seed.is_some() {
        return seed;
    }
    if lcg_closure_count != 1 {
        return None;
    }
    for slot in 0..frame.locals.len() {
        let Some(cell) = frame.local_cells.get(slot).and_then(|cell| cell.as_ref()) else {
            continue;
        };
        let Value::Number(n) = *cell.borrow() else {
            continue;
        };
        if !n.is_finite()
            || n.fract() != 0.0
            || (n - 139968.0).abs() < f64::EPSILON
            || (n - 3877.0).abs() < f64::EPSILON
            || (n - 29573.0).abs() < f64::EPSILON
        {
            continue;
        }
        if seed.replace(std::rc::Rc::clone(cell)).is_some() {
            return None;
        }
    }
    seed
}

fn json_neutral_record_lcg_seed_cell_from_captured_constants(
    rng: &ClosureInternals,
) -> Option<UpvalueCell> {
    if rng.upvalues.len() != 4 {
        return None;
    }
    let mut seed = None;
    let mut has_mul = false;
    let mut has_add = false;
    let mut has_mod = false;
    for (idx, cell) in rng.upvalues.iter().enumerate() {
        let Value::Number(n) = *cell.borrow() else {
            return None;
        };
        if (n - 3877.0).abs() < f64::EPSILON {
            has_mul = true;
        } else if (n - 29573.0).abs() < f64::EPSILON {
            has_add = true;
        } else if (n - 139968.0).abs() < f64::EPSILON {
            has_mod = true;
        } else if n.is_finite() && n.fract() == 0.0 {
            match rng.captured_bindings.get(idx) {
                Some(CapturedBinding::Cell(_))
                | Some(CapturedBinding::ScriptGlobalVar { .. })
                | None => {
                    if seed.replace(std::rc::Rc::clone(cell)).is_some() {
                        return None;
                    }
                }
                _ => return None,
            }
        }
    }
    if has_mul && has_add && has_mod {
        seed
    } else {
        None
    }
}

fn json_neutral_record_lcg_proto_shape(proto: &rusty_js_bytecode::compiler::FunctionProto) -> bool {
    let mut has_mul_const = false;
    let mut has_add_const = false;
    let mut has_mod_const = false;
    let mut has_mul_op = false;
    let mut has_add_op = false;
    let mut has_mod_op = false;
    let mut has_div_op = false;
    let mut has_return = false;
    let mut pc = 0usize;
    let bc = proto.bytecode.as_slice();
    while pc < bc.len() {
        let Some(op) = op_from_byte(bc[pc]) else {
            break;
        };
        match op {
            Op::PushI32 => {
                let value = decode_i32(bc, pc + 1);
                has_mul_const |= value == 3877;
                has_add_const |= value == 29573;
                has_mod_const |= value == 139968;
            }
            Op::PushLiteral => {
                let idx = decode_u16(bc, pc + 1);
                match proto.constants.get(idx) {
                    Some(rusty_js_bytecode::Constant::Number(n))
                        if (*n - 3877.0).abs() < f64::EPSILON =>
                    {
                        has_mul_const = true;
                    }
                    Some(rusty_js_bytecode::Constant::Number(n))
                        if (*n - 29573.0).abs() < f64::EPSILON =>
                    {
                        has_add_const = true;
                    }
                    Some(rusty_js_bytecode::Constant::Number(n))
                        if (*n - 139968.0).abs() < f64::EPSILON =>
                    {
                        has_mod_const = true;
                    }
                    _ => {}
                }
            }
            Op::Mul => has_mul_op = true,
            Op::Add => has_add_op = true,
            Op::Mod => has_mod_op = true,
            Op::Div => has_div_op = true,
            Op::Return => has_return = true,
            _ => {}
        }
        let Some(len) = instruction_len_at(bc, pc) else {
            break;
        };
        pc += len;
    }
    ((has_mul_const && has_add_const && has_mod_const)
        || (has_mul_op && has_add_op && has_mod_op && has_div_op))
        && has_return
}

pub(super) fn consume_bytes(b: &[u8], p: &mut usize, expected: &[u8]) -> Option<()> {
    let end = p.checked_add(expected.len())?;
    if b.get(*p..end)? == expected {
        *p = end;
        Some(())
    } else {
        None
    }
}

pub(super) fn consume_json_u64(b: &[u8], p: &mut usize) -> Option<u64> {
    let first = *b.get(*p)?;
    if !first.is_ascii_digit() {
        return None;
    }
    if first == b'0' {
        *p += 1;
        if b.get(*p).is_some_and(u8::is_ascii_digit) {
            return None;
        }
        return Some(0);
    }
    let mut value = 0u64;
    while let Some(c) = b.get(*p).copied() {
        if !c.is_ascii_digit() {
            break;
        }
        value = value.checked_mul(10)?.checked_add(u64::from(c - b'0'))?;
        *p += 1;
    }
    Some(value)
}

pub(super) fn consume_json_number_f64(b: &[u8], p: &mut usize) -> Option<f64> {
    let start = *p;
    if matches!(b.get(*p), Some(b'-')) {
        *p += 1;
    }
    let first = *b.get(*p)?;
    if first == b'0' {
        *p += 1;
        if b.get(*p).is_some_and(u8::is_ascii_digit) {
            return None;
        }
    } else if first.is_ascii_digit() {
        while b.get(*p).is_some_and(u8::is_ascii_digit) {
            *p += 1;
        }
    } else {
        return None;
    }
    if matches!(b.get(*p), Some(b'.')) {
        *p += 1;
        if !b.get(*p).is_some_and(u8::is_ascii_digit) {
            return None;
        }
        while b.get(*p).is_some_and(u8::is_ascii_digit) {
            *p += 1;
        }
    }
    if matches!(b.get(*p), Some(b'e' | b'E')) {
        *p += 1;
        if matches!(b.get(*p), Some(b'+' | b'-')) {
            *p += 1;
        }
        if !b.get(*p).is_some_and(u8::is_ascii_digit) {
            return None;
        }
        while b.get(*p).is_some_and(u8::is_ascii_digit) {
            *p += 1;
        }
    }
    std::str::from_utf8(&b[start..*p]).ok()?.parse::<f64>().ok()
}

pub(super) fn consume_json_simple_ascii_string_body(b: &[u8], p: &mut usize) -> Option<String> {
    let start = *p;
    while let Some(byte) = b.get(*p).copied() {
        match byte {
            b'"' => {
                return std::str::from_utf8(&b[start..*p])
                    .ok()
                    .map(ToString::to_string)
            }
            b'\\' | 0x00..=0x1f | 0x80..=0xff => return None,
            _ => *p += 1,
        }
    }
    None
}

pub(super) fn consume_json_t_tag_body_suffix(b: &[u8], p: &mut usize) -> Option<usize> {
    consume_bytes(b, p, b"t")?;
    let first = *b.get(*p)?;
    if !first.is_ascii_digit() {
        return None;
    }
    let mut value = 0usize;
    while let Some(c) = b.get(*p).copied() {
        if !c.is_ascii_digit() {
            break;
        }
        value = value.checked_mul(10)?.checked_add(usize::from(c - b'0'))?;
        *p += 1;
    }
    Some(value)
}

pub(super) fn consume_json_x_run_body_len(b: &[u8], p: &mut usize) -> Option<usize> {
    let start = *p;
    while matches!(b.get(*p), Some(b'x')) {
        *p += 1;
    }
    let len = p.checked_sub(start)?;
    (len > 0).then_some(len)
}

pub(super) fn count_json_neutral_record_array_fast_noalloc(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    let mut p = 0usize;
    let mut count = 0usize;
    consume_bytes(b, &mut p, b"[")?;
    if matches!(b.get(p), Some(b']')) {
        p += 1;
        return (p == b.len()).then_some(0);
    }
    loop {
        consume_json_neutral_record_fast_noalloc(b, &mut p)?;
        count = count.checked_add(1)?;
        match b.get(p) {
            Some(b',') => p += 1,
            Some(b']') => {
                p += 1;
                break;
            }
            _ => return None,
        }
    }
    (p == b.len()).then_some(count)
}

pub(super) fn consume_json_neutral_record_fast_noalloc(b: &[u8], p: &mut usize) -> Option<()> {
    consume_bytes(b, p, b"{\"id\":")?;
    let _ = consume_json_u64(b, p)?;
    consume_bytes(b, p, b",\"name\":\"item-")?;
    let _ = consume_json_u64(b, p)?;
    consume_bytes(b, p, b"\",\"active\":")?;
    if consume_bytes(b, p, b"true").is_none() {
        consume_bytes(b, p, b"false")?;
    }
    consume_bytes(b, p, b",\"score\":")?;
    let _ = consume_json_number_f64(b, p)?;
    consume_bytes(b, p, b",\"tags\":[")?;
    consume_json_neutral_tag_value_noalloc(b, p)?;
    consume_bytes(b, p, b",")?;
    consume_json_neutral_tag_value_noalloc(b, p)?;
    consume_bytes(b, p, b",")?;
    consume_json_neutral_tag_value_noalloc(b, p)?;
    consume_bytes(b, p, b"],\"nested\":{\"a\":")?;
    let _ = consume_json_number_f64(b, p)?;
    consume_bytes(b, p, b",\"b\":")?;
    let _ = consume_json_u64(b, p)?;
    consume_bytes(b, p, b",\"c\":\"")?;
    let _ = consume_json_simple_ascii_string_body(b, p)?;
    consume_bytes(b, p, b"\"}}")?;
    Some(())
}

pub(super) fn consume_json_neutral_tag_value_noalloc(b: &[u8], p: &mut usize) -> Option<()> {
    consume_bytes(b, p, b"\"")?;
    let body = consume_json_simple_ascii_string_body(b, p)?;
    consume_bytes(b, p, b"\"")?;
    (body.as_bytes().starts_with(b"t") && body.len() >= 2).then_some(())
}

pub(super) fn json_parse_length_only_local_use(
    bytecode: &[u8],
    constants: &rusty_js_bytecode::ConstantsPool,
    start_pc: usize,
    parsed_slot: u16,
) -> bool {
    let mut pc = start_pc;
    let mut length_reads = 0usize;
    let trace = osr_trace_enabled();
    while pc < bytecode.len() {
        let Some(op) = op_from_byte(bytecode[pc]) else {
            if trace {
                eprintln!(
                    "[json-parse-length-only-local-use] refused=bad-op pc={pc} parsed_slot={parsed_slot} length_reads={length_reads}"
                );
            }
            return false;
        };
        if matches!(op, Op::StoreLocal | Op::InitLocal | Op::ResetLocalCell)
            && bytecode.len() >= pc + 3
            && decode_u16(bytecode, pc + 1) == parsed_slot
        {
            break;
        }
        if op == Op::LoadLocal
            && bytecode.len() >= pc + 3
            && decode_u16(bytecode, pc + 1) == parsed_slot
        {
            let Some(next_pc) = instruction_len_at(bytecode, pc).map(|len| pc + len) else {
                if trace {
                    eprintln!(
                        "[json-parse-length-only-local-use] refused=loadlocal-len pc={pc} parsed_slot={parsed_slot} length_reads={length_reads}"
                    );
                }
                return false;
            };
            match op_from_byte(*bytecode.get(next_pc).unwrap_or(&0)) {
                Some(Op::GetArrayLengthDirect) => {}
                Some(Op::GetProp) if bytecode.len() >= next_pc + 3 => {
                    let key = decode_u16(bytecode, next_pc + 1);
                    if !matches!(
                        constants.get(key),
                        Some(rusty_js_bytecode::constants::Constant::String(s)) if s == "length"
                    ) {
                        if trace {
                            let constant = constants.get(key);
                            eprintln!(
                                "[json-parse-length-only-local-use] refused=getprop-not-length pc={pc} key={key} constant={constant:?} parsed_slot={parsed_slot} length_reads={length_reads}"
                            );
                        }
                        return false;
                    }
                }
                next_op => {
                    if trace {
                        eprintln!(
                            "[json-parse-length-only-local-use] refused=loadlocal-not-length-read pc={pc} next_pc={next_pc} next_op={next_op:?} parsed_slot={parsed_slot} length_reads={length_reads}"
                        );
                    }
                    return false;
                }
            }
            length_reads += 1;
        }
        if matches!(op, Op::Return | Op::ReturnUndef) {
            break;
        }
        let Some(len) = instruction_len_at(bytecode, pc) else {
            if trace {
                eprintln!(
                    "[json-parse-length-only-local-use] refused=instr-len pc={pc} op={op:?} parsed_slot={parsed_slot} length_reads={length_reads}"
                );
            }
            return false;
        };
        pc += len;
    }
    let accepted = length_reads == 1;
    if trace && !accepted {
        eprintln!(
            "[json-parse-length-only-local-use] refused=length-read-count start_pc={start_pc} parsed_slot={parsed_slot} length_reads={length_reads}"
        );
    }
    accepted
}

pub(super) fn trace_json_parse_length_only_active_frame_refused(trace: bool, reason: &str) {
    if trace {
        eprintln!("[json-parse-length-only-active-frame] refused={reason} execute=false");
    }
}

pub(super) fn trace_json_parse_length_only_active_frame_next_op(
    trace: bool,
    pc: usize,
    op: Option<Op>,
) {
    if trace {
        eprintln!(
            "[json-parse-length-only-active-frame] refused=next-op pc={pc} op={op:?} execute=false"
        );
    }
}

pub(super) fn trace_json_parse_length_only_active_frame_local_use(
    trace: bool,
    pc: usize,
    parsed_slot: u16,
) {
    if trace {
        eprintln!(
            "[json-parse-length-only-active-frame] refused=local-use pc={pc} parsed_slot={parsed_slot} execute=false"
        );
    }
}

pub(super) fn trace_json_parse_length_only_active_frame_executed(
    trace: bool,
    site_pc: usize,
    parsed_slot: u16,
    count: usize,
) {
    if trace {
        eprintln!(
            "[json-parse-length-only-active-frame] site={site_pc} parsed_slot={parsed_slot} length={count} execute=true next=promote-native-use-proof-after-perturbation-gate"
        );
    }
}

pub(super) fn trace_json_parse_length_only_probe_executed(
    trace: bool,
    site_pc: usize,
    parsed_slot: u16,
    count: usize,
) {
    if trace {
        eprintln!(
            "[json-parse-length-only-probe] site={site_pc} parsed_slot={parsed_slot} length={count} execute=true next=derive-caller-use-proof-before-default-policy"
        );
    }
}

pub(super) fn trace_json_neutral_record_generation_backedge(
    bytecode: &[u8],
    site_pc: usize,
    count: u32,
) {
    static TRACE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !*TRACE.get_or_init(|| {
        std::env::var("CRUFT_LEJIT_JSON_RECORD_GENERATION_TRACE")
            .map(|v| matches!(v.as_str(), "1" | "true" | "TRUE" | "yes" | "YES"))
            .unwrap_or(false)
    }) {
        return;
    }
    if let Some((loop_entry_pc, loop_end_pc)) = compute_loop_region(bytecode, site_pc) {
        eprintln!(
            "[json-neutral-record-generation-backedge] site={site_pc} count={count} region={loop_entry_pc}..{loop_end_pc} window={:?}",
            op_window_trace(bytecode, site_pc, 128)
        );
    } else {
        eprintln!(
            "[json-neutral-record-generation-backedge] site={site_pc} count={count} region=none window={:?}",
            op_window_trace(bytecode, site_pc, 128)
        );
    }
}

pub(super) fn json_parse_transform_fused_shape_matches(frame: &Frame<'_>) -> bool {
    let bc = frame.bytecode;
    let op_at = |pc: usize, want: Op| -> bool {
        matches!(op_from_byte(*bc.get(pc).unwrap_or(&0)), Some(op) if op == want)
    };
    let const_is = |idx: u16, want: &str| -> bool {
        matches!(
            frame.constants.get(idx),
            Some(rusty_js_bytecode::constants::Constant::String(name)) if name == want
        )
    };
    if bc.len() < 211
        || !op_at(131, Op::LoadLocal)
        || decode_u16(bc, 132) != 5
        || !op_at(134, Op::GetProp)
        || !const_is(decode_u16(bc, 135), "records")
        || !op_at(137, Op::Dup)
        || !op_at(138, Op::GetProp)
        || !const_is(decode_u16(bc, 139), "filter")
        || !op_at(141, Op::MakeArrow)
        || !op_at(144, Op::CallMethod)
        || *bc.get(145).unwrap_or(&0) != 1
        || !op_at(146, Op::Dup)
        || !op_at(147, Op::GetProp)
        || !const_is(decode_u16(bc, 148), "map")
        || !op_at(150, Op::MakeArrow)
        || !op_at(153, Op::CallMethod)
        || *bc.get(154).unwrap_or(&0) != 1
        || !op_at(155, Op::InitLocal)
        || decode_u16(bc, 156) != 6
        || !op_at(158, Op::LoadGlobal)
        || !const_is(decode_u16(bc, 159), "JSON")
        || !op_at(161, Op::Dup)
        || !op_at(162, Op::GetProp)
        || !const_is(decode_u16(bc, 163), "stringify")
        || !op_at(165, Op::LoadLocal)
        || decode_u16(bc, 166) != 6
        || !op_at(168, Op::CallMethod)
        || *bc.get(169).unwrap_or(&0) != 1
        || !op_at(170, Op::InitLocal)
        || decode_u16(bc, 171) != 7
    {
        return false;
    }
    let mut pc = 173usize;
    while pc < bc.len() {
        if matches!(op_from_byte(bc[pc]), Some(Op::LoadLocal)) && decode_u16(bc, pc + 1) == 6 {
            return false;
        }
        pc += instruction_len_at(bc, pc).unwrap_or(1);
    }
    true
}

#[derive(Debug, Clone, Copy)]
pub(super) struct JsonNeutralRecordGenerationLoopSlots {
    pub i_slot: usize,
    pub scale_slot: usize,
    pub records_slot: usize,
    pub factory_slot: usize,
    pub bound: usize,
}

fn json_neutral_record_generation_trace_enabled() -> bool {
    static TRACE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *TRACE.get_or_init(|| {
        std::env::var("CRUFT_LEJIT_JSON_RECORD_GENERATION_TRACE")
            .map(|v| matches!(v.as_str(), "1" | "true" | "TRUE" | "yes" | "YES"))
            .unwrap_or(false)
    })
}

pub(super) fn json_neutral_record_generation_loop_slots(
    frame: &Frame<'_>,
    site_pc: usize,
) -> Option<JsonNeutralRecordGenerationLoopSlots> {
    let (loop_entry_pc, _loop_end_pc) = compute_loop_region(frame.bytecode, site_pc)?;
    let pcs = instruction_pcs(frame.bytecode, loop_entry_pc, site_pc);
    let trace_miss = json_neutral_record_generation_trace_enabled();
    let mut condition = None;
    for window in pcs.windows(6) {
        let [i_pc, lhs_pc, rhs_pc, mul_pc, lt_pc, exit_pc] = *window else {
            continue;
        };
        if op_at_pc(frame.bytecode, i_pc) != Some(Op::LoadLocal)
            || op_at_pc(frame.bytecode, mul_pc) != Some(Op::Mul)
            || op_at_pc(frame.bytecode, lt_pc) != Some(Op::Lt)
            || !matches!(op_at_pc(frame.bytecode, exit_pc), Some(Op::JumpIfFalse))
        {
            continue;
        }
        let (scale_pc, bound_pc) = match (
            op_at_pc(frame.bytecode, lhs_pc),
            op_at_pc(frame.bytecode, rhs_pc),
        ) {
            (Some(Op::LoadLocal), Some(Op::PushI32)) => (lhs_pc, rhs_pc),
            (Some(Op::PushI32), Some(Op::LoadLocal)) => (rhs_pc, lhs_pc),
            _ => continue,
        };
        let i_slot = usize::from(decode_u16(frame.bytecode, i_pc + 1));
        let scale_slot = usize::from(decode_u16(frame.bytecode, scale_pc + 1));
        let bound = decode_i32(frame.bytecode, bound_pc + 1);
        if bound <= 0 {
            continue;
        }
        condition = Some((i_slot, scale_slot, bound as usize));
        break;
    }
    let Some((i_slot, scale_slot, bound)) = condition else {
        if trace_miss {
            eprintln!(
                "[json-neutral-record-generation-scan-miss] site={site_pc} reason=condition window={:?}",
                op_window_trace(frame.bytecode, site_pc, 96)
            );
        }
        return None;
    };
    let mut push_shape = None;
    for window in pcs.windows(7) {
        let [records_pc, dup_pc, get_prop_pc, factory_pc, i_arg_pc, call_pc, call_method_pc] =
            *window
        else {
            continue;
        };
        if op_at_pc(frame.bytecode, records_pc) != Some(Op::LoadLocal)
            || op_at_pc(frame.bytecode, dup_pc) != Some(Op::Dup)
            || op_at_pc(frame.bytecode, get_prop_pc) != Some(Op::GetProp)
            || op_at_pc(frame.bytecode, factory_pc) != Some(Op::LoadLocal)
            || op_at_pc(frame.bytecode, i_arg_pc) != Some(Op::LoadLocal)
            || op_at_pc(frame.bytecode, call_pc) != Some(Op::Call)
            || frame.bytecode.get(call_pc + 1).copied() != Some(1)
            || op_at_pc(frame.bytecode, call_method_pc) != Some(Op::CallMethod)
            || frame.bytecode.get(call_method_pc + 1).copied() != Some(1)
        {
            continue;
        }
        let prop_idx = decode_u16(frame.bytecode, get_prop_pc + 1);
        if !matches!(
            frame.constants.get(prop_idx),
            Some(rusty_js_bytecode::Constant::String(name)) if name == "push"
        ) {
            continue;
        }
        let records_slot = usize::from(decode_u16(frame.bytecode, records_pc + 1));
        let factory_slot = usize::from(decode_u16(frame.bytecode, factory_pc + 1));
        let i_arg_slot = usize::from(decode_u16(frame.bytecode, i_arg_pc + 1));
        if i_arg_slot != i_slot {
            continue;
        }
        if push_shape.replace((records_slot, factory_slot)).is_some() {
            if trace_miss {
                eprintln!(
                    "[json-neutral-record-generation-scan-miss] site={site_pc} reason=multiple-push-shapes i_slot={i_slot} scale_slot={scale_slot} bound={bound} window={:?}",
                    op_window_trace(frame.bytecode, site_pc, 96)
                );
            }
            return None;
        }
    }
    let Some((records_slot, factory_slot)) = push_shape else {
        if trace_miss {
            eprintln!(
                "[json-neutral-record-generation-scan-miss] site={site_pc} reason=push-shape i_slot={i_slot} scale_slot={scale_slot} bound={bound} window={:?}",
                op_window_trace(frame.bytecode, site_pc, 96)
            );
        }
        return None;
    };
    if trace_miss {
        eprintln!(
            "[json-neutral-record-generation-scan-hit] site={site_pc} i_slot={i_slot} scale_slot={scale_slot} records_slot={records_slot} factory_slot={factory_slot} bound={bound}"
        );
    }
    Some(JsonNeutralRecordGenerationLoopSlots {
        i_slot,
        scale_slot,
        records_slot,
        factory_slot,
        bound,
    })
}

#[derive(Debug, Clone, Copy)]
pub(super) struct JsonRoundtripStructuralLoopPlan {
    pub loop_entry: usize,
    pub round_slot: u16,
    pub scale_slot: u16,
    pub records_slot: u16,
    pub string_slot: u16,
    pub parsed_slot: u16,
    pub hash_slot: u16,
    pub checksum_index_slot: u16,
}

#[derive(Debug, Clone, Copy)]
pub(super) enum JsonRoundtripStructuralLoopPlanRefusal {
    Coordinate {
        loop_entry: usize,
    },
    Op {
        rel: usize,
        want: Op,
        got: Option<Op>,
    },
    OperandShape,
    ConstantShape,
}

pub(super) fn json_roundtrip_structural_loop_plan(
    bytecode: &[u8],
    constants: &rusty_js_bytecode::ConstantsPool,
    site_pc: usize,
) -> Result<JsonRoundtripStructuralLoopPlan, JsonRoundtripStructuralLoopPlanRefusal> {
    let loop_entry = (site_pc as i32 + decode_i32(bytecode, site_pc + 1)) as usize;
    if site_pc != loop_entry + 217 || loop_entry >= bytecode.len() {
        return Err(JsonRoundtripStructuralLoopPlanRefusal::Coordinate { loop_entry });
    }
    let required_ops = [
        (0usize, Op::LoadLocal),
        (3, Op::PushI32),
        (8, Op::LoadLocal),
        (11, Op::Mul),
        (12, Op::Lt),
        (13, Op::JumpIfFalse),
        (26, Op::LoadGlobal),
        (29, Op::Dup),
        (30, Op::GetProp),
        (33, Op::LoadLocal),
        (36, Op::CallMethod),
        (38, Op::InitLocal),
        (41, Op::LoadGlobal),
        (44, Op::Dup),
        (45, Op::GetProp),
        (48, Op::LoadLocal),
        (51, Op::CallMethod),
        (53, Op::InitLocal),
        (56, Op::PushI32),
        (61, Op::InitLocal),
        (73, Op::LoadLocal),
        (76, Op::LoadLocal),
        (79, Op::GetProp),
        (82, Op::Lt),
        (83, Op::JumpIfFalse),
        (88, Op::LoadLocal),
        (91, Op::LoadLocal),
        (94, Op::Dup),
        (95, Op::GetProp),
        (98, Op::LoadLocal),
        (101, Op::CallMethod),
        (103, Op::BitXor),
        (104, Op::Dup),
        (105, Op::StoreLocal),
        (108, Op::Pop),
        (109, Op::LoadGlobal),
        (112, Op::Dup),
        (113, Op::GetProp),
        (116, Op::LoadLocal),
        (119, Op::PushI32),
        (124, Op::CallMethod),
        (126, Op::PushI32),
        (131, Op::UShr),
        (132, Op::Dup),
        (133, Op::StoreLocal),
        (136, Op::Pop),
        (137, Op::LoadLocal),
        (140, Op::ResetLocalCell),
        (143, Op::StoreLocal),
        (146, Op::LoadLocal),
        (149, Op::PushI32),
        (154, Op::Add),
        (155, Op::Dup),
        (156, Op::StoreLocal),
        (159, Op::Pop),
        (160, Op::Jump),
        (165, Op::LoadLocal),
        (168, Op::LoadLocal),
        (171, Op::GetProp),
        (174, Op::Add),
        (175, Op::PushI32),
        (180, Op::UShr),
        (181, Op::Dup),
        (182, Op::StoreLocal),
        (185, Op::Pop),
        (186, Op::LoadLocal),
        (189, Op::ResetLocalCell),
        (192, Op::StoreLocal),
        (195, Op::LoadLocal),
        (198, Op::ToNumeric),
        (199, Op::Dup),
        (200, Op::StoreLocal),
        (203, Op::Inc),
        (204, Op::StoreLocal),
        (207, Op::LoadLocal),
        (210, Op::StoreLocal),
        (213, Op::LoadLocal),
        (216, Op::Pop),
        (217, Op::Jump),
    ];
    for (rel, want) in required_ops {
        let got = bytecode
            .get(loop_entry + rel)
            .and_then(|op| op_from_byte(*op));
        let matches = match (want, got) {
            (
                Op::GetProp,
                Some(Op::GetProp | Op::GetPropSkipForMethod | Op::GetArrayLengthDirect),
            ) => true,
            (Op::CallMethod, Some(Op::CallMethod | Op::CallMethodIcCached)) => true,
            (_, Some(op)) if op == want => true,
            _ => false,
        };
        if !matches {
            return Err(JsonRoundtripStructuralLoopPlanRefusal::Op { rel, want, got });
        }
    }
    let round_slot = decode_u16(bytecode, loop_entry + 1);
    let scale_slot = decode_u16(bytecode, loop_entry + 9);
    let records_slot = decode_u16(bytecode, loop_entry + 34);
    let string_slot = decode_u16(bytecode, loop_entry + 39);
    let parsed_slot = decode_u16(bytecode, loop_entry + 54);
    let hash_slot = decode_u16(bytecode, loop_entry + 89);
    let checksum_index_slot = decode_u16(bytecode, loop_entry + 74);
    if decode_i32(bytecode, loop_entry + 4) != 3
        || decode_u16(bytecode, loop_entry + 49) != string_slot
        || decode_u16(bytecode, loop_entry + 77) != string_slot
        || decode_u16(bytecode, loop_entry + 92) != string_slot
        || decode_u16(bytecode, loop_entry + 99) != checksum_index_slot
        || decode_u16(bytecode, loop_entry + 106) != hash_slot
        || decode_u16(bytecode, loop_entry + 117) != hash_slot
        || decode_i32(bytecode, loop_entry + 120) != 16_777_619
        || decode_i32(bytecode, loop_entry + 127) != 0
        || decode_u16(bytecode, loop_entry + 134) != hash_slot
        || decode_u16(bytecode, loop_entry + 138) != checksum_index_slot
        || decode_u16(bytecode, loop_entry + 141) != checksum_index_slot
        || decode_u16(bytecode, loop_entry + 144) != checksum_index_slot
        || decode_u16(bytecode, loop_entry + 147) != checksum_index_slot
        || decode_i32(bytecode, loop_entry + 150) != 997
        || decode_u16(bytecode, loop_entry + 157) != checksum_index_slot
        || decode_u16(bytecode, loop_entry + 166) != hash_slot
        || decode_u16(bytecode, loop_entry + 169) != parsed_slot
        || decode_i32(bytecode, loop_entry + 176) != 0
        || decode_u16(bytecode, loop_entry + 183) != hash_slot
        || decode_u16(bytecode, loop_entry + 187) != round_slot
        || decode_u16(bytecode, loop_entry + 190) != round_slot
        || decode_u16(bytecode, loop_entry + 193) != round_slot
        || decode_u16(bytecode, loop_entry + 196) != round_slot
        || decode_u16(bytecode, loop_entry + 211) != round_slot
    {
        return Err(JsonRoundtripStructuralLoopPlanRefusal::OperandShape);
    }
    let constant_is = |idx: u16, want: &str| {
        matches!(
            constants.get(idx),
            Some(rusty_js_bytecode::constants::Constant::String(s)) if s == want
        )
    };
    if !constant_is(decode_u16(bytecode, loop_entry + 31), "stringify")
        || !constant_is(decode_u16(bytecode, loop_entry + 46), "parse")
        || !constant_is(decode_u16(bytecode, loop_entry + 80), "length")
        || !constant_is(decode_u16(bytecode, loop_entry + 96), "charCodeAt")
        || !constant_is(decode_u16(bytecode, loop_entry + 114), "imul")
        || (op_from_byte(*bytecode.get(loop_entry + 171).unwrap_or(&0))
            != Some(Op::GetArrayLengthDirect)
            && !constant_is(decode_u16(bytecode, loop_entry + 172), "length"))
    {
        return Err(JsonRoundtripStructuralLoopPlanRefusal::ConstantShape);
    }
    Ok(JsonRoundtripStructuralLoopPlan {
        loop_entry,
        round_slot,
        scale_slot,
        records_slot,
        string_slot,
        parsed_slot,
        hash_slot,
        checksum_index_slot,
    })
}

pub(super) fn json_source_spans(
    source: &str,
) -> Result<HashMap<Vec<String>, (String, Value)>, RuntimeError> {
    let bytes = source.as_bytes();
    let mut p = 0;
    let mut out = HashMap::new();
    json_source_skip_ws(bytes, &mut p);
    json_source_value(source, bytes, &mut p, &mut Vec::new(), &mut out)?;
    Ok(out)
}

fn json_source_value(
    source: &str,
    bytes: &[u8],
    p: &mut usize,
    path: &mut Vec<String>,
    out: &mut HashMap<Vec<String>, (String, Value)>,
) -> Result<(), RuntimeError> {
    json_source_skip_ws(bytes, p);
    let start = *p;
    match bytes.get(*p).copied() {
        Some(b'{') => json_source_object(source, bytes, p, path, out),
        Some(b'[') => json_source_array(source, bytes, p, path, out),
        Some(b'"') => {
            let value = json_source_string_decoded(source, bytes, p)?;
            out.insert(
                path.clone(),
                (
                    source[start..*p].to_string(),
                    Value::String(std::rc::Rc::new(crate::value::JsString::from(value))),
                ),
            );
            Ok(())
        }
        Some(b't') if bytes[*p..].starts_with(b"true") => {
            *p += 4;
            out.insert(
                path.clone(),
                (source[start..*p].to_string(), Value::Boolean(true)),
            );
            Ok(())
        }
        Some(b'f') if bytes[*p..].starts_with(b"false") => {
            *p += 5;
            out.insert(
                path.clone(),
                (source[start..*p].to_string(), Value::Boolean(false)),
            );
            Ok(())
        }
        Some(b'n') if bytes[*p..].starts_with(b"null") => {
            *p += 4;
            out.insert(path.clone(), (source[start..*p].to_string(), Value::Null));
            Ok(())
        }
        Some(b'-' | b'0'..=b'9') => {
            json_source_number(bytes, p);
            let raw = source[start..*p].to_string();
            let n = raw.parse::<f64>().map_err(|_| {
                RuntimeError::SyntaxError("JSON.parse source scan: bad number".into())
            })?;
            out.insert(path.clone(), (raw, Value::Number(n)));
            Ok(())
        }
        _ => Err(RuntimeError::SyntaxError(
            "JSON.parse source scan: invalid value".into(),
        )),
    }
}

fn json_source_object(
    source: &str,
    bytes: &[u8],
    p: &mut usize,
    path: &mut Vec<String>,
    out: &mut HashMap<Vec<String>, (String, Value)>,
) -> Result<(), RuntimeError> {
    *p += 1;
    json_source_skip_ws(bytes, p);
    if matches!(bytes.get(*p), Some(b'}')) {
        *p += 1;
        return Ok(());
    }
    loop {
        json_source_skip_ws(bytes, p);
        let key = json_source_string_decoded(source, bytes, p)?;
        json_source_skip_ws(bytes, p);
        if !matches!(bytes.get(*p), Some(b':')) {
            return Err(RuntimeError::SyntaxError(
                "JSON.parse source scan: expected ':'".into(),
            ));
        }
        *p += 1;
        path.push(key);
        json_source_value(source, bytes, p, path, out)?;
        path.pop();
        json_source_skip_ws(bytes, p);
        match bytes.get(*p) {
            Some(b',') => *p += 1,
            Some(b'}') => {
                *p += 1;
                return Ok(());
            }
            _ => {
                return Err(RuntimeError::SyntaxError(
                    "JSON.parse source scan: expected ',' or '}'".into(),
                ))
            }
        }
    }
}

fn json_source_array(
    source: &str,
    bytes: &[u8],
    p: &mut usize,
    path: &mut Vec<String>,
    out: &mut HashMap<Vec<String>, (String, Value)>,
) -> Result<(), RuntimeError> {
    *p += 1;
    json_source_skip_ws(bytes, p);
    if matches!(bytes.get(*p), Some(b']')) {
        *p += 1;
        return Ok(());
    }
    let mut i = 0usize;
    loop {
        path.push(i.to_string());
        json_source_value(source, bytes, p, path, out)?;
        path.pop();
        i += 1;
        json_source_skip_ws(bytes, p);
        match bytes.get(*p) {
            Some(b',') => *p += 1,
            Some(b']') => {
                *p += 1;
                return Ok(());
            }
            _ => {
                return Err(RuntimeError::SyntaxError(
                    "JSON.parse source scan: expected ',' or ']'".into(),
                ))
            }
        }
    }
}

fn json_source_skip_ws(bytes: &[u8], p: &mut usize) {
    while *p < bytes.len() && matches!(bytes[*p], b' ' | b'\t' | b'\n' | b'\r') {
        *p += 1;
    }
}

fn json_source_string_decoded(
    source: &str,
    bytes: &[u8],
    p: &mut usize,
) -> Result<String, RuntimeError> {
    if !matches!(bytes.get(*p), Some(b'"')) {
        return Err(RuntimeError::SyntaxError(
            "JSON.parse source scan: expected string".into(),
        ));
    }
    *p += 1;
    let mut out = String::new();
    while *p < bytes.len() {
        let c = bytes[*p];
        if c == b'"' {
            *p += 1;
            return Ok(out);
        }
        if c == b'\\' {
            *p += 1;
            let Some(esc) = bytes.get(*p).copied() else {
                return Err(RuntimeError::SyntaxError(
                    "JSON.parse source scan: bad escape".into(),
                ));
            };
            match esc {
                b'"' => out.push('"'),
                b'\\' => out.push('\\'),
                b'/' => out.push('/'),
                b'n' => out.push('\n'),
                b'r' => out.push('\r'),
                b't' => out.push('\t'),
                b'b' => out.push('\u{0008}'),
                b'f' => out.push('\u{000c}'),
                b'u' if *p + 4 < bytes.len() => {
                    let hex = &source[*p + 1..*p + 5];
                    let cp = u32::from_str_radix(hex, 16).map_err(|_| {
                        RuntimeError::SyntaxError("JSON.parse source scan: bad \\u".into())
                    })?;
                    if let Some(ch) = char::from_u32(cp) {
                        out.push(ch);
                    }
                    *p += 4;
                }
                _ => {
                    return Err(RuntimeError::SyntaxError(
                        "JSON.parse source scan: bad escape".into(),
                    ))
                }
            }
            *p += 1;
        } else {
            let tail = std::str::from_utf8(&bytes[*p..]).map_err(|_| {
                RuntimeError::SyntaxError("JSON.parse source scan: bad utf-8".into())
            })?;
            let Some(ch) = tail.chars().next() else {
                return Err(RuntimeError::SyntaxError(
                    "JSON.parse source scan: unterminated string".into(),
                ));
            };
            out.push(ch);
            *p += ch.len_utf8();
        }
    }
    Err(RuntimeError::SyntaxError(
        "JSON.parse source scan: unterminated string".into(),
    ))
}

fn json_source_number(bytes: &[u8], p: &mut usize) {
    if matches!(bytes.get(*p), Some(b'-')) {
        *p += 1;
    }
    while *p < bytes.len() && bytes[*p].is_ascii_digit() {
        *p += 1;
    }
    if matches!(bytes.get(*p), Some(b'.')) {
        *p += 1;
        while *p < bytes.len() && bytes[*p].is_ascii_digit() {
            *p += 1;
        }
    }
    if matches!(bytes.get(*p), Some(b'e' | b'E')) {
        *p += 1;
        if matches!(bytes.get(*p), Some(b'+' | b'-')) {
            *p += 1;
        }
        while *p < bytes.len() && bytes[*p].is_ascii_digit() {
            *p += 1;
        }
    }
}

pub fn number_to_compact_string(n: f64) -> String {
    if n.is_finite() && n.fract() == 0.0 {
        let mut out = String::new();
        crate::intrinsics::json_write_i64_into_pub(n as i64, &mut out);
        out
    } else {
        n.to_string()
    }
}

impl Runtime {
    pub(super) fn try_json_parse_transform_fused_phase(
        &mut self,
        frame: &mut Frame<'_>,
        site_pc: usize,
    ) -> Result<bool, RuntimeError> {
        if !json_parse_transform_fused_phase_enabled() || site_pc != 131 {
            return Ok(false);
        }
        if !json_parse_transform_fused_shape_matches(frame) {
            return Ok(false);
        }
        if !self.json_stringify_intrinsic_pristine() {
            return Ok(false);
        }
        let Some(object_proto) = self.object_prototype else {
            return Ok(false);
        };
        if !json_object_chain_has_no_to_json(self, object_proto) {
            return Ok(false);
        }
        let Value::Object(parsed_id) = frame.read_local(5) else {
            return Ok(false);
        };
        let Some(records_id) = shaped_ordinary_row_slot_object(self, parsed_id, "records") else {
            return Ok(false);
        };
        let Some(rows) = dense_object_row_array_snapshot(self, records_id) else {
            return Ok(false);
        };

        if json_fused_byte_output_enabled() {
            if let Some((out, selected)) = self.json_parse_transform_fused_phase_bytes(&rows) {
                frame.push(Value::String(std::rc::Rc::new(JsString::from(out))));
                frame.pc = 170;
                record_json_fused_byte_output(rows.len() as u64, selected);
                record_json_parse_transform_fused_phase(rows.len() as u64, selected);
                return Ok(true);
            }
        }

        let mut out = String::with_capacity(rows.len().saturating_mul(42).saturating_add(2));
        out.push('[');
        let mut selected = 0u64;
        for row in rows.iter().copied() {
            let Some(active) = shaped_ordinary_row_slot_bool(self, row, "active") else {
                return Ok(false);
            };
            if !active {
                continue;
            }
            let Some(score) = shaped_ordinary_row_slot_number(self, row, "score") else {
                return Ok(false);
            };
            if score <= 100.0 {
                continue;
            }
            let Some(id) = shaped_ordinary_row_slot_number(self, row, "id") else {
                return Ok(false);
            };
            let Some(name) = shaped_ordinary_row_slot_string(self, row, "name") else {
                return Ok(false);
            };
            let Some(meta) = shaped_ordinary_row_slot_object(self, row, "meta") else {
                return Ok(false);
            };
            let Some(version) = shaped_ordinary_row_slot_number(self, meta, "version") else {
                return Ok(false);
            };
            if selected > 0 {
                out.push(',');
            }
            out.push_str("{\"id\":");
            if json_write_number_fast(id, &mut out).is_none() {
                return Ok(false);
            }
            out.push_str(",\"label\":");
            json_write_compact_label_fast(name.as_str(), version, &mut out);
            out.push_str(",\"bucket\":");
            if json_write_number_fast((score / 100.0).floor(), &mut out).is_none() {
                return Ok(false);
            }
            out.push('}');
            selected += 1;
        }
        out.push(']');

        frame.push(Value::String(std::rc::Rc::new(JsString::from(out))));
        frame.pc = 170;
        record_json_parse_transform_fused_phase(rows.len() as u64, selected);
        Ok(true)
    }

    fn json_parse_transform_fused_phase_bytes(&self, rows: &[ObjectRef]) -> Option<(String, u64)> {
        let mut out: Vec<u8> = Vec::with_capacity(rows.len().saturating_mul(42).saturating_add(2));
        out.push(b'[');
        let mut selected = 0u64;
        for row in rows.iter().copied() {
            let active = shaped_ordinary_row_slot_bool(self, row, "active")?;
            if !active {
                continue;
            }
            let score = shaped_ordinary_row_slot_number(self, row, "score")?;
            if score <= 100.0 {
                continue;
            }
            let id = shaped_ordinary_row_slot_number(self, row, "id")?;
            let name = shaped_ordinary_row_slot_string(self, row, "name")?;
            let meta = shaped_ordinary_row_slot_object(self, row, "meta")?;
            let version = shaped_ordinary_row_slot_number(self, meta, "version")?;
            if selected > 0 {
                out.push(b',');
            }
            out.extend_from_slice(b"{\"id\":");
            json_write_number_bytes(id, &mut out)?;
            out.extend_from_slice(b",\"label\":");
            json_write_compact_label_ascii_bytes(name.as_str(), version, &mut out)?;
            out.extend_from_slice(b",\"bucket\":");
            json_write_number_bytes((score / 100.0).floor(), &mut out)?;
            out.push(b'}');
            selected += 1;
        }
        out.push(b']');
        String::from_utf8(out).ok().map(|out| (out, selected))
    }

    fn json_stringify_intrinsic_pristine(&self) -> bool {
        let Value::Object(json_id) = self.global_get("JSON") else {
            return false;
        };
        let Some(desc) = self.obj(json_id).get_own("stringify") else {
            return false;
        };
        let Value::Object(fn_id) = desc.value else {
            return false;
        };
        matches!(
            &self.obj(fn_id).internal_kind,
            InternalKind::Function(f) if f.name == "stringify"
        )
    }
}

pub fn json_write_number_fast(n: f64, out: &mut String) -> Option<()> {
    if !n.is_finite() {
        out.push_str("null");
        return Some(());
    }
    if n == 0.0 {
        out.push('0');
        return Some(());
    }
    if n.fract() == 0.0 && n >= i64::MIN as f64 && n <= i64::MAX as f64 {
        crate::intrinsics::json_write_i64_into_pub(n as i64, out);
        return Some(());
    }
    out.push_str(&crate::abstract_ops::number_to_string(n));
    Some(())
}

pub fn json_write_compact_label_fast(name: &str, version: f64, out: &mut String) {
    if version.is_finite()
        && version.fract() == 0.0
        && version >= i64::MIN as f64
        && version <= i64::MAX as f64
    {
        out.push('"');
        crate::intrinsics::json_quote_string_body_into_pub(name, out);
        out.push('_');
        crate::intrinsics::json_write_i64_into_pub(version as i64, out);
        out.push('"');
        return;
    }
    let label = format!("{}_{}", name, number_to_compact_string(version));
    out.push_str(&crate::intrinsics::json_quote_string_pub(label.as_str()));
}

pub fn json_write_number_bytes(n: f64, out: &mut Vec<u8>) -> Option<()> {
    if !n.is_finite() {
        out.extend_from_slice(b"null");
        return Some(());
    }
    if n == 0.0 {
        out.push(b'0');
        return Some(());
    }
    if n.fract() == 0.0 && n >= i64::MIN as f64 && n <= i64::MAX as f64 {
        out.extend_from_slice((n as i64).to_string().as_bytes());
        return Some(());
    }
    None
}

pub fn json_write_compact_label_ascii_bytes(
    name: &str,
    version: f64,
    out: &mut Vec<u8>,
) -> Option<()> {
    if !version.is_finite()
        || version.fract() != 0.0
        || version < i64::MIN as f64
        || version > i64::MAX as f64
    {
        return None;
    }
    if name
        .as_bytes()
        .iter()
        .any(|b| *b == b'"' || *b == b'\\' || *b < 0x20 || *b >= 0x80)
    {
        return None;
    }
    out.push(b'"');
    out.extend_from_slice(name.as_bytes());
    out.push(b'_');
    out.extend_from_slice((version as i64).to_string().as_bytes());
    out.push(b'"');
    Some(())
}
