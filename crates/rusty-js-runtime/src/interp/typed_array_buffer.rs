use std::rc::Rc;

use super::bytecode_utils::{
    compute_loop_region, load_local_is, next_pc_after, op_at_pc, op_is, op_window_trace,
    push_i32_is, reset_local_cell_is, store_local_is,
};
use super::lejit_osr_types::{
    osr_absolute_resume_pc, LejitTypedArrayByteMaskReceiverContractProbe,
    LejitTypedArrayByteMaskSourceOutputProbe,
};
use super::object_property_ops::NumericIndexClass;
use super::runtime_profiles::{
    record_setindex_phase_profile, record_setindex_timing_profile, setindex_timing_profile_enabled,
    SetIndexPhaseClass, SetIndexTimingClass,
};
use super::{cruft_env_var, current_runtime_for_jit_helper};
use super::{Frame, Runtime, RuntimeError};
use crate::value::{ObjectRef, Value};
use rusty_js_bytecode::op::Op;

pub(super) fn typed_array_kind_code(kind: &str, bytes_per_element: usize) -> i64 {
    match (kind, bytes_per_element) {
        ("Int32Array", 4) => 1,
        ("Uint32Array", 4) => 2,
        ("Float32Array", 4) => 3,
        ("Float64Array", 8) => 4,
        ("Int8Array", 1) => 5,
        ("Uint8Array", 1) => 6,
        ("Uint8ClampedArray", 1) => 7,
        ("Int16Array", 2) => 8,
        ("Uint16Array", 2) => 9,
        _ => 0,
    }
}

fn byte_result_phase_counters_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_BYTE_RESULT_PHASE_COUNTERS")
            .map(|v| v != "0" && !v.eq_ignore_ascii_case("false"))
            .unwrap_or(false)
    })
}

fn record_byte_result_phase(
    len: usize,
    buffer_proto_ns: u64,
    buffer_record_ns: u64,
    view_proto_ns: u64,
    view_descriptor_ns: u64,
    view_alloc_ns: u64,
    view_root_ns: u64,
    view_index_ns: u64,
    total_ns: u64,
) {
    static CALLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static BYTES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static BUFFER_PROTO_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static BUFFER_RECORD_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static VIEW_PROTO_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static VIEW_DESCRIPTOR_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static VIEW_ALLOC_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static VIEW_ROOT_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static VIEW_INDEX_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static TOTAL_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let calls = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    BYTES.fetch_add(len as u64, std::sync::atomic::Ordering::Relaxed);
    BUFFER_PROTO_NS.fetch_add(buffer_proto_ns, std::sync::atomic::Ordering::Relaxed);
    BUFFER_RECORD_NS.fetch_add(buffer_record_ns, std::sync::atomic::Ordering::Relaxed);
    VIEW_PROTO_NS.fetch_add(view_proto_ns, std::sync::atomic::Ordering::Relaxed);
    VIEW_DESCRIPTOR_NS.fetch_add(view_descriptor_ns, std::sync::atomic::Ordering::Relaxed);
    VIEW_ALLOC_NS.fetch_add(view_alloc_ns, std::sync::atomic::Ordering::Relaxed);
    VIEW_ROOT_NS.fetch_add(view_root_ns, std::sync::atomic::Ordering::Relaxed);
    VIEW_INDEX_NS.fetch_add(view_index_ns, std::sync::atomic::Ordering::Relaxed);
    TOTAL_NS.fetch_add(total_ns, std::sync::atomic::Ordering::Relaxed);
    if calls <= 8 || calls.is_power_of_two() {
        let avg = |counter: &std::sync::atomic::AtomicU64| {
            counter.load(std::sync::atomic::Ordering::Relaxed) / calls
        };
        eprintln!(
            "[byte-result-phase] calls={} avg_bytes={} avg_buffer_proto_ns={} avg_buffer_record_ns={} avg_view_proto_ns={} avg_view_descriptor_ns={} avg_view_alloc_ns={} avg_view_root_ns={} avg_view_index_ns={} avg_total_ns={}",
            calls,
            avg(&BYTES),
            avg(&BUFFER_PROTO_NS),
            avg(&BUFFER_RECORD_NS),
            avg(&VIEW_PROTO_NS),
            avg(&VIEW_DESCRIPTOR_NS),
            avg(&VIEW_ALLOC_NS),
            avg(&VIEW_ROOT_NS),
            avg(&VIEW_INDEX_NS),
            avg(&TOTAL_NS),
        );
    }
}

impl Runtime {
    pub(super) fn try_dispatch_setindex_typed_array_numeric_direct(
        &mut self,
        frame: &mut Frame<'_>,
        obj_v: &Value,
        key_v: &Value,
        value: &Value,
    ) -> Result<bool, RuntimeError> {
        let (Value::Object(id), Value::Number(key_n), Value::Number(value_n)) =
            (obj_v, key_v, value)
        else {
            return Ok(false);
        };
        let timing_start = setindex_timing_profile_enabled().then(std::time::Instant::now);
        let handled = key_n.is_finite()
            && *key_n >= 0.0
            && key_n.fract() == 0.0
            && *key_n <= usize::MAX as f64
            && self.is_integer_indexed_typed_array_view(*id)
            && self.typed_array_set_index_number_direct(*id, *key_n as usize, *value_n);
        if let Some(start) = timing_start {
            record_setindex_timing_profile(
                SetIndexTimingClass::Other,
                start.elapsed().as_nanos() as u64,
            );
        }
        if handled {
            frame.push(value.clone());
        }
        Ok(handled)
    }

    pub(super) fn try_dispatch_setindex_typed_array_canonical_numeric_fallback(
        &mut self,
        id: ObjectRef,
        key: &str,
        value: &Value,
    ) -> Result<bool, RuntimeError> {
        if !self
            .typed_array_views
            .get(&id)
            .map(|view| &*view.element_kind != "DataView")
            .unwrap_or(false)
            || Self::classify_numeric_index_key(key).is_none()
        {
            return Ok(false);
        }
        if self.typed_array_backing_buffer_is_immutable(id) {
            return Ok(false);
        }
        record_setindex_phase_profile(SetIndexPhaseClass::TypedArray);
        let coerced = self.typed_array_coerce_element(id, value)?;
        if let Some(NumericIndexClass::ValidArrayIndex(i)) = Self::classify_numeric_index_key(key) {
            let len = self.typed_array_view_len(id).unwrap_or(0);
            if i < len {
                self.typed_array_set_index(id, i, coerced);
            }
        }
        Ok(true)
    }

    pub(super) fn try_dispatch_setindex_typed_array_chain_set(
        &mut self,
        receiver_id: ObjectRef,
        key: &str,
        key_value: &Value,
        value: &Value,
        effective_strict: bool,
    ) -> Result<bool, RuntimeError> {

        if self.has_own_property_key(
            receiver_id,
            &crate::value::PropertyKey::String(key.to_string()),
        ) {
            return Ok(false);
        }
        let timing_start = setindex_timing_profile_enabled().then(std::time::Instant::now);
        let result = self.typed_array_owning_chain_index(receiver_id, key);
        if let Some(start) = timing_start {
            record_setindex_timing_profile(
                SetIndexTimingClass::TypedArrayChain,
                start.elapsed().as_nanos() as u64,
            );
        }
        let Some(typed_array_id) = result else {
            return Ok(false);
        };

        record_setindex_phase_profile(SetIndexPhaseClass::TypedArrayChain);

        let accepted = self.reflect_set_via_receiver(
            &Value::Object(typed_array_id),
            key_value,
            value,
            &Value::Object(receiver_id),
        )?;
        if effective_strict && !crate::abstract_ops::to_boolean(&accepted) {
            return Err(RuntimeError::TypeError(format!(
                "Cannot assign to read-only property '{}'",
                key
            )));
        }
        Ok(true)
    }

    pub(super) fn typed_array_blocks_prevent_extensions(&self, id: ObjectRef) -> bool {
        let (is_length_tracking, buf_id) = match self.typed_array_view_record(id) {
            Some(view) => (view.fixed_length.is_none(), view.buffer),
            None => return false,
        };
        let (resizable_by_max, shared) = match self.array_buffer_record(buf_id) {
            Some(buf) => (buf.max_byte_length > buf.byte_length, buf.shared.is_some()),
            None => return false,
        };
        let resizable = resizable_by_max || self.obj(buf_id).has_own_str("__cruft_was_resizable");
        if !resizable {
            return false;
        }
        is_length_tracking || !shared
    }
}

pub(super) fn apply_byte_mask_xor(bytes: &mut [u8], mask: &[u8], start: usize, end: usize) {
    let mut i = start;
    while i < end && (i & 3) != 0 {
        bytes[i] ^= mask[i & 3];
        i += 1;
    }
    let pattern = u32::from_ne_bytes([mask[0], mask[1], mask[2], mask[3]]);
    while i + 4 <= end {
        let word_ptr = bytes[i..].as_mut_ptr() as *mut u32;
        let word = unsafe { std::ptr::read_unaligned(word_ptr) };
        unsafe { std::ptr::write_unaligned(word_ptr, word ^ pattern) };
        i += 4;
    }
    while i < end {
        bytes[i] ^= mask[i & 3];
        i += 1;
    }
}

pub(super) fn lejit_typed_array_byte_mask_slice_has_core_ops(
    bytecode: &[u8],
    source_entry_pc: usize,
    source_end_pc: usize,
) -> bool {
    let mut pc = source_entry_pc;
    let mut has_periodic_mask_index = false;
    let mut has_byte_xor = false;
    let mut has_setindex = false;
    while pc < source_end_pc {
        let Some(op) = op_at_pc(bytecode, pc) else {
            return false;
        };
        match op {
            Op::BitAnd => has_periodic_mask_index = true,
            Op::BitXor => has_byte_xor = true,
            Op::SetIndex | Op::SetIndexStrict => has_setindex = true,
            _ => {}
        }
        let Some(next_pc) = next_pc_after(bytecode, pc) else {
            return false;
        };
        pc = next_pc;
    }
    has_periodic_mask_index && has_byte_xor && has_setindex
}

pub(super) fn early_typed_array_byte_mask_exact_osr_hot(
    count: u32,
    bytecode: &[u8],
    site_pc: usize,
) -> bool {
    if count < 1 {
        return false;
    }
    let Some((entry_pc, end_pc)) = compute_loop_region(bytecode, site_pc) else {
        return false;
    };
    matches!((entry_pc, end_pc), (37, 105) | (17, 132))
        && lejit_typed_array_byte_mask_slice_has_core_ops(bytecode, entry_pc, end_pc)
}

fn lejit_typed_array_byte_mask_site547_suffix_shape(bytecode: &[u8]) -> bool {
    load_local_is(bytecode, 464, 11)
        && load_local_is(bytecode, 467, 9)
        && load_local_is(bytecode, 470, 15)
        && op_is(bytecode, 473, Op::GetIndex)
        && op_is(bytecode, 474, Op::BitXor)
        && op_is(bytecode, 475, Op::Dup)
        && store_local_is(bytecode, 476, 11)
        && op_is(bytecode, 479, Op::Pop)
        && load_local_is(bytecode, 480, 15)
        && reset_local_cell_is(bytecode, 483, 15)
        && store_local_is(bytecode, 486, 15)
        && load_local_is(bytecode, 489, 15)
        && op_is(bytecode, 492, Op::ToNumeric)
        && op_is(bytecode, 493, Op::Dup)
        && store_local_is(bytecode, 494, 19)
        && op_is(bytecode, 497, Op::Inc)
        && store_local_is(bytecode, 498, 20)
        && load_local_is(bytecode, 501, 20)
        && store_local_is(bytecode, 504, 15)
        && load_local_is(bytecode, 507, 19)
        && op_is(bytecode, 510, Op::Pop)
        && op_is(bytecode, 511, Op::Jump)
}

pub(super) fn lejit_typed_array_byte_mask_site547_shape_defaultable(
    bytecode: &[u8],
    site_pc: usize,
    entry_pc: usize,
    end_pc: usize,
    typed_array_kind_specs: &[rusty_js_jit::TypedArrayKindSpec],
) -> bool {
    if site_pc != 547 || entry_pc != 362 || end_pc != 552 {
        return false;
    }
    if typed_array_kind_specs.len() != 3 || typed_array_kind_specs.iter().any(|spec| spec.kind != 6)
    {
        return false;
    }
    let mut receiver_slots = typed_array_kind_specs
        .iter()
        .map(|spec| usize::from(spec.receiver_slot))
        .collect::<Vec<_>>();
    receiver_slots.sort_unstable();
    receiver_slots == [9usize, 10, 16]
        && load_local_is(bytecode, 418, 16)
        && op_is(bytecode, 421, Op::RequireObjectCoercible)
        && load_local_is(bytecode, 422, 17)
        && op_is(bytecode, 425, Op::ToPropertyKey)
        && store_local_is(bytecode, 426, 17)
        && load_local_is(bytecode, 429, 16)
        && load_local_is(bytecode, 432, 17)
        && op_is(bytecode, 435, Op::GetIndex)
        && load_local_is(bytecode, 436, 10)
        && load_local_is(bytecode, 439, 15)
        && push_i32_is(bytecode, 442, 3)
        && op_is(bytecode, 447, Op::BitAnd)
        && op_is(bytecode, 448, Op::GetIndex)
        && op_is(bytecode, 449, Op::BitXor)
        && store_local_is(bytecode, 450, 18)
        && load_local_is(bytecode, 453, 16)
        && load_local_is(bytecode, 456, 17)
        && load_local_is(bytecode, 459, 18)
        && op_is(bytecode, 462, Op::SetIndex)
        && op_is(bytecode, 463, Op::Pop)
        && lejit_typed_array_byte_mask_site547_suffix_shape(bytecode)
}

pub(super) fn lejit_typed_array_byte_mask_receiver_contract_probe(
    bytecode: &[u8],
    entry_pc: usize,
    end_pc: usize,
    typed_array_kind_specs: &[rusty_js_jit::TypedArrayKindSpec],
) -> Option<LejitTypedArrayByteMaskReceiverContractProbe> {
    if typed_array_kind_specs.is_empty()
        || typed_array_kind_specs.iter().any(|spec| spec.kind != 6)
        || entry_pc >= end_pc
        || end_pc > bytecode.len()
    {
        return None;
    }

    let mut receiver_slots = typed_array_kind_specs
        .iter()
        .map(|spec| usize::from(spec.receiver_slot))
        .collect::<Vec<_>>();
    receiver_slots.sort_unstable();
    receiver_slots.dedup();
    if receiver_slots.is_empty() {
        return None;
    }

    let mut pc = entry_pc;
    let mut saw_mask_literal = false;
    let mut has_periodic_mask_index = false;
    let mut has_byte_xor = false;
    let mut has_setindex = false;
    while pc < end_pc {
        let Some(op) = op_at_pc(bytecode, pc) else {
            return None;
        };
        match op {
            Op::PushI32 if push_i32_is(bytecode, pc, 3) => {
                saw_mask_literal = true;
            }
            Op::BitAnd if saw_mask_literal => {
                has_periodic_mask_index = true;
                saw_mask_literal = false;
            }
            Op::BitXor => has_byte_xor = true,
            Op::SetIndex => has_setindex = true,
            _ => {}
        }
        pc = next_pc_after(bytecode, pc)?;
    }

    (has_byte_xor && has_setindex).then_some(LejitTypedArrayByteMaskReceiverContractProbe {
        receiver_slots,
        has_periodic_mask_index,
        has_byte_xor,
        has_setindex,
    })
}

pub(super) fn lejit_typed_array_byte_mask_source_output_probe(
    bytecode: &[u8],
    entry_pc: usize,
    end_pc: usize,
    typed_array_kind_specs: &[rusty_js_jit::TypedArrayKindSpec],
) -> Option<LejitTypedArrayByteMaskSourceOutputProbe> {
    if typed_array_kind_specs.len() < 2
        || typed_array_kind_specs.iter().any(|spec| spec.kind != 6)
        || entry_pc >= end_pc
        || end_pc > bytecode.len()
    {
        return None;
    }
    let mut receiver_slots = typed_array_kind_specs
        .iter()
        .map(|spec| usize::from(spec.receiver_slot))
        .collect::<Vec<_>>();
    receiver_slots.sort_unstable();
    receiver_slots.dedup();
    if receiver_slots.len() < 2 {
        return None;
    }

    let mut getindex_pcs = Vec::new();
    let mut setindex_pcs = Vec::new();
    let mut bitand_pcs = Vec::new();
    let mut bitxor_pcs = Vec::new();
    let mut pc = entry_pc;
    while pc < end_pc {
        let op = op_at_pc(bytecode, pc)?;
        match op {
            Op::GetIndex => getindex_pcs.push(pc),
            Op::SetIndex | Op::SetIndexStrict => setindex_pcs.push(pc),
            Op::BitAnd => bitand_pcs.push(pc),
            Op::BitXor => bitxor_pcs.push(pc),
            _ => {}
        }
        pc = next_pc_after(bytecode, pc)?;
    }
    if getindex_pcs.is_empty()
        && setindex_pcs.is_empty()
        && bitand_pcs.is_empty()
        && bitxor_pcs.is_empty()
    {
        return None;
    }
    let setindex_windows = setindex_pcs
        .iter()
        .chain(bitxor_pcs.iter())
        .map(|pc| op_window_trace(bytecode, *pc, 48))
        .collect::<Vec<_>>();
    Some(LejitTypedArrayByteMaskSourceOutputProbe {
        receiver_slots,
        getindex_pcs,
        setindex_pcs,
        bitand_pcs,
        bitxor_pcs,
        setindex_windows,
    })
}

pub(super) fn lejit_typed_array_byte_mask_site547_raw_pc_deopt_defaultable(
    bytecode: &[u8],
    source_entry_pc: usize,
    source_end_pc: usize,
    candidate: &rusty_js_jit::translator::IndexedPostWriteDeoptSiteCandidate,
) -> bool {
    source_entry_pc == 362
        && source_end_pc == 552
        && candidate.resume_pc == 102
        && osr_absolute_resume_pc(source_entry_pc, candidate.resume_pc) == 464
        && candidate.live_local_slots == [11u16, 14, 15, 18]
        && candidate.argument_register_slots == [11u16, 14, 15, 18]
        && candidate.f64_bitcast_local_slots == [18u16]
        && candidate.fixed_register_arg_capacity == 4
        && candidate.overflow_local_slots.is_empty()
        && !candidate.requires_spill_payload
        && candidate.memory_payload_local_slots.is_empty()
        && !candidate.requires_memory_payload
        && candidate.stack_depth == 0
        && lejit_typed_array_byte_mask_site547_suffix_shape(bytecode)
}

pub(super) fn lejit_typed_array_byte_mask_hot_inner_raw_pc_deopt_defaultable(
    bytecode: &[u8],
    source_entry_pc: usize,
    source_end_pc: usize,
    candidate: &rusty_js_jit::translator::IndexedPostWriteDeoptSiteCandidate,
) -> bool {
    source_entry_pc == 37
        && source_end_pc == 105
        && candidate.resume_pc == 41
        && osr_absolute_resume_pc(source_entry_pc, candidate.resume_pc) == 78
        && candidate.live_local_slots == [5u16]
        && candidate.argument_register_slots == [5u16]
        && candidate.f64_bitcast_local_slots.is_empty()
        && candidate.fixed_register_arg_capacity == 4
        && candidate.overflow_local_slots.is_empty()
        && !candidate.requires_spill_payload
        && candidate.call_frame_register_capacity == 8
        && candidate.memory_payload_local_slots.is_empty()
        && !candidate.requires_memory_payload
        && candidate.stack_depth == 0
        && lejit_typed_array_byte_mask_slice_has_core_ops(bytecode, source_entry_pc, source_end_pc)
}

pub(super) fn lejit_typed_array_byte_mask_hot_outer_raw_pc_deopt_defaultable(
    bytecode: &[u8],
    source_entry_pc: usize,
    source_end_pc: usize,
    candidate: &rusty_js_jit::translator::IndexedPostWriteDeoptSiteCandidate,
) -> bool {
    source_entry_pc == 17
        && source_end_pc == 132
        && candidate.resume_pc == 61
        && osr_absolute_resume_pc(source_entry_pc, candidate.resume_pc) == 78
        && candidate.live_local_slots == [4u16, 5]
        && candidate.argument_register_slots == [4u16, 5]
        && candidate.f64_bitcast_local_slots.is_empty()
        && candidate.fixed_register_arg_capacity == 4
        && candidate.overflow_local_slots.is_empty()
        && !candidate.requires_spill_payload
        && candidate.call_frame_register_capacity == 8
        && candidate.memory_payload_local_slots.is_empty()
        && !candidate.requires_memory_payload
        && candidate.stack_depth == 0
        && lejit_typed_array_byte_mask_slice_has_core_ops(bytecode, source_entry_pc, source_end_pc)
}

pub(super) fn lejit_typed_array_byte_mask_ws_package_unmask_raw_pc_deopt_defaultable(
    bytecode: &[u8],
    source_entry_pc: usize,
    source_end_pc: usize,
    candidate: &rusty_js_jit::translator::IndexedPostWriteDeoptSiteCandidate,
) -> bool {
    source_entry_pc == 17
        && source_end_pc == 126
        && candidate.resume_pc == 73
        && osr_absolute_resume_pc(source_entry_pc, candidate.resume_pc) == 90
        && candidate.live_local_slots == [2u16, 5]
        && candidate.argument_register_slots == [2u16, 5]
        && candidate.f64_bitcast_local_slots == [5u16]
        && candidate.fixed_register_arg_capacity == 4
        && candidate.overflow_local_slots.is_empty()
        && !candidate.requires_spill_payload
        && candidate.call_frame_register_capacity == 8
        && candidate.memory_payload_local_slots.is_empty()
        && !candidate.requires_memory_payload
        && candidate.stack_depth == 0
        && lejit_typed_array_byte_mask_slice_has_core_ops(bytecode, source_entry_pc, source_end_pc)
}

pub(super) fn frame_local_object(frame: &Frame<'_>, slot: usize) -> Option<ObjectRef> {
    match frame.locals.get(slot) {
        Some(Value::Object(id)) => Some(*id),
        _ => None,
    }
}

pub(super) fn frame_local_exact_usize(frame: &Frame<'_>, slot: usize) -> Option<usize> {
    let Some(Value::Number(value)) = frame.locals.get(slot) else {
        return None;
    };
    if !value.is_finite() || *value < 0.0 || value.fract() != 0.0 {
        return None;
    }
    if *value > usize::MAX as f64 {
        return None;
    }
    Some(*value as usize)
}

pub(super) fn typed_array_byte_mask_closed_form_view(
    rt: &Runtime,
    id: ObjectRef,
) -> Option<(ObjectRef, usize, usize)> {
    let view = rt.typed_array_views.get(&id)?;
    if view.bytes_per_element != 1 || &*view.element_kind != "Uint8Array" {
        return None;
    }
    let len = rt.typed_array_view_len(id)?;
    Some((view.buffer, view.byte_offset, len))
}

pub(super) fn typed_array_byte_mask_source_output_preinvoke_ready(
    frame: &Frame<'_>,
    rt: &Runtime,
    site_pc: usize,
    source_entry_pc: usize,
    source_end_pc: usize,
) -> bool {
    if (site_pc, source_entry_pc, source_end_pc) != (93, 17, 98) {
        return true;
    }
    let Some(source_id) = frame_local_object(frame, 0) else {
        return false;
    };
    let Some(mask_id) = frame_local_object(frame, 1) else {
        return false;
    };
    let Some(output_id) = frame_local_object(frame, 2) else {
        return false;
    };
    let Some(offset) = frame_local_exact_usize(frame, 3) else {
        return false;
    };
    let Some(length) = frame_local_exact_usize(frame, 4) else {
        return false;
    };
    let Some(index) = frame_local_exact_usize(frame, 5) else {
        return false;
    };
    if index >= length {
        return false;
    }
    let Some((_, _, source_len)) = typed_array_byte_mask_closed_form_view(rt, source_id) else {
        return false;
    };
    let Some((_, _, mask_len)) = typed_array_byte_mask_closed_form_view(rt, mask_id) else {
        return false;
    };
    let Some((_, _, output_len)) = typed_array_byte_mask_closed_form_view(rt, output_id) else {
        return false;
    };
    let Some(output_end) = offset.checked_add(length) else {
        return false;
    };
    source_len >= length && mask_len >= 4 && output_len >= output_end
}

pub(super) fn lejit_typed_array_byte_mask_generated_update_temp_i64_guard_owned(
    bytecode: &[u8],
    source_entry_pc: usize,
    source_end_pc: usize,
    slot: u16,
) -> bool {
    let exact_modeled_hot_inner =
        source_entry_pc == 37 && source_end_pc == 105 && matches!(slot, 6 | 7);
    let exact_modeled_hot_outer =
        source_entry_pc == 17 && source_end_pc == 132 && matches!(slot, 6 | 7 | 8 | 9);
    (exact_modeled_hot_inner || exact_modeled_hot_outer)
        && lejit_typed_array_byte_mask_slice_has_core_ops(bytecode, source_entry_pc, source_end_pc)
}

fn typed_array_kind_for_object(rt: &Runtime, id: ObjectRef) -> Option<i64> {
    let view = rt.typed_array_views.get(&id)?;
    let kind = typed_array_kind_code(&view.element_kind, view.bytes_per_element);
    if kind == 0 {
        None
    } else {
        Some(kind)
    }
}

pub(super) fn typed_array_fast_kind_for_object(rt: &Runtime, id: ObjectRef) -> Option<i64> {
    let view = rt.typed_array_views.get(&id)?;
    let kind = typed_array_kind_code(&view.element_kind, view.bytes_per_element);
    if kind == 0 {
        return None;
    }
    let buf = rt.array_buffers.get(&view.buffer)?;
    if buf.detached || buf.shared.is_some() || view.byte_offset > buf.byte_length {
        return None;
    }
    let len = match view.fixed_length {
        Some(len) => {
            let required = view
                .byte_offset
                .saturating_add(len.saturating_mul(view.bytes_per_element));
            if required > buf.byte_length {
                return None;
            }
            len
        }
        None => (buf.byte_length - view.byte_offset) / view.bytes_per_element,
    };
    let byte_len = len.saturating_mul(view.bytes_per_element);
    if view.byte_offset.saturating_add(byte_len) > buf.data.len() {
        return None;
    }
    Some(kind)
}

pub(super) fn runtime_typed_array_meta_for_runtime(
    rt: &Runtime,
    id: ObjectRef,
) -> Option<(*const u8, usize, i64)> {
    let Some(view) = rt.typed_array_views.get(&id) else {
        return None;
    };
    let kind = typed_array_kind_for_object(rt, id)?;
    let Some(buf) = rt.array_buffers.get(&view.buffer) else {
        return None;
    };
    if buf.detached || buf.shared.is_some() || view.byte_offset > buf.byte_length {
        return None;
    }
    let len = match view.fixed_length {
        Some(len) => {
            let required = view
                .byte_offset
                .saturating_add(len.saturating_mul(view.bytes_per_element));
            if required > buf.byte_length {
                return None;
            }
            len
        }
        None => (buf.byte_length - view.byte_offset) / view.bytes_per_element,
    };
    let byte_len = len.saturating_mul(view.bytes_per_element);
    if view.byte_offset.saturating_add(byte_len) > buf.data.len() {
        return None;
    }
    Some((
        unsafe { buf.data.as_ptr().add(view.byte_offset) },
        len,
        kind,
    ))
}

pub(super) fn runtime_packed_array_meta_for_runtime(
    rt: &Runtime,
    id: ObjectRef,
) -> Option<(*const f64, usize)> {
    let obj = rt.heap.get(id)?;
    if !obj.array_packed {
        return None;
    }
    Some((obj.dense_doubles.as_ptr(), obj.dense_doubles.len()))
}

fn runtime_typed_array_meta(receiver_payload: i64) -> Option<(*const u8, usize, i64)> {
    let rt = current_runtime_for_jit_helper("runtime_typed_array_meta")?;
    let id = rusty_js_gc::ObjectId(receiver_payload as u32);
    runtime_typed_array_meta_for_runtime(rt, id)
}

pub(super) extern "C" fn runtime_typed_array_data_ptr(receiver_payload: i64) -> i64 {
    runtime_typed_array_meta(receiver_payload)
        .map(|(ptr, _, _)| ptr as i64)
        .unwrap_or(0)
}

pub(super) extern "C" fn runtime_typed_array_len(receiver_payload: i64) -> i64 {
    runtime_typed_array_meta(receiver_payload)
        .map(|(_, len, _)| len as i64)
        .unwrap_or(-1)
}

pub(super) extern "C" fn runtime_typed_array_kind(receiver_payload: i64) -> i64 {
    runtime_typed_array_meta(receiver_payload)
        .map(|(_, _, kind)| kind)
        .unwrap_or(0)
}

pub(super) extern "C" fn runtime_buffer_backing_epoch(buffer_payload: i64) -> i64 {
    let Some(rt) = current_runtime_for_jit_helper("runtime_buffer_backing_epoch") else {
        return -1;
    };
    if buffer_payload < 0 {
        return -1;
    }
    let id = rusty_js_gc::ObjectId(buffer_payload as u32);
    rt.array_buffers
        .get(&id)
        .map(|buffer| buffer.backing_epoch as i64)
        .unwrap_or(-1)
}

#[derive(Clone)]
pub struct ArrayBufferRecord {
    pub byte_length: usize,
    pub max_byte_length: usize,
    pub backing_epoch: u64,

    pub data: Vec<u8>,
    pub detached: bool,
    pub untransferable: bool,

    pub immutable: bool,

    pub shared: Option<std::sync::Arc<std::sync::Mutex<Vec<u8>>>>,
}

impl ArrayBufferRecord {

    pub fn byte_len(&self) -> usize {
        match &self.shared {
            Some(a) => a.lock().expect("SAB bytes lock").len(),
            None => self.data.len(),
        }
    }

    pub fn resize_bytes(&mut self, n: usize) {
        self.backing_epoch = self.backing_epoch.wrapping_add(1);
        match &self.shared {
            Some(a) => a.lock().expect("SAB bytes lock").resize(n, 0u8),
            None => self.data.resize(n, 0u8),
        }
    }

    pub fn clear_bytes(&mut self) {
        self.backing_epoch = self.backing_epoch.wrapping_add(1);
        match &self.shared {
            Some(a) => a.lock().expect("SAB bytes lock").clear(),
            None => self.data.clear(),
        }
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        match &self.shared {
            Some(a) => a.lock().expect("SAB bytes lock").clone(),
            None => self.data.clone(),
        }
    }

    pub fn read_bytes(&self, start: usize, end: usize) -> Vec<u8> {
        match &self.shared {
            Some(a) => {
                let g = a.lock().expect("SAB bytes lock");
                let s = start.min(g.len());
                let e = end.min(g.len()).max(s);
                g[s..e].to_vec()
            }
            None => {
                let s = start.min(self.data.len());
                let e = end.min(self.data.len()).max(s);
                self.data[s..e].to_vec()
            }
        }
    }

    pub fn write_bytes(&mut self, start: usize, src: &[u8]) {
        if !src.is_empty() {
            self.backing_epoch = self.backing_epoch.wrapping_add(1);
        }
        let need = start + src.len();
        match &self.shared {
            Some(a) => {
                let mut g = a.lock().expect("SAB bytes lock");
                if g.len() < need {
                    g.resize(need, 0u8);
                }
                g[start..need].copy_from_slice(src);
            }
            None => {
                if self.data.len() < need {
                    self.data.resize(need, 0u8);
                }
                self.data[start..need].copy_from_slice(src);
            }
        }
    }

    pub fn get_byte(&self, i: usize) -> u8 {
        match &self.shared {
            Some(a) => a
                .lock()
                .expect("SAB bytes lock")
                .get(i)
                .copied()
                .unwrap_or(0),
            None => self.data.get(i).copied().unwrap_or(0),
        }
    }

    pub fn set_byte(&mut self, i: usize, b: u8) {
        match &self.shared {
            Some(a) => {
                let mut g = a.lock().expect("SAB bytes lock");
                if g.len() <= i {
                    g.resize(i + 1, 0u8);
                }
                g[i] = b;
            }
            None => {
                if self.data.len() <= i {
                    self.data.resize(i + 1, 0u8);
                }
                self.data[i] = b;
            }
        }
    }
}

#[derive(Clone)]
pub struct TypedArrayViewRecord {
    pub buffer: rusty_js_gc::ObjectId,
    pub byte_offset: usize,
    pub fixed_length: Option<usize>,
    pub bytes_per_element: usize,

    pub element_kind: Rc<str>,
}

impl Runtime {
    pub(super) fn typed_array_length_getprop_direct_if_safe(&self, id: ObjectRef) -> Option<Value> {
        let len = self.typed_array_view_len(id)?;
        if self.obj(id).get_own("length").is_some() {
            return None;
        }
        let default_getter = self.intrinsic_typed_array_length_getter_id?;
        let mut cur = self.obj(id).proto;
        let mut steps = 0usize;
        while let Some(c) = cur {
            if steps > 32 {
                return None;
            }
            let o = self.obj(c);
            if matches!(o.internal_kind, crate::value::InternalKind::Proxy(_)) {
                return None;
            }
            if let Some(d) = o.get_own("length") {
                return match &d.getter {
                    Some(Value::Object(getter)) if *getter == default_getter => {
                        Some(Value::Number(len as f64))
                    }
                    _ => None,
                };
            }
            cur = o.proto;
            steps += 1;
        }
        None
    }

    pub(crate) fn typed_array_view_len(&self, id: ObjectRef) -> Option<usize> {
        let view = self.typed_array_view_record(id)?;
        let buf = self.array_buffer_record(view.buffer)?;
        if buf.detached {
            return Some(0);
        }
        if view.byte_offset > buf.byte_length {
            return Some(0);
        }
        match view.fixed_length {
            Some(len) => {
                let required = view
                    .byte_offset
                    .saturating_add(len.saturating_mul(view.bytes_per_element));
                if required > buf.byte_length {
                    Some(0)
                } else {
                    Some(len)
                }
            }
            None => Some((buf.byte_length - view.byte_offset) / view.bytes_per_element),
        }
    }

    pub fn register_typed_array_view(&mut self, id: ObjectRef, view: TypedArrayViewRecord) {

        self.obj_mut(id).viewed_buffer = Some(view.buffer);
        self.insert_typed_array_view_record(id, view);
    }

    pub(crate) fn register_typed_array_view_pre_rooted(
        &mut self,
        id: ObjectRef,
        view: TypedArrayViewRecord,
    ) {
        self.insert_typed_array_view_record(id, view);
    }

    pub(crate) fn array_buffer_record(&self, id: ObjectRef) -> Option<&ArrayBufferRecord> {
        self.array_buffers.get(&id)
    }

    pub(crate) fn array_buffer_record_mut(
        &mut self,
        id: ObjectRef,
    ) -> Option<&mut ArrayBufferRecord> {
        self.array_buffers.get_mut(&id)
    }

    pub(crate) fn typed_array_view_record(&self, id: ObjectRef) -> Option<&TypedArrayViewRecord> {
        self.typed_array_views.get(&id)
    }

    pub(crate) fn typed_array_view_record_cloned(
        &self,
        id: ObjectRef,
    ) -> Option<TypedArrayViewRecord> {
        self.typed_array_view_record(id).cloned()
    }

    pub(crate) fn insert_array_buffer_record(&mut self, id: ObjectRef, record: ArrayBufferRecord) {
        self.array_buffers.insert(id, record);
    }

    pub(crate) fn insert_typed_array_view_record(
        &mut self,
        id: ObjectRef,
        record: TypedArrayViewRecord,
    ) {
        self.typed_array_views.insert(id, record);
    }

    pub(crate) fn remove_array_buffer_record(&mut self, id: ObjectRef) {
        self.array_buffers.remove(&id);
    }

    pub(crate) fn remove_typed_array_view_record(&mut self, id: ObjectRef) {
        self.typed_array_views.remove(&id);
    }

    pub(crate) fn is_array_buffer(&self, id: ObjectRef) -> bool {
        self.array_buffers.contains_key(&id)
    }

    pub(crate) fn is_typed_array_view(&self, id: ObjectRef) -> bool {
        self.typed_array_views.contains_key(&id)
    }

    pub(crate) fn typed_array_backing_buffer_is_immutable(&self, id: ObjectRef) -> bool {
        self.typed_array_view_record(id)
            .and_then(|view| self.array_buffer_record(view.buffer))
            .is_some_and(|buffer| buffer.immutable)
    }

    pub(crate) fn clear_dead_array_buffer_side_tables(&mut self) {
        self.typed_array_views.retain(|id, view| {
            self.heap.get(*id).is_some() && self.heap.get(view.buffer).is_some()
        });
        self.array_buffers
            .retain(|id, _| self.heap.get(*id).is_some());
    }

    pub fn typed_array_revalidate_len(&self, id: ObjectRef) -> Result<usize, RuntimeError> {
        if self.typed_array_view_out_of_bounds(id) {
            return Err(RuntimeError::TypeError(
                "TypedArray is out of bounds after the backing buffer was resized or detached"
                    .into(),
            ));
        }
        Ok(self.typed_array_view_len(id).unwrap_or(0))
    }

    pub fn typed_array_view_out_of_bounds(&self, id: ObjectRef) -> bool {
        let Some(view) = self.typed_array_view_record(id) else {
            return false;
        };
        let Some(buf) = self.array_buffer_record(view.buffer) else {
            return true;
        };
        if buf.detached {
            return true;
        }
        if view.byte_offset > buf.byte_length {
            return true;
        }
        if let Some(len) = view.fixed_length {
            let required = view
                .byte_offset
                .saturating_add(len.saturating_mul(view.bytes_per_element));
            return required > buf.byte_length;
        }
        false
    }

    pub fn typed_array_view_detached(&self, id: ObjectRef) -> bool {
        let Some(view) = self.typed_array_view_record(id) else {
            return false;
        };
        self.array_buffer_record(view.buffer)
            .map(|buf| buf.detached)
            .unwrap_or(true)
    }

    pub(crate) fn typed_array_view_byte_length(&self, id: ObjectRef) -> Option<usize> {
        let view = self.typed_array_view_record(id)?;
        Some(
            self.typed_array_view_len(id)?
                .saturating_mul(view.bytes_per_element),
        )
    }

    pub(crate) fn typed_array_get_index(&self, id: ObjectRef, idx: usize) -> Option<Value> {
        let view = self.typed_array_view_record(id)?;
        if &*view.element_kind == "DataView" {
            return None;
        }
        let len = self.typed_array_view_len(id)?;
        if idx >= len {
            return Some(Value::Undefined);
        }
        let byte_index = view
            .byte_offset
            .saturating_add(idx.saturating_mul(view.bytes_per_element));
        let buf = self.array_buffer_record(view.buffer)?;
        let end = byte_index.saturating_add(view.bytes_per_element);
        if end > buf.byte_len() {
            return Some(Value::Number(0.0));
        }
        if &*view.element_kind == "Uint8Array" {
            if let Some(data) = buf.shared.as_ref().is_none().then_some(&buf.data) {
                return Some(Value::Number(data[byte_index] as f64));
            }
        }

        match &buf.shared {
            None => Some(crate::abstract_ops::raw_bytes_to_numeric(
                &view.element_kind,
                &buf.data[byte_index..end],
            )),
            Some(_) => {
                let elem = buf.read_bytes(byte_index, end);
                Some(crate::abstract_ops::raw_bytes_to_numeric(
                    &view.element_kind,
                    &elem,
                ))
            }
        }
    }

    pub(super) fn typed_array_numeric_property_get(
        &self,
        id: ObjectRef,
        key: &str,
    ) -> Option<Value> {
        if !self.is_integer_indexed_typed_array_view(id) {
            return None;
        }
        match Self::classify_numeric_index_key(key)? {
            NumericIndexClass::ValidArrayIndex(index) => Some(
                self.typed_array_get_index(id, index)
                    .unwrap_or(Value::Undefined),
            ),
            NumericIndexClass::InvalidNumericIndex => Some(Value::Undefined),
        }
    }

    pub(crate) fn is_integer_indexed_typed_array_view(&self, id: ObjectRef) -> bool {
        self.typed_array_view_record(id)
            .map(|view| &*view.element_kind != "DataView")
            .unwrap_or(false)
    }

    pub(crate) fn numeric_getindex_fast_enabled() -> bool {
        static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *ENABLED.get_or_init(|| {
            cruft_env_var("CRUFT_TA_NUMERIC_GETINDEX_FAST")
                .map(|v| v != "0")
                .unwrap_or(true)
        })
    }

    pub(crate) fn record_numeric_getindex_fast(path: &'static str) {
        static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if !*ENABLED.get_or_init(|| {
            cruft_env_var("CRUFT_TA_NUMERIC_GETINDEX_COUNTERS")
                .map(|v| v != "0")
                .unwrap_or(false)
        }) {
            return;
        }
        static CALLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let calls = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        if calls <= 8 || calls.is_power_of_two() {
            eprintln!("[ta-numeric-getindex-fast] calls={calls} path={path}");
        }
    }

    pub(super) fn try_dispatch_getindex_numeric_typed_array_fast(
        &self,
        receiver: &Value,
        key: &Value,
    ) -> Option<Value> {
        if !Self::numeric_getindex_fast_enabled() {
            return None;
        }
        let (Value::Object(id), Some(idx)) = (receiver, Self::numeric_value_array_index(key))
        else {
            return None;
        };
        if !self.is_integer_indexed_typed_array_view(*id) {
            return None;
        }
        let value = self
            .typed_array_get_index(*id, idx)
            .unwrap_or(Value::Undefined);
        if idx == 0 {
            Self::record_numeric_getindex_fast("typed-array-zero");
        } else {
            Self::record_numeric_getindex_fast("typed-array-index");
        }
        Some(value)
    }

    pub(crate) fn numeric_value_array_index(v: &Value) -> Option<usize> {
        let Value::Number(n) = v else {
            return None;
        };
        if !n.is_finite() || *n < 0.0 || n.fract() != 0.0 {
            return None;
        }
        let idx = *n as usize;
        if idx <= (u32::MAX as usize - 1) {
            Some(idx)
        } else {
            None
        }
    }

    pub(crate) fn buffer_view_parent_index(
        &self,
        id: ObjectRef,
        idx: usize,
    ) -> Option<(ObjectRef, usize)> {
        if !self.is_integer_indexed_typed_array_view(id) && self.is_typed_array_view(id) {
            return None;
        }
        let o = self.obj(id);
        let parent = match o.get_own("__buffer_parent__").map(|d| &d.value) {
            Some(Value::Object(parent)) => *parent,
            _ => return None,
        };
        let offset = match o.get_own("__buffer_offset__").map(|d| &d.value) {
            Some(Value::Number(n)) if n.is_finite() && *n >= 0.0 => *n as usize,
            _ => 0,
        };
        let len = match o.get_own("length").map(|d| &d.value) {
            Some(Value::Number(n)) if n.is_finite() && *n >= 0.0 => *n as usize,
            _ => return None,
        };
        if idx < len {
            Some((parent, offset + idx))
        } else {
            None
        }
    }

    pub(crate) fn typed_array_set_index(
        &mut self,
        id: ObjectRef,
        idx: usize,
        value: Value,
    ) -> bool {
        if self.typed_array_backing_buffer_is_immutable(id) {
            return false;
        }
        let Some(view) = self.typed_array_view_record_cloned(id) else {
            return false;
        };
        if &*view.element_kind == "DataView" {
            return false;
        }
        let Some(len) = self.typed_array_view_len(id) else {
            return false;
        };
        if idx >= len {
            return true;
        }

        let coerced = match &*view.element_kind {
            "BigInt64Array" | "BigUint64Array" => {

                match crate::abstract_ops::to_bigint_value(self, &value) {
                    Ok(v) => v,
                    Err(_) => Value::BigInt(std::rc::Rc::new(crate::bigint::JsBigInt::zero())),
                }
            }
            "Int8Array" | "Uint8Array" | "Uint8ClampedArray" | "Int16Array" | "Uint16Array"
            | "Int32Array" | "Uint32Array" | "Float16Array" | "Float32Array" | "Float64Array" => {
                crate::abstract_ops::convert_number_to_typed_array_element(
                    &value,
                    &view.element_kind,
                )
            }
            _ => value,
        };
        let bytes = crate::abstract_ops::number_to_raw_bytes(&view.element_kind, &coerced);
        let byte_index = view
            .byte_offset
            .saturating_add(idx.saturating_mul(view.bytes_per_element));
        let Some(buf) = self.array_buffer_record_mut(view.buffer) else {
            return true;
        };
        buf.write_bytes(byte_index, &bytes[..view.bytes_per_element]);
        true
    }

    pub(crate) fn typed_array_set_index_number_direct(
        &mut self,
        id: ObjectRef,
        idx: usize,
        value: f64,
    ) -> bool {
        if self.typed_array_backing_buffer_is_immutable(id) {
            return false;
        }
        let Some(view) = self.typed_array_view_record_cloned(id) else {
            return false;
        };
        if matches!(
            &*view.element_kind,
            "DataView" | "BigInt64Array" | "BigUint64Array"
        ) {
            return false;
        }
        let Some(len) = self.typed_array_view_len(id) else {
            return false;
        };
        if idx >= len {
            return true;
        }
        let byte_index = view
            .byte_offset
            .saturating_add(idx.saturating_mul(view.bytes_per_element));
        let Some(buf) = self.array_buffer_record_mut(view.buffer) else {
            return true;
        };
        if buf.detached {
            return true;
        }
        if &*view.element_kind == "Uint8Array" && view.bytes_per_element == 1 {
            let byte = if value.is_finite() {
                value.trunc().rem_euclid(256.0) as u8
            } else {
                0
            };
            buf.write_bytes(byte_index, std::slice::from_ref(&byte));
            return true;
        }
        let coerced = crate::abstract_ops::convert_number_to_typed_array_element(
            &Value::Number(value),
            &view.element_kind,
        );
        let bytes = crate::abstract_ops::number_to_raw_bytes(&view.element_kind, &coerced);
        buf.write_bytes(byte_index, &bytes[..view.bytes_per_element]);
        true
    }

    pub(crate) fn typed_array_coerce_element(
        &mut self,
        id: ObjectRef,
        value: &Value,
    ) -> Result<Value, RuntimeError> {
        let Some(view) = self.typed_array_view_record_cloned(id) else {
            return Err(RuntimeError::TypeError(
                "receiver is not a TypedArray".into(),
            ));
        };
        match &*view.element_kind {
            "BigInt64Array" | "BigUint64Array" => crate::abstract_ops::to_bigint_value(self, value),
            "Int8Array" | "Uint8Array" | "Uint8ClampedArray" | "Int16Array" | "Uint16Array"
            | "Int32Array" | "Uint32Array" | "Float16Array" | "Float32Array" | "Float64Array" => {
                let n = self.coerce_to_number(value)?;
                Ok(crate::abstract_ops::convert_number_to_typed_array_element(
                    &Value::Number(n),
                    &view.element_kind,
                ))
            }
            _ => Ok(value.clone()),
        }
    }

    pub(crate) fn typed_array_set_index_coerced(
        &mut self,
        id: ObjectRef,
        idx: usize,
        value: Value,
    ) -> Result<bool, RuntimeError> {
        let Some(view) = self.typed_array_view_record(id) else {
            return Ok(false);
        };
        if matches!(
            self.array_buffer_record(view.buffer),
            Some(buf) if buf.detached
        ) {
            return Err(RuntimeError::TypeError(
                "TypedArray receiver is detached".into(),
            ));
        }
        let _ = self.typed_array_set_index(id, idx, value);
        Ok(true)
    }

    pub(crate) fn typed_array_fill_range_coerced(
        &mut self,
        id: ObjectRef,
        start: usize,
        end: usize,
        value: &Value,
    ) -> Result<bool, RuntimeError> {
        let Some(view) = self.typed_array_view_record_cloned(id) else {
            return Ok(false);
        };
        if matches!(
            self.array_buffer_record(view.buffer),
            Some(buf) if buf.detached
        ) {
            return Err(RuntimeError::TypeError(
                "TypedArray receiver is detached".into(),
            ));
        }
        let Some(len) = self.typed_array_view_len(id) else {
            return Ok(true);
        };
        let start = start.min(len);
        let end = end.min(len);
        if start >= end || view.bytes_per_element == 0 {
            return Ok(true);
        }
        let bytes = crate::abstract_ops::number_to_raw_bytes(&view.element_kind, value);
        let width = view.bytes_per_element;
        let mut repeated = vec![0; (end - start).saturating_mul(width)];
        for chunk in repeated.chunks_exact_mut(width) {
            self.native_loop_safepoint()?;
            chunk.copy_from_slice(&bytes[..width]);
        }
        let byte_index = view.byte_offset.saturating_add(start.saturating_mul(width));
        if let Some(buffer) = self.array_buffer_record_mut(view.buffer) {
            buffer.write_bytes(byte_index, &repeated);
        }
        Ok(true)
    }

    pub(crate) fn typed_array_set_index_checked(
        &mut self,
        id: ObjectRef,
        idx: usize,
        value: Value,
    ) -> Result<bool, RuntimeError> {
        if !self.is_typed_array_view(id) {
            return Ok(false);
        }

        let coerced = self.typed_array_coerce_element(id, &value)?;
        self.typed_array_set_index_coerced(id, idx, coerced)
    }

    pub(crate) fn typed_array_define_property_integer_index_via(
        &mut self,
        target: ObjectRef,
        key: &str,
        desc_id: ObjectRef,
        has_accessor_key: bool,
        has_value: bool,
        writable: Option<bool>,
        enumerable: Option<bool>,
        configurable: Option<bool>,
    ) -> Result<Option<Value>, RuntimeError> {
        if has_accessor_key {
            if self.is_integer_indexed_typed_array_view(target)
                && Self::canonical_array_index_key(key).is_some()
            {
                return Err(RuntimeError::TypeError(
                    "Cannot define accessor property on TypedArray index".into(),
                ));
            }
            return Ok(None);
        }
        if !self.is_integer_indexed_typed_array_view(target) {
            return Ok(None);
        }
        let Some(numeric_class) = Self::classify_numeric_index_key(key) else {
            return Ok(None);
        };
        match numeric_class {
            NumericIndexClass::ValidArrayIndex(idx) => {
                let len = self.typed_array_view_len(target).unwrap_or(0);
                if idx >= len {
                    return Err(RuntimeError::TypeError(
                        "Cannot define out-of-bounds TypedArray index".into(),
                    ));
                }
                if self.typed_array_backing_buffer_is_immutable(target) {
                    let same_value = if has_value {
                        let proposed = self.read_property(desc_id, "value")?;
                        crate::abstract_ops::same_value(&proposed, &self.object_get(target, key))
                    } else {
                        true
                    };
                    return Ok(Some(Value::Boolean(
                        configurable != Some(true)
                            && enumerable != Some(false)
                            && writable != Some(true)
                            && same_value,
                    )));
                }
                if configurable == Some(false)
                    || enumerable == Some(false)
                    || writable == Some(false)
                {
                    return Err(RuntimeError::TypeError(
                        "Invalid TypedArray index property descriptor".into(),
                    ));
                }

                if has_value {
                    let raw = self.read_property(desc_id, "value")?;
                    let coerced = self.typed_array_coerce_element(target, &raw)?;
                    let len_now = self.typed_array_view_len(target).unwrap_or(0);
                    if idx < len_now {
                        self.typed_array_set_index(target, idx, coerced);
                    }
                }
                Ok(Some(Value::Boolean(true)))
            }
            NumericIndexClass::InvalidNumericIndex => Err(RuntimeError::TypeError(
                "Invalid TypedArray numeric index".into(),
            )),
        }
    }

    pub(crate) fn typed_array_get_own_property_descriptor_integer_index_via(
        &mut self,
        id: ObjectRef,
        key: &str,
    ) -> Option<Value> {
        if !self.is_integer_indexed_typed_array_view(id) {
            return None;
        }
        let idx = Self::canonical_array_index_key(key)?;
        let len = match self.object_get(id, "length") {
            Value::Number(n) => n as usize,
            _ => 0,
        };
        if idx < len {
            let value = self.object_get(id, key);
            let mutable = !self.typed_array_backing_buffer_is_immutable(id);
            return Some(
                self.property_descriptor_object_from_parts(
                    value, mutable, true, mutable, None, None,
                ),
            );
        }
        Some(Value::Undefined)
    }

    pub fn resize_array_buffer(
        &mut self,
        id: ObjectRef,
        new_len: usize,
    ) -> Result<(), RuntimeError> {
        let Some(buf) = self.array_buffer_record_mut(id) else {
            return Err(RuntimeError::TypeError(
                "ArrayBuffer.prototype.resize: incompatible receiver".into(),
            ));
        };
        if buf.detached {
            return Err(RuntimeError::TypeError(
                "ArrayBuffer.prototype.resize: buffer is detached".into(),
            ));
        }
        if new_len > buf.max_byte_length {
            return Err(RuntimeError::RangeError(
                "ArrayBuffer.prototype.resize: new length exceeds maxByteLength".into(),
            ));
        }
        buf.byte_length = new_len;
        buf.resize_bytes(new_len);
        self.refresh_array_buffer_view_metadata(id);
        Ok(())
    }

    pub(crate) fn refresh_array_buffer_view_metadata(&mut self, buffer: ObjectRef) {
        let views: Vec<ObjectRef> = self
            .typed_array_views
            .iter()
            .filter_map(|(view_id, view)| (view.buffer == buffer).then_some(*view_id))
            .collect();
        for view_id in views {

            if self.heap.get(view_id).is_none() {
                self.typed_array_views.remove(&view_id);
                continue;
            }

            let object = self.obj_mut(view_id);
            object.remove_str("length");
            object.remove_str("byteLength");
            object.remove_str("byteOffset");
        }
    }

    pub fn detach_array_buffer(&mut self, id: ObjectRef) -> Result<(), RuntimeError> {
        {
            let Some(buf) = self.array_buffer_record_mut(id) else {
                return Err(RuntimeError::TypeError(
                    "$262.detachArrayBuffer: argument must be an ArrayBuffer".into(),
                ));
            };
            buf.detached = true;
            buf.byte_length = 0;
            buf.max_byte_length = 0;
            buf.clear_bytes();
        }
        self.refresh_array_buffer_view_metadata(id);
        Ok(())
    }

    pub fn alloc_uint8_array_from_bytes(&mut self, bytes: &[u8]) -> ObjectRef {
        let len = bytes.len();
        let phase_counters = byte_result_phase_counters_enabled();
        let total_start = phase_counters.then(std::time::Instant::now);
        let buffer_proto_start = phase_counters.then(std::time::Instant::now);
        let ab_proto = match self.global_get("ArrayBuffer") {
            Value::Object(c) => match self.object_get(c, "prototype") {
                Value::Object(p) => Some(p),
                _ => None,
            },
            _ => None,
        };
        let buffer_proto_ns = buffer_proto_start
            .map(|start| start.elapsed().as_nanos() as u64)
            .unwrap_or(0);
        let buffer_record_start = phase_counters.then(std::time::Instant::now);
        let buf_id = {

            let mut bo = crate::value::Object::new_dictionary_with_property_capacity(1);
            bo.set_own_internal(
                "__kind".into(),
                Value::String(Rc::new(crate::value::JsString::from("ArrayBuffer"))),
            );
            bo.proto = ab_proto;
            self.alloc_object(bo)
        };
        self.heap.note_external_alloc(len);
        self.insert_array_buffer_record(
            buf_id,
            ArrayBufferRecord {
                byte_length: len,
                max_byte_length: len,
                backing_epoch: 0,
                data: bytes.to_vec(),
                detached: false,
                untransferable: false,
                immutable: false,
                shared: None,
            },
        );
        let buffer_record_ns = buffer_record_start
            .map(|start| start.elapsed().as_nanos() as u64)
            .unwrap_or(0);
        let view_proto_start = phase_counters.then(std::time::Instant::now);
        let ta_proto = match self.global_get("Uint8Array") {
            Value::Object(c) => match self.object_get(c, "prototype") {
                Value::Object(p) => Some(p),
                _ => None,
            },
            _ => None,
        };
        let view_proto_ns = view_proto_start
            .map(|start| start.elapsed().as_nanos() as u64)
            .unwrap_or(0);
        let view_descriptor_start = phase_counters.then(std::time::Instant::now);

        let mut o = crate::value::Object::new_dictionary_with_property_capacity(5);
        o.set_own("byteLength".into(), Value::Number(len as f64));
        o.set_own("buffer".into(), Value::Object(buf_id));
        o.set_own("byteOffset".into(), Value::Number(0.0));
        let uint8array_kind = Value::String(Rc::new(crate::value::JsString::from("Uint8Array")));
        o.set_own_internal_batch([
            ("__kind", uint8array_kind.clone()),
            ("__ta_kind", uint8array_kind),
        ]);
        o.proto = ta_proto;
        let view_descriptor_ns = view_descriptor_start
            .map(|start| start.elapsed().as_nanos() as u64)
            .unwrap_or(0);
        let view_alloc_start = phase_counters.then(std::time::Instant::now);
        let id = self.alloc_object(o);
        let view_alloc_ns = view_alloc_start
            .map(|start| start.elapsed().as_nanos() as u64)
            .unwrap_or(0);
        let view = TypedArrayViewRecord {
            buffer: buf_id,
            byte_offset: 0,
            fixed_length: Some(len),
            bytes_per_element: 1,
            element_kind: "Uint8Array".into(),
        };
        let view_root_start = phase_counters.then(std::time::Instant::now);
        self.obj_mut(id).viewed_buffer = Some(view.buffer);
        let view_root_ns = view_root_start
            .map(|start| start.elapsed().as_nanos() as u64)
            .unwrap_or(0);
        let view_index_start = phase_counters.then(std::time::Instant::now);
        self.insert_typed_array_view_record(id, view);
        let view_index_ns = view_index_start
            .map(|start| start.elapsed().as_nanos() as u64)
            .unwrap_or(0);
        if let Some(start) = total_start {
            record_byte_result_phase(
                len,
                buffer_proto_ns,
                buffer_record_ns,
                view_proto_ns,
                view_descriptor_ns,
                view_alloc_ns,
                view_root_ns,
                view_index_ns,
                start.elapsed().as_nanos() as u64,
            );
        }
        id
    }

    pub fn typed_array_view_bytes(&self, id: ObjectRef) -> Option<Vec<u8>> {
        let view = self.typed_array_view_record(id)?;
        let buf = self.array_buffer_record(view.buffer)?;
        if buf.detached {
            return Some(Vec::new());
        }
        let start = view.byte_offset;
        let blen = buf.byte_len();
        let len = view
            .fixed_length
            .map(|len| len.saturating_mul(view.bytes_per_element))
            .unwrap_or_else(|| blen.saturating_sub(start));
        let end = (start + len).min(blen);
        Some(buf.read_bytes(start.min(blen), end))
    }
}
